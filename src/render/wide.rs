//! Polylines with a width: the band each segment covers, joined as AutoCAD
//! joins them.
//!
//! A segment with a width is a band about its centre line: a trapezoid for a
//! straight segment (the width runs linearly from its start to its end
//! value, down to nothing), a ring sector for an arc (the width runs
//! linearly with the angle). AutoCAD's PLINE reference describes the joins:
//! the edges of adjacent wide segments are extended until they meet, except
//! at arcs that are not tangent, at very acute angles and when the polyline
//! has a dashed linetype, where each segment keeps its square ends. A
//! closed polyline is joined at its closing vertex like at any other.
//!
//! With `FILLMODE` off the bands are drawn as their outlines; with a
//! linetype the bands are cut into the dashes of the pattern.

use crate::types::Vector2;

/// Corners sharper than this (the angle between the two segments, in
/// degrees) are not mitered: the spike would be more than four half widths
/// long.
const MITER_MIN_ANGLE_DEGREES: f64 = 28.96;
/// Share of the outer radius a chord of a wide arc may sag: 3.6° a step, a
/// hundred to a full circle.
const WIDE_ARC_SAG: f64 = 5.0e-4;
/// Most chords of one wide arc segment.
const WIDE_ARC_MAX_STEPS: usize = 256;

/// A vertex of a wide polyline, in the plane of the polyline: where the
/// segment that starts here begins, its bulge and its two widths.
#[derive(Clone, Copy, Debug)]
pub(crate) struct WideVertex {
    pub point: Vector2,
    pub bulge: f64,
    pub start_width: f64,
    pub end_width: f64,
}

/// The band of one segment, or of one dash of it: the points of its left
/// and right edge, pairwise across the centre line.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Band {
    pub left: Vec<Vector2>,
    pub right: Vec<Vector2>,
}

impl Band {
    /// Two triangles per pair of consecutive cross sections.
    pub(crate) fn triangles(&self, out: &mut Vec<Vector2>) {
        for index in 1..self.left.len().min(self.right.len()) {
            let (a_left, a_right) = (self.left[index - 1], self.right[index - 1]);
            let (b_left, b_right) = (self.left[index], self.right[index]);
            if (a_left - a_right).length_squared() > 1e-24 {
                out.extend([a_left, b_left, a_right]);
            }
            if (b_left - b_right).length_squared() > 1e-24 {
                out.extend([b_left, b_right, a_right]);
            }
        }
    }

    /// The closed outline: the left edge, the far end, the right edge back
    /// and the near end.
    pub(crate) fn outline(&self) -> Vec<Vector2> {
        let mut ring: Vec<Vector2> = self.left.clone();
        ring.extend(self.right.iter().rev().copied());
        if let Some(first) = ring.first().copied() {
            ring.push(first);
        }
        ring.dedup_by(|a, b| (*a - *b).length_squared() <= 1e-24);
        ring
    }
}

/// One segment of the polyline that has a length.
#[derive(Clone, Copy, Debug)]
struct Segment {
    start: Vector2,
    end: Vector2,
    start_width: f64,
    end_width: f64,
    /// Centre, radius, start angle and signed sweep of an arc segment.
    arc: Option<(Vector2, f64, f64, f64)>,
    length: f64,
}

impl Segment {
    fn new(from: &WideVertex, to: Vector2) -> Option<Self> {
        let chord = (to - from.point).length();
        if !(chord.is_finite() && chord > 1e-12) {
            return None;
        }
        let width = |value: f64| if value.is_finite() { value.abs() } else { 0.0 };
        let mut segment = Self {
            start: from.point,
            end: to,
            start_width: width(from.start_width),
            end_width: width(from.end_width),
            arc: None,
            length: chord,
        };
        let bulge = from.bulge;
        if bulge.is_finite() && bulge.abs() > 1e-10 {
            let radius = chord * (1.0 + bulge * bulge) / (4.0 * bulge.abs());
            let offset = chord * (1.0 - bulge * bulge) / (4.0 * bulge);
            let along = (to - from.point) * (1.0 / chord);
            let center = (from.point + to) * 0.5 + Vector2::new(-along.y, along.x) * offset;
            let start = (from.point.y - center.y).atan2(from.point.x - center.x);
            let sweep = 4.0 * bulge.atan();
            segment.arc = Some((center, radius, start, sweep));
            segment.length = radius * sweep.abs();
        }
        Some(segment)
    }

