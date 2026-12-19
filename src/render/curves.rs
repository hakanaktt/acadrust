//! Curve and marker sampling for the scene compiler.
//!
//! Circles, arcs, ellipses, bulges, and splines are stored as analytic
//! [`Curve`](super::scene::Curve) values. The chord samples remain for
//! extents and for callers that still read a point list.

use std::f64::consts::TAU;

use crate::entities::{Arc, Circle, Ellipse, Hatch, Point, Spline};
use crate::types::{Matrix3, Transform, Vector2, Vector3};

use super::scene::Curve;

pub(crate) fn circle_points(circle: &Circle) -> Vec<Vector3> {
    arc_points_wcs(
        circle.center_wcs(),
        circle.axes_wcs(),
        circle.radius,
        circle.radius,
        0.0,
        TAU,
        true,
    )
}

pub(crate) fn arc_points(arc: &Arc) -> Vec<Vector3> {
    let basis = Matrix3::arbitrary_axis(arc.normal);
    let center = basis * arc.center;
    let axes = (basis * Vector3::UNIT_X, basis * Vector3::UNIT_Y);
    let mut sweep = arc.end_angle - arc.start_angle;
    if sweep <= 1e-12 {
        sweep += TAU;
    }
    arc_points_wcs(
        center,
        axes,
        arc.radius,
        arc.radius,
        arc.start_angle,
        arc.start_angle + sweep,
        false,
    )
}

pub(crate) fn ellipse_points(ellipse: &Ellipse) -> Vec<Vector3> {
    let major = ellipse.major_axis;
    let length = major.length();
    if length < 1e-12 {
        return Vec::new();
    }
    let major_dir = major.normalize();
    let minor_dir = ellipse.normal.cross(&major_dir).normalize();
    let mut sweep = ellipse.end_parameter - ellipse.start_parameter;
    let full = ellipse.is_full() || sweep.abs() >= TAU - 1e-8;
    if sweep <= 1e-12 {
        sweep += TAU;
    }
    if sweep < 0.0 && !full {
        sweep += TAU;
    }
    arc_points_wcs(
        ellipse.center,
        (major_dir, minor_dir),
        length,
        length * ellipse.minor_axis_ratio.abs(),
        ellipse.start_parameter,
        ellipse.start_parameter + if full { TAU } else { sweep },
        full,
    )
}

pub(crate) fn spline_points(spline: &Spline) -> Vec<Vector3> {
    let lines = crate::entities::EntityType::Spline(spline.clone()).flatten();
    let mut points = Vec::new();
    for entity in lines {
        if let crate::entities::EntityType::Line(line) = entity {
            if points
                .last()
                .is_none_or(|last: &Vector3| (*last - line.start).length_squared() > 1e-18)
            {
                points.push(line.start);
            }
            points.push(line.end);
        }
    }
    if points.len() < 2 && spline.fit_points.len() >= 2 {
        return spline.fit_points.clone();
    }
    points
}

/// PDMODE glyph in world space. `size` is the symbol size in drawing units.
pub(crate) fn point_chains(point: &Point, mode: i16, size: f64) -> Vec<Vec<Vector3>> {
    let shape = mode & 7;
    let circle = mode & 32 != 0;
    let square = mode & 64 != 0;
    if shape == 1 && !circle && !square {
        return Vec::new();
    }
    let basis = Matrix3::arbitrary_axis(point.normal);
    let rotation = Matrix3::rotation_z(point.x_axis_angle);
    // `size` is `PDSIZE`: the side of the square and the diameter of the
    // circle. The arms of the plus and of the X reach `PDSIZE` from the
    // point, through the square and the circle around them, and the tick
    // stands half of it up from the point.
    let half = size.abs().max(1e-6) * 0.5;
    let arm = half * 2.0;
    let map = |x: f64, y: f64| point.location + basis * (rotation * Vector3::new(x, y, 0.0));
    let mut chains = Vec::new();
    match shape {
        0 => chains.push(vec![point.location, point.location]),
        2 => {
            chains.push(vec![map(-arm, 0.0), map(arm, 0.0)]);
            chains.push(vec![map(0.0, -arm), map(0.0, arm)]);
        }
        3 => {
            chains.push(vec![map(-arm, -arm), map(arm, arm)]);
            chains.push(vec![map(-arm, arm), map(arm, -arm)]);
        }
        4 => chains.push(vec![map(0.0, 0.0), map(0.0, half)]),
        _ => {}
    }
    if square {
        chains.push(vec![
            map(-half, -half),
            map(half, -half),
            map(half, half),
            map(-half, half),
            map(-half, -half),
        ]);
    }
    chains
}

pub(crate) fn boundary_curves(hatch: &Hatch, path: &crate::entities::BoundaryPath) -> Vec<Curve> {
    let mut curves = Vec::new();
    for edge in &path.edges {
        match edge {
            crate::entities::BoundaryEdge::Line(line) => {
                curves.push(Curve::Line {
                    start: Vector3::new(line.start.x, line.start.y, hatch.elevation),
                    end: Vector3::new(line.end.x, line.end.y, hatch.elevation),
                });
            }
            crate::entities::BoundaryEdge::CircularArc(arc) => {
                let (start_angle, end_angle) =
                    edge_angles(arc.start_angle, arc.end_angle, arc.counter_clockwise);
                let sweep = signed_sweep(start_angle, end_angle, arc.counter_clockwise);
                curves.push(Curve::Elliptic {
                    center: Vector3::new(arc.center.x, arc.center.y, hatch.elevation),
                    u: Vector3::new(arc.radius, 0.0, 0.0),
                    v: Vector3::new(0.0, arc.radius, 0.0),
                    start: start_angle,
                    sweep,
                });
            }
            crate::entities::BoundaryEdge::EllipticArc(arc) => {
                let major = arc.major_axis_endpoint;
                let length = major.length();
                if length < 1e-12 {
                    continue;
                }
                let (start_angle, end_angle) =
                    edge_angles(arc.start_angle, arc.end_angle, arc.counter_clockwise);
                let sweep = signed_sweep(start_angle, end_angle, arc.counter_clockwise);
                let major_dir = Vector3::new(major.x / length, major.y / length, 0.0);
                let minor_dir = Vector3::new(-major_dir.y, major_dir.x, 0.0);
                let minor = length * arc.minor_axis_ratio.abs();
                curves.push(Curve::Elliptic {
                    center: Vector3::new(arc.center.x, arc.center.y, hatch.elevation),
                    u: major_dir * length,
                    v: minor_dir * minor,
                    start: start_angle,
                    sweep,
                });
            }
            crate::entities::BoundaryEdge::Polyline(poly) => {
                let count = if poly.is_closed {
                    poly.vertices.len()
                } else {
                    poly.vertices.len().saturating_sub(1)
                };
                for index in 0..count {
                    let from = poly.vertices[index];
                    let to = poly.vertices[(index + 1) % poly.vertices.len()];
                    curves.push(bulge_curve(
                        Vector3::new(from.x, from.y, hatch.elevation),
                        Vector3::new(to.x, to.y, hatch.elevation),
                        from.z,
                    ));
                }
            }
            crate::entities::BoundaryEdge::Spline(spline) => {
                curves.extend(spline_edge_curves(spline, hatch.elevation));
            }
        }
    }
    curves
        .into_iter()
        .map(|curve| map_curve(curve, &|point| to_world(hatch, point)))
        .collect()
}

/// Share of a hatch's extent (the diagonal of its boundary box) a chord of
/// a flattened boundary curve may sag from the curve.
///
/// At 1/5000 a lone disc becomes a polygon of about a hundred sides, whose
/// area is 0.07 % short; a shallow arc of a large radius takes a few chords
/// instead of the hundreds a fixed angular step gave it.
const HATCH_RING_SAG: f64 = 2.0e-4;
/// Largest angular step of a flattened boundary arc: a hole far smaller
/// than the hatch still reads as round (36 sides to a full circle).
const HATCH_RING_MAX_STEP_DEGREES: f64 = 10.0;
/// Smallest angular step, and the most chords of one boundary arc.
const HATCH_RING_MIN_STEP_DEGREES: f64 = 0.5;
const HATCH_RING_MAX_STEPS: usize = 720;
/// Most chords one Bézier span of a boundary spline is flattened into.
const HATCH_SPLINE_MAX_STEPS: usize = 64;

/// The chord tolerance the boundary curves of `hatch` are flattened with:
/// [`HATCH_RING_SAG`] of the diagonal of the box around every loop.
pub(crate) fn hatch_chord_tolerance(hatch: &Hatch) -> f64 {
    let (mut low, mut high) = ([f64::MAX; 2], [f64::MIN; 2]);
    let mut add = |x: f64, y: f64| {
        if x.is_finite() && y.is_finite() {
            low = [low[0].min(x), low[1].min(y)];
            high = [high[0].max(x), high[1].max(y)];
        }
    };
    for edge in hatch.paths.iter().flat_map(|path| &path.edges) {
        match edge {
            crate::entities::BoundaryEdge::Line(line) => {
                add(line.start.x, line.start.y);
                add(line.end.x, line.end.y);
            }
            crate::entities::BoundaryEdge::CircularArc(arc) => {
                add(arc.center.x - arc.radius, arc.center.y - arc.radius);
                add(arc.center.x + arc.radius, arc.center.y + arc.radius);
            }
            crate::entities::BoundaryEdge::EllipticArc(arc) => {
                let reach = arc.major_axis_endpoint.length();
                add(arc.center.x - reach, arc.center.y - reach);
                add(arc.center.x + reach, arc.center.y + reach);
            }
            crate::entities::BoundaryEdge::Polyline(poly) => {
                for vertex in &poly.vertices {
                    add(vertex.x, vertex.y);
                }
            }
            crate::entities::BoundaryEdge::Spline(spline) => {
                for point in &spline.control_points {
                    add(point.x, point.y);
                }
                for point in &spline.fit_points {
                    add(point.x, point.y);
                }
            }
        }
    }
    if low[0] > high[0] {
        return 0.0;
    }
    (high[0] - low[0]).hypot(high[1] - low[1]) * HATCH_RING_SAG
}

/// The angular step, in radians, whose chord sags `tolerance` from an arc
/// of `radius`, between the smallest and the largest step of a boundary.
fn ring_step(radius: f64, tolerance: f64) -> f64 {
    let (least, most) = (
        HATCH_RING_MIN_STEP_DEGREES.to_radians(),
        HATCH_RING_MAX_STEP_DEGREES.to_radians(),
    );
    if tolerance.is_nan() || tolerance <= 0.0 {
        // No extent to measure against: the finest step.
        return least;
    }
    if radius.is_nan() || radius <= 0.0 || tolerance >= radius {
        return most;
    }
    (2.0 * (1.0 - tolerance / radius).acos()).clamp(least, most)
}

fn ring_steps(sweep: f64, radius: f64, tolerance: f64) -> usize {
    let steps = (sweep.abs() / ring_step(radius, tolerance)).ceil();
    if steps.is_finite() {
        (steps as usize).clamp(1, HATCH_RING_MAX_STEPS)
    } else {
        1
    }
}

