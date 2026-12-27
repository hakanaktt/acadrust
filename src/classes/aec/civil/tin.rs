//! TIN surface triangulation.
//!
//! The surface body stores its triangulation as one block:
//!
//! ```text
//! BL  vertex count
//! BL  x4  indices of the four bounding corner vertices
//! vertex count x { RL flags, RL one incident triangle, RD x, RD y, RD z }
//! BL  triangle count
//! triangle count x { RL v0, v1, v2, RL n0, n1, n2, RL flags, RL reserved }
//! ```
//!
//! Vertices run counter-clockwise; `n[i]` is the triangle across the edge
//! that starts at `v[i]`, or -1 on the hull. The four corner vertices (flag
//! 0x40) span the surface extents, and the triangles that use them have
//! flag bit 0 set and are not drawn. A second copy of the block follows the
//! first; the first is the built surface.
//!
//! The stored lists are the surface's full triangulation database; the
//! application's live `TinSurface.Vertices`/`Triangles` collections surface
//! the drawn mesh only. Every vertex kept only by hidden triangles — the
//! four extent corners among them — is absent from the live collection, as
//! is every hidden triangle. Recorded 2026-11-27 (execute_civil_code,
//! cap.night.*.census.txt): the tutorials' Grading-1, Align-7A,
//! Labels-Surface and Surface-3 keep 782/10158/35815/2410 stored vertices
//! and 1558/20310/71624/4814 stored triangles, where the application reads
//! 778/8572/35677/2405 vertices and 1388/16868/70602/4593 triangles — each
//! live count equals the drawn-mesh subset exactly (the vertices referenced
//! by at least one non-hidden triangle, and the non-hidden triangles), on
//! every file. A surface the application has not built keeps only the shell
//! (the four corners at the drawing extremes, no triangles), which the live
//! collections read as 0/0. Both denominators are faithful: this crate keeps
//! the stored lists as stored (the #543/#559 scaffold adjudication, the F3
//! denominator rule) — count the drawn subset ([`TinSurface::visible_triangles`],
//! or vertices whose flag bit 0 is clear and whose incident triangle draws)
//! to compare against the application.
//!
//! ## Flag words
//!
//! Vertex flags: 0x80 a surface point, 0x40 a bounding corner (the corner
//! words carry per-file high bits — Align-3 0x6e9fe240, Align-7B
//! 0x619d0040 — only 0x40 is invariant), bit 0 a deleted vertex. Triangle
//! flags: bit 0 hidden, bit 2 (0x4) deleted. Bits 0x8/0x10/0x20 are
//! unnamed per-op markers: a census of 173 tutorial-corpus surfaces shows
//! them only on surfaces whose definitions apply Breaklines, Boundary,
//! Contours or MinimizeFlatAreas (e.g. Surface-4A "XGND": 735/819/896
//! triangles), never on import- or point-group-only surfaces; they occur
//! on visible and hidden triangles alike and do not affect visibility.
//! They are kept as stored. The hidden state of an imported surface rides
//! in with the import: the definitions' `Import` op references a file
//! (e.g. `..\Parcel Boundary and EG Surfaces.xml`) whose surface data
//! carries the points AND the face list — the drawn set (the EG file: 778
//! points, 1388 faces; its `area2DSurf` 3455019.763 is the drawn area).
//! The stored triangulation is the engine's triangulation of those points
//! (corners included), and every triangle the face list does not hold is
//! marked hidden: 1558 − 1388 = the EG's 170 (113 corner-touching + 57
//! interior, in two blobs). Recorded 2026-11-28 (tin_hidden probe,
//! harness_f); the writer carries such hidden regions with
//! [`create::add_tin_surface_hidden`][crate::classes::aec::civil::add_tin_surface_hidden].

use super::bits::Bits;
use crate::types::{Vector2, Vector3};

const CORNER_FLAG: i32 = 0x40;
const HIDDEN_FLAG: i32 = 0x1;
const DELETED_FLAG: i32 = 0x4;
/// Unnamed per-op markers (see the module header): present only on surfaces
/// whose definitions apply Breaklines, Boundary, Contours or
/// MinimizeFlatAreas, on visible and hidden triangles alike. Kept as stored.
const OP_MARKER_BITS: i32 = 0x8 | 0x10 | 0x20;
const VERTEX_BITS: usize = 2 * 32 + 3 * 64;
const TRIANGLE_BITS: usize = 8 * 32;

#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct TinVertex {
    pub position: Vector3,
    /// 0x80 for a surface point, 0x40 for a bounding corner; bit 0 marks a
    /// deleted vertex (it keeps its place, with no triangle).
    pub flags: i32,
    /// One triangle that uses this vertex.
    pub triangle: i32,
}

#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct TinTriangle {
    /// Vertex indices, counter-clockwise; `u32::MAX` in a deleted triangle.
    pub vertices: [u32; 3],
    /// Neighbor across the edge starting at the same-index vertex, -1 on the hull.
    pub neighbors: [i32; 3],
    /// Bit 0: hidden, bit 2: deleted (an edit removed it); bits 0x8/0x10/0x20
    /// are unnamed per-op markers ([`TinTriangle::op_markers`]). Higher bits
    /// are kept as stored.
    pub flags: i32,
}

impl TinTriangle {
    pub fn is_visible(&self) -> bool {
        self.flags & (HIDDEN_FLAG | DELETED_FLAG) == 0
    }

    /// The triangle's unnamed per-op marker bits (see the module header):
    /// 0x8/0x10/0x20 as stored, with no named meaning.
    pub fn op_markers(&self) -> i32 {
        self.flags & OP_MARKER_BITS
    }
}

#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct TinSurface {
    /// Every vertex as stored, including the ones only hidden triangles use
    /// (the live application collections read fewer — the module header has
    /// the denominator).
    pub vertices: Vec<TinVertex>,
    /// Every triangle as stored; hidden ones ([`TinTriangle::is_visible`]
    /// false) carry the scaffold the live application does not count.
    pub triangles: Vec<TinTriangle>,
    /// Indices of the four bounding corner vertices.
    pub corners: [u32; 4],
}

impl TinSurface {
    /// Corner positions of every drawn triangle.
    pub fn visible_triangles(&self) -> impl Iterator<Item = [Vector3; 3]> + '_ {
        self.triangles
            .iter()
            .filter(|triangle| triangle.is_visible())
            .map(|triangle| triangle.vertices.map(|v| self.vertices[v as usize].position))
    }
}

/// The local name in a compact TIN data-reference text stream.
pub(super) fn compact_reference_name(strings: &[String]) -> Option<&str> {
    let [first, second, path, class, qualified, local, _, last] = strings else {
        return None;
    };
    if !first.is_empty() || !second.is_empty() || !last.is_empty() || class != "AeccDbSurfaceTin" {
        return None;
    }
    let (source, source_name) = qualified.rsplit_once(':')?;
    if source_name.trim().is_empty() || source_name.eq_ignore_ascii_case(class) {
        return None;
    }
    let filename = path.rsplit(['\\', '/']).next()?;
    let source_filename = source.rsplit(['\\', '/']).next()?;
    if !filename.to_ascii_lowercase().ends_with(".dwg") || !filename.eq_ignore_ascii_case(source_filename) {
        return None;
    }
    let numbered = local.strip_prefix(source_name)
        .and_then(|suffix| suffix.strip_prefix(" ("))
        .and_then(|suffix| suffix.strip_suffix(')'))
        .is_some_and(|suffix| suffix.split(") (").all(|number| {
            !number.is_empty() && number.bytes().all(|byte| byte.is_ascii_digit())
        }));
    (local == source_name || numbered).then_some(local)
}

/// The triangulation block of a surface body, after its definitions (see
/// [`triangulation_at`]); `None` when the definitions do not read.
pub(super) fn find(data: &[u8], start: usize, end: usize) -> Option<TinSurface> {
    triangulation_at(data, start, end).and_then(|pos| read_at(data, pos, end)).map(|(s, _)| s)
}

/// The bits the triangulation block takes; `None` when it does not read.
pub(super) fn triangulation_span(data: &[u8], start: usize, end: usize) -> Option<(usize, usize)> {
    let from = triangulation_at(data, start, end)?;
    Some((from, read_at(data, from, end)?.1))
}

/// The triangulation a snapshot keeps: after the surface's triangulation
/// `BL 0, BL n` (1 with a snapshot), then "MMS01" and the snapshot's
/// triangulation (TS01 to TS04); `None` without a snapshot.
pub(super) fn snapshot(data: &[u8], start: usize, end: usize) -> Option<TinSurface> {
    let (_, pos) = read_at(data, triangulation_at(data, start, end)?, end)?;
    let mut bits = Bits::new(data, pos, end);
    bits.bit_long()?;
    (bits.bit_long()? == 1).then_some(())?;
    b"MMS01".iter().all(|c| bits.raw_short_byte() == Some(*c)).then_some(())?;
    read_at(data, bits.pos, end).map(|(s, _)| s)
}

