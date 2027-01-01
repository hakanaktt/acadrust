//! Sections a sample line cuts through a surface or a corridor surface
//! (`AECC_SECTION`, `AECC_SECTION_CORRIDOR`).
//!
//! ```text
//! BL 80, 0, 80, 80, 0, BL, BL, 2 bits, GUID, 2 bits
//! 4 x 3BD frame: origin, then the offset, elevation and normal axes
//! BL n, n x { RC flags, BD offset, BD elevation, BL }
//! BL m, m x { RC flags, BL from point, BL to point, BL }
//! ```
//!
//! A surface section links each point to the next: the record stores the
//! full `(i, i + 1)` chain, the links touching the points beyond the
//! section's swath included — the extension points where the sampling ran
//! past `LeftOffset`/`RightOffset` to the sample line's edge. The
//! application's live `SectionPoints` getter omits exactly those
//! swath-edge links (`SegmentTo` reads -1 there); this reader keeps the
//! stored form (the live gate of 2026-11-29 over the nine section
//! carriers: 110,364 coordinates bit-exact, and of the 52,486 links every
//! omitted one touches an out-of-swath point and every reported one stays
//! inside it — zero counterexamples). A corridor section's record stores
//! no point or link geometry at all (`BL 0, BL 0`), matching the live
//! getter's empty collection; the code data after the links is unmapped.
//!
//! A section view (`AECC_GRAPH_SECTION_VIEW`) has the profile view's
//! graph layout (see [`super::profile`]) with shorter band records:
//!
//! ```text
//! graph head, 3BD origin, 10 BD, RC n, n x 5 bits, BL m, m x record, 1 bit,
//! 3BD origin, BL, BL, 3 x 3BD range (min, centre, max), 3 x 3BD,
//! BL, BL byte count + UTF-16 title, BL 0, 7 x BD, 6 x BL,
//! 3BD origin, 4 x BD, BD vertical scale
//! record: BD gap to the view (0 in most samples, where it reads like
//!   `BL 0`), BL, BL, BL, BD, BL index, BD, BD
//! ```
//!
//! A mass haul view (`AECC_MASS_HAUL_VIEW`) has the same layout, with
//! stations for offsets and volumes for elevations; its origin is the
//! lowest station at volume 0 and keeps the view's elevation.

use super::bits::Bits;
use crate::types::Vector2;

/// Points of a section in its (offset, elevation) frame and the point pairs
/// it links.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct SectionGeometry {
    pub points: Vec<Vector2>,
    pub links: Vec<(u32, u32)>,
}

/// A mass haul view's frame: where it draws stations and volumes.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct MassHaulViewFrame {
    /// Drawing position of (`station_min`, volume 0).
    pub origin: Vector2,
    pub station_min: f64,
    pub station_max: f64,
    pub volume_min: f64,
    pub volume_max: f64,
    /// Drawing units per volume unit.
    pub vertical_scale: f64,
}

impl MassHaulViewFrame {
    /// Drawing position of a station and volume.
    pub fn to_drawing(&self, station: f64, volume: f64) -> Vector2 {
        Vector2::new(
            self.origin.x + station - self.station_min,
            self.origin.y + volume * self.vertical_scale,
        )
    }
}

pub(super) fn mass_haul_view_frame(data: &[u8], start: usize, end: usize) -> Option<MassHaulViewFrame> {
    let f = view_frame(data, start, end)?;
    Some(MassHaulViewFrame {
        origin: f.origin,
        station_min: f.offset_min,
        station_max: f.offset_max,
        volume_min: f.elevation_min,
        volume_max: f.elevation_max,
        vertical_scale: f.vertical_scale,
    })
}

