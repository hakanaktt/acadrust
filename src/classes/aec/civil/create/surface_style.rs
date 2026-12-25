//! A surface's style changed in place, and the settings of a surface style
//! a drawing's user changes most: the contour intervals and which parts
//! (triangles, border, contours, ...) it shows in plan.
//!
//! The records keep every other bit: the edits are the style reference of
//! the surface (the last surface style among its references), or the values
//! of the named settings keys and the visible bits of the plan components,
//! with the style's last modifier and time.

use super::network::{aec_entity, typed};
use super::support::*;
use crate::classes::aec::civil::alignment::KeyValue;
use crate::classes::aec::civil::bits::Bits;
use crate::classes::aec::civil::style::{spans, MAJOR_INTERVAL, MINOR_INTERVAL};
use crate::error::DxfError;
use crate::types::Handle;
use crate::CadDocument;

const STYLE: &str = "AECC_SURFACE_STYLE";
/// The component lists of the plan and model directions, and the triangles
/// and elevations in them.
const PLAN: usize = 0;
const MODEL: usize = 1;
const TRIANGLES: usize = 1;
const ELEVATIONS: usize = 8;
/// How the elevation ranges are drawn: 1 solids, filled in plan and lying
/// at elevation 0 in a 3D view; 2 3D faces on the surface, of which a 2D
/// plan shows only the edges (plotted by Civil 3D 2027 both ways).
const ELEVATION_DISPLAY: u32 = 0x0D01_4802;
const SOLIDS: i32 = 1;
const FACES: i32 = 2;
/// The style's last modifier (a text) and the time of it (a FILETIME).
const MODIFIED_BY: u32 = 0x0400_1010;
const MODIFIED_AT: u32 = 0x1600_101F;

/// Whether `h` is a surface style: the collection that lists them has the
/// same class, but its owner is the style tree, not such a collection.
fn is_style(doc: &CadDocument, h: u64) -> bool {
    let of_class = |h: Handle| object(doc, h).filter(|o| o.dxf_name == STYLE);
    h != 0 && of_class(Handle::new(h)).is_some_and(|o| of_class(o.owner).is_some())
}

/// Where a surface's references hold its style.
fn style_at(doc: &CadDocument, refs: &[(u64, u8)]) -> Option<usize> {
    refs.iter().rposition(|r| is_style(doc, r.0))
}

/// The surface style of a surface (TIN, grid or volume); `None` for
/// anything else.
pub fn surface_style(doc: &CadDocument, surface: Handle) -> Option<Handle> {
    let a = aec_entity(doc, surface).filter(|a| a.dxf_name.starts_with("AECC_") && a.dxf_name.ends_with("_SURFACE"))?;
    let refs = a.typed_handles();
    Some(Handle::new(refs[style_at(doc, &refs)?].0))
}

/// Gives `surface` (TIN, grid or volume) the surface style `style` of the
/// drawing. Its geometry, definitions, analysis, name and layer stay.
pub fn set_surface_style(doc: &mut CadDocument, surface: Handle, style: Handle) -> Result<(), DxfError> {
    if !is_style(doc, style.value()) {
        return Err(invalid("not a surface style of the drawing"));
    }
    if surface_style(doc, surface).is_none() {
        return Err(invalid("not a surface with a style this crate reads"));
    }
    let at = aec_entity(doc, surface).and_then(|a| style_at(doc, &a.typed_handles())).ok_or_else(|| invalid("the surface's record does not read"))?;
    refer_to(doc, surface, at, style.value())
}

/// Writes the reference `at` of the civil object `entity` as `to`; every
/// other reference, value and text of its record stays.
pub(super) fn refer_to(doc: &mut CadDocument, entity: Handle, at: usize, to: u64) -> Result<(), DxfError> {
    let bad = || invalid("the object's record does not read");
    let a = aec_entity(doc, entity).ok_or_else(bad)?;
    let mut refs = a.typed_handles();
    let held = refs.get_mut(at).ok_or_else(bad)?;
    if held.0 == to {
        return Ok(());
    }
    held.0 = to;
    let (data, start, end) = a.main_stream().ok_or_else(bad)?;
    let body: Vec<bool> = (start..end).map(|p| data[p / 8] >> (7 - p % 8) & 1 == 1).collect();
    let (dxf, strings) = (a.dxf_name.clone(), a.decode().strings);
    let common = doc.get_entity(entity).ok_or_else(bad)?.common().clone();
    put_entity(doc, &dxf, common, |w| body.iter().for_each(|b| w.write_bit(*b)), Body { refs: refs.into_iter().map(typed).collect(), strings }).map(|_| ())
}

