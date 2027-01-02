//! Alignments of fixed lines with free arcs and spiral-curve-spirals
//! between them (`AECC_ALIGNMENT`).

use super::support::*;
use super::tree::{ensure_alignment_tree, KEY_ALIGNMENT_STYLES, KEY_DEFAULT_FEATURE, KEY_SITELESS};
use crate::entities::EntityCommon;
use crate::error::DxfError;
use crate::io::dwg::dwg_stream_writers::DwgMergedWriter;
use crate::classes::aec::civil::alignment::{scs_pieces, transition_fault, ONE_SIDED, SOLVED, CriticalStationData, SuperelevationCurveData, MANUAL_SETTINGS, MANUAL_STATION, SUPERELEVATION_SEGMENTS, pieces_with_curvature, AlignmentAnchor, AlignmentElement, AlignmentElementKind, AlignmentPiece};
use crate::types::{Handle, Vector2};
use crate::CadDocument;

/// Element kind of a line, and the constraint of a fixed line.
const LINE: i32 = 257;
const FIXED: i16 = 0;
/// Element kind of an arc, and the constraint of an arc fitted between
/// two lines.
const ARC: i32 = 258;
const BETWEEN_LINES: i32 = 29;
/// Constraint of a fixed arc (an offset alignment's arcs).
const FIXED_ARC: i32 = 2;
/// Constraint of a best-fit arc's regression record.
const BEST_FIT_ARC: i32 = 46;
/// Element kind and constraint of a widening transition of an offset
/// alignment (its points).
const TRANSITION: i32 = 267;
const POINT_SETS: i32 = 3;
/// Element kind of a spiral-curve-spiral and its constraint between two
/// lines.
const SPIRAL_CURVE_SPIRAL: i32 = 260;
const SCS_BETWEEN_LINES: i32 = 0;
/// The constraints of a spiral-curve-spiral between lines with a spiral
/// on one side only (with [`ONE_SIDED`]): the spiral in's, the spiral out's.
const SCS_SPIRAL_IN_ONLY: i32 = 2;
const SCS_SPIRAL_OUT_ONLY: i32 = 6;
/// Element kind of a spiral.
const SPIRAL: i32 = 259;
/// Element kind of a floating spiral-spiral-curve leaving the curve
/// before it (its constraint 1; the record body opens with an unnamed
/// long the reader skips).
const FLOATING_SPIRAL_SPIRAL_CURVE: i32 = 266;
/// Flags of an arc edge in the companion topology, besides the line flags.
pub(super) const ARC_EDGE: i32 = 0x010F_0000;

/// The type of a written alignment: a centerline, a utility alignment or a
/// rail alignment with its track gauge.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum AlignmentKind {
    Centerline,
    Utility,
    Rail { gauge: f64 },
}

/// What an alignment does at an inner vertex.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum VertexCurve {
    /// The lines meet at the vertex.
    None,
    /// A free arc of this radius, tangent to the lines before and after
    /// the vertex.
    Arc(f64),
    /// A free spiral-curve-spiral between the lines: spirals of these
    /// lengths and an arc of this radius.
    SpiralCurveSpiral { spiral_in: f64, radius: f64, spiral_out: f64 },
    /// A free spiral-curve-spiral between the lines with spirals of
    /// `shape`: each spiral its own length, one of them 0 for a spiral on
    /// that side only (Civil 3D then writes the record without the zero
    /// length). `SpiralCurveSpiral` is this with clothoids on both sides.
    Transitions { spiral_in: f64, radius: f64, spiral_out: f64, shape: crate::classes::aec::civil::SpiralShape },
    /// A fixed arc from this vertex through `mid` to the next vertex: it
    /// replaces the segment between them (no line is written there), the
    /// lines before and after keep those vertices as their ends, and the
    /// record stores the arc's three points. The arc need not be tangent
    /// to the lines.
    FixedArc { mid: Vector2 },
    /// A free arc of this radius replacing the segment from this vertex to
    /// the next one: fitted tangent to the lines before and after it,
    /// whose stored ends stand at the arc's ends (the application solves
    /// its tangent points on the two lines).
    FreeArc(f64),
    /// A best-fit arc replayed as its primitives, ending the alignment:
    /// the fixed arc of the fit through `start`, `mid` and `end` (the
    /// regression's circle; `start` stands where the line before meets
    /// it), then the recorded floating spiral-spiral-curve that leaves the
    /// fit where its chain reaches the last vertex (spiralling out of the
    /// fit, reversing into an arc of `curve_radius` there). The leave
    /// point solves from the last vertex, the way the pair solves in a
    /// record, and is the fixed arc's stored end.
    BestFitArcTo {
        start: Vector2,
        mid: Vector2,
        end: Vector2,
        spiral_out: f64,
        spiral_in: f64,
        curve_radius: f64,
    },
}

impl VertexCurve {
    fn is_some(self) -> bool {
        self != VertexCurve::None
    }

    /// A curve that replaces the segment after its vertex instead of
    /// fitting at the vertex itself.
    pub(super) fn spans(self) -> bool {
        matches!(self, VertexCurve::FixedArc { .. } | VertexCurve::FreeArc(_) | VertexCurve::BestFitArcTo { .. })
    }

    fn valid(self) -> bool {
        let positive = |v: f64| v.is_finite() && v > 0.0;
        match self {
            VertexCurve::None => true,
            VertexCurve::Arc(r) | VertexCurve::FreeArc(r) => positive(r),
            VertexCurve::SpiralCurveSpiral { spiral_in, radius, spiral_out } => positive(spiral_in) && positive(radius) && positive(spiral_out),
            VertexCurve::Transitions { spiral_in, radius, spiral_out, shape } => transition_fault(spiral_in, radius, spiral_out, shape).is_none(),
            VertexCurve::FixedArc { mid } => mid.x.is_finite() && mid.y.is_finite(),
            VertexCurve::BestFitArcTo { start, mid, end, spiral_out, spiral_in, curve_radius } => {
                [start, mid, end].iter().all(|p| p.x.is_finite() && p.y.is_finite())
                    && positive(spiral_out)
                    && positive(spiral_in)
                    && positive(curve_radius)
            }
        }
    }
}

/// Why the curves fitted at the vertices cannot be built, or `None` when
/// this finds no reason (the solve still decides): a spiral-curve-spiral
/// whose spirals cannot be drawn (see [`transition_fault`]), spirals that
/// turn more than the lines do, or curves that need more of a line than
/// it has. Vertices are counted from 1; only curves fitted at a vertex
/// are looked at.
fn curve_fault(vertices: &[Vector2], curves: &[VertexCurve]) -> Option<String> {
    if curves.iter().any(|c| c.spans()) {
        return None;
    }
    for (j, c) in curves.iter().enumerate() {
        if let VertexCurve::Transitions { spiral_in, radius, spiral_out, shape } = *c {
            if let Some(fault) = transition_fault(spiral_in, radius, spiral_out, shape) {
                return Some(format!("the curve at vertex {}: {fault}", j + 2));
            }
        }
    }
    // How much of the line before and after its vertex each curve takes.
    let mut taken = Vec::with_capacity(curves.len());
    for (j, c) in curves.iter().enumerate() {
        if !matches!(c, VertexCurve::Arc(_) | VertexCurve::SpiralCurveSpiral { .. } | VertexCurve::Transitions { .. }) {
            taken.push((0.0, 0.0));
            continue;
        }
        let (a, pi, b) = (vertices[j], vertices[j + 1], vertices[j + 2]);
        let (u, v) = (pi - a, b - pi);
        let (u, v) = (u * (1.0 / u.length()), v * (1.0 / v.length()));
        // The same curve between lines long enough for any curve.
        let far = 1e5 + (a.distance(&pi) + pi.distance(&b)) * 10.0;
        let alone = [pi - u * far, pi, pi + v * far];
        let pieces = pieces_with_curvature(&elements(&alone, std::slice::from_ref(c)));
        let expected = match c {
            VertexCurve::Arc(_) => 1,
            VertexCurve::Transitions { spiral_in, spiral_out, .. } => scs_pieces(*spiral_in, *spiral_out),
            _ => 3,
        };
        let turn = u.cross(&v).atan2(u.dot(&v));
        if turn.abs() <= 1e-9 || turn.abs() >= std::f64::consts::PI - 1e-9 {
            return Some(format!("the lines do not turn at vertex {}, or turn back on themselves", j + 2));
        }
        if pieces.len() != expected + 2 {
            return Some(format!("the curve at vertex {}: its spirals turn more than the lines do there", j + 2));
        }
        let before = pieces[0].2.last()?.distance(&pi);
        let after = pieces[pieces.len() - 1].2.first()?.distance(&pi);
        taken.push((before, after));
    }
    // The solve's own allowance for rounding (see `solve`).
    let scale = vertices.iter().map(|p| p.x.abs().max(p.y.abs())).fold(1.0, f64::max);
    for i in 0..vertices.len() - 1 {
        let need = if i > 0 { taken[i - 1].1 } else { 0.0 } + taken.get(i).map(|t| t.0).unwrap_or(0.0);
        let length = vertices[i].distance(&vertices[i + 1]);
        if need > length + 1e-9 * scale {
            return Some(format!("the curves need {need:.4} of the {length:.4} long line from vertex {} to vertex {}", i + 1, i + 2));
        }
    }
    None
}

/// The design elements of an alignment through `vertices`: the lines (ids
/// 1..m in station order over the written segments) then a curve element
/// per curve (ids after the lines, in station order), linked along the
/// path in station order. A spanning curve replaces the segment after its
/// vertex: that segment gets no line, the arc runs from this vertex to
/// the next one.
pub(super) fn elements(vertices: &[Vector2], curves: &[VertexCurve]) -> Vec<AlignmentElement> {
    let n = vertices.len() - 1;
    // Line `i` is not written when the curve at vertex `i` spans (a
    // spanning curve sits at vertex `j + 1` in `curves[j]` and replaces
    // segment `j + 1`).
    let dropped: Vec<bool> = (0..n).map(|i| i > 0 && curves.get(i - 1).map(|c| c.spans()).unwrap_or(false)).collect();
    // A spanning curve needs the segment after its vertex to exist and,
    // for a free arc (fitted to the written lines on either side), a
    // written line before and after it. The rest is refused (the solve
    // reports it).
    for (j, c) in curves.iter().enumerate() {
        if c.spans() && (j + 1 >= n || (matches!(c, VertexCurve::FreeArc(_)) && (dropped[j] || dropped.get(j + 2).copied().unwrap_or(false)))) {
            return Vec::new();
        }
    }
    // The station walk: every written line, then the curve at its end
    // vertex — the steps in station order (a best-fit group writes two
    // records: the fit's fixed arc, then the floating spiral-spiral-curve
    // running to the last vertex).
    let mut steps: Vec<(bool, usize)> = Vec::new();
    for (j, &is_dropped) in dropped.iter().enumerate() {
        if !is_dropped {
            steps.push((true, j));
        }
        if curves.get(j).map(|c| c.is_some()).unwrap_or(false) {
            steps.push((false, j));
        }
    }
    let step_kinds: Vec<Vec<AlignmentElementKind>> = steps
        .iter()
        .map(|(line, j)| {
            if *line {
                vec![AlignmentElementKind::FixedLine { start: vertices[*j], end: vertices[*j + 1] }]
            } else {
                match curves[*j] {
                    VertexCurve::Arc(radius) | VertexCurve::FreeArc(radius) => vec![AlignmentElementKind::FreeArc { radius }],
                    VertexCurve::SpiralCurveSpiral { spiral_in, radius, spiral_out } => vec![AlignmentElementKind::FreeSpiralCurveSpiral { spiral_in, radius, spiral_out, shape: crate::classes::aec::civil::SpiralShape::Clothoid }],
                    VertexCurve::Transitions { spiral_in, radius, spiral_out, shape } => vec![AlignmentElementKind::FreeSpiralCurveSpiral { spiral_in, radius, spiral_out, shape }],
                    VertexCurve::FixedArc { mid } => vec![AlignmentElementKind::FixedArc { start: vertices[*j + 1], mid, end: vertices[*j + 2] }],
                    // The fit's stored three points; where the tail leaves
                    // the fit solves from the last vertex (the recorded
                    // design's junction), and the tail ends there.
                    VertexCurve::BestFitArcTo { start, mid, end, spiral_out, spiral_in, curve_radius } => {
                        let Some((center, radius, ccw)) = super::super::alignment::circle(start, mid, end) else {
                            return Vec::new();
                        };
                        let Some(sweep) = super::super::alignment::reverse_curve_leave(center, radius, ccw, start, spiral_out, spiral_in, curve_radius, vertices[*j + 2]) else {
                            return Vec::new();
                        };
                        let a = (start.y - center.y).atan2(start.x - center.x) + if ccw { sweep } else { -sweep };
                        let leave = Vector2::new(center.x + radius * a.cos(), center.y + radius * a.sin());
                        vec![
                            AlignmentElementKind::FixedArc { start, mid, end: leave },
                            AlignmentElementKind::FloatingSpiralSpiralCurve { spiral_out, spiral_in, radius: curve_radius, end: vertices[*j + 2], shape: crate::classes::aec::civil::SpiralShape::Clothoid },
                        ]
                    }
                    VertexCurve::None => Vec::new(),
                }
            }
        })
        .collect();
    // The ids: every line, then the curves (the crate's record order),
    // both in station order; links run along the path.
    let lines: usize = step_kinds.iter().filter(|k| matches!(k.first(), Some(AlignmentElementKind::FixedLine { .. }))).count();
    let mut line_id = 0i16;
    let mut curve_id = lines as i16;
    let ids: Vec<Vec<i16>> = step_kinds
        .iter()
        .map(|k| {
            if matches!(k.first(), Some(AlignmentElementKind::FixedLine { .. })) {
                line_id += 1;
                vec![line_id]
            } else {
                (0..k.len())
                    .map(|_| {
                        curve_id += 1;
                        curve_id
                    })
                    .collect()
            }
        })
        .collect();
    let flat: Vec<(AlignmentElementKind, i16)> = step_kinds
        .iter()
        .zip(&ids)
        .flat_map(|(kinds, ids)| kinds.iter().zip(ids).map(|(kind, id)| (kind.clone(), *id)).collect::<Vec<_>>())
        .collect();
    // Chain the links over the flattened station order.
    let mut walked: Vec<AlignmentElement> = flat
        .into_iter()
        .scan(0i16, |prev, (kind, id)| {
            let e = AlignmentElement {
                id,
                previous: *prev,
                next: 0,
                kind: kind.clone(),
            };
            *prev = id;
            Some(e)
        })
        .collect();
    for i in 0..walked.len() {
        if i > 0 {
            walked[i - 1].next = walked[i].id;
        }
        if i + 1 == walked.len() {
            walked[i].next = 0;
        }
    }
    walked.sort_by_key(|e| e.id);
    walked
}
/// Key of the geometry stamp setting.
const STAMP: i32 = 0x0B00_1081;
/// Key of a curb return's curve parameters (a text, CG02).
const KEY_CURB_CURVE: i32 = 0x0400_D783;

/// The drawing's default alignment style: the first style of the style
/// tree's alignment style collection.
pub(super) fn default_style(doc: &CadDocument) -> Option<u64> {
    let tree = root_node(doc, 31)?;
    let o = object(doc, tree)?;
    let (data, start, end) = fields_of(o)?;
    let mut b = super::super::bits::Bits::new(data, start, end);
    (b.bit_long()? == 31).then_some(())?;
    let n = usize::try_from(b.bit_long()?).ok()?;
    let keys = (0..n).map(|_| b.bit_long()).collect::<Option<Vec<_>>>()?;
    let head = *o.decode().handles.get(keys.iter().position(|k| *k == KEY_ALIGNMENT_STYLES)?)?;
    object(doc, Handle::new(head))?.decode().handles.first().copied().filter(|h| *h != 0)
}

/// First text id given to a written companion (kept apart from the other
/// writers' ids).
pub(super) const FIRST_COMPANION_TAG: u32 = 0x8003_0001;

/// The default feature style of the siteless alignments.
pub(super) fn companion_node(doc: &CadDocument) -> Option<Handle> {
    let node = read_node(doc, root_node(doc, KEY_SITELESS)?)?;
    node.children.iter().find(|c| c.0 == KEY_DEFAULT_FEATURE).map(|c| Handle::new(c.1))
}

/// A 32-digit hexadecimal name, unique per call.
pub(super) fn new_name(seed: u64) -> String {
    use std::hash::{BuildHasher, Hasher};
    let now = web_time::SystemTime::now().duration_since(web_time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
    let half = |salt: u64| {
        let mut h = std::collections::hash_map::RandomState::new().build_hasher();
        h.write_u128(now);
        h.write_u64(seed ^ salt);
        h.finish()
    };
    format!("{:016x}{:016x}", half(1), half(2))
}

/// A point of the solved alignment path and the segment that starts there:
/// `None` a line, `Some(bulge)` an arc (`tan` of a quarter of its signed
/// angle, positive to the left).
pub(super) type PathPoint = (Vector2, Option<f64>);

/// The solved path of `elements` (the crate's own solver): each line from
/// its start, each arc from its start with its bulge, each spiral as
/// chords between its solved points, then the end. `None` when a curved
/// vertex has no turn or a curve is not positive, or the curves do not fit
/// on the lines (a line would run backwards or a piece is missing).
/// Whether `mid` leaves the chord `a`–`b` by more than rounding: the
/// vectors are differences of points up to `scale` from the origin, so
/// their cross product carries an error of about `f64::EPSILON * scale`
/// times the chord. A threshold of the coordinates alone refused short
/// arcs far from the origin (#1451).
fn leaves_chord(a: Vector2, b: Vector2, mid: Vector2, scale: f64) -> bool {
    mid.distance(&a) > 0.0 && mid.distance(&b) > 0.0 && (b - a).cross(&(mid - a)).abs() > 1e-12 * scale * a.distance(&b)
}

pub(super) fn solve(vertices: &[Vector2], curves: &[VertexCurve], elements: &[AlignmentElement]) -> Option<Vec<PathPoint>> {
    let n = vertices.len() - 1;
    // Line `i` is not written when the curve at vertex `i` spans.
    let dropped: Vec<bool> = (0..n).map(|i| i > 0 && curves.get(i - 1).map(|c| c.spans()).unwrap_or(false)).collect();
    let kept: Vec<usize> = (0..n).filter(|i| !dropped[*i]).collect();
    let scale = vertices.iter().map(|p| p.x.abs().max(p.y.abs())).fold(1.0, f64::max);
    for (j, c) in curves.iter().enumerate() {
        let at = |i: usize| dropped.get(i).copied().unwrap_or(false);
        match *c {
            VertexCurve::None => {}
            // A curve fitted at the vertex needs the written lines before
            // and after it, and the lines have to turn.
            VertexCurve::Arc(_) | VertexCurve::SpiralCurveSpiral { .. } | VertexCurve::Transitions { .. } => {
                (c.valid() && !at(j) && !at(j + 1) && j + 2 < vertices.len()).then_some(())?;
                let (u, v) = (vertices[j + 1] - vertices[j], vertices[j + 2] - vertices[j + 1]);
                let turn = u.cross(&v).atan2(u.dot(&v));
                (turn.abs() > 1e-9 && turn.abs() < std::f64::consts::PI - 1e-9).then_some(())?;
            }
            // A fixed arc through three points stands on its own (its ends
            // are this and the next vertex): the middle point must leave
            // the chord.
            VertexCurve::FixedArc { mid } => {
                (j + 2 < vertices.len()).then_some(())?;
                let (a, b) = (vertices[j + 1], vertices[j + 2]);
                leaves_chord(a, b, mid, scale).then_some(())?;
            }
            // A spanning free arc is fitted between the written lines on
            // either side, which have to turn.
            VertexCurve::FreeArc(radius) => {
                let positive = radius.is_finite() && radius > 0.0;
                (positive && j + 2 < n && !at(j) && !at(j + 2)).then_some(())?;
                let (u, v) = (vertices[j + 1] - vertices[j], vertices[j + 3] - vertices[j + 2]);
                let turn = u.cross(&v).atan2(u.dot(&v));
                (turn.abs() > 1e-9 && turn.abs() < std::f64::consts::PI - 1e-9).then_some(())?;
            }
            // The replayed best-fit group ends the alignment at the last
            // vertex, its fit's three points leave the chord, its tail
            // carries positive lengths and a positive radius, and its
            // arc's start lies on the line before it — the junction is
            // the fit's tangent foot there, so the companion path has no
            // gap.
            VertexCurve::BestFitArcTo { start, mid, end, spiral_out, spiral_in, curve_radius } => {
                let positive = |v: f64| v.is_finite() && v > 0.0;
                (c.valid() && j + 2 == vertices.len() - 1 && positive(spiral_out) && positive(spiral_in) && positive(curve_radius)).then_some(())?;
                leaves_chord(start, end, mid, scale).then_some(())?;
                let i = (0..=j).rev().find(|i| !at(*i))?;
                let (a, b) = (vertices[i], vertices[i + 1]);
                let along = b - a;
                let len = along.length();
                (len > 0.0 && along.cross(&(start - a)).abs() <= 1e-9 * scale * len).then_some(())?;
                let foot = (start - a).dot(&along);
                (foot >= -1e-9 * scale * len && foot <= len * len + 1e-9 * scale * len).then_some(())?;
            }
        }
    }
    let pieces = pieces_with_curvature(elements);
    let curve_pieces: usize = curves
        .iter()
        .map(|c| match c {
            VertexCurve::None => 0,
            VertexCurve::Arc(_) | VertexCurve::FreeArc(_) | VertexCurve::FixedArc { .. } => 1,
            VertexCurve::SpiralCurveSpiral { .. } => 3,
            VertexCurve::Transitions { spiral_in, spiral_out, .. } => scs_pieces(*spiral_in, *spiral_out),
            // The fit's arc, its two spirals and the tail's arc.
            VertexCurve::BestFitArcTo { .. } => 4,
        })
        .sum();
    let mut path: Vec<PathPoint> = Vec::new();
    let mut line = 0;
    for piece in &pieces {
        let (kind, _, points) = piece;
        if *kind == AlignmentPiece::Line {
            let (first, last) = (*points.first()?, *points.last()?);
            let vi = *kept.get(line)?;
            let along = vertices[vi + 1] - vertices[vi];
            (along.dot(&(last - first)) >= -1e-9 * scale * along.length()).then_some(())?;
            line += 1;
        }
        push_piece(&mut path, piece, scale);
    }
    (pieces.len() == kept.len() + curve_pieces && line == kept.len()).then_some(())?;
    path.push((*vertices.last()?, None));
    Some(path)
}

/// A solved piece added to a path: a line from its start (unless it has no
/// length), an arc from its start with its bulge, a spiral as chords
/// between its points.
fn push_piece(path: &mut Vec<PathPoint>, (kind, k, points): &(AlignmentPiece, f64, Vec<Vector2>), scale: f64) {
    let (first, last) = (points[0], points[points.len() - 1]);
    match kind {
        AlignmentPiece::Line => {
            if first.distance(&last) > 1e-12 * scale {
                path.push((first, None));
            }
        }
        AlignmentPiece::Curve => {
            let sweep = 2.0 * (first.distance(&last) * k.abs() / 2.0).min(1.0).asin() * k.signum();
            path.push((first, Some((sweep / 4.0).tan())));
        }
        _ => path.extend(points[..points.len() - 1].iter().map(|p| (*p, None))),
    }
}

/// The path of solved `elements` without its end point (see `solve`).
fn path_of(elements: &[AlignmentElement]) -> Vec<PathPoint> {
    let mut path = Vec::new();
    for piece in &pieces_with_curvature(elements) {
        push_piece(&mut path, piece, 1.0);
    }
    path
}

/// The companion of a siteless alignment (`AECC_FEATURE_STYLE` under the
/// default feature style): the alignment's site topology, its solved
/// path. Nodes are the path's ends (ids 1, 2) then its inner points (ids
/// 3...); the one edge runs through them with the outside face (1) on
/// both sides.
///
/// ```text
/// BS 0x04BE, BL text id, BL 0 (no children), BL 0, BL 32, BL 210,
/// 21 bits 000000110010000000110, BL 0x80000001,
/// nodes: BL next free id, BL n, BL first id, n x {3BD, 3 bits 010, BL next id}
/// edges: BL 2 (next free id), BL 1 slot, BL 0, BL 1 (id), BL 48, BL count, BL 0,
///        count x {BL kind (0 line, 1 arc, 2 last), BL flags, BL node, BL face,
///                 BL face, an arc: BD bulge, BL 0},
///        BL 0, BL 0 x 3
/// faces: BL 2, BL 1, the outside face {BL 1, BL 1, BL 7, BL 1, BL 1, BL 0}, BL 0,
///        6 x {BL 1, BL 100}, 6 x BL 0
/// references: the alignment (soft pointer), three empty soft pointers
/// texts: its name (32 hexadecimal digits), ""
/// ```
///
/// A segment's flags are 2, with 0x30 added when another segment follows
/// it and 0x010F0000 for an arc; the last point's are 10 (WA02, WA03).
///
/// An offset alignment's companion (`offset`) numbers its nodes from 2n + 1
/// (n nodes), gives every segment flags 10 and no faces (`BL 16` in place of
/// `BL 48`, faces `BL 2, BL 0, BL 0`), and refers to the alignment and one
/// empty soft pointer (AO14, AO21, AO22).
///
/// An offset profile's companion has no path (`BL 1, BL 0, BL 0` for the
/// nodes, segment flags 48, faces `BL 2, BL 0, BL 0`) and refers to the
/// profile and one empty soft pointer (OP01, OB01).
#[expect(clippy::too_many_arguments, reason = "one argument per field of the companion record it writes")]
fn write_companion(doc: &mut CadDocument, handle: Handle, owner: Handle, tag: u32, alignment: Handle, path: &[PathPoint], name: &str, offset: bool) -> Result<(), DxfError> {
    let n = path.len();
    let first = if n == 0 { 0 } else if offset { 2 * n as i32 + 1 } else { 1 };
    let node_of = |i: usize| -> i32 {
        if i == 0 {
            first
        } else if i + 1 == n {
            first + 1
        } else {
            first + 1 + i as i32
        }
    };
    let mut order: Vec<usize> = if n == 0 { Vec::new() } else { vec![0, n - 1] };
    order.extend(1..n.saturating_sub(1));
    put_object(
        doc,
        "AECC_FEATURE_STYLE",
        handle,
        owner,
        Vec::new(),
        |w| {
            for v in [tag as i32, 0, 0, 32, 210] {
                w.write_bit_long(v);
            }
            bits(w, "000000110010000000110");
            w.write_bit_long(0x8000_0001_u32 as i32);
            w.write_bit_long(if n == 0 { 1 } else { first + n as i32 });
            w.write_bit_long(n as i32);
            w.write_bit_long(first);
            for (k, i) in order.iter().enumerate() {
                for v in [path[*i].0.x, path[*i].0.y, 0.0] {
                    w.write_bit_double(v);
                }
                bits(w, "010");
                w.write_bit_long(if k + 1 == n { 0 } else { first + k as i32 + 1 });
            }
            for v in [2, 1, 0, 1, if offset { 16 } else { 48 }, n as i32, 0] {
                w.write_bit_long(v);
            }
            for (i, (_, arc)) in path.iter().enumerate() {
                let last = i + 1 == n;
                let arc = arc.filter(|_| !last);
                let flags = if last || offset { 10 } else if i + 2 < n { 0x32 } else { 2 };
                let face = if last || offset { 0 } else { 1 };
                let kind = if last { 2 } else if arc.is_some() { 1 } else { 0 };
                for v in [kind, flags | if arc.is_some() && !offset { ARC_EDGE } else { 0 }, node_of(i), face, face] {
                    w.write_bit_long(v);
                }
                if let Some(bulge) = arc {
                    w.write_bit_double(bulge);
                    w.write_bit_long(0);
                }
            }
            for _ in 0..4 {
                w.write_bit_long(0);
            }
            let faces: &[i32] = if offset || n == 0 { &[2, 0, 0] } else { &[2, 1, 1, 1, 7, 1, 1, 0, 0] };
            for v in faces {
                w.write_bit_long(*v);
            }
            for _ in 0..6 {
                w.write_bit_long(1);
                w.write_bit_long(100);
            }
            for _ in 0..6 {
                w.write_bit_long(0);
            }
        },
        Body { refs: [alignment.value(), 0, 0, 0][..if offset || n == 0 { 2 } else { 4 }].iter().map(|h| soft_pointer(*h)).collect(), strings: vec![name.to_string(), String::new()] },
    )
}

/// Adds the companion feature style an offset profile refers to (no path)
/// to the node of the siteless companions and returns it.
pub(super) fn add_profile_companion(doc: &mut CadDocument, profile: Handle) -> Result<Handle, DxfError> {
    let node = companion_node(doc).ok_or_else(|| invalid("drawing has no node for siteless alignments"))?;
    let used = read_node(doc, node).ok_or_else(|| invalid("feature style node cannot be read"))?;
    let tag = (FIRST_COMPANION_TAG..).find(|t| used.children.iter().all(|c| c.0 as u32 != *t)).unwrap_or(FIRST_COMPANION_TAG);
    let companion = doc.allocate_handle();
    let label = new_name(companion.value());
    write_companion(doc, companion, node, tag, profile, &[], &label, false)?;
    add_node_child(doc, node, tag as i32, companion, &label)?;
    Ok(companion)
}

/// A region of an offset alignment: a stretch at one offset (the nominal
/// one or a widening's) between two of the parent's stations.
pub(super) struct OffsetRegionRecord {
    pub offset: f64,
    /// The parent's stations, and its own.
    pub parent: (f64, f64),
    pub own: (f64, f64),
    pub widening: bool,
    /// Its first and last elements.
    pub first: i32,
    pub last: i32,
}

/// What an offset alignment's record holds besides its elements: its
/// parent, its design speed's anchor and its offset block (see
/// [`write_offset_block`]).
pub(super) struct OffsetRecord {
    pub parent: u64,
    /// Nominal offset, negative to the left of the parent.
    pub offset: f64,
    /// Its own stations.
    pub range: (f64, f64),
    pub regions: Vec<OffsetRegionRecord>,
    /// The transitions (linear): length along the parent and element.
    pub transitions: Vec<(f64, i32)>,
    /// For each parent element (by id) the elements that follow it.
    pub map: Vec<(i32, Vec<i32>)>,
    /// The parent's anchors at the ends of the regions and transitions.
    pub anchors: Vec<(f64, [u8; 16])>,
    /// Its own anchor at its start, which its design speed refers to.
    pub own: [u8; 16],
    /// Its own design speed (0 for none).
    pub speed: f64,
    /// Kept by an associative action (an intersection's offset
    /// alignments): the record's word `0x10025F04` in place of
    /// `0x00025F04`.
    pub associative: bool,
}

/// Writes the alignment record. `feature` is the companion the alignment
/// refers to (twice).
///
/// ```text
/// BL 80, BL 0, BL 80, BL 80, BL 0, BL 0x10025F04 (an offset alignment
///   no action keeps: 0x00025F04), 6 bits 010101
/// RC 1, key 0x0B001081: BL 2, BL 0, BL 0 (the geometry stamp; the
///   application keeps a value derived from the geometry and accepts 0)
/// BL 0 (byte form), 115 zero bits, 8 bits 00000010, RC 0x40 | edge id >>
///   2, 2 bits edge id & 3, 5 bits 11010 (the edge id: the alignment's edge
///   in its companion, 1, or its site's container, its member number; read
///   before as BD 2.25 and 7 bits 0111010, edge 1)
/// BL first element id, BD 0, BD start station
/// 7 bits 0000011, BD 0 (track gauge), B 0, BL first element id
/// BL n, the elements in id order:
///   line: BL 257, BS 2 (0 in an offset alignment), B 0, BS 0 (fixed),
///         BS id, BS previous id, BS next id, 2RD start, 2RD end
///   arc:  BL 258, BS 2, B 0, B 0, BD -1 (no design speed), BD -1, BS 1,
///         BD -1, BL 29 (fitted between two lines), B 0, BS id,
///         BS previous id, BS next id, BD radius
///   fixed arc (offset alignments): BL 258, BS 0, B 0, B 0, BD -1, BD -1,
///         BS 1, BD -1, BL 2, B 0, BS id, BS previous id, BS next id,
///         2RD start, 2RD middle, 2RD end
///   spiral-curve-spiral: BL 260, the arc's head with BL 0 (fitted
///         between two lines) and no B, BS id, BS previous id, BS next id,
///         BL 256 (spiral definition), BD spiral in, BD radius, BD spiral
///         out
///   widening transition (offset alignments): BL 267, the fixed arc's head
///         with BL 3 and no B, BS id, BS previous id, BS next id, BL 1
///         (point sets), BL 4096, BL n, n x 2RD
/// BL profiles, BL profile views, BL sample line groups, BL k, the k
///   station anchors in identifier order (see `AlignmentAnchor`)
/// BL e, e x { 2 bits 00, RS 0x04BE, BD raw station, the identifier of
///   its anchor, BD station back, BD station ahead, B increasing }
///   (station equations, one anchor of kind 3 each)
/// BL 1, BL s, s x { BL 1, BD station, BD speed, the identifier of the
///   anchor at the station } (design speeds, one anchor of kind 2 each)
/// BD 100, BL 0 (no superelevation), BL 0,
///   centerline: BL 1 (4 utility), BL 2, 2, 2, 0, 3
///   rail:       BL 5, BL 2, 2, 2, 0, 0, 3 (its track gauge in the BD after
///               the criteria bits)
///   offset:     BL 2, the offset block, BL 0, BL 0, BL 3
/// B 0, BS 0x04BE
/// references: soft pointer 0, companion, companion, soft pointer 0,
///   style, hard pointer 0, the parent (an offset alignment, soft
///   pointer), the profiles (soft pointers, oldest first), the profile
///   views, the sample line groups (soft pointers, oldest first)
/// texts: "AeccImpAlignment", "", "", name, five empty texts, three more
///   per curve element, two more per anchor, one more per design speed,
///   two more per station equation
/// ```
///
/// Written for WA03's and WA04's polylines and curves, the record equals
/// the samples' bit for bit apart from the geometry stamp; written for
/// AO14's and AO21's offset alignments it equals theirs apart from the
/// stamp and the identifiers.
#[expect(clippy::too_many_arguments, reason = "one argument per field of the record it writes")]
pub(super) fn write_alignment(doc: &mut CadDocument, common: EntityCommon, name: &str, elements: &[AlignmentElement], style: u64, feature: u64, edge: i32, keys: Option<&str>, profiles: &[u64], anchors: &[AlignmentAnchor], views: &[u64], groups: &[u64], offset: Option<&OffsetRecord>) -> Result<Handle, DxfError> {
    write_alignment_of(doc, common, name, elements, style, feature, edge, keys, profiles, anchors, views, groups, offset, AlignmentKind::Centerline, &Timing::default())
}

/// A station equation as written: raw station, its anchor's identifier,
/// station back, station ahead, increasing.
pub(super) type Equation = (f64, [u8; 16], f64, f64, bool);

/// Adds a curb return (a connected alignment of type 3) `name` from
/// `incoming` to `outgoing`, two siteless alignments this crate writes:
/// an arc of `radius` tangent to the line `offset_in` from the incoming
/// alignment and the line `offset_out` from the outgoing one (negative to
/// the left of each), with a straight overlap of `overlap_in` before it
/// and `overlap_out` after it along those lines. It runs along the
/// incoming alignment's stationing into the outgoing one along its
/// stationing (`forward`) or against it, turning left or right as the
/// lines meet; the lines must meet on line elements of both alignments
/// with the overlaps on them. The application keeps it (follows its
/// roads); the roads get no anchors.
///
/// The record is an alignment of a line, a free arc fitted between the
/// lines and a line, followed by the connection block: for each side the
/// signed offset toward the turn's inside, the overlap and a region list
/// like an offset alignment's (the side's line over its stations on the
/// road, kept by the overlap less a thousandth of it at each end, two
/// empty regions, the line again); the arc's start and end stations and
/// radius; the point half a unit from where the roads meet into the
/// corner between the arms it joins; and the stations on each road where
/// the two lines meet (CR01 to CR05, CR07 to CR10).
#[expect(clippy::too_many_arguments, reason = "public API: grouping the arguments into a struct would break callers")]
pub fn add_curb_return(doc: &mut CadDocument, name: &str, incoming: Handle, offset_in: f64, outgoing: Handle, offset_out: f64, forward: bool, radius: f64, overlaps: (f64, f64), layer: Option<&str>) -> Result<Handle, DxfError> {
    add_curb_return_with(doc, name, incoming, offset_in, outgoing, offset_out, forward, CurbReturnCurve::Arc(radius), overlaps, layer)
}

/// The curve group of a curb return between its two overlaps.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum CurbReturnCurve {
    /// One arc of this radius.
    Arc(f64),
    /// Three arcs turning the same way: the first and last by radius and
    /// length, the middle one by radius (its length takes the rest of the
    /// turn).
    ThreeCentered { first: (f64, f64), middle: f64, last: (f64, f64) },
    /// A spiral of `spiral_in` into an arc of `radius`, then a spiral of
    /// `spiral_out` out of it, both of `shape`.
    SpiralCurveSpiral { spiral_in: f64, radius: f64, spiral_out: f64, shape: crate::classes::aec::civil::SpiralShape },
}

