//! A LINE whose two ends coincide is drawn by AutoCAD as a dot, like a POINT
//! in the default display mode. It must not vanish from the compiled scene.
#![cfg(feature = "render")]

use acadrust::entities::{EntityType, Line};
use acadrust::render::{compile, CompileOptions};
use acadrust::CadDocument;

#[test]
fn a_zero_length_line_draws_a_dot() {
    let mut doc = CadDocument::new();
    let handle = doc
        .add_entity(EntityType::Line(Line::from_coords(3.0, 4.0, 0.0, 3.0, 4.0, 0.0)))
        .unwrap();
    let scene = compile(&doc, &CompileOptions::default());
    let strokes: Vec<_> = scene.strokes.iter().filter(|s| s.source.handle == handle).collect();
    assert_eq!(strokes.len(), 1, "one dot, got {:?}", scene.strokes);
    assert!(strokes[0].dot);
    assert!(strokes[0].points.iter().all(|p| (p.x - 3.0).abs() < 1e-12 && (p.y - 4.0).abs() < 1e-12));
}

#[test]
fn an_ordinary_line_is_not_a_dot() {
    let mut doc = CadDocument::new();
    doc.add_entity(EntityType::Line(Line::from_coords(0.0, 0.0, 0.0, 1.0, 0.0, 0.0)))
        .unwrap();
    let scene = compile(&doc, &CompileOptions::default());
    assert_eq!(scene.strokes.len(), 1);
    assert!(!scene.strokes[0].dot);
}