/// Lines of a breakline, contour or boundary definition.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct TinLines {
    /// Drawing objects the lines are taken from (the definition's sources).
    pub objects: u32,
    /// Lines held by the definition itself (made from points).
    pub polylines: Vec<Vec<Vector3>>,
    /// Arcs become chords no farther than this from the arc.
    pub mid_ordinate: f64,
    /// Supplementing: no segment longer than this (0: off).
    pub maximum_distance: f64,
    /// Weeding: vertices closer than this are dropped (0: off) ...
    pub weeding_distance: f64,
    /// ... unless the line turns more than this (degrees).
    pub weeding_angle: f64,
}

/// Boundary kinds, as stored.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum TinBoundaryType {
    Show = 1,
    Hide = 2,
    Outer = 4,
    DataClip = 8,
}

/// Breakline kinds; the value is the definition kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum TinBreaklineType {
    Standard = 14,
    Proximity = 15,
    NonDestructive = 24,
}

/// The elevation a standard or proximity breakline takes where it crosses
/// an earlier breakline (the surface build option of the same name).
/// `UseNone` keeps the earlier breakline and leaves the crossing segment
/// out; the others split both at the crossing with one shared vertex at
/// the earlier line's (`UseFirst`), the later line's (`UseLast`) or their
/// average (`UseAverage`) interpolated elevation there.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum TinCrossingElevation {
    #[default]
    UseNone,
    UseFirst,
    UseLast,
    UseAverage,
}

/// One step of a surface definition.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum TinOperation {
    /// Points added to the surface.
    AddPoints(Vec<Vector3>),
    /// A point group (the definition's source).
    PointGroup,
    Breaklines(TinBreaklineType, TinLines),
    Contours(TinLines),
    Boundary {
        boundary_type: TinBoundaryType,
        /// The boundary cuts the triangles it crosses instead of dropping them.
        non_destructive: bool,
        lines: TinLines,
    },
    AddVertex(Vector3),
    /// The vertex at this plan position.
    DeleteVertex(Vector2),
    MoveVertex { from: Vector2, to: Vector2 },
    /// The vertex at `x, y` gets elevation `z`.
    VertexElevation(Vector3),
    /// The edge through this plan position.
    SwapEdge(Vector2),
    AddLine(Vector2, Vector2),
    /// The edge through this plan position.
    DeleteLine(Vector2),
    Raise(f64),
    /// Points read from a file (its path is the first text, the imported
    /// surface's name the second), with the file's date as a FILETIME. For
    /// a LandXML surface file the data carries the points AND the face
    /// list — the drawn set — so the imported surface's hidden regions are
    /// the triangles the engine's triangulation of those points adds over
    /// that face list (see the module header's "Flag words"); the `value`
    /// is 0 in the corpus samples.
    Import { file_time: u64, value: i32 },
    /// Kind 35, lines deleted together: the edges through these plan
    /// positions (their midpoints).
    DeleteLines(Vec<Vector2>),
    /// Kind 36, vertices deleted together: the vertices at these plan
    /// positions.
    DeleteVertices(Vec<Vector2>),
    /// Kind 37, several vertices' elevations: the vertices at these plan
    /// positions take `elevation`, or are raised by it when `delta` (the
    /// flags word's 0x20 bit).
    VerticesElevation { vertices: Vec<Vector2>, elevation: f64, delta: bool },
    /// Kind 16, wall breaklines: the lines as the other breaklines keep
    /// them, three values as stored (1, 1, 1 in the sample; one of them is
    /// the wall's side) and one wall elevation per vertex.
    WallBreaklines { lines: TinLines, stored: [i32; 3], elevations: Vec<f64> },
    /// Kind 42, 3D faces copied from drawing objects: the object type (4
    /// faces), whether the faces' edges are kept as triangle edges, the
    /// faces' corners and their edges as pairs of corner indices.
    Faces { object_type: i32, maintain_edges: bool, points: Vec<Vector3>, edges: Vec<[i32; 2]> },
    /// Kind 11, smoothing: the Kriging variogram's A and C values and its
    /// nugget effect, as stored (with natural neighbour interpolation they
    /// are whatever the application left there, not inputs), a word of
    /// option bits (the method: 0x2 Kriging, 0x4 natural neighbour; the
    /// output locations: 0x10_0000 grid, 0x20_0000 centroids, 0x40_0000
    /// random points, 0x80_0000 edge midpoints; the Kriging model: 0x800
    /// linear, 0x1000 monomial, 0x2000 spherical, 0x4000 exponential,
    /// 0x8000 gaussian; other bits as stored), Kriging's sample vertices
    /// (none for natural neighbour) and the output points. The grid's
    /// spacing, orientation and region are not stored, only the points
    /// they give.
    Smooth { a: f64, c: f64, nugget: f64, options: i32, samples: Vec<Vector3>, points: Vec<Vector3> },
    /// A 4x4 matrix, row by row.
    Transform([f64; 16]),
    /// Another surface pasted in (the definition's source).
    PasteSurface,
    /// Points or lines copied from drawing objects (`object_type` 0 points,
    /// 1 lines); `maintain_edges` keeps the lines as triangle edges.
    DrawingObjects { object_type: i32, maintain_edges: bool, points: Vec<Vector3> },
    /// Points read from a point file (its path is the definition's text, its
    /// format the source), with the file's date as a FILETIME and three
    /// option bits as stored (use adjusted elevations, transform the
    /// coordinates, expand the coordinate data; all off in the samples).
    PointFile { file_time: u64, options: u8 },
    /// A corridor surface (the corridor is the source; the identifier is
    /// the corridor surface's).
    CorridorSurface([u8; 16]),
    /// Kind 40, a snapshot: the triangulation the definitions before it
    /// build is kept after the surface's (`ToolsetEntity::tin_snapshot`); the
    /// value is 0 (1 in drawings of older releases).
    Kind40(i32),
    /// A TIN file read in (its path is in the texts), with the file's date
    /// as a FILETIME.
    TinFile { file_time: u64 },
    /// Minimize flat areas: two counts as stored and the options (1 swap
    /// edges, 2 add points to flat triangles, 4 add points to flat edges,
    /// 8 fill gaps in contour data).
    MinimizeFlatAreas { counts: [i32; 2], options: i32 },
    /// The surface of a grading group (the group is a source); the
    /// definition keeps one text (empty in the corpus samples) before the
    /// surface's name.
    GradingGroup,
    /// Simplify: the method (0 point removal, 1 edge contraction), the
    /// options (1 remove a percentage, 2 limit the elevation change), the
    /// percentage (25.0 for 25 %) and the elevation change as stored (each
    /// kept when its option is off), the region (0, the surface border, in
    /// every sample) and the count of points removed.
    Simplify { method: i32, options: i32, percentage: f64, elevation_change: f64, region: i32, removed: i32 },
    /// Kind 6, a TIN volume surface's comparison: the cut and fill
    /// factors (1.0 unless set). Its sources are the comparison surface,
    /// then the base surface; it keeps two texts.
    TinVolume { cut_factor: f64, fill_factor: f64 },
    /// Kind 3, a grid volume surface's comparison: the cut and fill
    /// factors, the grid spacing, two values as stored (0, 0 in the
    /// samples) and the grid orientation (radians). Sources and texts as
    /// [`TinOperation::TinVolume`].
    GridVolume { cut_factor: f64, fill_factor: f64, spacing: Vector2, stored: [f64; 2], orientation: f64 },
    /// Kind 7, a DEM file read into a grid surface (its path is the
    /// definition's text), with the file's date as a FILETIME, a 64-bit
    /// value as stored and three option bits as stored. The command keeps
    /// the value (0x481D_6F28_2FBB_9316 in every sample) and the bits
    /// `100`; a grid made through the API keeps no value and `010`.
    DemFile { file_time: u64, stored: Option<u64>, options: u8 },
    /// Kind 28, a DEM file read into a TIN surface: kind 7's data. It keeps
    /// two texts, the file's path and one more (empty in the sample).
    TinDemFile { file_time: u64, stored: Option<u64>, options: u8 },
}

