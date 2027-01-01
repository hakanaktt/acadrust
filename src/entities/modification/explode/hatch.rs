//! EXPLODE implementation for patterned HATCH entities.
//!
//! ACAD explodes a patterned hatch to the visible portions of its pattern,
//! rather than to the boundary edges.  The implementation below generates the
//! infinite pattern families, intersects them with the analytic hatch edges,
//! applies the hatch fill rule, and emits the clipped dashes as LINE/POINT
//! entities.  Solid and gradient hatches are intentionally atomic (ACAD
//! leaves those entities in the drawing when EXPLODE is invoked).

use std::f64::consts::TAU;

use crate::entities::hatch::{
    BoundaryEdge, BoundaryPath, EllipticArcEdge, Hatch, HatchStyleType, LineEdge,
    PolylineEdge, SplineEdge,
};
use super::inherit_common;
use crate::entities::{EntityType, Line, Point};
use crate::types::{Matrix3, Vector2, Vector3};

const EPS: f64 = 1.0e-9;
const INTERSECTION_EPS: f64 = 1.0e-7;

#[derive(Clone, Copy, Debug)]
struct Bounds {
    min: Vector2,
    max: Vector2,
}

impl Bounds {
    fn empty() -> Self {
        Self {
            min: Vector2::new(f64::INFINITY, f64::INFINITY),
            max: Vector2::new(f64::NEG_INFINITY, f64::NEG_INFINITY),
        }
    }

    fn add(&mut self, p: Vector2) {
        self.min.x = self.min.x.min(p.x);
        self.min.y = self.min.y.min(p.y);
        self.max.x = self.max.x.max(p.x);
        self.max.y = self.max.y.max(p.y);
    }

    fn valid(&self) -> bool {
        self.min.x.is_finite()
            && self.min.y.is_finite()
            && self.max.x.is_finite()
            && self.max.y.is_finite()
            && self.max.x >= self.min.x
            && self.max.y >= self.min.y
    }

    fn diagonal(&self) -> f64 {
        (self.max - self.min).length()
    }
}

#[derive(Clone, Debug)]
struct LoopGeometry {
    /// A polygonal representation used only for the point-in-loop test.
    polygon: Vec<Vector2>,
    /// The polygon's box, grown by the on-edge tolerance: a point outside it is outside the
    /// loop, so the test skips walking its edges (#1075).
    reach: [f64; 4],
}

impl LoopGeometry {
    fn new(polygon: Vec<Vector2>) -> Self {
        let reach = polygon.iter().fold(
            [f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY],
            |[x0, y0, x1, y1], p| [x0.min(p.x), y0.min(p.y), x1.max(p.x), y1.max(p.y)],
        );
        let reach = [
            reach[0] - INTERSECTION_EPS,
            reach[1] - INTERSECTION_EPS,
            reach[2] + INTERSECTION_EPS,
            reach[3] + INTERSECTION_EPS,
        ];
        Self { polygon, reach }
    }

    fn contains(&self, point: Vector2) -> bool {
        let [x0, y0, x1, y1] = self.reach;
        (x0..=x1).contains(&point.x) && (y0..=y1).contains(&point.y) && point_in_polygon(point, &self.polygon)
    }
}

/// Explode a patterned HATCH into visible pattern primitives.
///
/// This is `pub(super)` so the dispatch in `explode.rs` can remain the public
/// API.  A solid or gradient HATCH returns an empty vector, matching native
/// ACAD EXPLODE (the source object survives).
pub(super) fn explode_hatch(hatch: &Hatch) -> Vec<EntityType> {
    explode_hatch_bounded(hatch, MAX_HATCH_PATTERN_LINES).unwrap_or_default()
}

/// Most pattern lines (LINE and POINT parts) one patterned hatch explodes
/// into, after AutoCAD's `HPMAXLINES` default. A denser pattern (a tiny
/// pattern scale over a large boundary) is not generated at all: it would be
/// solid black at any zoom that shows it, and without a bound one hatch could
/// emit tens of millions of segments.
pub(crate) const MAX_HATCH_PATTERN_LINES: usize = 1_000_000;

/// [`explode_hatch`] with an explicit bound: `None` when the pattern needs
/// more than `max_parts` parts (checked before the scan lines are listed and
/// while they are walked, so nothing beyond the bound is built).
pub(crate) fn explode_hatch_bounded(hatch: &Hatch, max_parts: usize) -> Option<Vec<EntityType>> {
    if hatch.is_solid || hatch.gradient_color.enabled || hatch.pattern.lines.is_empty() {
        return Some(Vec::new());
    }

    let mut bounds = Bounds::empty();
    let loops: Vec<LoopGeometry> = hatch
        .paths
        .iter()
        .map(|path| {
            LoopGeometry::new(path_polygon(path, &mut bounds))
        })
        .filter(|l| l.polygon.len() >= 3)
        .collect();
    if loops.is_empty() || !bounds.valid() {
        return Some(Vec::new());
    }
    let parents = loop_parents(&loops);

    // DWG and DXF store the definition lines already rotated by
    // `pattern_angle`, scaled by `pattern_scale` and, for a double hatch,
    // with both families present (DXF 53/43-46/49 are the transformed
    // values; 52/41/77 only describe them).  `Hatch::set_pattern_angle` and
    // `set_pattern_scale` keep that invariant, so the lines are used as
    // stored here.
    // Spline edges are flattened once here: every scan line crosses them, and
    // evaluating the NURBS again per scan line made a long spline boundary
    // cost (scan lines x spans) evaluations.
    let splines = spline_polylines(hatch);
    let mut result = Vec::new();
    for line in &hatch.pattern.lines {
        let dash_lengths: Vec<f64> = line
            .dash_lengths
            .iter()
            .copied()
            .filter(|d| d.is_finite())
            .collect();
        if !line.angle.is_finite() {
            continue;
        }
        let dir = Vector2::new(line.angle.cos(), line.angle.sin()).normalize();
        if dir.length_squared() < EPS {
            continue;
        }
        let mut offset = line.offset;
        if offset.length_squared() < EPS {
            // A zero offset is legal for a single definition line.  Avoid an
            // unbounded loop while preserving that one line.
            offset = Vector2::ZERO;
        }
        let origin = line.base_point;
        let line_count = line_indices(origin, offset, dir, &bounds, max_parts)?;
        for index in line_count {
            let p = origin + offset * index as f64;
            let intersections = line_intersections(hatch, &splines, p, dir);
            if intersections.len() < 2 {
                continue;
            }
            for pair in intersections.windows(2) {
                let (ta, tb) = (pair[0], pair[1]);
                if tb - ta <= INTERSECTION_EPS {
                    continue;
                }
                let mid = p + dir * ((ta + tb) * 0.5);
                if !inside_fill(mid, &loops, &parents, hatch.style) {
                    continue;
                }
                if dash_lengths.is_empty() {
                    emit_line(
                        &mut result,
                        p + dir * ta,
                        p + dir * tb,
                        hatch,
                        &normal_basis(hatch.normal),
                    );
                } else {
                    emit_dashes(&mut result, p, dir, ta, tb, &dash_lengths, hatch, max_parts);
                }
                if result.len() > max_parts {
                    return None;
                }
            }
        }
    }
    Some(result)
}