/// Stations and volumes of a mass haul line (`AECC_MASSHAULLINE`): its
/// balance curve, read by the record's fields:
///
/// ```text
/// BL 80, 0, 80, 80, 0, BL, BL, 2 bits, BL 0, GUID, 2 bits, GUID,
/// 127 bits, BD, BL 1, BL 0, BL n, n x 3BD (station, volume, 0)
/// ```
///
/// The first GUID is all zero bits in a line the wizard made and all one
/// bits in the tutorial's line; the BD is 300 and 500 in the two. The
/// tutorial's first BL is 268590852; the second read 1073775415 in the
/// shipped file and 1082132272 after the application resaved the record,
/// and 1082168083 in the wizard's fresh line (2026-11-27) — the word is
/// per-record and unnamed; the create path writes the fresh line's value
/// and the application rewrites it on its first save
/// ([`super::create::mass_haul`]).
///
/// After the curve the record carries its derived display data, mapped from
/// the tutorial's record (2026-11-26, re-walked bit-exact): a vertex table
/// (BL 131, BD 0.0, 131 x (BL, BL) identity rows, last (131, 132)), a
/// bit-verbatim copy of the whole curve record (the 132-vertex drawn line),
/// a second copy of the table with last row (131, 166), then exactly 166
/// (station, volume, 0) triplets — the free-haul construction drawn from the
/// curve and the head BD: the curve's points; its linear zero crossings;
/// the curve shifted +BD (a point's station + BD with that point's volume);
/// the stations where the curve meets its shift (curve(x) = curve(x + BD),
/// here 214.936…, 605.953…, and at the local-minimum ordinate); baseline
/// points at the crossings. A byte index map then re-samples those 166
/// vertices for display, and smaller paths (connectors, closing runs) reuse
/// the same vertices. The wizard's fresh line stores the same head, tables
/// and an empty polyline #2 (last row (131, 0)) with no construction at
/// all — that create-path form is what [`super::create::mass_haul`] writes
/// (2026-11-27, adopt-verified). The update path's construction is not
/// writable yet: the application's derived stations differ from any
/// interpolation of the stored curve by 1-2 ULP (38.5931834845066
/// recorded, 38.59318348450661 from the natural formulas), and the vertex
/// order, the resampling step and the smaller paths' composition are
/// unnamed.
///
/// A record the Mass Haul Balancing save rewrote (one balance point moved,
/// 2026-12-08 capture) decodes as none: its head inserts the balance
/// save's stamp — `[2 bits 01][BL 2][135 opaque bits]` after the per-record
/// word, GUID 1 143 bits down — so the `BL 0` guard here fails, and the
/// balance words proper (the balance entry list and the rebalanced display
/// curve) sit behind that stamp; docs/civil-write.md §3q" maps them.
// ponytail: the 2-bit runs and the 127 bits (zero in every record) are
// read past by their sizes; name them once a drawing varies them.
// ponytail: name the application's floating-point pipeline for the derived
// stations and the display-path composition rules; the update path's tail
// then gets a writer like the create path's (§3q of docs/civil-write.md).
pub(super) fn mass_haul_points(data: &[u8], start: usize, end: usize) -> Option<Vec<Vector2>> {
    let mut bits = Bits::new(data, start, end);
    for want in [80, 0, 80, 80, 0] {
        (bits.bit_long()? == want).then_some(())?;
    }
    bits.bit_long()?;
    bits.bit_long()?;
    bits.skip(2)?;
    (bits.bit_long()? == 0).then_some(())?;
    bits.skip(128 + 2 + 128 + 127)?;
    bits.bit_double()?;
    (bits.bit_long()? == 1 && bits.bit_long()? == 0).then_some(())?;
    let n = usize::try_from(bits.bit_long()?).ok().filter(|n| n * 6 <= bits.remaining())?;
    (0..n)
        .map(|_| {
            let p = Vector2::new(bits.bit_double()?, bits.bit_double()?);
            (bits.bit_double()? == 0.0).then_some(p)
        })
        .collect()
}

/// A section view's frame: the drawing position of offset 0 at the lowest
/// elevation, the offset and elevation ranges and the vertical scale.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct SectionViewFrame {
    /// Drawing position of (offset 0, `elevation_min`).
    pub origin: Vector2,
    pub offset_min: f64,
    pub offset_max: f64,
    pub elevation_min: f64,
    pub elevation_max: f64,
    /// Drawing units per elevation unit.
    pub vertical_scale: f64,
}

impl SectionViewFrame {
    /// Drawing position of an offset and elevation.
    pub fn to_drawing(&self, offset: f64, elevation: f64) -> Vector2 {
        Vector2::new(
            self.origin.x + offset,
            self.origin.y + (elevation - self.elevation_min) * self.vertical_scale,
        )
    }
}