    /// The point, the unit direction of travel and the half width at the
    /// fraction `t` of the segment.
    fn at(&self, t: f64) -> (Vector2, Vector2, f64) {
        let half = (self.start_width + (self.end_width - self.start_width) * t) * 0.5;
        match self.arc {
            None => {
                let along = (self.end - self.start) * (1.0 / (self.end - self.start).length());
                (self.start + (self.end - self.start) * t, along, half)
            }
            Some((center, radius, start, sweep)) => {
                let (sin, cos) = (start + sweep * t).sin_cos();
                let turn = sweep.signum();
                (
                    center + Vector2::new(cos, sin) * radius,
                    Vector2::new(-sin * turn, cos * turn),
                    half,
                )
            }
        }
    }

    fn widest(&self) -> f64 {
        self.start_width.max(self.end_width)
    }

    /// The band between the fractions `from` and `to`, with square ends.
    fn band(&self, from: f64, to: f64) -> Band {
        let steps = match self.arc {
            None => 1,
            Some((_, _, _, sweep)) => {
                // A sag that is a share of the radius is the same angle
                // for every radius.
                let step = 2.0 * (1.0 - WIDE_ARC_SAG).acos();
                let steps = (sweep.abs() * (to - from).abs() / step).ceil();
                if steps.is_finite() {
                    (steps as usize).clamp(2, WIDE_ARC_MAX_STEPS)
                } else {
                    2
                }
            }
        };
        let mut band = Band {
            left: Vec::with_capacity(steps + 1),
            right: Vec::with_capacity(steps + 1),
        };
        for step in 0..=steps {
            let t = from + (to - from) * step as f64 / steps as f64;
            let (point, along, half) = self.at(t);
            let side = Vector2::new(-along.y, along.x);
            band.left.push(point + side * half);
            band.right.push(point - side * half);
        }
        band
    }
}

/// Where the lines through `a` along `u` and through `b` along `v` meet.
fn meet(a: Vector2, u: Vector2, b: Vector2, v: Vector2) -> Option<Vector2> {
    let cross = u.x * v.y - u.y * v.x;
    if cross.abs() < 1e-12 {
        return None;
    }
    let t = ((b.x - a.x) * v.y - (b.y - a.y) * v.x) / cross;
    let point = a + u * t;
    (point.x.is_finite() && point.y.is_finite()).then_some(point)
}

/// Join the far end of `before` to the near end of `after`, two straight
/// segments that meet at a vertex: each edge is extended (or cut back) to
/// where it meets the same edge of the other segment.
fn miter(before: (&Segment, &mut Band), after: (&Segment, &mut Band)) {
    let (first, first_band) = before;
    let (second, second_band) = after;
    if first.arc.is_some() || second.arc.is_some() {
        // Tangent arcs meet as they are; others are not joined.
        return;
    }
    if first.widest() <= 1e-12 || second.widest() <= 1e-12 {
        return;
    }
    let u = (first.end - first.start) * (1.0 / (first.end - first.start).length());
    let v = (second.end - second.start) * (1.0 / (second.end - second.start).length());
    // The angle between the segments at the vertex: a half turn when they
    // run on straight.
    let between = (-(u.x * v.x + u.y * v.y)).clamp(-1.0, 1.0).acos();
    if between < MITER_MIN_ANGLE_DEGREES.to_radians() {
        return;
    }
    let (Some(&left_a), Some(&right_a)) = (first_band.left.first(), first_band.right.first())
    else {
        return;
    };
    let (Some(&left_b), Some(&right_b)) = (second_band.left.last(), second_band.right.last())
    else {
        return;
    };
    let (n1, n2) = (first_band.left.len() - 1, first_band.right.len() - 1);
    let left = meet(
        left_a,
        first_band.left[n1] - left_a,
        left_b,
        second_band.left[0] - left_b,
    );
    let right = meet(
        right_a,
        first_band.right[n2] - right_a,
        right_b,
        second_band.right[0] - right_b,
    );
    // Segments in line (or tapering edges that never meet) keep their ends.
    let (Some(left), Some(right)) = (left, right) else {
        return;
    };
    // A join further than the spike limit allows is left alone (edges of
    // tapering segments can meet far away).
    let reach = 4.0 * first.widest().max(second.widest());
    if (left - first.end).length() > reach || (right - first.end).length() > reach {
        return;
    }
    first_band.left[n1] = left;
    first_band.right[n2] = right;
    second_band.left[0] = left;
    second_band.right[0] = right;
}

