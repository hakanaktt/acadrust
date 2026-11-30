//! Survey figures and networks.
//!
//! A survey figure (`AECC_SVFIGURE`, RX class `AeccDbSvFigure`) keeps its
//! name and site in the text stream, and its geometry in two parts:
//!
//! * the **graphic-image section** draws the figure's XY bounding box: on
//!   the tutorials' 3D records as a closed rectangle at two elevations —
//!   two five-point rings (one constant z per ring, opposite windings) and
//!   four 2-point vertical corner connectors, tiling the 688-byte section.
//!   The ring elevations are the figure's own: on those drawings they read
//!   back the live application's `MinElevation` / `MaxElevation` bit for
//!   bit (straight, curved, closed and open figures alike). On the 2D form
//!   it is a single flat five-point rectangle at one constant z (the
//!   planar figure's elevation, read as both min and max; the capture's
//!   TESTFIG1 sits at z 0).
//! * the **class body** ends with a cache of the traverse vertices, in one
//!   of three mapped forms:
//!   - the **3D form** (the tutorials' database-backed records): an 8-bit
//!     count word, two 0 bits, then `count` entries of (RD x, RD y, RD z)
//!     at a 66-bit stride — a closed figure with curves repeats its first
//!     vertex once at the end (the curve closure). The stream is framed
//!     exactly: it ends 17 bits before the class body's end, so
//!     `count = (class_end - 6167) / 198` with no remainder, and the count
//!     word at the stream head confirms it (both checked; the samples' 170
//!     records — Survey-2B and Survey-3, 85 figures each — pass).
//!   - the **described 3D form** (the tutorials' Survey-4D / Survey-5B lot
//!     records, whose text stream grows to six strings — an identifier
//!     slot, an empty slot, the `" (1)"`-style name, site): the 3D entry
//!     shape and
//!     trailer verbatim behind a head 32 bits longer (up to the count word:
//!     567 bits vs the 3D form's 535). The frame closes as
//!     `count = (class_end - class_start - 594) / 198` with no remainder,
//!     the count word at the anchored stream head confirms it, and the
//!     bbox solid is the 3D two-ring form (the graphic reader is shared).
//!   - the **2D form** (figures the application writes against a SQLite
//!     survey database it created in-session — e.g. TESTFIG1 of the
//!     2026-11-27 svfig capture, a planar polyline figure): the same count
//!     word and two 0 bits, then `count` entries of (RD x, RD y) at a
//!     67-bit stride — z is absent, and the constant 4-bit tag `1000`
//!     replaces the 3D form's `[00] + RD z + [00]`. The head up to the
//!     count word is a fixed 503 bits, so the frame closes as
//!     `count = (class_end - class_start - 530) / 134` with no remainder,
//!     the count word confirms it, and every entry's `1000` tag re-confirms
//!     the form; the 17-bit trailer is byte-identical to the 3D form's.
//!     The three forms' frame arithmetics are mutually exclusive: a
//!     198-stride stream length is congruent to exactly one of {562, 594}
//!     modulo 198 (the described head is 32 bits longer), and the 2D anchor
//!     differs modulo 134 — so each record's frame closes for exactly one
//!     form.
//!
//! The cache is a display cache: its x/y values sit within the shared
//! solved-point tolerance of the application's `BaseCurve` vertices
//! (~250 ulps at drawing magnitude; z is exact, save BLDG9's first vertex,
//! which the record stores at the minimum elevation). The arc parameters
//! the curved sides need are not stored anywhere in the record, so curved
//! lengths are the survey engine's, not the record's. The vertices are
//! therefore read verbatim and verified under the shared solved-point
//! tolerance (user ruling 2026-11-25, amending the D012-1 hold that
//! predated the completed grammar mapping); nothing is recomputed here.
//!
//! ## The curve cache (`AECC_FEATURE_STYLE` satellite records)
//!
//! A figure's vertex and bulge cache lives in a satellite record: an
//! `AECC_FEATURE_STYLE` (class 739) object stored right after the figure in
//! `AcDb:AcDbObjects`, whose first class-body handle is the figure's
//! handle. The record is an ordinary site container — the same head (the
//! key words, the empty elevation-point table, no elements, the
//! `BL 0x80000001` gate), the same node table, edge area and face list the
//! container read decodes ([`crate::classes::civil::topology`]) — holding
//! the figure at display-cache size: its traverse as the single edge, the
//! nodes carrying the PIs' x/y/z, the arc bulges on the edge's `kind 1`
//! vertices. There is no second reader: the cache accessor is a thin view
//! over that grammar (review finding on the first shipped form, which
//! re-implemented it). The curved figure the seven live values are known
//! from (the `CURVED-CAPTURE-1` figure of the 2026-11-27 svfig capture
//! drawing, read DB-detached 2026-11-29) reads through the same path; a
//! closed edge ends with the copy of its first vertex, as in any container.