// ponytail: the 5-bit runs and the fields between the ranges and the
// vertical scale are read past by their sizes; the band's second word, its
// `BD` and its two label offsets keep their values (257/449, 0, 10, 5) but
// no reader consumes them yet.
pub(super) fn view_frame(data: &[u8], start: usize, end: usize) -> Option<SectionViewFrame> {
    let mut bits = Bits::new(data, start, end);
    super::profile::graph_head(&mut bits)?;
    let point = |bits: &mut Bits<'_>| -> Option<Vector2> {
        let p = Vector2::new(bits.bit_double()?, bits.bit_double()?);
        (p.x.is_finite() && p.y.is_finite() && bits.bit_double()? == 0.0).then_some(p)
    };
    // The origin keeps the view's elevation (0 for a section view).
    let anchor = |bits: &mut Bits<'_>| -> Option<Vector2> {
        let p = Vector2::new(bits.bit_double()?, bits.bit_double()?);
        (p.x.is_finite() && p.y.is_finite() && bits.bit_double()?.is_finite()).then_some(p)
    };
    let origin = anchor(&mut bits)?;
    // The identity, then `BL n` sections (a view of a line without a
    // section has `BL 0`, two bits).
    for _ in 0..9 {
        bits.bit_double()?;
    }
    let items = usize::try_from(bits.bit_long()?).ok().filter(|n| *n <= 1000)?;
    bits.skip(5 * items)?;
    // The band items, each opening with its gap to the view (a `BD`; 0 in
    // most samples, where it reads like `BL 0`, and 1/48 in the
    // application's views of Sections-Project-Objects.dwg), then two words
    // (a band style id — 257 in the data band's views, 449 in the project
    // objects'), a word, a `BD`, the band's set index (1), and the band's
    // two label offsets (10 and 5). A non-finite `BD` is not this layout.
    for _ in 0..bits.bit_long()? {
        bits.bit_double()?.is_finite().then_some(())?;
        for _ in 0..3 {
            bits.bit_long()?;
        }
        bits.bit_double()?.is_finite().then_some(())?;
        bits.bit_long()?;
        bits.bit_double()?;
        bits.bit_double()?;
    }
    bits.skip(1)?;
    (anchor(&mut bits)? == origin).then_some(())?;
    bits.bit_long()?;
    bits.bit_long()?;
    let (low, _, high) = (point(&mut bits)?, point(&mut bits)?, point(&mut bits)?);
    (high.x > low.x && high.y > low.y).then_some(())?;
    for _ in 0..3 {
        point(&mut bits)?;
    }
    bits.bit_long()?;
    let title = usize::try_from(bits.bit_long()?).ok().filter(|n| n * 8 <= bits.remaining())?;
    bits.skip(8 * title)?;
    (bits.bit_long()? == 0).then_some(())?;
    for _ in 0..7 {
        bits.bit_double()?;
    }
    for _ in 0..6 {
        bits.bit_long()?;
    }
    (anchor(&mut bits)? == origin).then_some(())?;
    for _ in 0..4 {
        bits.bit_double()?;
    }
    let vertical_scale = bits.bit_double().filter(|v| v.is_finite() && *v > 0.0)?;
    Some(SectionViewFrame {
        origin,
        offset_min: low.x,
        offset_max: high.x,
        elevation_min: low.y,
        elevation_max: high.y,
        vertical_scale,
    })
}

/// Where a section view's (`AECC_GRAPH_SECTION_VIEW`) per-section item
/// list sits, as bit offsets within the stream: the packed count's own
/// start, where its five-bit items begin, and the count — the walk of
/// [`view_frame`] up to the items (head, origin, identity, count), with
/// the frame's own full walk required to decode first, so a record the
/// reader cannot walk leaves no items to splice. The application
/// removes a deleted section's item and decrements the count with it
/// (the entdel capture's d13section pair: byte 388 carries the count 4
/// before and 3 after, and the item list 18/18/26/18 loses its first
/// item, the deleted section's own).
pub(super) fn section_view_items_at(
    data: &[u8],
    start: usize,
    end: usize,
) -> Option<(usize, usize, i32)> {
    view_frame(data, start, end)?;
    let mut bits = Bits::new(data, start, end);
    super::profile::graph_head(&mut bits)?;
    // The origin anchor's three `BD`s, then the identity's nine.
    for _ in 0..12 {
        bits.bit_double()?;
    }
    let count_at = bits.pos - start;
    let count = bits.bit_long()?;
    let items_at = bits.pos - start;
    usize::try_from(count).ok().filter(|n| *n <= 1000)?;
    Some((count_at, items_at, count))
}