/// One definition: its operation and identifier, and its texts and
/// source objects (from the record's texts and references).
///
/// Texts: a name (point group, lines, boundary, pasted surface, corridor
/// surface), a description (drawing objects), the file (point file), or the
/// name and the file (import). Sources: the point group, the objects lines
/// come from, the pasted surface, the point file format, the corridor.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct TinDefinition {
    pub operation: TinOperation,
    pub id: [u8; 16],
    pub texts: Vec<String>,
    pub sources: Vec<u64>,
}

impl TinDefinition {
    /// Texts the definition takes from the record's text list.
    pub fn text_count(&self) -> usize {
        match &self.operation {
            TinOperation::Import { .. } | TinOperation::TinVolume { .. } | TinOperation::GridVolume { .. } | TinOperation::TinDemFile { .. } => 2,
            TinOperation::WallBreaklines { .. } | TinOperation::Faces { .. } | TinOperation::PointGroup | TinOperation::Breaklines(..) | TinOperation::Contours(_) | TinOperation::Boundary { .. } | TinOperation::PasteSurface | TinOperation::DrawingObjects { .. } | TinOperation::PointFile { .. } | TinOperation::CorridorSurface(_) | TinOperation::TinFile { .. } | TinOperation::GradingGroup | TinOperation::DemFile { .. } => 1,
            _ => 0,
        }
    }

    /// References the definition takes after the record's hard owner.
    pub fn source_count(&self) -> usize {
        match &self.operation {
            TinOperation::PointGroup | TinOperation::PasteSurface | TinOperation::PointFile { .. } | TinOperation::CorridorSurface(_) | TinOperation::GradingGroup => 1,
            TinOperation::TinVolume { .. } | TinOperation::GridVolume { .. } => 2,
            TinOperation::Breaklines(_, l) | TinOperation::Contours(l) | TinOperation::Boundary { lines: l, .. } | TinOperation::WallBreaklines { lines: l, .. } => l.objects as usize,
            _ => 0,
        }
    }
}

/// Which of the three head forms `read_definitions` read the block
/// through: the counted form the writer emits, or one of the two
/// alternate counts (see [`read_definitions`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum DefinitionsForm {
    Counted,
    /// The application's no-definitions form (see [`definitions_count`]):
    /// no definitions block at all.
    Empty,
    AlternateCount,
    Wide,
    /// The counts in their 32-bit form (see [`read_long_count_definitions`]).
    LongCount,
}

/// The definitions of a surface record.
pub(super) struct Definitions {
    pub list: Vec<TinDefinition>,
    pub auto_rebuild: bool,
    /// The elevation analysis ranges (see [`elevation_ranges`]); each keeps
    /// two texts after the definitions' texts.
    pub ranges: Vec<TinElevationRange>,
    /// The bits the ranges block takes; `None` without a definitions block.
    pub ranges_at: Option<(usize, usize)>,
    pub form: DefinitionsForm,
}

pub(super) const AUTO_REBUILD: i32 = 0x0100_0000;

/// The definitions block:
///
/// ```text
/// head: 10 bits count (`unpack_count`), RC 2 + 8 x (count & 31),
///   RC (4 with a boundary, else 2), RC (0x81 with contours, else 0x80);
/// 2 bits, BL 0, 2 bits 00, RC 0x0C (0x0A and a byte, 8 x the snapshot's
///   index, once the application rebuilt the snapshot: TS03, TO03 to TO05)
///   whose last bit is the first code bit of BL serial (8 bits for a small
///   serial, 32 for a large one: a 255-operation surface),
/// count x { BL kind, BL flags, BL 16, GUID, BL named, data (`read_operation`) },
/// elevation ranges (`elevation_ranges`), BL options (0x01000000: rebuild
/// automatically), 2 bits
/// ```
// ponytail: the head's other bits, the two bits after it, the 0x0C field
// and the bit are skipped here; the writer stores them as the samples show them.
pub(super) fn read_definitions(bits: &mut Bits<'_>) -> Option<Definitions> {
    let start = bits.pos;
    if let Some(mut found) = read_counted_definitions(bits, 0) {
        found.form = DefinitionsForm::Counted;
        return Some(found);
    }
    bits.pos = start;
    if let Some(mut found) = read_long_count_definitions(bits) {
        found.form = DefinitionsForm::LongCount;
        return Some(found);
    }
    // Validate the compact alternate count and the full-width count
    // against an extended trailer before publishing any definitions.
    bits.pos = start;
    let (mut found, expectation) = match read_counted_definitions(bits, 256) {
        Some(mut found) => {
            found.form = DefinitionsForm::AlternateCount;
            (found, TrailerExpectation::AlternateCompactCount)
        }
        None => {
            bits.pos = start;
            (read_wide_definitions(bits)?, TrailerExpectation::WideCount)
        }
    };
    found.form = DefinitionsForm::Wide;
    let after_definitions = bits.pos;
    read_marker(bits, expectation)?;
    bits.pos = after_definitions;
    Some(found)
}

fn read_counted_definitions(bits: &mut Bits<'_>, count_bias: usize) -> Option<Definitions> {
    let first = usize::from(bits.bits_value(2)?) << 8 | usize::from(bits.bits_value(8)?);
    let count = bits.raw_short_byte()?;
    bits.raw_short_byte()?;
    // The byte keeps the low five bits of the highest count the surface had
    // (a removed snapshot leaves it one above: TS05); the ten bits hold the
    // current one. Past 31 the byte wraps, so it only bounds smaller counts.
    let n = unpack_count(first)?.checked_sub(count_bias)?;
    if bits.raw_short_byte()? & 0x80 == 0 || (n < 32 && usize::from(count >> 3) < n) {
        return None;
    }
    bits.skip(2)?;
    bits.bit_long()?;
    bits.skip(2)?;
    if bits.bits_value(7)? == 0x0A >> 1 {
        bits.skip(8)?;
    }
    bits.bit_long()?;
    read_definition_records(bits, n)
}

/// The head read as the longs it is:
///
/// ```text
/// BL count, BL highest count, BL 1 (2 with a boundary), BL 1 (2 with
/// contours), BL 1, BL (0, or 4 once the application rebuilt the
/// snapshot), BL serial
/// ```
///
/// Below 256 both counts take the BL's one-byte form, which the counted
/// form reads as the `RC 1, 5 bits` item `definitions_at` skips and the
/// ten bits after it; from 256 definitions they take the 32-bit form
/// (#1417: surfaces of 256 and 257 build operations). A surface whose
/// definitions were all removed keeps a count of 0 in the BL's two-bit
/// form, the highest count as before (a surface made through the
/// application's object model, its one breakline removed: `BL 0, BL 1, BL 1,
/// BL 1, BL 1, BL 1, BL 1`). `bits` stands where `definitions_at` left it,
/// five bits into the first count.
fn read_long_count_definitions(bits: &mut Bits<'_>) -> Option<Definitions> {
    bits.pos = bits.pos.checked_sub(13)?;
    (bits.raw_short_byte()? == 1).then_some(())?;
    let n = usize::try_from(bits.bit_long()?).ok().filter(|n| *n == 0 || (*n >= 256 && *n <= bits.remaining() / 128))?;
    let highest = usize::try_from(bits.bit_long()?).ok()?;
    (highest >= n).then_some(())?;
    for _ in 0..2 {
        matches!(bits.bit_long()?, 1 | 2).then_some(())?;
    }
    (bits.bit_long()? == 1).then_some(())?;
    bits.bit_long()?;
    bits.bit_long()?;
    read_definition_records(bits, n)
}

/// A wide count uses a zero packed field, the flag 0xA0, eight and five
/// zero bits, the raw 32-bit count, and BL 2, 1, 1, 0, 1.
fn read_wide_definitions(bits: &mut Bits<'_>) -> Option<Definitions> {
    (bits.bits_value(2)? == 0
        && bits.raw_short_byte()? == 0
        && bits.raw_short_byte()? == 0xA0
        && bits.raw_short_byte()? == 0
        && bits.bits_value(5)? == 0).then_some(())?;
    let count = usize::try_from(bits.raw_long()?).ok()?;
    // The packed form represents at most 767 entries. Each entry in
    // either form has a 128-bit operation identifier.
    (count >= 768 && count <= bits.remaining() / 128).then_some(())?;
    [2, 1, 1, 0, 1].into_iter().all(|expected| bits.bit_long() == Some(expected)).then_some(())?;
    read_definition_records(bits, count)
}

fn read_definition_records(bits: &mut Bits<'_>, count: usize) -> Option<Definitions> {
    let list = (0..count).map(|_| read_operation(bits)).collect::<Option<_>>()?;
    let from = bits.pos;
    let ranges = elevation_ranges(bits)?;
    let ranges_at = Some((from, bits.pos));
    let options = bits.bit_long()?;
    bits.skip(2)?;
    Some(Definitions { list, auto_rebuild: options & AUTO_REBUILD != 0, ranges, ranges_at, form: DefinitionsForm::Counted })
}

