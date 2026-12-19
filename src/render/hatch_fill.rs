//! Solid and gradient hatch fills, including holes.
//!
//! `Normal` keeps odd-parity islands. `Outer` fills only the outermost band.
//! `Ignore` fills the outer ring and drops every island.

use crate::entities::{BoundaryPathFlags, Hatch, HatchStyleType};
use crate::types::{Color, Vector2, Vector3};

use super::curves::{hatch_chord_tolerance, path_ring_with, to_world};

#[derive(Clone, Copy)]
struct V {
    x: f64,
    y: f64,
    z: f64,
}

impl V {
    fn from_point(point: Vector3) -> Self {
        Self {
            x: point.x,
            y: point.y,
            z: point.z,
        }
    }

    fn to_point(self) -> Vector3 {
        Vector3::new(self.x, self.y, self.z)
    }
}

/// Triangles in world coordinates, plus one RGB triple per vertex when the
/// hatch is a gradient. An empty color list means the entity style color.
pub(crate) fn solid_hatch(
    hatch: &Hatch,
    color_of: &dyn Fn(Color) -> [u8; 3],
) -> (Vec<Vector3>, Vec<[u8; 3]>) {
    // A text box path (flag 8) only keeps a label clear inside the area:
    // it never fills on its own, and it holds no boundary ring.
    let tolerance = hatch_chord_tolerance(hatch);
    let (rings, text_boxes): (Vec<Vec<V>>, Vec<bool>) = hatch
        .paths
        .iter()
        .map(|path| {
            (
                path_ring_with(hatch, path, tolerance),
                path.flags.bits() & BoundaryPathFlags::TEXTBOX.bits() != 0,
            )
        })
        .filter(|(ring, _)| ring.len() >= 3)
        .map(|(ring, text_box)| (ring.into_iter().map(V::from_point).collect(), text_box))
        .unzip();
    if rings.is_empty() {
        return (Vec::new(), Vec::new());
    }
    let mut parents = parents_of(&rings, &text_boxes);
    // A text box that crosses the ring it lies in, or overlaps another hole
    // (an island or a text box kept before it), would hand the triangulator
    // a hole outside its outer ring or overlapping holes, and the fill would
    // leak past the boundary. Such a box keeps no label clear: it is dropped.
    for index in 0..rings.len() {
        if !text_boxes[index] {
            continue;
        }
        let keep = parents[index].is_some_and(|parent| {
            lies_within(&rings[index], &rings[parent])
                && (0..rings.len()).all(|other| {
                    other == index
                        || other == parent
                        || (text_boxes[other] && parents[other].is_none())
                        || (text_boxes[other] && other > index)
                        || !overlaps(&rings[index], &rings[other])
                })
        });
        if !keep {
            parents[index] = None;
        }
    }
    let mut triangles = Vec::new();
    for (index, _) in rings.iter().enumerate() {
        if parents[index].is_some() || text_boxes[index] {
            continue;
        }
        match hatch.style {
            HatchStyleType::Ignore => {
                triangles.extend(triangulate(&rings[index], &[]));
            }
            HatchStyleType::Outer => {
                let holes = child_rings(&rings, &parents, index);
                triangles.extend(triangulate(&rings[index], &holes));
            }
            HatchStyleType::Normal => {
                append_parity(&rings, &parents, index, &mut triangles);
            }
        }
    }
    let (triangles, colors) = if hatch.gradient_color.is_enabled() {
        gradient_fill(hatch, triangles, color_of)
    } else {
        (triangles, Vec::new())
    };
    let points = triangles
        .into_iter()
        .map(|point| to_world(hatch, point.to_point()))
        .collect();
    (points, colors)
}

fn append_parity(rings: &[Vec<V>], parents: &[Option<usize>], index: usize, out: &mut Vec<V>) {
    let holes = child_rings(rings, parents, index);
    out.extend(triangulate(&rings[index], &holes));
    for (child, parent) in parents.iter().enumerate() {
        if *parent == Some(index) {
            for (island, island_parent) in parents.iter().enumerate() {
                if *island_parent == Some(child) {
                    append_parity(rings, parents, island, out);
                }
            }
        }
    }
}