/// A curb return's curve from its start at the origin heading along +x and
/// turning left by `sweep`: the points where its parts meet (start first,
/// end last), each part's turn, and its length; `None` when the parts do
/// not fit the turn.
fn curb_curve(curve: CurbReturnCurve, sweep: f64) -> Option<(Vec<Vector2>, Vec<f64>, f64)> {
    // An arc of radius r turning by t from p heading h.
    let arc = |p: Vector2, h: f64, r: f64, t: f64| p + Vector2::new((h + t).sin() - h.sin(), h.cos() - (h + t).cos()) * r;
    let origin = Vector2::new(0.0, 0.0);
    match curve {
        CurbReturnCurve::Arc(r) => Some((vec![origin, arc(origin, 0.0, r, sweep)], vec![sweep], r * sweep)),
        CurbReturnCurve::ThreeCentered { first, middle, last } => {
            let turns = [first.1 / first.0, sweep - first.1 / first.0 - last.1 / last.0, last.1 / last.0];
            (turns[1] > 1e-9).then_some(())?;
            let mut points = vec![origin];
            let mut h = 0.0;
            for (r, t) in [first.0, middle, last.0].into_iter().zip(turns) {
                points.push(arc(*points.last()?, h, r, t));
                h += t;
            }
            Some((points, turns.to_vec(), first.1 + middle * turns[1] + last.1))
        }
        CurbReturnCurve::SpiralCurveSpiral { spiral_in, radius, spiral_out, shape } => {
            let ((p1, t1), (q, t3)) = (shape.end(spiral_in, radius), shape.end(spiral_out, radius));
            let t2 = sweep - t1 - t3;
            (t2 > 1e-9).then_some(())?;
            let p2 = arc(p1, t1, radius, t2);
            // The spiral out seen backwards from its end is the same spiral.
            let (u, n) = (Vector2::new(sweep.cos(), sweep.sin()), Vector2::new(-sweep.sin(), sweep.cos()));
            Some((vec![origin, p1, p2, p2 + u * q.x - n * q.y], vec![t1, t2, t3], spiral_in + radius * t2 + spiral_out))
        }
    }
}

/// A road's fixed arc beside one of its line elements: the geometry a
/// curb return's lead pieces store when the overlap reaches past the
/// line into the arc (the application's rebuilt curb returns keep the
/// arc's points, Intersection-Edit-Corridor NE, NW).
#[derive(Clone, Copy, Debug, PartialEq)]
struct LeadArc {
    start: Vector2,
    end: Vector2,
    length: f64,
    center: Vector2,
    radius: f64,
    /// Angle of the start point and the signed sweep (left positive).
    angle0: f64,
    sweep: f64,
}

impl LeadArc {
    /// Solve from the three stored points; `None` when they do not make
    /// a distinct arc.
    fn of(start: Vector2, mid: Vector2, end: Vector2) -> Option<Self> {
        let twice = |p: Vector2, q: Vector2| Vector2::new(2.0 * (q.x - p.x), 2.0 * (q.y - p.y));
        let (m0, m1) = (twice(start, mid), twice(mid, end));
        let den = m0.x * m1.y - m0.y * m1.x;
        (den.abs() > 1e-12).then_some(())?;
        let (r0, r1) = (mid.length_squared() - start.length_squared(), end.length_squared() - mid.length_squared());
        let center = Vector2::new((r0 * m1.y - r1 * m0.y) / den, (r1 * m0.x - r0 * m1.x) / den);
        let radius = start.distance(&center);
        (radius > 1e-12 && radius.is_finite()).then_some(())?;
        let angle = |p: Vector2| (p.y - center.y).atan2(p.x - center.x);
        let (a0, am, a1) = (angle(start), angle(mid), angle(end));
        let tau = std::f64::consts::TAU;
        let (to_mid, to_end) = ((am - a0).rem_euclid(tau), (a1 - am).rem_euclid(tau));
        // The middle point decides the arc's side; the far ends its reach.
        let (s0, s1) = ((start - center).cross(&(mid - center)), (mid - center).cross(&(end - center)));
        (s0 * s1 > 0.0).then_some(())?;
        let sweep = if s0 > 0.0 {
            to_mid + to_end
        } else {
            -((a0 - am).rem_euclid(tau) + (am - a1).rem_euclid(tau))
        };
        (sweep.abs() > 1e-12).then_some(())?;
        Some(LeadArc { start, end, length: radius * sweep.abs(), center, radius, angle0: a0, sweep })
    }

    /// The point at the arc length `s` from its start.
    fn point_at(&self, s: f64) -> Vector2 {
        let t = self.angle0 + self.sweep * (s / self.length);
        Vector2::new(self.center.x + self.radius * t.cos(), self.center.y + self.radius * t.sin())
    }

    /// The same arc about the same center at the radius `r` (the arc a
    /// line offset from this one continues): same angles, its own length.
    fn at_radius(&self, r: f64) -> Option<Self> {
        (r > 1e-9).then_some(())?;
        let at = |t: f64| Vector2::new(self.center.x + r * t.cos(), self.center.y + r * t.sin());
        Some(LeadArc { radius: r, length: r * self.sweep.abs(), start: at(self.angle0), end: at(self.angle0 + self.sweep), ..*self })
    }
}

/// The fixed arcs of an alignment's elements, for the curb-return lead
/// pieces.
fn lead_arcs(doc: &CadDocument, alignment: Handle) -> Vec<LeadArc> {
    let Some(a) = super::sample_lines::arch(doc, alignment).filter(|a| a.dxf_name == "AECC_ALIGNMENT") else {
        return Vec::new();
    };
    a.alignment_elements()
        .unwrap_or_default()
        .iter()
        .filter_map(|e| match e.kind {
            AlignmentElementKind::FixedArc { start, mid, end } => LeadArc::of(start, mid, end),
            _ => None,
        })
        .collect()
}

/// [`add_curb_return`] with any curve group: an arc, three arcs (CG01,
/// CG07) or a spiral-curve-spiral of any spiral shape (CG02, CG06, CG08; CG09,
/// CS01, CS02). The three arcs are
/// one element; the spiral-curve-spiral is a spiral in, a fixed arc and a
/// spiral out between the lines (ids 4 to 6, the lines keeping 1 and 3)
/// and keeps its parameters in a text of the record's second key.
#[expect(clippy::too_many_arguments, reason = "public API: grouping the arguments into a struct would break callers")]
pub fn add_curb_return_with(doc: &mut CadDocument, name: &str, incoming: Handle, offset_in: f64, outgoing: Handle, offset_out: f64, forward: bool, curve: CurbReturnCurve, overlaps: (f64, f64), layer: Option<&str>) -> Result<Handle, DxfError> {
    let solved = solve_curb_return(doc, name, incoming, offset_in, outgoing, offset_out, forward, curve, overlaps)?;
    write_curb_return(doc, name, solved, None, layer)
}

/// The quadrant profile of a curb return (see
/// [`add_curb_return_with_profile`]): its name, its PVIs (station,
/// elevation; increasing, starting at station 0 and ending at the curb
/// return's length), the vertical curve at each inner PVI (the
/// application keeps a parabola over the exit region), and the lane
/// offset profiles it joins (incoming, outgoing).
#[derive(Clone, Debug)]
pub struct CurbReturnProfile {
    pub name: String,
    pub pvis: Vec<Vector2>,
    pub curves: Vec<super::profile::VerticalCurve>,
    pub incoming: Handle,
    pub outgoing: Handle,
}

/// [`add_curb_return_with`] with the curb return's quadrant profile: the
/// form the application's intersection command writes when its curb
/// return profiles setting is on (WC61; the width-shift curb-return
/// harvest, 2026-11-30 — W1 default [tangent, tangent, parabola] over the
/// exit region, W2's widened quadrant re-solved to [tangent, tangent,
/// parabola, tangent]). `profile` is written joining the two lane offset
/// profiles and the curb return's record lists it, tied to the curb
/// return's start by its identifier. The profile must span the curb
/// return: it starts at station 0 and ends at the curb return's length;
/// its curves must fit on its tangents.
#[expect(clippy::too_many_arguments, reason = "public API: grouping the arguments into a struct would break callers")]
pub fn add_curb_return_with_profile(doc: &mut CadDocument, name: &str, incoming: Handle, offset_in: f64, outgoing: Handle, offset_out: f64, forward: bool, curve: CurbReturnCurve, overlaps: (f64, f64), profile: &CurbReturnProfile, layer: Option<&str>) -> Result<Handle, DxfError> {
    if profile.name.is_empty() {
        return Err(invalid("a curb return profile needs a name"));
    }
    if profile.pvis.len() < 2 || profile.pvis.iter().any(|p| !p.x.is_finite() || !p.y.is_finite()) || profile.pvis.windows(2).any(|w| w[1].x <= w[0].x) {
        return Err(invalid("a curb return profile needs two or more finite PVIs with increasing stations"));
    }
    if profile.curves.len() + 2 != profile.pvis.len() {
        return Err(invalid("a curb return profile needs one curve (or none) per inner PVI"));
    }
    let is_profile = |h: Handle| matches!(doc.get_entity(h), Some(crate::entities::EntityType::Extended(x)) if matches!(&x.data, crate::entities::ExtendedEntityData::Civil(a) if a.dxf_name == "AECC_PROFILE"));
    if !is_profile(profile.incoming) || !is_profile(profile.outgoing) {
        return Err(invalid("a curb return profile joins two profiles"));
    }
    let solved = solve_curb_return(doc, name, incoming, offset_in, outgoing, offset_out, forward, curve, overlaps)?;
    let tol = 1e-9 * solved.length.max(1.0);
    if profile.pvis[0].x.abs() > tol || (profile.pvis[profile.pvis.len() - 1].x - solved.length).abs() > tol {
        return Err(invalid("a curb return profile spans its curb return: it starts at station 0 and ends at the curb return's length"));
    }
    super::profile::check_curves_fit(&profile.pvis, &profile.curves)?;
    write_curb_return(doc, name, solved, Some(profile), layer)
}

/// Solves a curb return between two roads (see [`add_curb_return`]): the
/// offset lines' meeting, the curve group's shape, the connection
/// block's values, the elements and the companion path.
#[expect(clippy::too_many_arguments, reason = "the shared body of several public functions, which pass their arguments through")]
fn solve_curb_return(doc: &CadDocument, name: &str, incoming: Handle, offset_in: f64, outgoing: Handle, offset_out: f64, forward: bool, curve: CurbReturnCurve, overlaps: (f64, f64)) -> Result<SolvedCurbReturn, DxfError> {
    let positive = |v: f64| v.is_finite() && v > 0.0;
    let curve_ok = match curve {
        CurbReturnCurve::Arc(r) => positive(r),
        CurbReturnCurve::ThreeCentered { first, middle, last } => [first.0, first.1, middle, last.0, last.1].into_iter().all(positive),
        // A curb return keeps a spiral on each side (its record has no
        // one-sided form).
        CurbReturnCurve::SpiralCurveSpiral { spiral_in, radius, spiral_out, shape } => positive(spiral_in) && positive(spiral_out) && transition_fault(spiral_in, radius, spiral_out, shape).is_none(),
    };
    if name.is_empty() || !curve_ok || !positive(overlaps.0) || !positive(overlaps.1) || !offset_in.is_finite() || !offset_out.is_finite() || incoming == outgoing {
        return Err(invalid("a curb return needs a name, two roads, finite offsets, a positive curve whose spirals have their shape's geometry and positive overlaps"));
    }
    let lines = |h| super::intersection::lines(doc, h).ok_or_else(|| invalid("a road is not an alignment this crate solves"));
    let (la, lb) = (lines(incoming)?, lines(outgoing)?);
    // The fixed arcs beside the roads' lines, for lead pieces past the
    // lines (one-arc groups only; the application keeps the arc's points
    // there, Intersection-Edit-Corridor NE, NW).
    let leads = matches!(curve, CurbReturnCurve::Arc(_));
    let (arcs_in, arcs_out) = if leads { (lead_arcs(doc, incoming), lead_arcs(doc, outgoing)) } else { (Vec::new(), Vec::new()) };
    let unit = |v: Vector2| v * (1.0 / v.length());
    let left = |u: Vector2| Vector2::new(-u.y, u.x);
    let cross = |a: Vector2, b: Vector2| a.x * b.y - a.y * b.x;
    // The point where two lines (point, direction) meet, as the distance
    // along each.
    let meet = |p: Vector2, d: Vector2, q: Vector2, e: Vector2| -> Option<(f64, f64)> {
        let den = cross(d, e);
        (den.abs() > 1e-12).then(|| (cross(q - p, e) / den, cross(q - p, d) / den))
    };
    let mut found = None;
    for &(sa, pa, qa) in &la {
        for &(sb, pb, qb) in &lb {
            let (d1, d2) = (unit(qa - pa), unit(qb - pb));
            let travel = if forward { d2 } else { d2 * -1.0 };
            let (o1, o2) = (pa + left(d1) * -offset_in, pb + left(d2) * -offset_out);
            let Some((t1, t2)) = meet(o1, d1, o2, d2) else { continue };
            let x = o1 + d1 * t1;
            let turn = cross(d1, travel);
            let sweep = travel.dot(&d1).clamp(-1.0, 1.0).acos();
            let Some(shape) = curb_curve(curve, sweep) else { continue };
            // How far before and after the lines' meeting point the curve
            // starts and ends.
            let e = shape.0[shape.0.len() - 1];
            let (tangent, tangent_out) = (e.x - e.y * sweep.cos() / sweep.sin(), e.y / sweep.sin());
            let (len_a, len_b) = (pa.distance(&qa), pb.distance(&qb));
            // The overlaps lie on the line elements; they may reach past a
            // line's end into the fixed arc that continues it.
            let along_in = t1 - tangent - overlaps.0;
            let along_out = t2 + if forward { tangent_out + overlaps.1 } else { -(tangent_out + overlaps.1) };
            let arc_in = if leads {
                arcs_in
                    .iter()
                    .find(|a| a.end.distance(&pa) <= 1e-9)
                    .and_then(|a| a.at_radius(a.radius + if a.sweep > 0.0 { offset_in } else { -offset_in }))
                    .map(|mut a| {
                        a.end = pa + left(d1) * -offset_in;
                        a
                    })
            } else {
                None
            };
            let arc_out = if leads {
                arcs_out
                    .iter()
                    .find(|a| if forward { a.start.distance(&qb) <= 1e-9 } else { a.end.distance(&pb) <= 1e-9 })
                    .and_then(|a| a.at_radius(a.radius + if a.sweep > 0.0 { offset_out } else { -offset_out }))
                    .map(|mut a| {
                        if forward {
                            a.start = qb + left(d2) * -offset_out;
                        } else {
                            a.end = pb + left(d2) * -offset_out;
                        }
                        a
                    })
            } else {
                None
            };
            let in_room = arc_in.as_ref().map_or(0.0, |a| a.length);
            let out_room = arc_out.as_ref().map_or(0.0, |a| a.length);
            let inside = |t: f64, len: f64| t >= -1e-9 && t <= len + 1e-9;
            let out_ok = if forward { along_out <= len_b + out_room + 1e-9 } else { along_out >= -out_room - 1e-9 };
            if sa.is_nan() || sb.is_nan() || turn.abs() < 1e-12 || along_in < -in_room - 1e-9 || along_in > len_a + 1e-9 || !inside(t1 - tangent, len_a) || !inside(t1, len_a) || !out_ok || !inside(t2 + if forward { tangent_out } else { -tangent_out }, len_b) {
                continue;
            }
            found = Some((sa, pa, d1, sb, pb, d2, travel, x, t1, turn, sweep, tangent, tangent_out, shape, arc_in, arc_out, len_b, t2));
            break;
        }
        if found.is_some() {
            break;
        }
    }
    let (sa, pa, d1, sb, pb, d2, travel, x, t1, turn, sweep, tangent, tangent_out, (joins, turns, curve_length), arc_in, arc_out, len_b, t2) = found.ok_or_else(|| invalid("the offset lines do not meet on line elements of both roads with room for the curve and the overlaps"))?;
    // How much of each overlap lies on the road's arc, not its line.
    let along_in = t1 - tangent - overlaps.0;
    let over_in = (-along_in).max(0.0);
    let along_out = t2 + if forward { tangent_out + overlaps.1 } else { -(tangent_out + overlaps.1) };
    let over_out = if forward { (along_out - len_b).max(0.0) } else { (-along_out).max(0.0) };
    let (arc_in, over_in) = match arc_in {
        Some(a) if over_in > 1e-9 => (Some(a), over_in),
        _ => (None, 0.0),
    };
    let (arc_out, over_out) = match arc_out {
        Some(a) if over_out > 1e-9 => (Some(a), over_out),
        _ => (None, 0.0),
    };
    let right = turn < 0.0;
    let turn_sign = if right { -1.0 } else { 1.0 };
    let dir = if forward { 1.0 } else { -1.0 };
    let t_in = x - d1 * tangent;
    let t_out = x + travel * tangent_out;
    // A lead's first or last point: on the road's arc when the overlap
    // reaches it, else on the line.
    let start = arc_in.map_or_else(|| t_in - d1 * overlaps.0, |a| a.point_at(a.length - over_in));
    let end = match (arc_out, forward) {
        (Some(a), true) => a.point_at(over_out),
        (Some(a), false) => a.point_at(a.length - over_out),
        (None, _) => t_out + travel * overlaps.1,
    };
    let arc_end = overlaps.0 + curve_length;
    // A point of the curve's own frame (a left turn along +x) in the drawing.
    let world = |p: Vector2| t_in + d1 * p.x + left(d1) * (p.y * turn_sign);
    let total = arc_end + overlaps.1;
    // The roads' stations: the incoming line's from its start to the
    // tangent point, the outgoing one's in station order.
    let (in_end, in_start) = (sa + t1 - tangent, sa + t1 - tangent - overlaps.0);
    let s_out = |p: Vector2| sb + (p - pb).dot(&d2);
    // A lead that ends on the road's arc keeps its station from the line's
    // end plus the arc stretch (a projection would leave the arc).
    let (out_a, out_b) = (s_out(t_out), if arc_out.is_some() { sb + along_out } else { s_out(end) });
    let (out_start, out_end) = (out_a.min(out_b), out_a.max(out_b));
    let eps_in = (in_start + overlaps.0 / 1000.0) - in_start;
    let eps_out = (out_start + overlaps.1 / 1000.0) - out_start;
    let region_in = [offset_in, in_start, in_end, eps_in, overlaps.0 - eps_in];
    let region_out = if forward { [offset_out, out_start, out_end, arc_end + eps_out, total - eps_out] } else { [offset_out, out_start, out_end, total - eps_out, arc_end + eps_out] };
    // Where the roads themselves meet, and the point half a unit into the
    // corner between the incoming road's arm behind and the outgoing arm.
    let (u1, _) = meet(pa, d1, pb, d2).ok_or_else(|| invalid("the roads are parallel"))?;
    let roads_meet = pa + d1 * u1;
    let pick = roads_meet + d1 * -0.5 + travel * 0.5;
    let mut values = [0.0; 31];
    values[0] = -offset_in * turn_sign;
    values[1] = overlaps.0;
    values[2..7].copy_from_slice(&region_in);
    values[7..12].copy_from_slice(&region_in);
    values[12] = -offset_out * turn_sign * dir;
    values[13] = overlaps.1;
    values[14..19].copy_from_slice(&region_out);
    values[19..24].copy_from_slice(&region_out);
    values[24] = overlaps.0;
    values[25] = arc_end;
    values[26] = match curve {
        CurbReturnCurve::Arc(r) => r,
        CurbReturnCurve::ThreeCentered { first, .. } => first.0,
        CurbReturnCurve::SpiralCurveSpiral { radius, .. } => radius,
    };
    values[27] = pick.x;
    values[28] = pick.y;
    values[29] = sa + t1;
    values[30] = s_out(x);
    // A value of 0 or 1 would change the block's length.
    if values.iter().any(|v| *v == 0.0 || *v == 1.0) {
        return Err(invalid("a curb return value of 0 or 1 is not written"));
    }
    let line = |id, previous, next, start, end| AlignmentElement { id, previous, next, kind: AlignmentElementKind::FixedLine { start, end } };
    let bulge = |t: f64| Some(turn_sign * (t / 4.0).tan());
    let (elements, path, spiral_out, text): (Vec<AlignmentElement>, Vec<PathPoint>, _, _) = match curve {
        CurbReturnCurve::Arc(radius) => {
            if arc_in.is_none() && arc_out.is_none() {
                (
                    vec![line(1, 0, 2, start, t_in), AlignmentElement { id: 2, previous: 1, next: 3, kind: AlignmentElementKind::FreeArc { radius } }, line(3, 2, 0, t_out, end)],
                    vec![(start, None), (t_in, bulge(sweep)), (t_out, None), (end, None)],
                    None,
                    None,
                )
            } else {
                // The overlap reaches past a road's line into its fixed
                // arc: the arc's stretch joins the chain with the arc's
                // points (the application's rebuilt curb returns,
                // Intersection-Edit-Corridor NE, NW).
                let mut kinds: Vec<AlignmentElementKind> = Vec::new();
                let mut path: Vec<PathPoint> = Vec::new();
                match arc_in {
                    Some(a) => {
                        kinds.push(AlignmentElementKind::FixedArc { start: a.point_at(a.length - over_in), mid: a.point_at(a.length - over_in / 2.0), end: a.end });
                        path.push((a.point_at(a.length - over_in), Some(((a.sweep * over_in / a.length) / 4.0).tan())));
                        kinds.push(AlignmentElementKind::FixedLine { start: a.end, end: t_in });
                        path.push((a.end, None));
                    }
                    None => {
                        kinds.push(AlignmentElementKind::FixedLine { start, end: t_in });
                        path.push((start, None));
                    }
                }
                kinds.push(AlignmentElementKind::FreeArc { radius });
                path.push((t_in, bulge(sweep)));
                match (arc_out, forward) {
                    (Some(a), true) => {
                        kinds.push(AlignmentElementKind::FixedLine { start: t_out, end: a.start });
                        path.push((t_out, None));
                        kinds.push(AlignmentElementKind::FixedArc { start: a.start, mid: a.point_at(over_out / 2.0), end: a.point_at(over_out) });
                        path.push((a.start, Some(((a.sweep * over_out / a.length) / 4.0).tan())));
                    }
                    (Some(a), false) => {
                        kinds.push(AlignmentElementKind::FixedLine { start: t_out, end: a.end });
                        path.push((t_out, None));
                        kinds.push(AlignmentElementKind::FixedArc { start: a.end, mid: a.point_at(a.length - over_out / 2.0), end: a.point_at(a.length - over_out) });
                        path.push((a.end, Some(((-a.sweep * over_out / a.length) / 4.0).tan())));
                    }
                    (None, _) => {
                        kinds.push(AlignmentElementKind::FixedLine { start: t_out, end });
                        path.push((t_out, None));
                    }
                }
                path.push((end, None));
                let count = kinds.len();
                let elements = kinds
                    .into_iter()
                    .enumerate()
                    .map(|(i, kind)| AlignmentElement {
                        id: (i + 1) as i16,
                        previous: i as i16,
                        next: if i + 1 < count { (i + 2) as i16 } else { 0 },
                        kind,
                    })
                    .collect();
                (elements, path, None, None)
            }
        }
        CurbReturnCurve::ThreeCentered { first, middle, last } => {
            let mut path = vec![(start, None)];
            path.extend(joins[..3].iter().zip(&turns).map(|(p, t)| (world(*p), bulge(*t))));
            path.extend([(t_out, None), (end, None)]);
            let arcs = [first, (middle, 0.0), last];
            (vec![line(1, 0, 2, start, t_in), AlignmentElement { id: 2, previous: 1, next: 3, kind: AlignmentElementKind::ThreeCenteredArc { arcs } }, line(3, 2, 0, t_out, end)], path, None, None)
        }
        CurbReturnCurve::SpiralCurveSpiral { spiral_in, radius, spiral_out, shape } => {
            let (sc, cs) = (world(joins[1]), world(joins[2]));
            // The arc's middle, and the direction where the spiral out starts.
            let h = turns[0] + turns[1] / 2.0;
            let mid = world(joins[1] + Vector2::new(h.sin() - turns[0].sin(), turns[0].cos() - h.cos()) * radius);
            let a = turn_sign * (turns[0] + turns[1]);
            let out_dir = Vector2::new(d1.x * a.cos() - d1.y * a.sin(), d1.x * a.sin() + d1.y * a.cos());
            let elements = vec![
                line(1, 0, 4, start, t_in),
                line(3, 6, 0, t_out, end),
                AlignmentElement { id: 4, previous: 1, next: 5, kind: AlignmentElementKind::SpiralIn { start: t_in, direction: d1, length: spiral_in, radius, clockwise: right, shape } },
                AlignmentElement { id: 5, previous: 4, next: 6, kind: AlignmentElementKind::FixedArc { start: sc, mid, end: cs } },
                AlignmentElement { id: 6, previous: 5, next: 3, kind: AlignmentElementKind::SpiralOut { radius, length: spiral_out, clockwise: right, shape } },
            ];
            let mut path = path_of(&elements);
            path.push((end, None));
            let text = format!("{{\r\n\t\"CurveType\": 4,\r\n\t\"CurveParameters\": {{\r\n\t\t\"CurveRadius\": {radius},\r\n\t\t\"SpiralInLength\": {spiral_in},\r\n\t\t\"SpiralOutLength\": {spiral_out},\r\n\t\t\"Greater180\": false,\r\n\t\t\"SpiralType\": {}\r\n\t}}\r\n}}", shape.code());
            (elements, path, Some((cs, out_dir)), Some(text))
        }
    };
    let connected = Connected { values, right, forward, outside_in: values[0] < 0.0, roads: [incoming.value(), outgoing.value()], curve, spiral_out, text, intersection: None };
    Ok(SolvedCurbReturn { connected, elements, path, length: total })
}

/// What solving a curb return produced (see [`solve_curb_return`]): its
/// connection block, its elements and companion path, and its length
/// along the chain (the overlaps and the curve's).
struct SolvedCurbReturn {
    connected: Connected,
    elements: Vec<AlignmentElement>,
    path: Vec<PathPoint>,
    /// The length along the chain: the overlaps and the curve's.
    length: f64,
}

/// Writes the solved curb return as `name`, with the quadrant profile
/// `profile` when given (written first; the alignment's record lists it,
/// tied to the curb return's start by its identifier — the application's
/// intersection command, WC61).
fn write_curb_return(doc: &mut CadDocument, name: &str, solved: SolvedCurbReturn, profile: Option<&CurbReturnProfile>, layer: Option<&str>) -> Result<Handle, DxfError> {
    let SolvedCurbReturn { connected, elements, path, .. } = solved;
    let layer = layer.unwrap_or("0");
    let layer_handle = doc.layers.get(layer).map(|l| l.handle).ok_or_else(|| invalid("layer does not exist"))?;
    if default_style(doc).is_none() || companion_node(doc).is_none() {
        ensure_alignment_tree(doc)?;
    }
    let style = default_style(doc).ok_or_else(|| invalid("drawing has no alignment styles"))?;
    let node = companion_node(doc).ok_or_else(|| invalid("drawing has no node for siteless alignments"))?;
    let used = read_node(doc, node).ok_or_else(|| invalid("feature style node cannot be read"))?;
    let tag = (FIRST_COMPANION_TAG..).find(|t| used.children.iter().all(|c| c.0 as u32 != *t)).unwrap_or(FIRST_COMPANION_TAG);
    let common = EntityCommon { handle: doc.allocate_handle(), owner_handle: doc.header.model_space_block_handle, layer: layer.into(), layer_handle: Some(layer_handle), ..EntityCommon::default() };
    let companion = doc.allocate_handle();
    let handle = common.handle;
    let label = new_name(handle.value());
    write_companion(doc, companion, node, tag, handle, &path, &label, false)?;
    add_node_child(doc, node, tag as i32, companion, &label)?;
    let timing = Timing { connected: Some(connected), ..Timing::default() };
    let (profiles, anchors) = match profile {
        None => (Vec::new(), Vec::new()),
        Some(p) => {
            let ph = doc.allocate_handle();
            let pid = super::profile::new_identifier(ph.value());
            super::profile::write_curb_return_profile(doc, ph, &pid, handle, &p.name, &p.pvis, &p.curves, p.incoming, p.outgoing, None, Some(layer))?;
            (vec![ph.value()], vec![anchor_at(&elements, 0.0, PROFILE_ANCHOR, pid, 0.0).ok_or_else(|| invalid("the curb return's start cannot be placed"))?])
        }
    };
    write_alignment_of(doc, common, name, &elements, style, companion.value(), 1, None, &profiles, &anchors, &[], &[], None, AlignmentKind::Centerline, &timing)
}