/// The cubic Bézier spans of a boundary spline edge, in the hatch plane.
fn spline_edge_curves(spline: &crate::entities::SplineEdge, elevation: f64) -> Vec<Curve> {
    let control: Vec<Vector3> = spline
        .control_points
        .iter()
        .map(|point| Vector3::new(point.x, point.y, elevation))
        .collect();
    if control.len() >= 2 {
        let weights: Vec<f64> = if spline.rational {
            spline.control_points.iter().map(|point| point.z).collect()
        } else {
            Vec::new()
        };
        let degree = usize::try_from(spline.degree).unwrap_or(3).max(1);
        return nurbs_curves(degree, &control, &weights, &spline.knots);
    }
    let points: Vec<Vector3> = spline
        .fit_points
        .iter()
        .map(|point| Vector3::new(point.x, point.y, elevation))
        .collect();
    let tangent = |t: Vector2| Vector3::new(t.x, t.y, 0.0);
    fit_spline_curves(
        &points,
        tangent(spline.start_tangent),
        tangent(spline.end_tangent),
        FitParameters::Chord,
        spline.periodic,
    )
}

/// Chords along `curve` no further than `tolerance` from it, without its
/// start point, at most `max_steps` of them.
pub(crate) fn flatten_curve(curve: &Curve, tolerance: f64, max_steps: usize, out: &mut Vec<Vector3>) {
    let steps = match curve {
        Curve::Line { .. } => 1,
        Curve::Elliptic { u, v, sweep, .. } => {
            let radius = u.length().max(v.length());
            let step = if tolerance > 0.0 && tolerance < radius {
                2.0 * (1.0 - tolerance / radius).acos()
            } else {
                std::f64::consts::FRAC_PI_4
            };
            (sweep.abs() / step.max(1e-6)).ceil() as usize
        }
        Curve::Cubic { p0, p1, p2, p3, weights } => {
            // The chord of a step h of a curve with second derivative B''
            // sags at most |B''| h² / 8, and |B''| <= 6 times the larger
            // second difference of the control points. A rational span is
            // given twice the steps of its polygon.
            let bend = (*p0 - *p1 * 2.0 + *p2).length().max((*p1 - *p2 * 2.0 + *p3).length());
            let rational = weights.iter().any(|weight| (*weight - 1.0).abs() > 1e-12);
            let steps = if tolerance > 0.0 {
                (0.75 * bend / tolerance).sqrt().ceil()
            } else {
                max_steps as f64
            };
            if steps.is_finite() {
                (steps as usize) * if rational { 2 } else { 1 }
            } else {
                max_steps
            }
        }
    }
    .clamp(1, max_steps.max(1));
    for step in 1..=steps {
        out.push(point_at_fraction(curve, step as f64 / steps as f64));
    }
}

pub(crate) fn path_ring(hatch: &Hatch, path: &crate::entities::BoundaryPath) -> Vec<Vector3> {
    path_ring_with(hatch, path, hatch_chord_tolerance(hatch))
}

/// The loop `path` as a polygon in the hatch plane, its curved edges
/// flattened to chords that sag at most `tolerance`
/// ([`hatch_chord_tolerance`]): arcs, elliptic arcs, bulges and splines, the
/// last ones sampled on the curve itself (rational or not, or interpolated
/// through its fit points).
pub(crate) fn path_ring_with(
    hatch: &Hatch,
    path: &crate::entities::BoundaryPath,
    tolerance: f64,
) -> Vec<Vector3> {
    let mut raw = Vec::new();
    for edge in &path.edges {
        match edge {
            crate::entities::BoundaryEdge::Line(line) => {
                push_unique(
                    &mut raw,
                    Vector3::new(line.start.x, line.start.y, hatch.elevation),
                );
                push_unique(
                    &mut raw,
                    Vector3::new(line.end.x, line.end.y, hatch.elevation),
                );
            }
            crate::entities::BoundaryEdge::CircularArc(arc) => {
                let (start_angle, end_angle) =
                    edge_angles(arc.start_angle, arc.end_angle, arc.counter_clockwise);
                let sweep = signed_sweep(start_angle, end_angle, arc.counter_clockwise);
                let steps = ring_steps(sweep, arc.radius.abs(), tolerance);
                for step in 0..=steps {
                    let angle = start_angle + sweep * step as f64 / steps as f64;
                    push_unique(
                        &mut raw,
                        Vector3::new(
                            arc.center.x + arc.radius * angle.cos(),
                            arc.center.y + arc.radius * angle.sin(),
                            hatch.elevation,
                        ),
                    );
                }
            }
            crate::entities::BoundaryEdge::Polyline(poly) => {
                let count = if poly.is_closed {
                    poly.vertices.len()
                } else {
                    poly.vertices.len().saturating_sub(1)
                };
                for index in 0..count {
                    let from = poly.vertices[index];
                    let to = poly.vertices[(index + 1) % poly.vertices.len()];
                    let start = Vector3::new(from.x, from.y, hatch.elevation);
                    let end = Vector3::new(to.x, to.y, hatch.elevation);
                    let bulge = from.z;
                    let chord = (to.x - from.x).hypot(to.y - from.y);
                    let radius = if bulge.abs() > 1e-10 {
                        chord * (1.0 + bulge * bulge) / (4.0 * bulge.abs())
                    } else {
                        0.0
                    };
                    for sample in super::compile::tessellate_bulge_stepped(
                        start,
                        end,
                        bulge,
                        ring_step(radius, tolerance).to_degrees(),
                        HATCH_RING_MAX_STEPS,
                    ) {
                        push_unique(&mut raw, sample);
                    }
                }
            }
            crate::entities::BoundaryEdge::EllipticArc(arc) => {
                let major = arc.major_axis_endpoint;
                let length = major.length();
                if length < 1e-12 {
                    continue;
                }
                let major_dir = Vector2::new(major.x / length, major.y / length);
                let minor_dir = Vector2::new(-major_dir.y, major_dir.x);
                let minor = length * arc.minor_axis_ratio.abs();
                let (start_angle, end_angle) =
                    edge_angles(arc.start_angle, arc.end_angle, arc.counter_clockwise);
                let sweep = signed_sweep(start_angle, end_angle, arc.counter_clockwise);
                let steps = ring_steps(sweep, length.max(minor), tolerance);
                for step in 0..=steps {
                    let (sin, cos) = (start_angle + sweep * step as f64 / steps as f64).sin_cos();
                    push_unique(
                        &mut raw,
                        Vector3::new(
                            arc.center.x + major_dir.x * length * cos + minor_dir.x * minor * sin,
                            arc.center.y + major_dir.y * length * cos + minor_dir.y * minor * sin,
                            hatch.elevation,
                        ),
                    );
                }
            }
            crate::entities::BoundaryEdge::Spline(spline) => {
                let curves = spline_edge_curves(spline, hatch.elevation);
                if let Some(first) = curves.first() {
                    push_unique(&mut raw, point_at_fraction(first, 0.0));
                }
                let mut samples = Vec::new();
                for curve in &curves {
                    flatten_curve(curve, tolerance, HATCH_SPLINE_MAX_STEPS, &mut samples);
                }
                for sample in samples {
                    push_unique(&mut raw, sample);
                }
            }
        }
    }
    if raw.len() >= 2 && (raw[0] - raw[raw.len() - 1]).length_squared() < 1e-16 {
        raw.pop();
    }
    raw
}

pub(crate) fn to_world(hatch: &Hatch, point: Vector3) -> Vector3 {
    Matrix3::arbitrary_axis(hatch.normal) * point
}

/// The two triangles of a four-cornered ring that crosses itself, meeting at
/// the crossing: how a SOLID with its corners given "out of order" shows. A
/// fan over such a ring fills a shape that is not there.
fn bow_tie(ring: &[Vector3]) -> Option<Vec<Vector3>> {
    let &[a, b, c, d] = ring else { return None };
    // Where segment pq meets rs, if each crosses the other between its ends.
    let meet = |p: Vector3, q: Vector3, r: Vector3, s: Vector3| {
        let side = (q - p).cross(&(s - r));
        let over = side.dot(&side);
        if over <= 1e-24 {
            return None;
        }
        let t = (r - p).cross(&(s - r)).dot(&side) / over;
        let u = (r - p).cross(&(q - p)).dot(&side) / over;
        let x = p + (q - p) * t;
        // Edges of a warped face can pass each other without meeting.
        let meets = (x - (r + (s - r) * u)).length() <= 1e-9 * (q - p).length();
        (meets && t > 1e-9 && t < 1.0 - 1e-9 && u > 1e-9 && u < 1.0 - 1e-9).then_some(x)
    };
    if let Some(x) = meet(a, b, c, d) {
        Some(vec![a, x, d, x, b, c])
    } else {
        meet(b, c, d, a).map(|x| vec![a, b, x, x, c, d])
    }
}

pub(crate) fn fan_triangles(ring: &[Vector3]) -> Vec<Vector3> {
    if let Some(bow_tie) = bow_tie(ring) {
        return bow_tie;
    }
    if ring.len() < 3 {
        return Vec::new();
    }
    let mut triangles = Vec::with_capacity((ring.len() - 2) * 3);
    for index in 1..ring.len() - 1 {
        triangles.push(ring[0]);
        triangles.push(ring[index]);
        triangles.push(ring[index + 1]);
    }
    triangles
}

fn arc_points_wcs(
    center: Vector3,
    axes: (Vector3, Vector3),
    radius_x: f64,
    radius_y: f64,
    start: f64,
    end: f64,
    closed: bool,
) -> Vec<Vector3> {
    arc_points_stepped(center, axes, radius_x, radius_y, start, end, closed, 10.0, 128)
}

#[expect(clippy::too_many_arguments, reason = "one argument per parameter of the geometry it computes")]
fn arc_points_stepped(
    center: Vector3,
    axes: (Vector3, Vector3),
    radius_x: f64,
    radius_y: f64,
    start: f64,
    end: f64,
    closed: bool,
    step_degrees: f64,
    max_steps: usize,
) -> Vec<Vector3> {
    let sweep = end - start;
    let steps = ((sweep.abs() / step_degrees.to_radians()).ceil() as usize).clamp(8, max_steps);
    let mut points = Vec::with_capacity(steps + 1);
    for step in 0..=steps {
        let angle = start + sweep * step as f64 / steps as f64;
        points.push(center + axes.0 * (radius_x * angle.cos()) + axes.1 * (radius_y * angle.sin()));
    }
    if closed {
        if let Some(first) = points.first().copied() {
            if let Some(last) = points.last_mut() {
                *last = first;
            }
        }
    }
    points
}

/// A clockwise hatch arc edge stores its angles negated: it runs clockwise
/// from `-start` to `-end`. Counter-clockwise edges store them as they are.
fn edge_angles(start: f64, end: f64, counter_clockwise: bool) -> (f64, f64) {
    if counter_clockwise {
        (start, end)
    } else {
        (-start, -end)
    }
}