fn child_rings<'a>(rings: &'a [Vec<V>], parents: &[Option<usize>], index: usize) -> Vec<&'a [V]> {
    parents
        .iter()
        .enumerate()
        .filter(|(_, parent)| **parent == Some(index))
        .map(|(child, _)| rings[child].as_slice())
        .collect()
}

fn triangulate(outer: &[V], holes: &[&[V]]) -> Vec<V> {
    if outer.len() < 3 {
        return Vec::new();
    }
    let mut data =
        Vec::with_capacity((outer.len() + holes.iter().map(|hole| hole.len()).sum::<usize>()) * 2);
    let mut hole_indices = Vec::new();
    for point in outer {
        data.push(point.x);
        data.push(point.y);
    }
    for hole in holes {
        if hole.len() < 3 {
            continue;
        }
        hole_indices.push(data.len() / 2);
        for point in *hole {
            data.push(point.x);
            data.push(point.y);
        }
    }
    let indices = crate::render::earcut(&data, &hole_indices);
    let z = outer[0].z;
    indices
        .into_iter()
        .map(|index| {
            let offset = index * 2;
            V {
                x: data[offset],
                y: data[offset + 1],
                z,
            }
        })
        .collect()
}

/// A point of `ring` that is not on `other`'s boundary, where inside and
/// outside can be told apart: loops of a hatch often share corners and
/// edges. A corner when one is clear, else the middle of an edge.
fn clear_of(ring: &[V], other: &[V]) -> Vector2 {
    let corners = ring.iter().map(|p| Vector2::new(p.x, p.y));
    let middles = (0..ring.len()).map(|i| {
        let (a, b) = (ring[i], ring[(i + 1) % ring.len()]);
        Vector2::new((a.x + b.x) / 2.0, (a.y + b.y) / 2.0)
    });
    corners
        .chain(middles)
        .find(|point| !on_boundary(other, *point))
        .unwrap_or(Vector2::new(ring[0].x, ring[0].y))
}

fn on_boundary(ring: &[V], point: Vector2) -> bool {
    (0..ring.len()).any(|i| {
        let (a, b) = (ring[i], ring[(i + 1) % ring.len()]);
        let (dx, dy) = (b.x - a.x, b.y - a.y);
        let long = dx * dx + dy * dy;
        let along = if long > 0.0 {
            (((point.x - a.x) * dx + (point.y - a.y) * dy) / long).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let (x, y) = (a.x + along * dx - point.x, a.y + along * dy - point.y);
        // A millionth of the edge: drawing coordinates can be in the millions.
        x * x + y * y <= (long * 1e-12).max(1e-12)
    })
}

fn parents_of(rings: &[Vec<V>], text_boxes: &[bool]) -> Vec<Option<usize>> {
    let mut parents = vec![None; rings.len()];
    for (index, ring) in rings.iter().enumerate() {
        let area = signed_area(ring).abs();
        let mut parent = None;
        let mut parent_area = f64::MAX;
        for (other, candidate) in rings.iter().enumerate() {
            if other == index || text_boxes[other] {
                continue;
            }
            let around = signed_area(candidate).abs();
            if around < parent_area && around > area && contains(candidate, clear_of(ring, candidate))
            {
                parent = Some(other);
                parent_area = around;
            }
        }
        parents[index] = parent;
    }
    parents
}

/// Most triangles a gradient fill is cut into so that its shape shows.
const GRADIENT_MAX_TRIANGLES: usize = 48_000;
/// Cells along each side of the grid a gradient fill is cut by.
const GRADIENT_GRID: usize = 24;

/// One of AutoCAD's nine gradient definitions: five shapes, four of them
/// with an inverted twin (the two colours swapped).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum GradientShape {
    Linear,
    Cylinder,
    Spherical,
    Hemispherical,
    Curved,
}

/// The shape a gradient name (DXF 470) stands for and whether it is the
/// inverted one. An unknown name is a linear gradient, as AutoCAD shows it.
pub(crate) fn gradient_shape(name: &str) -> (GradientShape, bool) {
    let upper = name.trim().to_ascii_uppercase();
    let (inverted, base) = match upper.strip_prefix("INV") {
        Some(rest) => (true, rest),
        None => (false, upper.as_str()),
    };
    let shape = match base {
        "CYLINDER" => GradientShape::Cylinder,
        "SPHERICAL" => GradientShape::Spherical,
        "HEMISPHERICAL" => GradientShape::Hemispherical,
        "CURVED" => GradientShape::Curved,
        _ => GradientShape::Linear,
    };
    (shape, inverted)
}