/// The surface's elevation analysis ranges, after the definitions:
///
/// ```text
/// 2 bits 00, 6 bits n, n x { 2 bits 10, range }, 2 bits 00, 24 bits 0
/// range: BL color (0xC3000000 | color index), RC 0, BD minimum elevation,
///   BD maximum elevation, BD 2D area, BD 3D area, RD x 4 (the range's
///   plan extents: minimum x, y, maximum x, y; +-f64::MAX when empty),
///   BL triangles, BD, BD, 2 x { BS, BL, RC } (two colors), 3 x BS,
///   BL 0, BL 0
/// ```
///
/// Without ranges this is the 34 bits this crate writes (`2 bits 00,
/// RL 0`). Each range keeps two texts (a label and a hatch pattern).
/// Proved on surfaces given 1, 2, 3 and 8 ranges from points and from a
/// point group (each range read with its elevations, areas, extents and
/// triangle count; a range adds 788 bits), and on the tutorials'
/// eight-range surfaces (Intro-2, Parcel-1E, Parcel-3A).
// ponytail: the RC, the BD before the volume and the two colors' and
// three BS' meanings are not named (constant in the samples).
pub(super) fn elevation_ranges(bits: &mut Bits<'_>) -> Option<Vec<TinElevationRange>> {
    (bits.bits_value(2)? == 0).then_some(())?;
    let n = usize::from(bits.bits_value(6)?);
    let mut ranges = Vec::with_capacity(n);
    for _ in 0..n {
        (bits.bits_value(2)? == 0b10).then_some(())?;
        let color = bits.bit_long()? as u32;
        bits.skip(8)?;
        let min_elevation = bits.bit_double()?;
        let max_elevation = bits.bit_double()?;
        let area_2d = bits.bit_double()?;
        let area_3d = bits.bit_double()?;
        let extents = [bits.raw_double()?, bits.raw_double()?, bits.raw_double()?, bits.raw_double()?];
        let triangles = bits.bit_long()?;
        bits.bit_double()?;
        let volume = bits.bit_double()?;
        for _ in 0..2 {
            bits.bit_short()?;
            bits.bit_long()?;
            bits.skip(8)?;
        }
        for _ in 0..3 {
            bits.bit_short()?;
        }
        for _ in 0..2 {
            (bits.bit_long()? == 0).then_some(())?;
        }
        ranges.push(TinElevationRange { color_word: color, min_elevation, max_elevation, area_2d, area_3d, extents, triangles, volume });
    }
    (bits.bits_value(2)? == 0).then_some(())?;
    for _ in 0..3 {
        (bits.bits_value(8)? == 0).then_some(())?;
    }
    Some(ranges)
}

/// One elevation analysis range of a surface (the surface's Analysis
/// tab writes them; see [`elevation_ranges`]).
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct TinElevationRange {
    /// The range's colour as stored (`0xC3000000 | colour index`, or
    /// another colour method); [`TinElevationRange::color`] decodes it.
    pub color_word: u32,
    pub min_elevation: f64,
    pub max_elevation: f64,
    /// The range's area in plan and on the surface.
    pub area_2d: f64,
    pub area_3d: f64,
    /// The range's extents in plan: minimum x, y, maximum x, y (`f64::MAX`
    /// and `f64::MIN` when the surface has nothing in the range).
    pub extents: [f64; 4],
    /// The triangles the analysis counted in the range.
    pub triangles: i32,
    /// The surface's volume between the range's elevations.
    pub volume: f64,
}

impl TinElevationRange {
    /// The range's colour; `None` for a colour method not known here.
    pub fn color(&self) -> Option<crate::types::Color> {
        super::label_style::color_of(self.color_word)
    }

    /// `color` as [`Self::color_word`] stores it; `None` unless it is an
    /// index or a true color.
    pub fn word_of(color: crate::types::Color) -> Option<u32> {
        use crate::types::Color;
        let bytes = match color {
            Color::Index(i) => [i, 0, 0, 0xC3],
            Color::Rgb { r, g, b } => [b, g, r, 0xC2],
            _ => return None,
        };
        Some(u32::from_le_bytes(bytes))
    }
}

fn vector2(bits: &mut Bits<'_>) -> Option<Vector2> {
    Some(Vector2::new(bits.bit_double()?, bits.bit_double()?))
}

fn vector3(bits: &mut Bits<'_>) -> Option<Vector3> {
    Some(Vector3::new(bits.bit_double()?, bits.bit_double()?, bits.bit_double()?))
}

fn points(bits: &mut Bits<'_>) -> Option<Vec<Vector3>> {
    let n = usize::try_from(bits.bit_long()?).ok().filter(|n| n * 6 <= bits.remaining())?;
    (0..n).map(|_| vector3(bits)).collect()
}

/// `BL objects, BD mid-ordinate, BL m, m x { BL n, n x 3BD }, BL k, k x BL
/// (1 to k, one per object or held line; k is also the definition's
/// `named` value), BD maximum distance, BD weeding distance, BD weeding
/// angle`.
fn lines(bits: &mut Bits<'_>) -> Option<TinLines> {
    let objects = u32::try_from(bits.bit_long()?).ok()?;
    let mid_ordinate = bits.bit_double()?;
    let m = usize::try_from(bits.bit_long()?).ok().filter(|m| *m <= bits.remaining())?;
    let polylines = (0..m).map(|_| points(bits)).collect::<Option<_>>()?;
    for _ in 0..bits.bit_long()? {
        bits.bit_long()?;
    }
    Some(TinLines {
        objects,
        polylines,
        mid_ordinate,
        maximum_distance: bits.bit_double()?,
        weeding_distance: bits.bit_double()?,
        weeding_angle: bits.bit_double()?,
    })
}

fn guid(bits: &mut Bits<'_>) -> Option<[u8; 16]> {
    let mut g = [0u8; 16];
    for b in &mut g {
        *b = bits.raw_short_byte()?;
    }
    Some(g)
}

/// One definition: `BL kind, BL flags, BL 16, GUID, BL named`, then by kind:
///
/// ```text
/// 47 points:                    BL n, n x 3BD
///  0 point group:               nothing (the group is a source)
/// 14, 15, 24 breaklines:        lines (`lines`)
/// 27 contours:                  lines, BL
/// 13 boundary:                  lines, BL type, BL non-destructive
///  1 add vertex, 20 elevation:  3BD
///  2 delete vertex, 9 swap edge, 23 delete line: 2BD
///  8 move vertex, 22 add line:  4BD
/// 17 raise:                     BD
/// 33 import:                    BL, BL (a FILETIME, high half first), BL
/// 35 delete lines, 36 delete vertices: BL n, n x { RD x, RD y }
/// 37 vertices' elevation:       BL n, n x { RD x, RD y }, BD (flags 0x20: a raise)
/// 16 wall breaklines:           lines, 3 BL, BL n, n x BD
/// 42 3D faces:                  BL object type, BL maintain edges, BL n,
///                               n x 3BD, BL m, m x { BL, BL }
/// 28 DEM file (TIN):            as 7
/// 11 smoothing:                 BD a, BD c, BD nugget, BL options, BL n,
///                               n x 3BD (samples), BL m, m x 3BD (points)
/// 34 transform:                 16 RD (row by row), BL
/// 40:                           BL
/// 12 paste surface:             nothing (the surface is a source)
/// 31 drawing objects:           BL object type, BL maintain edges, BL n, n x 3BD
/// 30 point file:                BL, BL (a FILETIME, high half first), 3 bits
/// 41 corridor surface:          GUID
///  5 TIN file:                  BL, BL (a FILETIME, high half first)
/// 25 minimize flat areas:       BL, BL, BL options
/// 29 grading group:             nothing (the group is a source)
/// 43 simplify:                  BL method, BL options, BD percentage, BD
///                               elevation change, BL region, BL removed
///  6 TIN volume:                BD cut factor, BD fill factor
///  3 grid volume:               BD cut factor, BD fill factor, BD spacing x,
///                               BD spacing y, 2 BD, BD orientation
///  7 DEM file:                  BL, BL (a FILETIME, high half first),
///                               [RL, RL: a value, low half first], 3 bits
/// ```
fn raw_vertices(bits: &mut Bits<'_>) -> Option<Vec<Vector2>> {
    let n = usize::try_from(bits.bit_long()?).ok().filter(|n| n.checked_mul(128).is_some_and(|size| size <= bits.remaining()))?;
    (0..n).map(|_| Some(Vector2::new(bits.raw_double()?, bits.raw_double()?))).collect()
}