fn signed_sweep(start: f64, end: f64, counter_clockwise: bool) -> f64 {
    let mut sweep = end - start;
    if counter_clockwise {
        if sweep <= 1e-12 {
            sweep += TAU;
        }
    } else if sweep >= -1e-12 {
        sweep -= TAU;
    }
    sweep
}

fn push_unique(points: &mut Vec<Vector3>, point: Vector3) {
    if points
        .last()
        .is_none_or(|last| (*last - point).length_squared() > 1e-16)
    {
        points.push(point);
    }
}

pub(crate) fn circle_curve(circle: &Circle) -> Curve {
    let (axis_x, axis_y) = circle.axes_wcs();
    Curve::Elliptic {
        center: circle.center_wcs(),
        u: axis_x * circle.radius,
        v: axis_y * circle.radius,
        start: 0.0,
        sweep: TAU,
    }
}

pub(crate) fn arc_curve(arc: &Arc) -> Curve {
    let basis = Matrix3::arbitrary_axis(arc.normal);
    let center = basis * arc.center;
    let mut sweep = arc.end_angle - arc.start_angle;
    if sweep <= 1e-12 {
        sweep += TAU;
    }
    Curve::Elliptic {
        center,
        u: basis * Vector3::UNIT_X * arc.radius,
        v: basis * Vector3::UNIT_Y * arc.radius,
        start: arc.start_angle,
        sweep,
    }
}

pub(crate) fn ellipse_curve(ellipse: &Ellipse) -> Option<Curve> {
    let major = ellipse.major_axis;
    let length = major.length();
    if length < 1e-12 {
        return None;
    }
    let major_dir = major.normalize();
    let minor_dir = ellipse.normal.cross(&major_dir).normalize();
    let mut sweep = ellipse.end_parameter - ellipse.start_parameter;
    let full = ellipse.is_full() || sweep.abs() >= TAU - 1e-8;
    if sweep <= 1e-12 {
        sweep += TAU;
    }
    if sweep < 0.0 && !full {
        sweep += TAU;
    }
    Some(Curve::Elliptic {
        center: ellipse.center,
        u: major_dir * length,
        v: minor_dir * (length * ellipse.minor_axis_ratio.abs()),
        start: ellipse.start_parameter,
        sweep: if full { TAU } else { sweep },
    })
}

/// Circular arc for a polyline bulge, or a straight segment when the bulge is flat.
/// The arc lies in a plane of constant `z` through `start` and `end`.
pub(crate) fn bulge_curve(start: Vector3, end: Vector3, bulge: f64) -> Curve {
    if bulge.abs() < 1e-10 {
        return Curve::Line { start, end };
    }
    let dx = end.x - start.x;
    let dy = end.y - start.y;
    let chord = (dx * dx + dy * dy).sqrt();
    if chord < 1e-10 {
        return Curve::Line { start, end };
    }
    let bulge_sq = bulge * bulge;
    let radius = chord * (1.0 + bulge_sq) / (4.0 * bulge.abs());
    let offset = chord * (1.0 - bulge_sq) / (4.0 * bulge);
    let center = Vector3::new(
        (start.x + end.x) / 2.0 + (-dy / chord) * offset,
        (start.y + end.y) / 2.0 + (dx / chord) * offset,
        start.z,
    );
    let start_angle = (start.y - center.y).atan2(start.x - center.x);
    let end_angle = (end.y - center.y).atan2(end.x - center.x);
    let mut sweep = end_angle - start_angle;
    if bulge > 0.0 && sweep < 0.0 {
        sweep += TAU;
    } else if bulge < 0.0 && sweep > 0.0 {
        sweep -= TAU;
    }
    let (sin, cos) = start_angle.sin_cos();
    Curve::Elliptic {
        center,
        u: Vector3::new(radius * cos, radius * sin, 0.0),
        v: Vector3::new(-radius * sin, radius * cos, 0.0),
        start: 0.0,
        sweep,
    }
}

/// The curve of a SPLINE as cubic Bézier spans (lines for degree 1).
///
/// A spline with control points is its NURBS curve, clamped or periodic. One
/// given by fit points only (a DWG "fit data" record, or a DXF without
/// control points) is interpolated the way AutoCAD builds such a spline:
/// see [`fit_spline_curves`].
pub(crate) fn spline_curves(spline: &Spline) -> Vec<Curve> {
    if spline.control_points.len() >= 2 {
        let degree = usize::try_from(spline.degree).unwrap_or(3).max(1);
        let mut curves = nurbs_curves(
            degree,
            &spline.control_points,
            &spline.weights,
            &spline.knots,
        );
        if spline.flags.closed {
            close_gap(&mut curves);
        }
        return curves;
    }
    let mut points = spline.fit_points.clone();
    // A closed fit spline may repeat its first point as its last (before
    // R2013 the record does not say "closed" at all).
    let repeats = points.len() > 3
        && (points[0] - points[points.len() - 1]).length_squared() <= 1e-18;
    let closed = spline.flags.closed || spline.flags.periodic || repeats;
    if closed && repeats {
        points.pop();
    }
    fit_spline_curves(
        &points,
        spline.begin_tangent,
        spline.end_tangent,
        FitParameters::from_flag(spline.knot_parameterization),
        closed,
    )
}

/// How the knots of a fit-point spline are spaced (the `KNOTS` option of
/// SPLINE, DXF group 70 / the R2013 `knot parameterization` field).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum FitParameters {
    /// By the distance between the fit points (AutoCAD's default).
    Chord,
    /// By the square root of that distance (centripetal).
    SquareRoot,
    /// Evenly.
    Uniform,
}

impl FitParameters {
    /// 0 chord, 1 square root, 2 uniform; anything else (15 "custom", whose
    /// knots a fit-only record does not hold) is chord.
    pub(crate) fn from_flag(flag: i32) -> Self {
        match flag {
            1 => Self::SquareRoot,
            2 => Self::Uniform,
            _ => Self::Chord,
        }
    }
}

/// The cubic spline through `points`, one Bézier span between each two.
///
/// This is the curve AutoCAD's SPLINE command fits (method "Fit", fit
/// tolerance 0): a cubic B-spline whose knots are the parameters of the fit
/// points, spaced as `parameters` says, with continuous first and second
/// derivatives at every fit point. An end with a stored tangent (a non-zero
/// vector) leaves along it, with the speed of a curve that runs at unit
/// speed along its chords; an end without one is "natural" (no curvature).
/// A closed spline is periodic: it is as smooth at its first point as
/// anywhere. A fit tolerance other than zero lets AutoCAD's curve pass the
/// points at that distance; the interpolation here stays on them.
pub(crate) fn fit_spline_curves(
    points: &[Vector3],
    start_tangent: Vector3,
    end_tangent: Vector3,
    parameters: FitParameters,
    closed: bool,
) -> Vec<Curve> {
    // Fit points that repeat have no span between them.
    let mut fit: Vec<Vector3> = Vec::with_capacity(points.len());
    for point in points {
        if !(point.x.is_finite() && point.y.is_finite() && point.z.is_finite()) {
            continue;
        }
        if fit.last().is_none_or(|last| (*last - *point).length_squared() > 1e-18) {
            fit.push(*point);
        }
    }
    let closed = closed && fit.len() >= 3;
    if closed && (fit[0] - fit[fit.len() - 1]).length_squared() <= 1e-18 {
        fit.pop();
    }
    let count = fit.len();
    if count < 2 {
        return Vec::new();
    }
    if count == 2 && start_tangent.length_squared() <= 1e-24 && end_tangent.length_squared() <= 1e-24 {
        return vec![Curve::Line { start: fit[0], end: fit[1] }];
    }
    let spans = if closed { count } else { count - 1 };
    let chords: Vec<f64> = (0..spans).map(|i| (fit[(i + 1) % count] - fit[i]).length()).collect();
    let steps: Vec<f64> = chords
        .iter()
        .map(|chord| match parameters {
            FitParameters::Chord => *chord,
            FitParameters::SquareRoot => chord.sqrt(),
            FitParameters::Uniform => 1.0,
        })
        .collect();
    // Speed of a stored end tangent: the chord length of the whole curve
    // over its parameter range.
    let speed = chords.iter().sum::<f64>() / steps.iter().sum::<f64>();
    let chord_slope = |i: usize| (fit[(i + 1) % count] - fit[i]) / steps[i];

    // The derivative `d[i]` at each fit point solves a tridiagonal system
    // (cyclic when closed): rows `lower[i] d[i-1] + diagonal[i] d[i] +
    // upper[i] d[i+1] = right[i]`.
    let mut lower = vec![0.0; count];
    let mut diagonal = vec![0.0; count];
    let mut upper = vec![0.0; count];
    let mut right = vec![Vector3::ZERO; count];
    for i in 0..count {
        if !closed && (i == 0 || i == count - 1) {
            let (tangent, span) = if i == 0 { (start_tangent, 0) } else { (end_tangent, spans - 1) };
            if tangent.length_squared() > 1e-24 {
                diagonal[i] = 1.0;
                right[i] = tangent.normalize() * speed;
            } else {
                // Natural: the second derivative is zero at the end.
                diagonal[i] = 2.0;
                if i == 0 {
                    upper[i] = 1.0;
                } else {
                    lower[i] = 1.0;
                }
                right[i] = chord_slope(span) * 3.0;
            }
            continue;
        }
        let (before, after) = ((i + count - 1) % count, i);
        let (h0, h1) = (steps[before], steps[after]);
        lower[i] = h1;
        diagonal[i] = 2.0 * (h0 + h1);
        upper[i] = h0;
        right[i] = (chord_slope(before) * h1 + chord_slope(after) * h0) * 3.0;
    }
    let derivatives = if closed {
        solve_cyclic(&lower, &diagonal, &upper, &right)
    } else {
        solve_tridiagonal(&lower, &diagonal, &upper, &right)
    };
    (0..spans)
        .map(|i| {
            let (from, to) = (i, (i + 1) % count);
            Curve::Cubic {
                p0: fit[from],
                p1: fit[from] + derivatives[from] * (steps[i] / 3.0),
                p2: fit[to] - derivatives[to] * (steps[i] / 3.0),
                p3: fit[to],
                weights: [1.0; 4],
            }
        })
        .collect()
}

/// Thomas algorithm. The systems of [`fit_spline_curves`] are diagonally
/// dominant, so no pivoting is needed.
fn solve_tridiagonal(lower: &[f64], diagonal: &[f64], upper: &[f64], right: &[Vector3]) -> Vec<Vector3> {
    let count = diagonal.len();
    let mut slope = vec![0.0; count];
    let mut value = vec![Vector3::ZERO; count];
    for i in 0..count {
        let (above, carried) = if i == 0 { (0.0, Vector3::ZERO) } else { (slope[i - 1], value[i - 1]) };
        let pivot = diagonal[i] - lower[i] * above;
        let pivot = if pivot.abs() > 1e-300 { pivot } else { 1e-300 };
        slope[i] = upper[i] / pivot;
        value[i] = (right[i] - carried * lower[i]) / pivot;
    }
    for i in (0..count.saturating_sub(1)).rev() {
        value[i] = value[i] - value[i + 1] * slope[i];
    }
    value
}