fn normal_basis(normal: Vector3) -> Matrix3 {
    Matrix3::arbitrary_axis(if normal.length() > EPS {
        normal.normalize()
    } else {
        Vector3::UNIT_Z
    })
}

/// Scan line indices, or `None` when there would be more than `max_lines`.
///
/// Line `k` of a family runs through `origin + k * offset` along `dir`. The
/// offset may slide along the line as well as across it (brick and stair
/// patterns, any definition whose file offset has a non-zero delta-x), so
/// the lines are counted across `dir`: only the part of the offset normal to
/// the line spaces them.
fn line_indices(
    origin: Vector2,
    offset: Vector2,
    dir: Vector2,
    bounds: &Bounds,
    max_lines: usize,
) -> Option<Vec<i64>> {
    let normal = Vector2::new(-dir.y, dir.x);
    let signed_spacing = offset.dot(&normal);
    if offset.length_squared() < EPS || signed_spacing.abs() <= EPS * offset.length().max(1.0) {
        // Every line of the family is the same line.
        return Some(vec![0]);
    }
    // The projection of the boundary extents across the lines gives a
    // tighter range than an arbitrary world-size cap.
    let corners = [
        bounds.min,
        Vector2::new(bounds.max.x, bounds.min.y),
        bounds.max,
        Vector2::new(bounds.min.x, bounds.max.y),
    ];
    let mut lo = f64::INFINITY;
    let mut hi = f64::NEG_INFINITY;
    for c in corners {
        let index = (c - origin).dot(&normal) / signed_spacing;
        lo = lo.min(index);
        hi = hi.max(index);
    }
    let spacing = signed_spacing.abs();
    let first = lo.floor() - 2.0;
    let last = hi.ceil() + 2.0;
    // The indices count from the definition line's base point, which may lie
    // far away from the boundary, so bound the number of lines rather than
    // the index itself.  Degenerate or malformed offsets still produce a
    // finite result.
    let cap = (bounds.diagonal().max(1.0) / spacing).ceil() + 8.0;
    if !(first.is_finite() && last.is_finite() && last - first <= cap) {
        return Some(Vec::new());
    }
    if last - first > max_lines as f64 {
        return None;
    }
    // ACAD walks the visible scan lines from the positive offset side
    // toward the negative side (the order is observable in the generated
    // entity handles), so preserve that deterministic ordering.
    Some((first as i64..=last as i64).rev().collect())
}

fn emit_line(result: &mut Vec<EntityType>, a: Vector2, b: Vector2, hatch: &Hatch, basis: &Matrix3) {
    if a.distance(&b) <= EPS {
        result.push(EntityType::Point(Point {
            common: inherit_common(&hatch.common),
            location: *basis * Vector3::new(a.x, a.y, hatch.elevation),
            thickness: 0.0,
            normal: hatch.normal,
            x_axis_angle: 0.0,
        }));
    } else {
        result.push(EntityType::Line(Line {
            common: inherit_common(&hatch.common),
            start: *basis * Vector3::new(a.x, a.y, hatch.elevation),
            end: *basis * Vector3::new(b.x, b.y, hatch.elevation),
            thickness: 0.0,
            normal: hatch.normal,
        }));
    }
}

#[expect(clippy::too_many_arguments, reason = "the output list, one pattern line's span and dash lengths, and the hatch the dashes inherit from")]
fn emit_dashes(
    result: &mut Vec<EntityType>,
    origin: Vector2,
    dir: Vector2,
    ta: f64,
    tb: f64,
    dashes: &[f64],
    hatch: &Hatch,
    max_parts: usize,
) {
    let total: f64 = dashes.iter().map(|d| d.abs()).sum();
    if total <= EPS {
        emit_line(
            result,
            origin + dir * ta,
            origin + dir * tb,
            hatch,
            &normal_basis(hatch.normal),
        );
        return;
    }
    let mut t = ta;
    // DXF dash phase is measured from the definition line base point.  Find
    // the active element at ta, then advance element by element to tb.
    let mut phase = ta.rem_euclid(total);
    let mut element = 0usize;
    while element + 1 < dashes.len() && phase >= dashes[element].abs() - EPS {
        phase -= dashes[element].abs();
        element += 1;
    }
    let mut remaining = (dashes[element].abs() - phase).max(0.0);
    // Stops just past `max_parts`; the caller then gives the hatch up.
    while t < tb - EPS && result.len() <= max_parts {
        let end = t + remaining;
        let next = end.min(tb);
        let value = dashes[element];
        if value > EPS {
            let basis = normal_basis(hatch.normal);
            emit_line(result, origin + dir * t, origin + dir * next, hatch, &basis);
        }
        if end > tb + EPS {
            // The element runs past the boundary: whatever follows it (a dot
            // in particular) lies outside.
            break;
        }
        t = next;
        element = (element + 1) % dashes.len();
        remaining = dashes[element].abs();
        if remaining <= EPS {
            // A zero dash is a dot at the current location.  Emit exactly one
            // POINT and advance to the following pattern element.
            if dashes[element].abs() <= EPS && dashes[element] >= 0.0 {
                let basis = normal_basis(hatch.normal);
                emit_line(result, origin + dir * t, origin + dir * t, hatch, &basis);
            }
            element = (element + 1) % dashes.len();
            remaining = dashes[element].abs();
        }
    }
}