/// A DEM file's data (kinds 7 and 28): `BL, BL` a FILETIME, high half
/// first, `[RL, RL]` a value, low half first, and 3 option bits.
fn dem_file(bits: &mut Bits<'_>) -> Option<(u64, Option<u64>, u8)> {
    let high = bits.bit_long()? as u32;
    let low = bits.bit_long()? as u32;
    let file_time = (u64::from(high) << 32) | u64::from(low);
    // The option bits are never 000; three zero bits open the value.
    let at = bits.pos;
    match bits.bits_value(3)? {
        0 => {
            bits.pos = at;
            let low = bits.raw_long()? as u32;
            let high = bits.raw_long()? as u32;
            Some((file_time, Some((u64::from(high) << 32) | u64::from(low)), bits.bits_value(3)?))
        }
        options => Some((file_time, None, options)),
    }
}

pub(super) fn read_operation(bits: &mut Bits<'_>) -> Option<TinDefinition> {
    let kind = bits.bit_long()?;
    let flags = bits.bit_long()?;
    bits.bit_long()?;
    let id = guid(bits)?;
    bits.bit_long()?;
    let operation = match kind {
        47 => TinOperation::AddPoints(points(bits)?),
        0 => TinOperation::PointGroup,
        14 => TinOperation::Breaklines(TinBreaklineType::Standard, lines(bits)?),
        15 => TinOperation::Breaklines(TinBreaklineType::Proximity, lines(bits)?),
        24 => TinOperation::Breaklines(TinBreaklineType::NonDestructive, lines(bits)?),
        27 => {
            let l = lines(bits)?;
            bits.bit_long()?;
            TinOperation::Contours(l)
        }
        13 => {
            let lines = lines(bits)?;
            let boundary_type = match bits.bit_long()? {
                1 => TinBoundaryType::Show,
                2 => TinBoundaryType::Hide,
                4 => TinBoundaryType::Outer,
                8 => TinBoundaryType::DataClip,
                _ => return None,
            };
            TinOperation::Boundary { boundary_type, non_destructive: bits.bit_long()? != 0, lines }
        }
        1 => TinOperation::AddVertex(vector3(bits)?),
        20 => TinOperation::VertexElevation(vector3(bits)?),
        2 => TinOperation::DeleteVertex(vector2(bits)?),
        9 => TinOperation::SwapEdge(vector2(bits)?),
        23 => TinOperation::DeleteLine(vector2(bits)?),
        8 => TinOperation::MoveVertex { from: vector2(bits)?, to: vector2(bits)? },
        22 => TinOperation::AddLine(vector2(bits)?, vector2(bits)?),
        17 => TinOperation::Raise(bits.bit_double()?),
        33 => {
            let high = bits.bit_long()? as u32;
            let low = bits.bit_long()? as u32;
            TinOperation::Import { file_time: (u64::from(high) << 32) | u64::from(low), value: bits.bit_long()? }
        }
        35 => TinOperation::DeleteLines(raw_vertices(bits)?),
        36 => TinOperation::DeleteVertices(raw_vertices(bits)?),
        37 => TinOperation::VerticesElevation { vertices: raw_vertices(bits)?, elevation: bits.bit_double()?, delta: flags & 0x20 != 0 },
        16 => {
            let lines = lines(bits)?;
            let stored = [bits.bit_long()?, bits.bit_long()?, bits.bit_long()?];
            let n = usize::try_from(bits.bit_long()?).ok().filter(|n| n.checked_mul(2).is_some_and(|size| size <= bits.remaining()))?;
            let elevations = (0..n).map(|_| bits.bit_double()).collect::<Option<_>>()?;
            TinOperation::WallBreaklines { lines, stored, elevations }
        }
        42 => {
            let object_type = bits.bit_long()?;
            let maintain_edges = bits.bit_long()? != 0;
            let points = points(bits)?;
            let m = usize::try_from(bits.bit_long()?).ok().filter(|m| m.checked_mul(4).is_some_and(|size| size <= bits.remaining()))?;
            let edges = (0..m).map(|_| Some([bits.bit_long()?, bits.bit_long()?])).collect::<Option<_>>()?;
            TinOperation::Faces { object_type, maintain_edges, points, edges }
        }
        11 => TinOperation::Smooth {
            a: bits.bit_double()?,
            c: bits.bit_double()?,
            nugget: bits.bit_double()?,
            options: bits.bit_long()?,
            samples: points(bits)?,
            points: points(bits)?,
        },
        34 => {
            let mut m = [0.0; 16];
            for v in &mut m {
                *v = bits.raw_double()?;
            }
            bits.bit_long()?;
            TinOperation::Transform(m)
        }
        40 => TinOperation::Kind40(bits.bit_long()?),
        12 => TinOperation::PasteSurface,
        31 => TinOperation::DrawingObjects { object_type: bits.bit_long()?, maintain_edges: bits.bit_long()? != 0, points: points(bits)? },
        30 => {
            let high = bits.bit_long()? as u32;
            let low = bits.bit_long()? as u32;
            TinOperation::PointFile { file_time: (u64::from(high) << 32) | u64::from(low), options: bits.bits_value(3)? }
        }
        41 => TinOperation::CorridorSurface(guid(bits)?),
        5 => {
            let high = bits.bit_long()? as u32;
            let low = bits.bit_long()? as u32;
            TinOperation::TinFile { file_time: (u64::from(high) << 32) | u64::from(low) }
        }
        25 => TinOperation::MinimizeFlatAreas { counts: [bits.bit_long()?, bits.bit_long()?], options: bits.bit_long()? },
        29 => TinOperation::GradingGroup,
        43 => TinOperation::Simplify {
            method: bits.bit_long()?,
            options: bits.bit_long()?,
            percentage: bits.bit_double()?,
            elevation_change: bits.bit_double()?,
            region: bits.bit_long()?,
            removed: bits.bit_long()?,
        },
        6 => TinOperation::TinVolume { cut_factor: bits.bit_double()?, fill_factor: bits.bit_double()? },
        3 => TinOperation::GridVolume {
            cut_factor: bits.bit_double()?,
            fill_factor: bits.bit_double()?,
            spacing: vector2(bits)?,
            stored: [bits.bit_double()?, bits.bit_double()?],
            orientation: bits.bit_double()?,
        },
        7 => {
            let (file_time, stored, options) = dem_file(bits)?;
            TinOperation::DemFile { file_time, stored, options }
        }
        28 => {
            let (file_time, stored, options) = dem_file(bits)?;
            TinOperation::TinDemFile { file_time, stored, options }
        }
        _ => return None,
    };
    Some(TinDefinition { operation, id, texts: Vec::new(), sources: Vec::new() })
}

/// The count of definitions a record's head keeps, when the head is in
/// the counted form (`10 bits 8 + 32 x count`, see
/// [`read_definitions`]). `None` in the application's no-definitions
/// form — the empty shell (`Surface-2.dwg` "EG") keeps another 10-bit
/// field there and no definitions block; its marker follows the head's
/// 111-bit run (see [`triangulation_at`]).
pub(super) fn definitions_count(data: &[u8], start: usize, end: usize) -> Option<usize> {
    let at = definitions_at(data, start, end)?;
    let mut bits = Bits::new(data, at, end);
    let first = usize::from(bits.bits_value(2)?) << 8 | usize::from(bits.bits_value(8)?);
    unpack_count(first)
}

/// The head's 10-bit definitions count: the low 5 bits are 8 + count / 32,
/// the high 5 bits count % 32 (`8 + 32 x count` up to 31 definitions).
/// Proved on Civil 3D surfaces of 2 to 255 build operations (#894).
fn unpack_count(first: usize) -> Option<usize> {
    Some((first & 31).checked_sub(8)? * 32 + (first >> 5))
}

/// Where the definitions start: the graph head (see
/// profile::graph_head), 3BD origin, 9 BD, BD, `RC n`, `n` x 5 bits.
pub(super) fn definitions_at(data: &[u8], start: usize, end: usize) -> Option<usize> {
    let mut bits = Bits::new(data, start, end);
    super::profile::graph_head(&mut bits)?;
    for _ in 0..13 {
        bits.bit_double()?;
    }
    let items = usize::from(bits.bits_value(8)?);
    bits.skip(5 * items)?;
    Some(bits.pos)
}