/// An alignment's station equations and design speeds (station, speed,
/// anchor identifier), in station order.
#[derive(Clone, Debug, Default)]
pub(super) struct Timing {
    /// The station the alignment starts at (an offset alignment's comes
    /// from its block).
    pub start: f64,
    pub equations: Vec<Equation>,
    pub speeds: Vec<(f64, f64, [u8; 16])>,
    /// Its superelevation curves (none: no superelevation block).
    pub superelevation: Vec<SuperelevationCurveData>,
    /// A curb return's connection block (type 3).
    pub connected: Option<Connected>,
}

/// A curb return's connection block (see [`add_curb_return`]): its 31
/// values and flags, and the incoming and outgoing alignments.
#[derive(Clone, Debug)]
pub(super) struct Connected {
    pub values: [f64; 31],
    /// It turns right (clockwise).
    pub right: bool,
    /// It runs along the outgoing alignment's stationing.
    pub forward: bool,
    /// Its first value is negative: the incoming offset lies outside the
    /// turn.
    pub outside_in: bool,
    pub roads: [u64; 2],
    /// Its curve group: three arcs store their six values in place of the
    /// radius, a spiral-curve-spiral stores none (see `write_connected`).
    pub curve: CurbReturnCurve,
    /// Where its spiral out starts and the direction there.
    pub spiral_out: Option<(Vector2, Vector2)>,
    /// The text of the record's second key (a spiral-curve-spiral's
    /// parameters).
    pub text: Option<String>,
    /// A curb return an intersection's command makes (see
    /// [`IntersectionCurbReturn`]).
    pub intersection: Option<IntersectionCurbReturn>,
}

/// What a curb return of an intersection's region keeps besides a curb
/// return's block: the region's index (1 up, in the intersection's region
/// order), the corner where the two offset lines meet, whether it runs
/// against the incoming road's stationing, the offset alignments it joins
/// (incoming, outgoing) and the intersection.
#[derive(Clone, Copy, Debug)]
pub(super) struct IntersectionCurbReturn {
    pub region: i32,
    pub corner: Vector2,
    pub in_backward: bool,
    pub offsets: [u64; 2],
    pub intersection: u64,
}

/// The constant runs around the connection block's 31 values (the
/// samples' bits; CR01 to CR10 equal apart from the values and three
/// flags). The last run ends with `BL 0, BL 3`.
const CONNECTED_RUNS: [(usize, &str); 32] = [
    (51, "4050140680a02"),
    (1, "8"),
    (6, "50"),
    (0, ""),
    (0, ""),
    (0, ""),
    (0, ""),
    (138, "40501406aa40eaa406aaa40eaa406aaa40c"),
    (0, ""),
    (0, ""),
    (0, ""),
    (0, ""),
    (73, "40501406aa40ca02810"),
    (1, "8"),
    (6, "50"),
    (0, ""),
    (0, ""),
    (0, ""),
    (0, ""),
    (138, "4050340eaa40eaa406aaa40eaa406aaa40c"),
    (0, ""),
    (0, ""),
    (0, ""),
    (0, ""),
    (79, "4050340eaa40ea048154"),
    (0, ""),
    (34, "406aaa40c"),
    (1, "0"),
    (0, ""),
    (12, "902"),
    (0, ""),
    (12, "903"),
];

/// The flags of the connection block: (run, bit) of the right turn, of
/// the forward run along the outgoing alignment, of the incoming offset
/// outside the turn and of the backward run (CR07, CR09).
const CONNECTED_RIGHT: (usize, usize) = (12, 51);
const CONNECTED_FORWARD: (usize, usize) = (24, 50);
const CONNECTED_OUTSIDE_IN: (usize, usize) = (24, 51);
const CONNECTED_BACKWARD: (usize, usize) = (29, 11);

/// Writes the connection block: the runs with the values between them,
/// each a `BD`, and the flags set in their runs.
///
/// The curve group's code is the BL at bits 53 to 62 of run 24 (2 an arc,
/// 3 three arcs, 4 a spiral-curve-spiral). Three arcs write the radius and
/// length of each arc (the middle length 0) in place of the radius and
/// `BL 1` before the bit after them (CG01, CG07); a spiral-curve-spiral
/// ends run 24 after its code and writes neither the overlap, the curve's
/// end station nor the radius (CG02, CG06, CG08).
fn write_connected(w: &mut DwgMergedWriter, c: &Connected) {
    if let Some(x) = &c.intersection {
        return write_intersection_connected(w, c, x);
    }
    let flags = [(CONNECTED_RIGHT, c.right), (CONNECTED_FORWARD, c.forward), (CONNECTED_OUTSIDE_IN, c.outside_in), (CONNECTED_BACKWARD, !c.forward)];
    let code = format!("01{:08b}", match c.curve {
        CurbReturnCurve::Arc(_) => 2,
        CurbReturnCurve::ThreeCentered { .. } => 3,
        CurbReturnCurve::SpiralCurveSpiral { .. } => 4,
    });
    let spiral = matches!(c.curve, CurbReturnCurve::SpiralCurveSpiral { .. });
    for (i, (len, hex)) in CONNECTED_RUNS.iter().enumerate() {
        if spiral && (25..=26).contains(&i) {
            continue;
        }
        if i == 27 {
            if let CurbReturnCurve::ThreeCentered { .. } = c.curve {
                w.write_bit_long(1);
            }
        }
        let len = if spiral && i == 24 { 63 } else { *len };
        for bit in 0..len {
            let digit = hex.as_bytes()[bit / 4] as char;
            let mut v = digit.to_digit(16).unwrap_or(0) >> (3 - bit % 4) & 1 == 1;
            for ((run, at), on) in flags {
                if run == i && at == bit {
                    v = on;
                }
            }
            if i == 24 && (53..63).contains(&bit) {
                v = code.as_bytes()[bit - 53] == b'1';
            }
            w.write_bit(v);
        }
        match (c.values.get(i), c.curve) {
            (Some(_), CurbReturnCurve::SpiralCurveSpiral { .. }) if (24..=26).contains(&i) => {}
            (Some(_), CurbReturnCurve::ThreeCentered { first, middle, last }) if i == 26 => {
                for v in [first.0, first.1, middle, 0.0, last.0, last.1] {
                    w.write_bit_double(v);
                }
            }
            (Some(v), _) => w.write_bit_double(*v),
            (None, _) => {}
        }
    }
}

/// The connection block of an intersection's curb return (WC40: the four
/// regions of a crossing): the runs and values of a curb return's block up
/// to the radius, with these bits set apart from the samples' runs: run 0
/// bits 39 and 40 `10`, runs 1 and 13 `0`, run 12 bit 50 the incoming run
/// against its road, bit 51 the right turn unless it is, bits 61 and 62
/// `10`, run 24 bits 50 and 51 the outgoing run along its road; then
/// `B 1, BL region, 2 x BD corner` and the last run (`BL 0, BL 3`) in place
/// of the roads' meeting point and stations.
fn write_intersection_connected(w: &mut DwgMergedWriter, c: &Connected, x: &IntersectionCurbReturn) {
    let set: [((usize, usize), bool); 11] = [
        ((0, 39), true),
        ((0, 40), false),
        ((1, 0), false),
        ((13, 0), false),
        ((12, 50), x.in_backward),
        ((12, 51), c.right != x.in_backward),
        ((12, 61), true),
        ((12, 62), false),
        ((24, 50), c.forward),
        ((24, 51), c.forward),
        ((27, 0), true),
    ];
    for (i, (len, hex)) in CONNECTED_RUNS.iter().enumerate().take(28) {
        for bit in 0..*len {
            let digit = hex.as_bytes()[bit / 4] as char;
            let mut v = digit.to_digit(16).unwrap_or(0) >> (3 - bit % 4) & 1 == 1;
            for ((run, at), on) in set {
                if run == i && at == bit {
                    v = on;
                }
            }
            if i == 24 && (53..63).contains(&bit) {
                v = format!("01{:08b}", 2).as_bytes()[bit - 53] == b'1';
            }
            w.write_bit(v);
        }
        if i < 27 {
            w.write_bit_double(c.values[i]);
        }
    }
    w.write_bit_long(x.region);
    w.write_bit_double(x.corner.x);
    w.write_bit_double(x.corner.y);
    let (len, hex) = CONNECTED_RUNS[31];
    for bit in 0..len {
        let digit = hex.as_bytes()[bit / 4] as char;
        w.write_bit(digit.to_digit(16).unwrap_or(0) >> (3 - bit % 4) & 1 == 1);
    }
}

/// Adds the curb return of an intersection's region `region` (1 up):
/// along the incoming road's offset line `offsets[0]` (run against the
/// road's stationing when `in_backward`) into the outgoing road's offset
/// line `offsets[1]` (run along its stationing when `forward`), a line of
/// `lines[0]` units before the free arc of `radius` and `lines[1]` after
/// it; with `profile` (handle and identifier) it lists that curb return
/// profile. `corner` is
/// where the offset lines meet, `arms` the in and out arms' directions
/// (away from the crossing), `stations` maps a point to its station on
/// each road. Offsets and overlaps in the block are 0 (the lines are the
/// offset alignments themselves); its region lists name the roads'
/// stations.
#[expect(clippy::too_many_arguments, reason = "one argument per field of the record it writes")]
pub(super) fn add_intersection_curb_return(
    doc: &mut CadDocument,
    handle: Handle,
    name: &str,
    roads: [Handle; 2],
    offsets: [Handle; 2],
    intersection: Handle,
    region: i32,
    corner: Vector2,
    arms: [Vector2; 2],
    stations: &dyn Fn(usize, Vector2) -> f64,
    in_backward: bool,
    forward: bool,
    radius: f64,
    lines: [f64; 2],
    profile: Option<(Handle, [u8; 16])>,
    style: Option<u64>,
    layer: Option<&str>,
) -> Result<Handle, DxfError> {
    let unit = |v: Vector2| v * (1.0 / v.length());
    let (a_in, a_out) = (unit(arms[0]), unit(arms[1]));
    let (d1, travel) = (a_in * -1.0, a_out);
    let sweep = travel.dot(&d1).clamp(-1.0, 1.0).acos();
    let turn = d1.cross(&travel);
    if !(radius.is_finite() && radius > 0.0) || turn.abs() < 1e-12 {
        return Err(invalid("a curb return needs a positive radius between roads that are not parallel"));
    }
    let right = turn < 0.0;
    let tangent = radius * (sweep / 2.0).tan();
    let (t_in, t_out) = (corner + a_in * tangent, corner + a_out * tangent);
    let (start, end) = (corner + a_in * (tangent + lines[0]), corner + a_out * (tangent + lines[1]));
    let arc_end = lines[0] + radius * sweep;
    let total = arc_end + lines[1];
    // A side's region: the roads' stations of its line, and the own
    // stations there kept a thousandth of the line in from its ends.
    let side = |road: usize, (p, own_p): (Vector2, f64), (q, own_q): (Vector2, f64)| {
        let (sp, sq) = (stations(road, p), stations(road, q));
        if sp <= sq { [0.0, sp, sq, own_p, own_q] } else { [0.0, sq, sp, own_q, own_p] }
    };
    let region_in = side(0, (start, 0.001), (t_in, lines[0] - 0.001));
    let region_out = side(1, (t_out, arc_end + 0.001), (end, total - 0.001));
    let mut values = [0.0; 31];
    values[2..7].copy_from_slice(&region_in);
    values[7..12].copy_from_slice(&region_in);
    values[14..19].copy_from_slice(&region_out);
    values[19..24].copy_from_slice(&region_out);
    values[24] = 1.0;
    values[25] = arc_end;
    values[26] = radius;
    let turn_sign = if right { -1.0 } else { 1.0 };
    let line = |id, previous, next, start, end| AlignmentElement { id, previous, next, kind: AlignmentElementKind::FixedLine { start, end } };
    let elements = vec![line(1, 0, 2, start, t_in), AlignmentElement { id: 2, previous: 1, next: 3, kind: AlignmentElementKind::FreeArc { radius } }, line(3, 2, 0, t_out, end)];
    let path = vec![(start, None), (t_in, Some(turn_sign * (sweep / 4.0).tan())), (t_out, None), (end, None)];
    let connected = Connected {
        values,
        right,
        forward,
        outside_in: false,
        roads: [roads[0].value(), roads[1].value()],
        curve: CurbReturnCurve::Arc(radius),
        spiral_out: None,
        text: None,
        intersection: Some(IntersectionCurbReturn { region, corner, in_backward, offsets: [offsets[0].value(), offsets[1].value()], intersection: intersection.value() }),
    };
    let layer = layer.unwrap_or("0");
    let layer_handle = doc.layers.get(layer).map(|l| l.handle).ok_or_else(|| invalid("layer does not exist"))?;
    if default_style(doc).is_none() || companion_node(doc).is_none() {
        ensure_alignment_tree(doc)?;
    }
    let style = match style {
        Some(s) => s,
        None => default_style(doc).ok_or_else(|| invalid("drawing has no alignment styles"))?,
    };
    let common = EntityCommon { handle, owner_handle: doc.header.model_space_block_handle, layer: layer.into(), layer_handle: Some(layer_handle), ..EntityCommon::default() };
    let timing = Timing { connected: Some(connected), ..Timing::default() };
    // Its curb return profile, tied to its start by its identifier.
    let (profiles, anchors) = match profile {
        Some((h, id)) => (vec![h.value()], vec![anchor_at(&elements, 0.0, PROFILE_ANCHOR, id, 0.0).ok_or_else(|| invalid("the curb return's start cannot be placed"))?]),
        None => (Vec::new(), Vec::new()),
    };
    // On the roads' site it joins the site (WC64).
    if let Some(site) = on_site(doc, roads[0]) {
        let elevations = vec![0.0; path.len()];
        let (h, _) = super::site::join_site_as(doc, site, common, path, &elevations, super::site::MemberKind::Alignment, true, |doc, common, edge, container| {
            write_alignment_of(doc, common, name, &elements, style, container.value(), edge, None, &profiles, &anchors, &[], &[], None, AlignmentKind::Centerline, &timing)
        })?;
        return Ok(h);
    }
    let node = companion_node(doc).ok_or_else(|| invalid("drawing has no node for siteless alignments"))?;
    let used = read_node(doc, node).ok_or_else(|| invalid("feature style node cannot be read"))?;
    let tag = (FIRST_COMPANION_TAG..).find(|t| used.children.iter().all(|c| c.0 as u32 != *t)).unwrap_or(FIRST_COMPANION_TAG);
    let companion = doc.allocate_handle();
    let label = new_name(handle.value());
    write_companion(doc, companion, node, tag, handle, &path, &label, false)?;
    add_node_child(doc, node, tag as i32, companion, &label)?;
    write_alignment_of(doc, common, name, &elements, style, companion.value(), 1, None, &profiles, &anchors, &[], &[], None, AlignmentKind::Centerline, &timing)
}

/// The site `alignment` lies on (the owner of its container), `None` for
/// a siteless one.
fn on_site(doc: &CadDocument, alignment: Handle) -> Option<Handle> {
    let c = super::site::site_container_of(doc, alignment)?;
    object(doc, c).map(|o| o.owner)
}

/// The class key of the superelevation type (2 superelevation).
const KEY_SUPERELEVATION: i32 = 0x0D00_D773;

/// The bits of `v` written as a BL.
fn bl_bits(v: i32) -> String {
    match v {
        0 => "10".into(),
        1..=255 => format!("01{v:08b}"),
        _ => std::iter::once("00".to_string()).chain(v.to_le_bytes().iter().map(|b| format!("{b:08b}"))).collect(),
    }
}

/// What a superelevation critical station marks (the kinds a critical
/// station can be added as at a station of its own).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CriticalStationKind {
    BeginFullSuper,
    EndFullSuper,
    LevelCrown,
    LowShoulderMatch,
    ReverseCrown,
    /// A manual station: its curve gets the application's settings block
    /// and each of its units the description "Manual station" (numbered
    /// "Manual station(2)" on within its curve).
    Manual,
}

impl CriticalStationKind {
    fn code(self) -> i32 {
        match self {
            CriticalStationKind::BeginFullSuper => 3,
            CriticalStationKind::EndFullSuper => 4,
            CriticalStationKind::LevelCrown => 7,
            CriticalStationKind::LowShoulderMatch => 8,
            CriticalStationKind::ReverseCrown => 9,
            CriticalStationKind::Manual => MANUAL_STATION,
        }
    }
}

/// A critical station of a superelevation curve: its kind, its station,
/// whether it lies in the curve's ending attainment region (else the
/// beginning one) and the cross slopes (ratios) of the left outside lane,
/// left inside lane, right outside lane, right inside lane, then the same
/// four shoulders.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CriticalStation {
    pub kind: CriticalStationKind,
    pub station: f64,
    pub ending: bool,
    pub slopes: [f64; 8],
}

/// A superelevation curve over the curve element `element` (its id) with
/// its critical stations in station order.
#[derive(Clone, Debug, PartialEq)]
pub struct SuperelevationCurve {
    pub element: i16,
    pub stations: Vec<CriticalStation>,
}

/// The superelevation block after `BL 1` (SE02 to SE16, SB01, SB02; the
/// reader's `plain_superelevation`):
///
/// ```text
/// B 0, BL n curves, B 0,
/// n x { node, BL 0, B 0, [last: BL n], B 0 }
/// n x { node, B 0, node, B 0, B settings (with a manual station: then
///       the 582-bit settings block), 10 bits 0001010000,
///       BL 0, BL k, k x station, BL 0, [not last: B 0] }
///   node: BL element, BL -1, BL element, BL -1
///   station: BL 3, fields, node, BL 8 (no slope), then per cross segment
///            BL side, BL inside, BL lane, BL 3, fields, node, BL 0, BD
///            slope
///   fields: BL kind, BD station from the curve's start (from its end in
///           the ending region), BD 0 (1 ending), B 0
/// lane table: 4 x { BL 2, two segments }, per segment { BL 8 (the first)
///   or BL 0 + BD 0, BL side, BL inside, BL lane, BL 1, tail, BL 0, BD 0,
///   BL 2, tail }, BL 0, BL 0, BL 8, the segments in name order
///   tail: BL 0, BL 0, BD 0.5, BD 1, B 0, BL -1, B 1, B 0, BL -1
/// ```
fn write_superelevation(w: &mut DwgMergedWriter, curves: &[SuperelevationCurveData]) {
    let node = |w: &mut DwgMergedWriter, e: i16| {
        for v in [i32::from(e), -1, i32::from(e), -1] {
            w.write_bit_long(v);
        }
    };
    let n = curves.len() as i32;
    w.write_bit(false);
    w.write_bit_long(n);
    w.write_bit(false);
    for (i, c) in curves.iter().enumerate() {
        node(w, c.element);
        w.write_bit_long(0);
        w.write_bit(false);
        if i + 1 == curves.len() {
            w.write_bit_long(n);
        }
        w.write_bit(false);
    }
    for (i, c) in curves.iter().enumerate() {
        node(w, c.element);
        w.write_bit(false);
        node(w, c.element);
        w.write_bit(false);
        let manual = c.stations.iter().any(|s| s.kind == MANUAL_STATION);
        w.write_bit(manual);
        if manual {
            super::templates::run(w, MANUAL_SETTINGS.0, MANUAL_SETTINGS.1);
        }
        bits(w, "0001010000");
        w.write_bit_long(0);
        w.write_bit_long(c.stations.len() as i32);
        for s in &c.stations {
            let fields = |w: &mut DwgMergedWriter| {
                w.write_bit_long(s.kind);
                w.write_bit_double(s.offset);
                w.write_bit_double(if s.ending { 1.0 } else { 0.0 });
                w.write_bit(false);
            };
            w.write_bit_long(3);
            fields(w);
            node(w, c.element);
            w.write_bit_long(8);
            for ((side, inside, lane), slope) in SUPERELEVATION_SEGMENTS.iter().zip(s.slopes) {
                for v in [*side, *inside, *lane, 3] {
                    w.write_bit_long(v);
                }
                fields(w);
                node(w, c.element);
                w.write_bit_long(0);
                w.write_bit_double(slope);
            }
        }
        w.write_bit_long(0);
        if i + 1 < curves.len() {
            w.write_bit(false);
        }
    }
    for pair in SUPERELEVATION_SEGMENTS.chunks(2) {
        w.write_bit_long(2);
        for (side, inside, lane) in pair {
            for v in [*side, *inside, *lane] {
                w.write_bit_long(v);
            }
        }
    }
    let tail = |w: &mut DwgMergedWriter| {
        w.write_bit_long(0);
        w.write_bit_long(0);
        w.write_bit_double(0.5);
        w.write_bit_double(1.0);
        w.write_bit(false);
        w.write_bit_long(-1);
        w.write_bit(true);
        w.write_bit(false);
        w.write_bit_long(-1);
    };
    for (i, (side, inside, lane)) in SUPERELEVATION_SEGMENTS.iter().enumerate() {
        if i == 0 {
            w.write_bit_long(8);
        } else {
            w.write_bit_long(0);
            w.write_bit_double(0.0);
        }
        for v in [*side, *inside, *lane, 1] {
            w.write_bit_long(v);
        }
        tail(w);
        w.write_bit_long(0);
        w.write_bit_double(0.0);
        w.write_bit_long(2);
        tail(w);
    }
    for v in [0, 0, 8] {
        w.write_bit_long(v);
    }
    for i in by_name() {
        let (side, inside, lane) = SUPERELEVATION_SEGMENTS[i];
        for v in [side, inside, lane] {
            w.write_bit_long(v);
        }
    }
}

/// The cross segments' names in record order.
const SEGMENT_NAMES: [&str; 8] = ["Left Outside Lane", "Left Inside Lane", "Right Outside Lane", "Right Inside Lane", "Left Outside Shoulder", "Left Inside Shoulder", "Right Outside Shoulder", "Right Inside Shoulder"];

/// The cross segments in name order.
fn by_name() -> Vec<usize> {
    let mut order: Vec<usize> = (0..8).collect();
    order.sort_by_key(|i| SEGMENT_NAMES[*i]);
    order
}

/// The texts of a superelevation block (after every other text): the
/// curve names, one description per unit (nine per critical station:
/// empty, or "Manual station", "Manual station(2)", ... for the manual
/// stations of a curve in order: SM2, SM6), the lane table's names with
/// two empty texts each, the names in name order.
fn superelevation_strings(curves: &[SuperelevationCurveData]) -> Vec<String> {
    if curves.is_empty() {
        return Vec::new();
    }
    let mut out: Vec<String> = (1..=curves.len()).map(|i| format!("Curve.{i}")).collect();
    for c in curves {
        let mut manual = 0;
        for s in &c.stations {
            let text = if s.kind == MANUAL_STATION {
                manual += 1;
                if manual == 1 { "Manual station".to_string() } else { format!("Manual station({manual})") }
            } else {
                String::new()
            };
            out.extend((0..9).map(|_| text.clone()));
        }
    }
    for name in SEGMENT_NAMES {
        out.extend([name.to_string(), String::new(), String::new()]);
    }
    out.extend(by_name().into_iter().map(|i| SEGMENT_NAMES[i].to_string()));
    out
}

/// The references of a superelevation block (after every other one): the
/// alignment three times per curve and twice per unit, then the
/// alignment and a null reference per lane table entry.
fn superelevation_refs(curves: &[SuperelevationCurveData], alignment: u64) -> Vec<Ref> {
    if curves.is_empty() {
        return Vec::new();
    }
    let own: usize = curves.iter().map(|c| 3 + 18 * c.stations.len()).sum();
    let mut out: Vec<Ref> = (0..own).map(|_| soft_pointer(alignment)).collect();
    for _ in 0..16 {
        out.extend([soft_pointer(alignment), soft_pointer(0)]);
    }
    out
}

/// [`write_alignment`] of type `kind` (offset alignments take `offset`)
/// with `timing`.
#[expect(clippy::too_many_arguments, reason = "one argument per field of the record it writes")]
pub(super) fn write_alignment_of(doc: &mut CadDocument, common: EntityCommon, name: &str, elements: &[AlignmentElement], style: u64, feature: u64, edge: i32, keys: Option<&str>, profiles: &[u64], anchors: &[AlignmentAnchor], views: &[u64], groups: &[u64], offset: Option<&OffsetRecord>, kind: AlignmentKind, timing: &Timing) -> Result<Handle, DxfError> {
    if !(1..256).contains(&edge) {
        return Err(invalid("the alignment's edge id is out of range"));
    }
    // Element ids and links are BL (#1417); ids that wrapped past the i16
    // the element keeps are refused. (They were written as BS, whose
    // 16-bit form for 256 and more misplaced every field after it: the
    // records the application erased or would not open.)
    if elements.iter().any(|e| e.id < 1) {
        return Err(invalid("the alignment's element ids must stay in 1..=32767"));
    }
    let curves = elements.iter().filter(|e| !matches!(e.kind, AlignmentElementKind::FixedLine { .. })).count();
    // The reference point is the start of the element that starts the
    // alignment (no element before it).
    let first_id = elements.iter().find(|e| e.previous == 0).or_else(|| elements.iter().min_by_key(|e| e.id)).map_or(1, |e| i32::from(e.id));
    let start = offset.map_or(timing.start, |o| o.range.0);
    let mut speeds: Vec<(f64, f64, [u8; 16])> = offset.iter().map(|o| (o.range.0, o.speed, o.own)).collect();
    speeds.extend(timing.speeds.iter().copied());
    let equations = &timing.equations;
    let byte = |w: &mut DwgMergedWriter, v: u8| bits(w, &format!("{v:08b}"));
    let mut refs = vec![soft_pointer(0), hard_pointer(feature), hard_pointer(feature), soft_pointer(0), hard_pointer(style), hard_pointer(0)];
    refs.extend(profiles.iter().map(|p| soft_pointer(*p)));
    refs.extend(views.iter().chain(groups).map(|v| soft_pointer(*v)));
    // An offset alignment's parent is its last reference (after its
    // profiles; OP01, OB01); an offset alignment has no superelevation
    // (see `add_superelevation`).
    refs.extend(superelevation_refs(&timing.superelevation, common.handle.value()));
    refs.extend(offset.map(|o| soft_pointer(o.parent)));
    // A curb return names its roads last: in, in, out, out, in, out; an
    // intersection's: in road, in offset, out road, out offset, the
    // intersection (WC40).
    if let Some(c) = &timing.connected {
        let [a, b] = c.roads;
        match &c.intersection {
            Some(x) => refs.extend([a, x.offsets[0], b, x.offsets[1], x.intersection].map(soft_pointer)),
            None => refs.extend([a, a, b, b, a, b].map(soft_pointer)),
        }
    }
    let mut strings = vec!["AeccImpAlignment".to_string(), String::new(), String::new()];
    strings.extend(timing.connected.as_ref().and_then(|c| c.text.clone()));
    strings.push(name.to_string());
    strings.extend((0..5 + 3 * curves + 2 * anchors.len() + speeds.len() + 2 * equations.len()).map(|_| String::new()));
    strings.extend(superelevation_strings(&timing.superelevation));
    let line_flags = if offset.is_some() { 0 } else { 2 };
    put_entity(
        doc,
        "AECC_ALIGNMENT",
        common,
        |w| {
            for v in [80, 0, 80, 80, 0, if offset.is_some_and(|o| !o.associative) { 0x0002_5F04 } else { 0x1002_5F04 }] {
                w.write_bit_long(v);
            }
            bits(w, "010101");
            match keys {
                // An alignment written again keeps its keys as stored.
                Some(k) => bits(w, k),
                None => {
                    let text = timing.connected.as_ref().is_some_and(|c| c.text.is_some());
                    byte(w, if text { 2 } else { 1 });
                    w.write_bit_long(STAMP);
                    w.write_bit_long(2);
                    w.write_bit_long(0);
                    w.write_bit_long(0);
                    // A curb return's curve parameters (a text key).
                    if text {
                        w.write_bit_long(KEY_CURB_CURVE);
                    }
                }
            }
            bl_byte(w, 0);
            // The edge id ends two bits after the run's byte 0x40 (its low
            // bits carry the id's high bits).
            bits(w, &"0".repeat(115));
            bits(w, &format!("00000010{:08b}{:02b}11010", 0x40 | (edge >> 2), edge & 3));
            w.write_bit_long(first_id);
            w.write_bit_double(0.0);
            w.write_bit_double(start);
            bits(w, "0000011");
            w.write_bit_double(match kind {
                AlignmentKind::Rail { gauge } => gauge,
                _ => 0.0,
            });
            w.write_bit(false);
            w.write_bit_long(first_id);
            w.write_bit_long(elements.len() as i32);
            // Each curve element's head design speed: the speed in effect
            // at the element's end (the last speed row at or before it;
            // the offset alignment's own start speed is not one of them —
            // the application leaves an offset's element heads at BD -1).
            let head_speeds: Vec<(i16, (bool, f64))> = {
                let ends: Vec<(i16, f64)> = spans(elements)
                    .map(|sp| {
                        sp.into_iter()
                            .map(|(e, from, pieces)| (e.id, from + piece_lengths(e, &pieces).iter().sum::<f64>()))
                            .collect()
                    })
                    .unwrap_or_default();
                elements
                    .iter()
                    .map(|e| {
                        let Some(end) = ends.iter().find(|(id, _)| *id == e.id).map(|(_, s)| *s) else {
                            return (e.id, (false, -1.0));
                        };
                        match timing.speeds.iter().filter(|(s, _, _)| *s <= end).max_by(|a, b| a.0.total_cmp(&b.0)) {
                            Some((_, v, _)) => (e.id, (true, *v)),
                            None => (e.id, (false, -1.0)),
                        }
                    })
                    .collect()
            };
            let point = |w: &mut DwgMergedWriter, p: Vector2| {
                w.write_raw_double(p.x);
                w.write_raw_double(p.y);
            };
            for e in elements {
                let ids = |w: &mut DwgMergedWriter| {
                    w.write_bit_long(i32::from(e.id));
                    w.write_bit_long(i32::from(e.previous));
                    w.write_bit_long(i32::from(e.next));
                };
                // A curve element's head: its design speed (the speed in
                // effect at the element's end, present flag set; none as
                // the present flag clear and BD -1 — the application's
                // stored form, the 2026-12-07 sub-row captures), the
                // parameter block, the constraint.
                let head = head_speeds.iter().find(|(id, _)| *id == e.id).map(|(_, h)| *h).unwrap_or((false, -1.0));
                let curve = |w: &mut DwgMergedWriter, kind: i32, flags: i16, constraint: i32| {
                    w.write_bit_long(kind);
                    w.write_bit_short(flags);
                    w.write_bit(false);
                    w.write_bit(head.0);
                    w.write_bit_double(head.1);
                    w.write_bit_double(-1.0);
                    w.write_bit_short(1);
                    w.write_bit_double(-1.0);
                    w.write_bit_long(constraint);
                };
                match e.kind {
                    AlignmentElementKind::FixedLine { start, end } => {
                        w.write_bit_long(LINE);
                        w.write_bit_short(line_flags);
                        w.write_bit(false);
                        w.write_bit_short(FIXED);
                        ids(w);
                        point(w, start);
                        point(w, end);
                    }
                    AlignmentElementKind::FreeArc { radius } => {
                        curve(w, ARC, 2, BETWEEN_LINES);
                        w.write_bit(false);
                        ids(w);
                        w.write_bit_double(radius);
                    }
                    AlignmentElementKind::FixedArc { start, mid, end } => {
                        curve(w, ARC, line_flags, FIXED_ARC);
                        w.write_bit(false);
                        ids(w);
                        for p in [start, mid, end] {
                            point(w, p);
                        }
                    }
                    AlignmentElementKind::Points { ref points } => {
                        curve(w, TRANSITION, 0, POINT_SETS);
                        ids(w);
                        w.write_bit_long(1);
                        w.write_bit_long(4096);
                        w.write_bit_long(points.len() as i32);
                        for p in points {
                            point(w, *p);
                        }
                    }
                    // With a spiral on one side only, Civil 3D 2027 writes the
                    // record without the zero length, under the floating
                    // spiral-curve's or curve-spiral's constraint with the
                    // one-sided flags (its `AddFreeSCS` with a zero length).
                    AlignmentElementKind::FreeSpiralCurveSpiral { spiral_in, radius, spiral_out, shape } => {
                        let (constraint, values) = match (spiral_in > SOLVED, spiral_out > SOLVED) {
                            (true, false) => (ONE_SIDED | SCS_SPIRAL_IN_ONLY, vec![spiral_in, radius]),
                            (false, true) => (ONE_SIDED | SCS_SPIRAL_OUT_ONLY, vec![radius, spiral_out]),
                            _ => (SCS_BETWEEN_LINES, vec![spiral_in, radius, spiral_out]),
                        };
                        curve(w, SPIRAL_CURVE_SPIRAL, 2, constraint);
                        ids(w);
                        w.write_bit_long(shape.code());
                        for v in values {
                            w.write_bit_double(v);
                        }
                    }
                    AlignmentElementKind::FloatingSpiralSpiralCurve { spiral_out, spiral_in, radius, end, shape } => {
                        curve(w, FLOATING_SPIRAL_SPIRAL_CURVE, line_flags, 1);
                        ids(w);
                        // The group's spiral definition.
                        w.write_bit_long(shape.code());
                        for v in [spiral_out, spiral_in, radius] {
                            w.write_bit_double(v);
                        }
                        point(w, end);
                    }
                    AlignmentElementKind::BestFitArc { radius, ref points, ref before_radius, ref after_radius } => {
                        curve(w, ARC, line_flags, BEST_FIT_ARC);
                        w.write_bit(false);
                        ids(w);
                        // The regression record, written back as it was
                        // read: BS 0, the source-point count twice, then
                        // one record per point — the point, the constant
                        // 1.0, its offset, its projection — and a tail of
                        // a one-bit 0, BS -193, nine BS 256 markers, the
                        // point's zero-based source index and BS 0. After
                        // the last record: the record's carried 79-bit
                        // block, the fitted radius, and its carried
                        // 162-bit run to the record's end (the decoded
                        // source record holds data in both runs, so they
                        // are written from it and nothing is invented).
                        w.write_bit_short(0);
                        let n = points.len().min(i16::MAX as usize) as i16;
                        w.write_bit_short(n);
                        w.write_bit_short(n);
                        for (i, p) in points.iter().enumerate() {
                            w.write_bit_double(p.point.x);
                            w.write_bit_double(p.point.y);
                            w.write_bit_double(1.0);
                            w.write_bit_double(p.offset);
                            w.write_bit_double(p.projection.x);
                            w.write_bit_double(p.projection.y);
                            if i + 1 == points.len() {
                                bits(w, "01");
                                bits(w, before_radius);
                                w.write_bit_double(radius);
                                bits(w, after_radius);
                                break;
                            }
                            bits(w, "00");
                            w.write_raw_short(-193);
                            for _ in 0..9 {
                                w.write_bit_short(256);
                            }
                            w.write_bit_short(i as i16);
                            w.write_bit_short(0);
                        }
                    }
                    AlignmentElementKind::ThreeCenteredArc { arcs } => {
                        curve(w, TRANSITION, 2, 1);
                        ids(w);
                        for v in [0, 1, 3] {
                            w.write_bit_long(v);
                        }
                        for (r, l) in arcs {
                            w.write_bit_double(r);
                            w.write_bit_double(l);
                        }
                    }
                    // A curb return's spirals (CG02): the spiral in from its
                    // start and direction, the spiral out from the start and
                    // direction its connection block keeps; both end with
                    // BD 0, BD 0, BD 1.
                    AlignmentElementKind::SpiralIn { start, direction, length, radius, clockwise, shape } => {
                        curve(w, SPIRAL, 2, 0);
                        ids(w);
                        w.write_bit_long(shape.code());
                        w.write_bit(clockwise);
                        point(w, start);
                        point(w, direction);
                        for v in [length, radius, 0.0, 0.0, 1.0] {
                            w.write_bit_double(v);
                        }
                    }
                    AlignmentElementKind::SpiralOut { radius, length, clockwise, shape } => {
                        let (from, along) = timing.connected.as_ref().and_then(|c| c.spiral_out).unwrap_or_default();
                        curve(w, SPIRAL, 2, 1);
                        ids(w);
                        w.write_bit_long(shape.code());
                        w.write_bit(clockwise);
                        w.write_bit_double(radius);
                        w.write_bit_double(length);
                        point(w, from);
                        point(w, along);
                        for v in [0.0, 0.0, 1.0] {
                            w.write_bit_double(v);
                        }
                    }
                    _ => {}
                }
            }
            for v in [profiles.len(), views.len(), groups.len(), anchors.len()] {
                w.write_bit_long(v as i32);
            }
            for a in anchors {
                write_anchor(w, a);
            }
            w.write_bit_long(equations.len() as i32);
            for (raw, id, back, ahead, increasing) in equations {
                bits(w, "00");
                w.write_byte(0xBE);
                w.write_byte(0x04);
                w.write_bit_double(*raw);
                w.write_bytes(id);
                w.write_bit_double(*back);
                w.write_bit_double(*ahead);
                w.write_bit(*increasing);
            }
            w.write_bit_long(1);
            w.write_bit_long(speeds.len() as i32);
            for (station, speed, id) in &speeds {
                w.write_bit_long(1);
                w.write_bit_double(*station);
                w.write_bit_double(*speed);
                w.write_bytes(id);
            }
            w.write_bit_double(100.0);
            if timing.superelevation.is_empty() {
                w.write_bit_long(0);
            } else {
                w.write_bit_long(1);
                write_superelevation(w, &timing.superelevation);
            }
            w.write_bit_long(0);
            match offset {
                None if timing.connected.is_some() => {
                    w.write_bit_long(3);
                    if let Some(c) = &timing.connected {
                        write_connected(w, c);
                    }
                }
                None => {
                    let (code, extra): (i32, &[i32]) = match kind {
                        AlignmentKind::Centerline => (1, &[]),
                        AlignmentKind::Utility => (4, &[]),
                        AlignmentKind::Rail { .. } => (5, &[0]),
                    };
                    for v in [code, 2, 2, 2, 0].iter().chain(extra).chain(&[3]) {
                        w.write_bit_long(*v);
                    }
                }
                Some(o) => {
                    w.write_bit_long(2);
                    write_offset_block(w, o);
                    for v in [0, 0, 3] {
                        w.write_bit_long(v);
                    }
                }
            }
            w.write_bit(false);
            w.write_bit_short(VERSION);
        },
        Body { refs, strings },
    )
}