fn path_polygon(path: &BoundaryPath, bounds: &mut Bounds) -> Vec<Vector2> {
    let mut polygon = Vec::new();
    for edge in &path.edges {
        let samples = edge_samples(edge);
        for p in samples {
            bounds.add(p);
            if polygon
                .last()
                .is_none_or(|q: &Vector2| q.distance(&p) > 1e-8)
            {
                polygon.push(p);
            }
        }
    }
    if polygon.len() > 1 && polygon[0].distance(polygon.last().unwrap()) <= 1e-8 {
        polygon.pop();
    }
    polygon
}

fn edge_samples(edge: &BoundaryEdge) -> Vec<Vector2> {
    match edge {
        BoundaryEdge::Line(e) => vec![e.start, e.end],
        BoundaryEdge::CircularArc(e) => {
            let (start, end) = if e.counter_clockwise {
                (e.start_angle, e.end_angle)
            } else {
                (-e.start_angle, -e.end_angle)
            };
            let sweep = oriented_sweep(start, end, e.counter_clockwise);
            let n = ((sweep.abs() * 16.0).ceil() as usize).clamp(4, 96);
            (0..=n)
                .map(|i| {
                    let a = start
                        + if e.counter_clockwise { 1.0 } else { -1.0 } * sweep.abs() * i as f64
                            / n as f64;
                    e.center + Vector2::new(e.radius * a.cos(), e.radius * a.sin())
                })
                .collect()
        }
        BoundaryEdge::EllipticArc(e) => {
            let (start, end) = if e.counter_clockwise {
                (e.start_angle, e.end_angle)
            } else {
                (-e.start_angle, -e.end_angle)
            };
            let sweep = oriented_sweep(start, end, e.counter_clockwise);
            let n = ((sweep.abs() * 16.0).ceil() as usize).clamp(8, 128);
            let major = e.major_axis_endpoint;
            let a = major.length();
            let ux = if a > EPS { major / a } else { Vector2::UNIT_X };
            let uy = Vector2::new(-ux.y, ux.x);
            (0..=n)
                .map(|i| {
                    let t = start
                        + if e.counter_clockwise { 1.0 } else { -1.0 } * sweep.abs() * i as f64
                            / n as f64;
                    e.center + ux * (a * t.cos()) + uy * (a * e.minor_axis_ratio * t.sin())
                })
                .collect()
        }
        BoundaryEdge::Spline(e) => spline_samples(e),
        BoundaryEdge::Polyline(e) => polyline_samples(e),
    }
}

fn polyline_samples(e: &PolylineEdge) -> Vec<Vector2> {
    if e.vertices.is_empty() {
        return Vec::new();
    }
    let mut out = Vec::new();
    let count = if e.is_closed {
        e.vertices.len()
    } else {
        e.vertices.len().saturating_sub(1)
    };
    for i in 0..count {
        let a = e.vertices[i];
        let b = e.vertices[(i + 1) % e.vertices.len()];
        let bulge = a.z;
        if bulge.abs() <= EPS {
            out.push(Vector2::new(a.x, a.y));
            if i + 1 == count {
                out.push(Vector2::new(b.x, b.y));
            }
        } else {
            let (center, radius, start, end, ccw) = bulge_arc(a, b, bulge);
            let sweep = oriented_sweep(start, end, ccw);
            let n = ((sweep.abs() * 16.0).ceil() as usize).clamp(4, 96);
            for j in 0..=n {
                let t = start + if ccw { 1.0 } else { -1.0 } * sweep.abs() * j as f64 / n as f64;
                let p = center + Vector2::new(radius * t.cos(), radius * t.sin());
                if out.last().is_none_or(|q: &Vector2| q.distance(&p) > 1e-8) {
                    out.push(p);
                }
            }
        }
    }
    out
}

fn spline_samples(e: &SplineEdge) -> Vec<Vector2> {
    if e.control_points.len() >= 2 {
        let cps: Vec<Vector3> = e
            .control_points
            .iter()
            .map(|p| Vector3::new(p.x, p.y, 0.0))
            .collect();
        let weights: Vec<f64> = if e.rational {
            e.control_points.iter().map(|p| p.z).collect()
        } else {
            vec![1.0; cps.len()]
        };
        let degree = usize::try_from(e.degree).unwrap_or(3).max(1);
        let points = eval_nurbs(degree, &cps, &weights, &e.knots, 32);
        points.into_iter().map(|p| Vector2::new(p.x, p.y)).collect()
    } else {
        e.fit_points.clone()
    }
}

fn eval_nurbs(
    degree: usize,
    cps: &[Vector3],
    weights: &[f64],
    knots_in: &[f64],
    per_span: usize,
) -> Vec<Vector3> {
    let n = cps.len();
    if n < 2 {
        return cps.to_vec();
    }
    let p = degree.min(n - 1).max(1);
    let knots: Vec<f64> =
        if knots_in.len() == n + p + 1 && knots_in.windows(2).all(|w| w[1] >= w[0]) {
            knots_in.to_vec()
        } else {
            let inner = n - p;
            (0..n + p + 1)
                .map(|i| {
                    if i <= p {
                        0.0
                    } else if i >= n {
                        1.0
                    } else {
                        (i - p) as f64 / inner as f64
                    }
                })
                .collect()
        };
    let hom: Vec<[f64; 4]> = cps
        .iter()
        .enumerate()
        .map(|(i, c)| {
            let w = weights.get(i).copied().unwrap_or(1.0).max(EPS);
            [c.x * w, c.y * w, c.z * w, w]
        })
        .collect();
    let eval = |u: f64, k: usize| {
        let mut d: Vec<[f64; 4]> = (0..=p).map(|j| hom[j + k - p]).collect();
        for r in 1..=p {
            for j in (r..=p).rev() {
                let i = j + k - p;
                let den = knots[i + p + 1 - r] - knots[i];
                let alpha = if den.abs() <= EPS {
                    0.0
                } else {
                    (u - knots[i]) / den
                };
                let (prev, cur) = (d[j - 1], d[j]);
                d[j] = std::array::from_fn(|c| (1.0 - alpha) * prev[c] + alpha * cur[c]);
            }
        }
        let w = if d[p][3].abs() <= EPS { 1.0 } else { d[p][3] };
        Vector3::new(d[p][0] / w, d[p][1] / w, d[p][2] / w)
    };
    let mut out = Vec::new();
    for k in p..n {
        if knots[k + 1] - knots[k] <= EPS {
            continue;
        }
        let first = if out.is_empty() { 0 } else { 1 };
        for i in first..=per_span.max(1) {
            let u = knots[k] + (knots[k + 1] - knots[k]) * i as f64 / per_span.max(1) as f64;
            out.push(eval(u, k));
        }
    }
    out
}

