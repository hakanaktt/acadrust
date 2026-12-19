//! Thickness: an entity extruded along its normal.
//!
//! LINE, ARC, CIRCLE, LWPOLYLINE, 2D POLYLINE, TEXT, POINT, SOLID / TRACE
//! and SHAPE carry a thickness (DXF 39). AutoCAD draws such an entity as
//! the surface its geometry sweeps along the extrusion direction, by the
//! thickness (negative: the other way). Seen along the normal (the plan
//! view of a 2D drawing) nothing changes; from any other direction the
//! walls show.
//!
//! The extrusion is built from what the entity itself drew: every stroke
//! gets a copy at the top and edges that connect the two (at both ends of
//! a curve, at every vertex of a chain of straight segments, none on a
//! closed curve: a cylinder has no edge); a dot becomes a line; a fill (a
//! SOLID, the band of a wide polyline) gets its copy at the top and an edge
//! at each corner of its outline. When the visual style shades faces the
//! walls are fills with normals. Text in a TrueType font has no strokes to
//! extrude and stays flat, as in AutoCAD.

use crate::entities::EntityType;
use crate::types::Vector3;

use super::curves::map_curve;
use super::scene::{Fill, Stroke};

/// Most connecting edges one stroke gets: a chain with more vertices keeps
/// the edges of its two ends only.
const MAX_EDGES_PER_STROKE: usize = 256;
/// Most triangles of a fill whose outline is searched for walls and edges.
const MAX_OUTLINE_TRIANGLES: usize = 512;

/// The thickness and extrusion direction of `entity`, when it has one.
pub(crate) fn thickness_of(entity: &EntityType) -> Option<(f64, Vector3)> {
    let (thickness, normal) = match entity {
        EntityType::Line(line) => (line.thickness, line.normal),
        EntityType::Arc(arc) => (arc.thickness, arc.normal),
        EntityType::Circle(circle) => (circle.thickness, circle.normal),
        EntityType::LwPolyline(poly) => (poly.thickness, poly.normal),
        EntityType::Polyline2D(poly) => (poly.thickness, poly.normal),
        EntityType::Text(text) => (text.thickness, text.normal),
        EntityType::Point(point) => (point.thickness, point.normal),
        EntityType::Solid(solid) => (solid.thickness, solid.normal),
        EntityType::Shape(shape) => (shape.thickness, shape.normal),
        _ => return None,
    };
    let length = normal.length();
    (thickness.is_finite() && thickness.abs() > 1e-12 && length.is_finite() && length > 1e-12)
        .then(|| (thickness, normal / length))
}

/// What an extrusion adds to the scene.
#[derive(Default)]
pub(crate) struct Extrusion {
    /// Top copies and connecting edges, styled like the strokes they come
    /// from. A dot of the entity is replaced by its line: see `dots`.
    pub strokes: Vec<Stroke>,
    /// Indices, in the list of strokes given, of the dots a line replaced.
    pub dots: Vec<usize>,
    /// Top copies of the fills.
    pub fills: Vec<Fill>,
    /// Triangles of the walls with one normal per vertex, for styles that
    /// shade faces.
    pub walls: Vec<Vector3>,
    pub wall_normals: Vec<Vector3>,
}

fn finite(point: Vector3) -> bool {
    point.x.is_finite() && point.y.is_finite() && point.z.is_finite()
}

fn wall(extrusion: &mut Extrusion, a: Vector3, b: Vector3, offset: Vector3) {
    let normal = (b - a).cross(&offset);
    let length = normal.length();
    if !(length.is_finite() && length > 1e-18) {
        return;
    }
    let normal = normal / length;
    extrusion.walls.extend([a, b, b + offset, a, b + offset, a + offset]);
    extrusion.wall_normals.extend([normal; 6]);
}