/// The offset block of an offset alignment (the reader's
/// `offset_parameters`):
///
/// ```text
/// BL 1 (follows its parent), BL 2, BL 1, BD offset, BL side (1 left,
/// 2 right), B 0, B 0 (start and end not locked to the parent's), BL 1
/// (geometry locking), BL r, r x region { BD offset, BD parent start,
/// BD parent end, BD start, BD end, BL kind (2 nominal, 1 widening),
/// BL first element, BL last element, BL 0 x 5, BL 3 }, BL t, t x
/// transition { BL 1 (linear), BD length, BL element, BD 0, BD 0, BL 2,
/// BD 0 }, BL k, k x { BL parent element, BL -1, BL n, n x BL element },
/// BL a, a x { BD parent station, the parent anchor's identifier }
/// ```
fn write_offset_block(w: &mut DwgMergedWriter, o: &OffsetRecord) {
    for v in [1, 2, 1] {
        w.write_bit_long(v);
    }
    w.write_bit_double(o.offset);
    w.write_bit_long(if o.offset < 0.0 { 1 } else { 2 });
    w.write_bit(false);
    w.write_bit(false);
    w.write_bit_long(1);
    w.write_bit_long(o.regions.len() as i32);
    for r in &o.regions {
        for v in [r.offset, r.parent.0, r.parent.1, r.own.0, r.own.1] {
            w.write_bit_double(v);
        }
        for v in [if r.widening { 1 } else { 2 }, r.first, r.last, 0, 0, 0, 0, 0, 3] {
            w.write_bit_long(v);
        }
    }
    w.write_bit_long(o.transitions.len() as i32);
    for (length, element) in &o.transitions {
        w.write_bit_long(1);
        w.write_bit_double(*length);
        w.write_bit_long(*element);
        w.write_bit_double(0.0);
        w.write_bit_double(0.0);
        w.write_bit_long(2);
        w.write_bit_double(0.0);
    }
    w.write_bit_long(o.map.len() as i32);
    for (parent, elements) in &o.map {
        for v in [*parent, -1, elements.len() as i32] {
            w.write_bit_long(v);
        }
        for e in elements {
            w.write_bit_long(*e);
        }
    }
    w.write_bit_long(o.anchors.len() as i32);
    for (station, id) in &o.anchors {
        w.write_bit_double(*station);
        w.write_bytes(id);
    }
}

/// Anchor kind of a profile's start, of an offset alignment's range ends on
/// its parent, and of an offset alignment's own start.
pub(super) const PROFILE_ANCHOR: i32 = 32763;
const OFFSET_END_ANCHOR: i32 = 6;
const OWN_START_ANCHOR: i32 = 2;

/// A solved piece: its kind, signed curvature (curves) and points.
type Piece = (AlignmentPiece, f64, Vec<Vector2>);

/// Length of a piece: a curve's arc, a line's or a spiral's points.
fn piece_length((kind, k, points): &Piece) -> f64 {
    let (first, last) = (points[0], points[points.len() - 1]);
    match kind {
        AlignmentPiece::Curve if *k != 0.0 => 2.0 * (first.distance(&last) * k.abs() / 2.0).min(1.0).asin() / k.abs(),
        _ => points.windows(2).map(|w| w[0].distance(&w[1])).sum(),
    }
}

/// The elements of an alignment in station order, each a curve or not,
/// as pieces of kind (0 line, 1 arc, 2 spiral), length and signed radius
/// (right of travel positive; a spiral's that of its arc, 0 on lines):
/// lines and arcs one piece, spiral-curve-spirals three (spirals of their
/// stored lengths), with each element's first and last point. `None`
/// for other elements.
#[expect(clippy::type_complexity, reason = "a tuple of results that its callers destructure at once")]
pub(super) fn element_pieces(elements: &[AlignmentElement]) -> Option<Vec<(bool, Vec<(u8, f64, f64)>, [Vector2; 2])>> {
    let mut out = Vec::new();
    for (e, _, pieces) in spans(elements)? {
        let radius = |p: &Piece| if p.1 != 0.0 { -1.0 / p.1 } else { 0.0 };
        // An arc's length, also past half a circle (its middle point then
        // lies farther than the radius from its chord's middle).
        let arc = |(_, k, points): &Piece| {
            let (a, b) = (points[0], points[points.len() - 1]);
            let r = 1.0 / k.abs();
            let half = (a.distance(&b) / (2.0 * r)).clamp(-1.0, 1.0).asin();
            let past = points[points.len() / 2].distance(&Vector2::new((a.x + b.x) / 2.0, (a.y + b.y) / 2.0)) > r;
            2.0 * r * if past { std::f64::consts::PI - half } else { half }
        };
        let ends = [*pieces.first()?.2.first()?, *pieces.last()?.2.last()?];
        let (curve, parts) = match (&e.kind, pieces.as_slice()) {
            (_, [p]) if p.0 == AlignmentPiece::Line => (false, vec![(0, piece_length(p), 0.0)]),
            (_, [p]) if p.0 == AlignmentPiece::Curve && p.1 != 0.0 => (true, vec![(1, arc(p), radius(p))]),
            (AlignmentElementKind::FreeSpiralCurveSpiral { spiral_in, spiral_out, .. }, [_, c, _]) if c.0 == AlignmentPiece::Curve && c.1 != 0.0 => {
                let r = radius(c);
                (true, vec![(2, *spiral_in, r), (1, arc(c), r), (2, *spiral_out, r)])
            }
            // A spiral on one side only.
            (AlignmentElementKind::FreeSpiralCurveSpiral { spiral_in, .. }, [s, c]) if s.0 == AlignmentPiece::Spiral && c.0 == AlignmentPiece::Curve && c.1 != 0.0 => {
                let r = radius(c);
                (true, vec![(2, *spiral_in, r), (1, arc(c), r)])
            }
            (AlignmentElementKind::FreeSpiralCurveSpiral { spiral_out, .. }, [c, s]) if s.0 == AlignmentPiece::Spiral && c.0 == AlignmentPiece::Curve && c.1 != 0.0 => {
                let r = radius(c);
                (true, vec![(1, arc(c), r), (2, *spiral_out, r)])
            }
            _ => return None,
        };
        out.push((curve, parts, ends));
    }
    Some(out)
}

/// The point at distance `s` from a piece's start and the direction
/// there.
fn piece_point((kind, k, points): &Piece, s: f64) -> (Vector2, Vector2) {
    let (first, last) = (points[0], points[points.len() - 1]);
    let unit = |v: Vector2| v * (1.0 / v.length());
    let left = |u: Vector2| Vector2::new(-u.y, u.x);
    if *kind == AlignmentPiece::Curve && *k != 0.0 && first != last {
        // The chord turns half the sweep from the start's direction.
        let sweep = 2.0 * (first.distance(&last) * k.abs() / 2.0).min(1.0).asin() * k.signum();
        let chord = unit(last - first);
        let (c, d) = ((-sweep / 2.0).cos(), (-sweep / 2.0).sin());
        let t0 = Vector2::new(c * chord.x - d * chord.y, d * chord.x + c * chord.y);
        let center = first + left(t0) * (1.0 / k);
        let (c, d) = ((s * k).cos(), (s * k).sin());
        let r = first - center;
        let p = center + Vector2::new(c * r.x - d * r.y, d * r.x + c * r.y);
        return (p, Vector2::new(c * t0.x - d * t0.y, d * t0.x + c * t0.y));
    }
    let mut left_over = s;
    for w in points.windows(2) {
        let l = w[0].distance(&w[1]);
        if l > 0.0 && (left_over <= l || std::ptr::eq(w[1..].as_ptr(), &points[points.len() - 1])) {
            return (w[0] + (w[1] - w[0]) * (left_over / l), unit(w[1] - w[0]));
        }
        left_over -= l;
    }
    (last, if first == last { Vector2::new(1.0, 0.0) } else { unit(last - first) })
}

/// The lengths of an element's pieces: a spiral-curve-spiral's spirals
/// their stored lengths (their solved points run a little short), the
/// others [`piece_length`].
fn piece_lengths(e: &AlignmentElement, pieces: &[Piece]) -> Vec<f64> {
    let mut out: Vec<f64> = pieces.iter().map(piece_length).collect();
    if let AlignmentElementKind::FreeSpiralCurveSpiral { spiral_in, spiral_out, .. } = e.kind {
        match (out.as_mut_slice(), spiral_in > SOLVED, spiral_out > SOLVED) {
            ([a, _, b], true, true) => (*a, *b) = (spiral_in, spiral_out),
            ([a, _], true, false) => *a = spiral_in,
            ([_, b], false, true) => *b = spiral_out,
            _ => {}
        }
    }
    out
}

/// The elements in station order with their pieces and where each starts
/// (distance from the path's start): lines and arcs make one piece,
/// spiral-curve-spirals three.
fn spans(elements: &[AlignmentElement]) -> Option<Vec<(&AlignmentElement, f64, Vec<Piece>)>> {
    let pieces = pieces_with_curvature(elements);
    let mut out = Vec::with_capacity(elements.len());
    let mut at = elements.iter().find(|e| e.previous == 0);
    let (mut used, mut from) = (0, 0.0);
    while let Some(e) = at {
        let n = match e.kind {
            AlignmentElementKind::FreeSpiralCurveSpiral { spiral_in, spiral_out, .. } => scs_pieces(spiral_in, spiral_out),
            _ => 1,
        };
        let own = pieces.get(used..used + n)?.to_vec();
        used += n;
        let length: f64 = piece_lengths(e, &own).iter().sum();
        out.push((e, from, own));
        from += length;
        (out.len() <= elements.len()).then_some(())?;
        at = (e.next != 0).then(|| elements.iter().find(|x| x.id == e.next)).flatten();
    }
    (out.len() == elements.len() && used == pieces.len()).then_some(out)
}

/// The critical stations of the superelevation `curves` of the alignment
/// `elements` (start station `start`): station, curve element, kind code,
/// ending and cross slopes, in station order; and the alignment's end
/// station.
#[expect(clippy::type_complexity, reason = "a tuple of results that its callers destructure at once")]
pub(super) fn superelevation_stations(elements: &[AlignmentElement], start: f64, curves: &[SuperelevationCurveData]) -> Option<(Vec<(f64, i16, i32, bool, [f64; 8])>, f64)> {
    let spans = spans(elements)?;
    let mut out = Vec::new();
    for c in curves {
        let (e, from, pieces) = spans.iter().find(|(e, _, _)| e.id == c.element)?;
        let to = from + piece_lengths(e, pieces).iter().sum::<f64>();
        out.extend(c.stations.iter().map(|s| (start + if s.ending { to } else { *from } + s.offset, c.element, s.kind, s.ending, s.slopes)));
    }
    out.sort_by(|a, b| a.0.total_cmp(&b.0));
    let length: f64 = spans.iter().flat_map(|(e, _, p)| piece_lengths(e, p)).sum();
    Some((out, start + length))
}

/// The station of the point of the alignment `elements` (start station
/// `start`) nearest to `p`: lines and arcs exactly, spirals along their
/// points.
pub(super) fn station_of_point(elements: &[AlignmentElement], start: f64, p: Vector2) -> Option<f64> {
    let mut best: Option<(f64, f64)> = None;
    let mut take = |d: f64, s: f64| {
        if best.is_none_or(|b| d < b.0) {
            best = Some((d, s));
        }
    };
    for (e, from, pieces) in spans(elements)? {
        let mut at = from;
        // A spiral's points run a little short of its length: their
        // distances are scaled to it.
        for (piece, length) in pieces.iter().zip(piece_lengths(e, &pieces)) {
            let scale = length / piece_length(piece).max(1e-12);
            let (kind, k, points) = piece;
            let (first, last) = (points[0], points[points.len() - 1]);
            if *kind == AlignmentPiece::Curve && *k != 0.0 && first != last {
                let r = 1.0 / k.abs();
                let sweep = 2.0 * (first.distance(&last) * k.abs() / 2.0).min(1.0).asin();
                let (_, tangent) = piece_point(piece, 0.0);
                let left = Vector2::new(-tangent.y, tangent.x);
                let center = first + left * (r * k.signum());
                let angle = |q: Vector2| (q.y - center.y).atan2(q.x - center.x);
                // Turned from the start in the direction of travel.
                let turned = ((angle(p) - angle(first)) * k.signum()).rem_euclid(std::f64::consts::TAU);
                let a = if turned <= sweep { turned } else if turned - sweep < std::f64::consts::TAU - turned { sweep } else { 0.0 };
                let (q, _) = piece_point(piece, a * r);
                take(q.distance(&p), start + at + a * r);
            } else {
                let mut run = 0.0;
                for w in points.windows(2) {
                    let (d, l) = (w[1] - w[0], w[0].distance(&w[1]));
                    let t = if l > 0.0 { ((p - w[0]).dot(&d) / (l * l)).clamp(0.0, 1.0) } else { 0.0 };
                    take((w[0] + d * t).distance(&p), start + at + (run + t * l) * scale);
                    run += l;
                }
            }
            at += length;
        }
    }
    best.map(|b| b.1)
}

/// The point at `station` (start station `start`) of the solved path and
/// its direction.
fn station_point(spans: &[(&AlignmentElement, f64, Vec<Piece>)], start: f64, station: f64) -> Option<(Vector2, Vector2)> {
    let (e, from, pieces) = spans.iter().rev().find(|(_, from, _)| station - start >= *from - 1e-9)?;
    let mut s = station - start - from;
    for (i, (p, l)) in pieces.iter().zip(piece_lengths(e, pieces)).enumerate() {
        if s <= l || i + 1 == pieces.len() {
            // Along a spiral's points, scaled from its length to theirs.
            return Some(piece_point(p, s.min(l) * piece_length(p) / l.max(1e-12)));
        }
        s -= l;
    }
    None
}

/// An anchor of `kind` at `station` of the alignment `elements` with start
/// station `start`: the element the station lies on (the one that starts
/// there at a join, the last one at the end), the distances to its ends,
/// its ends and the point at the station.
pub(super) fn anchor_at(elements: &[AlignmentElement], start: f64, kind: i32, id: [u8; 16], station: f64) -> Option<AlignmentAnchor> {
    let spans = spans(elements)?;
    let total: f64 = spans.iter().map(|(e, _, p)| piece_lengths(e, p).iter().sum::<f64>()).sum();
    let tol = 1e-9 * total.max(1.0);
    let s = station - start;
    (s >= -tol && s <= total + tol).then_some(())?;
    let i = spans.iter().rposition(|(_, from, _)| s >= *from - tol)?;
    let (e, from, pieces) = &spans[i];
    let length: f64 = piece_lengths(e, pieces).iter().sum();
    let along = (s - from).clamp(0.0, length);
    let (first, last) = (pieces.first()?.2[0], *pieces.last()?.2.last()?);
    Some(AlignmentAnchor {
        id,
        flag: true,
        kind,
        value: 0.0,
        station,
        along,
        remaining: length - along,
        element: i32::from(e.id),
        previous: i32::from(e.previous),
        next: i32::from(e.next),
        element_start: first,
        element_end: last,
        point: station_point(&spans, start, station)?.0,
    })
}

/// Replaces the elements of `alignment` (an alignment this crate writes
/// again) with the fixed lines through `vertices` and the curve
/// `curves[j]` at inner vertex `j + 1`, as [`add_alignment_with_curves`]
/// lays them out, keeping its handle, name, layer, type, style, class
/// keys, profiles, profile views and sample line groups. Its companion
/// feature style takes the new path in place (same handle, tag and name).
///
/// Every station anchor stays at its station and moves onto the new
/// element there: a profile's start, a station equation's and a design
/// speed's anchors keep their identifiers, so what ties to them stands.
/// An anchor past the new end refuses the rewrite.
///
/// Refused: an offset alignment, an alignment with superelevation curves
/// (their critical stations are laid on the elements), an alignment
/// another alignment follows (an offset alignment or a curb return, whose
/// own elements would have to move with it), a best-fit group (its
/// regression record cannot be rebuilt from vertices), and a record this
/// crate cannot write again bit for bit. Objects that sample the
/// alignment (a surface profile's samples, a profile view's grid, a
/// corridor's frequency stations) keep what they hold until the
/// application rebuilds them.
pub fn set_alignment_elements(doc: &mut CadDocument, alignment: Handle, vertices: &[Vector2], curves: &[VertexCurve]) -> Result<(), DxfError> {
    if vertices.len() < 2 || vertices.iter().any(|p| !p.x.is_finite() || !p.y.is_finite()) || vertices.windows(2).any(|w| w[0] == w[1]) {
        return Err(invalid("an alignment needs two or more distinct finite vertices"));
    }
    if curves.len() + 2 != vertices.len() {
        return Err(invalid("an alignment needs one curve per inner vertex"));
    }
    if curves.iter().any(|c| matches!(c, VertexCurve::BestFitArcTo { .. })) {
        return Err(invalid("a best-fit arc needs its regression record, which a rewrite cannot rebuild"));
    }
    if let Some(fault) = curve_fault(vertices, curves) {
        return Err(invalid(&fault));
    }
    let elements = elements(vertices, curves);
    if elements.iter().any(|e| e.id < 1) {
        return Err(invalid("the alignment's element ids must stay in 1..=32767"));
    }
    let path = solve(vertices, curves, &elements).ok_or_else(|| invalid("a curve has no turn or is not positive, or the curves do not fit on the lines"))?;
    let (w, profiles) = rewritable(doc, alignment, |h| super::profile::identifier(doc, h)).ok_or_else(|| invalid("the alignment is not one this crate writes"))?;
    if w.offset.is_some() {
        return Err(invalid("an offset alignment follows its parent; it is not rewritten from vertices"));
    }
    if !w.timing.superelevation.is_empty() {
        return Err(invalid("an alignment with superelevation curves is not rewritten (their stations are laid on its elements)"));
    }
    let followed = doc.entities().any(|e| match e {
        crate::entities::EntityType::Extended(x) if x.common.handle != alignment => {
            matches!(&x.data, crate::entities::ExtendedEntityData::Civil(a) if a.dxf_name == "AECC_ALIGNMENT" && a.typed_handles().iter().any(|r| r.0 == alignment.value()))
        }
        _ => false,
    });
    if followed {
        return Err(invalid("another alignment (an offset alignment or a curb return) follows this one"));
    }
    let anchors = w
        .anchors
        .iter()
        .map(|a| anchor_at(&elements, w.timing.start, a.kind, a.id, a.station).ok_or_else(|| invalid("a station tied to the alignment (a profile's start, a station equation, a design speed) is past its new end")))
        .collect::<Result<Vec<_>, _>>()?;
    // The companion feature style: its node and its entry there.
    let companion = Handle::new(w.feature);
    let node = object(doc, companion).filter(|o| o.dxf_name == "AECC_FEATURE_STYLE").map(|o| o.owner).ok_or_else(|| invalid("the alignment's feature style cannot be read"))?;
    let entry = read_node(doc, node).and_then(|n| {
        let text = |k: i32| k as u32 & 0x8000_0000 != 0;
        let mut names = n.names.iter();
        let mut found = None;
        for c in &n.children {
            let name = if text(c.0) { names.next().cloned() } else { None };
            if c.1 == w.feature {
                found = name.map(|name| (c.0 as u32, name));
            }
        }
        found
    });
    let (tag, label) = entry.ok_or_else(|| invalid("the alignment's feature style is not in its node"))?;
    let original_companion = doc.objects.get(&companion).cloned().ok_or_else(|| invalid("the alignment's feature style cannot be read"))?;
    let handles: Vec<u64> = profiles.iter().map(|p| p.handle).collect();
    let original = checked_original(doc, alignment, &w, &handles)?;
    let restore = |doc: &mut CadDocument| {
        if let Some(slot) = doc.get_entity_mut(alignment) {
            *slot = original.clone();
        }
        doc.objects.insert(companion, original_companion.clone());
    };
    let written = write_alignment_of(doc, w.common.clone(), &w.name, &elements, w.style, w.feature, w.edge, Some(&w.keys), &handles, &anchors, &w.views, &w.groups, None, w.kind, &w.timing)
        .and_then(|_| write_companion(doc, companion, node, tag, alignment, &path, &label, false));
    if let Err(e) = written {
        restore(doc);
        return Err(e);
    }
    Ok(())
}

/// Writes `alignment` again from `w` with the profiles `profiles` and
/// checks that this gives its record back bit for bit (nothing this crate
/// does not write is lost); returns the record as it was, to restore it
/// if a later step fails. A record that does not come back is restored
/// and refused.
fn checked_original(doc: &mut CadDocument, alignment: Handle, w: &Written, profiles: &[u64]) -> Result<crate::entities::EntityType, DxfError> {
    let bits_of = |doc: &CadDocument| -> Option<Vec<u8>> {
        match doc.get_entity(alignment)? {
            crate::entities::EntityType::Extended(x) => match &x.data {
                crate::entities::ExtendedEntityData::Civil(a) => {
                    let (data, start, end) = a.main_stream()?;
                    Some((start..end).map(|i| data[i / 8] >> (7 - i % 8) & 1).collect())
                }
                _ => None,
            },
            _ => None,
        }
    };
    let original = doc.get_entity(alignment).cloned().ok_or_else(|| invalid("alignment not found"))?;
    let old = bits_of(doc);
    let same = write_alignment_of(doc, w.common.clone(), &w.name, &w.elements, w.style, w.feature, w.edge, Some(&w.keys), profiles, &w.anchors, &w.views, &w.groups, w.offset.as_ref(), w.kind, &w.timing).is_ok() && bits_of(doc) == old;
    if !same {
        if let Some(slot) = doc.get_entity_mut(alignment) {
            *slot = original;
        }
        return Err(invalid("the alignment holds data this crate does not write"));
    }
    Ok(original)
}

/// The records other than `except` that refer to `record` (by any
/// reference), and the companion feature styles that refer to it (they
/// go with it).
fn referrers(doc: &CadDocument, record: Handle, except: &[Handle]) -> (Vec<Handle>, Vec<Handle>) {
    let mut others = Vec::new();
    let mut companions = Vec::new();
    for e in doc.entities() {
        if let crate::entities::EntityType::Extended(x) = e {
            if let crate::entities::ExtendedEntityData::Civil(a) = &x.data {
                if x.common.handle != record && !except.contains(&x.common.handle) && a.typed_handles().iter().any(|r| r.0 == record.value()) {
                    others.push(x.common.handle);
                }
            }
        }
    }
    // In handle order (not the map's), so the lists do not depend on it.
    let mut handles: Vec<Handle> = doc.objects.keys().copied().collect();
    handles.sort();
    for h in &handles {
        if let Some(crate::objects::ObjectType::Civil(a)) = doc.objects.get(h) {
            if *h == record || except.contains(h) || a.owner == record || !a.typed_handles().iter().any(|r| r.0 == record.value()) {
                continue;
            }
            if a.dxf_name == "AECC_FEATURE_STYLE" && a.typed_handles().first().map(|r| r.0) == Some(record.value()) {
                companions.push(*h);
            } else {
                others.push(*h);
            }
        }
    }
    (others, companions)
}

/// Takes `record` away with the objects it owns and its companion feature
/// styles (out of their nodes).
fn drop_record(doc: &mut CadDocument, record: Handle, companions: &[Handle]) -> Result<(), DxfError> {
    for c in companions {
        let node = object(doc, *c).map(|o| o.owner);
        if let Some(node) = node.filter(|n| read_node(doc, *n).is_some_and(|t| t.children.iter().any(|x| x.1 == c.value()))) {
            remove_node_child(doc, node, *c)?;
        }
        doc.objects.remove(c);
    }
    let mut owned: Vec<Handle> = doc.objects.iter().filter_map(|(h, o)| matches!(o, crate::objects::ObjectType::Civil(a) if a.owner == record).then_some(*h)).collect();
    owned.sort();
    for h in owned {
        doc.objects.remove(&h);
    }
    doc.remove_entity(record);
    Ok(())
}

/// Removes the profile `profile` of an alignment this crate writes: the
/// alignment is written again without it in its profile list and without
/// its station anchor, and the profile's record, the helper records it
/// owns and its companion feature style (an offset profile's) go.
///
/// Refused while anything else refers to the profile: a profile view
/// drawing it, its labels, an offset or static profile made from it, a
/// corridor or a curb return. Remove those first.
pub fn remove_profile(doc: &mut CadDocument, profile: Handle) -> Result<(), DxfError> {
    let alignment = match doc.get_entity(profile) {
        Some(crate::entities::EntityType::Extended(x)) => match &x.data {
            crate::entities::ExtendedEntityData::Civil(a) if a.dxf_name == "AECC_PROFILE" => a.typed_handles().get(12).map(|r| Handle::new(r.0)),
            _ => None,
        },
        _ => None,
    }
    .ok_or_else(|| invalid("profile not found"))?;
    let (others, companions) = referrers(doc, profile, &[alignment]);
    if !others.is_empty() {
        return Err(invalid("other records refer to the profile (a profile view, labels, a profile made from it, a corridor); remove them first"));
    }
    let (w, before) = rewritable(doc, alignment, |h| super::profile::identifier(doc, h)).ok_or_else(|| invalid("the profile's alignment is not one this crate writes"))?;
    let gone = before.iter().find(|p| p.handle == profile.value()).ok_or_else(|| invalid("the alignment does not list the profile"))?.id;
    let handles: Vec<u64> = before.iter().map(|p| p.handle).filter(|h| *h != profile.value()).collect();
    let all: Vec<u64> = before.iter().map(|p| p.handle).collect();
    let original = checked_original(doc, alignment, &w, &all)?;
    // A surface profile has no identifier (a zero one): it has no anchor.
    let anchors: Vec<AlignmentAnchor> = w.anchors.iter().filter(|a| gone == [0; 16] || a.id != gone).cloned().collect();
    let written = write_alignment_of(doc, w.common.clone(), &w.name, &w.elements, w.style, w.feature, w.edge, Some(&w.keys), &handles, &anchors, &w.views, &w.groups, w.offset.as_ref(), w.kind, &w.timing);
    if let Err(e) = written {
        if let Some(slot) = doc.get_entity_mut(alignment) {
            *slot = original;
        }
        return Err(e);
    }
    drop_record(doc, profile, &companions)
}

/// Removes the alignment `alignment` (one this crate writes): its record,
/// the objects it owns and its companion feature style, out of its node.
///
/// Refused for an offset alignment (its parent keeps station anchors for
/// it), and while it has profiles, profile views or sample line groups, or
/// anything else refers to it (an offset alignment or curb return
/// following it, a corridor, an intersection, labels). Remove those
/// first ([`remove_profile`] for its profiles).
pub fn remove_alignment(doc: &mut CadDocument, alignment: Handle) -> Result<(), DxfError> {
    let (w, profiles) = rewritable(doc, alignment, |h| super::profile::identifier(doc, h)).ok_or_else(|| invalid("the alignment is not one this crate writes"))?;
    if !profiles.is_empty() || !w.views.is_empty() || !w.groups.is_empty() {
        return Err(invalid("the alignment has profiles, profile views or sample line groups; remove them first"));
    }
    if w.offset.is_some() {
        return Err(invalid("an offset alignment is not removed (its parent keeps anchors for it)"));
    }
    let (others, companions) = referrers(doc, alignment, &[]);
    if !others.is_empty() {
        return Err(invalid("other records refer to the alignment (an offset alignment, a curb return, a corridor, labels); remove them first"));
    }
    drop_record(doc, alignment, &companions)
}