/// After the definitions: RL, `BL n`, BL (0 in most surfaces, up to 227 in
/// the samples), 4 bits `0010`, `RC 5` (4 in newer drawings), `RC k`, `k` x
/// 2 bytes, "MMS01"; returns where the triangulation starts. The records of
/// a 2010 drawing (12 of 12) have the eight bytes [`OLDER_MARKER`] before
/// "MMS01". `n` counts the surface's region reactors (the
/// `AECC_REGION_PERSISTENT_REACTOR` references after its sources in the
/// handle list): 0 in most surfaces, where the BL and the next 14 bits
/// read as `RS 0x05A2` (0x04A2); 1 once a region reactor is attached
/// (the tutorials' "EG" in Corridor-5b and Corridor-5c, the same record
/// as Corridor-5a's but for that reference).
// ponytail: the second BL, the 4 bits and the eight bytes are not named.
fn marker(bits: &mut Bits<'_>) -> Option<usize> {
    read_marker(bits, TrailerExpectation::Any)
}

const OLDER_MARKER: [u8; 8] = [0, 0, 0, 0, 0, 3, 0x44, 0x0A];

enum TrailerExpectation {
    Any,
    AlternateCompactCount,
    WideCount,
}

fn read_marker(bits: &mut Bits<'_>, expectation: TrailerExpectation) -> Option<usize> {
    let header = bits.raw_long()?;
    let reactors = usize::try_from(bits.bit_long()?).ok().filter(|n| *n <= bits.remaining())?;
    if matches!(expectation, TrailerExpectation::Any) {
        bits.bit_long()?;
        (bits.bits_value(4)? == 0b0010 && matches!(bits.raw_short_byte()?, 4 | 5)).then_some(())?;
        let k = usize::from(bits.raw_short_byte()?);
        bits.skip(16 * k)?;
        let at = bits.pos;
        if !OLDER_MARKER.iter().all(|c| bits.raw_short_byte() == Some(*c)) {
            bits.pos = at;
        }
        return b"MMS01".iter().all(|c| bits.raw_short_byte() == Some(*c)).then_some(bits.pos);
    }
    let tag = (bits.bits_value(6)?, bits.raw_short_byte()?);
    let extended_count = header == 0x01df_ffff && matches!(tag, (17, 130) | (20, 98));
    let extended_reference = header == -1 && matches!(tag, (16, 18) | (16, 34));
    let extended = match expectation {
        TrailerExpectation::Any => false,
        TrailerExpectation::AlternateCompactCount => extended_count,
        TrailerExpectation::WideCount => extended_reference && tag.1 == 18,
    };
    // These layouts place the format byte before the word count.
    (reactors == 0 && extended && bits.raw_short_byte()? == 5).then_some(())?;
    let k = usize::from(bits.raw_short_byte()?);
    bits.skip(16 * k)?;
    (b"MMS01".iter().all(|c| bits.raw_short_byte() == Some(*c))).then_some(bits.pos)
}

/// The definitions of a surface body, checked by the marker that follows.
/// A surface in the no-definitions form reads an empty list (form
/// [`DefinitionsForm::Empty`]), so `None` keeps meaning "not read".
pub(super) fn definitions(data: &[u8], start: usize, end: usize) -> Option<Definitions> {
    let at = definitions_at(data, start, end)?;
    let mut bits = Bits::new(data, at, end);
    if let Some(found) = read_definitions(&mut bits).filter(|_| marker(&mut bits).is_some()) {
        return Some(found);
    }
    if definitions_count(data, start, end).is_some() {
        return None;
    }
    let mut bits = Bits::new(data, at, end);
    bits.skip(111)?;
    marker(&mut bits)?;
    Some(Definitions { list: Vec::new(), auto_rebuild: false, ranges: Vec::new(), ranges_at: None, form: DefinitionsForm::Empty })
}

/// Where the triangulation starts: after the definitions, or (a surface
/// without definitions, and the older format) after 111 bits.
// ponytail: the 111 bits are skipped by length (the same in every sample).
fn triangulation_at(data: &[u8], start: usize, end: usize) -> Option<usize> {
    let at = definitions_at(data, start, end)?;
    let mut bits = Bits::new(data, at, end);
    if let Some(pos) = read_definitions(&mut bits).and_then(|_| marker(&mut bits)) {
        return Some(pos);
    }
    let mut bits = Bits::new(data, at, end);
    bits.skip(111)?;
    marker(&mut bits)
}

