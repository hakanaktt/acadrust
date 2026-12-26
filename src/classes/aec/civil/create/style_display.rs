//! How a style draws its object, changed in place: each component of its
//! component lists (plan, model, profile, section) and, for a point or
//! marker style, its marker. Only the named values change; the record keeps
//! every other bit, reference and text, and takes its last modifier and
//! time.

use super::parcel_style::{color_word, ParcelStyleComponent};
use super::support::*;
use super::surface_style::{write_edits, New};
use crate::classes::aec::civil::bits::Bits;
use crate::classes::aec::civil::style::spans;
use crate::error::DxfError;
use crate::types::{Color, Handle};
use crate::CadDocument;

/// The styles that hold a marker after their component lists.
const MARKED: [&str; 2] = ["AECC_POINT_STYLE", "AECC_ROADWAYMARKER_STYLE"];

/// The components of a style by list (0 plan, 1 model, 2 profile,
/// 3 section, then hatch lists), and its marker's kind and size.
#[derive(Debug, Clone, PartialEq)]
pub struct StyleDisplay {
    pub lists: Vec<Vec<ParcelStyleComponent>>,
    /// The custom marker (0 dot, 1 blank, 2 plus, 3 x, 4 vertical line,
    /// plus 32 for a circle and 64 for a square around it) and its size.
    pub marker: Option<(u32, f64)>,
}

/// New values of one component; `None` keeps the value.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct StyleComponentEdit {
    pub list: usize,
    pub index: usize,
    pub visible: Option<bool>,
    pub color: Option<Color>,
    pub layer: Option<Handle>,
    pub linetype: Option<Handle>,
    /// Lineweight in 0.01 mm; -1 ByLayer, -2 ByBlock, -3 default.
    pub lineweight: Option<i16>,
    pub linetype_scale: Option<f64>,
}

/// New values of a style; `None` keeps the value.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct StyleDisplayEdit {
    pub components: Vec<StyleComponentEdit>,
    pub marker_kind: Option<u32>,
    /// The marker's size in the units its style sizes it by.
    pub marker_size: Option<f64>,
}

/// The components of the style `style` and its marker; `None` for a record
/// that is no style, or one this crate cannot read.
pub fn style_display(doc: &CadDocument, style: Handle) -> Option<StyleDisplay> {
    let o = object(doc, style)?;
    let (data, start, end) = o.main_stream()?;
    let s = spans(data, start, end)?;
    let handles = o.decode().handles;
    let mut lists: Vec<Vec<ParcelStyleComponent>> = Vec::new();
    for (k, c) in s.components.iter().enumerate() {
        let r = handles.get(s.refs + 3 * k..s.refs + 3 * k + 3)?;
        if lists.len() <= c.list {
            lists.resize(c.list + 1, Vec::new());
        }
        lists.get_mut(c.list)?.push(ParcelStyleComponent { visible: c.visible, color: c.color, layer: Handle::new(r[0]), linetype: Handle::new(r[1]), lineweight: c.lineweight, linetype_scale: c.linetype_scale });
    }
    let marker = if MARKED.contains(&o.dxf_name.as_str()) { o.marker().map(|m| (m.kind, m.size)) } else { None };
    Some(StyleDisplay { lists, marker })
}

