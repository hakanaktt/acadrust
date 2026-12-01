//! A compiled scene shares one resolved style between every primitive that
//! looks the same. A dashed line used to clone its layer name into each dash:
//! a sheet with tens of millions of dashes spent gigabytes on copies of a
//! handful of layer names.
#![cfg(feature = "render")]

use std::collections::HashSet;
use std::sync::Arc;

use acadrust::entities::{EntityType, Line};
use acadrust::render::{compile, CompileOptions, Style};
use acadrust::tables::{Layer, LineType, LineTypeElement};
use acadrust::CadDocument;

const LAYERS: [&str; 3] = ["Walls", "Doors", "Pipes"];
const LINES: usize = 100_000;

fn doc_with_lines_on_three_layers() -> CadDocument {
    let mut doc = CadDocument::new();
    for name in LAYERS {
        doc.layers.add(Layer::new(name)).unwrap();
    }
    for i in 0..LINES {
        let y = i as f64;
        let mut line = Line::from_coords(0.0, y, 0.0, 1.0, y, 0.0);
        line.common.layer = LAYERS[i % 3].to_string();
        doc.add_entity(EntityType::Line(line)).unwrap();
    }
    doc
}

#[test]
fn one_style_per_layer_for_100_000_lines() {
    let scene = compile(
        &doc_with_lines_on_three_layers(),
        &CompileOptions::default(),
    );
    assert_eq!(scene.strokes.len(), LINES);

    // Reading a primitive's layer is unchanged for the caller.
    for (i, stroke) in scene.strokes.iter().enumerate() {
        let y = stroke.points[0].y as usize;
        assert_eq!(stroke.style.layer, LAYERS[y % 3], "stroke {i}");
        assert_eq!(stroke.style.layer.as_str(), LAYERS[y % 3]);
    }

    // Every stroke of a layer points at the same style, so the scene holds
    // three layer names in all, not one per stroke.
    let styles: HashSet<*const Style> = scene
        .strokes
        .iter()
        .map(|s| Arc::as_ptr(&s.style))
        .collect();
    assert_eq!(styles.len(), 3);
    let names: HashSet<*const u8> = scene
        .strokes
        .iter()
        .map(|s| s.style.layer.as_ptr())
        .collect();
    assert_eq!(names.len(), 3, "distinct layer name allocations");
}

#[test]
fn dashes_of_one_line_share_its_style() {
    let mut doc = CadDocument::new();
    let mut dashed = LineType::new("DASHED");
    dashed.elements = vec![LineTypeElement::dash(0.5), LineTypeElement::space(0.25)];
    dashed.pattern_length = 0.75;
    doc.line_types.add(dashed).unwrap();
    let mut line = Line::from_coords(0.0, 0.0, 0.0, 100.0, 0.0, 0.0);
    line.common.linetype = "DASHED".to_string();
    doc.add_entity(EntityType::Line(line)).unwrap();

    let scene = compile(&doc, &CompileOptions::default());
    assert!(scene.strokes.len() > 100, "{} dashes", scene.strokes.len());
    let first = &scene.strokes[0].style;
    assert!(scene.strokes.iter().all(|s| Arc::ptr_eq(&s.style, first)));
}
