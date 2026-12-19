//! Catmull-Clark subdivision of a MESH entity, with creases.
//!
//! A MESH stores its base cage and a smoothness level (0 to 4 in AutoCAD):
//! the surface shown is the cage subdivided that many times. One step puts
//! a point in every face (its centre) and on every edge, moves every vertex,
//! and makes one quadrilateral per corner of a face.
//!
//! An edge with a crease stays sharp: its point is its middle and its ends
//! move along the crease only (a vertex with two sharp edges), or not at all
//! (three or more: a corner). A crease value counts the levels it holds for
//! and loses one at each step; a negative value (AutoCAD writes -1 for
//! "always") never wears off. An edge with one face, the border of an open
//! mesh, is sharp in the same way. A value between 0 and 1 blends the sharp
//! and the smooth rule.
//!
//! The level is capped at [`MAX_SUBDIVISION_LEVEL`], and lowered until the
//! surface has at most [`MAX_SUBDIVIDED_FACES`] faces.

use std::collections::BTreeMap;

use crate::types::Vector3;

/// The highest smoothness level drawn (AutoCAD's own limit).
pub(crate) const MAX_SUBDIVISION_LEVEL: usize = 4;
/// Most faces of a subdivided mesh: a level that would give more is not
/// reached.
pub(crate) const MAX_SUBDIVIDED_FACES: usize = 200_000;

/// A crease that never wears off.
const ALWAYS: f64 = f64::INFINITY;

struct Edge {
    faces: Vec<usize>,
    sharpness: f64,
    /// Index of the edge's point among the new vertices.
    point: usize,
}

fn key(a: usize, b: usize) -> (usize, usize) {
    (a.min(b), a.max(b))
}

/// The surface of the cage (`vertices`, `faces`, creases as `(start, end,
/// value)`) at `level`: its vertices and its faces.
pub(crate) fn subdivide(
    vertices: &[Vector3],
    faces: &[Vec<usize>],
    creases: &[(usize, usize, f64)],
    level: usize,
) -> (Vec<Vector3>, Vec<Vec<usize>>) {
    let mut vertices = vertices.to_vec();
    // Faces that name a vertex that is not there, or fewer than three, are
    // left out.
    let mut faces: Vec<Vec<usize>> = faces
        .iter()
        .filter(|face| face.len() >= 3 && face.iter().all(|index| *index < vertices.len()))
        .cloned()
        .collect();
    let mut sharp: BTreeMap<(usize, usize), f64> = BTreeMap::new();
    for &(start, end, value) in creases {
        if start != end && value.is_finite() && value != 0.0 {
            sharp.insert(key(start, end), if value < 0.0 { ALWAYS } else { value });
        }
    }
    for _ in 0..level.min(MAX_SUBDIVISION_LEVEL) {
        let corners: usize = faces.iter().map(Vec::len).sum();
        if faces.is_empty() || corners > MAX_SUBDIVIDED_FACES {
            break;
        }
        (vertices, faces, sharp) = step(&vertices, &faces, &sharp);
    }
    (vertices, faces)
}

type Step = (Vec<Vector3>, Vec<Vec<usize>>, BTreeMap<(usize, usize), f64>);

