//! A fill that a viewport shows nothing of is left out of the scene, not kept
//! with no triangles for every consumer to carry and skip.
#![cfg(feature = "render")]

use acadrust::entities::{
    BoundaryEdge, BoundaryPath, EntityType, Hatch, LwPolyline, PolylineEdge, Viewport,
};
use acadrust::render::{compile, CompileOptions, DisplaySpace, Scene};
use acadrust::types::{Vector2, Vector3};
use acadrust::CadDocument;

fn square(x: f64, y: f64) -> EntityType {
    let mut path = BoundaryPath::external();
    path.edges.push(BoundaryEdge::Polyline(PolylineEdge {
        vertices: [(x, y), (x + 2.0, y), (x + 2.0, y + 2.0), (x, y + 2.0)]
            .map(|(x, y)| Vector3::new(x, y, 0.0))
            .to_vec(),
        is_closed: true,
    }));
    let mut hatch = Hatch::solid();
    hatch.paths.push(path);
    EntityType::Hatch(Box::new(hatch))
}

/// A 20 by 20 viewport at scale 1 over one hatch in view and one far away,
/// with the given clip boundary, if any.
fn plotted(boundary: Option<&[(f64, f64)]>) -> Scene {
    let mut doc = CadDocument::new();
    doc.add_entity(square(-5.0, -5.0)).unwrap();
    doc.add_entity(square(500.0, 500.0)).unwrap();

    let mut viewport = Viewport::new();
    viewport.id = 2;
    viewport.width = 20.0;
    viewport.height = 20.0;
    viewport.view_height = 20.0;
    viewport.view_direction = Vector3::new(0.0, 0.0, 1.0);
    if let Some(points) = boundary {
        let mut outline =
            LwPolyline::from_points(points.iter().map(|&(x, y)| Vector2::new(x, y)).collect());
        outline.is_closed = true;
        viewport.clip_boundary_handle = doc
            .add_entity_to_layout(EntityType::LwPolyline(outline), "Layout1")
            .unwrap();
    }
    doc.add_entity_to_layout(EntityType::Viewport(Box::new(viewport)), "Layout1")
        .unwrap();

    let options = CompileOptions {
        space: DisplaySpace::Layout("Layout1".to_string()),
        ..CompileOptions::default()
    };
    compile(&doc, &options)
}

fn triangle_counts(scene: &Scene) -> Vec<usize> {
    scene
        .fills
        .iter()
        .map(|fill| fill.triangles.len() / 3)
        .collect()
}

#[test]
fn a_hatch_outside_the_window_leaves_no_fill() {
    let counts = triangle_counts(&plotted(None));
    assert_eq!(counts, [2], "triangles of each fill");
}

/// An L shaped window is clipped a piece at a time; no piece leaves an empty
/// fill behind.
#[test]
fn an_l_shaped_window_leaves_no_empty_fill() {
    let l = [
        (-10.0, -10.0),
        (10.0, -10.0),
        (10.0, 0.0),
        (0.0, 0.0),
        (0.0, 10.0),
        (-10.0, 10.0),
    ];
    let counts = triangle_counts(&plotted(Some(&l)));
    assert!(!counts.is_empty(), "the hatch in view is drawn");
    assert!(!counts.contains(&0), "triangles of each fill: {counts:?}");
}
