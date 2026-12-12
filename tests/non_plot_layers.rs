//! A layer set not to plot (and `Defpoints`) is drawn on screen and left out
//! when `skip_non_plot_layers` asks for the drawing as it plots.
#![cfg(feature = "render")]

use acadrust::entities::{EntityType, Insert, Line};
use acadrust::render::{compile, CompileOptions};
use acadrust::tables::{BlockRecord, Layer};
use acadrust::types::Vector3;
use acadrust::{CadDocument, TableEntry};

fn line_on(layer: &str) -> EntityType {
    let mut line = Line::from_coords(0.0, 0.0, 0.0, 1.0, 0.0, 0.0);
    line.common.layer = layer.to_string();
    EntityType::Line(line)
}

fn doc() -> CadDocument {
    let mut doc = CadDocument::new();
    let mut no_plot = Layer::new("NoPlot");
    no_plot.is_plottable = false;
    doc.layers.add(no_plot).unwrap();
    doc.layers.add(Layer::new("Defpoints")).unwrap();
    doc.layers.add(Layer::new("Plain")).unwrap();
    for layer in ["NoPlot", "Defpoints", "Plain"] {
        doc.add_entity(line_on(layer)).unwrap();
    }
    // Layer-0 geometry in a block takes the insert's non-plot layer.
    let mut record = BlockRecord::new("B");
    let owner = doc.allocate_handle();
    record.set_handle(owner);
    doc.block_records.add(record).unwrap();
    let mut line = line_on("0");
    line.common_mut().owner_handle = owner;
    doc.add_entity(line).unwrap();
    let mut insert = Insert::new("B", Vector3::new(5.0, 0.0, 0.0));
    insert.common.layer = "NoPlot".to_string();
    doc.add_entity(EntityType::Insert(insert)).unwrap();
    doc
}

#[test]
fn non_plot_layers_are_drawn_by_default() {
    let scene = compile(&doc(), &CompileOptions::default());
    assert_eq!(scene.strokes.len(), 4);
}

#[test]
fn skip_non_plot_layers_leaves_them_out() {
    let options = CompileOptions { skip_non_plot_layers: true, ..CompileOptions::default() };
    let scene = compile(&doc(), &options);
    let layers: Vec<&str> = scene.strokes.iter().map(|s| s.style.layer.as_str()).collect();
    assert_eq!(layers, ["Plain"]);
    assert_eq!(scene.skipped.len(), 3);
    assert!(scene.skipped.iter().all(|s| s.reason.ends_with("is not plotted")));
}
