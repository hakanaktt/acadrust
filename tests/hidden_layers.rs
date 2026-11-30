//! Layers that are off or frozen in the file are skipped by default. A viewer
//! that lets the user toggle layers needs their geometry, so
//! `include_hidden_layers` keeps it and leaves the layer name on the style.
#![cfg(feature = "render")]

use acadrust::entities::{EntityType, Line};
use acadrust::render::{compile, CompileOptions};
use acadrust::tables::Layer;
use acadrust::CadDocument;

fn doc_with_hidden_layers() -> CadDocument {
    let mut doc = CadDocument::new();
    for (name, off, frozen) in [("A", true, false), ("B", false, true)] {
        let mut layer = Layer::new(name);
        layer.flags.off = off;
        layer.flags.frozen = frozen;
        doc.layers.add(layer).unwrap();
        let mut line = Line::from_coords(0.0, 0.0, 0.0, 1.0, 0.0, 0.0);
        line.common.layer = name.to_string();
        doc.add_entity(EntityType::Line(line)).unwrap();
    }
    doc
}

#[test]
fn hidden_layers_are_skipped_by_default() {
    let scene = compile(&doc_with_hidden_layers(), &CompileOptions::default());
    assert!(scene.strokes.is_empty());
    assert_eq!(scene.skipped.len(), 2);
}

#[test]
fn include_hidden_layers_keeps_off_and_frozen_geometry() {
    let options = CompileOptions {
        include_hidden_layers: true,
        ..CompileOptions::default()
    };
    let scene = compile(&doc_with_hidden_layers(), &options);
    assert!(scene.skipped.is_empty());
    let mut layers: Vec<&str> = scene.strokes.iter().map(|s| s.style.layer.as_str()).collect();
    layers.sort_unstable();
    assert_eq!(layers, ["A", "B"]);
}