fn oriented_sweep(start: f64, end: f64, ccw: bool) -> f64 {
    let mut d = if ccw { end - start } else { start - end };
    while d < 0.0 {
        d += TAU;
    }
    while d >= TAU {
        d -= TAU;
    }
    if d.abs() <= EPS && (end - start).abs() > EPS {
        TAU
    } else {
        d
    }
}

fn angle_on_arc(theta: f64, start: f64, end: f64, ccw: bool) -> bool {
    let sweep = oriented_sweep(start, end, ccw);
    let from = if ccw { theta - start } else { start - theta };
    let mut d = from % TAU;
    if d < 0.0 {
        d += TAU;
    }
    d <= sweep + INTERSECTION_EPS
}

/// Segments per bounding box of a [`SampledSpline`].
const SPLINE_CHUNK: usize = 32;

/// A spline edge flattened once, with one bounding box per run of
/// [`SPLINE_CHUNK`] segments so a scan line skips the runs it cannot cross.
struct SampledSpline {
    points: Vec<Vector2>,
    chunks: Vec<Bounds>,
}

impl SampledSpline {
    fn new(points: Vec<Vector2>) -> Self {
        let chunks = (0..points.len().saturating_sub(1))
            .step_by(SPLINE_CHUNK)
            .map(|start| {
                let mut bounds = Bounds::empty();
                for p in &points[start..(start + SPLINE_CHUNK + 1).min(points.len())] {
                    bounds.add(*p);
                }
                bounds
            })
            .collect();
        Self { points, chunks }
    }
}

/// Sampled spline edges, in boundary order (paths, then edges).
fn spline_polylines(hatch: &Hatch) -> Vec<SampledSpline> {
    hatch
        .paths
        .iter()
        .flat_map(|path| path.edges.iter())
        .filter_map(|edge| match edge {
            BoundaryEdge::Spline(e) => Some(SampledSpline::new(spline_samples(e))),
            _ => None,
        })
        .collect()
}

/// `splines` holds [`spline_polylines`] of the same hatch.
fn line_intersections(
    hatch: &Hatch,
    splines: &[SampledSpline],
    p: Vector2,
    d: Vector2,
) -> Vec<f64> {
    let mut out = Vec::new();
    let mut splines = splines.iter();
    for path in &hatch.paths {
        for edge in &path.edges {
            match edge {
                BoundaryEdge::Line(e) => intersect_line_segment(p, d, e, &mut out),
                BoundaryEdge::CircularArc(e) => {
                    let (start, end) = if e.counter_clockwise {
                        (e.start_angle, e.end_angle)
                    } else {
                        (-e.start_angle, -e.end_angle)
                    };
                    intersect_circle_arc(
                        p,
                        d,
                        e.center,
                        e.radius,
                        start,
                        end,
                        e.counter_clockwise,
                        &mut out,
                    );
                }
                BoundaryEdge::EllipticArc(e) => {
                    let (start, end) = if e.counter_clockwise {
                        (e.start_angle, e.end_angle)
                    } else {
                        (-e.start_angle, -e.end_angle)
                    };
                    intersect_ellipse_arc(p, d, e, start, end, &mut out);
                }
                BoundaryEdge::Polyline(e) => intersect_polyline(p, d, e, &mut out),
                BoundaryEdge::Spline(_) => {
                    if let Some(spline) = splines.next() {
                        intersect_sampled_spline(p, d, spline, &mut out);
                    }
                }
            }
        }
    }
    out.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    out.dedup_by(|a, b| (*a - *b).abs() <= INTERSECTION_EPS);
    out
}

fn intersect_line_segment(p: Vector2, d: Vector2, e: &LineEdge, out: &mut Vec<f64>) {
    let v = e.end - e.start;
    let den = d.cross(&v);
    if den.abs() <= EPS {
        return;
    }
    let q = e.start - p;
    let t = q.cross(&v) / den;
    let u = q.cross(&d) / den;
    if (-INTERSECTION_EPS..=1.0 + INTERSECTION_EPS).contains(&u) {
        out.push(t);
    }
}

#[expect(clippy::too_many_arguments, reason = "one argument per parameter of the ray and the arc it intersects, plus the output list")]
fn intersect_circle_arc(
    p: Vector2,
    d: Vector2,
    center: Vector2,
    radius: f64,
    start: f64,
    end: f64,
    counter_clockwise: bool,
    out: &mut Vec<f64>,
) {
    let q = p - center;
    let b = 2.0 * q.dot(&d);
    let c = q.dot(&q) - radius * radius;
    let disc = b * b - 4.0 * c;
    if disc < -EPS {
        return;
    }
    let root = disc.max(0.0).sqrt();
    for t in [(-b - root) * 0.5, (-b + root) * 0.5] {
        let point = p + d * t;
        let theta = (point.y - center.y).atan2(point.x - center.x);
        if angle_on_arc(theta, start, end, counter_clockwise) {
            out.push(t);
        }
    }
}

fn intersect_ellipse_arc(
    p: Vector2,
    d: Vector2,
    e: &EllipticArcEdge,
    start: f64,
    end: f64,
    out: &mut Vec<f64>,
) {
    let a = e.major_axis_endpoint.length();
    let b = a * e.minor_axis_ratio.abs();
    if a <= EPS || b <= EPS {
        return;
    }
    let ux = e.major_axis_endpoint / a;
    let uy = Vector2::new(-ux.y, ux.x);
    let q = p - e.center;
    let x0 = q.dot(&ux);
    let y0 = q.dot(&uy);
    let dx = d.dot(&ux);
    let dy = d.dot(&uy);
    let aa = dx * dx / (a * a) + dy * dy / (b * b);
    let bb = 2.0 * (x0 * dx / (a * a) + y0 * dy / (b * b));
    let cc = x0 * x0 / (a * a) + y0 * y0 / (b * b) - 1.0;
    let disc = bb * bb - 4.0 * aa * cc;
    if disc < -EPS || aa.abs() <= EPS {
        return;
    }
    let root = disc.max(0.0).sqrt();
    for t in [(-bb - root) / (2.0 * aa), (-bb + root) / (2.0 * aa)] {
        let point = p + d * t;
        let q = point - e.center;
        let theta = (q.dot(&uy) / b).atan2(q.dot(&ux) / a);
        if angle_on_arc(theta, start, end, e.counter_clockwise) {
            out.push(t);
        }
    }
}