/// The bands of a wide polyline and the stretches without a width.
#[derive(Debug, Default)]
pub(crate) struct WideGeometry {
    /// One band per segment with a width, or per dash of one.
    pub bands: Vec<Band>,
    /// The centre lines of the segments (or dashes) without a width: they
    /// are drawn as plain lines.
    pub hairlines: Vec<Vec<Vector2>>,
}

/// How a wide polyline is dashed: the fitted runs over a length (the whole
/// polyline with `PLINEGEN`, else each segment on its own).
pub(crate) struct Dashes<'a> {
    pub whole: bool,
    /// The dashes `(from, to)` of a stretch of the given length, in drawing
    /// units along it. `None`: the stretch is continuous.
    pub runs: &'a dyn Fn(f64, bool) -> Option<Vec<(f64, f64)>>,
}

/// The bands of the polyline through `vertices`. Without `dashes` the
/// segments are joined; with them every dash is a band of its own.
pub(crate) fn wide_geometry(
    vertices: &[WideVertex],
    closed: bool,
    dashes: Option<&Dashes<'_>>,
) -> WideGeometry {
    let count = vertices.len();
    let spans = if closed && count >= 2 {
        count
    } else {
        count.saturating_sub(1)
    };
    let segments: Vec<Segment> = (0..spans)
        .filter_map(|index| {
            Segment::new(&vertices[index], vertices[(index + 1) % count].point)
        })
        .collect();
    let mut geometry = WideGeometry::default();
    if segments.is_empty() {
        return geometry;
    }
    if let Some(dashes) = dashes {
        dashed(&segments, closed, dashes, &mut geometry);
        return geometry;
    }
    let mut bands: Vec<Band> = segments
        .iter()
        .map(|segment| segment.band(0.0, 1.0))
        .collect();
    // Segments that follow each other in the vertex list (zero-length ones
    // between them passed over) are joined; a closed polyline also at its
    // closing vertex.
    let joined = |a: &Segment, b: &Segment| (a.end - b.start).length() <= 1e-9 * (1.0 + a.length);
    for index in 1..segments.len() {
        if joined(&segments[index - 1], &segments[index]) {
            let (head, tail) = bands.split_at_mut(index);
            miter(
                (&segments[index - 1], &mut head[index - 1]),
                (&segments[index], &mut tail[0]),
            );
        }
    }
    if closed && segments.len() >= 2 {
        let last = segments.len() - 1;
        if joined(&segments[last], &segments[0]) {
            let (head, tail) = bands.split_at_mut(last);
            miter(
                (&segments[last], &mut tail[0]),
                (&segments[0], &mut head[0]),
            );
        }
    }
    for (segment, band) in segments.iter().zip(bands) {
        if segment.widest() <= 1e-12 {
            geometry.hairlines.push(band.left);
        } else {
            geometry.bands.push(band);
        }
    }
    geometry
}