use crate::classes::arch::polyline_from_type6;
use crate::entities::{ProxyGraphicRecord, ProxyGraphics};
use crate::types::Vector3;

use super::bits::Bits;
use super::topology::Topology;

/// A survey figure (`AECC_SVFIGURE`) of a survey network: the figure a
/// survey point chain draws, named by its figure name.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct SurveyFigure {
    /// The figure's name (`LOT1`, `EP4`, `SHD3`, ...).
    pub name: String,
    /// The name of the survey site the figure belongs to.
    pub site: String,
}

/// A survey figure's name and site. The plain text stream reads
/// `AeccImpSvFigure`, ``, ``, name, site name; the described 3D form's
/// six-string stream reads `AeccImpSvFigure`, ``, an identifier, ``,
/// name, site name — the name is the fifth string (the slot before the
/// site, e.g. `" (1)"`), live-verified against the application's `Name`
/// property on the Survey-4D lot figures (2026-11-27 capture: Name
/// `" (1)"` on all 8, `Description` empty); the identifier (e.g.
/// `LOT1`) is not part of this read.
pub(super) fn figure(strings: &[String]) -> Option<SurveyFigure> {
    let plain = Some(SurveyFigure {
        name: strings.get(3)?.clone(),
        site: strings.get(4)?.clone(),
    })
    .filter(|f| !f.name.is_empty());
    plain.or_else(|| {
        // the described form: the slot after the identifier stays empty,
        // the name is the next slot (the application's `Name`), the site
        // comes last
        (strings.len() == 6 && strings[3].is_empty()).then_some(())?;
        Some(SurveyFigure {
            name: strings[4].clone(),
            site: strings[5].clone(),
        })
        .filter(|f| !f.name.is_empty())
    })
}

/// A survey network's (`AECC_SVNETWORK`) name: its text stream's third
/// string.
pub(super) fn network_name(strings: &[String]) -> Option<String> {
    strings.get(2).filter(|s| !s.is_empty()).cloned()
}

/// The curve cache a survey figure's class-739 satellite record
/// (`AECC_FEATURE_STYLE`) keeps: the figure's cached polyline vertices
/// with the bulge of each vertex's outgoing segment, tied to the figure by
/// the record's first class-body handle. A straight vertex's bulge is
/// 0.0; an arc's bulge (`tan(sweep / 4)`, negative clockwise) is exact.
///
/// The cached values are bit for bit the live application's `BaseCurve`
/// PIs and `Bulge` where the two are recorded together (the capture's
/// `CURVED-CAPTURE-1`: three PIs and the −0.9486951482765585 arc at vertex
/// 1, read DB-detached 2026-11-29; the arc re-derives the live radius and
/// center to the solved-point tolerance). See the [module](self)
/// documentation: the record is an ordinary site container and this is a
/// view over [`crate::classes::civil::Topology`], not a second decoder.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct SvFigureCurveCache {
    /// Handle of the figure (`AECC_SVFIGURE`) the cache belongs to.
    pub figure: u64,
    /// The cached vertices, in the edge's traverse order (a closed edge
    /// repeats its first vertex once at the end), exact — the node table's
    /// `BD x, BD y, BD z` values.
    pub vertices: Vec<Vector3>,
    /// Per vertex, the bulge of the segment that starts there, 0.0 on
    /// straight segments — exact.
    pub bulges: Vec<f64>,
}

/// The figure cache of a survey figure's satellite record: the single edge
/// of the container grammar's topology (see the [module](self)
/// documentation). `None` unless the record decodes as a topology with
/// exactly one edge — a site container keeps its real graph, and a record
/// that is no container at all never reaches here.
pub(super) fn curve_cache(topology: &Topology, figure: u64) -> Option<SvFigureCurveCache> {
    (topology.edges.len() == 1).then_some(())?;
    let edge = &topology.edges[0];
    Some(SvFigureCurveCache {
        figure,
        vertices: edge
            .iter()
            .map(|v| Vector3::new(v.point.x, v.point.y, v.z))
            .collect(),
        bulges: edge.iter().map(|v| v.bulge).collect(),
    })
}

/// Geometry a survey figure record holds: the traverse vertices its class
/// body caches and the elevation range its bbox solid stores.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct SurveyFigureGeometry {
    /// The traverse vertices as stored, in traverse order. A closed figure
    /// with curves repeats its first vertex once at the end (the curve
    /// closure); an open 3D figure, or a closed 3D one without curves, does
    /// not — the app-written 2D form's closed figures repeat it (the
    /// capture's TESTFIG1: 4 vertices + closure). Within the shared
    /// solved-point tolerance of the live application's traverse (see the
    /// [module](self) documentation).
    pub vertices: Vec<Vector3>,
    /// The figure's lowest elevation — bit for bit the live application's
    /// `MinElevation` (the bbox solid's low ring; on the 2D form, the flat
    /// bbox rectangle's constant z).
    pub min_elevation: f64,
    /// The figure's highest elevation — the live application's
    /// `MaxElevation` (on the 2D form, the flat bbox rectangle's constant
    /// z again).
    pub max_elevation: f64,
}