/// The frame a gradient is shaded in: the boundary's extent along the
/// gradient angle (`u`) and across it (`w`, to the left of `u`), about the
/// middle of that extent.
#[derive(Clone, Copy, Debug)]
pub(crate) struct GradientFrame {
    center: Vector2,
    cos: f64,
    sin: f64,
    /// Half the extent along `u`.
    pub(crate) half_u: f64,
    /// Half the extent along `w`.
    pub(crate) half_w: f64,
}

impl GradientFrame {
    pub(crate) fn new(points: impl Iterator<Item = Vector2>, angle: f64) -> Option<Self> {
        let angle = if angle.is_finite() { angle } else { 0.0 };
        let (sin, cos) = angle.sin_cos();
        let (mut low, mut high) = ([f64::MAX; 2], [f64::MIN; 2]);
        for point in points {
            if !(point.x.is_finite() && point.y.is_finite()) {
                continue;
            }
            let at = [point.x * cos + point.y * sin, -point.x * sin + point.y * cos];
            for axis in 0..2 {
                low[axis] = low[axis].min(at[axis]);
                high[axis] = high[axis].max(at[axis]);
            }
        }
        if low[0] > high[0] {
            return None;
        }
        let (mid_u, mid_w) = ((low[0] + high[0]) * 0.5, (low[1] + high[1]) * 0.5);
        Some(Self {
            center: Vector2::new(mid_u * cos - mid_w * sin, mid_u * sin + mid_w * cos),
            cos,
            sin,
            half_u: ((high[0] - low[0]) * 0.5).max(1e-9),
            half_w: ((high[1] - low[1]) * 0.5).max(1e-9),
        })
    }

    fn frame_point(&self, x: f64, y: f64) -> (f64, f64) {
        let (dx, dy) = (x - self.center.x, y - self.center.y);
        (dx * self.cos + dy * self.sin, -dx * self.sin + dy * self.cos)
    }

    fn plane_point(&self, u: f64, w: f64) -> (f64, f64) {
        (
            self.center.x + u * self.cos - w * self.sin,
            self.center.y + u * self.sin + w * self.cos,
        )
    }

    /// Where between the two colours the gradient is at (`u`, `w`): 0 is the
    /// first colour, 1 the second.
    ///
    /// The shapes follow the swatches of AutoCAD's gradient dialog. With `a`
    /// and `b` the half extents along and across the angle: a linear one
    /// runs from the first colour at `-a` to the second at `a`; a cylinder
    /// has the second colour as a band across the middle, falling to the
    /// first at both ends; a spherical one has it in the middle, falling off
    /// in a circle of radius
    /// `max(a, b)`; a hemispherical one is lit from below, the light centred
    /// under the lower side; a curved one is lit along the lower side with
    /// contours that bend upwards towards the ends. The falloff is a quarter
    /// cosine, the light of a round body. `shift` (0 "centered" … 1) moves
    /// the light towards the upper left of the frame, as the dialog's
    /// "Centered" option off does. Inverted shapes swap the colours.
    pub(crate) fn mix(&self, shape: GradientShape, inverted: bool, shift: f64, u: f64, w: f64) -> f64 {
        let (a, b) = (self.half_u, self.half_w);
        let shift = if shift.is_finite() { shift.clamp(0.0, 1.0) } else { 0.0 };
        let glow = |distance: f64| (std::f64::consts::FRAC_PI_2 * distance.clamp(0.0, 1.0)).cos();
        let t = match shape {
            GradientShape::Linear => {
                // Shifted, the second colour is reached three quarters of
                // the way along.
                let reach = 2.0 * a * (1.0 - shift * 0.25);
                ((u + a) / reach).clamp(0.0, 1.0)
            }
            GradientShape::Cylinder => {
                let peak = -shift * a * 0.5;
                let side = if u < peak { peak + a } else { a - peak };
                glow((u - peak).abs() / side.max(1e-12))
            }
            GradientShape::Spherical => {
                let radius = a.max(b);
                let offset = shift * radius * 0.5;
                glow((u + offset).hypot(w - offset) / radius)
            }
            GradientShape::Hemispherical => {
                let diagonal = a.hypot(b);
                let (cu, cw) = (-shift * diagonal * 0.5, -b - diagonal * 0.25);
                glow((u - cu).hypot(w - cw) / (2.0 * b + diagonal * 0.75))
            }
            GradientShape::Curved => {
                let along = (u + shift * a * 0.5) / a;
                glow((w + b) / (2.0 * b) + 0.25 * along * along)
            }
        };
        if inverted {
            1.0 - t
        } else {
            t
        }
    }
}

