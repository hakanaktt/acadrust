//! What lies outside a clip polygon: the "inverted" clip of an underlay.
//!
//! The geometry is cut in the XY plane. A polyline is split where it
//! crosses the polygon and its parts outside are kept. A triangle minus a
//! convex polygon with the sides `e1 … en` is the union of the convex
//! parts "inside `e1 … e(i-1)` and outside `ei`"; a concave polygon is
//! taken out as its convex pieces, one after the other.

use crate::types::{Vector2, Vector3};

/// A corner of a triangle list: its point and, for a picture, where in the
/// picture it is.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct ClipVertex {
    pub point: Vector3,
    pub uv: [f32; 2],
}

fn side(a: Vector2, b: Vector2, point: Vector3) -> f64 {
    (b.x - a.x) * (point.y - a.y) - (b.y - a.y) * (point.x - a.x)
}

/// The part of a convex polygon to the left of `a → b` (`keep_left`) or to
/// its right.
fn half(polygon: &[ClipVertex], a: Vector2, b: Vector2, keep_left: bool) -> Vec<ClipVertex> {
    let inside = |vertex: &ClipVertex| {
        let at = side(a, b, vertex.point);
        if keep_left { at >= 0.0 } else { at <= 0.0 }
    };
    let mut out = Vec::with_capacity(polygon.len() + 1);
    for (index, current) in polygon.iter().enumerate() {
        let next = &polygon[(index + 1) % polygon.len()];
        if inside(current) {
            out.push(*current);
        }
        if inside(current) != inside(next) {
            let (from, to) = (side(a, b, current.point), side(a, b, next.point));
            let t = from / (from - to);
            out.push(ClipVertex {
                point: current.point + (next.point - current.point) * t,
                uv: [
                    current.uv[0] + (next.uv[0] - current.uv[0]) * t as f32,
                    current.uv[1] + (next.uv[1] - current.uv[1]) * t as f32,
                ],
            });
        }
    }
    out
}

fn ring_area(ring: &[Vector2]) -> f64 {
    let mut doubled = 0.0;
    for (index, point) in ring.iter().enumerate() {
        let next = ring[(index + 1) % ring.len()];
        doubled += point.x * next.y - next.x * point.y;
    }
    doubled / 2.0
}

/// The triangles (three corners each) of what `triangles` cover outside
/// every one of the convex `pieces`.
pub(crate) fn triangles_outside(triangles: &[ClipVertex], pieces: &[Vec<Vector2>]) -> Vec<ClipVertex> {
    let mut parts: Vec<Vec<ClipVertex>> = triangles.as_chunks::<3>().0.iter().map(|triangle| triangle.to_vec()).collect();
    for piece in pieces {
        if piece.len() < 3 {
            continue;
        }
        // Counter-clockwise: the inside of the piece is to the left of
        // each side.
        let mut ring = piece.clone();
        if ring_area(&ring) < 0.0 {
            ring.reverse();
        }
        let mut next = Vec::with_capacity(parts.len());
        for part in parts {
            let mut inside = part;
            for index in 0..ring.len() {
                let (a, b) = (ring[index], ring[(index + 1) % ring.len()]);
                let outside = half(&inside, a, b, false);
                if outside.len() >= 3 {
                    next.push(outside);
                }
                inside = half(&inside, a, b, true);
                if inside.len() < 3 {
                    break;
                }
            }
        }
        parts = next;
    }
    let mut out = Vec::new();
    for part in parts {
        for index in 1..part.len().saturating_sub(1) {
            let triangle = [part[0], part[index], part[index + 1]];
            let (u, v) = (triangle[1].point - triangle[0].point, triangle[2].point - triangle[0].point);
            if (u.x * v.y - u.y * v.x).abs() > 1e-18 {
                out.extend(triangle);
            }
        }
    }
    out
}

fn contains(polygon: &[Vector2], point: Vector3) -> bool {
    let mut inside = false;
    let mut previous = polygon.len() - 1;
    for current in 0..polygon.len() {
        let (a, b) = (polygon[current], polygon[previous]);
        if (a.y > point.y) != (b.y > point.y) && point.x < (b.x - a.x) * (point.y - a.y) / (b.y - a.y) + a.x {
            inside = !inside;
        }
        previous = current;
    }
    inside
}