/// The geometry of a survey figure record: `graphic` is its graphic-image
/// section, `data`/`start`/`end` its class stream. The frame arithmetic
/// picks the form (see the [module](self) documentation): a 3D or described
/// 3D cache pairs with the two-ring bbox solid, a 2D cache with the single
/// flat bbox rectangle.
pub(super) fn geometry(
    data: &[u8],
    start: usize,
    end: usize,
    graphic: &[u8],
) -> Option<SurveyFigureGeometry> {
    if let Some(vertices) = traverse_3d(data, start, end) {
        let (min_elevation, max_elevation) = elevations(graphic)?;
        return Some(SurveyFigureGeometry { vertices, min_elevation, max_elevation });
    }
    if let Some(vertices) = traverse_3d_described(data, start, end) {
        let (min_elevation, max_elevation) = elevations(graphic)?;
        return Some(SurveyFigureGeometry { vertices, min_elevation, max_elevation });
    }
    let vertices = traverse_2d(data, start, end)?;
    let (min_elevation, max_elevation) = elevations_2d(graphic)?;
    Some(SurveyFigureGeometry { vertices, min_elevation, max_elevation })
}

/// The traverse vertex cache at the class stream's tail. The 3D form
/// anchors the stream at `end - 6167` with a 198-bit entry stride; the
/// described 3D form anchors it at `start + 594` (the described head plus
/// trailer) with the same stride; the 2D form anchors it at `start + 503`
/// (the fixed 2D head) with a 134-bit stride (see the [module](self)
/// documentation). Each form's frame closes exactly for exactly one form —
/// the arithmetics are mutually exclusive — and the count word at the
/// anchored stream head confirms the division before any entry is read.
fn traverse_3d(data: &[u8], start: usize, end: usize) -> Option<Vec<Vector3>> {
    let tail = end.checked_sub(6167)?;
    let (count, 0) = (tail / 198, tail % 198) else { return None };
    (count > 0).then_some(())?;
    let stream_start = end - 17 - 198 * count;
    let head = stream_start.checked_sub(10)?.checked_sub(start)?;
    let mut bits = Bits::new(data, start + head, end);
    // the count word: the stream's own entry count, confirming the anchor
    (bits.raw_short_byte()? as usize == count).then_some(())?;
    bits.skip(2)?;
    (0..count)
        .map(|_| {
            let x = bits.raw_double()?;
            bits.skip(2)?;
            let y = bits.raw_double()?;
            bits.skip(2)?;
            let z = bits.raw_double()?;
            bits.skip(2)?;
            Some(Vector3::new(x, y, z))
        })
        .collect()
}

/// The described 3D form's cache: the 3D entry shape and trailer verbatim
/// behind a head 32 bits longer — the six-string (description-carrying)
/// records, e.g. the tutorials' Survey-4D / Survey-5B lots. The head up to
/// the count word is a fixed 567 bits, so the frame closes as
/// `count = (end - start - 594) / 198` with no remainder and the count word
/// at the anchored stream head confirms it (see the [module](self)
/// documentation; the plain 3D and described anchors are mutually exclusive
/// modulo 198).
fn traverse_3d_described(data: &[u8], start: usize, end: usize) -> Option<Vec<Vector3>> {
    let frame = end.checked_sub(start)?.checked_sub(594)?;
    let (count, 0) = (frame / 198, frame % 198) else { return None };
    (count > 0).then_some(())?;
    let mut bits = Bits::new(data, end.checked_sub(27 + 198 * count)?, end);
    // the count word: the stream's own entry count, confirming the anchor
    (bits.raw_short_byte()? as usize == count).then_some(())?;
    bits.skip(2)?;
    (0..count)
        .map(|_| {
            let x = bits.raw_double()?;
            bits.skip(2)?;
            let y = bits.raw_double()?;
            bits.skip(2)?;
            let z = bits.raw_double()?;
            bits.skip(2)?;
            Some(Vector3::new(x, y, z))
        })
        .collect()
}