/// Adds an alignment through `vertices` (fixed lines, no curves) on
/// `layer` (layer "0" when `None`). A drawing without an alignment style
/// collection or a node for siteless alignments gets them (`tree.rs`).
pub fn add_alignment(doc: &mut CadDocument, name: &str, vertices: &[Vector2], layer: Option<&str>) -> Result<Handle, DxfError> {
    add_alignment_with_curves(doc, name, vertices, &vec![VertexCurve::None; vertices.len().saturating_sub(2)], layer)
}

/// Adds an alignment of fixed lines through `vertices` with `curves[j]` at
/// inner vertex `j + 1`: a free arc or spiral-curve-spiral tangent to the
/// lines before and after the vertex, which end where it meets them. A
/// fixed arc through three points (`FixedArc`) or a free arc fitted
/// between the lines (`FreeArc`) spans instead: it replaces the segment
/// from this vertex to the next one, which gets no line, and runs from
/// this vertex to the next vertex (the lines keep those ends). A replayed
/// best-fit group (`BestFitArcTo`) spans the same way and ends the
/// alignment: the fit's fixed arc through its three stored points, then
/// the recorded floating spiral-spiral-curve to the last vertex. The
/// curves must fit on the lines between them.
pub fn add_alignment_with_curves(doc: &mut CadDocument, name: &str, vertices: &[Vector2], curves: &[VertexCurve], layer: Option<&str>) -> Result<Handle, DxfError> {
    add_alignment_of_kind(doc, name, vertices, curves, AlignmentKind::Centerline, layer)
}

/// A decoded best-fit arc's regression, replayed as its record form: the
/// fitted radius, every source point in regression order, and the
/// record's two unmapped bit runs as read (`before_radius` between the
/// last source point's terminator and the fitted radius, `after_radius`
/// from the radius to the record's end — each bit as `0` / `1`). The
/// corpus record (Align-4) holds data in both runs — not zeros — so the
/// replay writes them back from the decoded record and the crate invents
/// nothing: a regression without them (a hand-built one) is refused.
#[derive(Clone, Debug, PartialEq)]
pub struct BestFitRegression {
    pub radius: f64,
    pub points: Vec<crate::classes::aec::civil::BestFitPoint>,
    pub before_radius: String,
    pub after_radius: String,
}

/// [`add_alignment_with_curves`], with each best-fit group
/// (`VertexCurve::BestFitArcTo`) recorded as its regression form:
/// `regression` is the decoded best-fit record (the fitted radius and its
/// source points) written back as it was read, so the application solves
/// the replayed group the way it solves the drawing's own. The solve runs
/// on the group's primitive fixed arc either way.
pub fn add_alignment_with_best_fit_regression(doc: &mut CadDocument, name: &str, vertices: &[Vector2], curves: &[VertexCurve], regression: Option<&BestFitRegression>, layer: Option<&str>) -> Result<Handle, DxfError> {
    add_alignment_of(doc, name, vertices, curves, AlignmentKind::Centerline, regression, None, layer, 0.0, VertexCurve::None)
}

/// The recorded elements with each best-fit group's fixed arc written as
/// its regression form.
fn with_record_regression(elements: &[AlignmentElement], regression: &BestFitRegression) -> Vec<AlignmentElement> {
    elements
        .iter()
        .map(|e| {
            let next = elements.iter().find(|n| n.id == e.next).map(|n| &n.kind);
            match (&e.kind, next) {
                (AlignmentElementKind::FixedArc { .. }, Some(AlignmentElementKind::FloatingSpiralSpiralCurve { .. })) => {
                    AlignmentElement { kind: AlignmentElementKind::BestFitArc { radius: regression.radius, points: regression.points.clone(), before_radius: regression.before_radius.clone(), after_radius: regression.after_radius.clone() }, ..e.clone() }
                }
                _ => e.clone(),
            }
        })
        .collect()
}

/// [`add_alignment_with_curves`] of type `kind`: a utility alignment, or a
/// rail alignment with a positive track gauge.
pub fn add_alignment_of_kind(doc: &mut CadDocument, name: &str, vertices: &[Vector2], curves: &[VertexCurve], kind: AlignmentKind, layer: Option<&str>) -> Result<Handle, DxfError> {
    add_alignment_of(doc, name, vertices, curves, kind, None, None, layer, 0.0, VertexCurve::None)
}

/// [`add_alignment_with_curves`] stationed from `start_station`, with
/// `first` at the first vertex: `VertexCurve::None`, or a
/// `VertexCurve::FixedArc` from the first vertex through `mid` to the
/// second one in place of the first line (the curve at the second vertex
/// is then `None` or a fixed arc too: a curve fitted at a vertex needs a
/// line before it). Alignments made of fixed arcs alone are written this
/// way too.
pub fn add_alignment_with_curves_at(doc: &mut CadDocument, name: &str, start_station: f64, vertices: &[Vector2], first: VertexCurve, curves: &[VertexCurve], layer: Option<&str>) -> Result<Handle, DxfError> {
    add_alignment_of(doc, name, vertices, curves, AlignmentKind::Centerline, None, None, layer, start_station, first)
}

/// [`add_alignment_of_kind`] in the alignment style `style`, one of the
/// drawing's alignment styles (see [`civil_style_named`]).
///
/// [`civil_style_named`]: super::civil_style_named
pub fn add_alignment_with_style(doc: &mut CadDocument, name: &str, vertices: &[Vector2], curves: &[VertexCurve], kind: AlignmentKind, style: Handle, layer: Option<&str>) -> Result<Handle, DxfError> {
    let style = super::style_choice::chosen(doc, super::CivilStyleKind::Alignment, style)?;
    add_alignment_of(doc, name, vertices, curves, kind, None, Some(style), layer, 0.0, VertexCurve::None)
}

#[expect(clippy::too_many_arguments, reason = "the shared body of several public functions, which pass their arguments through")]
fn add_alignment_of(doc: &mut CadDocument, name: &str, vertices: &[Vector2], curves: &[VertexCurve], kind: AlignmentKind, regression: Option<&BestFitRegression>, style: Option<u64>, layer: Option<&str>, start: f64, first: VertexCurve) -> Result<Handle, DxfError> {
    if !start.is_finite() {
        return Err(invalid("an alignment needs a finite start station"));
    }
    if matches!(kind, AlignmentKind::Rail { gauge } if !(gauge.is_finite() && gauge > 0.0)) {
        return Err(invalid("a rail alignment needs a positive track gauge"));
    }
    // A best-fit group without its regression would write the fixed-arc
    // primitives alone — the form the application cannot close (its own
    // solve of the group runs from the regression record). Refuse it.
    if regression.is_none() && curves.iter().any(|c| matches!(c, VertexCurve::BestFitArcTo { .. })) {
        return Err(invalid("a best-fit arc needs its regression record (the application cannot close the primitive form)"));
    }
    if let Some(r) = regression {
        // The regression is replayed as its record form: the reader
        // refuses a record outside these bounds (1..=4096 source points,
        // a positive fitted radius, both runs at their fixed widths), so
        // a regression outside them writes a record the application
        // cannot read back.
        if !(r.radius.is_finite() && r.radius > 0.0) {
            return Err(invalid("a best-fit regression needs a positive fitted radius"));
        }
        if !(1..=4096).contains(&r.points.len()) {
            return Err(invalid("a best-fit regression needs 1..=4096 source points"));
        }
        if r.before_radius.len() != 79 || r.after_radius.len() != 162 || r.before_radius.chars().any(|c| c != '0' && c != '1') || r.after_radius.chars().any(|c| c != '0' && c != '1') {
            return Err(invalid("a best-fit regression carries its record's 79-bit and 162-bit runs as read (each bit as '0' / '1')"));
        }
    }
    if vertices.len() < 2 || vertices.iter().any(|p| !p.x.is_finite() || !p.y.is_finite()) || vertices.windows(2).any(|w| w[0] == w[1]) {
        return Err(invalid("an alignment needs two or more distinct finite vertices"));
    }
    if curves.len() + 2 != vertices.len() {
        return Err(invalid("an alignment needs one curve per inner vertex"));
    }
    if let Some(fault) = curve_fault(vertices, curves) {
        return Err(invalid(&fault));
    }
    let (elements, path) = match first {
        VertexCurve::None => {
            let elements = elements(vertices, curves);
            let path = solve(vertices, curves, &elements).ok_or_else(|| invalid("a curve has no turn or is not positive, or the curves do not fit on the lines"))?;
            (elements, path)
        }
        VertexCurve::FixedArc { mid } => leading_arc(vertices, mid, curves).ok_or_else(|| invalid("the first arc's middle point must leave its chord, the curve at the second vertex must be none or a fixed arc, and the rest must fit on the lines"))?,
        _ => return Err(invalid("an alignment can start with a fixed arc only (a curve fitted at a vertex needs a line before it)")),
    };
    // Element ids are BL (see `write_alignment_of`); ids that wrapped past
    // the i16 the element keeps are refused before anything is written.
    if elements.iter().any(|e| e.id < 1) {
        return Err(invalid("the alignment's element ids must stay in 1..=32767"));
    }
    let layer = layer.unwrap_or("0");
    let layer_handle = doc.layers.get(layer).map(|l| l.handle).ok_or_else(|| invalid("layer does not exist"))?;
    if default_style(doc).is_none() || companion_node(doc).is_none() {
        ensure_alignment_tree(doc)?;
    }
    let style = match style {
        Some(s) => s,
        None => default_style(doc).ok_or_else(|| invalid("drawing has no alignment styles"))?,
    };
    let node = companion_node(doc).ok_or_else(|| invalid("drawing has no node for siteless alignments"))?;
    let used = read_node(doc, node).ok_or_else(|| invalid("feature style node cannot be read"))?;
    let tag = (FIRST_COMPANION_TAG..).find(|t| used.children.iter().all(|c| c.0 as u32 != *t)).unwrap_or(FIRST_COMPANION_TAG);
    let common = EntityCommon {
        handle: doc.allocate_handle(),
        owner_handle: doc.header.model_space_block_handle,
        layer: layer.into(),
        layer_handle: Some(layer_handle),
        ..EntityCommon::default()
    };
    let companion = doc.allocate_handle();
    let handle = common.handle;
    let label = new_name(handle.value());
    write_companion(doc, companion, node, tag, handle, &path, &label, false)?;
    add_node_child(doc, node, tag as i32, companion, &label)?;
    let recorded = regression.map(|r| with_record_regression(&elements, r)).unwrap_or_else(|| elements.clone());
    write_alignment_of(doc, common, name, &recorded, style, companion.value(), 1, None, &[], &[], &[], &[], None, kind, &Timing { start, ..Timing::default() })
}

/// The elements and path of an alignment that starts with the fixed arc
/// from the first vertex through `mid` to the second one: the arc, then
/// the alignment through the other vertices (itself starting with a fixed
/// arc when the curve at the second vertex is one). The arc takes the
/// first curve id, in station order with the rest's curves.
fn leading_arc(vertices: &[Vector2], mid: Vector2, curves: &[VertexCurve]) -> Option<(Vec<AlignmentElement>, Vec<PathPoint>)> {
    let (a, b) = (*vertices.first()?, *vertices.get(1)?);
    let scale = vertices.iter().map(|p| p.x.abs().max(p.y.abs())).fold(1.0, f64::max);
    leaves_chord(a, b, mid, scale).then_some(())?;
    let arc = AlignmentElementKind::FixedArc { start: a, mid, end: b };
    let mut rest = match (vertices.len(), curves.first()) {
        (2, _) => Vec::new(),
        (_, Some(VertexCurve::FixedArc { mid })) => leading_arc(&vertices[1..], *mid, &curves[1..])?.0,
        (_, Some(VertexCurve::None)) => {
            let rest = elements(&vertices[1..], &curves[1..]);
            solve(&vertices[1..], &curves[1..], &rest)?;
            rest
        }
        _ => return None,
    };
    let lines = rest.iter().filter(|e| matches!(e.kind, AlignmentElementKind::FixedLine { .. })).count() as i16;
    let bump = |id: i16| if id > lines { id + 1 } else { id };
    for e in &mut rest {
        (e.id, e.previous, e.next) = (bump(e.id), bump(e.previous), bump(e.next));
    }
    let id = lines + 1;
    let next = rest.iter_mut().find(|e| e.previous == 0).map_or(0, |e| {
        e.previous = id;
        e.id
    });
    rest.push(AlignmentElement { id, previous: 0, next, kind: arc });
    rest.sort_by_key(|e| e.id);
    let mut path = path_of(&rest);
    path.push((*vertices.last()?, None));
    Some((rest, path))
}

/// One widening of an offset alignment: from the parent's station `start`
/// it moves to `offset` (from the parent, negative to the left) over
/// `entry` along the parent, keeps it to `end`, and comes back over `exit`
/// after `end`, by linear transitions. Chained widenings share the
/// transition between them: when the next widening's entry ramp ends where
/// this one's exit does (`start + entry` of the next == `end + exit` of
/// this one), the application stores ONE transition joining the two
/// regions' offsets (Align-6D), and so does this writer — give the next
/// widening its `start` at this one's `end` (its own entry ramp replaces
/// the shared stretch).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Widening {
    pub start: f64,
    pub end: f64,
    pub offset: f64,
    pub entry: f64,
    pub exit: f64,
}

/// Adds an offset alignment `name` at `offset` from `parent` (negative to
/// the left), between the parent's stations `range` (its whole length when
/// `None`), on `layer` (layer "0" when `None`). It follows its parent as
/// the application keeps it: every parent element in the range gives one
/// element (a line its parallel, an arc the concentric arc), the parent is
/// written again with an anchor at each end of the range and the offset
/// alignment keeps their identifiers. The parent must be a siteless
/// alignment of lines and arcs this crate writes.
pub fn add_offset_alignment(doc: &mut CadDocument, parent: Handle, name: &str, offset: f64, range: Option<(f64, f64)>, layer: Option<&str>) -> Result<Handle, DxfError> {
    add_offset_alignment_with_widenings(doc, parent, name, offset, range, &[], layer)
}

/// One stretch of an offset alignment along its parent: at one offset
/// (`ramp` none) or moving from one offset to another.
struct Stretch {
    from: f64,
    to: f64,
    offset: f64,
    ramp: Option<f64>,
    widening: bool,
}

/// [`add_offset_alignment`] with `widenings` (in station order, with their
/// transitions within the range; chained widenings may share the transition
/// between them, see [`Widening`]). Each widening is a region of its own
/// with an element per parent element it covers; each transition is one
/// element from where it starts to where it ends — a polyline over the
/// parent's elements, sampled at the arc midpoints and the element
/// boundaries it crosses, with the offset interpolated along the parent.
pub fn add_offset_alignment_with_widenings(doc: &mut CadDocument, parent: Handle, name: &str, offset: f64, range: Option<(f64, f64)>, widenings: &[Widening], layer: Option<&str>) -> Result<Handle, DxfError> {
    write_offset_alignment(doc, parent, name, offset, range, widenings, layer, (0.0, false), None)
}

/// [`add_offset_alignment_with_widenings`] in the alignment style `style`,
/// one of the drawing's alignment styles (see [`civil_style_named`]).
///
/// [`civil_style_named`]: super::civil_style_named
#[expect(clippy::too_many_arguments, reason = "one argument per field of the record it writes")]
pub fn add_offset_alignment_with_style(doc: &mut CadDocument, parent: Handle, name: &str, offset: f64, range: Option<(f64, f64)>, widenings: &[Widening], style: Handle, layer: Option<&str>) -> Result<Handle, DxfError> {
    let style = super::style_choice::chosen(doc, super::CivilStyleKind::Alignment, style)?;
    write_offset_alignment(doc, parent, name, offset, range, widenings, layer, (0.0, false), Some(style))
}

/// [`add_offset_alignment`] over the parent's whole length (or `range`)
/// with its own design speed `speed`, kept by an associative action (an intersection's
/// offset alignments; the caller adds the action).
/// It takes `style` (else the drawing's default alignment style).
#[expect(clippy::too_many_arguments, reason = "one argument per field of the record it writes")]
pub(super) fn add_kept_offset_alignment(doc: &mut CadDocument, parent: Handle, name: &str, offset: f64, range: Option<(f64, f64)>, speed: f64, style: Option<u64>, layer: Option<&str>) -> Result<Handle, DxfError> {
    write_offset_alignment(doc, parent, name, offset, range, &[], layer, (speed, true), style)
}

/// Pushes a widening's stretch, recording its index in the widening's
/// slot table.
fn push_slot(stretches: &mut Vec<Stretch>, s: &mut [usize; 4], at: usize, stretch: Stretch) {
    stretches.push(stretch);
    s[at] = stretches.len() - 1;
}

/// [`add_offset_alignment_with_widenings`]; `kept` is the own design speed
/// and whether an action keeps it, `style` the alignment style (else the
/// drawing's default).
#[expect(clippy::too_many_arguments, reason = "one argument per field of the record it writes")]
fn write_offset_alignment(doc: &mut CadDocument, parent: Handle, name: &str, offset: f64, range: Option<(f64, f64)>, widenings: &[Widening], layer: Option<&str>, kept: (f64, bool), style: Option<u64>) -> Result<Handle, DxfError> {
    if name.is_empty() {
        return Err(invalid("an offset alignment needs a name"));
    }
    let side_ok = |v: f64| v.is_finite() && v != 0.0 && v.signum() == offset.signum();
    if !offset.is_finite() || offset == 0.0 || widenings.iter().any(|w| !side_ok(w.offset)) {
        return Err(invalid("an offset alignment needs finite offsets other than 0, its widenings on its side"));
    }
    let (written, profiles) = rewritable(doc, parent, |h| super::profile::identifier(doc, h)).ok_or_else(|| invalid("the parent is not an alignment this crate writes"))?;
    if object(doc, Handle::new(written.feature)).is_none_or(|o| o.dxf_name != "AECC_FEATURE_STYLE") {
        return Err(invalid("the parent's companion is missing"));
    }
    // An offset of an alignment on a site joins that site (WC64).
    let site = on_site(doc, parent);
    if written.elements.iter().any(|e| !matches!(e.kind, AlignmentElementKind::FixedLine { .. } | AlignmentElementKind::FreeArc { .. } | AlignmentElementKind::FixedArc { .. })) {
        return Err(invalid("the parent has elements other than lines and arcs"));
    }
    let spans = spans(&written.elements).ok_or_else(|| invalid("the parent cannot be solved"))?;
    let total: f64 = spans.iter().map(|(e, _, p)| piece_lengths(e, p).iter().sum::<f64>()).sum();
    // An intersection's offsets are cut to the parent's ends (a tee
    // junction's road ending or starting at the intersection, WC50).
    let (s0, s1) = range.map_or((0.0, total), |(a, b)| if kept.1 { (a.max(0.0), b.min(total)) } else { (a, b) });
    let tol = 1e-9 * total.max(1.0);
    if !(s0.is_finite() && s1.is_finite() && s0 >= -tol && s1 <= total + tol && s1 - s0 > tol) {
        return Err(invalid("the range must run forward within the parent's stations"));
    }
    // The stretches in station order: nominal, entry, widening, exit, ...
    // Chained widenings share the transition between them (the application
    // stores one ramp per gap, Align-6D): when a widening's entry ramp ends
    // at the previous widening's exit ramp (`start + entry == cursor`), the
    // previous exit IS the transition and no entry is stored.
    let mut stretches = Vec::new();
    let mut slots: Vec<[usize; 4]> = Vec::new();
    let mut cursor = s0;
    for w in widenings {
        let finite = [w.start, w.end, w.entry, w.exit].iter().all(|v| v.is_finite());
        let full_start = w.start + w.entry;
        // Only a widening after another can share the previous exit, and
        // only when both ramps have length (a transition of length 0 is a
        // jump at one station, never shared).
        let previous_ramp = stretches.last().is_some_and(|st: &Stretch| st.to - st.from > tol);
        let shared = previous_ramp && w.entry > tol && (full_start - cursor).abs() <= tol;
        let apart = shared || w.start >= cursor - tol;
        if !finite || w.entry < 0.0 || w.exit < 0.0 || !apart || full_start >= w.end - tol || w.end + w.exit >= s1 - tol {
            return Err(invalid("widenings must lie apart, in station order, with their transitions inside the range"));
        }
        let mut s = [0usize; 4];
        if !shared {
            if w.start > cursor + tol {
                push_slot(&mut stretches, &mut s, 0, Stretch { from: cursor, to: w.start, offset, ramp: None, widening: false });
            } else {
                s[0] = stretches.len();
            }
            push_slot(&mut stretches, &mut s, 1, Stretch { from: w.start, to: full_start, offset, ramp: Some(w.offset), widening: false });
        } else {
            // The entry ramp is the previous exit's stretch, and it runs to
            // THIS widening's offset (the transition joins the two
            // regions' offsets, Align-6D: 24 to 42 over 450..550).
            s[0] = stretches.len();
            s[1] = stretches.len() - 1;
            if let Some(exit) = stretches.last_mut() {
                exit.ramp = Some(w.offset);
            }
        }
        push_slot(&mut stretches, &mut s, 2, Stretch { from: full_start, to: w.end, offset: w.offset, ramp: None, widening: true });
        push_slot(&mut stretches, &mut s, 3, Stretch { from: w.end, to: w.end + w.exit, offset: w.offset, ramp: Some(offset), widening: false });
        slots.push(s);
        cursor = w.end + w.exit;
    }
    stretches.push(Stretch { from: cursor, to: s1, offset, ramp: None, widening: false });

    let right = |u: Vector2| Vector2::new(u.y, -u.x);
    let at = |s: f64, off: f64| -> Option<Vector2> {
        let (p, u) = station_point(&spans, 0.0, s)?;
        Some(p + right(u) * off)
    };
    // The pieces in station order: (stretch, parent element (none for a
    // transition), kind, bulge, own length).
    type OffsetPiece = (usize, Option<i32>, AlignmentElementKind, Option<f64>, f64);
    let mut pieces: Vec<OffsetPiece> = Vec::new();
    for (si, st) in stretches.iter().enumerate() {
        if let Some(to_offset) = st.ramp {
            let (a, b) = (at(st.from, st.offset).ok_or_else(|| invalid("a transition cannot be placed"))?, at(st.to, to_offset).ok_or_else(|| invalid("a transition cannot be placed"))?);
            // A transition of length 0 is a jump at one station.
            if st.to - st.from <= tol {
                pieces.push((si, None, AlignmentElementKind::Points { points: vec![a, b] }, None, a.distance(&b)));
                continue;
            }
            // The ramp over the parent's elements: the application stores
            // the offset-interpolated points at the start, at every parent
            // element's midpoint (when the ramp crosses an arc) and end,
            // and at every parent boundary the ramp crosses (Align-6D: an
            // arc-to-line ramp keeps start, the arc's midpoint, the
            // boundary, its end; a line-to-arc ramp start, the boundary,
            // the arc's midpoint, its end).
            let along = |s: f64| st.offset + (to_offset - st.offset) * (s - st.from) / (st.to - st.from);
            let mut points = vec![a];
            for (e, from, ps) in &spans {
                let length = piece_length(&ps[0]);
                let lo = (st.from - from).max(0.0);
                let hi = (st.to - from).min(length);
                if hi - lo <= tol {
                    continue;
                }
                if matches!(e.kind, AlignmentElementKind::FreeArc { .. }) {
                    let mid = from + (lo + hi) / 2.0;
                    points.push(at(mid, along(mid)).ok_or_else(|| invalid("a transition cannot be placed"))?);
                }
                if from + length < st.to - tol {
                    points.push(at(from + length, along(from + length)).ok_or_else(|| invalid("a transition cannot be placed"))?);
                }
            }
            points.push(b);
            let length: f64 = points.windows(2).map(|w| w[0].distance(&w[1])).sum();
            pieces.push((si, None, AlignmentElementKind::Points { points }, None, length));
            continue;
        }
        for (e, from, ps) in &spans {
            let piece = &ps[0];
            let length = piece_length(piece);
            let (a, b) = ((st.from - from).max(0.0), (st.to - from).min(length));
            if b - a <= tol {
                continue;
            }
            let at = |s: f64| {
                let (p, u) = piece_point(piece, s);
                p + right(u) * st.offset
            };
            let k = piece.1;
            let (kind, bulge, own) = match e.kind {
                AlignmentElementKind::FreeArc { .. } => {
                    // The concentric arc: the radius grows on the side away
                    // from the center (left of the path when k > 0).
                    let radius = 1.0 / k.abs() + if k > 0.0 { st.offset } else { -st.offset };
                    if radius <= tol {
                        return Err(invalid("the offset passes an arc's center"));
                    }
                    let sweep = (b - a) * k;
                    (AlignmentElementKind::FixedArc { start: at(a), mid: at((a + b) / 2.0), end: at(b) }, Some((sweep / 4.0).tan()), radius * sweep.abs())
                }
                _ => (AlignmentElementKind::FixedLine { start: at(a), end: at(b) }, None, b - a),
            };
            pieces.push((si, Some(i32::from(e.id)), kind, bulge, own));
        }
    }
    // Ids as the application gives them: from 2n + 1 the parent elements in
    // the range (to the first piece each keeps at the nominal offset), then
    // per widening its pieces, the nominal pieces after it, its transitions.
    let base = 2 * written.elements.iter().map(|e| i32::from(e.id)).max().unwrap_or(0) + 1;
    let mut in_range: Vec<i32> = Vec::new();
    for p in &pieces {
        if let Some(e) = p.1 {
            if !in_range.contains(&e) {
                in_range.push(e);
            }
        }
    }
    let mut ids: Vec<Option<i32>> = vec![None; pieces.len()];
    for (i, p) in pieces.iter().enumerate() {
        let nominal = p.1.is_some() && !stretches[p.0].widening;
        if nominal && !pieces[..i].iter().any(|q| q.1 == p.1 && !stretches[q.0].widening) {
            ids[i] = Some(base + in_range.iter().position(|e| Some(*e) == p.1).unwrap_or(0) as i32);
        }
    }
    let mut next = base + in_range.len() as i32;
    // The nominal stretch that follows each widening's exit (its pieces
    // take the widening's ids).
    let after = |exit: usize| -> Option<usize> {
        stretches
            .iter()
            .enumerate()
            .position(|(i, st)| i > exit && st.ramp.is_none() && !st.widening)
    };
    for s in slots.iter() {
        for stretch in [Some(s[2]), after(s[3])].into_iter().flatten() {
            for (i, p) in pieces.iter().enumerate() {
                if p.0 == stretch && ids[i].is_none() {
                    ids[i] = Some(next);
                    next += 1;
                }
            }
        }
        for stretch in [s[1], s[3]] {
            if let Some((i, _)) = pieces
                .iter()
                .enumerate()
                .find(|(i, p)| p.0 == stretch && ids[*i].is_none())
            {
                ids[i] = Some(next);
                next += 1;
            }
        }
    }
    let ids: Vec<i32> = ids.into_iter().collect::<Option<_>>().ok_or_else(|| invalid("the range holds no element"))?;
    let count = pieces.len();
    let mut elements: Vec<AlignmentElement> = (0..count)
        .map(|i| AlignmentElement {
            id: ids[i] as i16,
            previous: if i == 0 { 0 } else { ids[i - 1] as i16 },
            next: if i + 1 == count { 0 } else { ids[i + 1] as i16 },
            kind: pieces[i].2.clone(),
        })
        .collect();
    let starts_of = |kind: &AlignmentElementKind| match kind {
        AlignmentElementKind::FixedLine { start, end } => (*start, *end),
        AlignmentElementKind::FixedArc { start, end, .. } => (*start, *end),
        AlignmentElementKind::Points { points } => (points[0], points[points.len() - 1]),
        #[expect(clippy::unreachable, reason = "the pieces built here are lines, arcs or point runs")]
        _ => unreachable!(),
    };
    let mut path: Vec<PathPoint> = pieces.iter().map(|p| (starts_of(&p.2).0, p.3)).collect();
    path.push((starts_of(&pieces.last().ok_or_else(|| invalid("the range holds no element"))?.2).1, None));
    // Own stations of the pieces' ends. An intersection's clipped offset
    // alignment starts at 0 (WC40), any other at its parent's station.
    let clipped = kept.1 && range.is_some();
    let mut own = vec![if clipped { 0.0 } else { s0 }];
    for p in &pieces {
        own.push(own[own.len() - 1] + p.4);
    }
    let regions: Vec<OffsetRegionRecord> = stretches
        .iter()
        .enumerate()
        .filter(|(_, st)| st.ramp.is_none())
        .filter_map(|(si, st)| {
            let held: Vec<usize> = (0..count).filter(|i| pieces[*i].0 == si).collect();
            let (first, last) = (*held.first()?, *held.last()?);
            Some(OffsetRegionRecord { offset: st.offset, parent: (st.from, st.to), own: (own[first], own[last + 1]), widening: st.widening, first: ids[first], last: ids[last] })
        })
        .collect();
    let transitions: Vec<(f64, i32)> = stretches
        .iter()
        .enumerate()
        .filter(|(_, st)| st.ramp.is_some())
        .map(|(si, st)| (st.to - st.from, ids[pieces.iter().position(|p| p.0 == si).unwrap_or(0)]))
        .collect();
    let mut map: Vec<(i32, Vec<i32>)> = in_range.iter().map(|e| (*e, (0..count).filter(|i| pieces[*i].1 == Some(*e)).map(|i| ids[i]).collect())).collect();
    map.sort();
    elements.sort_by_key(|e| e.id);
    let mut stations: Vec<f64> = Vec::new();
    for st in &stretches {
        for s in [st.from, st.to] {
            if stations.iter().all(|t| (t - s).abs() > tol) {
                stations.push(s);
            }
        }
    }
    stations.sort_by(f64::total_cmp);

    let layer = layer.unwrap_or("0");
    let layer_handle = doc.layers.get(layer).map(|l| l.handle).ok_or_else(|| invalid("layer does not exist"))?;
    let common = EntityCommon {
        handle: doc.allocate_handle(),
        owner_handle: doc.header.model_space_block_handle,
        layer: layer.into(),
        layer_handle: Some(layer_handle),
        ..EntityCommon::default()
    };
    let handle = common.handle;
    let id = |salt: u64| super::profile::new_identifier(handle.value() ^ salt);
    let anchors: Vec<(f64, [u8; 16])> = stations.iter().enumerate().map(|(i, s)| (*s, id(i as u64 + 16))).collect();
    let own_id = id(3);
    let extra = anchors
        .iter()
        .map(|(s, g)| anchor_at(&written.elements, 0.0, OFFSET_END_ANCHOR, *g, *s).ok_or_else(|| invalid("an anchor cannot be placed on the parent")))
        .collect::<Result<Vec<_>, _>>()?;
    // Its own anchor lies at the start of its first element; a clipped
    // intersection offset's anchor names the whole parent element's offset
    // (WC40: station 0 at the start of the uncut line, 200 remaining).
    let (mut first_start, mut first_end) = starts_of(&pieces[0].2);
    let mut remaining = pieces[0].4;
    if clipped {
        if let Some((e, _, ps)) = spans.iter().find(|(e, ..)| Some(i32::from(e.id)) == pieces[0].1) {
            let piece = &ps[0];
            let length = piece_length(piece);
            let at = |s: f64| {
                let (p, u) = piece_point(piece, s);
                p + right(u) * offset
            };
            (first_start, first_end) = (at(0.0), at(length));
            remaining = match e.kind {
                AlignmentElementKind::FreeArc { .. } => (1.0 / piece.1.abs() + if piece.1 > 0.0 { offset } else { -offset }) * (length * piece.1).abs(),
                _ => length,
            };
        }
    }
    let own_anchor = AlignmentAnchor {
        id: own_id,
        flag: true,
        kind: OWN_START_ANCHOR,
        value: 0.0,
        station: own[0],
        along: 0.0,
        remaining,
        element: ids[0],
        previous: 0,
        next: ids.get(1).copied().unwrap_or(0),
        element_start: first_start,
        element_end: first_end,
        point: first_start,
    };
    let record = OffsetRecord { parent: parent.value(), offset, range: (own[0], own[count]), regions, transitions, map, anchors, own: own_id, speed: kept.0, associative: kept.1 };
    let groups = written.groups.clone();
    rewrite_adding(doc, parent, written, &profiles, &profiles, None, &groups, &extra, &Timing::default())?;
    let style = match style {
        Some(s) => s,
        None => default_style(doc).ok_or_else(|| invalid("drawing has no alignment styles"))?,
    };
    if let Some(site) = site {
        let elevations = vec![0.0; path.len()];
        let (h, _) = super::site::join_site_as(doc, site, common, path, &elevations, super::site::MemberKind::Alignment, true, |doc, common, edge, container| {
            write_alignment(doc, common, name, &elements, style, container.value(), edge, None, &[], &[own_anchor], &[], &[], Some(&record))
        })?;
        return Ok(h);
    }
    let node = companion_node(doc).ok_or_else(|| invalid("drawing has no node for siteless alignments"))?;
    let used = read_node(doc, node).ok_or_else(|| invalid("feature style node cannot be read"))?;
    let tag = (FIRST_COMPANION_TAG..).find(|t| used.children.iter().all(|c| c.0 as u32 != *t)).unwrap_or(FIRST_COMPANION_TAG);
    let companion = doc.allocate_handle();
    let label = new_name(handle.value());
    write_companion(doc, companion, node, tag, handle, &path, &label, true)?;
    add_node_child(doc, node, tag as i32, companion, &label)?;
    write_alignment(doc, common, name, &elements, style, companion.value(), 1, None, &[], &[own_anchor], &[], &[], Some(&record))
}