/// The parts of the polyline `points` outside `polygon`.
pub(crate) fn polyline_outside(points: &[Vector3], polygon: &[Vector2]) -> Vec<Vec<Vector3>> {
    if polygon.len() < 3 {
        return vec![points.to_vec()];
    }
    let mut pieces: Vec<Vec<Vector3>> = Vec::new();
    let mut open: Vec<Vector3> = Vec::new();
    for pair in points.windows(2) {
        let (start, end) = (pair[0], pair[1]);
        let mut cuts = vec![0.0, 1.0];
        for index in 0..polygon.len() {
            let (a, b) = (polygon[index], polygon[(index + 1) % polygon.len()]);
            let (from, to) = (side(a, b, start), side(a, b, end));
            if (from > 0.0) == (to > 0.0) || (from - to).abs() < 1e-300 {
                continue;
            }
            let t = from / (from - to);
            // The crossing lies on the side itself, not only on its line.
            let hit = start + (end - start) * t;
            let along = ((hit.x - a.x) * (b.x - a.x) + (hit.y - a.y) * (b.y - a.y))
                / ((b.x - a.x).powi(2) + (b.y - a.y).powi(2)).max(1e-300);
            if (0.0..=1.0).contains(&along) {
                cuts.push(t);
            }
        }
        cuts.sort_by(f64::total_cmp);
        for span in cuts.windows(2) {
            let (from, to) = (span[0], span[1]);
            let kept = to - from > 1e-12 && !contains(polygon, start + (end - start) * ((from + to) / 2.0));
            if !kept {
                if open.len() >= 2 {
                    pieces.push(std::mem::take(&mut open));
                }
                open.clear();
                continue;
            }
            let (a, b) = (start + (end - start) * from, start + (end - start) * to);
            if open.last().is_none_or(|last| (*last - a).length_squared() > 1e-24) {
                if open.len() >= 2 {
                    pieces.push(std::mem::take(&mut open));
                }
                open.clear();
                open.push(a);
            }
            open.push(b);
        }
    }
    if open.len() >= 2 {
        pieces.push(open);
    }
    pieces
}

#[cfg(test)]
mod tests {
    use super::*;

    fn vertex(x: f64, y: f64) -> ClipVertex {
        ClipVertex {
            point: Vector3::new(x, y, 0.0),
            uv: [x as f32 / 10.0, y as f32 / 10.0],
        }
    }

    fn area(triangles: &[ClipVertex]) -> f64 {
        triangles
            .as_chunks::<3>().0.iter()
            .map(|t| (t[1].point - t[0].point).cross(&(t[2].point - t[0].point)).length() / 2.0)
            .sum()
    }

    fn square(x: f64, y: f64, side: f64) -> Vec<Vector2> {
        vec![Vector2::new(x, y), Vector2::new(x + side, y), Vector2::new(x + side, y + side), Vector2::new(x, y + side)]
    }

    #[test]
    fn a_hole_is_cut_out_of_two_triangles() {
        let quad = [vertex(0.0, 0.0), vertex(10.0, 0.0), vertex(10.0, 10.0), vertex(0.0, 0.0), vertex(10.0, 10.0), vertex(0.0, 10.0)];
        let outside = triangles_outside(&quad, &[square(4.0, 4.0, 2.0)]);
        assert!((area(&outside) - 96.0).abs() < 1e-9);
        // The picture coordinates follow the points.
        for corner in &outside {
            assert!((f64::from(corner.uv[0]) - corner.point.x / 10.0).abs() < 1e-6);
        }
        // Clockwise pieces, and two pieces after each other.
        let mut clockwise = square(4.0, 4.0, 2.0);
        clockwise.reverse();
        let both = triangles_outside(&quad, &[clockwise, square(0.0, 0.0, 1.0)]);
        assert!((area(&both) - 95.0).abs() < 1e-9);
        assert!(triangles_outside(&quad, &[square(-1.0, -1.0, 12.0)]).is_empty());
        assert!((area(&triangles_outside(&quad, &[square(20.0, 20.0, 5.0)])) - 100.0).abs() < 1e-9);
    }

    #[test]
    fn a_line_through_the_polygon_keeps_its_two_ends() {
        let line = [Vector3::new(0.0, 5.0, 0.0), Vector3::new(10.0, 5.0, 0.0), Vector3::new(10.0, 20.0, 0.0)];
        let pieces = polyline_outside(&line, &square(4.0, 4.0, 2.0));
        assert_eq!(pieces.len(), 2);
        assert_eq!(pieces[0], vec![Vector3::new(0.0, 5.0, 0.0), Vector3::new(4.0, 5.0, 0.0)]);
        assert_eq!(pieces[1][0], Vector3::new(6.0, 5.0, 0.0));
        assert_eq!(pieces[1].len(), 3, "the part after the polygon runs on round the corner");
        assert!(polyline_outside(&[Vector3::new(4.5, 5.0, 0.0), Vector3::new(5.5, 5.0, 0.0)], &square(4.0, 4.0, 2.0)).is_empty());
    }
}