/// Sets the minor and major contour intervals of the surface style
/// `style` (every surface with the style follows), the last modifier
/// `user` at `now` (UTC seconds since 1970). The major interval is a whole
/// number of minor ones, so every major contour is also on a minor one.
pub fn set_surface_contour_intervals(doc: &mut CadDocument, style: Handle, minor: f64, major: f64, user: &str, now: f64) -> Result<(), DxfError> {
    if !(minor.is_finite() && minor > 0.0 && major.is_finite() && major > 0.0) {
        return Err(invalid("contour intervals are positive numbers"));
    }
    let times = major / minor;
    if times < 1.0 - 1e-9 || (times - times.round()).abs() > 1e-6 * times {
        return Err(invalid("the major contour interval is a whole number of minor intervals"));
    }
    edit_style(doc, style, &[(MINOR_INTERVAL, New::Double(minor)), (MAJOR_INTERVAL, New::Double(major))], &[], user, now)
}

/// Shows or hides components of the surface style `style` in plan, each by
/// its index in the plan list (0 points, 1 triangles, 2 border, 3 major
/// contours, 4 minor contours, ...), the last modifier `user` at `now`
/// (UTC seconds since 1970). Their colours, layers and linetypes stay.
pub fn set_surface_style_shown(doc: &mut CadDocument, style: Handle, shown: &[(usize, bool)], user: &str, now: f64) -> Result<(), DxfError> {
    edit_style(doc, style, &[], &shown.iter().map(|s| (PLAN, s.0, s.1)).collect::<Vec<_>>(), user, now)
}

/// Whether the surface style `style` draws its elevation ranges at the
/// surface's height in 3D views ([`set_surface_elevations_in_3d`]).
pub fn surface_elevations_in_3d(doc: &CadDocument, style: Handle) -> bool {
    let faces = || {
        let (data, start, end) = object(doc, style).filter(|_| is_style(doc, style.value()))?.main_stream()?;
        Some(spans(data, start, end)?.keys.iter().any(|k| k.0 == ELEVATION_DISPLAY && matches!(k.1, KeyValue::Long(FACES))))
    };
    faces().unwrap_or(false)
}

/// Draws the elevation ranges of the surface style `style` as faces at the
/// surface's height in 3D views, in place of its triangles (`on`), or as
/// the solids that fill a 2D plan, with the triangles in 3D again. The
/// application fills one of the two views: of the faces a 2D plan shows
/// the edges. The last modifier is `user` at `now` (UTC seconds since
/// 1970); the plan components stay.
pub fn set_surface_elevations_in_3d(doc: &mut CadDocument, style: Handle, on: bool, user: &str, now: f64) -> Result<(), DxfError> {
    let display = if on { FACES } else { SOLIDS };
    edit_style(doc, style, &[(ELEVATION_DISPLAY, New::Long(display))], &[(MODEL, TRIANGLES, !on), (MODEL, ELEVATIONS, on)], user, now)
}

/// A value of a style's record.
#[derive(Clone, Copy)]
pub(super) enum New {
    Long(i32),
    Short(i16),
    Byte(u8),
    Double(f64),
    Bit(bool),
    Time(u64),
}

/// `shown` is the component list, the index in it and whether it shows.
fn edit_style(doc: &mut CadDocument, style: Handle, values: &[(u32, New)], shown: &[(usize, usize, bool)], user: &str, now: f64) -> Result<(), DxfError> {
    let bad = || invalid("not a surface style this crate writes");
    let o = object(doc, style).filter(|_| is_style(doc, style.value())).ok_or_else(bad)?;
    let (data, start, end) = o.main_stream().ok_or_else(bad)?;
    let s = spans(data, start, end).ok_or_else(bad)?;

    // What replaces which bits of the record.
    let mut edits: Vec<(usize, usize, New)> = Vec::new();
    for &(key, value) in values {
        let k = s.keys.iter().find(|k| k.0 == key && matches!((&k.1, value), (KeyValue::Double(_), New::Double(_)) | (KeyValue::Long(_), New::Long(_)))).ok_or_else(|| invalid("the style does not hold this setting"))?;
        edits.push((k.2, k.3, value));
    }
    for &(list, index, visible) in shown {
        let c = s.components.iter().filter(|c| c.list == list).nth(index).ok_or_else(|| invalid("the style has no such component"))?;
        // index BL, tag 4 x BS, then the visible bit.
        let mut b = Bits::new(data, c.start, end);
        b.bit_long().ok_or_else(bad)?;
        for _ in 0..4 {
            b.bit_short().ok_or_else(bad)?;
        }
        edits.push((b.pos, b.pos + 1, New::Bit(visible)));
    }
    write_edits(doc, style, edits, &[], user, now)
}