/// The solved length of an alignment's elements.
pub(super) fn length_of(elements: &[AlignmentElement]) -> Option<f64> {
    Some(spans(elements)?.iter().map(|(e, _, p)| piece_lengths(e, p).iter().sum::<f64>()).sum())
}

/// Adds superelevation to `alignment`: one curve per curve element (a
/// free arc or spiral-curve-spiral, by id) with its critical stations
/// and their cross slopes, replacing the alignment's own. Each station is
/// stored from the curve's start (from its end in the ending attainment
/// region). The alignment must be one this crate writes.
pub fn add_superelevation(doc: &mut CadDocument, alignment: Handle, curves: &[SuperelevationCurve]) -> Result<(), DxfError> {
    let (written, profiles) = rewritable(doc, alignment, |h| super::profile::identifier(doc, h)).ok_or_else(|| invalid("the alignment is not one this crate writes"))?;
    if written.offset.is_some() {
        return Err(invalid("an offset alignment takes no superelevation"));
    }
    let spans = spans(&written.elements).ok_or_else(|| invalid("the alignment cannot be solved"))?;
    let mut data = Vec::new();
    for c in curves {
        let (e, from, pieces) = spans.iter().find(|(e, _, _)| e.id == c.element).ok_or_else(|| invalid("no element with that id"))?;
        if matches!(e.kind, AlignmentElementKind::FixedLine { .. }) || c.stations.is_empty() {
            return Err(invalid("a superelevation curve needs a curve element and critical stations"));
        }
        if c.stations.iter().any(|s| !s.station.is_finite() || s.slopes.iter().any(|v| !v.is_finite())) || c.stations.windows(2).any(|w| w[1].station < w[0].station) {
            return Err(invalid("critical stations need finite values in station order"));
        }
        let to = from + piece_lengths(e, pieces).iter().sum::<f64>();
        let stations = c.stations.iter().map(|s| CriticalStationData { kind: s.kind.code(), offset: s.station - if s.ending { to } else { *from }, ending: s.ending, slopes: s.slopes }).collect();
        data.push((*from, SuperelevationCurveData { element: c.element, stations }));
    }
    data.sort_by(|a, b| a.0.total_cmp(&b.0));
    if data.windows(2).any(|w| w[0].1.element == w[1].1.element) || data.is_empty() {
        return Err(invalid("one superelevation curve per curve element"));
    }
    let timing = Timing { superelevation: data.into_iter().map(|(_, c)| c).collect(), ..Timing::default() };
    let groups = written.groups.clone();
    rewrite_adding(doc, alignment, written, &profiles, &profiles, None, &groups, &[], &timing)
}

/// Anchor kinds of a station equation and of a design speed.
const EQUATION_ANCHOR: i32 = 3;
const SPEED_ANCHOR: i32 = 2;

/// Adds design speeds `(station, speed)` to `alignment`: each ties to an
/// anchor at its station. The alignment must be one this crate writes.
pub fn add_design_speeds(doc: &mut CadDocument, alignment: Handle, speeds: &[(f64, f64)]) -> Result<(), DxfError> {
    if speeds.iter().any(|(s, v)| !s.is_finite() || !(v.is_finite() && *v >= 0.0)) {
        return Err(invalid("design speeds need finite stations and speeds"));
    }
    add_timing(doc, alignment, speeds.iter().map(|(s, v)| (*s, Some(*v), None)).collect())
}

/// One design-speed row on an existing alignment (the application's
/// Design Speeds edit): a `(station, speed)` row joining the alignment's
/// table in station order, an anchor at its station, and every curve
/// element the speed governs (the elements ending at or after its
/// station, until a later row takes over) carries the speed in its
/// record head. The alignment must be one this crate writes — an
/// application-written record qualifies when the writer re-encodes it
/// bit for bit, which the update checks before it writes.
#[cfg_attr(not(test), expect(dead_code, reason = "not exported from `civil::create` yet; its tests call it"))]
pub fn add_alignment_design_speed_row(doc: &mut CadDocument, alignment: Handle, station: f64, speed: f64) -> Result<(), DxfError> {
    add_design_speeds(doc, alignment, &[(station, speed)])
}

/// One station equation on an existing alignment: `(raw station, station
/// ahead, increasing)`. It joins the alignment's table in station order
/// wherever the raw station falls — an equation inserted before later
/// ones recomputes the stations back they store (the application's own
/// behaviour, 2026-12-07) — with an anchor at its raw station. Refused
/// at an alignment's end or twice at one raw station. The alignment must
/// be one this crate writes.
#[cfg_attr(not(test), expect(dead_code, reason = "not exported from `civil::create` yet; its tests call it"))]
pub fn add_alignment_station_equation(doc: &mut CadDocument, alignment: Handle, raw: f64, ahead: f64, increasing: bool) -> Result<(), DxfError> {
    add_station_equations(doc, alignment, &[(raw, ahead, increasing)])
}

/// Adds station equations `(raw station, station ahead, increasing)` to
/// `alignment`, after the ones it has: each ties to an anchor at its raw
/// station and keeps the station back the equations before it give. Raw
/// stations count from the alignment's start station, as the application
/// stores them. The alignment must be one this crate writes.
pub fn add_station_equations(doc: &mut CadDocument, alignment: Handle, equations: &[(f64, f64, bool)]) -> Result<(), DxfError> {
    if equations.iter().any(|(r, a, _)| !r.is_finite() || !a.is_finite()) || equations.windows(2).any(|w| w[1].0 <= w[0].0) {
        return Err(invalid("station equations need finite stations in increasing order"));
    }
    add_timing(doc, alignment, equations.iter().map(|(r, a, i)| (*r, None, Some((*a, *i)))).collect())
}

/// What [`add_timing`] adds at a raw station: a design speed or a station
/// equation (ahead, increasing).
type TimingItem = (f64, Option<f64>, Option<(f64, bool)>);

/// Writes `alignment` again with design speeds (`Some` speed) or station
/// equations (`Some` (ahead, increasing)) at the given raw stations. The
/// equations join the alignment's table in station order wherever they
/// fall (the application inserts them out of order the same way,
/// 2026-12-07) and every equation's station back is recomputed over the
/// merged table.
fn add_timing(doc: &mut CadDocument, alignment: Handle, items: Vec<TimingItem>) -> Result<(), DxfError> {
    let (written, profiles) = rewritable(doc, alignment, |h| super::profile::identifier(doc, h)).ok_or_else(|| invalid("the alignment is not one this crate writes"))?;
    let seed = written.common.handle.value() ^ (written.anchors.len() as u64) << 20;
    let mut extra = Vec::new();
    // Raw stations count from the alignment's start station (#1452).
    let start = written.offset.as_ref().map_or(written.timing.start, |o| o.range.0);
    let mut timing = Timing { start: written.timing.start, ..Timing::default() };
    let mut equations: Vec<crate::classes::aec::civil::StationEquation> = written.timing.equations.iter().map(|e| crate::classes::aec::civil::StationEquation { raw: e.0, back: e.2, ahead: e.3, increasing: e.4 }).collect();
    // The alignment's station range: an equation at either end is refused
    // (the anchor's element placement and the display station it would
    // give the whole run are forms this crate does not write).
    let total = spans(&written.elements).ok_or_else(|| invalid("the alignment cannot be solved"))?.iter().map(|(e, _, p)| piece_lengths(e, p).iter().sum::<f64>()).sum::<f64>();
    for (i, (station, speed, equation)) in items.into_iter().enumerate() {
        let id = super::profile::new_identifier(seed ^ i as u64);
        let kind = if equation.is_some() { EQUATION_ANCHOR } else { SPEED_ANCHOR };
        extra.push(anchor_at(&written.elements, start, kind, id, station).ok_or_else(|| invalid("a station is not on the alignment"))?);
        match (speed, equation) {
            (Some(v), _) => timing.speeds.push((station, v, id)),
            (_, Some((ahead, increasing))) => {
                if station <= start || station >= start + total {
                    return Err(invalid("a station equation needs a raw station inside the alignment's stations, not at an end"));
                }
                if equations.iter().any(|e| e.raw == station) {
                    return Err(invalid("one station equation per raw station"));
                }
                equations.push(crate::classes::aec::civil::StationEquation { raw: station, back: station, ahead, increasing });
            }
            _ => {}
        }
    }
    // The merged table in station order, every station back recomputed
    // over the equations before it (the application recomputes the later
    // rows' backs when an equation joins before them, 2026-12-07).
    equations.sort_by(|a, b| a.raw.total_cmp(&b.raw));
    let backs: Vec<f64> = equations
        .iter()
        .enumerate()
        .map(|(i, e)| crate::classes::aec::civil::display_station(&equations[..i], e.raw))
        .collect();
    for (e, back) in equations.iter_mut().zip(backs) {
        e.back = back;
    }
    for e in &equations {
        timing.equations.push((e.raw, written.timing.equations.iter().find(|x| x.0 == e.raw).map(|x| x.1).unwrap_or_else(|| {
            extra.iter().find(|a| a.kind == EQUATION_ANCHOR && a.station == e.raw).map(|a| a.id).unwrap()
        }), e.back, e.ahead, e.increasing));
    }
    timing.speeds = [&written.timing.speeds[..], &timing.speeds[..]].concat();
    timing.speeds.sort_by(|a, b| a.0.total_cmp(&b.0));
    timing.superelevation = written.timing.superelevation.clone();
    let groups = written.groups.clone();
    rewrite_with_timing(doc, alignment, written, &profiles, &profiles, None, &groups, &extra, timing)
}

/// Anchor kind of a corridor region's end locked to the alignment's
/// geometry.
pub(super) const LOCK_ANCHOR: i32 = 582;

/// Writes `alignment` again with anchors of `kind` at the given stations,
/// by the given identifiers. The alignment must be one this crate writes.
pub(super) fn add_anchors(doc: &mut CadDocument, alignment: Handle, kind: i32, anchors: &[([u8; 16], f64)]) -> Result<(), DxfError> {
    let (written, profiles) = rewritable(doc, alignment, |h| super::profile::identifier(doc, h)).ok_or_else(|| invalid("the alignment is not one this crate writes"))?;
    let start = written.offset.as_ref().map_or(written.timing.start, |o| o.range.0);
    let extra = anchors
        .iter()
        .map(|(id, station)| anchor_at(&written.elements, start, kind, *id, *station).ok_or_else(|| invalid("a station is not on the alignment")))
        .collect::<Result<Vec<_>, _>>()?;
    let groups = written.groups.clone();
    rewrite_adding(doc, alignment, written, &profiles, &profiles, None, &groups, &extra, &Timing::default())
}

fn write_anchor(w: &mut DwgMergedWriter, a: &AlignmentAnchor) {
    w.write_bytes(&a.id);
    w.write_bit(a.flag);
    w.write_bit_long(a.kind);
    for v in [a.value, a.station, a.along, a.remaining] {
        w.write_bit_double(v);
    }
    for v in [a.element, a.previous, a.next] {
        w.write_bit_long(v);
    }
    for v in [a.element_start, a.element_end, a.point].into_iter().flat_map(|p| [p.x, p.y]) {
        w.write_raw_double(v);
    }
}

/// Adds anchors of `kind` at the given stations, by the given identifiers,
/// to the record of `alignment` after the ones it holds; every other bit
/// stays. Unlike [`add_anchors`] it takes any alignment whose elements and
/// anchors are read.
pub(super) fn insert_anchors(doc: &mut CadDocument, alignment: Handle, kind: i32, anchors: &[([u8; 16], f64)]) -> Result<(), DxfError> {
    let unread = || invalid("the alignment's anchors are not read");
    let Some(crate::entities::EntityType::Extended(x)) = doc.get_entity(alignment) else { return Err(invalid("alignment not found")) };
    let crate::entities::ExtendedEntityData::Civil(a) = &x.data else { return Err(invalid("alignment not found")) };
    let (elements, first) = a.alignment_elements().zip(a.alignment_start_station()).ok_or_else(unread)?;
    let held = a.alignment_anchors().ok_or_else(unread)?;
    let added = anchors
        .iter()
        .map(|(id, station)| anchor_at(&elements, first, kind, *id, *station).ok_or_else(|| invalid("a station is not on the alignment")))
        .collect::<Result<Vec<_>, _>>()?;
    let (data, start, end) = a.main_stream().ok_or_else(unread)?;
    let (at, n, from, after) = super::super::alignment::anchor_span(data, start, end).ok_or_else(unread)?;
    let count = i32::try_from(added.len()).ok().and_then(|k| n.checked_add(k)).ok_or_else(unread)?;
    let part = |from: usize, to: usize| -> Vec<bool> { (from..to).map(|i| data[i / 8] >> (7 - i % 8) & 1 == 1).collect() };
    let (head, held_bits, tail) = (part(start, at), part(from, after), part(after, end));
    // Each anchor holds two empty texts, after the names and before the
    // speeds' and the superelevation's: in the one run of empty texts that
    // is long enough.
    let mut strings = a.decode().strings;
    let mut runs = strings.iter().enumerate().skip(3).filter(|(_, s)| s.is_empty()).map(|(i, _)| i).fold(Vec::<(usize, usize)>::new(), |mut runs, i| {
        match runs.last_mut() {
            Some((_, end)) if *end == i => *end += 1,
            _ => runs.push((i, i + 1)),
        }
        runs
    });
    runs.retain(|(from, to)| to - from >= (2 * held.len()).max(1));
    let [(_, place)] = runs[..] else { return Err(unread()) };
    strings.splice(place..place, std::iter::repeat_n(String::new(), 2 * added.len()));
    let refs = a.typed_handles().into_iter().map(|(h, kind)| super::corridor_record::reference(h, kind)).collect::<Option<Vec<_>>>().ok_or_else(unread)?;
    let common = x.common.clone();
    put_entity(
        doc,
        "AECC_ALIGNMENT",
        common,
        |w| {
            head.iter().for_each(|b| w.write_bit(*b));
            w.write_bit_long(count);
            held_bits.iter().for_each(|b| w.write_bit(*b));
            added.iter().for_each(|a| write_anchor(w, a));
            tail.iter().for_each(|b| w.write_bit(*b));
        },
        Body { refs, strings },
    )?;
    Ok(())
}

/// A profile of an alignment: its record and its identifier.
pub(super) struct ProfileRef {
    pub handle: u64,
    pub id: [u8; 16],
}

/// What the alignment writer needs to write an alignment again: its
/// common data, name, elements, style, companion and class keys (their
/// count byte and keys, as stored).
pub(super) struct Written {
    pub common: EntityCommon,
    pub name: String,
    pub elements: Vec<AlignmentElement>,
    pub style: u64,
    pub feature: u64,
    pub keys: String,
    /// Its keys with the superelevation type key (added when missing).
    pub keys_superelevation: String,
    pub edge: i32,
    /// Its station anchors as stored.
    pub anchors: Vec<AlignmentAnchor>,
    /// Its type, station equations and design speeds.
    pub kind: AlignmentKind,
    pub timing: Timing,
    /// The profile views of the alignment, oldest first.
    pub views: Vec<u64>,
    /// Its sample line groups, oldest first.
    pub groups: Vec<u64>,
    /// An offset alignment's offset block.
    pub offset: Option<OffsetRecord>,
}

/// An alignment this crate can write again: its elements are the ones the
/// writer writes, its references are the writer's six, profiles and
/// profile views, and
/// writing it from what is read gives back its record bit for bit (so
/// nothing the application stores is lost). Returns it with its profiles.
pub(super) fn rewritable(doc: &CadDocument, alignment: Handle, profile_id: impl Fn(u64) -> Option<[u8; 16]>) -> Option<(Written, Vec<ProfileRef>)> {
    let Some(crate::entities::EntityType::Extended(x)) = doc.get_entity(alignment) else { return None };
    let crate::entities::ExtendedEntityData::Civil(a) = &x.data else { return None };
    (a.dxf_name == "AECC_ALIGNMENT").then_some(())?;
    let elements = a.alignment_elements()?;
    let offset = match a.alignment_offset_parameters() {
        Some(o) => Some(offset_record(a, o)?),
        None => None,
    };
    let fits = |e: &AlignmentElement| match e.kind {
        AlignmentElementKind::FixedLine { .. } | AlignmentElementKind::FreeArc { .. } | AlignmentElementKind::FreeSpiralCurveSpiral { .. } => true,
        // The application's records also carry these forms on centerlines
        // (the 2026-12-07 sub-row capture: a fixed-arc centerline the
        // writer re-encodes bit for bit); whatever else such a record
        // holds, the rewrite's own byte check refuses what the writer
        // cannot reproduce.
        AlignmentElementKind::FixedArc { .. } | AlignmentElementKind::Points { .. } | AlignmentElementKind::BestFitArc { .. } | AlignmentElementKind::ThreeCenteredArc { .. } | AlignmentElementKind::FloatingSpiralSpiralCurve { .. } | AlignmentElementKind::SpiralIn { .. } | AlignmentElementKind::SpiralOut { .. } => true,
        _ => false,
    };
    elements.iter().all(fits).then_some(())?;
    let refs = a.typed_handles();
    let parent_refs = usize::from(offset.is_some());
    (refs.len() >= 6 + parent_refs).then_some(())?;
    let is = |h: u64, dxf: &str| matches!(doc.get_entity(Handle::new(h)), Some(crate::entities::EntityType::Extended(x)) if matches!(&x.data, crate::entities::ExtendedEntityData::Civil(v) if v.dxf_name == dxf));
    let superelevation = a.alignment_superelevation()?;
    (offset.is_none() || superelevation.is_empty()).then_some(())?;
    let tail_end = refs.len().checked_sub(parent_refs + superelevation_refs(&superelevation, 0).len())?.max(6);
    let tail: Vec<u64> = refs[6..tail_end].iter().map(|(h, _)| *h).collect();
    let views_at = tail.iter().position(|h| is(*h, "AECC_PROFILE_VIEW") || is(*h, "AECC_SAMPLE_LINE_GROUP")).unwrap_or(tail.len());
    let groups_at = tail.iter().position(|h| is(*h, "AECC_SAMPLE_LINE_GROUP")).unwrap_or(tail.len()).max(views_at);
    let profiles = tail[..views_at].iter().map(|h| Some(ProfileRef { handle: *h, id: profile_id(*h)? })).collect::<Option<Vec<_>>>()?;
    let views = tail[views_at..groups_at].to_vec();
    let groups = tail[groups_at..].to_vec();
    (views.iter().all(|h| is(*h, "AECC_PROFILE_VIEW")) && groups.iter().all(|h| is(*h, "AECC_SAMPLE_LINE_GROUP"))).then_some(())?;
    let d = a.decode();
    let name = d.strings.get(3)?.clone();
    let (data, start, end) = a.main_stream()?;
    let mut b = super::super::bits::Bits::new(data, start, end);
    for _ in 0..6 {
        b.bit_long()?;
    }
    b.skip(6)?;
    let from = b.pos;
    let mut has_superelevation_key = false;
    for _ in 0..b.bits_value(8)? {
        has_superelevation_key |= crate::classes::aec::civil::alignment::read_key(&mut b)?.0 == KEY_SUPERELEVATION as u32;
    }
    let keys: String = (from..b.pos).map(|i| if data[i / 8] >> (7 - i % 8) & 1 == 1 { '1' } else { '0' }).collect();
    let keys_superelevation = if has_superelevation_key {
        keys.clone()
    } else {
        let (count, rest) = keys.split_at_checked(8)?;
        let count = u8::from_str_radix(count, 2).ok()?.checked_add(1)?;
        format!("{count:08b}{rest}{}{}", bl_bits(KEY_SUPERELEVATION), bl_bits(2))
    };
    b.skip(10 + 115 + 8)?;
    let high = b.bits_value(8)?;
    let edge = (i32::from(high & 0x3F) << 2) | i32::from(b.bits_value(2)?);
    let anchors = a.alignment_anchors()?;
    let kind = match a.alignment_type()? {
        crate::classes::aec::civil::AlignmentType::Centerline => AlignmentKind::Centerline,
        crate::classes::aec::civil::AlignmentType::Miscellaneous => AlignmentKind::Utility,
        crate::classes::aec::civil::AlignmentType::Rail => AlignmentKind::Rail { gauge: a.alignment_track_gauge()? },
        // The writer writes an offset alignment's block in place of a type.
        crate::classes::aec::civil::AlignmentType::Offset if offset.is_some() => AlignmentKind::Centerline,
        _ => return None,
    };
    let (equations, speeds) = a.alignment_timing_with_ids()?;
    let timing = Timing {
        start: a.alignment_start_station()?,
        equations: equations.iter().map(|(e, id)| (e.raw, *id, e.back, e.ahead, e.increasing)).collect(),
        // An offset alignment's own speed is written from its block.
        speeds: speeds.iter().filter(|(_, id)| offset.as_ref().is_none_or(|o| *id != o.own)).map(|(s, id)| (s.station, s.speed, *id)).collect(),
        superelevation,
        connected: None,
    };
    let w = Written { common: x.common.clone(), name, elements, style: refs[4].0, feature: refs[1].0, keys, keys_superelevation, edge, anchors, kind, timing, views, groups, offset };
    Some((w, profiles))
}

/// An offset alignment's block as the writer takes it (linear transitions
/// only; the own anchor is the alignment's start anchor).
fn offset_record(a: &crate::classes::ToolsetEntity, o: crate::classes::aec::civil::OffsetParameters) -> Option<OffsetRecord> {
    o.transitions.iter().all(|t| t.kind == 1 && t.radii.is_empty()).then_some(())?;
    let own = a.alignment_anchors()?.into_iter().find(|x| x.kind == OWN_START_ANCHOR)?.id;
    let speed = a.alignment_timing_with_ids()?.1.iter().find(|(_, id)| *id == own).map_or(0.0, |(s, _)| s.speed);
    let (data, start_bit, end_bit) = a.main_stream()?;
    let mut b = super::super::bits::Bits::new(data, start_bit, end_bit);
    for _ in 0..5 {
        b.bit_long()?;
    }
    let associative = b.bit_long()? == 0x1002_5F04;
    let start = a.alignment_start_station()?;
    let end = o.regions.iter().map(|r| r.end).fold(start, f64::max);
    Some(OffsetRecord {
        parent: a.alignment_offset_parent()?,
        offset: o.offset,
        range: (start, end),
        regions: o.regions.iter().map(|r| OffsetRegionRecord { offset: r.offset, parent: (r.parent_start, r.parent_end), own: (r.start, r.end), widening: r.kind == 1, first: r.first_element, last: r.last_element }).collect(),
        transitions: o.transitions.iter().map(|t| (t.length, t.element)).collect(),
        map: o.element_map,
        anchors: o.anchors,
        own,
        speed,
        associative,
    })
}

/// How a stretch of an offset alignment follows its parent: the parent's
/// stations, its own, its offset at both ends, whether it is at the
/// nominal offset and whether it is a widening's transition.
#[derive(Clone, Copy, Debug)]
pub(super) struct StationRow {
    pub parent: (f64, f64),
    pub own: (f64, f64),
    pub offset: (f64, f64),
    pub nominal: bool,
    pub transition: bool,
}

/// The rows of an offset alignment's stations along its parent: one per
/// parent element and region, and one per transition between regions that
/// runs along the parent (a transition of length 0 follows no parent
/// stations, OW01), in parent station order; and the parent.
pub(super) fn offset_station_map(doc: &CadDocument, alignment: Handle) -> Option<(u64, Vec<StationRow>)> {
    let arch = |h: Handle| match doc.get_entity(h)? {
        crate::entities::EntityType::Extended(x) => match &x.data {
            crate::entities::ExtendedEntityData::Civil(a) if a.dxf_name == "AECC_ALIGNMENT" => Some(a),
            _ => None,
        },
        _ => None,
    };
    let a = arch(alignment)?;
    let o = a.alignment_offset_parameters()?;
    (!o.regions.is_empty()).then_some(())?;
    let parent = a.alignment_offset_parent()?;
    let (parent_elements, own_elements) = (arch(Handle::new(parent))?.alignment_elements()?, a.alignment_elements()?);
    let (parent_spans, own_spans) = (spans(&parent_elements)?, spans(&own_elements)?);
    let length = |pieces: &[Piece]| pieces.iter().map(piece_length).sum::<f64>();
    let start = a.alignment_start_station()?;
    let several = o.regions.len() > 1;
    let mut out = Vec::new();
    for region in &o.regions {
        let tol = 1e-9 * region.end.abs().max(1.0);
        for (pid, ids) in &o.element_map {
            let (_, from, pieces) = parent_spans.iter().find(|(e, ..)| i32::from(e.id) == *pid)?;
            let (s0, s1) = (from.max(region.parent_start), (from + length(pieces)).min(region.parent_end));
            if s1 <= s0 + tol {
                continue;
            }
            let own: Vec<(f64, f64)> = ids
                .iter()
                .map(|id| own_spans.iter().find(|(e, ..)| i32::from(e.id) == *id).map(|(_, f, p)| (start + f, start + f + length(p))))
                .collect::<Option<Vec<_>>>()?
                .into_iter()
                // With widenings each region keeps the elements on its own
                // stations.
                .filter(|(a, b)| !several || (*b > region.start + tol && *a < region.end - tol))
                .collect();
            let (first, last) = (own.first()?, own.last()?);
            out.push(StationRow { parent: (s0, s1), own: (first.0, last.1), offset: (region.offset, region.offset), nominal: region.kind != 1, transition: false });
        }
    }
    for w in o.regions.windows(2) {
        if w[1].parent_start > w[0].parent_end + 1e-9 * w[0].parent_end.abs().max(1.0) {
            out.push(StationRow { parent: (w[0].parent_end, w[1].parent_start), own: (w[0].end, w[1].start), offset: (w[0].offset, w[1].offset), nominal: false, transition: true });
        }
    }
    out.sort_by(|a, b| a.parent.0.total_cmp(&b.parent.0));
    Some((parent, out))
}

/// Writes an alignment again with `profiles` and the profile views
/// `w.views`, after checking that writing it with the profiles and views
/// it has reproduces its record.
pub(super) fn rewrite(doc: &mut CadDocument, alignment: Handle, w: Written, before: &[ProfileRef], profiles: &[ProfileRef]) -> Result<(), DxfError> {
    rewrite_with_views(doc, alignment, w, before, profiles, None)
}

/// [`rewrite`], with `views` in place of the views it has when given.
pub(super) fn rewrite_with_views(doc: &mut CadDocument, alignment: Handle, w: Written, before: &[ProfileRef], profiles: &[ProfileRef], views: Option<&[u64]>) -> Result<(), DxfError> {
    let groups = w.groups.clone();
    rewrite_with(doc, alignment, w, before, profiles, views, &groups)
}

/// [`rewrite_with_views`], with the sample line groups `groups`.
pub(super) fn rewrite_with(doc: &mut CadDocument, alignment: Handle, w: Written, before: &[ProfileRef], profiles: &[ProfileRef], views: Option<&[u64]>, groups: &[u64]) -> Result<(), DxfError> {
    rewrite_adding(doc, alignment, w, before, profiles, views, groups, &[], &Timing::default())
}

/// [`rewrite_with`], adding the anchors `extra`.
#[expect(clippy::too_many_arguments, reason = "one argument per field of the record it writes")]
fn rewrite_adding(doc: &mut CadDocument, alignment: Handle, w: Written, before: &[ProfileRef], profiles: &[ProfileRef], views: Option<&[u64]>, groups: &[u64], extra: &[AlignmentAnchor], extra_timing: &Timing) -> Result<(), DxfError> {
    let mut timing = w.timing.clone();
    timing.equations.extend_from_slice(&extra_timing.equations);
    timing.speeds.extend_from_slice(&extra_timing.speeds);
    if !extra_timing.superelevation.is_empty() {
        timing.superelevation = extra_timing.superelevation.clone();
    }
    rewrite_with_timing(doc, alignment, w, before, profiles, views, groups, extra, timing)
}