// ponytail: the 2-bit runs, the flags and the BL closing each point and
// link are skipped (the flags are 0 in every sample, the BLs 0 or 1); the
// frame is read past, it is the identity in every sample.
pub(super) fn geometry(data: &[u8], start: usize, end: usize) -> Option<SectionGeometry> {
    let mut bits = Bits::new(data, start, end);
    for want in [80, 0, 80, 80, 0] {
        (bits.bit_long()? == want).then_some(())?;
    }
    bits.bit_long()?;
    bits.bit_long()?;
    bits.skip(2 + 128 + 2)?;
    for _ in 0..12 {
        bits.bit_double()?;
    }
    let n = usize::try_from(bits.bit_long()?).ok().filter(|n| n * 14 <= bits.remaining())?;
    let points = (0..n)
        .map(|_| {
            bits.skip(8)?;
            let point = Vector2::new(bits.bit_double()?, bits.bit_double()?);
            bits.bit_long()?;
            Some(point)
        })
        .collect::<Option<Vec<_>>>()?;
    let m = usize::try_from(bits.bit_long()?).ok().filter(|m| m * 14 <= bits.remaining())?;
    let links = (0..m)
        .map(|_| {
            bits.skip(8)?;
            let from = u32::try_from(bits.bit_long()?).ok()?;
            let to = u32::try_from(bits.bit_long()?).ok()?;
            bits.bit_long()?;
            Some((from, to))
        })
        .collect::<Option<Vec<_>>>()?;
    Some(SectionGeometry { points, links })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bits_of(s: &str) -> Vec<u8> {
        let s: Vec<u8> = s.bytes().filter(|b| *b == b'0' || *b == b'1').collect();
        s.chunks(8).map(|c| c.iter().enumerate().fold(0u8, |a, (i, b)| a | ((b - b'0') << (7 - i)))).collect()
    }

    #[test]
    fn reads_two_points_and_their_link() {
        // Head, identity frame, points (0, 1) and (1, 0), one link 0 -> 1.
        let zeros = "0".repeat(128);
        let s = format!(
            "0101010000 10 0101010000 0101010000 10 10 10 00 {zeros} 00
             10 10 10 01 10 10 10 01 10 10 10 01
             0100000010 00000000 10 01 10 00000000 01 10 10
             0100000001 00000000 10 0100000001 10"
        );
        let b = bits_of(&s);
        let len = s.bytes().filter(|c| *c == b'0' || *c == b'1').count();
        let read = geometry(&b, 0, len).unwrap();
        assert_eq!(read.points, vec![Vector2::new(0.0, 1.0), Vector2::new(1.0, 0.0)]);
        assert_eq!(read.links, vec![(0, 1)]);
    }

    #[test]
    fn keeps_a_sections_stored_chain_in_full() {
        // Head, identity frame, then four points whose offsets run past
        // both edges of a nominal ±150 swath and the full three-link
        // chain. The reader reads the stored links without exception: the
        // swath-edge pairs the application's live `SectionPoints` getter
        // omits (its extension-point exclusion) are the record's own.
        let raw = |v: f64| v.to_le_bytes().iter().map(|b| format!("{b:08b}")).collect::<String>();
        let point = |offset: f64| format!("00000000 00{} 10 10", raw(offset));
        let link = |from: i32, to: i32| {
            let bl = |v: i32| if v == 0 { "10".to_string() } else { format!("01{v:08b}") };
            format!("00000000 {} {} 10", bl(from), bl(to))
        };
        let zeros = "0".repeat(128);
        let s = format!(
            "0101010000 10 0101010000 0101010000 10 10 10 00 {zeros} 00
             10 10 10 01 10 10 10 01 10 10 10 01
             0100000100 {} {} {} {} 0100000011 {} {} {}",
            point(-160.0),
            point(-10.0),
            point(130.0),
            point(160.0),
            link(0, 1),
            link(1, 2),
            link(2, 3)
        );
        let b = bits_of(&s);
        let len = s.bytes().filter(|c| *c == b'0' || *c == b'1').count();
        let read = geometry(&b, 0, len).unwrap();
        assert_eq!(
            read.points.iter().map(|p| p.x).collect::<Vec<_>>(),
            vec![-160.0, -10.0, 130.0, 160.0]
        );
        assert_eq!(read.links, vec![(0, 1), (1, 2), (2, 3)]);
    }

    /// The stored truth behind the swath-edge ruling: over the nine
    /// section carriers every `AECC_SECTION` record holds the full
    /// `(i, i + 1)` chain — the links touching the points beyond the
    /// section's swath included, which the application's live
    /// `SectionPoints` getter omits (recorded live 2026-11-29, artifact
    /// `00-2x_livegates`: 110,364 coordinates bit-exact; every omitted
    /// link touches an out-of-swath point, every reported link stays
    /// inside it) — and every `AECC_SECTION_CORRIDOR` record holds no
    /// geometry at all.
    #[test]
    fn every_surface_section_stores_its_full_chain() {
        let Some(dir) = std::env::var_os("ACADRUST_CIVIL_TUTORIALS_DIR") else { return };
        let carriers = [
            ("Sections-Data-Band.dwg", 273, 91),
            ("Earthworks-1.dwg", 273, 91),
            ("Earthworks-2.dwg", 273, 91),
            ("Plan Production-Section Sheets-Create.dwg", 273, 91),
            ("Sections-Grade-Label.dwg", 273, 91),
            ("Sections-Views-Create.dwg", 273, 91),
            ("Mass Haul-1.dwg", 460, 164),
            ("Mass Haul-2.dwg", 460, 164),
            ("Sections-Project-Objects.dwg", 38, 19),
        ];
        for (name, surface, corridor) in carriers {
            let path = std::path::Path::new(&dir).join(name);
            if !path.exists() {
                continue;
            }
            let doc = crate::DwgReader::from_file(&path).unwrap().read().unwrap();
            let (mut surfaces, mut corridors) = (0u32, 0u32);
            for e in doc.entities() {
                let crate::entities::EntityType::Extended(x) = e else { continue };
                let crate::entities::ExtendedEntityData::Civil(a) = &x.data else { continue };
                let Some(g) = a.section_geometry() else { continue };
                if a.dxf_name == "AECC_SECTION_CORRIDOR" {
                    corridors += 1;
                    assert!(
                        g.points.is_empty() && g.links.is_empty(),
                        "a corridor section record of {name} carries geometry"
                    );
                } else {
                    surfaces += 1;
                    assert!(!g.points.is_empty(), "a surface section of {name} has no points");
                    let n = g.points.len() as u32;
                    let chain: Vec<(u32, u32)> = (0..n.saturating_sub(1)).map(|i| (i, i + 1)).collect();
                    assert_eq!(g.links, chain, "a surface section's stored chain in {name}");
                }
            }
            assert_eq!((surfaces, corridors), (surface, corridor), "{name}");
        }
    }

    #[test]
    fn reads_a_mass_haul_lines_balance_curve() {
        // Head, two GUIDs, the 127 zero bits, BD 500, BL 1, BL 0, then
        // (0, 0) and (25, -641.5).
        let raw = |v: f64| v.to_le_bytes().iter().map(|b| format!("{b:08b}")).collect::<String>();
        let s = format!(
            "0101010000 10 0101010000 0101010000 10 10 10 00 10 {} 11 {} {} 00{} 0100000001 10
             0100000010 10 10 10 00{} 00{} 10",
            "0".repeat(128),
            "01".repeat(64),
            "0".repeat(127),
            raw(500.0),
            raw(25.0),
            raw(-641.5)
        );
        let b = bits_of(&s);
        let len = s.bytes().filter(|c| *c == b'0' || *c == b'1').count();
        let read = mass_haul_points(&b, 0, len).unwrap();
        assert_eq!(read, vec![Vector2::new(0.0, 0.0), Vector2::new(25.0, -641.5)]);
        // A record with another value where BL 1 stands is not this layout.
        let other = s.replacen("0100000001 10
", "0100000010 10
", 1);
        let b = bits_of(&other);
        assert_eq!(mass_haul_points(&b, 0, len), None);
    }
}
