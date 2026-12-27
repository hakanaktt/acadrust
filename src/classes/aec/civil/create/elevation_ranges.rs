//! A TIN surface's elevation analysis ranges (the Analysis tab of Civil
//! 3D's surface properties): written into the surface's record in place,
//! and kept when an edit rewrites the record. What each range measures
//! comes from the caller.

use super::network::{aec_entity, typed};
use super::support::{invalid, put_entity, Body};
use crate::classes::aec::civil::{tin, TinElevationRange};
use crate::error::DxfError;
use crate::io::dwg::dwg_stream_writers::DwgMergedWriter;
use crate::types::Handle;
use crate::CadDocument;

/// The most ranges the record's count holds as it is read here.
pub const MAX_ELEVATION_RANGES: usize = 63;

/// The ranges block (see `tin::elevation_ranges`). Each range also holds
/// two texts and two hard pointers (null in every sample).
fn write_ranges(w: &mut DwgMergedWriter, ranges: &[TinElevationRange]) {
    w.write_2bits(0);
    for k in (0..6).rev() {
        w.write_bit(ranges.len() >> k & 1 == 1);
    }
    for m in ranges {
        w.write_2bits(2);
        w.write_bit_long(m.color_word as i32);
        w.write_byte(0);
        for v in [m.min_elevation, m.max_elevation, m.area_2d, m.area_3d] {
            w.write_bit_double(v);
        }
        for v in m.extents {
            w.write_raw_double(v);
        }
        w.write_bit_long(m.triangles);
        w.write_bit_double(0.0);
        w.write_bit_double(m.volume);
        for _ in 0..2 {
            w.write_bit_short(0);
            w.write_bit_long(i32::from_le_bytes([0xFF, 0, 0, 0xC3]));
            w.write_byte(0);
        }
        for _ in 0..3 {
            w.write_bit_short(-2);
        }
        w.write_bit_long(0);
        w.write_bit_long(0);
    }
    w.write_2bits(0);
    for _ in 0..3 {
        w.write_byte(0);
    }
}

/// Gives a TIN surface the elevation analysis `ranges`, in order and with
/// their values as given, in place of the ones it has; an empty list
/// removes the analysis. The geometry, definitions, name, style and layer
/// stay. The surface shows the ranges when its style shows the elevations
/// component.
///
/// Refused, with nothing changed: not a TIN surface whose definitions and
/// texts this crate reads; more than [`MAX_ELEVATION_RANGES`]; a range
/// whose maximum is not above its minimum, or whose color is not an index
/// or a true color (see [`TinElevationRange::word_of`]).
pub fn set_surface_elevation_ranges(doc: &mut CadDocument, surface: Handle, ranges: &[TinElevationRange]) -> Result<(), DxfError> {
    if ranges.len() > MAX_ELEVATION_RANGES {
        return Err(invalid("a surface holds at most 63 elevation ranges"));
    }
    if ranges.iter().any(|r| !(r.min_elevation.is_finite() && r.max_elevation.is_finite() && r.min_elevation < r.max_elevation)) {
        return Err(invalid("an elevation range's maximum is above its minimum"));
    }
    if ranges.iter().any(|r| r.color().and_then(TinElevationRange::word_of) != Some(r.color_word)) {
        return Err(invalid("an elevation range's color is an index or a true color"));
    }
    put_ranges(doc, surface, ranges)
}