/// [`rewrite_adding`] with the alignment's full new timing (the update
/// writers merge the tables themselves: an equation inserted before
/// later ones changes the stations back they store).
#[expect(clippy::too_many_arguments, reason = "one argument per part of the alignment record it rewrites, like `rewrite_adding`")]
fn rewrite_with_timing(doc: &mut CadDocument, alignment: Handle, w: Written, before: &[ProfileRef], profiles: &[ProfileRef], views: Option<&[u64]>, groups: &[u64], extra: &[AlignmentAnchor], timing: Timing) -> Result<(), DxfError> {
    let bits_of = |doc: &CadDocument| -> Option<Vec<u8>> {
        match doc.get_entity(alignment)? {
            crate::entities::EntityType::Extended(x) => match &x.data {
                crate::entities::ExtendedEntityData::Civil(a) => {
                    let (data, start, end) = a.main_stream()?;
                    Some((start..end).map(|i| data[i / 8] >> (7 - i % 8) & 1).collect())
                }
                _ => None,
            },
            _ => None,
        }
    };
    let original = doc.get_entity(alignment).cloned().ok_or_else(|| invalid("alignment not found"))?;
    let old = bits_of(doc);
    let handles = |list: &[ProfileRef]| list.iter().map(|p| p.handle).collect::<Vec<_>>();
    write_alignment_of(doc, w.common.clone(), &w.name, &w.elements, w.style, w.feature, w.edge, Some(&w.keys), &handles(before), &w.anchors, &w.views, &w.groups, w.offset.as_ref(), w.kind, &w.timing)?;
    if bits_of(doc) != old {
        *doc.get_entity_mut(alignment).ok_or_else(|| invalid("alignment not found"))? = original;
        return Err(invalid("the alignment holds data this crate does not write"));
    }
    // A new profile ties to the alignment's start by its identifier (a
    // profile sampled from a surface has none: a zero identifier).
    let mut anchors = w.anchors.clone();
    anchors.extend_from_slice(extra);
    let start = w.offset.as_ref().map_or(w.timing.start, |o| o.range.0);
    for p in profiles.iter().filter(|p| p.id != [0; 16] && w.anchors.iter().all(|a| a.id != p.id)) {
        anchors.push(anchor_at(&w.elements, start, PROFILE_ANCHOR, p.id, start).ok_or_else(|| invalid("the alignment's start cannot be placed"))?);
    }
    anchors.sort_by_key(|a| a.id);
    // New superelevation curves replace the alignment's; the keys carry
    // the superelevation type key when the record gains its block.
    let keys = if timing.superelevation.is_empty() { &w.keys } else { &w.keys_superelevation };
    write_alignment_of(doc, w.common.clone(), &w.name, &w.elements, w.style, w.feature, w.edge, Some(keys), &handles(profiles), &anchors, views.unwrap_or(&w.views), groups, w.offset.as_ref(), w.kind, &timing)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::io::dwg::{DwgReader, DwgWriter};
    use crate::types::DxfVersion;
    use crate::classes::aec::civil::SpiralShape;

    /// A drawing with stand-in nodes (only the keys and references the
    /// alignment writer looks up): a style tree whose alignment styles
    /// list one style, and the node of siteless alignments with its
    /// default feature style.
    pub(super) fn drawing() -> CadDocument {
        let mut doc = CadDocument::new();
        doc.version = DxfVersion::AC1032;
        let root = ensure_civil(&mut doc).unwrap();
        let [tree, head, style, siteless, feature] = [(); 5].map(|_| doc.allocate_handle());
        let node = |doc: &mut CadDocument, handle: Handle, owner: Handle, dxf: &str, key: i32, children: &[(i32, Handle)]| {
            let refs = children.iter().map(|c| soft_owner(c.1.value())).collect();
            put_object(doc, dxf, handle, owner, Vec::new(), |w| {
                w.write_bit_long(key);
                w.write_bit_long(children.len() as i32);
                for c in children {
                    w.write_bit_long(c.0);
                }
                w.write_bit_long(0);
                bits(w, "010");
            }, Body { refs, strings: vec![String::new()] })
            .unwrap();
        };
        node(&mut doc, tree, root, "AECC_TREE_NODE", 31, &[(KEY_ALIGNMENT_STYLES, head)]);
        node(&mut doc, head, tree, "AECC_TREE_NODE", KEY_ALIGNMENT_STYLES, &[(30, style)]);
        node(&mut doc, style, head, "AECC_TREE_NODE", 30, &[]);
        node(&mut doc, siteless, root, "AECC_TREE_NODE", KEY_SITELESS, &[(KEY_DEFAULT_FEATURE, feature)]);
        node(&mut doc, feature, siteless, "AECC_FEATURE_STYLE", KEY_DEFAULT_FEATURE, &[]);
        set_root_entry(&mut doc, 31, tree).unwrap();
        set_root_entry(&mut doc, KEY_SITELESS, siteless).unwrap();
        doc
    }

    #[test]
    fn alignments_round_trip() {
        let mut doc = drawing();
        let v = [Vector2::new(0.0, 0.0), Vector2::new(100.0, 0.0), Vector2::new(200.0, 50.0)];
        add_alignment(&mut doc, "AL1", &v[..1], None).unwrap_err();
        let first = add_alignment(&mut doc, "AL1", &v, None).unwrap();
        let second = add_alignment(&mut doc, "AL2", &v[1..], None).unwrap();
        let path = std::env::temp_dir().join(format!("civil-alignment-{}.dwg", std::process::id()));
        DwgWriter::write_to_file(&path, &doc).unwrap();
        let back = DwgReader::from_file(&path).unwrap().read().unwrap();
        std::fs::remove_file(&path).unwrap();
        let read = |h: Handle| match back.get_entity(h) {
            Some(crate::entities::EntityType::Extended(x)) => match &x.data {
                crate::entities::ExtendedEntityData::Civil(a) => (a.alignment_name(), a.alignment_start_station(), a.alignment_polylines()),
                _ => panic!(),
            },
            _ => panic!(),
        };
        assert_eq!(read(first), (Some("AL1".into()), Some(0.0), vec![v.to_vec()]));
        assert_eq!(read(second).2, vec![v[1..].to_vec()]);
        let feature = companion_node(&back).unwrap();
        assert_eq!(read_node(&back, feature).unwrap().children.len(), 2);
    }

    #[test]
    fn a_new_drawing_gets_its_alignment_style_and_siteless_node() {
        let mut doc = CadDocument::new();
        doc.version = DxfVersion::AC1032;
        let v = [Vector2::new(0.0, 0.0), Vector2::new(100.0, 0.0)];
        let h = add_alignment(&mut doc, "AL1", &v, None).unwrap();
        let path = std::env::temp_dir().join(format!("civil-alignment-new-{}.dwg", std::process::id()));
        DwgWriter::write_to_file(&path, &doc).unwrap();
        let back = DwgReader::from_file(&path).unwrap().read().unwrap();
        std::fs::remove_file(&path).unwrap();
        for key in [31, 5, 45, KEY_SITELESS] {
            assert!(root_node(&back, key).is_some(), "root key {key}");
        }
        let style = default_style(&back).unwrap();
        assert_eq!(object(&back, Handle::new(style)).unwrap().dxf_name, "AECC_ALIGNMENT_STYLE");
        assert_eq!(read_node(&back, companion_node(&back).unwrap()).unwrap().children.len(), 1);
        match back.get_entity(h) {
            Some(crate::entities::EntityType::Extended(x)) => match &x.data {
                crate::entities::ExtendedEntityData::Civil(a) => assert_eq!(a.alignment_polylines(), vec![v.to_vec()]),
                _ => panic!(),
            },
            _ => panic!(),
        }
    }

    #[test]
    fn curves_round_trip() {
        use crate::classes::aec::civil::{AlignmentElementKind, AlignmentPiece};
        let mut doc = drawing();
        let v = [Vector2::new(0.0, 0.0), Vector2::new(100.0, 0.0), Vector2::new(200.0, -50.0), Vector2::new(300.0, -50.0), Vector2::new(350.0, 50.0)];
        let (arc, none) = (VertexCurve::Arc, VertexCurve::None);
        let scs = VertexCurve::SpiralCurveSpiral { spiral_in: 20.0, radius: 50.0, spiral_out: 20.0 };
        add_alignment_with_curves(&mut doc, "X", &v, &[arc(50.0)], None).unwrap_err();
        add_alignment_with_curves(&mut doc, "X", &v, &[arc(5000.0), none, none], None).unwrap_err();
        add_alignment_with_curves(&mut doc, "X", &v, &[arc(-5.0), none, none], None).unwrap_err();
        add_alignment_with_curves(&mut doc, "X", &[v[0], v[1], Vector2::new(200.0, 0.0)], &[arc(10.0)], None).unwrap_err();
        let h = add_alignment_with_curves(&mut doc, "AL1", &v, &[arc(50.0), none, arc(40.0)], None).unwrap();
        let s = add_alignment_with_curves(&mut doc, "AL2", &v[..3], &[scs], None).unwrap();
        let path = std::env::temp_dir().join(format!("civil-alignment-curves-{}.dwg", std::process::id()));
        DwgWriter::write_to_file(&path, &doc).unwrap();
        let back = DwgReader::from_file(&path).unwrap().read().unwrap();
        std::fs::remove_file(&path).unwrap();
        let a = match back.get_entity(h) {
            Some(crate::entities::EntityType::Extended(x)) => match &x.data {
                crate::entities::ExtendedEntityData::Civil(a) => a.clone(),
                _ => panic!(),
            },
            _ => panic!(),
        };
        let elements = a.alignment_elements().unwrap();
        let links: Vec<(i16, i16, i16)> = elements.iter().map(|e| (e.id, e.previous, e.next)).collect();
        assert_eq!(links, vec![(1, 0, 5), (2, 5, 3), (3, 2, 6), (4, 6, 0), (5, 1, 2), (6, 3, 4)]);
        assert_eq!(elements[4].kind, AlignmentElementKind::FreeArc { radius: 50.0 });
        assert_eq!(elements[0].kind, AlignmentElementKind::FixedLine { start: v[0], end: v[1] });
        let pieces = a.alignment_pieces();
        let kinds: Vec<AlignmentPiece> = pieces.iter().map(|p| p.0).collect();
        assert_eq!(kinds, vec![AlignmentPiece::Line, AlignmentPiece::Curve, AlignmentPiece::Line, AlignmentPiece::Line, AlignmentPiece::Curve, AlignmentPiece::Line]);
        // The first arc starts at its tangent point, R tan(delta / 2) before
        // the vertex.
        let t = 50.0 * (0.5f64.atan() / 2.0).tan();
        assert!((pieces[1].1[0].x - (100.0 - t)).abs() < 1e-9);
        // The companion holds the solved path: the ends, the tangent points
        // and the uncurved vertex.
        let c = read_node(&back, companion_node(&back).unwrap()).unwrap().children[0].1;
        assert_eq!(object(&back, Handle::new(c)).unwrap().decode().handles[0], h.value());

        // The spiral-curve-spiral round trips as one element between the
        // lines and solves to spiral, curve, spiral.
        let a = match back.get_entity(s) {
            Some(crate::entities::EntityType::Extended(x)) => match &x.data {
                crate::entities::ExtendedEntityData::Civil(a) => a.clone(),
                _ => panic!(),
            },
            _ => panic!(),
        };
        let elements = a.alignment_elements().unwrap();
        assert_eq!(elements[2].kind, AlignmentElementKind::FreeSpiralCurveSpiral { spiral_in: 20.0, radius: 50.0, spiral_out: 20.0, shape: SpiralShape::Clothoid });
        let kinds: Vec<AlignmentPiece> = a.alignment_pieces().iter().map(|p| p.0).collect();
        assert_eq!(kinds, vec![AlignmentPiece::Line, AlignmentPiece::Spiral, AlignmentPiece::Curve, AlignmentPiece::Spiral, AlignmentPiece::Line]);
    }

    #[test]
    fn offset_alignments_follow_their_parent() {
        let mut doc = drawing();
        let v = [Vector2::new(0.0, 0.0), Vector2::new(100.0, 0.0), Vector2::new(200.0, 50.0)];
        let parent = add_alignment_with_curves(&mut doc, "AL1", &v, &[VertexCurve::Arc(169.4427190999918)], None).unwrap();
        add_offset_alignment(&mut doc, parent, "X", 0.0, None, None).unwrap_err();
        add_offset_alignment(&mut doc, parent, "X", 10.0, Some((50.0, 400.0)), None).unwrap_err();
        add_offset_alignment(&mut doc, parent, "X", -200.0, None, None).unwrap_err();
        let off = add_offset_alignment(&mut doc, parent, "OFF1", 10.0, Some((30.0, 150.0)), None).unwrap();
        let path = std::env::temp_dir().join(format!("civil-alignment-offset-{}.dwg", std::process::id()));
        DwgWriter::write_to_file(&path, &doc).unwrap();
        let back = DwgReader::from_file(&path).unwrap().read().unwrap();
        std::fs::remove_file(&path).unwrap();
        let arch = |h: Handle| match back.get_entity(h) {
            Some(crate::entities::EntityType::Extended(x)) => match &x.data {
                crate::entities::ExtendedEntityData::Civil(a) => a.clone(),
                _ => panic!(),
            },
            _ => panic!(),
        };
        let (a, o) = (arch(parent), arch(off));
        assert_eq!(o.alignment_type(), Some(crate::classes::aec::civil::AlignmentType::Offset));
        let p = o.alignment_offset_parameters().unwrap();
        assert_eq!((p.offset, p.left, p.regions[0].parent_start, p.regions[0].parent_end), (10.0, false, 30.0, 150.0));
        assert_eq!((p.regions[0].first_element, p.regions[0].last_element), (7, 9));
        assert_eq!(p.element_map, vec![(1, vec![7]), (2, vec![9]), (3, vec![8])]);
        // The parent holds an anchor at each end of the range, by the
        // identifiers the offset alignment keeps.
        let anchors = a.alignment_anchors().unwrap();
        assert_eq!(anchors.len(), 2);
        for (station, id) in &p.anchors {
            let at = anchors.iter().find(|x| x.id == *id).unwrap();
            assert_eq!((at.kind, at.station), (6, *station));
        }
        let start = anchors.iter().find(|x| x.station == 30.0).unwrap();
        assert_eq!((start.element, start.previous, start.next, start.along), (1, 0, 3, 30.0));
        let own = o.alignment_anchors().unwrap();
        assert_eq!((own.len(), own[0].kind, own[0].element), (1, 2, 7));
        match o.alignment_elements().unwrap()[0].kind {
            AlignmentElementKind::FixedLine { start, .. } => assert!(start.distance(&Vector2::new(30.0, -10.0)) < 1e-9),
            _ => panic!(),
        }
        assert_eq!(o.alignment_start_station(), Some(30.0));
    }

    #[test]
    fn offset_alignments_keep_their_widenings() {
        let mut doc = drawing();
        let v = [Vector2::new(0.0, 0.0), Vector2::new(100.0, 0.0), Vector2::new(200.0, 50.0)];
        let parent = add_alignment_with_curves(&mut doc, "AL1", &v, &[VertexCurve::Arc(169.4427190999918)], None).unwrap();
        let w = |start: f64, end: f64, entry: f64, exit: f64| Widening { start, end, offset: 15.0, entry, exit };
        // A transition may cross the parent's arc, and one of length 0 is a
        // jump; widenings keep the offset's side.
        add_offset_alignment_with_widenings(&mut doc, parent, "X0", 10.0, None, &[w(50.0, 90.0, 20.0, 0.0)], None).unwrap();
        add_offset_alignment_with_widenings(&mut doc, parent, "X", -10.0, None, &[w(20.0, 50.0, 0.0, 0.0)], None).unwrap_err();
        let off = add_offset_alignment_with_widenings(&mut doc, parent, "OFF1", 10.0, None, &[w(20.0, 50.0, 10.0, 10.0)], None).unwrap();
        let path = std::env::temp_dir().join(format!("civil-alignment-widening-{}.dwg", std::process::id()));
        DwgWriter::write_to_file(&path, &doc).unwrap();
        let back = DwgReader::from_file(&path).unwrap().read().unwrap();
        std::fs::remove_file(&path).unwrap();
        let o = match back.get_entity(off) {
            Some(crate::entities::EntityType::Extended(x)) => match &x.data {
                crate::entities::ExtendedEntityData::Civil(a) => a.clone(),
                _ => panic!(),
            },
            _ => panic!(),
        };
        let p = o.alignment_offset_parameters().unwrap();
        let regions: Vec<(f64, f64, f64, i32)> = p.regions.iter().map(|r| (r.offset, r.parent_start, r.parent_end, r.kind)).collect();
        assert_eq!(regions[..2], [(10.0, 0.0, 20.0, 2), (15.0, 30.0, 50.0, 1)]);
        assert_eq!((regions[2].1, regions[2].3), (60.0, 2));
        let transitions: Vec<(i32, f64, i32)> = p.transitions.iter().map(|t| (t.kind, t.length, t.element)).collect();
        assert_eq!(transitions, vec![(1, 10.0, 11), (1, 10.0, 12)]);
        assert_eq!(p.element_map[0], (1, vec![7, 10]));
        assert_eq!(p.anchors.iter().map(|a| a.0).collect::<Vec<_>>()[..5], [0.0, 20.0, 30.0, 50.0, 60.0]);
        let ramp = o.alignment_elements().unwrap().into_iter().find(|e| e.id == 11).unwrap();
        match ramp.kind {
            AlignmentElementKind::Points { points } => {
                assert!(points[0].distance(&Vector2::new(20.0, -10.0)) < 1e-9 && points[1].distance(&Vector2::new(30.0, -15.0)) < 1e-9);
            }
            _ => panic!(),
        }
    }

    #[test]
    fn utility_and_rail_alignments_keep_their_type() {
        use crate::classes::aec::civil::AlignmentType;
        let mut doc = drawing();
        let v = [Vector2::new(0.0, 0.0), Vector2::new(100.0, 0.0)];
        add_alignment_of_kind(&mut doc, "X", &v, &[], AlignmentKind::Rail { gauge: 0.0 }, None).unwrap_err();
        let u = add_alignment_of_kind(&mut doc, "U", &v, &[], AlignmentKind::Utility, None).unwrap();
        let r = add_alignment_of_kind(&mut doc, "R", &v, &[], AlignmentKind::Rail { gauge: 1.435 }, None).unwrap();
        let path = std::env::temp_dir().join(format!("civil-alignment-types-{}.dwg", std::process::id()));
        DwgWriter::write_to_file(&path, &doc).unwrap();
        let back = DwgReader::from_file(&path).unwrap().read().unwrap();
        std::fs::remove_file(&path).unwrap();
        let read = |h: Handle| match back.get_entity(h) {
            Some(crate::entities::EntityType::Extended(x)) => match &x.data {
                crate::entities::ExtendedEntityData::Civil(a) => (a.alignment_type(), a.alignment_track_gauge()),
                _ => panic!(),
            },
            _ => panic!(),
        };
        assert_eq!(read(u), (Some(AlignmentType::Miscellaneous), Some(0.0)));
        assert_eq!(read(r), (Some(AlignmentType::Rail), Some(1.435)));
    }

    #[test]
    fn design_speeds_and_station_equations_read_back() {
        use crate::classes::aec::civil::{DesignSpeed, StationEquation};
        let mut doc = drawing();
        let v = [Vector2::new(0.0, 0.0), Vector2::new(200.0, 0.0)];
        let a = add_alignment_of_kind(&mut doc, "A", &v, &[], AlignmentKind::Centerline, None).unwrap();
        add_design_speeds(&mut doc, a, &[(60.0, 30.0), (0.0, 50.0)]).unwrap();
        add_station_equations(&mut doc, a, &[(80.0, 1000.0, true)]).unwrap();
        add_station_equations(&mut doc, a, &[(150.0, 2000.0, false)]).unwrap();
        // An equation joining before later ones recomputes the stations
        // back they store (the application's own behaviour, 2026-12-07).
        add_station_equations(&mut doc, a, &[(100.0, 0.0, true)]).unwrap();
        assert!(add_station_equations(&mut doc, a, &[(150.0, 0.0, true)]).is_err());
        let path = std::env::temp_dir().join(format!("civil-alignment-timing-{}.dwg", std::process::id()));
        DwgWriter::write_to_file(&path, &doc).unwrap();
        let back = DwgReader::from_file(&path).unwrap().read().unwrap();
        std::fs::remove_file(&path).unwrap();
        let Some(crate::entities::EntityType::Extended(x)) = back.get_entity(a) else { panic!() };
        let crate::entities::ExtendedEntityData::Civil(r) = &x.data else { panic!() };
        assert_eq!(r.alignment_design_speeds(), [DesignSpeed { station: 0.0, speed: 50.0 }, DesignSpeed { station: 60.0, speed: 30.0 }]);
        assert_eq!(r.alignment_station_equations(), [
            StationEquation { raw: 80.0, back: 80.0, ahead: 1000.0, increasing: true },
            StationEquation { raw: 100.0, back: 1020.0, ahead: 0.0, increasing: true },
            StationEquation { raw: 150.0, back: 50.0, ahead: 2000.0, increasing: false },
        ]);
        let mut kinds: Vec<i32> = r.alignment_anchors().unwrap().iter().map(|a| a.kind).collect();
        kinds.sort();
        assert_eq!(kinds, [2, 2, 3, 3, 3]);
    }

    #[test]
    fn station_equations_count_from_the_start_station() {
        // #1452: an alignment stationed from 1234.5 takes an equation 100
        // along at raw station 1334.5, and keeps its start station.
        let mut doc = drawing();
        let v = [Vector2::new(0.0, 0.0), Vector2::new(150.0, 0.0)];
        let a = add_alignment_with_curves_at(&mut doc, "A", 1234.5, &v, VertexCurve::None, &[], None).unwrap();
        assert!(add_station_equations(&mut doc, a, &[(100.0, 2000.0, true)]).is_err());
        add_station_equations(&mut doc, a, &[(1334.5, 2000.0, true)]).unwrap();
        add_design_speeds(&mut doc, a, &[(1300.0, 40.0)]).unwrap();
        let path = std::env::temp_dir().join(format!("civil-alignment-start-timing-{}.dwg", std::process::id()));
        DwgWriter::write_to_file(&path, &doc).unwrap();
        let back = DwgReader::from_file(&path).unwrap().read().unwrap();
        std::fs::remove_file(&path).unwrap();
        let Some(crate::entities::EntityType::Extended(x)) = back.get_entity(a) else { panic!() };
        let crate::entities::ExtendedEntityData::Civil(r) = &x.data else { panic!() };
        assert_eq!(r.alignment_start_station(), Some(1234.5));
        let equations = r.alignment_station_equations();
        assert_eq!((equations.len(), equations[0].raw, equations[0].back), (1, 1334.5, 1334.5));
        let anchor = r.alignment_anchors().unwrap().into_iter().find(|a| a.kind == EQUATION_ANCHOR).unwrap();
        assert!((anchor.along - 100.0).abs() < 1e-9 && (anchor.point.x - 100.0).abs() < 1e-9, "{anchor:?}");
        assert_eq!(r.alignment_design_speeds()[0].station, 1300.0);
    }

    #[test]
    fn a_short_fixed_arc_is_written_far_from_the_origin() {
        // #1451: 0.18 m of arc on R 74 m between two lines, at projected
        // coordinates and near the origin.
        let (radius, length) = (74.0f64, 0.18f64);
        let (sweep, centre) = (length / radius, Vector2::new(12.6, radius));
        let on_arc = |t: f64| Vector2::new(centre.x + radius * t.sin(), centre.y - radius * t.cos());
        let (end, mid) = (on_arc(sweep), on_arc(sweep / 2.0));
        let tangent = Vector2::new(sweep.cos(), sweep.sin());
        let shape = [Vector2::new(0.0, 0.0), Vector2::new(12.6, 0.0), end, end + tangent * 12.0];
        for origin in [Vector2::new(500_000.0, 300_000.0), Vector2::new(1000.0, 1000.0)] {
            let vertices: Vec<Vector2> = shape.iter().map(|p| *p + origin).collect();
            let mut doc = drawing();
            add_alignment_with_curves(&mut doc, "A", &vertices, &[VertexCurve::FixedArc { mid: mid + origin }, VertexCurve::None], None).unwrap();
        }
        // A middle point on the chord is still refused there.
        let origin = Vector2::new(500_000.0, 300_000.0);
        let vertices: Vec<Vector2> = shape.iter().map(|p| *p + origin).collect();
        let on_chord = (vertices[1] + vertices[2]) * 0.5;
        let mut doc = drawing();
        add_alignment_with_curves(&mut doc, "A", &vertices, &[VertexCurve::FixedArc { mid: on_chord }, VertexCurve::None], None).unwrap_err();
    }

    #[test]
    fn elements_are_rewritten_in_place() {
        use crate::classes::aec::civil::create::add_profile;
        let mut doc = drawing();
        let v = [Vector2::new(0.0, 0.0), Vector2::new(100.0, 0.0), Vector2::new(200.0, 60.0)];
        let a = add_alignment_with_curves(&mut doc, "A", &v, &[VertexCurve::Arc(80.0)], None).unwrap();
        add_design_speeds(&mut doc, a, &[(0.0, 50.0), (60.0, 30.0)]).unwrap();
        add_station_equations(&mut doc, a, &[(80.0, 1000.0, true)]).unwrap();
        let p = add_profile(&mut doc, a, "P", &[Vector2::new(0.0, 10.0), Vector2::new(100.0, 12.0), Vector2::new(150.0, 11.0)], &[40.0], None).unwrap();
        let read = |doc: &CadDocument, h: Handle| match doc.get_entity(h) {
            Some(crate::entities::EntityType::Extended(x)) => match &x.data {
                crate::entities::ExtendedEntityData::Civil(r) => r.clone(),
                _ => panic!(),
            },
            _ => panic!(),
        };
        let before = read(&doc, a);
        let companion = before.typed_handles()[1].0;
        // A longer road with a spiral-curve-spiral and a simple curve.
        let w = [Vector2::new(0.0, 0.0), Vector2::new(150.0, 0.0), Vector2::new(300.0, 80.0), Vector2::new(420.0, 80.0)];
        let curves = [VertexCurve::SpiralCurveSpiral { spiral_in: 30.0, radius: 120.0, spiral_out: 30.0 }, VertexCurve::Arc(100.0)];
        set_alignment_elements(&mut doc, a, &w, &curves).unwrap();
        let path = std::env::temp_dir().join(format!("civil-alignment-set-{}.dwg", std::process::id()));
        DwgWriter::write_to_file(&path, &doc).unwrap();
        let back = DwgReader::from_file(&path).unwrap().read().unwrap();
        std::fs::remove_file(&path).unwrap();
        let after = read(&back, a);
        // The record keeps its name, companion and profile; its elements
        // are the ones a new alignment through them has.
        let fresh = add_alignment_with_curves(&mut doc, "B", &w, &curves, None).unwrap();
        assert_eq!(after.alignment_name().as_deref(), Some("A"));
        assert_eq!(after.alignment_elements(), read(&doc, fresh).alignment_elements());
        assert_eq!(after.typed_handles()[1].0, companion);
        assert!(after.typed_handles().iter().any(|r| r.0 == p.value()));
        // The anchors keep their identifiers, kinds and stations, and lie
        // on the new geometry.
        let key = |x: &AlignmentAnchor| (x.id, x.kind, x.station.to_bits());
        let (old, new) = (before.alignment_anchors().unwrap(), after.alignment_anchors().unwrap());
        assert_eq!(old.iter().map(key).collect::<Vec<_>>(), new.iter().map(key).collect::<Vec<_>>());
        let at_80 = new.iter().find(|x| x.station == 80.0).unwrap();
        assert!((at_80.point.x - 80.0).abs() < 1e-9 && at_80.point.y.abs() < 1e-9);
        assert_eq!(after.alignment_station_equations(), before.alignment_station_equations());
        assert_eq!(after.alignment_design_speeds(), before.alignment_design_speeds());
        // The companion feature style is still its node's child.
        let node = read_node(&back, companion_node(&back).unwrap()).unwrap();
        assert_eq!(node.children.iter().filter(|c| c.1 == companion).count(), 1);
        assert_eq!(object(&back, Handle::new(companion)).unwrap().dxf_name, "AECC_FEATURE_STYLE");
    }

    #[test]
    fn element_rewrites_that_cannot_stand_are_refused() {
        let mut doc = drawing();
        let v = [Vector2::new(0.0, 0.0), Vector2::new(200.0, 0.0)];
        let a = add_alignment(&mut doc, "A", &v, None).unwrap();
        add_station_equations(&mut doc, a, &[(150.0, 1000.0, true)]).unwrap();
        let bits = |doc: &CadDocument| match doc.get_entity(a) {
            Some(crate::entities::EntityType::Extended(x)) => match &x.data {
                crate::entities::ExtendedEntityData::Civil(r) => r.main_stream().map(|(d, s, e)| (d.to_vec(), s, e)),
                _ => None,
            },
            _ => None,
        };
        let snapshot = bits(&doc);
        // Bad input.
        assert!(set_alignment_elements(&mut doc, a, &v[..1], &[]).is_err());
        assert!(set_alignment_elements(&mut doc, a, &[v[0], v[0]], &[]).is_err());
        assert!(set_alignment_elements(&mut doc, a, &v, &[VertexCurve::Arc(10.0)]).is_err());
        // An equation's station past the new end.
        assert!(set_alignment_elements(&mut doc, a, &[v[0], Vector2::new(100.0, 0.0)], &[]).is_err());
        assert_eq!(bits(&doc), snapshot, "a refused rewrite leaves the record");
        // An alignment an offset alignment follows, and the offset one.
        let b = add_alignment(&mut doc, "B", &[Vector2::new(0.0, 50.0), Vector2::new(200.0, 50.0)], None).unwrap();
        let o = add_offset_alignment(&mut doc, b, "B-R", 5.0, None, None).unwrap();
        assert!(set_alignment_elements(&mut doc, b, &[Vector2::new(0.0, 50.0), Vector2::new(300.0, 50.0)], &[]).is_err());
        assert!(set_alignment_elements(&mut doc, o, &[Vector2::new(0.0, 45.0), Vector2::new(300.0, 45.0)], &[]).is_err());
        assert!(set_alignment_elements(&mut doc, Handle::new(0xFF_FFFF), &v, &[]).is_err());
    }

    #[test]
    fn profiles_and_alignments_are_removed() {
        use crate::classes::aec::civil::create::add_profile;
        let mut doc = drawing();
        let v = [Vector2::new(0.0, 0.0), Vector2::new(100.0, 0.0), Vector2::new(200.0, 60.0)];
        let a = add_alignment_with_curves(&mut doc, "A", &v, &[VertexCurve::Arc(80.0)], None).unwrap();
        let pvis = [Vector2::new(0.0, 10.0), Vector2::new(100.0, 12.0), Vector2::new(150.0, 11.0)];
        let p1 = add_profile(&mut doc, a, "P1", &pvis, &[40.0], None).unwrap();
        let p2 = add_profile(&mut doc, a, "P2", &pvis, &[0.0], None).unwrap();
        let arch = |doc: &CadDocument, h: Handle| match doc.get_entity(h) {
            Some(crate::entities::EntityType::Extended(x)) => match &x.data {
                crate::entities::ExtendedEntityData::Civil(r) => Some(r.clone()),
                _ => None,
            },
            _ => None,
        };
        let id = |doc: &CadDocument, h: Handle| super::super::profile::identifier(doc, h.value()).unwrap();
        let (id1, id2) = (id(&doc, p1), id(&doc, p2));
        let owned = |doc: &CadDocument, h: Handle| doc.objects.values().filter(|o| matches!(o, crate::objects::ObjectType::Civil(a) if a.owner == h)).count();
        assert_eq!(owned(&doc, p1), 7, "the profile's helper records");
        // The alignment with profiles is not removed.
        assert!(remove_alignment(&mut doc, a).is_err());
        remove_profile(&mut doc, p1).unwrap();
        let path = std::env::temp_dir().join(format!("civil-alignment-remove-{}.dwg", std::process::id()));
        DwgWriter::write_to_file(&path, &doc).unwrap();
        let back = DwgReader::from_file(&path).unwrap().read().unwrap();
        std::fs::remove_file(&path).unwrap();
        // The profile, its helpers, its list entry and its anchor are gone;
        // the other profile stays as it was.
        assert!(back.get_entity(p1).is_none());
        assert_eq!(owned(&back, p1), 0);
        let al = arch(&back, a).unwrap();
        assert!(al.typed_handles().iter().all(|r| r.0 != p1.value()));
        assert!(al.typed_handles().iter().any(|r| r.0 == p2.value()));
        let anchors = al.alignment_anchors().unwrap();
        assert!(anchors.iter().all(|x| x.id != id1) && anchors.iter().any(|x| x.id == id2));
        assert_eq!(arch(&back, p2).unwrap().profile_name().as_deref(), Some("P2"));
        // Profiles can still be added and the alignment written again.
        let p3 = add_profile(&mut doc, a, "P3", &pvis, &[0.0], None).unwrap();
        // With no profiles left, the alignment and its companion go.
        remove_profile(&mut doc, p2).unwrap();
        remove_profile(&mut doc, p3).unwrap();
        assert!(remove_profile(&mut doc, p3).is_err(), "already removed");
        let companion = Handle::new(arch(&doc, a).unwrap().typed_handles()[1].0);
        remove_alignment(&mut doc, a).unwrap();
        assert!(doc.get_entity(a).is_none() && object(&doc, companion).is_none());
        let node = read_node(&doc, companion_node(&doc).unwrap()).unwrap();
        assert!(node.children.iter().all(|c| c.1 != companion.value()));
        assert!(remove_alignment(&mut doc, a).is_err());
        // A drawing still writes and reads after the removals.
        let path = std::env::temp_dir().join(format!("civil-alignment-removed-{}.dwg", std::process::id()));
        DwgWriter::write_to_file(&path, &doc).unwrap();
        DwgReader::from_file(&path).unwrap().read().unwrap();
        std::fs::remove_file(&path).unwrap();
    }

    #[test]
    fn alignments_others_follow_are_not_removed() {
        let mut doc = drawing();
        let b = add_alignment(&mut doc, "B", &[Vector2::new(0.0, 50.0), Vector2::new(200.0, 50.0)], None).unwrap();
        let o = add_offset_alignment(&mut doc, b, "B-R", 5.0, None, None).unwrap();
        assert!(remove_alignment(&mut doc, b).is_err(), "an offset alignment follows it");
        assert!(remove_alignment(&mut doc, o).is_err(), "its parent keeps anchors for it");
        assert!(doc.get_entity(b).is_some() && doc.get_entity(o).is_some());
        assert!(remove_profile(&mut doc, b).is_err(), "not a profile");
    }

    #[test]
    fn superelevation_curves_read_back() {
        let mut doc = drawing();
        let v = [Vector2::new(0.0, 0.0), Vector2::new(100.0, 0.0), Vector2::new(200.0, 60.0), Vector2::new(300.0, 0.0)];
        let a = add_alignment_with_curves(&mut doc, "A", &v, &[VertexCurve::Arc(80.0), VertexCurve::Arc(80.0)], None).unwrap();
        let mut slopes = [0.0; 8];
        slopes[3] = -0.06;
        let station = |kind, station, ending| CriticalStation { kind, station, ending, slopes };
        // Element 1 is a line.
        assert!(add_superelevation(&mut doc, a, &[SuperelevationCurve { element: 1, stations: vec![station(CriticalStationKind::LevelCrown, 50.0, false)] }]).is_err());
        add_superelevation(&mut doc, a, &[
            SuperelevationCurve { element: 5, stations: vec![station(CriticalStationKind::BeginFullSuper, 180.0, false), station(CriticalStationKind::EndFullSuper, 240.0, true)] },
            SuperelevationCurve { element: 4, stations: vec![station(CriticalStationKind::ReverseCrown, 90.0, false)] },
        ])
        .unwrap();
        // The alignment is written again with them.
        add_design_speeds(&mut doc, a, &[(0.0, 50.0)]).unwrap();
        let path = std::env::temp_dir().join(format!("civil-superelevation-{}.dwg", std::process::id()));
        DwgWriter::write_to_file(&path, &doc).unwrap();
        let back = DwgReader::from_file(&path).unwrap().read().unwrap();
        std::fs::remove_file(&path).unwrap();
        let Some(crate::entities::EntityType::Extended(x)) = back.get_entity(a) else { panic!() };
        let crate::entities::ExtendedEntityData::Civil(r) = &x.data else { panic!() };
        let curves = r.alignment_superelevation().unwrap();
        assert_eq!(curves.iter().map(|c| (c.element, c.stations.len())).collect::<Vec<_>>(), [(4, 1), (5, 2)]);
        let s = curves[1].stations[1];
        assert_eq!((s.kind, s.ending, s.slopes[3]), (4, true, -0.06));
        assert!(s.offset < 0.0 && curves[1].stations[0].offset > 0.0);
        assert_eq!(r.alignment_design_speeds().len(), 1);
    }

    #[test]
    fn manual_stations_bring_the_curve_settings() {
        let mut doc = drawing();
        let v = [Vector2::new(0.0, 0.0), Vector2::new(100.0, 0.0), Vector2::new(200.0, 50.0)];
        let a = add_alignment_with_curves(&mut doc, "A", &v, &[VertexCurve::Arc(169.4427190999918)], None).unwrap();
        let station = |kind, station| CriticalStation { kind, station, ending: false, slopes: [0.0; 8] };
        add_superelevation(&mut doc, a, &[SuperelevationCurve { element: 3, stations: vec![station(CriticalStationKind::BeginFullSuper, 70.0), station(CriticalStationKind::Manual, 75.0), station(CriticalStationKind::Manual, 80.0)] }]).unwrap();
        let path = std::env::temp_dir().join(format!("civil-manual-stations-{}.dwg", std::process::id()));
        DwgWriter::write_to_file(&path, &doc).unwrap();
        let back = DwgReader::from_file(&path).unwrap().read().unwrap();
        std::fs::remove_file(&path).unwrap();
        let Some(crate::entities::EntityType::Extended(x)) = back.get_entity(a) else { panic!() };
        let crate::entities::ExtendedEntityData::Civil(r) = &x.data else { panic!() };
        let kinds: Vec<i32> = r.alignment_superelevation().unwrap()[0].stations.iter().map(|s| s.kind).collect();
        assert_eq!(kinds, [3, MANUAL_STATION, MANUAL_STATION]);
        // Each unit of a manual station is described, numbered within the
        // curve.
        let texts = r.decode().strings;
        assert_eq!(texts.iter().filter(|t| *t == "Manual station").count(), 9);
        assert_eq!(texts.iter().filter(|t| *t == "Manual station(2)").count(), 9);
    }

    #[test]
    fn curb_returns_join_their_roads() {
        let mut doc = drawing();
        let v = Vector2::new;
        let a = add_alignment(&mut doc, "AL1", &[v(0.0, 0.0), v(200.0, 0.0)], None).unwrap();
        let b = add_alignment(&mut doc, "AL2", &[v(100.0, -100.0), v(100.0, 100.0)], None).unwrap();
        let c = add_alignment(&mut doc, "AL3", &[v(0.0, 50.0), v(200.0, 50.0)], None).unwrap();
        add_curb_return(&mut doc, "X", a, -10.0, c, -10.0, true, 10.0, (5.0, 5.0), None).unwrap_err();
        // A left turn from AL1 into AL2, then a right turn into AL2 run
        // against its stationing.
        let left = add_curb_return(&mut doc, "CR1", a, -10.0, b, -10.0, true, 10.0, (5.0, 5.0), None).unwrap();
        let right = add_curb_return(&mut doc, "CR2", a, 10.0, b, 10.0, false, 10.0, (5.0, 5.0), None).unwrap();
        let path = std::env::temp_dir().join(format!("civil-curb-returns-{}.dwg", std::process::id()));
        DwgWriter::write_to_file(&path, &doc).unwrap();
        let back = DwgReader::from_file(&path).unwrap().read().unwrap();
        std::fs::remove_file(&path).unwrap();
        let read = |h: Handle| match back.get_entity(h) {
            Some(crate::entities::EntityType::Extended(x)) => match &x.data {
                crate::entities::ExtendedEntityData::Civil(r) => r.clone(),
                _ => panic!(),
            },
            _ => panic!(),
        };
        for (h, start, end) in [(left, v(75.0, 10.0), v(90.0, 25.0)), (right, v(95.0, -10.0), v(110.0, -25.0))] {
            let r = read(h);
            assert_eq!(r.alignment_type(), Some(crate::classes::aec::civil::AlignmentType::CurbReturn));
            assert_eq!(r.alignment_connected_inputs(), Some([a.value(), b.value()]));
            let e = r.alignment_elements().unwrap();
            assert!(matches!(e[1].kind, AlignmentElementKind::FreeArc { radius } if radius == 10.0));
            let AlignmentElementKind::FixedLine { start: s, .. } = e[0].kind else { panic!() };
            let AlignmentElementKind::FixedLine { end: t, .. } = e[2].kind else { panic!() };
            assert!(s.distance(&start) < 1e-9 && t.distance(&end) < 1e-9, "{s:?} {t:?}");
        }
    }

    /// Three arcs and a spiral-curve-spiral between AL1 and AL2 (CG01,
    /// CG02): the lines start where the samples' do.
    #[test]
    fn curb_returns_of_other_curve_groups() {
        let mut doc = drawing();
        let v = Vector2::new;
        let a = add_alignment(&mut doc, "AL1", &[v(0.0, 0.0), v(200.0, 0.0)], None).unwrap();
        let b = add_alignment(&mut doc, "AL2", &[v(100.0, -100.0), v(100.0, 100.0)], None).unwrap();
        let ccc = CurbReturnCurve::ThreeCentered { first: (30.0, 5.0), middle: 10.0, last: (30.0, 5.0) };
        let scs = |shape| CurbReturnCurve::SpiralCurveSpiral { spiral_in: 6.0, radius: 10.0, spiral_out: 6.0, shape };
        let h1 = add_curb_return_with(&mut doc, "CR1", a, -10.0, b, -10.0, true, ccc, (5.0, 5.0), None).unwrap();
        let h2 = add_curb_return_with(&mut doc, "CR2", a, -10.0, b, -10.0, true, scs(SpiralShape::Clothoid), (5.0, 5.0), None).unwrap();
        // The other shapes start their spiral in where the samples' do
        // (CG09, CS01).
        let shapes = [
            (SpiralShape::Bloss, 76.9144711223893),
            (SpiralShape::SineHalfWave, 76.78966791895277),
            (SpiralShape::JapaneseCubic, 76.72821309623592),
            (SpiralShape::CubicParabola, 76.7033871330615),
            (SpiralShape::Sinusoidal, 76.94358128539841),
            (SpiralShape::Biquadratic, 76.92846040778008),
        ];
        let others: Vec<_> = shapes.iter().enumerate().map(|(i, (shape, _))| add_curb_return_with(&mut doc, &format!("S{i}"), a, -10.0, b, -10.0, true, scs(*shape), (5.0, 5.0), None).unwrap()).collect();
        let path = std::env::temp_dir().join(format!("civil-curb-groups-{}.dwg", std::process::id()));
        DwgWriter::write_to_file(&path, &doc).unwrap();
        let back = DwgReader::from_file(&path).unwrap().read().unwrap();
        std::fs::remove_file(&path).unwrap();
        let read = |h: Handle| match back.get_entity(h) {
            Some(crate::entities::EntityType::Extended(x)) => match &x.data {
                crate::entities::ExtendedEntityData::Civil(r) => r.clone(),
                _ => panic!(),
            },
            _ => panic!(),
        };
        let e = read(h1).alignment_elements().unwrap();
        assert!(matches!(e[1].kind, AlignmentElementKind::ThreeCenteredArc { arcs } if arcs[1] == (10.0, 0.0)));
        let AlignmentElementKind::FixedLine { end, .. } = e[0].kind else { panic!() };
        assert!(end.distance(&v(76.4049419773902, 10.0)) < 1e-9);
        let r = read(h2);
        assert_eq!(r.decode().strings[3].lines().next(), Some("{"));
        let e = r.alignment_elements().unwrap();
        assert_eq!(e.iter().map(|e| e.id).collect::<Vec<_>>(), [1, 3, 4, 5, 6]);
        let AlignmentElementKind::FixedLine { end, .. } = e[0].kind else { panic!() };
        assert!(end.distance(&v(76.85945875683416, 10.0)) < 1e-9);
        // A sine half-wave spiral past the length where its X stops growing
        // (about 3.83 R) is refused.
        add_curb_return_with(&mut doc, "SW", a, -10.0, b, -10.0, true, CurbReturnCurve::SpiralCurveSpiral { spiral_in: 40.0, radius: 10.0, spiral_out: 6.0, shape: SpiralShape::SineHalfWave }, (5.0, 5.0), None).unwrap_err();
        for (h, (shape, x)) in others.into_iter().zip(shapes) {
            let r = read(h);
            assert!(r.decode().strings[3].contains(&format!("\"SpiralType\": {}", shape.code())));
            let e = r.alignment_elements().unwrap();
            let AlignmentElementKind::SpiralIn { start, shape: read_shape, .. } = e[2].kind else { panic!() };
            assert_eq!(read_shape, shape);
            // The samples' Japanese cubic X solves its equation only to
            // 1e-4; the writer solves it exactly.
            let tolerance = if shape == SpiralShape::JapaneseCubic { 1e-4 } else { 1e-6 };
            assert!((start.x - x).abs() < tolerance, "{shape:?} {}", start.x - x);
        }
    }

    /// The overlap of a curb return reaches past its road's line into the
    /// road's fixed arc (the application's rebuilt curb returns keep the
    /// arc's points there, Intersection-Edit-Corridor NE, NW): the chain
    /// gains the arc's stretch, ending at the road's stored junction
    /// point, and the other lead keeps its line.
    #[test]
    fn curb_return_leads_follow_the_roads_arcs() {
        let mut doc = drawing();
        let v = Vector2::new;
        let a = add_alignment_with_curves(&mut doc, "A", &[v(0.0, 0.0), v(130.0, 0.0), v(220.0, -30.0)], &[VertexCurve::Arc(60.0)], None).unwrap();
        let b = add_alignment(&mut doc, "B", &[v(190.0, -200.0), v(190.0, 200.0)], None).unwrap();
        let oa = add_offset_alignment(&mut doc, a, "OA", -10.0, None, None).unwrap();
        let ob = add_offset_alignment(&mut doc, b, "OB", -10.0, None, None).unwrap();
        // The curb return runs on the offset alignments (the roads of an
        // intersection's curb returns), a little further out than they are.
        let cr = add_curb_return(&mut doc, "CR", oa, -2.0, ob, -2.0, true, 10.0, (30.0, 5.0), None).unwrap();
        let path = std::env::temp_dir().join(format!("civil-curb-leads-{}.dwg", std::process::id()));
        DwgWriter::write_to_file(&path, &doc).unwrap();
        let back = DwgReader::from_file(&path).unwrap().read().unwrap();
        std::fs::remove_file(&path).unwrap();
        let read = |h: Handle| match back.get_entity(h) {
            Some(crate::entities::EntityType::Extended(x)) => match &x.data {
                crate::entities::ExtendedEntityData::Civil(r) => r.clone(),
                _ => panic!(),
            },
            _ => panic!(),
        };
        // The road's own chain: line, fixed arc, line.
        let road = read(oa);
        let els = road.alignment_elements().unwrap();
        let AlignmentElementKind::FixedArc { start: arc_start, end: junction, .. } = els[1].kind else { panic!() };
        assert!(arc_start.distance(&junction) > 1.0);
        let ob_line = read(ob).alignment_elements().unwrap();
        let AlignmentElementKind::FixedLine { start: ob0, .. } = ob_line[0].kind else { panic!() };
        // The curb return's chain: the road's arc stretch, a line, the
        // corner arc, a line.
        let r = read(cr);
        assert_eq!(r.alignment_connected_inputs(), Some([oa.value(), ob.value()]));
        let e = r.alignment_elements().unwrap();
        assert_eq!(e.iter().map(|e| e.id).collect::<Vec<_>>(), [1, 2, 3, 4]);
        let AlignmentElementKind::FixedArc { start, mid, end } = e[0].kind else { panic!() };
        // The lead arc ends a curb-return offset past the road's junction
        // and lies on the arc at that offset (its radius grew by them:
        // 72 about the vertex arc's center).
        assert!((end.distance(&junction) - 2.0).abs() < 1e-9, "{end:?} {junction:?}");
        let center = v(120.26334038989722, -60.0);
        for p in [start, mid, end] {
            assert!((p.distance(&center) - 72.0).abs() < 1e-9, "{p:?}");
        }
        // The lead pieces together span the overlap: the arc stretch plus
        // the line to the curve's tangent point is the overlap long. The
        // arc turns with the road (right, a negative bulge's sweep).
        let angle = |p: Vector2| (p.y - center.y).atan2(p.x - center.x);
        let sweep = angle(end) - angle(start);
        let arc_length = 72.0 * sweep.abs();
        let AlignmentElementKind::FixedLine { start: s, end: t } = e[1].kind else { panic!() };
        assert!(s.distance(&end) < 1e-9);
        assert!((arc_length + t.distance(&s) - 30.0).abs() < 1e-9, "{} {} ", arc_length, t.distance(&s));
        let AlignmentElementKind::FreeArc { radius } = e[2].kind else { panic!() };
        assert_eq!(radius, 10.0);
        // The other lead keeps its line on the road.
        let AlignmentElementKind::FixedLine { end: out, .. } = e[3].kind else { panic!() };
        assert!(out.distance(&ob0) > 0.0 && (out.x - (ob0.x - 2.0)).abs() < 1e-9, "{out:?} {ob0:?}");
    }

    #[test]
    fn an_alignment_from_a_start_station_and_a_leading_arc_round_trips() {
        // #1420: a start station other than 0, a fixed arc as the first
        // element, and an alignment of one fixed arc.
        let back = |doc: &CadDocument| {
            let path = std::env::temp_dir().join(format!("civil-alignment-at-{}-{}.dwg", std::process::id(), doc.entities().count()));
            DwgWriter::write_to_file(&path, doc).unwrap();
            let back = DwgReader::from_file(&path).unwrap().read().unwrap();
            std::fs::remove_file(&path).unwrap();
            back
        };
        let arch = |doc: &CadDocument, handle: Handle| match doc.get_entity(handle) {
            Some(crate::entities::EntityType::Extended(x)) => match &x.data {
                crate::entities::ExtendedEntityData::Civil(a) => a.clone(),
                _ => panic!(),
            },
            _ => panic!(),
        };
        let v = |x: f64, y: f64| Vector2::new(x, y);
        let vertices = [v(0.0, 0.0), v(100.0, 0.0), v(200.0, 50.0), v(300.0, 50.0)];
        let mut doc = drawing();
        let road = add_alignment_with_curves_at(&mut doc, "R1", 1234.5, &vertices, VertexCurve::FixedArc { mid: v(50.0, -10.0) }, &[VertexCurve::None, VertexCurve::Arc(80.0)], None).unwrap();
        let single = add_alignment_with_curves_at(&mut doc, "R2", 10.0, &[v(0.0, 100.0), v(100.0, 100.0)], VertexCurve::FixedArc { mid: v(50.0, 120.0) }, &[], None).unwrap();
        let back = back(&doc);
        let a = arch(&back, road);
        assert_eq!(a.alignment_start_station(), Some(1234.5));
        let elements = a.alignment_elements().unwrap();
        let first = elements.iter().find(|e| e.previous == 0).unwrap();
        assert!(matches!(first.kind, AlignmentElementKind::FixedArc { start, end, .. } if start == vertices[0] && end == vertices[1]));
        assert_eq!(a.alignment_reference().map(|r| r.element), Some(i32::from(first.id)));
        let run = a.alignment_polylines().concat();
        assert!(run.first().unwrap().distance(&vertices[0]) < 1e-9 && run.last().unwrap().distance(&vertices[3]) < 1e-9);
        let a = arch(&back, single);
        assert_eq!(a.alignment_start_station(), Some(10.0));
        assert_eq!(a.alignment_elements().unwrap().len(), 1);
        // A curve fitted at the second vertex needs a line before it.
        let mut doc = drawing();
        add_alignment_with_curves_at(
            &mut doc,
            "R3",
            0.0,
            &vertices,
            VertexCurve::FixedArc { mid: v(50.0, -10.0) },
            &[VertexCurve::Arc(30.0), VertexCurve::None],
            None,
        )
        .unwrap_err();
    }

    #[test]
    fn an_element_chain_past_255_ids_round_trips() {
        // Element ids and links are BL: from 256 they take the 32-bit
        // form, as the application writes them (#1417). The BS the writer
        // used before misplaced every field after an id of 256.
        let zigzag = |n: usize| -> (Vec<Vector2>, Vec<VertexCurve>) {
            let vertices: Vec<Vector2> = (0..n).map(|i| Vector2::new(i as f64 * 10.0, if i % 2 == 0 { 0.0 } else { 1.0 })).collect();
            let curves = vec![VertexCurve::None; n - 2];
            (vertices, curves)
        };
        // 301 vertices = 300 segments = ids 1..=300.
        let (vertices, curves) = zigzag(301);
        let mut doc = drawing();
        let handle = add_alignment_with_curves(&mut doc, "AL1", &vertices, &curves, None).unwrap();
        let path = std::env::temp_dir().join(format!("civil-alignment-long-ids-{}.dwg", std::process::id()));
        DwgWriter::write_to_file(&path, &doc).unwrap();
        let back = DwgReader::from_file(&path).unwrap().read().unwrap();
        std::fs::remove_file(&path).unwrap();
        let a = match back.get_entity(handle) {
            Some(crate::entities::EntityType::Extended(x)) => match &x.data {
                crate::entities::ExtendedEntityData::Civil(a) => a.clone(),
                _ => panic!(),
            },
            _ => panic!(),
        };
        let elements = a.alignment_elements().unwrap();
        assert_eq!(elements.len(), 300);
        assert_eq!(elements.iter().map(|e| e.id).max(), Some(300));
        assert_eq!(elements.iter().map(|e| e.id).min(), Some(1));
    }
}