/// The colour stops of a gradient: the stored ones for a two-colour
/// gradient; for a one-colour gradient the colour and its shade or tint
/// (DXF 462: 0 black, 0.5 the colour itself, 1 white).
fn gradient_stops(
    gradient: &crate::entities::HatchGradientPattern,
    color_of: &dyn Fn(Color) -> [u8; 3],
) -> Vec<(f64, [u8; 3])> {
    let Some(first) = gradient.colors.first() else {
        return vec![(0.0, [255, 255, 255])];
    };
    if gradient.colors.len() == 1 || gradient.is_single_color {
        let base = color_of(first.color);
        let tint = if gradient.color_tint.is_finite() {
            gradient.color_tint.clamp(0.0, 1.0)
        } else {
            1.0
        };
        let (toward, amount) = if tint < 0.5 {
            (0, 1.0 - tint * 2.0)
        } else {
            (255, tint * 2.0 - 1.0)
        };
        let second = std::array::from_fn(|channel| lerp_u8(base[channel], toward, amount));
        return vec![(0.0, base), (1.0, second)];
    }
    let mut stops: Vec<(f64, [u8; 3])> = gradient
        .colors
        .iter()
        .map(|stop| (if stop.value.is_finite() { stop.value } else { 0.0 }, color_of(stop.color)))
        .collect();
    stops.sort_by(|a, b| a.0.total_cmp(&b.0));
    stops
}

fn sample_stops(stops: &[(f64, [u8; 3])], t: f64) -> [u8; 3] {
    let (Some(first), Some(last)) = (stops.first(), stops.last()) else {
        return [255, 255, 255];
    };
    if t <= first.0 {
        return first.1;
    }
    for pair in stops.windows(2) {
        if t <= pair[1].0 {
            let local = (t - pair[0].0) / (pair[1].0 - pair[0].0).max(1e-9);
            return std::array::from_fn(|channel| lerp_u8(pair[0].1[channel], pair[1].1[channel], local));
        }
    }
    last.1
}