/// [`set_surface_elevation_ranges`] with ranges a record held: written as
/// they are.
pub(super) fn put_ranges(doc: &mut CadDocument, surface: Handle, ranges: &[TinElevationRange]) -> Result<(), DxfError> {
    let bad = || invalid("not a TIN surface whose definitions this crate reads");
    let a = aec_entity(doc, surface).filter(|a| a.dxf_name == "AECC_TIN_SURFACE").ok_or_else(bad)?;
    let (data, start, end) = a.main_stream().ok_or_else(bad)?;
    let found = tin::definitions(data, start, end).ok_or_else(bad)?;
    let (from, to) = found.ranges_at.ok_or_else(bad)?;
    let texts: usize = found.list.iter().map(crate::classes::aec::civil::TinDefinition::text_count).sum();
    let mut strings = a.decode().strings;
    // The ranges' texts follow the definitions' (see `surface_name`).
    let held = texts + 2 * found.ranges.len();
    let first = match strings.len().checked_sub(held) {
        Some(6) => 3 + texts,
        Some(5) => 2 + texts,
        _ => return Err(bad()),
    };
    // Labels as the application makes them: the minimum, with the unit of
    // a metric drawing.
    let unit = if doc.header.insertion_units == 6 { "m" } else { "" };
    let labels = ranges.iter().flat_map(|r| [format!("{:.3}{unit}", r.min_elevation), "ANSI31".to_string()]);
    strings.splice(first..first + 2 * found.ranges.len(), labels);
    let bit = |p: usize| data[p / 8] >> (7 - p % 8) & 1 == 1;
    let (before, after): (Vec<bool>, Vec<bool>) = ((start..from).map(bit).collect(), (to..end).map(bit).collect());
    // The references end with two per range, one more null and the style.
    let mut refs = a.typed_handles();
    let held = 2 * found.ranges.len();
    let at = refs.len().checked_sub(2 + held).filter(|at| refs[*at..*at + held].iter().all(|r| r.0 == 0)).ok_or_else(bad)?;
    refs.splice(at..at + held, std::iter::repeat_n((0, 5), 2 * ranges.len()));
    let refs = refs.into_iter().map(typed).collect();
    let old = doc.get_entity(surface).ok_or_else(bad)?.clone();
    let name = a.surface_name();
    put_entity(
        doc,
        "AECC_TIN_SURFACE",
        old.common().clone(),
        |w| {
            before.iter().for_each(|b| w.write_bit(*b));
            write_ranges(w, ranges);
            after.iter().for_each(|b| w.write_bit(*b));
        },
        Body { refs, strings },
    )?;
    // The record reads back as meant, or the surface stays as it was.
    let reads = aec_entity(doc, surface).is_some_and(|a| a.tin_elevation_ranges().is_some_and(|r| r.len() == ranges.len()) && a.surface_name() == name && a.tin_surface().is_some());
    if !reads {
        if let Some(slot) = doc.get_entity_mut(surface) {
            *slot = old;
        }
        return Err(bad());
    }
    Ok(())
}