#[cfg(test)]
mod subrow_update {
    use super::*;
    use crate::io::dwg::{DwgReader, DwgWriter};

    /// The record's main-stream bits of `handle` in `doc`.
    fn record_bits(doc: &CadDocument, handle: Handle) -> Option<Vec<bool>> {
        match doc.get_entity(handle) {
            Some(crate::entities::EntityType::Extended(x)) => match &x.data {
                crate::entities::ExtendedEntityData::Civil(a) => {
                    let (data, start, end) = a.main_stream()?;
                    Some((start..end).map(|i| data[i / 8] >> (7 - i % 8) & 1 == 1).collect())
                }
                _ => None,
            },
            _ => None,
        }
    }

    fn read(path: &str) -> CadDocument {
        DwgReader::from_file(std::path::Path::new(path)).unwrap().read().unwrap()
    }

    /// A zero-item update re-encodes an application-written record bit for
    /// bit. Env `ALIGN_SUBROW_DWG` + `ALIGN_SUBROW_HANDLE` (hex); skipped
    /// unset — the capture evidence runs live, CI skips it.
    #[test]
    fn app_written_record_reencodes_bit_for_bit() {
        let (Ok(path), Ok(handle)) = (std::env::var("ALIGN_SUBROW_DWG"), std::env::var("ALIGN_SUBROW_HANDLE")) else {
            return;
        };
        let handle = Handle::new(u64::from_str_radix(handle.trim_start_matches("0x"), 16).unwrap());
        let mut doc = read(&path);
        let (written, profiles) = rewritable(&doc, handle, |h| super::super::profile::identifier(&doc, h)).unwrap_or_else(|| panic!("rewritable refuses {path} {handle:?}"));
        let before = record_bits(&doc, handle).unwrap();
        let groups = written.groups.clone();
        rewrite_adding(&mut doc, handle, written, &profiles, &profiles, None, &groups, &[], &Timing::default()).unwrap();
        let after = record_bits(&doc, handle).unwrap();
        assert_eq!(before, after, "{path} {handle:?}: the zero-item update changed the record");
    }

    /// A one-row update on the captured pre-edit record reproduces the
    /// application's own edited record, every differing bit inside an
    /// identifier (the 16-byte GUIDs the application draws randomly and
    /// the writer derives). Env `ALIGN_SUBROW_PRE` (the pre-edit DWG),
    /// `ALIGN_SUBROW_HANDLE`, `ALIGN_SUBROW_POST` (the app's edited DWG)
    /// and `ALIGN_SUBROW_EDIT` = `speed | equation | offset`; skipped
    /// unset.
    #[test]
    fn update_matches_the_app_edit_save_the_identifiers() {
        let (Ok(pre), Ok(handle), Ok(post), Ok(edit)) = (
            std::env::var("ALIGN_SUBROW_PRE"),
            std::env::var("ALIGN_SUBROW_HANDLE"),
            std::env::var("ALIGN_SUBROW_POST"),
            std::env::var("ALIGN_SUBROW_EDIT"),
        ) else {
            return;
        };
        let handle = Handle::new(u64::from_str_radix(handle.trim_start_matches("0x"), 16).unwrap());
        let mut doc = read(&pre);
        match edit.as_str() {
            "speed" => add_alignment_design_speed_row(&mut doc, handle, 300.0, 60.0).unwrap(),
            "equation" => add_alignment_station_equation(&mut doc, handle, 400.0, 500.0, true).unwrap(),
            "equation_before" => add_alignment_station_equation(&mut doc, handle, 200.0, 300.0, true).unwrap(),
            "offset" => {
                add_offset_alignment(&mut doc, handle, "SUB1-Right-25.000", 25.0, None, None).unwrap();
            }
            other => panic!("unknown edit {other}"),
        }
        let app = read(&post);
        // The edited alignment's record (for an offset edit, the parent's).
        let ours = record_bits(&doc, handle).unwrap();
        let theirs = record_bits(&app, handle).unwrap();
        if edit == "offset" {
            // The parent record: two anchors joined, their identifiers the
            // only difference. The child is a new record of the writer's
            // own identifiers; checked by decode below.
            assert_eq!(ours.len(), theirs.len(), "the parent record's length changed");
        }
        // Every differing bit lies within a 16-byte identifier window of
        // its record: find each record's GUID byte runs and mask ±130
        // bits around them.
        let guid_windows = |bits: &[bool], bytes: &[u8]| -> Vec<(usize, usize)> {
            let mut out = Vec::new();
            if bytes.len() != 16 {
                return out;
            }
            for at in 0..bits.len().saturating_sub(128) {
                let aligned = (0..16).all(|i| {
                    let base = at + i * 8;
                    let byte = (0..8).fold(0u8, |acc, j| acc << 1 | bits[base + j] as u8);
                    byte == bytes[i]
                });
                if aligned {
                    out.push((at.saturating_sub(130), (at + 128 + 130).min(bits.len())));
                }
            }
            out
        };
        let dump = std::env::var("ALIGN_SUBROW_DUMP").ok();
        if let Some(dir) = &dump {
            for (tag, d) in [("ours", &doc), ("theirs", &app)] {
                let Some(crate::entities::EntityType::Extended(x)) = d.get_entity(handle) else { continue };
                let crate::entities::ExtendedEntityData::Civil(a) = &x.data else { continue };
                if let Some(bytes) = a.raw_dwg_data.as_deref() {
                    _ = std::fs::write(
                        std::path::Path::new(&dir).join(format!("{tag}.bin")),
                        bytes,
                    );
                }
            }
        }

        // The record's keys region (the class keys as stored, whose
        // per-instance stamp fingerprint the application refreshes on
        // every definition edit and the writer leaves as it finds it):
        // masked like the identifiers.
        let keys_span = |d: &CadDocument| -> Option<(usize, usize)> {
            let Some(crate::entities::EntityType::Extended(x)) = d.get_entity(handle) else { return None };
            let crate::entities::ExtendedEntityData::Civil(a) = &x.data else { return None };
            let (data, start, end) = a.main_stream()?;
            let mut b = crate::classes::aec::civil::bits::Bits::new(data, start, end);
            for _ in 0..6 {
                b.bit_long()?;
            }
            b.skip(6)?;
            for _ in 0..b.bits_value(8)? {
                crate::classes::aec::civil::alignment::read_key(&mut b)?;
            }
            Some((0, b.pos - start + 8))
        };
        let mut windows: Vec<(usize, usize)> = Vec::new();
        for d in [&doc, &app] {
            if let Some((lo, hi)) = keys_span(d) { windows.push((lo, hi)) }
        }
        // Mask windows from both records' known identifiers: decode each
        // record's anchors and timing-with-ids via a full read.
        let anchor_ids = |d: &CadDocument| -> Vec<[u8; 16]> {
            let Some(crate::entities::EntityType::Extended(x)) = d.get_entity(handle) else { return Vec::new() };
            let Some(crate::entities::ExtendedEntityData::Civil(a)) = Some(&x.data) else { return Vec::new() };
            a.alignment_anchors().map(|v| v.iter().map(|x| x.id).collect()).unwrap_or_default()
        };
        for id in anchor_ids(&app) {
            windows.extend(guid_windows(&theirs, &id));
        }
        for id in anchor_ids(&doc) {
            windows.extend(guid_windows(&ours, &id));
        }
        // An identifier occurrence covers its whole row: the application
        // recomputes the anchor rows' solved-geometry fields (along,
        // remaining, the point) with its own float rounding when a row
        // joins — the values stay within 1e-9 (checked below) — and the
        // writer leaves the stored bits of the rows it carries.
        let windows = windows
            .into_iter()
            .map(|(lo, hi)| (lo, hi + 810))
            .collect::<Vec<_>>();
        let in_window = |at: usize| windows.iter().any(|(lo, hi)| at >= *lo && at < *hi);
        let diffs: Vec<usize> = ours.iter().zip(theirs.iter()).enumerate().filter(|(_, (a, b))| a != b).map(|(i, _)| i).collect();
        assert!(!diffs.is_empty() || edit == "offset", "no identifiers changed: the writer's derived ids matched by chance");
        let outside: Vec<usize> = diffs.into_iter().filter(|i| !in_window(*i)).collect();
        assert!(outside.is_empty(), "{edit}: {outside:?} differing bits outside identifier windows (of {} total windows)", windows.len());
        // The decode-level check: the application's edited values.
        // The application's edited values. The new row's solved-geometry
        // fields (along, remaining, the point) come from independent
        // float paths and may differ in their last bits; the fields that
        // identify the edit (kinds, stations, timing, offsets) compare
        // exactly, the geometry within 1e-9.
        let values = |d: &CadDocument| {
            let Some(crate::entities::EntityType::Extended(x)) = d.get_entity(handle) else { panic!("gone") };
            let crate::entities::ExtendedEntityData::Civil(a) = &x.data else { panic!("not arch") };
            (
                a.alignment_anchors().map(|mut v| {
                    v.sort_by(|x, y| x.station.total_cmp(&y.station));
                    // The solved stations (an offset's region ends) carry
                    // each solver's own float rounding; compared within
                    // 1e-9.
                    v.iter().map(|x| (x.kind, (x.station * 1e9).round() / 1e9)).collect::<Vec<_>>()
                }),
                a.alignment_timing(),
                a.alignment_offset_parameters().map(|o| (o.offset, o.dynamic, o.regions.iter().map(|r| (r.offset, r.parent_start, r.parent_end, r.kind)).collect::<Vec<_>>())),
            )
        };
        assert_eq!(values(&doc), values(&app), "{edit}: the edited values differ from the application's");
        let geometry = |d: &CadDocument| -> Vec<(i32, i64, f64, f64, [f64; 2])> {
            let Some(crate::entities::EntityType::Extended(x)) = d.get_entity(handle) else { panic!("gone") };
            let crate::entities::ExtendedEntityData::Civil(a) = &x.data else { panic!("not arch") };
            let mut v: Vec<_> = a.alignment_anchors().map(|v| v.iter().map(|x| (x.kind, (x.station * 1e9).round() as i64, x.along, x.remaining, [x.point.x, x.point.y])).collect()).unwrap_or_default();
            v.sort_by_key(|(k, s, ..)| (*k, *s));
            v
        };
        let (g0, g1) = (geometry(&doc), geometry(&app));
        assert_eq!(g0.len(), g1.len());
        for (a, b) in g0.iter().zip(g1.iter()) {
            assert_eq!((a.0, a.1), (b.0, b.1), "kind/station {:?} vs {:?}", (a.0, a.1), (b.0, b.1));
            assert!((a.2 - b.2).abs() < 1e-9, "along {} vs {}", a.2, b.2);
            assert!((a.3 - b.3).abs() < 1e-9, "remaining {} vs {}", a.3, b.3);
            assert!((a.4[0] - b.4[0]).abs() < 1e-9 && (a.4[1] - b.4[1]).abs() < 1e-9, "point {:?} vs {:?}", a.4, b.4);
        }
        // Roundtrip: write and re-read, the sub-rows survive.
        let path = std::env::temp_dir().join(format!("alignsub-update-{}.dwg", std::process::id()));
        DwgWriter::write_to_file(&path, &doc).unwrap();
        let back = read(path.to_str().unwrap());
        assert_eq!(values(&back), values(&app), "{edit}: the roundtrip lost the edit");
        // For an offset edit: the child record, both sides, decoded.
        if edit == "offset" {
            let child = |d: &CadDocument| {
                let mut out = None;
                for e in d.entities() {
                    let crate::entities::EntityType::Extended(x) = e else { continue };
                    let crate::entities::ExtendedEntityData::Civil(a) = &x.data else { continue };
                    if a.alignment_offset_parent() == Some(handle.value()) {
                        out = Some((
                            a.alignment_elements().map(|v| v.iter().map(|e| (e.id, e.previous, e.next)).collect::<Vec<_>>()),
                            a.alignment_timing(),
                            a.alignment_offset_parameters().map(|o| (o.offset, o.dynamic, o.station_locking, o.regions.iter().map(|r| (r.offset, (r.parent_start * 1e9).round() / 1e9, (r.parent_end * 1e9).round() / 1e9, r.kind)).collect::<Vec<_>>())),
                        ));
                    }
                }
                out
            };
            assert_eq!(child(&doc), child(&app), "offset: the child record differs from the application's");
            assert_eq!(child(&back), child(&app), "offset: the roundtrip lost the child");
        }
        std::fs::remove_file(&path).unwrap();
    }

    /// The update-writer refusals, in-tree.
    #[test]
    fn refusals() {
        let mut doc = tests::drawing();
        let v = [Vector2::new(0.0, 0.0), Vector2::new(600.0, 0.0)];
        let al = add_alignment(&mut doc, "AL1", &v, None).unwrap();
        // A speed row needs a finite station on the alignment and a
        // finite speed.
        add_alignment_design_speed_row(&mut doc, al, 300.0, 60.0).unwrap();
        assert!(add_alignment_design_speed_row(&mut doc, al, 700.0, 60.0).is_err());
        assert!(add_alignment_design_speed_row(&mut doc, al, 200.0, -1.0).is_err());
        assert!(add_alignment_design_speed_row(&mut doc, al, f64::NAN, 60.0).is_err());
        // An equation inside the stations joins; at an end or twice at a
        // raw station it is refused.
        add_alignment_station_equation(&mut doc, al, 400.0, 500.0, true).unwrap();
        assert!(add_alignment_station_equation(&mut doc, al, 0.0, 100.0, true).is_err());
        assert!(add_alignment_station_equation(&mut doc, al, 600.0, 700.0, true).is_err());
        assert!(add_alignment_station_equation(&mut doc, al, 400.0, 450.0, true).is_err());
    }

    /// An equation inserted before later ones recomputes the stations
    /// back they store (the application's own behaviour, 2026-12-07).
    #[test]
    fn an_equation_inserted_before_recomputes_the_later_backs() {
        let mut doc = tests::drawing();
        let v = [Vector2::new(0.0, 0.0), Vector2::new(600.0, 0.0)];
        let al = add_alignment(&mut doc, "AL1", &v, None).unwrap();
        add_alignment_station_equation(&mut doc, al, 400.0, 500.0, true).unwrap();
        add_alignment_station_equation(&mut doc, al, 200.0, 300.0, true).unwrap();
        let path = std::env::temp_dir().join(format!("alignsub-eq-{}.dwg", std::process::id()));
        DwgWriter::write_to_file(&path, &doc).unwrap();
        let back = read(path.to_str().unwrap());
        std::fs::remove_file(&path).unwrap();
        let Some(crate::entities::EntityType::Extended(x)) = back.get_entity(al) else { panic!("gone") };
        let crate::entities::ExtendedEntityData::Civil(a) = &x.data else { panic!("not arch") };
        let equations = a.alignment_station_equations();
        assert_eq!(equations.len(), 2);
        assert_eq!((equations[0].raw, equations[0].back, equations[0].ahead), (200.0, 200.0, 300.0));
        assert_eq!((equations[1].raw, equations[1].back, equations[1].ahead), (400.0, 500.0, 500.0));
    }

    /// A speed row governs the curve elements it covers: the writer's
    /// record re-encodes bit for bit (the guard), and a zero-item update
    /// on the record with the row keeps every bit.
    #[test]
    fn a_speed_row_reencodes_with_governed_element_heads() {
        let mut doc = tests::drawing();
        let v = [Vector2::new(0.0, 0.0), Vector2::new(200.0, 0.0), Vector2::new(300.0, 100.0)];
        let al = add_alignment_with_curves(&mut doc, "AL1", &v, &[VertexCurve::Arc(100.0)], None).unwrap();
        add_alignment_design_speed_row(&mut doc, al, 300.0, 60.0).unwrap();
        let before = record_bits(&doc, al).unwrap();
        let (written, profiles) = rewritable(&doc, al, |h| super::super::profile::identifier(&doc, h)).unwrap();
        let groups = written.groups.clone();
        rewrite_adding(&mut doc, al, written, &profiles, &profiles, None, &groups, &[], &Timing::default()).unwrap();
        assert_eq!(before, record_bits(&doc, al).unwrap(), "the zero-item update changed the record");
    }
}

#[cfg(test)]
#[path = "alignment_transitions_tests.rs"]
mod transitions_tests;