fn dashed(segments: &[Segment], closed: bool, dashes: &Dashes<'_>, geometry: &mut WideGeometry) {
    let mut emit = |segment: &Segment, from: f64, to: f64| {
        if to - from <= 1e-12 {
            return;
        }
        let band = segment.band(from, to);
        if segment.widest() <= 1e-12 {
            geometry.hairlines.push(band.left);
        } else {
            geometry.bands.push(band);
        }
    };
    if !dashes.whole {
        for segment in segments {
            match (dashes.runs)(segment.length, false) {
                None => emit(segment, 0.0, 1.0),
                Some(runs) => {
                    for (from, to) in runs {
                        emit(
                            segment,
                            (from / segment.length).clamp(0.0, 1.0),
                            (to / segment.length).clamp(0.0, 1.0),
                        );
                    }
                }
            }
        }
        return;
    }
    let total: f64 = segments.iter().map(|segment| segment.length).sum();
    let Some(runs) = (dashes.runs)(total, closed) else {
        for segment in segments {
            emit(segment, 0.0, 1.0);
        }
        return;
    };
    let mut offset = 0.0;
    let mut next = 0;
    for segment in segments {
        let end = offset + segment.length;
        // Runs come in order: skip those that end before this segment.
        while next < runs.len() && runs[next].1 <= offset {
            next += 1;
        }
        let mut index = next;
        while index < runs.len() && runs[index].0 < end {
            let (from, to) = runs[index];
            emit(
                segment,
                ((from - offset) / segment.length).clamp(0.0, 1.0),
                ((to - offset) / segment.length).clamp(0.0, 1.0),
            );
            index += 1;
        }
        offset = end;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn vertex(x: f64, y: f64, width: f64) -> WideVertex {
        WideVertex {
            point: Vector2::new(x, y),
            bulge: 0.0,
            start_width: width,
            end_width: width,
        }
    }

    fn area(geometry: &WideGeometry) -> f64 {
        let mut triangles = Vec::new();
        for band in &geometry.bands {
            band.triangles(&mut triangles);
        }
        triangles
            .as_chunks::<3>().0.iter()
            .map(|t| {
                ((t[1].x - t[0].x) * (t[2].y - t[0].y) - (t[2].x - t[0].x) * (t[1].y - t[0].y))
                    .abs()
                    / 2.0
            })
            .sum()
    }

    #[test]
    fn right_angle_is_mitered_on_both_edges() {
        let geometry = wide_geometry(
            &[
                vertex(0.0, 0.0, 2.0),
                vertex(10.0, 0.0, 2.0),
                vertex(10.0, 10.0, 2.0),
            ],
            false,
            None,
        );
        assert_eq!(geometry.bands.len(), 2);
        let first = &geometry.bands[0];
        // Travelling +x the left edge is above: it is cut back to (9, 1),
        // the right one runs on to (11, -1).
        assert!((first.left[1] - Vector2::new(9.0, 1.0)).length() < 1e-12);
        assert!((first.right[1] - Vector2::new(11.0, -1.0)).length() < 1e-12);
        assert_eq!(geometry.bands[1].left[0], first.left[1]);
        assert!((area(&geometry) - 40.0).abs() < 1e-12);
    }

    #[test]
    fn segments_of_different_widths_meet_where_their_edges_cross() {
        let geometry = wide_geometry(
            &[
                vertex(0.0, 0.0, 2.0),
                vertex(10.0, 0.0, 4.0),
                vertex(10.0, 10.0, 4.0),
            ],
            false,
            None,
        );
        // The upper edge y = 1 meets the left edge x = 8 of the wider leg.
        assert!((geometry.bands[0].left[1] - Vector2::new(8.0, 1.0)).length() < 1e-12);
        assert!((geometry.bands[0].right[1] - Vector2::new(12.0, -1.0)).length() < 1e-12);
    }

    #[test]
    fn outline_of_a_band_is_one_closed_loop() {
        let geometry = wide_geometry(
            &[vertex(0.0, 0.0, 2.0), vertex(10.0, 0.0, 2.0)],
            false,
            None,
        );
        let outline = geometry.bands[0].outline();
        assert_eq!(outline.len(), 5);
        assert_eq!(outline[0], outline[4]);
    }

    #[test]
    fn dashes_cut_each_segment_or_the_whole() {
        let vertices = [
            vertex(0.0, 0.0, 2.0),
            vertex(4.0, 0.0, 2.0),
            vertex(4.0, 4.0, 2.0),
        ];
        let runs = |length: f64, _closed: bool| -> Option<Vec<(f64, f64)>> {
            Some(vec![(0.0, 1.0), (length - 1.0, length)])
        };
        let each = wide_geometry(
            &vertices,
            false,
            Some(&Dashes {
                whole: false,
                runs: &runs,
            }),
        );
        assert_eq!(each.bands.len(), 4);
        let whole = wide_geometry(
            &vertices,
            false,
            Some(&Dashes {
                whole: true,
                runs: &runs,
            }),
        );
        assert_eq!(whole.bands.len(), 2);
        assert!((area(&whole) - 4.0).abs() < 1e-12);
        // A dash that runs over the corner is two bands with square ends.
        let over = |_: f64, _: bool| -> Option<Vec<(f64, f64)>> { Some(vec![(3.0, 5.0)]) };
        let corner = wide_geometry(
            &vertices,
            false,
            Some(&Dashes {
                whole: true,
                runs: &over,
            }),
        );
        assert_eq!(corner.bands.len(), 2);
    }

    #[test]
    fn hostile_numbers_do_not_panic() {
        for bad in [f64::NAN, f64::INFINITY, 1e308, -1e308] {
            let mut vertices = [
                vertex(0.0, 0.0, bad),
                vertex(bad, 1.0, 2.0),
                vertex(3.0, bad, bad),
            ];
            vertices[0].bulge = bad;
            let geometry = wide_geometry(&vertices, true, None);
            let mut triangles = Vec::new();
            for band in &geometry.bands {
                band.triangles(&mut triangles);
            }
        }
    }
}