/// A tridiagonal system whose first and last rows wrap around
/// (`lower[0]` multiplies the last unknown, `upper[n-1]` the first), by the
/// Sherman-Morrison formula.
fn solve_cyclic(lower: &[f64], diagonal: &[f64], upper: &[f64], right: &[Vector3]) -> Vec<Vector3> {
    let count = diagonal.len();
    if count < 3 {
        return solve_tridiagonal(lower, diagonal, upper, right);
    }
    let last = count - 1;
    let gamma = -diagonal[0];
    let mut changed = diagonal.to_vec();
    changed[0] -= gamma;
    changed[last] -= lower[0] * upper[last] / gamma;
    let mut open_lower = lower.to_vec();
    let mut open_upper = upper.to_vec();
    open_lower[0] = 0.0;
    open_upper[last] = 0.0;
    let plain = solve_tridiagonal(&open_lower, &changed, &open_upper, right);
    let mut corner = vec![Vector3::ZERO; count];
    corner[0] = Vector3::new(gamma, 0.0, 0.0);
    corner[last] = Vector3::new(upper[last], 0.0, 0.0);
    let correction: Vec<f64> = solve_tridiagonal(&open_lower, &changed, &open_upper, &corner)
        .into_iter()
        .map(|value| value.x)
        .collect();
    let ratio = lower[0] / gamma;
    let below = 1.0 + correction[0] + ratio * correction[last];
    let below = if below.abs() > 1e-300 { below } else { 1e-300 };
    let factor = (plain[0] + plain[last] * ratio) / below;
    plain
        .into_iter()
        .zip(correction)
        .map(|(value, weight)| value - factor * weight)
        .collect()
}

pub(crate) fn transform_curve(transform: &Transform, curve: Curve) -> Curve {
    map_curve(curve, &|point| transform.apply(point))
}

pub(crate) fn map_curve(curve: Curve, map: &impl Fn(Vector3) -> Vector3) -> Curve {
    match curve {
        Curve::Line { start, end } => Curve::Line {
            start: map(start),
            end: map(end),
        },
        Curve::Elliptic {
            center,
            u,
            v,
            start,
            sweep,
        } => {
            let origin = map(center);
            Curve::Elliptic {
                center: origin,
                u: map(center + u) - origin,
                v: map(center + v) - origin,
                start,
                sweep,
            }
        }
        Curve::Cubic {
            p0,
            p1,
            p2,
            p3,
            weights,
        } => Curve::Cubic {
            p0: map(p0),
            p1: map(p1),
            p2: map(p2),
            p3: map(p3),
            weights,
        },
    }
}

pub(crate) fn curve_length(curve: &Curve) -> f64 {
    match curve {
        Curve::Line { start, end } => (*end - *start).length(),
        Curve::Elliptic {
            u, v, start, sweep, ..
        } => elliptic_length(*u, *v, *start, *sweep),
        Curve::Cubic {
            p0,
            p1,
            p2,
            p3,
            weights,
        } => cubic_length(&[*p0, *p1, *p2, *p3], weights, 0.0, 1.0),
    }
}

pub(crate) fn path_length(curves: &[Curve]) -> f64 {
    curves.iter().map(curve_length).sum()
}

/// Trim each curve to the arc-length window `[from, to]` along `curves`.
pub(crate) fn extract_range(curves: &[Curve], from: f64, to: f64) -> Vec<Curve> {
    let mut out = Vec::new();
    let mut origin = 0.0;
    for curve in curves {
        let length = curve_length(curve);
        let seg_end = origin + length;
        let start = from.max(origin);
        let end = to.min(seg_end);
        if end - start > 1e-9 && length > 1e-12 {
            out.push(trim_curve(
                curve,
                (start - origin) / length,
                (end - origin) / length,
            ));
        }
        origin = seg_end;
    }
    out
}

pub(crate) fn point_at_distance(curves: &[Curve], distance: f64) -> Option<Vector3> {
    let mut origin = 0.0;
    for curve in curves {
        let length = curve_length(curve);
        if distance <= origin + length + 1e-9 {
            let fraction = if length <= 1e-12 {
                0.0
            } else {
                ((distance - origin) / length).clamp(0.0, 1.0)
            };
            return Some(point_at_fraction(curve, fraction));
        }
        origin += length;
    }
    curves.last().map(|curve| point_at_fraction(curve, 1.0))
}

pub(crate) fn sample_curve(curve: &Curve, steps: usize) -> Vec<Vector3> {
    let steps = steps.max(1);
    match curve {
        Curve::Line { start, end } => vec![*start, *end],
        Curve::Elliptic {
            center,
            u,
            v,
            start,
            sweep,
        } => (0..=steps)
            .map(|step| {
                let t = start + sweep * step as f64 / steps as f64;
                elliptic_point(*center, *u, *v, t)
            })
            .collect(),
        Curve::Cubic { .. } => (0..=steps)
            .map(|step| point_at_fraction(curve, step as f64 / steps as f64))
            .collect(),
    }
}

/// The start of each curve and the end of the last one: what a stroke keeps
/// in its points when [`CompileOptions::curve_samples`](super::CompileOptions::curve_samples)
/// is off.
pub(crate) fn curve_ends(curves: &[Curve]) -> Vec<Vector3> {
    let ends = |curve: &Curve| match *curve {
        Curve::Line { start, end } => (start, end),
        Curve::Elliptic {
            center,
            u,
            v,
            start,
            sweep,
        } => (
            elliptic_point(center, u, v, start),
            elliptic_point(center, u, v, start + sweep),
        ),
        Curve::Cubic { p0, p3, .. } => (p0, p3),
    };
    let mut points: Vec<Vector3> = curves.iter().map(|curve| ends(curve).0).collect();
    if let Some(last) = curves.last() {
        points.push(ends(last).1);
    }
    points
}

/// Axis-aligned box `(min, max)` that holds the whole of `curve`, for
/// framing and extents.
///
/// A line is the box of its ends. An elliptic arc is exact: each coordinate
/// of `center + u cos t + v sin t` reaches its extrema at the ends or where
/// its derivative vanishes inside the swept interval. A rational cubic whose
/// weights are all positive lies in the convex hull of its control points, so
/// their box holds it (it may be larger than the curve). With a weight that
/// is zero or negative the hull no longer applies and the box is that of 64
/// evaluated samples, which may miss an extremum between two samples.
///
/// The compiler's viewport culling uses a different, more conservative box
/// (the whole ellipse, and no bound at all for a non-positive weight),
/// because culling must never drop a visible curve. Both share
/// [`line_box`] and [`control_box`].
pub fn curve_bounds(curve: &Curve) -> (Vector3, Vector3) {
    match *curve {
        Curve::Line { start, end } => line_box(start, end),
        Curve::Elliptic {
            center,
            u,
            v,
            start,
            sweep,
        } => elliptic_bounds(center, u, v, start, sweep),
        Curve::Cubic {
            p0,
            p1,
            p2,
            p3,
            weights,
        } => {
            let points = [p0, p1, p2, p3];
            if weights.iter().all(|weight| *weight > 0.0) {
                return control_box(&points);
            }
            const SAMPLES: usize = 64;
            let samples = (0..SAMPLES)
                .map(|index| cubic_point(&points, &weights, index as f64 / (SAMPLES - 1) as f64));
            points_bounds(samples).unwrap_or_else(|| line_box(p0, p3))
        }
    }
}

/// Box of a segment's two ends.
pub(crate) fn line_box(start: Vector3, end: Vector3) -> (Vector3, Vector3) {
    (component_min(start, end), component_max(start, end))
}

/// Box of a cubic's four control points. It holds the curve when every
/// weight is positive (convex hull property).
pub(crate) fn control_box(points: &[Vector3; 4]) -> (Vector3, Vector3) {
    (
        component_min(
            component_min(points[0], points[1]),
            component_min(points[2], points[3]),
        ),
        component_max(
            component_max(points[0], points[1]),
            component_max(points[2], points[3]),
        ),
    )
}

/// Whether `stroke`'s points are only the ends of its curves (see
/// [`CompileOptions::curve_samples`](super::CompileOptions::curve_samples)):
/// its extents must then come from [`curve_bounds`]. A stroke with chord
/// samples has more points than that and is measured by its points, as
/// before.
pub(crate) fn needs_curve_bounds(stroke: &super::scene::Stroke) -> bool {
    !stroke.curves.is_empty() && stroke.points.len() <= stroke.curves.len() + 1
}

fn elliptic_bounds(
    center: Vector3,
    u: Vector3,
    v: Vector3,
    start: f64,
    sweep: f64,
) -> (Vector3, Vector3) {
    let axes = [(u.x, v.x), (u.y, v.y), (u.z, v.z)];
    let mut low = [0.0; 3];
    let mut high = [0.0; 3];
    if !start.is_finite() || !sweep.is_finite() || sweep.abs() >= TAU {
        // A full turn (or more): each coordinate swings by its amplitude.
        for (axis, (a, b)) in axes.iter().enumerate() {
            let reach = a.hypot(*b);
            low[axis] = -reach;
            high[axis] = reach;
        }
    } else {
        let (from, to) = if sweep >= 0.0 {
            (start, start + sweep)
        } else {
            (start + sweep, start)
        };
        for (axis, (a, b)) in axes.iter().enumerate() {
            let value = |t: f64| a * t.cos() + b * t.sin();
            let mut lo = value(from).min(value(to));
            let mut hi = value(from).max(value(to));
            // The derivative -a sin t + b cos t vanishes at atan2(b, a) + kπ.
            let critical = b.atan2(*a);
            let first = ((from - critical) / std::f64::consts::PI).ceil() as i64;
            let last = ((to - critical) / std::f64::consts::PI).floor() as i64;
            for k in first..=last {
                let extreme = value(critical + k as f64 * std::f64::consts::PI);
                lo = lo.min(extreme);
                hi = hi.max(extreme);
            }
            low[axis] = lo;
            high[axis] = hi;
        }
    }
    (
        center + Vector3::new(low[0], low[1], low[2]),
        center + Vector3::new(high[0], high[1], high[2]),
    )
}

fn points_bounds(points: impl Iterator<Item = Vector3>) -> Option<(Vector3, Vector3)> {
    points
        .filter(|point| point.x.is_finite() && point.y.is_finite() && point.z.is_finite())
        .fold(None, |bounds, point| match bounds {
            None => Some((point, point)),
            Some((low, high)) => Some((component_min(low, point), component_max(high, point))),
        })
}

fn component_min(a: Vector3, b: Vector3) -> Vector3 {
    Vector3::new(a.x.min(b.x), a.y.min(b.y), a.z.min(b.z))
}

fn component_max(a: Vector3, b: Vector3) -> Vector3 {
    Vector3::new(a.x.max(b.x), a.y.max(b.y), a.z.max(b.z))
}