/// Writes `edit` to the style `style`, one its collection lists (every
/// object in the style follows), the last modifier `user` at `now` (UTC
/// seconds since 1970). A marker given a kind is a custom marker. Refused
/// as a whole for a component the style does not have or one given twice, a
/// layer or linetype that is not the drawing's, and a value out of range.
pub fn set_style_display(doc: &mut CadDocument, style: Handle, edit: &StyleDisplayEdit, user: &str, now: f64) -> Result<(), DxfError> {
    let bad = || invalid("not a style this crate writes");
    let o = object(doc, style).ok_or_else(bad)?;
    // The collection of a kind's styles has their class too, but its owner
    // is the style tree.
    object(doc, o.owner).filter(|c| c.dxf_name == o.dxf_name).ok_or_else(bad)?;
    let (data, start, end) = o.main_stream().ok_or_else(bad)?;
    let s = spans(data, start, end).ok_or_else(bad)?;
    let (mut edits, mut refs) = (Vec::new(), Vec::new());
    for (n, c) in edit.components.iter().enumerate() {
        if edit.components[..n].iter().any(|b| (b.list, b.index) == (c.list, c.index)) {
            return Err(invalid("a component is given twice"));
        }
        if c.layer.is_some_and(|h| !doc.layers.iter().any(|l| l.handle == h)) {
            return Err(invalid("the layer is not one of the drawing's"));
        }
        if c.linetype.is_some_and(|h| !doc.line_types.iter().any(|l| l.handle == h)) {
            return Err(invalid("the linetype is not one of the drawing's"));
        }
        if c.lineweight.is_some_and(|w| !(-3..=211).contains(&w)) {
            return Err(invalid("a lineweight is 0 to 211 hundredths of a millimetre, or -1 to -3"));
        }
        if c.linetype_scale.is_some_and(|v| !(v.is_finite() && v > 0.0)) {
            return Err(invalid("a linetype scale is a positive number"));
        }
        let (k, at) = s.components.iter().enumerate().filter(|(_, x)| x.list == c.list).nth(c.index).ok_or_else(|| invalid("the style has no such component"))?;
        // index BL, tag 4 x BS, B visible, BS, BL color, RC, BS lineweight,
        // BD linetype scale.
        let mut b = Bits::new(data, at.start, end);
        b.bit_long().ok_or_else(bad)?;
        for _ in 0..4 {
            b.bit_short().ok_or_else(bad)?;
        }
        let from = b.pos;
        b.bit().ok_or_else(bad)?;
        edits.extend(c.visible.map(|v| (from, b.pos, New::Bit(v))));
        b.bit_short().ok_or_else(bad)?;
        let from = b.pos;
        b.bit_long().ok_or_else(bad)?;
        edits.extend(c.color.map(|v| (from, b.pos, New::Long(color_word(v) as i32))));
        b.raw_short_byte().ok_or_else(bad)?;
        let from = b.pos;
        b.bit_short().ok_or_else(bad)?;
        edits.extend(c.lineweight.map(|v| (from, b.pos, New::Short(v))));
        let from = b.pos;
        b.bit_double().ok_or_else(bad)?;
        edits.extend(c.linetype_scale.map(|v| (from, b.pos, New::Double(v))));
        refs.extend(c.layer.map(|h| (s.refs + 3 * k, h.value())));
        refs.extend(c.linetype.map(|h| (s.refs + 3 * k + 1, h.value())));
    }
    if edit.marker_kind.is_some() || edit.marker_size.is_some() {
        if !MARKED.contains(&o.dxf_name.as_str()) {
            return Err(invalid("the style has no marker"));
        }
        if edit.marker_kind.is_some_and(|k| k & !0x67 != 0 || k & 7 > 4) {
            return Err(invalid("a marker is 0 to 4, plus 32 for a circle and 64 for a square"));
        }
        if edit.marker_size.is_some_and(|v| !(v.is_finite() && v > 0.0)) {
            return Err(invalid("a marker's size is a positive number"));
        }
        // After the lists: BS kind, BD rotation, BD size, RC size type,
        // RC marker type (1 the custom marker).
        let mut b = Bits::new(data, s.end, end);
        let from = b.pos;
        b.bit_short().ok_or_else(bad)?;
        edits.extend(edit.marker_kind.map(|k| (from, b.pos, New::Short(k as i16))));
        b.bit_double().ok_or_else(bad)?;
        let from = b.pos;
        b.bit_double().ok_or_else(bad)?;
        edits.extend(edit.marker_size.map(|v| (from, b.pos, New::Double(v))));
        b.raw_short_byte().ok_or_else(bad)?;
        let from = b.pos;
        b.raw_short_byte().ok_or_else(bad)?;
        edits.extend(edit.marker_kind.map(|_| (from, b.pos, New::Byte(1))));
    }
    write_edits(doc, style, edits, &refs, user, now)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::classes::aec::civil::create::{add_alignment, add_cogo_points, add_profile, add_tin_surface, alignment_style, duplicate_style, profile_style, set_surface_style_shown, surface_style};
    use crate::tables::Layer;
    use crate::types::{DxfVersion, Vector2, Vector3};

    const NOW: f64 = 1.8e9;

    fn back(doc: &CadDocument) -> CadDocument {
        let bytes = crate::io::dwg::DwgWriter::write_to_vec(doc).unwrap();
        crate::io::dwg::DwgReader::from_stream(std::io::Cursor::new(bytes)).read().unwrap()
    }

    fn drawing() -> (CadDocument, Vec<Handle>) {
        let mut doc = CadDocument::new();
        doc.version = DxfVersion::AC1032;
        let mut layer = Layer::new("ROAD");
        layer.handle = doc.allocate_handle();
        doc.layers.add(layer).unwrap();
        let al = add_alignment(&mut doc, "A", &[Vector2::new(0.0, 0.0), Vector2::new(100.0, 0.0)], None).unwrap();
        let pr = add_profile(&mut doc, al, "P", &[Vector2::new(0.0, 1.0), Vector2::new(100.0, 2.0)], &[], None).unwrap();
        let p = |x, y, z| Vector3::new(x, y, z);
        let su = add_tin_surface(&mut doc, "S", &[p(0.0, 0.0, 1.0), p(9.0, 0.0, 2.0), p(9.0, 9.0, 3.0)], None).unwrap();
        let styles = vec![alignment_style(&doc, al).unwrap(), profile_style(&doc, pr).unwrap(), surface_style(&doc, su).unwrap()];
        (doc, styles)
    }

    /// Default styles (listed under a number, without a name text) and named
    /// copies alike.
    #[test]
    fn a_component_takes_new_values_and_the_rest_stays() {
        let (mut doc, mut styles) = drawing();
        for k in 0..styles.len() {
            styles.push(duplicate_style(&mut doc, styles[k], "Copy", "me", NOW).unwrap());
        }
        let layer = doc.layers.get("ROAD").unwrap().handle;
        let linetype = doc.line_types.get("ByLayer").unwrap().handle;
        for style in styles {
            let before = style_display(&doc, style).unwrap();
            let texts = object(&doc, style).unwrap().decode().strings;
            // An alignment and a surface draw in plan, a profile in profile.
            let mut filled = before.lists.iter().enumerate().filter(|(_, l)| !l.is_empty()).map(|(k, l)| (k, l.len() - 1));
            let (list, index) = filled.next().unwrap();
            let other = filled.next();
            let old = before.lists[list][index];
            let edit = StyleComponentEdit { list, index, visible: Some(!old.visible), color: Some(Color::from_index(30)), layer: Some(layer), linetype: Some(linetype), lineweight: Some(35), linetype_scale: Some(2.5) };
            let color = Color::Rgb { r: 1, g: 2, b: 3 };
            let components = other.map(|(list, index)| StyleComponentEdit { list, index, color: Some(color), ..Default::default() }).into_iter().chain([edit]).collect();
            set_style_display(&mut doc, style, &StyleDisplayEdit { components, ..Default::default() }, "someone", NOW).unwrap();

            let doc = back(&doc);
            let mut want = before.clone();
            want.lists[list][index] = ParcelStyleComponent { visible: !old.visible, color: Color::from_index(30), layer, linetype, lineweight: 35, linetype_scale: 2.5 };
            if let Some((list, index)) = other {
                want.lists[list][index].color = color;
            }
            assert_eq!(style_display(&doc, style).unwrap(), want);
            let now = object(&doc, style).unwrap().decode().strings;
            let changed: Vec<_> = texts.iter().zip(&now).filter(|(a, b)| a != b).map(|(_, b)| b.as_str()).collect();
            assert_eq!((now.len(), changed), (texts.len(), vec!["someone"]), "only the last modifier's text changes");
        }
    }

    /// Hiding a component this way writes the record the surface edit does.
    #[test]
    fn a_hidden_surface_component_is_the_surface_edits_record() {
        let (mut one, styles) = drawing();
        let style = styles[2];
        let mut two = one.clone();
        set_surface_style_shown(&mut one, style, &[(1, false)], "me", NOW).unwrap();
        let hide = StyleComponentEdit { index: 1, visible: Some(false), ..Default::default() };
        set_style_display(&mut two, style, &StyleDisplayEdit { components: vec![hide], ..Default::default() }, "me", NOW).unwrap();
        assert_eq!(object(&one, style), object(&two, style));
    }

    #[test]
    fn a_point_style_takes_another_marker() {
        let mut doc = CadDocument::new();
        doc.version = DxfVersion::AC1032;
        add_cogo_points(&mut doc, &[(None, Vector3::new(1.0, 2.0, 3.0), Some("P"))], None).unwrap();
        let style = doc.objects.iter().find(|(h, o)| matches!(o, crate::objects::ObjectType::Civil(a) if a.dxf_name == "AECC_POINT_STYLE" && object(&doc, a.owner).is_some_and(|c| c.dxf_name == "AECC_POINT_STYLE") && **h != a.owner)).map(|(h, _)| *h).unwrap();
        let before = style_display(&doc, style).unwrap();
        set_style_display(&mut doc, style, &StyleDisplayEdit { marker_kind: Some(2 + 32), marker_size: Some(0.005), ..Default::default() }, "me", NOW).unwrap();
        let doc = back(&doc);
        assert_eq!(style_display(&doc, style).unwrap(), StyleDisplay { marker: Some((34, 0.005)), ..before });
    }

    #[test]
    fn wrong_edits_change_nothing() {
        let (mut doc, styles) = drawing();
        let style = styles[0];
        let record = object(&doc, style).unwrap().clone();
        let collection = record.owner;
        let one = |c: StyleComponentEdit| StyleDisplayEdit { components: vec![c], ..Default::default() };
        let c = StyleComponentEdit::default();
        for edit in [
            one(StyleComponentEdit { index: 999, visible: Some(true), ..c }),
            one(StyleComponentEdit { layer: Some(style), ..c }),
            one(StyleComponentEdit { linetype: Some(style), ..c }),
            one(StyleComponentEdit { lineweight: Some(-4), ..c }),
            one(StyleComponentEdit { linetype_scale: Some(0.0), ..c }),
            StyleDisplayEdit { components: vec![c, c], ..Default::default() },
            StyleDisplayEdit { marker_size: Some(1.0), ..Default::default() },
        ] {
            assert!(set_style_display(&mut doc, style, &edit, "me", NOW).is_err(), "{edit:?}");
        }
        assert!(set_style_display(&mut doc, collection, &one(c), "me", NOW).is_err(), "the collection is no style");
        assert_eq!(object(&doc, style), Some(&record));
    }
}
