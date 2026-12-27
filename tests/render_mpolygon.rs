//! MPOLYGON is drawn as AutoCAD shows it, not as a plain HATCH:
//!
//! - its boundary loops are stored relative to an offset (the DXF group 11
//!   vector, read into `mpolygon_x_direction`; ezdxf calls it the offset
//!   vector): the drawn loops are translated by it;
//! - the fill takes the fill colour (`mpolygon_hatch_color`, or the first
//!   colour of a monochrome gradient), the edges take the entity's own colour
//!   and linetype;
//! - the edges of every loop are drawn, the invalid loops included;
//! - the `POLYDISPLAY` drawing variable shows the fill only (1), the edges
//!   only (2), or both (anything else).
#![cfg(feature = "render")]

use acadrust::entities::{BoundaryEdge, BoundaryPath, EntityType, Hatch, PolylineEdge};
use acadrust::render::{compile, CompileOptions, Scene};
use acadrust::tables::Layer;
use acadrust::types::{Color, Vector2};
use acadrust::CadDocument;

fn square(x: f64, y: f64, size: f64) -> BoundaryPath {
    let mut path = BoundaryPath::new();
    let points = [(x, y), (x + size, y), (x + size, y + size), (x, y + size)];
    let mut edge = PolylineEdge::new(points.iter().map(|&(a, b)| Vector2::new(a, b)).collect(), true);
    edge.is_closed = true;
    path.add_edge(BoundaryEdge::Polyline(edge));
    path
}

fn mpolygon(edge: Color, fill: Color) -> Hatch {
    let mut hatch = Hatch::solid();
    hatch.is_mpolygon = true;
    hatch.common.color = edge;
    hatch.mpolygon_hatch_color = fill;
    hatch.paths = vec![square(0.0, 0.0, 10.0)];
    hatch
}

fn compiled(mut hatch: Hatch, polydisplay: Option<&str>) -> Scene {
    let mut doc = CadDocument::new();
    let mut layer = Layer::new("MP");
    layer.color = Color::Index(3);
    doc.layers.add(layer).unwrap();
    hatch.common.layer = "MP".to_string();
    doc.add_entity(EntityType::Hatch(Box::new(hatch))).unwrap();
    if let Some(value) = polydisplay {
        assert!(doc.set_drawing_variable("POLYDISPLAY", value));
    }
    compile(&doc, &CompileOptions::default())
}

fn rgb(color: Color) -> [u8; 3] {
    let (r, g, b) = color.rgb().unwrap();
    [r, g, b]
}

#[test]
fn fill_takes_the_fill_colour_and_edges_the_entity_colour() {
    let scene = compiled(mpolygon(Color::Index(1), Color::Index(5)), None);
    assert_eq!(scene.fills.len(), 1);
    assert_eq!(scene.fills[0].style.rgb, rgb(Color::Index(5)), "blue fill");
    assert_eq!(scene.strokes.len(), 1, "one edge for one loop");
    assert_eq!(scene.strokes[0].style.rgb, rgb(Color::Index(1)), "red edge");
}

#[test]
fn a_bylayer_fill_takes_the_layer_colour() {
    let scene = compiled(mpolygon(Color::Index(1), Color::ByLayer), None);
    assert_eq!(scene.fills[0].style.rgb, rgb(Color::Index(3)));
    assert_eq!(scene.strokes[0].style.rgb, rgb(Color::Index(1)));
}

#[test]
fn loops_are_translated_by_the_offset() {
    let mut hatch = mpolygon(Color::Index(1), Color::Index(5));
    hatch.mpolygon_x_direction = Vector2::new(1000.0, 2000.0);
    let scene = compiled(hatch, None);
    for p in scene.fills[0].triangles.iter().chain(&scene.strokes[0].points) {
        assert!(p.x >= 1000.0 - 1e-9 && p.x <= 1010.0 + 1e-9, "{p:?}");
        assert!(p.y >= 2000.0 - 1e-9 && p.y <= 2010.0 + 1e-9, "{p:?}");
    }
}

#[test]
fn invalid_loops_draw_their_edge_only() {
    let mut hatch = mpolygon(Color::Index(1), Color::Index(5));
    hatch.mpolygon_invalid_loops = vec![square(20.0, 0.0, 5.0)];
    let scene = compiled(hatch, None);
    assert_eq!(scene.strokes.len(), 2, "the valid and the invalid loop");
    assert!(scene.fills[0].triangles.iter().all(|p| p.x <= 10.0 + 1e-9), "the invalid loop is not filled");
}

#[test]
fn polydisplay_chooses_fill_edges_or_both() {
    let both = compiled(mpolygon(Color::Index(1), Color::Index(5)), Some("0"));
    assert_eq!((both.fills.len(), both.strokes.len()), (1, 1));
    let fill = compiled(mpolygon(Color::Index(1), Color::Index(5)), Some("1"));
    assert_eq!((fill.fills.len(), fill.strokes.len()), (1, 0));
    let edges = compiled(mpolygon(Color::Index(1), Color::Index(5)), Some("2"));
    assert_eq!((edges.fills.len(), edges.strokes.len()), (0, 1));
}

#[test]
fn a_plain_hatch_is_unchanged() {
    let mut hatch = mpolygon(Color::Index(1), Color::Index(5));
    hatch.is_mpolygon = false;
    hatch.mpolygon_x_direction = Vector2::new(1000.0, 0.0);
    let scene = compiled(hatch, Some("2"));
    assert_eq!((scene.fills.len(), scene.strokes.len()), (1, 0));
    assert_eq!(scene.fills[0].style.rgb, rgb(Color::Index(1)));
    assert!(scene.fills[0].triangles.iter().all(|p| p.x <= 10.0 + 1e-9));
}

/// A loop that crosses itself (a bow tie) fills both of its lobes, as
/// AutoCAD does, instead of one wrong triangle spanning the crossing.
#[test]
fn a_bow_tie_loop_fills_both_lobes() {
    let mut hatch = mpolygon(Color::Index(1), Color::Index(5));
    let mut path = BoundaryPath::new();
    let points = [(0.0, 0.0), (0.0, 10.0), (10.0, 0.0), (10.0, 10.0)];
    let mut edge = PolylineEdge::new(points.iter().map(|&(a, b)| Vector2::new(a, b)).collect(), true);
    edge.is_closed = true;
    path.add_edge(BoundaryEdge::Polyline(edge));
    hatch.paths = vec![path];
    let scene = compiled(hatch, None);
    let triangles = &scene.fills[0].triangles;
    let area: f64 = triangles
        .as_chunks::<3>().0.iter()
        .map(|t| ((t[1] - t[0]).cross(&(t[2] - t[0]))).length() / 2.0)
        .sum();
    assert!((area - 50.0).abs() < 1e-9, "two lobes of 25, got {area}");
    let left = triangles.as_chunks::<3>().0.iter().any(|t| t.iter().all(|p| p.x <= 5.0 + 1e-9));
    let right = triangles.as_chunks::<3>().0.iter().any(|t| t.iter().all(|p| p.x >= 5.0 - 1e-9));
    assert!(left && right, "both lobes filled");
    assert!(
        triangles.as_chunks::<3>().0.iter().all(|t| t.iter().all(|p| p.x <= 5.0 + 1e-9) || t.iter().all(|p| p.x >= 5.0 - 1e-9)),
        "no triangle spans the crossing"
    );
}