pub(crate) fn distance_xy(curve: &Curve, point: Vector2) -> f64 {
    let target = Vector3::new(point.x, point.y, 0.0);
    match curve {
        Curve::Line { start, end } => segment_xy(*start, *end, point),
        Curve::Elliptic {
            center,
            u,
            v,
            start,
            sweep,
        } => {
            let mut best = f64::MAX;
            let steps = 24;
            for step in 0..=steps {
                let t = start + sweep * step as f64 / steps as f64;
                best = best.min(xy_delta(elliptic_point(*center, *u, *v, t), target));
            }
            let seed = *start + sweep * 0.5;
            let refined = refine_elliptic(*center, *u, *v, *start, *sweep, target, seed);
            best.min(xy_delta(refined, target))
        }
        Curve::Cubic {
            p0,
            p1,
            p2,
            p3,
            weights,
        } => {
            let mut best_t = 0.0;
            let mut best = f64::MAX;
            for step in 0..=16 {
                let t = step as f64 / 16.0;
                let distance = xy_delta(cubic_point(&[*p0, *p1, *p2, *p3], weights, t), target);
                if distance < best {
                    best = distance;
                    best_t = t;
                }
            }
            let t = refine_cubic(&[*p0, *p1, *p2, *p3], weights, best_t, target);
            best.min(xy_delta(
                cubic_point(&[*p0, *p1, *p2, *p3], weights, t),
                target,
            ))
        }
    }
}

/// Keep the portions of `curves` that lie inside a convex polygon.
pub(crate) fn clip_curves(curves: &[Curve], polygon: &[Vector2]) -> Vec<Curve> {
    if polygon.len() < 3 {
        return curves.to_vec();
    }
    let mut out = Vec::new();
    for curve in curves {
        match curve {
            Curve::Line { start, end } => {
                if let Some((start, end)) = super::clip::clip_segment(*start, *end, polygon) {
                    out.push(Curve::Line { start, end });
                }
            }
            Curve::Elliptic {
                center,
                u,
                v,
                start,
                sweep,
            } => out.extend(clip_elliptic(*center, *u, *v, *start, *sweep, polygon)),
            Curve::Cubic {
                p0,
                p1,
                p2,
                p3,
                weights,
            } => {
                let hom = cubic_hom([*p0, *p1, *p2, *p3], weights);
                out.extend(clip_cubic(&hom, polygon, 0));
            }
        }
    }
    out
}

/// [`clip_curves`] for a stroke whose linetype pattern is drawn from its arc
/// length. Each kept piece runs the way its source curve does, and comes with
/// the arc length along `curves` at which it starts, measured as
/// [`extract_range`] measures it.
pub(crate) fn clip_curves_along(curves: &[Curve], polygon: &[Vector2]) -> Vec<(Curve, f64)> {
    let mut out = Vec::new();
    let mut origin = 0.0;
    for curve in curves {
        if polygon.len() < 3 {
            out.push((curve.clone(), origin));
            origin += curve_length(curve);
            continue;
        }
        match curve {
            Curve::Line { start, end } => {
                if let Some((from, to)) = super::clip::clip_segment(*start, *end, polygon) {
                    out.push((
                        Curve::Line {
                            start: from,
                            end: to,
                        },
                        origin + (from - *start).length(),
                    ));
                }
            }
            Curve::Elliptic {
                center,
                u,
                v,
                start,
                sweep,
            } => {
                let mut pieces = clip_elliptic(*center, *u, *v, *start, *sweep, polygon);
                // The pieces come out with increasing parameters: turn them
                // back to the curve's own direction.
                if *sweep < 0.0 {
                    pieces.reverse();
                }
                for piece in pieces {
                    let Curve::Elliptic {
                        start: piece_start,
                        sweep: piece_sweep,
                        ..
                    } = piece
                    else {
                        continue;
                    };
                    let (from, sweep_out) = if *sweep < 0.0 {
                        (piece_start + piece_sweep, -piece_sweep)
                    } else {
                        (piece_start, piece_sweep)
                    };
                    out.push((
                        Curve::Elliptic {
                            center: *center,
                            u: *u,
                            v: *v,
                            start: from,
                            sweep: sweep_out,
                        },
                        origin + elliptic_length(*u, *v, *start, from - *start),
                    ));
                }
            }
            Curve::Cubic {
                p0,
                p1,
                p2,
                p3,
                weights,
            } => {
                let points = [*p0, *p1, *p2, *p3];
                let hom = cubic_hom(points, weights);
                for (piece, t0) in clip_cubic_along(&hom, polygon, 0, 0.0, 1.0) {
                    out.push((piece, origin + cubic_length(&points, weights, 0.0, t0)));
                }
            }
        }
        origin += curve_length(curve);
    }
    out
}

/// [`clip_cubic`] for the cubic `points` covering the parameters `[t0, t1]` of
/// its source, with the source parameter at which each piece starts.
fn clip_cubic_along(
    points: &[[f64; 4]],
    polygon: &[Vector2],
    depth: usize,
    t0: f64,
    t1: f64,
) -> Vec<(Curve, f64)> {
    let cartesian_points: Vec<Vector3> = points.iter().copied().map(cartesian).collect();
    if cartesian_points
        .iter()
        .all(|point| super::clip::point_inside(*point, polygon))
    {
        return vec![(cubic_from_hom(points), t0)];
    }
    if outside_one_edge(&cartesian_points, polygon) {
        return Vec::new();
    }
    if depth >= 10 {
        let mid = cartesian(de_casteljau(points, 0.5));
        return if super::clip::point_inside(mid, polygon) {
            vec![(cubic_from_hom(points), t0)]
        } else {
            Vec::new()
        };
    }
    let (left, right) = split_hom(points, 0.5);
    let mid = (t0 + t1) * 0.5;
    let mut out = clip_cubic_along(&left, polygon, depth + 1, t0, mid);
    out.extend(clip_cubic_along(&right, polygon, depth + 1, mid, t1));
    out
}

fn elliptic_point(center: Vector3, u: Vector3, v: Vector3, t: f64) -> Vector3 {
    let (sin, cos) = t.sin_cos();
    center + u * cos + v * sin
}

fn elliptic_speed(u: Vector3, v: Vector3, t: f64) -> f64 {
    let (sin, cos) = t.sin_cos();
    (u * -sin + v * cos).length()
}

/// Arc length of `center + u cos t + v sin t` for `t` in
/// `[start, start + sweep]`.
fn elliptic_length(u: Vector3, v: Vector3, start: f64, sweep: f64) -> f64 {
    // A circle (`u` and `v` orthogonal and of one length) has a constant speed.
    let (uu, vv, uv) = (u.dot(&u), v.dot(&v), u.dot(&v));
    let scale = (uu + vv).max(1e-300);
    if (uu - vv).abs() <= 1e-9 * scale && uv.abs() <= 1e-9 * scale {
        return uu.sqrt() * sweep.abs();
    }
    // Simpson's rule, on an even number of intervals of at most 1/64 turn.
    let steps = 2 * ((sweep.abs() * 32.0 / TAU).ceil() as usize).max(1);
    let h = sweep / steps as f64;
    let mut acc = elliptic_speed(u, v, start) + elliptic_speed(u, v, start + sweep);
    for step in 1..steps {
        let weight = if step % 2 == 1 { 4.0 } else { 2.0 };
        acc += weight * elliptic_speed(u, v, start + h * step as f64);
    }
    (acc * h / 3.0).abs()
}

fn elliptic_parameter_at(u: Vector3, v: Vector3, start: f64, sweep: f64, fraction: f64) -> f64 {
    let fraction = fraction.clamp(0.0, 1.0);
    if fraction <= 0.0 {
        return start;
    }
    if fraction >= 1.0 {
        return start + sweep;
    }
    let target = elliptic_length(u, v, start, sweep) * fraction;
    let mut low = 0.0;
    let mut high = 1.0;
    for _ in 0..24 {
        let mid = (low + high) * 0.5;
        let length = elliptic_length(u, v, start, sweep * mid);
        if length < target {
            low = mid;
        } else {
            high = mid;
        }
    }
    start + sweep * (low + high) * 0.5
}

fn trim_curve(curve: &Curve, start_fraction: f64, end_fraction: f64) -> Curve {
    let start_fraction = start_fraction.clamp(0.0, 1.0);
    let end_fraction = end_fraction.clamp(start_fraction, 1.0);
    match *curve {
        Curve::Line { start, end } => {
            let delta = end - start;
            Curve::Line {
                start: start + delta * start_fraction,
                end: start + delta * end_fraction,
            }
        }
        Curve::Elliptic {
            center,
            u,
            v,
            start,
            sweep,
        } => {
            let from = elliptic_parameter_at(u, v, start, sweep, start_fraction);
            let to = elliptic_parameter_at(u, v, start, sweep, end_fraction);
            Curve::Elliptic {
                center,
                u,
                v,
                start: from,
                sweep: to - from,
            }
        }
        Curve::Cubic {
            p0,
            p1,
            p2,
            p3,
            weights,
        } => {
            let points = [p0, p1, p2, p3];
            let t0 = cubic_parameter_at(&points, &weights, start_fraction);
            let t1 = cubic_parameter_at(&points, &weights, end_fraction);
            let hom = cubic_hom(points, &weights);
            cubic_from_hom(&split_range(&hom, t0, t1))
        }
    }
}

fn point_at_fraction(curve: &Curve, fraction: f64) -> Vector3 {
    let fraction = fraction.clamp(0.0, 1.0);
    match *curve {
        Curve::Line { start, end } => start + (end - start) * fraction,
        Curve::Elliptic {
            center,
            u,
            v,
            start,
            sweep,
        } => elliptic_point(
            center,
            u,
            v,
            elliptic_parameter_at(u, v, start, sweep, fraction),
        ),
        Curve::Cubic {
            p0,
            p1,
            p2,
            p3,
            weights,
        } => {
            let points = [p0, p1, p2, p3];
            cubic_point(
                &points,
                &weights,
                cubic_parameter_at(&points, &weights, fraction),
            )
        }
    }
}

fn cubic_point(points: &[Vector3; 4], weights: &[f64; 4], t: f64) -> Vector3 {
    let basis = bernstein(t);
    let mut acc = [0.0; 4];
    for index in 0..4 {
        let weight = basis[index] * weights[index].max(1e-12);
        acc[0] += points[index].x * weight;
        acc[1] += points[index].y * weight;
        acc[2] += points[index].z * weight;
        acc[3] += weight;
    }
    cartesian(acc)
}

fn bernstein(t: f64) -> [f64; 4] {
    let m = 1.0 - t;
    [m * m * m, 3.0 * m * m * t, 3.0 * m * t * t, t * t * t]
}

fn cubic_length(points: &[Vector3; 4], weights: &[f64; 4], t0: f64, t1: f64) -> f64 {
    let steps = 16;
    let mut acc = 0.0;
    let mut previous = cubic_point(points, weights, t0);
    for step in 1..=steps {
        let t = t0 + (t1 - t0) * step as f64 / steps as f64;
        let point = cubic_point(points, weights, t);
        acc += (point - previous).length();
        previous = point;
    }
    acc
}