fn step(vertices: &[Vector3], faces: &[Vec<usize>], sharp: &BTreeMap<(usize, usize), f64>) -> Step {
    let count = vertices.len();
    let centres: Vec<Vector3> = faces
        .iter()
        .map(|face| face.iter().fold(Vector3::ZERO, |sum, index| sum + vertices[*index]) / face.len() as f64)
        .collect();
    let mut edges: BTreeMap<(usize, usize), Edge> = BTreeMap::new();
    for (index, face) in faces.iter().enumerate() {
        for corner in 0..face.len() {
            let (a, b) = (face[corner], face[(corner + 1) % face.len()]);
            if a == b {
                continue;
            }
            edges
                .entry(key(a, b))
                .or_insert_with(|| Edge { faces: Vec::new(), sharpness: 0.0, point: 0 })
                .faces
                .push(index);
        }
    }
    // New vertices: the moved old ones, then the face points, then the
    // edge points.
    let mut points: Vec<Vector3> = Vec::with_capacity(count + faces.len() + edges.len());
    points.extend_from_slice(vertices);
    points.extend_from_slice(&centres);
    for (ends, edge) in &mut edges {
        // An edge of one face is a border, one of more than two cannot be
        // smooth either.
        edge.sharpness = if edge.faces.len() == 2 { sharp.get(ends).copied().unwrap_or(0.0) } else { ALWAYS };
        edge.point = points.len();
        let middle = (vertices[ends.0] + vertices[ends.1]) / 2.0;
        let smooth = if edge.faces.len() == 2 {
            (vertices[ends.0] + vertices[ends.1] + centres[edge.faces[0]] + centres[edge.faces[1]]) / 4.0
        } else {
            middle
        };
        let hold = edge.sharpness.clamp(0.0, 1.0);
        points.push(middle * hold + smooth * (1.0 - hold));
    }
    // What meets at each vertex.
    let mut around_faces: Vec<Vec<usize>> = vec![Vec::new(); count];
    for (index, face) in faces.iter().enumerate() {
        for vertex in face {
            around_faces[*vertex].push(index);
        }
    }
    let mut around_edges: Vec<Vec<(usize, f64)>> = vec![Vec::new(); count];
    for (ends, edge) in &edges {
        around_edges[ends.0].push((ends.1, edge.sharpness));
        around_edges[ends.1].push((ends.0, edge.sharpness));
    }
    for vertex in 0..count {
        let (own, meeting) = (vertices[vertex], &around_edges[vertex]);
        if meeting.is_empty() || around_faces[vertex].is_empty() {
            continue;
        }
        let valence = meeting.len() as f64;
        let face_average = around_faces[vertex].iter().fold(Vector3::ZERO, |sum, face| sum + centres[*face])
            / around_faces[vertex].len() as f64;
        let middle_average =
            meeting.iter().fold(Vector3::ZERO, |sum, (other, _)| sum + (own + vertices[*other]) / 2.0) / valence;
        let smooth = (face_average + middle_average * 2.0 + own * (valence - 3.0)) / valence;
        let creased: Vec<&(usize, f64)> = meeting.iter().filter(|(_, sharpness)| *sharpness > 0.0).collect();
        points[vertex] = match creased.as_slice() {
            [] | [_] => smooth,
            [first, second] => {
                let along = (vertices[first.0] + own * 6.0 + vertices[second.0]) / 8.0;
                let hold = ((first.1 + second.1) / 2.0).clamp(0.0, 1.0);
                along * hold + smooth * (1.0 - hold)
            }
            _ => own,
        };
    }
    let mut next_faces = Vec::with_capacity(faces.iter().map(Vec::len).sum());
    let mut next_sharp = BTreeMap::new();
    for (index, face) in faces.iter().enumerate() {
        let centre = count + index;
        for corner in 0..face.len() {
            let vertex = face[corner];
            let (after, before) = (face[(corner + 1) % face.len()], face[(corner + face.len() - 1) % face.len()]);
            let (Some(out), Some(back)) = (edges.get(&key(vertex, after)), edges.get(&key(before, vertex))) else {
                continue;
            };
            next_faces.push(vec![vertex, out.point, centre, back.point]);
            // Both halves of a creased edge keep the crease, one level less.
            for half in [out, back] {
                let left = if half.sharpness.is_infinite() { ALWAYS } else { half.sharpness - 1.0 };
                if left > 0.0 && half.faces.len() == 2 {
                    next_sharp.insert(key(vertex, half.point), left);
                }
            }
        }
    }
    (points, next_faces, next_sharp)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cube() -> (Vec<Vector3>, Vec<Vec<usize>>) {
        let vertices = (0..8)
            .map(|i| {
                let side = |bit: usize| if i >> bit & 1 == 1 { 1.0 } else { -1.0 };
                Vector3::new(side(0), side(1), side(2))
            })
            .collect();
        let faces =
            vec![vec![0, 2, 3, 1], vec![4, 5, 7, 6], vec![0, 1, 5, 4], vec![2, 6, 7, 3], vec![0, 4, 6, 2], vec![1, 3, 7, 5]];
        (vertices, faces)
    }

    #[test]
    fn one_step_of_a_cube() {
        let (vertices, faces) = cube();
        let (points, quads) = subdivide(&vertices, &faces, &[], 1);
        assert_eq!((points.len(), quads.len()), (26, 24));
        // A corner moves to 5/9 of the way out, an edge point to 3/4.
        assert!((points[7] - Vector3::new(5.0 / 9.0, 5.0 / 9.0, 5.0 / 9.0)).length() < 1e-12, "{:?}", points[7]);
        assert!(points[14..].iter().all(|point| {
            let mut sizes = [point.x.abs(), point.y.abs(), point.z.abs()];
            sizes.sort_by(f64::total_cmp);
            sizes[0] < 1e-12 && (sizes[1] - 0.75).abs() < 1e-12 && (sizes[2] - 0.75).abs() < 1e-12
        }));
        assert!(quads.iter().all(|quad| quad.len() == 4));
    }

    #[test]
    fn creased_edges_stay_sharp_for_their_levels() {
        let (vertices, faces) = cube();
        let all: Vec<(usize, usize, f64)> = faces
            .iter()
            .flat_map(|face| (0..4).map(move |corner| (face[corner], face[(corner + 1) % 4], -1.0)))
            .collect();
        // Every edge creased for good: the cube stays a cube.
        let (points, _) = subdivide(&vertices, &faces, &all, 3);
        assert!(points.iter().all(|p| (p.x.abs().max(p.y.abs()).max(p.z.abs()) - 1.0).abs() < 1e-12));
        // A crease of one level holds for the first step only.
        let once: Vec<(usize, usize, f64)> = all.iter().map(|&(a, b, _)| (a, b, 1.0)).collect();
        let (first, _) = subdivide(&vertices, &faces, &once, 1);
        assert!((first[7] - Vector3::new(1.0, 1.0, 1.0)).length() < 1e-12);
        let (second, _) = subdivide(&vertices, &faces, &once, 2);
        assert!(second[7].x < 1.0 - 1e-6, "the corner rounds off once the crease is used up");
    }

    #[test]
    fn open_meshes_keep_their_border_and_levels_are_capped() {
        // One square: its border is a crease, along which its corners
        // round off (the border becomes a smooth closed curve).
        let square = vec![Vector3::new(0.0, 0.0, 0.0), Vector3::new(2.0, 0.0, 0.0), Vector3::new(2.0, 2.0, 0.0), Vector3::new(0.0, 2.0, 0.0)];
        let (points, quads) = subdivide(&square, &[vec![0, 1, 2, 3]], &[], 2);
        assert_eq!(quads.len(), 16);
        assert!(points.iter().all(|p| (0.0..=2.0).contains(&p.x) && (0.0..=2.0).contains(&p.y)));
        let (once, _) = subdivide(&square, &[vec![0, 1, 2, 3]], &[], 1);
        assert!((once[0] - Vector3::new(0.25, 0.25, 0.0)).length() < 1e-12, "{:?}", once[0]);
        assert!(points.iter().all(|p| p.z.abs() < 1e-12), "a flat mesh stays flat");
        let (_, capped) = subdivide(&square, &[vec![0, 1, 2, 3]], &[], 99);
        assert_eq!(capped.len(), 4usize.pow(MAX_SUBDIVISION_LEVEL as u32));
        // Faces that name no vertex are left out, and nothing panics.
        let (_, none) = subdivide(&square, &[vec![0, 1, 9], vec![0, 1]], &[(0, 0, 1.0), (0, 9, f64::NAN)], 2);
        assert!(none.is_empty());
    }
}