/// Writes the style record `style` with `edits` in place of the bits they
/// name and `ref_edits` (a reference's place and its new handle), the last
/// modifier `user` at `now`; everything else of the record stays.
pub(super) fn write_edits(doc: &mut CadDocument, style: Handle, mut edits: Vec<(usize, usize, New)>, ref_edits: &[(usize, u64)], user: &str, now: f64) -> Result<(), DxfError> {
    let bad = || invalid("not a style this crate writes");
    let o = object(doc, style).ok_or_else(bad)?;
    let (data, start, end) = o.main_stream().ok_or_else(bad)?;
    let (_, fields, _) = fields_of(o).ok_or_else(bad)?;
    let s = spans(data, start, end).ok_or_else(bad)?;
    let mut refs = refs_of(o).ok_or_else(bad)?;
    for &(at, to) in ref_edits {
        refs.get_mut(at).ok_or_else(bad)?.1 = to;
    }
    let mut strings = o.decode().strings;
    if let Some(k) = s.keys.iter().find(|k| k.0 == MODIFIED_AT && k.3 >= k.2 + 64) {
        edits.push((k.2, k.2 + 64, New::Time(((now + 11_644_473_600.0) * 1e7).round() as u64)));
    }
    edits.sort_by_key(|e| e.0);
    if edits.windows(2).any(|e| e[0].1 > e[1].0) {
        return Err(invalid("a component is given twice"));
    }
    // The key texts follow the record's own: the name (a style listed under
    // a number has none) and the description.
    let mut b = Bits::new(data, fields, end);
    let own = if b.bit_long().ok_or_else(bad)? as u32 & 0x8000_0000 != 0 { 2 } else { 1 };
    if let Some(i) = s.keys.iter().filter(|k| k.0 >> 24 == 0x04).position(|k| k.0 == MODIFIED_BY) {
        *strings.get_mut(own + i).ok_or_else(bad)? = user.to_string();
    }
    let raw: Vec<bool> = (0..end).map(|p| data[p / 8] >> (7 - p % 8) & 1 == 1).collect();
    rewrite_object(
        doc,
        style,
        |w| {
            let mut at = fields;
            for (from, to, new) in &edits {
                raw[at..*from].iter().for_each(|b| w.write_bit(*b));
                match *new {
                    New::Long(v) => w.write_bit_long(v),
                    New::Short(v) => w.write_bit_short(v),
                    New::Byte(v) => bits(w, &format!("{v:08b}")),
                    New::Double(v) => w.write_bit_double(v),
                    New::Bit(v) => w.write_bit(v),
                    New::Time(t) => t.to_le_bytes().iter().for_each(|b| bits(w, &format!("{b:08b}"))),
                }
                at = *to;
            }
            raw[at..].iter().for_each(|b| w.write_bit(*b));
        },
        Body { refs, strings },
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::classes::aec::civil::create::{add_tin_surface, default_surface_style, duplicate_style};
    use crate::types::{DxfVersion, Vector3};

    const NOW: f64 = 1.8e9;

    fn drawing() -> (CadDocument, Handle, Handle) {
        let mut doc = CadDocument::new();
        doc.version = DxfVersion::AC1032;
        let p = |x: f64, y: f64, z: f64| Vector3::new(500_000.0 + x, 6_900_000.0 + y, z);
        let points = [p(0.0, 0.0, 10.0), p(50.0, 0.0, 12.0), p(50.0, 50.0, 15.0), p(0.0, 50.0, 11.0)];
        let a = add_tin_surface(&mut doc, "A", &points, None).unwrap();
        let b = add_tin_surface(&mut doc, "B", &points, None).unwrap();
        (doc, a, b)
    }

    fn back(doc: &CadDocument) -> CadDocument {
        let bytes = crate::io::dwg::DwgWriter::write_to_vec(doc).unwrap();
        crate::io::dwg::DwgReader::from_stream(std::io::Cursor::new(bytes)).read().unwrap()
    }

    fn body(doc: &CadDocument, h: Handle) -> (Vec<bool>, Vec<String>) {
        let a = aec_entity(doc, h).unwrap();
        let (data, start, end) = a.main_stream().unwrap();
        ((start..end).map(|p| data[p / 8] >> (7 - p % 8) & 1 == 1).collect(), a.decode().strings)
    }

    fn shown(doc: &CadDocument, style: Handle) -> Vec<bool> {
        let o = object(doc, style).unwrap();
        let (data, start, end) = o.main_stream().unwrap();
        spans(data, start, end).unwrap().components.iter().map(|c| c.visible).collect()
    }

    #[test]
    fn a_surface_takes_another_style_and_keeps_the_rest() {
        let (mut doc, a, b) = drawing();
        let first = surface_style(&doc, a).unwrap();
        assert_eq!(Some(first), default_surface_style(&doc));
        let second = duplicate_style(&mut doc, first, "Contours", "me", NOW).unwrap();
        let before = body(&doc, a);
        let triangles = |doc: &CadDocument| aec_entity(doc, a).unwrap().tin_surface().unwrap().visible_triangles().collect::<Vec<_>>();
        let drawn = triangles(&doc);
        assert_eq!(drawn.len(), 2);
        set_surface_style(&mut doc, a, second).unwrap();

        let doc = back(&doc);
        assert_eq!(surface_style(&doc, a), Some(second));
        assert_eq!(surface_style(&doc, b), Some(first), "the other surface keeps its style");
        assert_eq!(body(&doc, a), before);
        assert_eq!(triangles(&doc), drawn);
    }

    #[test]
    fn contour_intervals_change_in_one_style_only() {
        let (mut doc, a, _) = drawing();
        let first = surface_style(&doc, a).unwrap();
        let old = object(&doc, first).unwrap().surface_contour_intervals();
        let second = duplicate_style(&mut doc, first, "Contours", "me", NOW).unwrap();
        let parts = shown(&doc, second);
        set_surface_contour_intervals(&mut doc, second, 0.1, 0.5, "someone", NOW).unwrap();

        let doc = back(&doc);
        let style = object(&doc, second).unwrap();
        assert_eq!(style.surface_contour_intervals(), Some((0.1, 0.5)));
        assert_eq!(shown(&doc, second), parts);
        assert_eq!(style.decode().strings.iter().filter(|s| *s == "someone").count(), 1);
        assert_eq!(style.decode().strings[0], "Contours");
        assert_eq!(object(&doc, first).unwrap().surface_contour_intervals(), old);
    }

    #[test]
    fn plan_components_are_shown_and_hidden() {
        let (mut doc, a, _) = drawing();
        let style = surface_style(&doc, a).unwrap();
        let (before, intervals) = (shown(&doc, style), object(&doc, style).unwrap().surface_contour_intervals());
        set_surface_style_shown(&mut doc, style, &[(4, true), (1, true), (2, false)], "me", NOW).unwrap();

        let doc = back(&doc);
        let mut want = before;
        (want[1], want[2], want[4]) = (true, false, true);
        assert_eq!(shown(&doc, style), want);
        assert_eq!(object(&doc, style).unwrap().surface_contour_intervals(), intervals);
    }

    #[test]
    fn elevations_take_the_surfaces_height_in_3d_and_give_it_back() {
        let (mut doc, a, _) = drawing();
        let style = surface_style(&doc, a).unwrap();
        let before = shown(&doc, style);
        let model = {
            let (data, start, end) = object(&doc, style).unwrap().main_stream().unwrap();
            spans(data, start, end).unwrap().components.iter().position(|c| c.list == MODEL).unwrap()
        };
        assert!(before[model + TRIANGLES] && !before[model + ELEVATIONS] && !surface_elevations_in_3d(&doc, style));
        set_surface_elevations_in_3d(&mut doc, style, true, "me", NOW).unwrap();
        let mut doc = back(&doc);
        let mut want = before.clone();
        (want[model + TRIANGLES], want[model + ELEVATIONS]) = (false, true);
        assert_eq!(shown(&doc, style), want);
        assert!(surface_elevations_in_3d(&doc, style));
        set_surface_elevations_in_3d(&mut doc, style, false, "me", NOW).unwrap();
        let doc = back(&doc);
        assert_eq!(shown(&doc, style), before);
        assert!(!surface_elevations_in_3d(&doc, style));
    }

    #[test]
    fn wrong_requests_change_nothing() {
        let (mut doc, a, b) = drawing();
        let style = surface_style(&doc, a).unwrap();
        let record = object(&doc, style).unwrap().clone();
        for (minor, major) in [(0.0, 5.0), (1.0, -5.0), (f64::NAN, 5.0), (2.0, 5.0), (5.0, 1.0)] {
            assert!(set_surface_contour_intervals(&mut doc, style, minor, major, "me", NOW).is_err(), "{minor} {major}");
        }
        assert!(set_surface_style_shown(&mut doc, style, &[(999, true)], "me", NOW).is_err());
        assert!(set_surface_style_shown(&mut doc, style, &[(1, true), (1, false)], "me", NOW).is_err());
        let collection = record.owner;
        assert!(set_surface_style(&mut doc, a, collection).is_err(), "the collection of the styles is no style");
        assert!(set_surface_contour_intervals(&mut doc, collection, 1.0, 5.0, "me", NOW).is_err());
        assert!(set_surface_style(&mut doc, a, b).is_err(), "a surface is no style");
        assert!(set_surface_style(&mut doc, style, style).is_err(), "a style is no surface");
        assert!(set_surface_contour_intervals(&mut doc, a, 1.0, 5.0, "me", NOW).is_err());
        assert_eq!(object(&doc, style).unwrap().raw_dwg_data, record.raw_dwg_data);
        assert_eq!(surface_style(&doc, a), Some(style));
    }
}