fn intersect_polyline(p: Vector2, d: Vector2, e: &PolylineEdge, out: &mut Vec<f64>) {
    let count = if e.is_closed {
        e.vertices.len()
    } else {
        e.vertices.len().saturating_sub(1)
    };
    for i in 0..count {
        let a = e.vertices[i];
        let b = e.vertices[(i + 1) % e.vertices.len()];
        if a.z.abs() <= EPS {
            intersect_line_segment(
                p,
                d,
                &LineEdge {
                    start: Vector2::new(a.x, a.y),
                    end: Vector2::new(b.x, b.y),
                },
                out,
            );
        } else {
            let (center, radius, start, end, ccw) = bulge_arc(a, b, a.z);
            intersect_circle_arc(p, d, center, radius, start, end, ccw, out);
        }
    }
}

fn intersect_sampled_spline(p: Vector2, d: Vector2, spline: &SampledSpline, out: &mut Vec<f64>) {
    for (index, bounds) in spline.chunks.iter().enumerate() {
        // All four corners strictly on one side: the line misses this run.
        let sides = [
            bounds.min,
            Vector2::new(bounds.max.x, bounds.min.y),
            bounds.max,
            Vector2::new(bounds.min.x, bounds.max.y),
        ]
        .map(|corner| d.cross(&(corner - p)));
        if sides.iter().all(|s| *s > INTERSECTION_EPS)
            || sides.iter().all(|s| *s < -INTERSECTION_EPS)
        {
            continue;
        }
        let start = index * SPLINE_CHUNK;
        let end = (start + SPLINE_CHUNK + 1).min(spline.points.len());
        for pair in spline.points[start..end].windows(2) {
            intersect_line_segment(
                p,
                d,
                &LineEdge {
                    start: pair[0],
                    end: pair[1],
                },
                out,
            );
        }
    }
}

fn bulge_arc(
    a: Vector3,
    b: Vector3,
    bulge: f64,
) -> (Vector2, f64, f64, f64, bool) {
    let p1 = Vector2::new(a.x, a.y);
    let p2 = Vector2::new(b.x, b.y);
    let chord = p2 - p1;
    let d = chord.length().max(EPS);
    let theta = 4.0 * bulge.atan();
    let radius = d * (1.0 + bulge * bulge) / (4.0 * bulge.abs().max(EPS));
    let mid = (p1 + p2) * 0.5;
    let perp = Vector2::new(-chord.y / d, chord.x / d);
    let center = mid + perp * (d * (1.0 - bulge * bulge) / (4.0 * bulge));
    let s = (p1 - center).y.atan2((p1 - center).x);
    let e = (p2 - center).y.atan2((p2 - center).x);
    (center, radius, s, e, theta > 0.0)
}

/// Nesting of the loops, as the solid fill computes it: the parent of a loop
/// is the smallest loop that contains its first vertex.
fn loop_parents(loops: &[LoopGeometry]) -> Vec<Option<usize>> {
    let area = |l: &LoopGeometry| {
        l.polygon
            .iter()
            .zip(l.polygon.iter().cycle().skip(1))
            .take(l.polygon.len())
            .map(|(a, b)| a.cross(b))
            .sum::<f64>()
            .abs()
            * 0.5
    };
    let areas: Vec<f64> = loops.iter().map(area).collect();
    let samples: Vec<Vector2> = loops.iter().map(|l| l.polygon[0]).collect();
    loops_around(&samples, loops)
        .into_iter()
        .enumerate()
        .map(|(index, around)| {
            around
                .into_iter()
                .filter(|&other| other != index)
                .min_by(|&a, &b| areas[a].partial_cmp(&areas[b]).unwrap_or(std::cmp::Ordering::Equal))
        })
        .collect()
}

/// The loops that contain each of `points`, lowest index first.
///
/// The points are taken in their order along the wider side of the hatch, with only the loops
/// at hand that reach that far: testing every loop against every point took the square of their
/// number (#2080).
fn loops_around(points: &[Vector2], loops: &[LoopGeometry]) -> Vec<Vec<usize>> {
    let mut whole = Bounds::empty();
    for l in loops {
        whole.add(Vector2::new(l.reach[0], l.reach[1]));
        whole.add(Vector2::new(l.reach[2], l.reach[3]));
    }
    let axis = usize::from(whole.max.y - whole.min.y > whole.max.x - whole.min.x);
    let along = |p: usize| if axis == 0 { points[p].x } else { points[p].y };
    let mut order: Vec<usize> = (0..points.len()).collect();
    order.sort_by(|&a, &b| along(a).total_cmp(&along(b)));
    let mut waiting: Vec<usize> = (0..loops.len()).collect();
    waiting.sort_by(|&a, &b| loops[a].reach[axis].total_cmp(&loops[b].reach[axis]));
    let mut waiting = waiting.into_iter().peekable();
    let mut open: Vec<usize> = Vec::new();
    let mut around = vec![Vec::new(); points.len()];
    for p in order {
        let at = along(p);
        while let Some(l) = waiting.next_if(|&l| loops[l].reach[axis] <= at) {
            open.push(l);
        }
        open.retain(|&l| loops[l].reach[axis + 2] >= at);
        around[p] = open.iter().copied().filter(|&l| loops[l].contains(points[p])).collect();
        around[p].sort_unstable();
    }
    around
}

fn inside_fill(point: Vector2, loops: &[LoopGeometry], parents: &[Option<usize>], style: HatchStyleType) -> bool {
    let contains: Vec<bool> = loops
        .iter()
        .map(|l| l.contains(point))
        .collect();
    match style {
        HatchStyleType::Ignore => contains.iter().any(|v| *v),
        // OUTER fills every outermost area and stops at its first island,
        // with the nesting of the solid fill of the same hatch: inside an
        // outermost loop and inside none of its islands.
        HatchStyleType::Outer => (0..loops.len()).any(|outer| {
            parents[outer].is_none()
                && contains[outer]
                && !(0..loops.len()).any(|island| parents[island] == Some(outer) && contains[island])
        }),
        HatchStyleType::Normal => contains.into_iter().filter(|v| *v).count() % 2 == 1,
    }
}