/// The 2D form's cache: the head up to the count word is a fixed 503 bits,
/// so the count word sits at `start + 503` and the entries begin at
/// `start + 513`; exactly `(end - start - 530) / 134` entries of
/// `[RD x][00][RD y][1000]` (z absent — a planar figure — and the constant
/// 4-bit tag confirming the form on every entry). The count word confirms
/// the division; a frame that does not close exactly, or any tag other
/// than `1000`, is no 2D traverse (`None`).
fn traverse_2d(data: &[u8], start: usize, end: usize) -> Option<Vec<Vector3>> {
    let frame = end.checked_sub(start)?.checked_sub(530)?;
    let (count, 0) = (frame / 134, frame % 134) else { return None };
    (count > 0).then_some(())?;
    let mut bits = Bits::new(data, start + 503, end);
    // the count word: the stream's own entry count, confirming the anchor
    (bits.raw_short_byte()? as usize == count).then_some(())?;
    bits.skip(2)?;
    (0..count)
        .map(|_| {
            let x = bits.raw_double()?;
            bits.skip(2)?;
            let y = bits.raw_double()?;
            (bits.bits_value(4)? == 0b1000).then_some(())?;
            Some(Vector3::new(x, y, 0.0))
        })
        .collect()
}

/// The two ring elevations of the figure's min/max-elevation bbox solid:
/// the section's type-6 records must be two closed axis-aligned rectangles
/// of five points (each at one constant z) and four 2-point vertical
/// connectors joining the two z values. Anything else is not a figure
/// solid this module reads (`None`).
fn elevations(g: &[u8]) -> Option<(f64, f64)> {
    let graphics = ProxyGraphics::decode(g)?;
    let mut rings: Vec<Vec<Vector3>> = Vec::new();
    let mut connectors = 0;
    for record in &graphics.records {
        if let ProxyGraphicRecord::Unknown { record_type: 6, data } = record {
            let points = polyline_from_type6(data)?;
            match points.len() {
                5 => {
                    let [p0, p1, p2, p3, p4] = points.as_slice() else { continue };
                    // a closed axis-aligned rectangle of nonzero size: the
                    // first corner repeated, sides alternating between the
                    // two x and the two y edges (either winding)
                    (p4 == p0
                        && p0.z == p1.z
                        && p0.z == p2.z
                        && p0.z == p3.z
                        && p0 != p1
                        && p1 != p2
                        && ((p0.y == p1.y && p1.x == p2.x && p2.y == p3.y && p3.x == p0.x)
                            || (p0.x == p1.x && p1.y == p2.y && p2.x == p3.x && p3.y == p0.y)))
                        .then_some(())?;
                    rings.push(points.clone());
                }
                2 => {
                    // a vertical connector between the two elevations
                    (points[0].x == points[1].x
                        && points[0].y == points[1].y
                        && points[0].z != points[1].z)
                        .then_some(())?;
                    connectors += 1;
                }
                _ => return None,
            }
        }
    }
    (rings.len() == 2 && connectors == 4).then_some(())?;
    let (a, b) = (rings[0][0].z, rings[1][0].z);
    Some(if a <= b { (a, b) } else { (b, a) })
}