/// Cut `triangles` by a grid in the gradient's frame and colour every
/// vertex, so that a shape that is not linear between the corners of the
/// boundary (a sphere's glow in the middle of a rectangle) shows.
///
/// A linear gradient needs no cut (the colour is linear over a triangle), a
/// cylinder only cuts along its angle. The grid has at most
/// [`GRADIENT_GRID`] cells a side and is halved until the fill stays under
/// [`GRADIENT_MAX_TRIANGLES`].
fn gradient_fill(
    hatch: &Hatch,
    triangles: Vec<V>,
    color_of: &dyn Fn(Color) -> [u8; 3],
) -> (Vec<V>, Vec<[u8; 3]>) {
    let gradient = &hatch.gradient_color;
    let stops = gradient_stops(gradient, color_of);
    let Some(frame) = GradientFrame::new(triangles.iter().map(|p| Vector2::new(p.x, p.y)), gradient.angle)
    else {
        return (triangles, Vec::new());
    };
    let (shape, inverted) = gradient_shape(&gradient.name);
    let shift = gradient.shift;
    let shifted = shift.is_finite() && shift > 1e-9;
    let (along, across) = match shape {
        GradientShape::Linear if !shifted => (false, false),
        GradientShape::Linear | GradientShape::Cylinder => (true, false),
        _ => (true, true),
    };
    let z = triangles.first().map_or(0.0, |p| p.z);
    let local: Vec<(f64, f64)> = triangles.iter().map(|p| frame.frame_point(p.x, p.y)).collect();
    let cell_of = |value: f64, half: f64, cells: usize| -> usize {
        let at = ((value + half) / (2.0 * half) * cells as f64).floor();
        if at.is_finite() {
            (at.max(0.0) as usize).min(cells - 1)
        } else {
            0
        }
    };
    let span = |triangle: &[(f64, f64)], axis: usize, half: f64, cells: usize| -> (usize, usize) {
        let pick = |p: &(f64, f64)| if axis == 0 { p.0 } else { p.1 };
        let low = triangle.iter().map(pick).fold(f64::MAX, f64::min);
        let high = triangle.iter().map(pick).fold(f64::MIN, f64::max);
        (cell_of(low, half, cells), cell_of(high, half, cells))
    };
    let mut grid = GRADIENT_GRID;
    let cells = loop {
        let (nu, nw) = (if along { grid } else { 1 }, if across { grid } else { 1 });
        let estimate: usize = local
            .as_chunks::<3>().0.iter()
            .map(|triangle| {
                let (u0, u1) = span(triangle, 0, frame.half_u, nu);
                let (w0, w1) = span(triangle, 1, frame.half_w, nw);
                (u1 - u0 + 1) * (w1 - w0 + 1) * 2
            })
            .sum();
        if estimate <= GRADIENT_MAX_TRIANGLES || grid == 1 {
            break (nu, nw);
        }
        grid /= 2;
    };
    let mut cut: Vec<(f64, f64)> = Vec::with_capacity(local.len());
    for triangle in local.as_chunks::<3>().0 {
        let (u0, u1) = span(triangle, 0, frame.half_u, cells.0);
        let (w0, w1) = span(triangle, 1, frame.half_w, cells.1);
        if u0 == u1 && w0 == w1 {
            cut.extend_from_slice(triangle);
            continue;
        }
        let edge = |index: usize, half: f64, count: usize| -half + 2.0 * half * index as f64 / count as f64;
        for iu in u0..=u1 {
            // The outermost cells are open: a vertex a rounding beyond the
            // frame stays in.
            let mut strip = triangle.to_vec();
            if iu > u0 {
                strip = clip_half(&strip, 0, edge(iu, frame.half_u, cells.0), true);
            }
            if iu < u1 {
                strip = clip_half(&strip, 0, edge(iu + 1, frame.half_u, cells.0), false);
            }
            for iw in w0..=w1 {
                let mut piece = strip.clone();
                if iw > w0 {
                    piece = clip_half(&piece, 1, edge(iw, frame.half_w, cells.1), true);
                }
                if iw < w1 {
                    piece = clip_half(&piece, 1, edge(iw + 1, frame.half_w, cells.1), false);
                }
                for index in 1..piece.len().saturating_sub(1) {
                    cut.extend_from_slice(&[piece[0], piece[index], piece[index + 1]]);
                }
            }
        }
    }
    let colors = cut
        .iter()
        .map(|&(u, w)| sample_stops(&stops, frame.mix(shape, inverted, shift, u, w)))
        .collect();
    let points = cut
        .into_iter()
        .map(|(u, w)| {
            let (x, y) = frame.plane_point(u, w);
            V { x, y, z }
        })
        .collect();
    (points, colors)
}

/// The part of a convex polygon on one side of the line `axis = limit`:
/// at or above it when `keep_above`, else at or below.
fn clip_half(polygon: &[(f64, f64)], axis: usize, limit: f64, keep_above: bool) -> Vec<(f64, f64)> {
    let value = |p: (f64, f64)| if axis == 0 { p.0 } else { p.1 };
    let inside = |p: (f64, f64)| if keep_above { value(p) >= limit } else { value(p) <= limit };
    let mut out = Vec::with_capacity(polygon.len() + 1);
    for (index, &current) in polygon.iter().enumerate() {
        let next = polygon[(index + 1) % polygon.len()];
        let (here, there) = (inside(current), inside(next));
        if here {
            out.push(current);
        }
        if here != there {
            let t = (limit - value(current)) / (value(next) - value(current));
            out.push((current.0 + (next.0 - current.0) * t, current.1 + (next.1 - current.1) * t));
        }
    }
    out
}

fn lerp_u8(from: u8, to: u8, t: f64) -> u8 {
    let t = t.clamp(0.0, 1.0);
    (from as f64 + (to as f64 - from as f64) * t).round() as u8
}