/// A triangulation at `pos` and where it ends. A surface with no
/// triangulation keeps its shell: the four bounding corners at the drawing
/// extremes (`Surface-2.dwg` "EG", the snapshot-only surface of
/// `Pipe Networks-3B.dwg`), with no incident triangle and no triangles.
fn read_at(data: &[u8], pos: usize, end: usize) -> Option<(TinSurface, usize)> {
    let mut bits = Bits::new(data, pos, end);
    let count = usize::try_from(bits.bit_long()?).ok()?;
    if count < 4 || count.checked_mul(VERTEX_BITS)? > bits.remaining() {
        return None;
    }
    let mut corners = [0u32; 4];
    for corner in &mut corners {
        *corner = u32::try_from(bits.bit_long()?).ok()?;
        if *corner as usize >= count {
            return None;
        }
    }
    let first = bits.raw_long()?;
    if first & (CORNER_FLAG | 0x80) == 0 {
        return None;
    }
    bits.pos -= 32;
    let mut vertices = Vec::with_capacity(count);
    for _ in 0..count {
        let flags = bits.raw_long()?;
        let triangle = bits.raw_long()?;
        let position = Vector3::new(bits.raw_double()?, bits.raw_double()?, bits.raw_double()?);
        if !(position.x.is_finite() && position.y.is_finite() && position.z.is_finite()) {
            return None;
        }
        vertices.push(TinVertex {
            position,
            flags,
            triangle,
        });
    }
    if corners
        .iter()
        .any(|&c| vertices[c as usize].flags & CORNER_FLAG == 0)
    {
        return None;
    }
    let triangle_count = usize::try_from(bits.bit_long()?).ok()?;
    if triangle_count.checked_mul(TRIANGLE_BITS)? > bits.remaining() {
        return None;
    }
    // A corner-only shell (the application's record for a surface it has
    // not built) has no triangles; anything else needs at least the hull.
    if triangle_count == 0 && count != 4 {
        return None;
    }
    let mut triangles = Vec::with_capacity(triangle_count);
    for _ in 0..triangle_count {
        let mut v = [0i32; 8];
        for x in &mut v {
            *x = bits.raw_long()?;
        }
        let flags = v[6];
        // A deleted triangle keeps its place (neighbors count it) with -1 vertices.
        let deleted = flags & DELETED_FLAG != 0;
        let mut vertex = [0u32; 3];
        for (out, &x) in vertex.iter_mut().zip(&v[..3]) {
            if !(deleted && x == -1) && (x < 0 || x as usize >= count) {
                return None;
            }
            *out = x as u32;
        }
        let neighbors = [v[3], v[4], v[5]];
        if neighbors.iter().any(|n| *n < -1 || *n as i64 >= triangle_count as i64) {
            return None;
        }
        triangles.push(TinTriangle {
            vertices: vertex,
            neighbors,
            flags,
        });
    }
    Some((
        TinSurface {
            vertices,
            triangles,
            corners,
        },
        bits.pos,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    const NATIVE_TIN_31_DEFINITIONS: &[u8] = include_bytes!(
        "../../../../tests/fixtures/civil-tin-definition-count/tin-31-definitions.bin"
    );
    const NATIVE_TIN_32_DEFINITIONS: &[u8] = include_bytes!(
        "../../../../tests/fixtures/civil-tin-definition-count/tin-32-definitions.bin"
    );

    #[test]
    fn reads_native_tin_definitions_across_the_31_operation_threshold() {
        for (body, expected) in [
            (NATIVE_TIN_31_DEFINITIONS, 31),
            (NATIVE_TIN_32_DEFINITIONS, 32),
        ] {
            let mut bits = Bits::new(body, 0, body.len() * 8);
            let definitions = read_definitions(&mut bits)
                .unwrap_or_else(|| panic!("read all {expected} stored definitions"));
            assert_eq!(definitions.list.len(), expected);
            assert!(definitions.list.iter().all(|d| matches!(
                d.operation,
                TinOperation::Breaklines(TinBreaklineType::Standard, _)
            )));
            assert!(marker(&mut bits).is_some());
        }
    }

    #[test]
    fn finds_native_tin_mesh_after_extended_definitions() {
        for (body, vertices, visible_triangles) in [
            (NATIVE_TIN_31_DEFINITIONS, 97, 120),
            (NATIVE_TIN_32_DEFINITIONS, 100, 124),
        ] {
            let end = body.len() * 8;
            let mut bits = Bits::new(body, 0, end);
            read_definitions(&mut bits).expect("read the mesh's preceding definitions");
            let start = marker(&mut bits).expect("find the mesh marker after the definitions");
            let (surface, _) = read_at(body, start, end).expect("read the native TIN mesh");
            assert_eq!(surface.vertices.len(), vertices);
            assert_eq!(surface.visible_triangles().count(), visible_triangles);
        }
    }

    fn bits_of(s: &str) -> Vec<u8> {
        let s: Vec<u8> = s.bytes().filter(|b| *b == b'0' || *b == b'1').collect();
        s.chunks(8).map(|c| c.iter().enumerate().fold(0u8, |a, (i, b)| a | ((b - b'0') << (7 - i)))).collect()
    }

    /// The empty-surface shell of the tutorials' Surface-2.dwg ("EG"): the
    /// four bounding corners at the drawing extremes, no triangles.
    fn empty_shell() -> String {
        let max = format!("{}11101111 01111111", "1".repeat(48)); // RD f64::MAX (0x7FEF_FFFF_FFFF_FFFF)
        let corner = |i: &str| match i {
            "0" => "10".to_string(),
            _ => format!("01 {:08b}", i.parse::<u8>().unwrap()),
        };
        let vertex = format!("01000000 00000000 00000000 00000000 {} {max} {max} {max}", "1".repeat(32));
        format!(
            "01 00000100 {} {} {} {} {} {} {} {} 10",
            corner("0"),
            corner("1"),
            corner("2"),
            corner("3"),
            vertex,
            vertex,
            vertex,
            vertex
        )
    }

    #[test]
    fn reads_an_empty_surface_shell() {
        let b = bits_of(&empty_shell());
        let (surface, end) = read_at(&b, 0, b.len() * 8).unwrap();
        assert_eq!(surface.vertices.len(), 4);
        assert!(surface.vertices.iter().all(|v| v.flags == 0x40 && v.triangle == -1));
        assert_eq!(surface.corners, [0, 1, 2, 3]);
        assert!(surface.triangles.is_empty());
        assert!(surface.visible_triangles().next().is_none());
        assert_eq!(end, empty_shell().chars().filter(|c| *c == '0' || *c == '1').count());
        // The shell is exactly four corners: any other vertex count with no
        // triangles is not a triangulation.
        let five = empty_shell().replacen("00000100", "00000101", 1);
        assert!(read_at(&bits_of(&five), 0, five.len() * 8).is_none());
    }

    #[test]
    fn reads_the_elevation_ranges() {
        // One range as a surface from a 5 x 5 grid writes it: red (0xC3000001),
        // 5 to 13, areas 1600 and 1627.5, extents (0, 0)-(40, 40), 32
        // triangles, BD 0, volume 5100, two by-layer colors, BS -2 x 3.
        let bytes = |v: &[u8]| v.iter().map(|b| format!("{b:08b}")).collect::<String>();
        let bd = |v: f64| format!("00{}", bytes(&v.to_le_bytes()));
        let rd = |v: f64| bytes(&v.to_le_bytes());
        let color = |v: u32| format!("00{}", bytes(&v.to_le_bytes()));
        let range = format!(
            "{} 00000000 {} {} {} {} {} {} {} {} 0100100000 10 {} 10 {} 00000000 10 {} 00000000 {} 10 10",
            color(0xC300_0001),
            bd(5.0),
            bd(13.0),
            bd(1600.0),
            bd(1627.5),
            rd(0.0),
            rd(0.0),
            rd(40.0),
            rd(40.0),
            bd(5100.0),
            color(0xC100_0000),
            color(0xC100_0000),
            "00 11111110 11111111 ".repeat(3)
        );
        let tail = format!("00 {}", "0".repeat(24));
        for n in [0usize, 1, 2] {
            let s = format!("00 {:06b} {} {tail} 1", n, format!("10 {range} ").repeat(n));
            let b = bits_of(&s);
            let mut bits = Bits::new(&b, 0, b.len() * 8);
            let ranges = elevation_ranges(&mut bits).expect("the ranges read");
            assert_eq!(ranges.len(), n);
            for r in &ranges {
                assert_eq!(r.color(), Some(crate::types::Color::from_index(1)));
                assert_eq!((r.min_elevation, r.max_elevation), (5.0, 13.0));
                assert_eq!((r.area_2d, r.area_3d, r.triangles), (1600.0, 1627.5, 32));
            }
            assert_eq!(bits.pos, s.chars().filter(|c| *c == '0' || *c == '1').count() - 1);
        }
    }

    #[test]
    fn the_marker_counts_the_region_reactors() {
        // RL, BL n, 6 bits 100010, RC 5, RC 0 (no 2-byte items), "MMS01":
        // a surface without a region reactor (BL 0, the run reading as
        // RS 0x05A2) and the tutorials' Corridor-5b "EG" with one.
        let mms = "01001101 01001101 01010011 00110000 00110001";
        for count in ["10", "01 00000001"] {
            let s = format!("{} {count} 100010 00000101 00000000 {mms}", "1".repeat(32));
            let b = bits_of(&s);
            let mut bits = Bits::new(&b, 0, b.len() * 8);
            assert_eq!(marker(&mut bits), Some(s.chars().filter(|c| *c == '0' || *c == '1').count()));
        }
        // Any other run after the count is not the marker.
        let s = format!("{} 10 100011 00000101 00000000 {mms}", "1".repeat(32));
        let b = bits_of(&s);
        assert!(marker(&mut Bits::new(&b, 0, b.len() * 8)).is_none());
    }

    #[test]
    fn reads_minimize_flat_areas_a_tin_file_and_a_grading_group() {
        // Minimize flat areas with every option (BL 1, BL 0, BL 15), as the
        // application writes it; a TIN file's FILETIME 0x01DD2E44C7AF9BE4;
        // a grading group's surface, no data.
        let guid = "0".repeat(128);
        let minimize = format!("0100011001 0100001001 0100010000 {guid} 10 0100000001 10 0100001111");
        let tin_file = format!("0100000101 0100001001 0100010000 {guid} 10 00 01000100 00101110 11011101 00000001 00 11100100 10011011 10101111 11000111");
        let grading = format!("0100011101 0100001001 0100010000 {guid} 10");
        let b = bits_of(&format!("{minimize} {tin_file} {grading} 10"));
        let mut bits = Bits::new(&b, 0, b.len() * 8);
        assert_eq!(read_operation(&mut bits).unwrap().operation, TinOperation::MinimizeFlatAreas { counts: [1, 0], options: 15 });
        assert_eq!(read_operation(&mut bits).unwrap().operation, TinOperation::TinFile { file_time: 0x01DD_2E44_C7AF_9BE4 });
        assert_eq!(read_operation(&mut bits).unwrap().operation, TinOperation::GradingGroup);
        assert_eq!(bits.pos, 3 * (30 + 128 + 2) + 22 + 68);
    }

    #[test]
    fn reads_a_simplify() {
        // Point removal limited to an elevation change of 0.75 (options 2),
        // with the unused percentage 5000.0 as stored, the surface border as
        // region and four points removed; then edge contraction of 25 %.
        let guid = "0".repeat(128);
        let head = format!("0100101011 0100001001 0100010000 {guid} 10");
        let change = "10 0100000010 00 0000000000000000000000000000000000000000100010001011001101000000 \
                      00 0000000000000000000000000000000000000000000000001110100000111111 10 0100000100";
        let contraction = "0100000001 0100000001 00 0000000000000000000000000000000000000000000000000011100101000000 10 10 0100000010";
        let b = bits_of(&format!("{head} {change} {head} {contraction}"));
        let mut bits = Bits::new(&b, 0, b.len() * 8);
        assert_eq!(
            read_operation(&mut bits).unwrap().operation,
            TinOperation::Simplify { method: 0, options: 2, percentage: 5000.0, elevation_change: 0.75, region: 0, removed: 4 }
        );
        assert_eq!(
            read_operation(&mut bits).unwrap().operation,
            TinOperation::Simplify { method: 1, options: 1, percentage: 25.0, elevation_change: 0.0, region: 0, removed: 2 }
        );
    }

    #[test]
    fn reads_kind_36_vertices_and_the_following_definition() {
        let guid = "0".repeat(128);
        let vertices = [1.25f64, -2.5, 3.0, 4.0, 5.0, -6.0];
        let coordinates: String = vertices
            .into_iter()
            .flat_map(f64::to_le_bytes)
            .map(|byte| format!("{byte:08b}"))
            .collect();
        // BL kind, flags and GUID length, GUID, BL named, BL vertex count, RD pairs.
        let first = format!("0100100100 0100001001 0100010000 {guid} 10 0100000011 {coordinates}");
        let next = format!("10 0100001001 0100010000 {guid} 10");
        let data = bits_of(&format!("{first} {next}"));
        let end = first.bytes().chain(next.bytes()).filter(|b| matches!(b, b'0' | b'1')).count();
        let mut bits = Bits::new(&data, 0, end);

        assert_eq!(
            read_operation(&mut bits).unwrap().operation,
            TinOperation::DeleteVertices(vec![Vector2::new(1.25, -2.5), Vector2::new(3.0, 4.0), Vector2::new(5.0, -6.0)])
        );
        assert_eq!(bits.pos, end - 152);
        assert_eq!(read_operation(&mut bits).unwrap().operation, TinOperation::PointGroup);
        assert_eq!(bits.pos, end);
    }

    #[test]
    fn reads_a_raise_and_a_kind_40_then_stops_at_an_unknown_kind() {
        // BL 17, BL 9, BL 16, GUID, BL 0, BD 1.5; BL 40, BL 9, BL 16, GUID,
        // BL 0, BL 1; then BL 41, BL 9, BL 16.
        let guid = "0".repeat(128);
        let raise = format!(
            "0100010001 0100001001 0100010000 {guid} 10 00{}1111100000111111",
            "0".repeat(48)
        );
        let kind_40 = format!("0100101000 0100001001 0100010000 {guid} 10 0100000001");
        let b = bits_of(&format!("{raise} {kind_40} 0100101001 0100001001 0100010000 {guid} 10 {}", "0".repeat(16)));
        let mut bits = Bits::new(&b, 0, b.len() * 8);
        assert_eq!(read_operation(&mut bits).unwrap().operation, TinOperation::Raise(1.5));
        assert_eq!(bits.pos, 30 + 128 + 2 + 66);
        assert_eq!(read_operation(&mut bits).unwrap().operation, TinOperation::Kind40(1));
        assert_eq!(bits.pos, 2 * (30 + 128 + 2) + 66 + 10);
        assert!(read_operation(&mut bits).is_none());
    }

    fn legacy_test_trailer(flags: u8, layout: u8) -> Vec<u8> {
        [0xff, 0xff, 0xdf, 0x01, 0x80 | flags, layout, 5, 6]
            .into_iter()
            .chain([0; 12])
            .chain(*b"MMS01")
            .collect()
    }

    #[test]
    fn reads_extended_marker_metadata_for_legacy_tin_definitions() {
        for (flags, layout) in [(17, 130), (20, 98)] {
            let mut bytes = legacy_test_trailer(flags, layout);
            let end = bytes.len() * 8;
            assert_eq!(marker(&mut Bits::new(&bytes, 0, end)), Some(end));

            bytes[7] = 5;
            assert!(marker(&mut Bits::new(&bytes, 0, end)).is_none());
        }
    }

    #[test]
    fn reads_extended_marker_with_an_all_ones_header() {
        for (layout, words) in [(0x12, 6), (0x22, 2)] {
            let bytes: Vec<u8> = [0xff, 0xff, 0xff, 0xff, 0x90, layout, 5, words]
                .into_iter()
                .chain(vec![0; 2 * usize::from(words)])
                .chain(*b"MMS01")
                .collect();
            let end = bytes.len() * 8;
            assert_eq!(marker(&mut Bits::new(&bytes, 0, end)), Some(end));
        }
    }

    #[test]
    fn reads_legacy_count_with_a_validated_definition_trailer() {
        let guid = "0".repeat(128);
        let definition = format!("10 0100001001 0100010000 {guid} 10");
        let trailer: String = legacy_test_trailer(20, 98).into_iter()
            .map(|byte| format!("{byte:08b}"))
            .collect();
        let body = format!(
            "0011010010 00000010 00000010 10100000 10 10 00 00001100 10000000 1 {} {}1000 {trailer}",
            definition.repeat(70),
            "0".repeat(34),
        );
        let bytes = bits_of(&body);
        let end = body.bytes().filter(|b| matches!(b, b'0' | b'1')).count();
        let mut bits = Bits::new(&bytes, 0, end);

        let found = read_definitions(&mut bits).expect("read the legacy count");
        assert_eq!(found.list.len(), 70);
        assert!(found.list.iter().all(|d| d.operation == TinOperation::PointGroup));
        assert_eq!(marker(&mut bits), Some(end));
    }

    /// From 256 definitions the head's counts take the BL's 32-bit form
    /// (#1417); `read_definitions` starts five bits into the first one,
    /// where `definitions_at` leaves it.
    #[test]
    fn reads_256_definitions_from_the_long_count() {
        let long = |n: i32| format!("00{}", n.to_le_bytes().iter().map(|b| format!("{b:08b}")).collect::<String>());
        let definition = format!("10 0100001001 0100010000 {} 10", "0".repeat(128));
        let body = format!(
            "00000001 {} {} 0100000001 0100000001 0100000001 10 0100010010 {} {}1000",
            long(256),
            long(256),
            definition.repeat(256),
            "0".repeat(34),
        );
        let end = body.bytes().filter(|b| matches!(b, b'0' | b'1')).count();
        let bytes = bits_of(&body);
        let mut bits = Bits::new(&bytes, 13, end);
        let found = read_definitions(&mut bits).expect("read the long count");
        assert_eq!(found.list.len(), 256);
        assert_eq!(found.form, DefinitionsForm::LongCount);
        assert_eq!(bits.pos, end);
    }

    #[test]
    fn reads_wide_definition_count_before_an_extended_trailer() {
        let count = 1536_i32;
        let count_bits: String = count.to_le_bytes().into_iter().map(|byte| format!("{byte:08b}")).collect();
        let head = format!("0000000000 10100000 00000000 00000 {count_bits} 0100000010 0100000001 0100000001 10 0100000001");
        let definition = format!("10 0100001001 0100010000 {} 10", "0".repeat(128));
        let trailer: String = [0xff, 0xff, 0xff, 0xff, 0x90, 0x12, 5, 6].into_iter()
            .chain([0; 12]).chain(*b"MMS01")
            .map(|byte| format!("{byte:08b}")).collect();
        let body = format!("{head} {} {}1000 {trailer}", definition.repeat(count as usize), "0".repeat(34));
        let end = body.bytes().filter(|byte| matches!(byte, b'0' | b'1')).count();
        let bytes = bits_of(&body);
        let mut bits = Bits::new(&bytes, 0, end);
        let found = read_definitions(&mut bits).expect("read the wide count");
        assert_eq!(found.list.len(), count as usize);
        assert!(found.list.iter().all(|d| d.operation == TinOperation::PointGroup));
        assert_eq!(marker(&mut bits), Some(end));
        assert!(read_definitions(&mut Bits::new(&bytes, 0, end - 1)).is_none());

        let wrong_count = format!("0000000000 10100000 00000000 00000 {}",
            (count + 1).to_le_bytes().into_iter().map(|byte| format!("{byte:08b}")).collect::<String>());
        let broken = bits_of(&body.replacen(&format!("0000000000 10100000 00000000 00000 {count_bits}"), &wrong_count, 1));
        assert!(read_definitions(&mut Bits::new(&broken, 0, end)).is_none());
    }

    #[test]
    fn compact_reference_requires_agreeing_filenames_and_decimal_suffixes() {
        let mut strings = ["", "", "../Terrain.dwg", "AeccDbSurfaceTin", "Old/Terrain.dwg:Survey",
            "Survey (2) (1)", "Description", ""].map(String::from);
        assert_eq!(compact_reference_name(&strings), Some("Survey (2) (1)"));
        strings[2] = "../Different.dwg".to_owned();
        assert_eq!(compact_reference_name(&strings), None);
        strings[2] = "../Terrain.dwg".to_owned();
        strings[5] = "Survey (2) (west)".to_owned();
        assert_eq!(compact_reference_name(&strings), None);
    }

    #[test]
    fn reads_the_head_of_a_created_and_of_a_rebuilt_snapshot() {
        let guid = "0".repeat(128);
        let kind_40 = format!("0100101000 0100001001 0100010000 {guid} 10 10");
        let tail = format!("00{} 00{} 00", "0".repeat(32), "0".repeat(32));
        for field in ["00001100 10000000 1", "00001010 00001000 10000000 1"] {
            let b = bits_of(&format!("0000101000 00001010 00000010 10000000 10 10 00 {field} {kind_40} {tail}"));
            let mut bits = Bits::new(&b, 0, b.len() * 8);
            let found = read_definitions(&mut bits).unwrap();
            assert_eq!(found.list[0].operation, TinOperation::Kind40(0));
            assert_eq!(bits.pos, 40 + field.replace(' ', "").len() + 162 + 70);
        }
    }
}