/// Extrude `strokes` and `fills`, what one entity drew, by `offset`.
/// `walls` asks for the wall triangles too.
pub(crate) fn extrude(strokes: &[Stroke], fills: &[Fill], offset: Vector3, walls: bool) -> Extrusion {
    let mut extrusion = Extrusion::default();
    if !finite(offset) || offset.length_squared() <= 1e-24 {
        return extrusion;
    }
    let edge = |stroke: &Stroke, at: Vector3| {
        let mut line = stroke.clone();
        line.points = vec![at, at + offset];
        line.curves = Vec::new();
        line.pattern = None;
        line.closed = false;
        line.dot = false;
        line
    };
    for (index, stroke) in strokes.iter().enumerate() {
        let Some(&first) = stroke.points.first() else {
            continue;
        };
        if !stroke.points.iter().all(|point| finite(*point)) {
            continue;
        }
        if stroke.dot || stroke.points.len() == 1 {
            extrusion.strokes.push(edge(stroke, first));
            extrusion.dots.push(index);
            continue;
        }
        let mut top = stroke.clone();
        for point in &mut top.points {
            *point = *point + offset;
        }
        top.curves = top
            .curves
            .into_iter()
            .map(|curve| map_curve(curve, &|point| point + offset))
            .collect();
        extrusion.strokes.push(top);
        let last = stroke.points[stroke.points.len() - 1];
        let loops = stroke.closed || (first - last).length_squared() <= 1e-18;
        let corners = if stroke.curves.is_empty() {
            stroke.points.len() - usize::from(loops && !stroke.closed)
        } else {
            0
        };
        if corners > 0 && corners <= MAX_EDGES_PER_STROKE {
            for point in &stroke.points[..corners] {
                extrusion.strokes.push(edge(stroke, *point));
            }
        } else if !loops {
            extrusion.strokes.push(edge(stroke, first));
            extrusion.strokes.push(edge(stroke, last));
        }
        if walls {
            for pair in stroke.points.windows(2) {
                wall(&mut extrusion, pair[0], pair[1], offset);
            }
            if stroke.closed {
                wall(&mut extrusion, last, first, offset);
            }
        }
    }
    for fill in fills {
        if !fill.triangles.iter().all(|point| finite(*point)) {
            continue;
        }
        let mut top = fill.clone();
        for point in &mut top.triangles {
            *point = *point + offset;
        }
        top.analytic = None;
        extrusion.fills.push(top);
        if fill.triangles.len() / 3 > MAX_OUTLINE_TRIANGLES {
            continue;
        }
        // The outline: the sides that belong to one triangle only.
        let key = |point: Vector3| [point.x.to_bits(), point.y.to_bits(), point.z.to_bits()];
        let mut sides: Vec<([[u64; 3]; 2], Vector3, Vector3)> = Vec::new();
        for triangle in fill.triangles.as_chunks::<3>().0 {
            for corner in 0..3 {
                let (a, b) = (triangle[corner], triangle[(corner + 1) % 3]);
                let (ka, kb) = (key(a), key(b));
                if ka != kb {
                    sides.push((if ka < kb { [ka, kb] } else { [kb, ka] }, a, b));
                }
            }
        }
        sides.sort_by_key(|side| side.0);
        let mut corners: Vec<([u64; 3], Vector3)> = Vec::new();
        let mut index = 0;
        while index < sides.len() {
            let mut next = index + 1;
            while next < sides.len() && sides[next].0 == sides[index].0 {
                next += 1;
            }
            if next - index == 1 {
                let (_, a, b) = sides[index];
                corners.push((key(a), a));
                corners.push((key(b), b));
                if walls {
                    wall(&mut extrusion, a, b, offset);
                }
            }
            index = next;
        }
        corners.sort_by_key(|corner| corner.0);
        corners.dedup_by(|left, right| left.0 == right.0);
        let template = Stroke {
            points: Vec::new(),
            closed: false,
            dot: false,
            style: std::sync::Arc::clone(&fill.style),
            source: fill.source.clone(),
            path: fill.path,
            curves: Vec::new(),
            pattern: None,
            order: 0,
        };
        for (_, corner) in corners {
            extrusion.strokes.push(edge(&template, corner));
        }
    }
    extrusion
}