/// The analysis of `surface`, to give back once a rebuild has rewritten
/// its record.
pub(super) fn kept_ranges(doc: &CadDocument, surface: Handle) -> Vec<TinElevationRange> {
    aec_entity(doc, surface).and_then(|a| a.tin_elevation_ranges()).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::classes::aec::civil::{add_tin_surface_edit, add_tin_surface_with_properties, rebuild_tin_surface, SurfaceProperties, TinDefinition, TinOperation};
    use crate::types::{Color, Vector3};

    const E: f64 = 500_000.0;
    const N: f64 = 6_900_000.0;

    /// A 40 x 20 plane rising 1 in 10 to the east from 10.
    fn doc() -> (CadDocument, Handle) {
        let mut doc = CadDocument::new();
        doc.header.insertion_units = 6;
        let mut points = Vec::new();
        for i in 0..5 {
            for j in 0..3 {
                let x = f64::from(i) * 10.0;
                points.push(Vector3::new(E + x, N + f64::from(j) * 10.0, 10.0 + x / 10.0));
            }
        }
        let definition = TinDefinition { operation: TinOperation::AddPoints(points), id: [0; 16], texts: Vec::new(), sources: Vec::new() };
        let props = SurfaceProperties { name: "Plane".into(), ..SurfaceProperties::default() };
        let h = add_tin_surface_with_properties(&mut doc, &props, &[definition], true).unwrap();
        (doc, h)
    }

    /// A range with values of its own, to find again in the record.
    fn range(color: Color, low: f64, high: f64) -> TinElevationRange {
        TinElevationRange {
            color_word: TinElevationRange::word_of(color).unwrap_or(0xC000_0000),
            min_elevation: low,
            max_elevation: high,
            area_2d: 10.0 * low,
            area_3d: 10.0 * high,
            extents: [E, N, E + low, N + high],
            triangles: low as i32,
            volume: low + high,
        }
    }

    fn ranges(doc: &CadDocument, h: Handle) -> Vec<TinElevationRange> {
        aec_entity(doc, h).unwrap().tin_elevation_ranges().unwrap()
    }

    #[test]
    fn ranges_are_written_replaced_and_removed() {
        let (mut doc, h) = doc();
        let red = Color::Index(1);
        let blue = Color::Rgb { r: 0, g: 0, b: 200 };
        let set = [range(blue, 10.0, 11.5), range(red, 11.5, 14.0)];
        set_surface_elevation_ranges(&mut doc, h, &set).unwrap();
        let got = ranges(&doc, h);
        assert_eq!(got, set);
        assert_eq!((got[0].color(), got[1].color()), (Some(blue), Some(red)));
        let a = aec_entity(&doc, h).unwrap();
        assert_eq!(a.surface_name().as_deref(), Some("Plane"));
        assert!(a.decode().strings.contains(&"11.500m".to_string()));
        assert_eq!(a.tin_definitions().unwrap().0.len(), 1);
        // Through a file.
        let bytes = crate::io::dwg::DwgWriter::write_to_vec(&doc).unwrap();
        let back = crate::io::dwg::DwgReader::from_stream(std::io::Cursor::new(bytes)).read().unwrap();
        assert_eq!(ranges(&back, h), got);
        // As many as the record holds, then none.
        let many: Vec<_> = (0..63).map(|k: u8| range(Color::Index(1 + k), 10.0 + f64::from(k) * 0.05, 10.05 + f64::from(k) * 0.05)).collect();
        set_surface_elevation_ranges(&mut doc, h, &many).unwrap();
        assert_eq!(ranges(&doc, h).len(), 63);
        set_surface_elevation_ranges(&mut doc, h, &[]).unwrap();
        assert!(ranges(&doc, h).is_empty());
        assert_eq!(aec_entity(&doc, h).unwrap().surface_name().as_deref(), Some("Plane"));
    }

    /// Each range holds two references, null here, before the one null every
    /// surface has and its style. With too few the application reads the
    /// style as missing, or gives the surface up as a proxy.
    #[test]
    fn each_range_brings_its_two_references() {
        let (mut doc, h) = doc();
        let links = |doc: &CadDocument| aec_entity(doc, h).unwrap().typed_handles();
        let none = links(&doc);
        for n in [2usize, 8, 9, 63, 1, 0] {
            let set: Vec<_> = (0..n).map(|k| range(Color::Index(1), 10.0 + k as f64 * 0.05, 10.05 + k as f64 * 0.05)).collect();
            set_surface_elevation_ranges(&mut doc, h, &set).unwrap();
            let got = links(&doc);
            assert_eq!(got.len(), none.len() + 2 * n);
            let style = none.len() - 1;
            assert_eq!(got[..style], none[..style]);
            assert!(got[style..style + 2 * n].iter().all(|r| *r == (0, 5)));
            assert_eq!(got.last(), none.last());
        }
    }

    /// The values stay as they were given: what a changed surface measures
    /// is the caller's to work out and write.
    #[test]
    fn an_edit_and_a_rebuild_keep_the_analysis() {
        let (mut doc, h) = doc();
        let set = [range(Color::Index(5), 10.0, 12.0), range(Color::Index(1), 12.0, 14.0)];
        set_surface_elevation_ranges(&mut doc, h, &set).unwrap();
        add_tin_surface_edit(&mut doc, h, TinOperation::Raise(1.0)).unwrap();
        assert_eq!(ranges(&doc, h), set);
        rebuild_tin_surface(&mut doc, h).unwrap();
        assert_eq!(ranges(&doc, h), set);
    }

    #[test]
    fn bad_ranges_change_nothing() {
        let (mut doc, h) = doc();
        let one = range(Color::Index(1), 10.0, 12.0);
        for bad in [vec![range(Color::Index(1), 12.0, 12.0)], vec![range(Color::ByLayer, 10.0, 12.0)], vec![one.clone(); 64], vec![range(Color::Index(1), f64::NAN, 12.0)]] {
            assert!(set_surface_elevation_ranges(&mut doc, h, &bad).is_err());
        }
        assert!(ranges(&doc, h).is_empty());
        assert!(set_surface_elevation_ranges(&mut doc, Handle::new(1), &[one]).is_err());
    }
}