/// The flat bbox of a 2D figure's graphic-image section: the section's
/// type-6 records must be exactly one closed axis-aligned rectangle of five
/// points at one constant z — the planar figure's own elevation, both the
/// record's min and max. Anything else is not a 2D figure solid this module
/// reads (`None`).
fn elevations_2d(g: &[u8]) -> Option<(f64, f64)> {
    let graphics = ProxyGraphics::decode(g)?;
    let mut ring: Option<f64> = None;
    for record in &graphics.records {
        if let ProxyGraphicRecord::Unknown { record_type: 6, data } = record {
            let points = polyline_from_type6(data)?;
            let [p0, p1, p2, p3, p4] = points.as_slice() else { return None };
            // a closed axis-aligned rectangle of nonzero size at one
            // constant z (either winding)
            (p4 == p0
                && p0.z == p1.z
                && p0.z == p2.z
                && p0.z == p3.z
                && p0 != p1
                && p1 != p2
                && ((p0.y == p1.y && p1.x == p2.x && p2.y == p3.y && p3.x == p0.x)
                    || (p0.x == p1.x && p1.y == p2.y && p2.x == p3.x && p3.y == p0.y)))
                .then_some(())?;
            (ring.is_none()).then_some(())?;
            ring = Some(p0.z);
        }
    }
    let z = ring?;
    Some((z, z))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A graphic-image section over the extents rectangle `(10, 20)` to
    /// `(30, 60)`, drawn at the two elevations 100 (low ring) and 200
    /// (high ring) with the four corner connectors.
    fn section_bytes() -> Vec<u8> {
        let mut g = Vec::new();
        let put_u32 = |g: &mut Vec<u8>, v: u32| g.extend(v.to_le_bytes());
        let put_f64 = |g: &mut Vec<u8>, v: f64| g.extend(v.to_le_bytes());
        put_u32(&mut g, 0); // section length, patched below
        put_u32(&mut g, 7); // records: the text, two rings, four connectors
        put_u32(&mut g, 0); // text record length, patched below
        put_u32(&mut g, 36);
        put_f64(&mut g, 10.1);
        put_f64(&mut g, 20.1);
        while g.len() < 8 + 160 - 56 {
            put_f64(&mut g, 0.0);
        }
        for unit in "AeccDbSvFigure (AeccSurvey130)\0".encode_utf16() {
            g.extend(unit.to_le_bytes());
        }
        while g.len() < 8 + 160 {
            g.push(0);
        }
        // the bbox solid: low ring, high ring, four corner connectors
        let mut chain = Vec::new();
        let mut rect_at = |chain: &mut Vec<u8>, z: f64| {
            let start = chain.len() as u32;
            chain.extend(12u32.to_le_bytes());
            chain.extend(6u32.to_le_bytes());
            chain.extend(5u32.to_le_bytes());
            for (x, y) in [(10.0, 20.0), (30.0, 20.0), (30.0, 60.0), (10.0, 60.0), (10.0, 20.0)] {
                put_f64(chain, x);
                put_f64(chain, y);
                put_f64(chain, z);
            }
            let len = chain.len() as u32 - start;
            chain[start as usize..start as usize + 4].copy_from_slice(&len.to_le_bytes());
        };
        rect_at(&mut chain, 100.0);
        rect_at(&mut chain, 200.0);
        for (x, y) in [(10.0, 20.0), (30.0, 20.0), (30.0, 60.0), (10.0, 60.0)] {
            let start = chain.len() as u32;
            chain.extend(12u32.to_le_bytes());
            chain.extend(6u32.to_le_bytes());
            chain.extend(2u32.to_le_bytes());
            put_f64(&mut chain, x);
            put_f64(&mut chain, y);
            put_f64(&mut chain, 200.0);
            put_f64(&mut chain, x);
            put_f64(&mut chain, y);
            put_f64(&mut chain, 100.0);
            let len = chain.len() as u32 - start;
            chain[start as usize..start as usize + 4].copy_from_slice(&len.to_le_bytes());
        }
        let start = g.len() as u32;
        g.extend(&chain);
        let len = g.len() as u32;
        g[0..4].copy_from_slice(&len.to_le_bytes());
        let text_len = (start - 8) as u32;
        g[8..12].copy_from_slice(&text_len.to_le_bytes());
        g
    }

    /// A class stream tail carrying a two-vertex traverse (an open
    /// triangle's first two sides, say): head, count word 2, and the
    /// entries, ending 17 bits before the stream's end. The stream starts
    /// at bit 6150 of the returned bytes' frame, i.e. the caller's `end`
    /// is 6167 + 198 * count.
    fn traverse_bytes(points: &[(f64, f64, f64)]) -> (Vec<u8>, usize, usize) {
        let count = points.len() as u32;
        let stream_end = 6150 + 198 * points.len();
        let end = stream_end + 17;
        let mut data = vec![0u8; (end + 7) / 8];
        // the count word, 10 bits before the stream
        let mut put = |pos: usize, v: u64, width: usize| {
            for i in 0..width {
                let bit = if width == 8 {
                    // a raw byte-sized value, MSB first
                    (v >> (7 - i)) & 1
                } else {
                    // little-endian bytes, each MSB first
                    let b = (v >> (8 * (i / 8))) & 0xFF;
                    (b >> (7 - i % 8)) & 1
                };
                let p = pos + i;
                let mask = 1 << (7 - p % 8);
                if bit == 1 {
                    data[p / 8] |= mask;
                } else {
                    data[p / 8] &= !mask;
                }
            }
        };
        put(6140, count as u64, 8);
        let mut p = 6150;
        for (x, y, z) in points {
            for v in [x.to_bits(), y.to_bits(), z.to_bits()] {
                put(p, v, 64);
                p += 64;
                put(p, 0, 2);
                p += 2;
            }
        }
        (data, 0, end)
    }

    #[test]
    fn reads_a_figures_name_and_site() {
        let strings = ["AeccImpSvFigure".to_string(), "".into(), "".into(), "LOT1".into(), "Survey Site".into()];
        let f = figure(&strings).expect("figure decodes");
        assert_eq!(f.name, "LOT1");
        assert_eq!(f.site, "Survey Site");
    }

    #[test]
    fn a_nameless_text_stream_is_no_figure() {
        let bare = ["AeccImpSvFigure".to_string(), "".into(), "".into()];
        assert_eq!(figure(&bare), None);
    }

    #[test]
    fn reads_a_records_geometry() {
        let g = section_bytes();
        let (data, start, end) = traverse_bytes(&[
            (5377.00016316073, 5083.341377950699, 250.84800252883036),
            (5534.662578132203, 5191.0031041018665, 258.82401471588656),
        ]);
        let at = geometry(&data, start, end, &g).expect("geometry decodes");
        assert_eq!(at.vertices.len(), 2);
        assert_eq!(at.vertices[0], Vector3::new(5377.00016316073, 5083.341377950699, 250.84800252883036));
        assert_eq!(at.vertices[1], Vector3::new(5534.662578132203, 5191.0031041018665, 258.82401471588656));
        assert_eq!(at.min_elevation, 100.0);
        assert_eq!(at.max_elevation, 200.0);
    }

    #[test]
    fn a_count_word_that_contradicts_the_anchor_is_no_traverse() {
        let (mut data, start, end) = traverse_bytes(&[(1.0, 2.0, 3.0), (4.0, 5.0, 6.0)]);
        // a wrong count word at the stream head (2 -> 3)
        data[6147 / 8] |= 1 << (7 - 6147 % 8);
        assert_eq!(geometry(&data, start, end, &section_bytes()), None);
    }

    #[test]
    fn a_class_body_without_the_anchor_shape_is_no_geometry() {
        let (data, start, end) = traverse_bytes(&[(1.0, 2.0, 3.0)]);
        // one vertex more than the division allows: the remainder is nonzero
        assert_eq!(geometry(&data, start, end - 1, &section_bytes()), None);
    }

    #[test]
    fn a_section_without_the_solid_shape_is_no_geometry() {
        let (data, start, end) = traverse_bytes(&[(1.0, 2.0, 3.0), (4.0, 5.0, 6.0)]);
        let mut g = section_bytes();
        // drop the last connector: four 2-point chains are the shape
        g.truncate(g.len() - 60);
        assert_eq!(geometry(&data, start, end, &g), None);
    }

    /// The class stream of the capture's app-written 2D figure TESTFIG1
    /// (`state1.dwg`, handle 2647, 2026-11-27 svfig capture): 1200 bits
    /// (150 bytes), the count word 5 at bit 503, five 134-bit entries
    /// `[RD x][00][RD y][1000]` (4 vertices + closure) from bit 513, the
    /// 17-bit trailer — the record's own cache bits; the 503-bit head is
    /// zero-filled (its pointer slots are unmapped, and the 2D read anchors
    /// only the cache).
    fn two_d_cache_bytes() -> (Vec<u8>, usize, usize) {
        let hex = concat!(
            "0000000000000000000000000000000000000000000000000000000000000000",
            "000000000000000000000000000000000000000000000000000000000000000a",
            "70f22f72d5a1d9a0165438d4b6a476a81183874e6756bb6680036e6e9d8c36da",
            "a0479eff0ca1fd859a01a5a15374004d6a81017672cae64d966801823c875566",
            "fda20470f22f72d5a1d9a0165438d4b6a476a810be04",
        );
        let data = (0..hex.len() / 2)
            .map(|i| u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).expect("hex"))
            .collect();
        (data, 0, 1200)
    }

    /// The graphic-image section of the same record: the figure's flat XY
    /// bbox — one closed five-point rectangle at the constant z 0 (316
    /// bytes, the record's own).
    fn two_d_section_bytes() -> Vec<u8> {
        let hex = concat!(
            "3c01000003000000a8000000240000009a7df87ec543b3409ae12984c6dfb440",
            "000000000000000000000000000000000000000000000000000000000000f03f",
            "000000000000f03f000000000000000000000000000000009a9999999999c93f",
            "000000000000f03f000000000000000041006500630063004400620053007600",
            "4600690067007500720065002000280041006500630063005300750072007600",
            "6500790031003300300029000000000084000000060000000500000000e45ee5",
            "ab43b340004890eaacdfb440000000000000000000e0e1943fb0b340004890ea",
            "acdfb440000000000000000000e0e1943fb0b34000dcdd3b186db54000000000",
            "0000000000e45ee5ab43b34000dcdd3b186db540000000000000000000e45ee5",
            "ab43b340004890eaacdfb44000000000000000000800000015000000",
        );
        (0..hex.len() / 2)
            .map(|i| u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).expect("hex"))
            .collect()
    }

    #[test]
    fn reads_a_2d_records_geometry() {
        let (data, start, end) = two_d_cache_bytes();
        let at = geometry(&data, start, end, &two_d_section_bytes()).expect("2D geometry decodes");
        assert_eq!(at.vertices.len(), 5);
        // bit-exact against the capture (the fifth entry is the closure)
        assert_eq!(at.vertices[0], Vector3::new(4931.671468668822, 5411.709560789563, 0.0));
        assert_eq!(at.vertices[1], Vector3::new(4957.668756947795, 5485.094663492409, 0.0));
        assert_eq!(at.vertices[2], Vector3::new(5040.248365513969, 5414.00284825657, 0.0));
        assert_eq!(at.vertices[3], Vector3::new(4972.196648997032, 5343.675454156284, 0.0));
        assert_eq!(at.vertices[4], Vector3::new(4931.671468668822, 5411.709560789563, 0.0));
        assert_eq!(at.min_elevation, 0.0);
        assert_eq!(at.max_elevation, 0.0);
    }

    #[test]
    fn the_3d_anchor_does_not_read_the_2d_form() {
        let (data, start, end) = two_d_cache_bytes();
        // the 3D anchor underflows the shorter 2D class body
        assert_eq!(traverse_3d(&data, start, end), None);
        // and the 2D frame does not close on a 3D stream length
        let (data, start, end) = traverse_bytes(&[(1.0, 2.0, 3.0), (4.0, 5.0, 6.0)]);
        assert_eq!(traverse_2d(&data, start, end), None);
    }

    #[test]
    fn a_2d_frame_that_does_not_close_is_no_geometry() {
        let (data, start, end) = two_d_cache_bytes();
        // one bit short of the 134-bit cadence
        assert_eq!(geometry(&data, start, end - 1, &two_d_section_bytes()), None);
    }

    #[test]
    fn a_2d_count_word_that_contradicts_the_frame_is_no_geometry() {
        let (mut data, start, end) = two_d_cache_bytes();
        // the count word at bit 503 (5 -> 7)
        data[509 / 8] |= 1 << (7 - 509 % 8);
        assert_eq!(geometry(&data, start, end, &two_d_section_bytes()), None);
    }

    #[test]
    fn a_2d_entry_tag_other_than_1000_is_no_traverse() {
        let (mut data, start, end) = two_d_cache_bytes();
        // the first entry's tag at bits 643..647 (1000 -> 1001)
        data[646 / 8] |= 1 << (7 - 646 % 8);
        assert_eq!(traverse_2d(&data, start, end), None);
    }

    #[test]
    fn a_2d_record_without_the_flat_bbox_is_no_geometry() {
        let (data, start, end) = two_d_cache_bytes();
        // the 3D form's two-ring solid is not the 2D section shape
        assert_eq!(geometry(&data, start, end, &section_bytes()), None);
    }

    /// The class stream of the tutorials' Survey-4D `LOT1 (1)` record
    /// (handle `381F`, the described 3D form, 1782 bits): the record's own
    /// bytes from bit 5605, handed over at slice bit 5 (224 bytes).
    fn described_cache_bytes() -> (Vec<u8>, usize, usize) {
        let hex = concat!(
            "EAA12A0A84022F8108076010080501100C3621534E35E10E0C37610A0C37203A",
            "10677488CCF3AFA1DDEA95BD28F04FB3A026C8200000413C3A34794B7853E30E",
            "0E4C11504E4E4D50600328BF3BE9C6D5000062C385FBE2B3402588F8914D459C",
            "10000EC4C82FA00B5400026280DBEF8ACD00E3D3A8042B2D70400028B29ABE80",
            "2D500001AB33EFB46B44018B6372B0696DBD0000801FB2FA96B540003922993E",
            "D1AD100389861D71ABB6F400014A5DCBEA5AD5000000B2BDFA07B44011601FA4",
            "64F91BD0000CA1675FC71B54000333A39FEB8ACD009623E2453516704017C088",
        );
        let data = (0..hex.len() / 2)
            .map(|i| u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).expect("hex"))
            .collect();
        (data, 5, 1787)
    }

    /// The graphic-image section of the same record: the 3D two-ring bbox
    /// solid — two closed five-point rectangles at z 250.847… / 258.823…
    /// plus four vertical corner connectors (688 bytes, the record's own).
    fn described_section_bytes() -> Vec<u8> {
        let hex = concat!(
            "B002000008000000A8000000240000009A3B64041401B5402E1AFF846BDBB340",
            "62D8DCAC1A5B6F4000000000000000000000000000000000000000000000F03F",
            "000000000000F03F000000000000000000000000000000009A9999999999C93F",
            "000000000000F03F000000000000000041006500630063004400620053007600",
            "4600690067007500720065002000280041006500630063005300750072007600",
            "6500790031003300300029000000000084000000060000000500000000A2CA6A",
            "FA00B540948065EB51DBB34062D8DCAC1A5B6F406ECCE6D0A39EB540948065EB",
            "51DBB34062D8DCAC1A5B6F406ECCE6D0A39EB54000E48A64FB46B44062D8DCAC",
            "1A5B6F4000A2CA6AFA00B54000E48A64FB46B44062D8DCAC1A5B6F4000A2CA6A",
            "FA00B540948065EB51DBB34062D8DCAC1A5B6F40840000000600000005000000",
            "6ECCE6D0A39EB54000E48A64FB46B440E3D3A8042B2D70406ECCE6D0A39EB540",
            "948065EB51DBB340E3D3A8042B2D704000A2CA6AFA00B540948065EB51DBB340",
            "E3D3A8042B2D704000A2CA6AFA00B54000E48A64FB46B440E3D3A8042B2D7040",
            "6ECCE6D0A39EB54000E48A64FB46B440E3D3A8042B2D70403C00000006000000",
            "020000006ECCE6D0A39EB54000E48A64FB46B440E3D3A8042B2D70406ECCE6D0",
            "A39EB54000E48A64FB46B44062D8DCAC1A5B6F403C0000000600000002000000",
            "6ECCE6D0A39EB540948065EB51DBB340E3D3A8042B2D70406ECCE6D0A39EB540",
            "948065EB51DBB34062D8DCAC1A5B6F403C000000060000000200000000A2CA6A",
            "FA00B540948065EB51DBB340E3D3A8042B2D704000A2CA6AFA00B540948065EB",
            "51DBB34062D8DCAC1A5B6F403C000000060000000200000000A2CA6AFA00B540",
            "00E48A64FB46B440E3D3A8042B2D704000A2CA6AFA00B54000E48A64FB46B440",
            "62D8DCAC1A5B6F400800000015000000",
        );
        (0..hex.len() / 2)
            .map(|i| u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).expect("hex"))
            .collect()
    }

    #[test]
    fn reads_a_described_records_geometry() {
        let (data, start, end) = described_cache_bytes();
        let at =
            geometry(&data, start, end, &described_section_bytes()).expect("described decodes");
        assert_eq!(at.vertices.len(), 6);
        // bit-exact against the record (the sixth entry is the closure)
        assert_eq!(
            at.vertices[0],
            Vector3::new(5489.979708658997, 5090.982509814668, 257.3880060990863)
        );
        assert_eq!(
            at.vertices[2],
            Vector3::new(5376.978192009497, 5190.981425470207, 250.84700625547254)
        );
        // the sixth entry is the curve closure: the first vertex repeated
        // to within the closing curve's chord (x/y ~6e-3 apart, z bit-exact)
        assert_eq!(at.vertices[5].z, at.vertices[0].z);
        assert!((at.vertices[5].x - at.vertices[0].x).abs() < 1e-2);
        assert!((at.vertices[5].y - at.vertices[0].y).abs() < 1e-2);
        // the bbox solid's two ring elevations are the vertex z range
        assert_eq!(at.min_elevation, 250.84700625547254);
        assert_eq!(at.max_elevation, 258.8230024905044);
    }

    #[test]
    fn reads_a_described_records_name_and_site() {
        // the Survey-4D captured form: the application's `Name` is the
        // fifth string — `" (1)"` on all 8 lot figures (2026-11-27 live
        // capture; `Description` empty) — not the `LOT1`..`LOT8`
        // identifier in the third string
        for lot in ["LOT1", "LOT2", "LOT3", "LOT4", "LOT5", "LOT6", "LOT7", "LOT8"] {
            let strings = [
                "AeccImpSvFigure".to_string(),
                String::new(),
                lot.to_string(),
                String::new(),
                " (1)".to_string(),
                "Survey Site".to_string(),
            ];
            let f = figure(&strings).expect("described text form decodes");
            assert_eq!(f.name, " (1)");
            assert_eq!(f.site, "Survey Site");
        }
    }

    #[test]
    fn the_3d_anchor_does_not_read_the_described_form() {
        let (data, start, end) = described_cache_bytes();
        // the 3D anchor's modulo-198 residue differs by the 32-bit head
        assert_eq!(traverse_3d(&data, start, end), None);
        // and the described frame does not close on a plain 3D stream length
        let (data, start, end) = traverse_bytes(&[(1.0, 2.0, 3.0), (4.0, 5.0, 6.0)]);
        assert_eq!(traverse_3d_described(&data, start, end), None);
    }

    #[test]
    fn a_described_frame_that_does_not_close_is_no_geometry() {
        let (data, start, end) = described_cache_bytes();
        // one bit short of the 198-bit cadence
        assert_eq!(geometry(&data, start, end - 1, &described_section_bytes()), None);
    }

    #[test]
    fn a_described_count_word_that_contradicts_the_frame_is_no_geometry() {
        let (mut data, start, end) = described_cache_bytes();
        // the count word at bit 567 of the stream (6 -> 7)
        data[579 / 8] |= 1 << (7 - 579 % 8);
        assert_eq!(geometry(&data, start, end, &described_section_bytes()), None);
    }

    #[test]
    fn a_described_record_without_the_two_ring_solid_is_no_geometry() {
        let (data, start, end) = described_cache_bytes();
        // the 2D form's single flat rectangle is not the described section
        assert_eq!(geometry(&data, start, end, &two_d_section_bytes()), None);
    }
}