fn cubic_parameter_at(points: &[Vector3; 4], weights: &[f64; 4], fraction: f64) -> f64 {
    let fraction = fraction.clamp(0.0, 1.0);
    if fraction <= 0.0 || fraction >= 1.0 {
        return fraction;
    }
    let total = cubic_length(points, weights, 0.0, 1.0);
    let target = total * fraction;
    let mut low = 0.0;
    let mut high = 1.0;
    for _ in 0..24 {
        let mid = (low + high) * 0.5;
        if cubic_length(points, weights, 0.0, mid) < target {
            low = mid;
        } else {
            high = mid;
        }
    }
    (low + high) * 0.5
}

fn cubic_hom(points: [Vector3; 4], weights: &[f64; 4]) -> [[f64; 4]; 4] {
    std::array::from_fn(|index| {
        let weight = weights[index].max(1e-12);
        [
            points[index].x * weight,
            points[index].y * weight,
            points[index].z * weight,
            weight,
        ]
    })
}

fn cartesian(point: [f64; 4]) -> Vector3 {
    let weight = if point[3].abs() < 1e-15 {
        1.0
    } else {
        point[3]
    };
    Vector3::new(point[0] / weight, point[1] / weight, point[2] / weight)
}

fn weight_of(point: [f64; 4]) -> f64 {
    if point[3].abs() < 1e-15 {
        1.0
    } else {
        point[3]
    }
}

fn cubic_from_hom(points: &[[f64; 4]]) -> Curve {
    let at = |index: usize| points[index.min(points.len() - 1)];
    Curve::Cubic {
        p0: cartesian(at(0)),
        p1: cartesian(at(1)),
        p2: cartesian(at(2)),
        p3: cartesian(at(3)),
        weights: [
            weight_of(at(0)),
            weight_of(at(1)),
            weight_of(at(2)),
            weight_of(at(3)),
        ],
    }
}

fn split_hom(points: &[[f64; 4]], t: f64) -> (Vec<[f64; 4]>, Vec<[f64; 4]>) {
    let mut rows = vec![points.to_vec()];
    for row in 1..points.len() {
        let previous = &rows[row - 1];
        let mut next = Vec::with_capacity(previous.len() - 1);
        for pair in previous.windows(2) {
            next.push(std::array::from_fn(|channel| {
                (1.0 - t) * pair[0][channel] + t * pair[1][channel]
            }));
        }
        rows.push(next);
    }
    let left: Vec<[f64; 4]> = rows.iter().map(|row| row[0]).collect();
    let right: Vec<[f64; 4]> = rows.iter().rev().map(|row| *row.last().unwrap()).collect();
    (left, right)
}

fn split_range(points: &[[f64; 4]; 4], t0: f64, t1: f64) -> [[f64; 4]; 4] {
    if t1 - t0 <= 1e-12 {
        let point = points[0];
        return [point, point, point, point];
    }
    let (_, right) = split_hom(points, t0);
    let local = if t0 >= 1.0 - 1e-12 {
        0.0
    } else {
        ((t1 - t0) / (1.0 - t0)).clamp(0.0, 1.0)
    };
    let (left, _) = split_hom(&right, local);
    std::array::from_fn(|index| left[index])
}

pub(crate) fn nurbs_curves(
    degree: usize,
    control: &[Vector3],
    weights: &[f64],
    knots: &[f64],
) -> Vec<Curve> {
    nurbs_curve_parts(degree, control, weights, knots)
        .into_iter()
        .map(|(curve, _, _)| curve)
        .collect()
}

/// Convert a NURBS curve to analytic pieces restricted to a parameter range.
///
/// The renderer needs the actual edge interval, rather than the complete
/// support curve stored in an ACIS `intcurve`. Keeping the source interval on
/// every cubic lets us trim the first and last pieces without turning the
/// boundary into a sampled polyline.
pub(crate) fn nurbs_curves_range(
    degree: usize,
    control: &[Vector3],
    weights: &[f64],
    knots: &[f64],
    start: f64,
    end: f64,
) -> Vec<Curve> {
    let mut parts = nurbs_curve_parts(degree, control, weights, knots);
    if parts.is_empty() || !start.is_finite() || !end.is_finite() {
        return Vec::new();
    }
    let reverse = end < start;
    let low = start.min(end);
    let high = start.max(end);
    let mut out = Vec::new();
    for (curve, part_start, part_end) in parts.drain(..) {
        let overlap_start = low.max(part_start);
        let overlap_end = high.min(part_end);
        if overlap_end - overlap_start <= 1e-12 || part_end - part_start <= 1e-12 {
            continue;
        }
        let from = (overlap_start - part_start) / (part_end - part_start);
        let to = (overlap_end - part_start) / (part_end - part_start);
        out.push(trim_curve_parameter(&curve, from, to));
    }
    if reverse {
        out.reverse();
        out = out.into_iter().map(reverse_curve).collect();
    }
    out
}

fn nurbs_curve_parts(
    degree: usize,
    control: &[Vector3],
    weights: &[f64],
    knots: &[f64],
) -> Vec<(Curve, f64, f64)> {
    let count = control.len();
    if count < 2 {
        return Vec::new();
    }
    let degree = degree.clamp(1, count - 1);
    let mut knots =
        if knots.len() == count + degree + 1 && knots.windows(2).all(|pair| pair[1] >= pair[0]) {
            knots.to_vec()
        } else {
            clamped_knots(degree, count)
        };
    let rational =
        weights.len() == count && weights.iter().any(|weight| (*weight - 1.0).abs() > 1e-12);
    let mut hom: Vec<[f64; 4]> = control
        .iter()
        .enumerate()
        .map(|(index, point)| {
            let weight = if rational && weights[index] > 0.0 {
                weights[index]
            } else {
                1.0
            };
            [point.x * weight, point.y * weight, point.z * weight, weight]
        })
        .collect();
    let mut interior = Vec::new();
    let domain_start = knots[degree];
    let domain_end = knots[knots.len() - degree - 1];
    if (domain_end - domain_start).is_nan() || domain_end - domain_start <= 1e-12 {
        return Vec::new();
    }
    for knot in knots.clone() {
        if knot > domain_start + 1e-10
            && knot < domain_end - 1e-10
            && interior
                .last()
                .is_none_or(|prev: &f64| (knot - prev).abs() > 1e-10)
        {
            interior.push(knot);
        }
    }
    // Every knot of the domain is raised to multiplicity `degree`, its two
    // ends included: a periodic (unclamped) knot vector has single knots
    // there, and its curve runs over the inner knots only. With the ends
    // raised, the control points between them are the Bézier points of the
    // spans, as they are from the start for a clamped vector.
    let mut raised = vec![domain_start];
    raised.extend(interior);
    raised.push(domain_end);
    for knot in raised {
        let have = knots
            .iter()
            .filter(|value| (**value - knot).abs() <= 1e-10)
            .count()
            .min(degree);
        for _ in have..degree {
            insert_knot(degree, &mut knots, &mut hom, knot);
        }
    }
    // The first Bézier span starts at the control point whose `degree`
    // following knots are the start of the domain.
    let Some(first) = knots
        .iter()
        .rposition(|knot| *knot <= domain_start + 1e-10)
        .and_then(|last_start| last_start.checked_sub(degree))
    else {
        return Vec::new();
    };
    let mut curves = Vec::new();
    let mut index = first;
    while index + degree < hom.len() && index + degree + 1 < knots.len() {
        let span = &hom[index..=index + degree];
        let span_start = knots[index + degree];
        let span_end = knots[index + degree + 1];
        if span_start >= domain_end - 1e-10 {
            break;
        }
        if span_end - span_start > 1e-12 {
            bezier_to_cubics_ranged(span, span_start, span_end, 0, &mut curves);
        }
        index += degree;
    }
    curves
}

fn clamped_knots(degree: usize, count: usize) -> Vec<f64> {
    let inner = count - degree;
    (0..count + degree + 1)
        .map(|index| {
            if index <= degree {
                0.0
            } else if index >= count {
                1.0
            } else {
                (index - degree) as f64 / inner as f64
            }
        })
        .collect()
}

fn find_span(degree: usize, knots: &[f64], u: f64) -> usize {
    let n = knots.len() - degree - 2;
    if u >= knots[n + 1] - 1e-14 {
        return n;
    }
    let mut low = degree;
    let mut high = n + 1;
    let mut mid = (low + high) / 2;
    while u < knots[mid] || u >= knots[mid + 1] {
        if u < knots[mid] {
            high = mid;
        } else {
            low = mid;
        }
        mid = (low + high) / 2;
        if high <= low + 1 {
            return low;
        }
    }
    mid
}

fn insert_knot(degree: usize, knots: &mut Vec<f64>, control: &mut Vec<[f64; 4]>, u: f64) {
    let n = control.len() - 1;
    let span = find_span(degree, knots, u);
    let mut next = vec![[0.0; 4]; control.len() + 1];
    let head = span.saturating_sub(degree);
    for index in 0..=head {
        next[index] = control[index];
    }
    for index in (span - degree + 1)..=span {
        let denom = knots[index + degree] - knots[index];
        let alpha = if denom.abs() < 1e-14 {
            0.0
        } else {
            (u - knots[index]) / denom
        };
        next[index] = std::array::from_fn(|channel| {
            (1.0 - alpha) * control[index - 1][channel] + alpha * control[index][channel]
        });
    }
    for index in (span + 1)..=(n + 1) {
        next[index] = control[index - 1];
    }
    knots.insert(span + 1, u);
    *control = next;
}

fn bezier_to_cubics(points: &[[f64; 4]], depth: usize) -> Vec<Curve> {
    match points.len() {
        0 | 1 => Vec::new(),
        2 => vec![Curve::Line {
            start: cartesian(points[0]),
            end: cartesian(points[1]),
        }],
        3 => bezier_to_cubics(&elevate_quadratic(points), depth),
        4 => vec![cubic_from_hom(points)],
        _ => {
            if depth >= 12 || cubic_fit_error(points) < 1e-8 {
                return vec![fitted_cubic(points)];
            }
            let (left, right) = split_hom(points, 0.5);
            let mut curves = bezier_to_cubics(&left, depth + 1);
            curves.extend(bezier_to_cubics(&right, depth + 1));
            curves
        }
    }
}

fn bezier_to_cubics_ranged(
    points: &[[f64; 4]],
    start: f64,
    end: f64,
    depth: usize,
    curves: &mut Vec<(Curve, f64, f64)>,
) {
    match points.len() {
        0 | 1 => {}
        2 => curves.push((
            Curve::Line {
                start: cartesian(points[0]),
                end: cartesian(points[1]),
            },
            start,
            end,
        )),
        3 => bezier_to_cubics_ranged(&elevate_quadratic(points), start, end, depth, curves),
        4 => curves.push((cubic_from_hom(points), start, end)),
        _ => {
            if depth >= 12 || cubic_fit_error(points) < 1e-8 {
                curves.push((fitted_cubic(points), start, end));
            } else {
                let (left, right) = split_hom(points, 0.5);
                let middle = (start + end) * 0.5;
                bezier_to_cubics_ranged(&left, start, middle, depth + 1, curves);
                bezier_to_cubics_ranged(&right, middle, end, depth + 1, curves);
            }
        }
    }
}