fn signed_area(ring: &[V]) -> f64 {
    let mut area = 0.0;
    for (index, point) in ring.iter().enumerate() {
        let next = ring[(index + 1) % ring.len()];
        area += point.x * next.y - next.x * point.y;
    }
    area * 0.5
}

/// Whether `inner` lies wholly inside `outer`: every vertex inside and no edge
/// crossing one of `outer`'s.
fn lies_within(inner: &[V], outer: &[V]) -> bool {
    let edges = |ring: &[V]| {
        let n = ring.len();
        (0..n).map(move |i| (ring[i], ring[(i + 1) % n])).collect::<Vec<_>>()
    };
    let outer_edges = edges(outer);
    inner
        .iter()
        .all(|point| contains(outer, Vector2::new(point.x, point.y)))
        && edges(inner).iter().all(|&(a, b)| {
            outer_edges
                .iter()
                .all(|&(c, d)| !segments_cross(a, b, c, d))
        })
}

/// Whether two rings share area: an edge of one crosses an edge of the
/// other, or one holds a vertex of the other.
fn overlaps(a: &[V], b: &[V]) -> bool {
    let inside = |ring: &[V], point: V| contains(ring, Vector2::new(point.x, point.y));
    let edge = |ring: &[V], i: usize| (ring[i], ring[(i + 1) % ring.len()]);
    inside(a, b[0])
        || inside(b, a[0])
        || (0..a.len()).any(|i| {
            let (p, q) = edge(a, i);
            (0..b.len()).any(|j| {
                let (r, s) = edge(b, j);
                segments_cross(p, q, r, s)
            })
        })
}

/// Whether segments `ab` and `cd` cross at a point inside both.
fn segments_cross(a: V, b: V, c: V, d: V) -> bool {
    let side = |p: V, q: V, r: V| (q.x - p.x) * (r.y - p.y) - (q.y - p.y) * (r.x - p.x);
    let (d1, d2) = (side(a, b, c), side(a, b, d));
    let (d3, d4) = (side(c, d, a), side(c, d, b));
    d1 * d2 < 0.0 && d3 * d4 < 0.0
}

fn contains(ring: &[V], point: Vector2) -> bool {
    if ring.len() < 3 {
        return false;
    }
    let mut inside = false;
    let mut previous = ring.len() - 1;
    for current in 0..ring.len() {
        let a = ring[current];
        let b = ring[previous];
        if (a.y > point.y) != (b.y > point.y) {
            let x = (b.x - a.x) * (point.y - a.y) / (b.y - a.y) + a.x;
            if point.x < x {
                inside = !inside;
            }
        }
        previous = current;
    }
    inside
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;

    /// One outer ring and 428 holes, 470 pairs of which overlap, 1 782
    /// vertices in all. `earcutr` spent about 21 s on it and returned 914
    /// triangles; `earcut` returns all of them in well under a second.
    #[test]
    fn overlapping_holes_triangulate_fast_and_completely() {
        type Ring = Vec<[f64; 2]>;
        let (outer, holes): (Ring, Vec<Ring>) =
            serde_json::from_str(include_str!("../../tests/data/hatch_428_overlapping_holes.json"))
                .unwrap();
        assert_eq!(holes.len(), 428);
        assert_eq!(outer.len() + holes.iter().map(Vec::len).sum::<usize>(), 1_782);

        let ring = |points: &Ring| -> Vec<V> {
            points.iter().map(|p| V { x: p[0], y: p[1], z: 0.0 }).collect()
        };
        let outer = ring(&outer);
        let holes: Vec<Vec<V>> = holes.iter().map(ring).collect();
        let hole_refs: Vec<&[V]> = holes.iter().map(Vec::as_slice).collect();

        let start = Instant::now();
        let vertices = triangulate(&outer, &hole_refs);
        let elapsed = start.elapsed();
        let triangles = vertices.len() / 3;
        eprintln!("{triangles} triangles in {elapsed:?}");

        assert!(elapsed.as_secs_f64() < 1.0, "triangulation too slow: {elapsed:?}");
        assert_eq!(triangles, 2_509, "incomplete triangulation");
    }
}