fn point_in_polygon(point: Vector2, poly: &[Vector2]) -> bool {
    let mut inside = false;
    for i in 0..poly.len() {
        let a = poly[i];
        let b = poly[(i + 1) % poly.len()];
        // The distance only where the point is within reach of the edge's box.
        if point.x >= a.x.min(b.x) - INTERSECTION_EPS
            && point.x <= a.x.max(b.x) + INTERSECTION_EPS
            && point.y >= a.y.min(b.y) - INTERSECTION_EPS
            && point.y <= a.y.max(b.y) + INTERSECTION_EPS
            && point_segment_distance(point, a, b) <= INTERSECTION_EPS
        {
            return true;
        }
        if (a.y > point.y) != (b.y > point.y) {
            let x = (b.x - a.x) * (point.y - a.y) / (b.y - a.y) + a.x;
            if point.x < x {
                inside = !inside;
            }
        }
    }
    inside
}

fn point_segment_distance(p: Vector2, a: Vector2, b: Vector2) -> f64 {
    let v = b - a;
    let t = ((p - a).dot(&v) / v.length_squared().max(EPS)).clamp(0.0, 1.0);
    p.distance(&(a + v * t))
}

// ── area ─────────────────────────────────────────────────────────────────────

/// The filled area of a hatch, as its `Area` property reports it: each loop's
/// exact area (arcs and elliptic arcs integrated, splines finely sampled),
/// with islands subtracted according to the hatch style.
pub(crate) fn hatch_area(hatch: &Hatch) -> Option<f64> {
    let (areas, loops): (Vec<f64>, Vec<LoopGeometry>) = hatch
        .paths
        .iter()
        .filter_map(|path| {
            let polygon = path_polygon(path, &mut Bounds::empty());
            (polygon.len() >= 3).then(|| (loop_area(path).abs(), LoopGeometry::new(polygon)))
        })
        .unzip();
    if loops.is_empty() {
        return None;
    }
    // A loop lies inside another when a point well inside it does: neighbouring loops that
    // share an edge overlap only along it, so a corner can fall a drafting tolerance inside
    // the other loop.
    let insides: Vec<Vector2> = loops.iter().map(|l| interior_point(&l.polygon)).collect();
    let total = loops_around(&insides, &loops)
        .into_iter()
        .zip(&areas)
        .map(|(around, area)| {
            // The loop itself is not larger than itself.
            let depth = around.into_iter().filter(|&outer| areas[outer] > *area).count();
            let sign = match (hatch.style, depth) {
                (_, 0) => 1.0,
                (HatchStyleType::Ignore, _) => 0.0,
                (HatchStyleType::Outer, d) if d > 1 => 0.0,
                (_, d) if d % 2 == 1 => -1.0,
                _ => 1.0,
            };
            sign * area
        })
        .sum::<f64>();
    total.is_finite().then_some(total.max(0.0))
}

/// Signed area enclosed by a boundary loop (counter-clockwise positive), by
/// Green's theorem over its edges; a gap between consecutive edges closes
/// with a straight segment.
fn loop_area(path: &BoundaryPath) -> f64 {
    let mut twice = 0.0;
    let mut ends: Vec<(Vector2, Vector2)> = Vec::new();
    for edge in &path.edges {
        let Some((integral, start, end)) = edge_integral(edge) else {
            continue;
        };
        twice += integral;
        ends.push((start, end));
    }
    for i in 0..ends.len() {
        twice += ends[i].1.cross(&ends[(i + 1) % ends.len()].0);
    }
    twice / 2.0
}

/// `∮ x dy − y dx` along one edge, with the edge's start and end points.
fn edge_integral(edge: &BoundaryEdge) -> Option<(f64, Vector2, Vector2)> {
    // The parameter range an arc edge runs over, in its direction of travel.
    let range = |start: f64, end: f64, ccw: bool| {
        if ccw {
            (start, start + oriented_sweep(start, end, true))
        } else {
            (-start, -start - oriented_sweep(-start, -end, false))
        }
    };
    Some(match edge {
        BoundaryEdge::Line(e) => (e.start.cross(&e.end), e.start, e.end),
        BoundaryEdge::CircularArc(e) => {
            let (a, b) = range(e.start_angle, e.end_angle, e.counter_clockwise);
            let (c, r) = (e.center, e.radius);
            let at = |t: f64| c + Vector2::new(r * t.cos(), r * t.sin());
            let integral =
                r * r * (b - a) + r * c.x * (b.sin() - a.sin()) - r * c.y * (b.cos() - a.cos());
            (integral, at(a), at(b))
        }
        BoundaryEdge::EllipticArc(e) => {
            let (a, b) = range(e.start_angle, e.end_angle, e.counter_clockwise);
            let (c, major) = (e.center, e.major_axis_endpoint);
            let minor = Vector2::new(-major.y, major.x) * e.minor_axis_ratio;
            let at = |t: f64| c + major * t.cos() + minor * t.sin();
            let integral = major.cross(&minor) * (b - a)
                + c.cross(&major) * (b.cos() - a.cos())
                + c.cross(&minor) * (b.sin() - a.sin());
            (integral, at(a), at(b))
        }
        BoundaryEdge::Polyline(e) => {
            let v = &e.vertices;
            let first = v.first()?;
            let segments = if e.is_closed { v.len() } else { v.len() - 1 };
            let integral = (0..segments)
                .map(|i| {
                    let (p, q) = (v[i], v[(i + 1) % v.len()]);
                    let chord = Vector2::new(p.x, p.y).cross(&Vector2::new(q.x, q.y));
                    let theta = 4.0 * p.z.atan();
                    let half_sin = (theta / 2.0).sin();
                    if half_sin.abs() < EPS {
                        return chord;
                    }
                    let r = ((q.x - p.x).hypot(q.y - p.y)) / (2.0 * half_sin.abs());
                    chord + r * r * (theta - theta.sin())
                })
                .sum::<f64>();
            let last = if e.is_closed { first } else { v.last()? };
            (
                integral,
                Vector2::new(first.x, first.y),
                Vector2::new(last.x, last.y),
            )
        }
        BoundaryEdge::Spline(e) => {
            let points: Vec<Vector2> = if e.control_points.len() >= 2 {
                let cps: Vec<Vector3> = e
                    .control_points
                    .iter()
                    .map(|p| Vector3::new(p.x, p.y, 0.0))
                    .collect();
                let weights: Vec<f64> = if e.rational {
                    e.control_points.iter().map(|p| p.z).collect()
                } else {
                    vec![1.0; cps.len()]
                };
                let degree = usize::try_from(e.degree).unwrap_or(3).max(1);
                eval_nurbs(degree, &cps, &weights, &e.knots, 256)
                    .into_iter()
                    .map(|p| Vector2::new(p.x, p.y))
                    .collect()
            } else {
                e.fit_points.clone()
            };
            let integral = points.windows(2).map(|w| w[0].cross(&w[1])).sum::<f64>();
            (integral, *points.first()?, *points.last()?)
        }
    })
}