fn reverse_curve(curve: Curve) -> Curve {
    match curve {
        Curve::Line { start, end } => Curve::Line {
            start: end,
            end: start,
        },
        Curve::Elliptic {
            center,
            u,
            v,
            start,
            sweep,
        } => Curve::Elliptic {
            center,
            u,
            v,
            start: start + sweep,
            sweep: -sweep,
        },
        Curve::Cubic {
            p0,
            p1,
            p2,
            p3,
            weights,
        } => Curve::Cubic {
            p0: p3,
            p1: p2,
            p2: p1,
            p3: p0,
            weights: [weights[3], weights[2], weights[1], weights[0]],
        },
    }
}

/// Trim a curve by its native parameter fraction. This differs from
/// `trim_curve`, whose public callers use arc-length fractions for linetypes.
/// NURBS span ranges are parameter ranges, so using arc length here would move
/// the requested edge endpoints on non-uniform spline segments.
fn trim_curve_parameter(curve: &Curve, start_fraction: f64, end_fraction: f64) -> Curve {
    let start_fraction = start_fraction.clamp(0.0, 1.0);
    let end_fraction = end_fraction.clamp(start_fraction, 1.0);
    match *curve {
        Curve::Line { start, end } => {
            let delta = end - start;
            Curve::Line {
                start: start + delta * start_fraction,
                end: start + delta * end_fraction,
            }
        }
        Curve::Elliptic {
            center,
            u,
            v,
            start,
            sweep,
        } => Curve::Elliptic {
            center,
            u,
            v,
            start: start + sweep * start_fraction,
            sweep: sweep * (end_fraction - start_fraction),
        },
        Curve::Cubic {
            p0,
            p1,
            p2,
            p3,
            weights,
        } => {
            let hom = cubic_hom([p0, p1, p2, p3], &weights);
            cubic_from_hom(&split_range(&hom, start_fraction, end_fraction))
        }
    }
}

fn elevate_quadratic(points: &[[f64; 4]]) -> Vec<[f64; 4]> {
    let mut cubic = vec![[0.0; 4]; 4];
    cubic[0] = points[0];
    cubic[3] = points[2];
    for channel in 0..4 {
        cubic[1][channel] = (points[0][channel] + 2.0 * points[1][channel]) / 3.0;
        cubic[2][channel] = (2.0 * points[1][channel] + points[2][channel]) / 3.0;
    }
    cubic
}

fn fitted_cubic(points: &[[f64; 4]]) -> Curve {
    cubic_from_hom(&fitted_cubic_hom(points))
}

fn fitted_cubic_hom(points: &[[f64; 4]]) -> [[f64; 4]; 4] {
    let degree = (points.len() - 1) as f64;
    let scale = degree / 3.0;
    let mut cubic = [[0.0; 4]; 4];
    cubic[0] = points[0];
    cubic[3] = points[points.len() - 1];
    for channel in 0..4 {
        cubic[1][channel] = points[0][channel] + (points[1][channel] - points[0][channel]) * scale;
        cubic[2][channel] = points[points.len() - 1][channel]
            + (points[points.len() - 2][channel] - points[points.len() - 1][channel]) * scale;
    }
    cubic
}

fn cubic_fit_error(points: &[[f64; 4]]) -> f64 {
    let fitted = fitted_cubic_hom(points);
    [0.125, 0.25, 0.375, 0.5, 0.625, 0.75, 0.875]
        .into_iter()
        .map(|parameter| {
            let actual = de_casteljau(points, parameter);
            let approx = de_casteljau(&fitted, parameter);
            (cartesian(actual) - cartesian(approx)).length()
        })
        .fold(0.0, f64::max)
}

fn de_casteljau(points: &[[f64; 4]], t: f64) -> [f64; 4] {
    let mut row = points.to_vec();
    while row.len() > 1 {
        let mut next = Vec::with_capacity(row.len() - 1);
        for pair in row.windows(2) {
            next.push(std::array::from_fn(|channel| {
                (1.0 - t) * pair[0][channel] + t * pair[1][channel]
            }));
        }
        row = next;
    }
    row[0]
}

fn close_gap(curves: &mut Vec<Curve>) {
    let Some(first) = curves.first() else {
        return;
    };
    let Some(last) = curves.last() else {
        return;
    };
    let start = point_at_fraction(first, 0.0);
    let end = point_at_fraction(last, 1.0);
    if (end - start).length_squared() > 1e-12 {
        curves.push(Curve::Line {
            start: end,
            end: start,
        });
    }
}

fn xy_delta(point: Vector3, target: Vector3) -> f64 {
    let dx = point.x - target.x;
    let dy = point.y - target.y;
    (dx * dx + dy * dy).sqrt()
}

fn segment_xy(start: Vector3, end: Vector3, point: Vector2) -> f64 {
    let dx = end.x - start.x;
    let dy = end.y - start.y;
    let len2 = dx * dx + dy * dy;
    let t = if len2 <= 1e-18 {
        0.0
    } else {
        (((point.x - start.x) * dx + (point.y - start.y) * dy) / len2).clamp(0.0, 1.0)
    };
    let x = start.x + dx * t - point.x;
    let y = start.y + dy * t - point.y;
    (x * x + y * y).sqrt()
}

fn refine_elliptic(
    center: Vector3,
    u: Vector3,
    v: Vector3,
    start: f64,
    sweep: f64,
    target: Vector3,
    seed: f64,
) -> Vector3 {
    let mut t = seed;
    for _ in 0..6 {
        let (sin, cos) = t.sin_cos();
        let pos = center + u * cos + v * sin;
        let d1 = u * -sin + v * cos;
        let d2 = u * -cos + v * -sin;
        let diff = Vector3::new(pos.x - target.x, pos.y - target.y, 0.0);
        let slope = Vector3::new(d1.x, d1.y, 0.0);
        let curve = Vector3::new(d2.x, d2.y, 0.0);
        let f = diff.x * slope.x + diff.y * slope.y;
        let fp = slope.x * slope.x + slope.y * slope.y + diff.x * curve.x + diff.y * curve.y;
        if fp.abs() < 1e-12 {
            break;
        }
        t -= f / fp;
    }
    if !parameter_in_sweep(t, start, sweep) {
        let end = elliptic_point(center, u, v, start + sweep);
        let start_point = elliptic_point(center, u, v, start);
        if xy_delta(end, target) < xy_delta(start_point, target) {
            return end;
        }
        return start_point;
    }
    elliptic_point(center, u, v, t)
}

fn refine_cubic(points: &[Vector3; 4], weights: &[f64; 4], seed: f64, target: Vector3) -> f64 {
    let mut t = seed.clamp(0.0, 1.0);
    for _ in 0..6 {
        let dt = 1e-3;
        let left = cubic_point(points, weights, (t - dt).clamp(0.0, 1.0));
        let right = cubic_point(points, weights, (t + dt).clamp(0.0, 1.0));
        let mid = cubic_point(points, weights, t);
        let span = ((t + dt).clamp(0.0, 1.0) - (t - dt).clamp(0.0, 1.0)).max(1e-6);
        let slope_x = (right.x - left.x) / span;
        let slope_y = (right.y - left.y) / span;
        let diff_x = mid.x - target.x;
        let diff_y = mid.y - target.y;
        let f = diff_x * slope_x + diff_y * slope_y;
        let fp = slope_x * slope_x + slope_y * slope_y;
        if fp.abs() < 1e-12 {
            break;
        }
        t = (t - f / fp).clamp(0.0, 1.0);
    }
    t
}

fn parameter_in_sweep(t: f64, start: f64, sweep: f64) -> bool {
    if sweep.abs() >= TAU - 1e-6 {
        return true;
    }
    let rel = (t - start).rem_euclid(TAU);
    if sweep >= 0.0 {
        rel <= sweep + 1e-6
    } else {
        rel >= TAU + sweep - 1e-6 || rel <= 1e-6
    }
}

fn clip_elliptic(
    center: Vector3,
    u: Vector3,
    v: Vector3,
    start: f64,
    sweep: f64,
    polygon: &[Vector2],
) -> Vec<Curve> {
    let mut cuts = vec![start, start + sweep];
    for index in 0..polygon.len() {
        let edge_start = polygon[index];
        let edge_end = polygon[(index + 1) % polygon.len()];
        for hit in elliptic_edge_hits(center, u, v, edge_start, edge_end) {
            if let Some(t) = wrap_into_sweep(hit, start, sweep) {
                cuts.push(t);
            }
        }
    }
    cuts.sort_by(|left, right| left.partial_cmp(right).unwrap_or(std::cmp::Ordering::Equal));
    cuts.dedup_by(|left, right| (*left - *right).abs() < 1e-7);
    let mut out = Vec::new();
    for pair in cuts.windows(2) {
        let mid = (pair[0] + pair[1]) * 0.5;
        let point = elliptic_point(center, u, v, mid);
        if super::clip::point_inside(point, polygon) && pair[1] - pair[0] > 1e-7 {
            out.push(Curve::Elliptic {
                center,
                u,
                v,
                start: pair[0],
                sweep: pair[1] - pair[0],
            });
        }
    }
    out
}

fn wrap_into_sweep(t: f64, start: f64, sweep: f64) -> Option<f64> {
    if sweep.abs() >= TAU - 1e-6 {
        let mut rel = (t - start).rem_euclid(TAU);
        if rel > TAU - 1e-8 {
            rel = 0.0;
        }
        return Some(start + rel);
    }
    let rel = (t - start).rem_euclid(TAU);
    if sweep >= 0.0 {
        (rel <= sweep + 1e-6).then(|| start + rel.min(sweep))
    } else if rel >= TAU + sweep - 1e-6 {
        Some(start - (TAU - rel).min(-sweep))
    } else if rel <= 1e-6 {
        Some(start)
    } else {
        None
    }
}

fn elliptic_edge_hits(
    center: Vector3,
    u: Vector3,
    v: Vector3,
    start: Vector2,
    end: Vector2,
) -> Vec<f64> {
    let edge = Vector2::new(end.x - start.x, end.y - start.y);
    let cross = |x: f64, y: f64| x * edge.y - y * edge.x;
    let a = cross(u.x, u.y);
    let b = cross(v.x, v.y);
    let c = -cross(center.x - start.x, center.y - start.y);
    let radius = (a * a + b * b).sqrt();
    if radius < 1e-12 || c.abs() > radius + 1e-8 {
        return Vec::new();
    }
    let alpha = b.atan2(a);
    let delta = (c / radius).clamp(-1.0, 1.0).acos();
    let mut hits = Vec::new();
    for sign in [-1.0, 1.0] {
        let t = alpha + sign * delta;
        let point = elliptic_point(center, u, v, t);
        let len2 = edge.x * edge.x + edge.y * edge.y;
        if len2 <= 1e-18 {
            continue;
        }
        let s = ((point.x - start.x) * edge.x + (point.y - start.y) * edge.y) / len2;
        if (0.0..=1.0).contains(&s) {
            hits.push(t);
        }
    }
    hits
}

