//! Loops of a hatch that sit edge to edge are both filled: touching is not
//! lying inside.
#![cfg(feature = "render")]

use acadrust::entities::{BoundaryEdge, BoundaryPath, EntityType, Hatch, PolylineEdge};
use acadrust::render::{compile, CompileOptions};
use acadrust::types::Vector3;
use acadrust::CadDocument;

fn filled_area(loops: &[&[(f64, f64)]]) -> f64 {
    let mut hatch = Hatch::solid();
    for points in loops {
        let mut path = BoundaryPath::external();
        path.edges.push(BoundaryEdge::Polyline(PolylineEdge {
            vertices: points.iter().map(|&(x, y)| Vector3::new(x, y, 0.0)).collect(),
            is_closed: true,
        }));
        hatch.paths.push(path);
    }
    let mut doc = CadDocument::new();
    doc.add_entity(EntityType::Hatch(Box::new(hatch))).unwrap();
    compile(&doc, &CompileOptions::default())
        .fills
        .iter()
        .flat_map(|fill| fill.triangles.as_chunks::<3>().0.iter())
        .map(|t| (t[1] - t[0]).cross(&(t[2] - t[0])).length() / 2.0)
        .sum()
}

const WALL: &[(f64, f64)] = &[(0.0, 0.0), (10.0, 0.0), (10.0, 10.0), (0.0, 10.0)];

/// The second loop starts on the edge it shares with the first.
#[test]
fn loops_sharing_an_edge_are_both_filled() {
    let slab: &[(f64, f64)] = &[(10.0, 5.0), (10.0, 0.0), (30.0, 0.0), (30.0, 5.0)];
    let area = filled_area(&[WALL, slab]);
    assert!((area - 200.0).abs() < 1e-6, "filled {area}");
}

/// A loop inside another, touching its edge at its first corner, is a hole.
#[test]
fn a_hole_touching_the_edge_is_still_a_hole() {
    let hole: &[(f64, f64)] = &[(10.0, 5.0), (8.0, 4.0), (8.0, 6.0)];
    let area = filled_area(&[WALL, hole]);
    assert!((area - 98.0).abs() < 1e-6, "filled {area}");
}

/// The same on the other side, where the ray from the shared corner counts
/// the neighbour's far edge.
#[test]
fn a_neighbour_on_the_left_is_not_a_hole() {
    let slab: &[(f64, f64)] = &[(0.0, 5.0), (0.0, 0.0), (-20.0, 0.0), (-20.0, 5.0)];
    let area = filled_area(&[WALL, slab]);
    assert!((area - 200.0).abs() < 1e-6, "filled {area}");
}
