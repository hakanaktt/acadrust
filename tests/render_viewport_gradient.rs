//! A gradient hatch that a layout viewport cuts keeps its colours: what is
//! left of it is shaded as it was before the cut.
#![cfg(feature = "render")]

use acadrust::entities::{
    BoundaryEdge, BoundaryPath, EntityType, GradientColorEntry, Hatch, PolylineEdge, Viewport,
};
use acadrust::render::{compile, CompileOptions, DisplaySpace, Fill};
use acadrust::types::{Color, Vector2, Vector3};
use acadrust::CadDocument;

/// The fills of a black to white linear gradient over model x -10..20,
/// y -10..10, seen through a viewport showing x -5.5..9.5, y -5..5 at two
/// paper units per unit.
fn cut_gradient() -> Vec<Fill> {
    let mut doc = CadDocument::new();
    let mut hatch = Hatch::solid();
    let corners = [(-10.0, -10.0), (20.0, -10.0), (20.0, 10.0), (-10.0, 10.0)];
    let mut path = BoundaryPath::external();
    path.add_edge(BoundaryEdge::Polyline(PolylineEdge::new(
        corners.iter().map(|&(x, y)| Vector2::new(x, y)).collect(),
        true,
    )));
    hatch.paths.push(path);
    hatch.gradient_color.enabled = true;
    hatch.gradient_color.name = "LINEAR".into();
    hatch.gradient_color.colors = [(0.0, 0), (1.0, 255)]
        .map(|(value, grey)| GradientColorEntry {
            value,
            color: Color::Rgb {
                r: grey,
                g: grey,
                b: grey,
            },
            color_name: None,
            book_name: None,
        })
        .to_vec();
    doc.add_entity(EntityType::Hatch(Box::new(hatch))).unwrap();

    let mut viewport = Viewport::new();
    viewport.id = 2;
    viewport.center = Vector3::ZERO;
    viewport.width = 30.0;
    viewport.height = 20.0;
    viewport.view_height = 10.0;
    viewport.view_target = Vector3::ZERO;
    viewport.view_center = Vector3::new(2.0, 0.0, 0.0);
    viewport.view_direction = Vector3::new(0.0, 0.0, 1.0);
    doc.add_entity_to_layout(EntityType::Viewport(Box::new(viewport)), "Layout1")
        .unwrap();

    let options = CompileOptions {
        space: DisplaySpace::Layout("Layout1".to_string()),
        ..CompileOptions::default()
    };
    let fills = compile(&doc, &options).fills;
    assert!(fills.iter().any(|f| !f.triangles.is_empty()), "no fill");
    fills
}

#[test]
fn a_cut_gradient_keeps_one_colour_per_corner() {
    for fill in cut_gradient() {
        assert_eq!(fill.vertex_rgb.len(), fill.triangles.len());
    }
}

#[test]
fn a_cut_gradient_is_shaded_as_before_the_cut() {
    for fill in cut_gradient() {
        assert_eq!(fill.vertex_rgb.len(), fill.triangles.len());
        for (point, rgb) in fill.triangles.iter().zip(&fill.vertex_rgb) {
            // Paper x back to model x, and where that is along the ramp.
            let x = point.x / 2.0 + 2.0;
            let grey = 255.0 * (x + 10.0) / 30.0;
            assert!(
                (f64::from(rgb[0]) - grey).abs() <= 1.0,
                "corner at paper {point:?}: {rgb:?}, expected {grey:.0}"
            );
        }
    }
}