fn clip_cubic(points: &[[f64; 4]], polygon: &[Vector2], depth: usize) -> Vec<Curve> {
    if points.len() != 4 {
        return bezier_to_cubics(points, 0)
            .into_iter()
            .flat_map(|curve| clip_curves(&[curve], polygon))
            .collect();
    }
    clip_cubic_along(points, polygon, depth, 0.0, 1.0)
        .into_iter()
        .map(|(curve, _)| curve)
        .collect()
}

fn outside_one_edge(points: &[Vector3], polygon: &[Vector2]) -> bool {
    polygon.iter().enumerate().any(|(index, start)| {
        let end = polygon[(index + 1) % polygon.len()];
        points.iter().all(|point| {
            let cross =
                (end.x - start.x) * (point.y - start.y) - (end.y - start.y) * (point.x - start.x);
            cross < -1e-7
        })
    })
}

#[cfg(test)]
mod analytic_tests {
    use super::*;

    #[test]
    fn semicircle_bulge_matches_the_sampled_crown() {
        let start = Vector3::new(0.0, 0.0, 0.0);
        let end = Vector3::new(10.0, 0.0, 0.0);
        let curve = bulge_curve(start, end, 1.0);
        let Curve::Elliptic { sweep, .. } = curve else {
            panic!("bulge 1 is a semicircle");
        };
        assert!((sweep.abs() - std::f64::consts::PI).abs() < 1e-9);
        let crown = point_at_fraction(&curve, 0.5);
        let samples = super::super::compile::tessellate_bulge(start, end, 1.0);
        let sampled = samples[samples.len() / 2];
        assert!((crown - sampled).length() < 1e-4);
        assert!(crown.y.abs() > 4.0, "crown fell back to the chord");
        assert!((curve_length(&curve) - 5.0 * std::f64::consts::PI).abs() < 1e-6);
    }

    #[test]
    fn hatch_ring_follows_a_bulged_circle_closely() {
        let mut edge = crate::entities::PolylineEdge::new(Vec::new(), true);
        edge.add_vertex(Vector2::new(-100.0, 0.0), 1.0);
        edge.add_vertex(Vector2::new(100.0, 0.0), 1.0);
        let mut path = crate::entities::BoundaryPath::new();
        path.add_edge(crate::entities::BoundaryEdge::Polyline(edge));
        let mut hatch = Hatch::solid();
        hatch.paths.push(path.clone());
        let ring = path_ring(&hatch, &path);
        // Worst sagitta: the midpoint of each chord against the radius.
        let worst = (0..ring.len())
            .map(|i| {
                let mid = (ring[i] + ring[(i + 1) % ring.len()]) * 0.5;
                100.0 - (mid.x * mid.x + mid.y * mid.y).sqrt()
            })
            .fold(0.0_f64, f64::max);
        // 1/5000 of the extent of the boundary (its vertices span 200).
        assert!(worst <= 0.04 + 1e-9, "chord sags {worst} on a radius of 100");
        assert!(ring.len() < 200, "{} chords", ring.len());
    }

    #[test]
    fn clamped_cubic_is_one_bezier() {
        let points = vec![
            Vector3::new(0.0, 0.0, 0.0),
            Vector3::new(1.0, 2.0, 0.0),
            Vector3::new(2.0, -1.0, 0.0),
            Vector3::new(3.0, 0.0, 0.0),
        ];
        let spline = Spline::from_control_points(3, points.clone());
        let curves = spline_curves(&spline);
        assert_eq!(curves.len(), 1);
        let Curve::Cubic {
            p0,
            p1,
            p2,
            p3,
            weights,
        } = &curves[0]
        else {
            panic!("expected a cubic");
        };
        assert_eq!(weights, &[1.0, 1.0, 1.0, 1.0]);
        for (got, expect) in [p0, p1, p2, p3].into_iter().zip(&points) {
            assert!((*got - *expect).length() < 1e-9);
        }
    }

    #[test]
    fn rational_quarter_circle_stays_on_the_circle() {
        let w = std::f64::consts::FRAC_1_SQRT_2;
        let control = vec![
            Vector3::new(1.0, 0.0, 0.0),
            Vector3::new(1.0, 1.0, 0.0),
            Vector3::new(0.0, 1.0, 0.0),
        ];
        let knots = vec![0.0, 0.0, 0.0, 1.0, 1.0, 1.0];
        let curves = nurbs_curves(2, &control, &[1.0, w, 1.0], &knots);
        assert_eq!(curves.len(), 1);
        let Curve::Cubic {
            p0,
            p1,
            p2,
            p3,
            weights,
        } = &curves[0]
        else {
            panic!("quarter circle elevates to one cubic");
        };
        let mid = cubic_point(&[*p0, *p1, *p2, *p3], weights, 0.5);
        let radius = (mid.x * mid.x + mid.y * mid.y).sqrt();
        assert!(
            (radius - 1.0).abs() < 1e-5 && (mid.x - mid.y).abs() < 1e-5,
            "midpoint {mid:?} left the quarter circle"
        );
    }

    #[test]
    fn trimmed_nurbs_curve_keeps_parameter_endpoints_and_direction() {
        let control = vec![
            Vector3::new(0.0, 0.0, 0.0),
            Vector3::new(1.0, 3.0, 0.0),
            Vector3::new(2.0, -2.0, 0.0),
            Vector3::new(4.0, 4.0, 0.0),
            Vector3::new(6.0, -1.0, 0.0),
            Vector3::new(8.0, 0.0, 0.0),
        ];
        let knots = vec![0.0; 6]
            .into_iter()
            .chain(vec![1.0; 6])
            .collect::<Vec<_>>();
        let forward = nurbs_curves_range(5, &control, &[], &knots, 0.2, 0.8);
        assert!(!forward.is_empty());
        let start = point_at_fraction(forward.first().unwrap(), 0.0);
        let end = point_at_fraction(forward.last().unwrap(), 1.0);
        let reversed = nurbs_curves_range(5, &control, &[], &knots, 0.8, 0.2);
        assert!(!reversed.is_empty());
        let reverse_start = point_at_fraction(reversed.first().unwrap(), 0.0);
        let reverse_end = point_at_fraction(reversed.last().unwrap(), 1.0);
        assert!((start - reverse_end).length() < 1e-8);
        assert!((end - reverse_start).length() < 1e-8);
    }
}

#[cfg(test)]
mod hatch_clockwise_arc_tests {
    use super::*;
    use crate::entities::{
        BoundaryEdge, BoundaryPath, CircularArcEdge, EllipticArcEdge, LineEdge,
    };
    use std::f64::consts::FRAC_PI_2;

    fn line(a: (f64, f64), b: (f64, f64)) -> BoundaryEdge {
        BoundaryEdge::Line(LineEdge {
            start: Vector2::new(a.0, a.1),
            end: Vector2::new(b.0, b.1),
        })
    }

    /// Wedge (0,10) -> (10,0) clockwise, closed through the origin. DWG
    /// stores a clockwise edge's angles negated: the true clockwise arc from
    /// 90 deg to 0 deg is stored as -90 deg and 0.
    fn circular_hatch() -> Hatch {
        let mut path = BoundaryPath::new();
        path.add_edge(BoundaryEdge::CircularArc(CircularArcEdge {
            center: Vector2::new(0.0, 0.0),
            radius: 10.0,
            start_angle: -FRAC_PI_2,
            end_angle: 0.0,
            counter_clockwise: false,
        }));
        path.add_edge(line((10.0, 0.0), (0.0, 0.0)));
        path.add_edge(line((0.0, 0.0), (0.0, 10.0)));
        let mut hatch = Hatch::new();
        hatch.paths.push(path);
        hatch
    }

    /// Same wedge on an ellipse with semi-axes 10 and 5: (0,5) -> (10,0).
    fn elliptic_hatch() -> Hatch {
        let mut path = BoundaryPath::new();
        path.add_edge(BoundaryEdge::EllipticArc(EllipticArcEdge {
            center: Vector2::new(0.0, 0.0),
            major_axis_endpoint: Vector2::new(10.0, 0.0),
            minor_axis_ratio: 0.5,
            start_angle: -FRAC_PI_2,
            end_angle: 0.0,
            counter_clockwise: false,
        }));
        path.add_edge(line((10.0, 0.0), (0.0, 0.0)));
        path.add_edge(line((0.0, 0.0), (0.0, 5.0)));
        let mut hatch = Hatch::new();
        hatch.paths.push(path);
        hatch
    }

    fn assert_in_box(points: &[Vector3], max_x: f64, max_y: f64) {
        for p in points {
            assert!(
                p.x > -1e-6 && p.x < max_x + 1e-6 && p.y > -1e-6 && p.y < max_y + 1e-6,
                "point {p:?} outside [0,{max_x}]x[0,{max_y}]"
            );
        }
    }

    fn near(a: Vector3, x: f64, y: f64) -> bool {
        (a.x - x).abs() < 1e-6 && (a.y - y).abs() < 1e-6
    }

    fn check_ring(hatch: &Hatch, max_x: f64, max_y: f64, start: (f64, f64)) {
        let ring = path_ring(hatch, &hatch.paths[0]);
        assert!(ring.len() >= 4);
        assert_in_box(&ring, max_x, max_y);
        assert!(near(ring[0], start.0, start.1), "ring starts at {:?}", ring[0]);
    }

    fn check_curves(hatch: &Hatch, max_x: f64, max_y: f64, start: (f64, f64)) {
        let curves = boundary_curves(hatch, &hatch.paths[0]);
        match &curves[0] {
            Curve::Elliptic { center, u, v, start: t0, sweep } => {
                let at = |t: f64| *center + *u * t.cos() + *v * t.sin();
                let (a, b) = (at(*t0), at(*t0 + *sweep));
                assert!(near(a, start.0, start.1), "arc starts at {a:?}");
                assert!(near(b, 10.0, 0.0), "arc ends at {b:?}");
                assert!(*sweep < 0.0, "clockwise sweep must be negative");
                let samples: Vec<Vector3> =
                    (0..=16).map(|i| at(*t0 + *sweep * i as f64 / 16.0)).collect();
                assert_in_box(&samples, max_x, max_y);
            }
            other => panic!("expected an elliptic curve, got {other:?}"),
        }
    }

    #[test]
    fn clockwise_circular_edge_ring_is_continuous() {
        check_ring(&circular_hatch(), 10.0, 10.0, (0.0, 10.0));
    }

    #[test]
    fn clockwise_circular_edge_curve_is_continuous() {
        check_curves(&circular_hatch(), 10.0, 10.0, (0.0, 10.0));
    }

    #[test]
    fn clockwise_elliptic_edge_ring_is_continuous() {
        check_ring(&elliptic_hatch(), 10.0, 5.0, (0.0, 5.0));
    }

    #[test]
    fn clockwise_elliptic_edge_curve_is_continuous() {
        check_curves(&elliptic_hatch(), 10.0, 5.0, (0.0, 5.0));
    }
}