/// The middle of the widest span of `poly` along the horizontal line through
/// the middle of its bounding box.
fn interior_point(poly: &[Vector2]) -> Vector2 {
    let (lo, hi) = poly
        .iter()
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), p| {
            (lo.min(p.y), hi.max(p.y))
        });
    let y = (lo + hi) / 2.0;
    let mut xs: Vec<f64> = (0..poly.len())
        .filter_map(|i| {
            let (a, b) = (poly[i], poly[(i + 1) % poly.len()]);
            ((a.y > y) != (b.y > y)).then_some(a.x + (b.x - a.x) * (y - a.y) / (b.y - a.y))
        })
        .collect();
    xs.sort_by(f64::total_cmp);
    xs.as_chunks::<2>().0.iter()
        .max_by(|a, b| (a[1] - a[0]).total_cmp(&(b[1] - b[0])))
        .map_or(poly[0], |span| Vector2::new((span[0] + span[1]) / 2.0, y))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::entities::hatch::{BoundaryPathFlags, HatchPattern, HatchPatternLine};

    fn square_hatch() -> Hatch {
        square_hatch_at(0.0)
    }

    /// A 10 x 10 square hatch with its lower left corner at (`at`, `at`).
    fn square_hatch_at(at: f64) -> Hatch {
        let mut h = Hatch::with_pattern(HatchPattern::new("TEST"));
        let mut p = BoundaryPath::with_flags(BoundaryPathFlags::EXTERNAL);
        for (a, b) in [
            ((0.0, 0.0), (10.0, 0.0)),
            ((10.0, 0.0), (10.0, 10.0)),
            ((10.0, 10.0), (0.0, 10.0)),
            ((0.0, 10.0), (0.0, 0.0)),
        ] {
            p.add_edge(BoundaryEdge::Line(LineEdge {
                start: Vector2::new(a.0 + at, a.1 + at),
                end: Vector2::new(b.0 + at, b.1 + at),
            }));
        }
        h.add_path(p);
        h
    }

    fn lines(parts: &[EntityType]) -> Vec<&Line> {
        parts
            .iter()
            .map(|e| match e {
                EntityType::Line(line) => line,
                _ => panic!("expected only LINEs"),
            })
            .collect()
    }

    /// Separate, nested and overlapping loops: the sweep finds for each point the loops that a
    /// test of every loop finds, whichever way the hatch is the longer.
    #[test]
    fn loops_around_are_the_ones_every_loop_gives() {
        let mut state = 0x2545_f491_4f6c_dd1du64;
        let mut next = || {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            (state >> 11) as f64 / (1u64 << 53) as f64
        };
        for (wide, high) in [(1000.0, 50.0), (50.0, 1000.0)] {
            let loops: Vec<LoopGeometry> = (0..300)
                .map(|_| {
                    let (x, y) = ((next() * wide).floor(), (next() * high).floor());
                    let size = 1.0 + (next().powi(4) * 200.0).floor();
                    LoopGeometry::new(vec![
                        Vector2::new(x, y),
                        Vector2::new(x + size, y),
                        Vector2::new(x + size, y + size),
                        Vector2::new(x, y + size),
                    ])
                })
                .collect();
            // Corners touch other loops; middles do not.
            for points in [
                loops.iter().map(|l| l.polygon[0]).collect::<Vec<_>>(),
                loops.iter().map(|l| interior_point(&l.polygon)).collect(),
            ] {
                let every: Vec<Vec<usize>> = points
                    .iter()
                    .map(|&p| (0..loops.len()).filter(|&l| point_in_polygon(p, &loops[l].polygon)).collect())
                    .collect();
                assert_eq!(loops_around(&points, &loops), every);
            }
        }
    }

    #[test]
    fn solid_and_gradient_hatches_are_atomic() {
        let mut h = square_hatch();
        h.is_solid = true;
        assert!(explode_hatch(&h).is_empty());
        h.is_solid = false;
        h.gradient_color.enabled = true;
        assert!(explode_hatch(&h).is_empty());
    }

    #[test]
    fn diagonal_pattern_is_clipped_to_square() {
        let mut h = square_hatch();
        h.pattern.lines.push(HatchPatternLine {
            angle: std::f64::consts::FRAC_PI_4,
            base_point: Vector2::ZERO,
            offset: Vector2::new(-2.24506, 2.24506),
            dash_lengths: Vec::new(),
        });
        let parts = explode_hatch(&h);
        assert_eq!(parts.len(), 5);
        for part in parts {
            match part {
                EntityType::Line(line) => {
                    assert!(line.start.x >= -1e-7 && line.start.x <= 10.0 + 1e-7);
                    assert!(line.end.x >= -1e-7 && line.end.x <= 10.0 + 1e-7);
                    assert!(line.start.y >= -1e-7 && line.start.y <= 10.0 + 1e-7);
                    assert!(line.end.y >= -1e-7 && line.end.y <= 10.0 + 1e-7);
                }
                _ => panic!("patterned square should emit LINEs"),
            }
        }
    }

    #[test]
    fn normal_style_excludes_island_and_zero_dash_emits_point() {
        let mut h = square_hatch();
        let mut island = BoundaryPath::new();
        for (a, b) in [
            ((3.0, 3.0), (7.0, 3.0)),
            ((7.0, 3.0), (7.0, 7.0)),
            ((7.0, 7.0), (3.0, 7.0)),
            ((3.0, 7.0), (3.0, 3.0)),
        ] {
            island.add_edge(BoundaryEdge::Line(LineEdge {
                start: Vector2::new(a.0, a.1),
                end: Vector2::new(b.0, b.1),
            }));
        }
        h.add_path(island);
        h.pattern.lines.push(HatchPatternLine {
            angle: 0.0,
            base_point: Vector2::ZERO,
            offset: Vector2::new(0.0, 2.0),
            dash_lengths: vec![0.0, -1.0],
        });
        let parts = explode_hatch(&h);
        assert!(parts.iter().any(|e| matches!(e, EntityType::Point(_))));
        // A line at y=5 is split around the island; no emitted LINE may have
        // both endpoints strictly inside it.
        for part in parts {
            if let EntityType::Line(line) = part {
                let mid = Vector2::new(
                    (line.start.x + line.end.x) * 0.5,
                    (line.start.y + line.end.y) * 0.5,
                );
                assert!(!(mid.x > 3.0 && mid.x < 7.0 && mid.y > 3.0 && mid.y < 7.0));
            }
        }
    }

    #[test]
    fn ocs_output_uses_hatch_normal_and_elevation() {
        let mut h = square_hatch();
        h.elevation = 4.0;
        h.normal = Vector3::new(0.0, 1.0, 0.0);
        h.pattern.lines.push(HatchPatternLine {
            angle: 0.0,
            base_point: Vector2::new(0.0, 5.0),
            offset: Vector2::new(0.0, 10.0),
            dash_lengths: Vec::new(),
        });
        let parts = explode_hatch(&h);
        assert!(!parts.is_empty());
        if let EntityType::Line(line) = &parts[0] {
            assert!((line.start.y - 4.0).abs() < 1e-7);
            assert!((line.normal.y - 1.0).abs() < 1e-7);
        } else {
            panic!("expected a clipped line");
        }
    }

    #[test]
    fn double_pattern_uses_the_stored_families() {
        // DWG and DXF store both families of a double hatch as definition
        // lines; the double flag must not add a third one.
        let mut h = square_hatch();
        h.is_double = true;
        for angle in [0.0, std::f64::consts::FRAC_PI_2] {
            h.pattern.lines.push(HatchPatternLine {
                angle,
                base_point: Vector2::new(1.0, 1.0),
                offset: Vector2::new(-angle.sin(), angle.cos()) * 2.0,
                dash_lengths: Vec::new(),
            });
        }
        let parts = explode_hatch(&h);
        let lines = lines(&parts);
        let horizontal = lines
            .iter()
            .filter(|line| (line.start.y - line.end.y).abs() < 1e-7)
            .count();
        let vertical = lines
            .iter()
            .filter(|line| (line.start.x - line.end.x).abs() < 1e-7)
            .count();
        assert_eq!((horizontal, vertical, lines.len()), (5, 5, 10));
    }

    #[test]
    fn stored_lines_are_not_scaled_or_rotated_again() {
        // A hatch read from DWG/DXF with scale 0.1 and angle 0.5: the
        // definition line (spacing 10 at 0 rad) is stored transformed.
        let mut h = square_hatch();
        h.pattern_scale = 0.1;
        h.pattern_angle = 0.5;
        let normal = Vector2::new(-(0.5f64).sin(), (0.5f64).cos());
        h.pattern.lines.push(HatchPatternLine {
            angle: 0.5,
            base_point: Vector2::ZERO,
            offset: normal * 1.0,
            dash_lengths: Vec::new(),
        });
        let parts = explode_hatch(&h);
        let mut distances: Vec<f64> = lines(&parts)
            .iter()
            .map(|line| {
                let d = line.end - line.start;
                assert!((d.y.atan2(d.x).rem_euclid(std::f64::consts::PI) - 0.5).abs() < 1e-7);
                line.start.x * normal.x + line.start.y * normal.y
            })
            .collect();
        distances.sort_by(f64::total_cmp);
        assert!(distances.len() > 5);
        for pair in distances.windows(2) {
            assert!((pair[1] - pair[0] - 1.0).abs() < 1e-7);
        }
    }

    #[test]
    fn pattern_setters_store_transformed_lines() {
        let mut h = square_hatch();
        h.pattern.lines.push(HatchPatternLine {
            angle: 0.0,
            base_point: Vector2::new(0.0, 5.0),
            offset: Vector2::new(0.0, 10.0),
            dash_lengths: Vec::new(),
        });
        h.set_pattern_scale(0.2);
        h.set_pattern_angle(std::f64::consts::FRAC_PI_2);
        // Setting the same values again must not transform the lines again.
        h.set_pattern_scale(0.2);
        h.set_pattern_angle(std::f64::consts::FRAC_PI_2);
        let parts = explode_hatch(&h);
        let mut xs: Vec<f64> = lines(&parts)
            .iter()
            .map(|line| {
                assert!((line.start.x - line.end.x).abs() < 1e-7);
                line.start.x
            })
            .collect();
        xs.sort_by(f64::total_cmp);
        let expected = [1.0, 3.0, 5.0, 7.0, 9.0];
        assert_eq!(xs.len(), expected.len());
        for (x, e) in xs.iter().zip(expected) {
            assert!((x - e).abs() < 1e-7, "{xs:?}");
        }
    }

    #[test]
    fn boundary_far_from_the_base_point_gets_all_lines() {
        let mut h = square_hatch_at(1000.0);
        h.pattern.lines.push(HatchPatternLine {
            angle: 0.0,
            base_point: Vector2::new(0.0, 0.5),
            offset: Vector2::new(0.0, 1.0),
            dash_lengths: Vec::new(),
        });
        let parts = explode_hatch(&h);
        let mut ys: Vec<f64> = lines(&parts).iter().map(|line| line.start.y).collect();
        ys.sort_by(f64::total_cmp);
        let expected: Vec<f64> = (0..10).map(|i| 1000.5 + i as f64).collect();
        assert_eq!(ys.len(), expected.len(), "{ys:?}");
        for (y, e) in ys.iter().zip(expected) {
            assert!((y - e).abs() < 1e-7, "{ys:?}");
        }
    }
}
