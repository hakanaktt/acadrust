//! A layer set not to plot (and `Defpoints`) is drawn on screen and left out
//! when `skip_non_plot_layers` asks for the drawing as it plots.
#![cfg(feature = "render")]

use acadrust::entities::{EntityType, Insert, Line, Viewport};
use acadrust::render::{compile, CompileOptions, DisplaySpace};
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
    doc.add_entity(EntityType::Insert(Box::new(insert))).unwrap();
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

/// Layout1 with one viewport on `viewport_layer`, looking at a model line on
/// each of "Plain" and "NoPlot".
fn sheet(viewport_layer: &str) -> CadDocument {
    let mut doc = CadDocument::new();
    let mut no_plot = Layer::new("NoPlot");
    no_plot.is_plottable = false;
    doc.layers.add(no_plot).unwrap();
    doc.layers.add(Layer::new("Defpoints")).unwrap();
    doc.layers.add(Layer::new("Plain")).unwrap();
    for layer in ["Plain", "NoPlot"] {
        doc.add_entity(line_on(layer)).unwrap();
    }
    let mut viewport = Viewport::new();
    viewport.id = 2;
    viewport.common.layer = viewport_layer.to_string();
    viewport.center = Vector3::new(100.0, 100.0, 0.0);
    viewport.width = 50.0;
    viewport.height = 50.0;
    viewport.view_target = Vector3::ZERO;
    viewport.view_direction = Vector3::UNIT_Z;
    viewport.view_center = Vector3::ZERO;
    viewport.view_height = 25.0;
    viewport.twist_angle = 0.0;
    doc.add_entity_to_layout(EntityType::Viewport(Box::new(viewport)), "Layout1")
        .unwrap();
    doc
}

/// Layers of the strokes of Layout1 as it plots, with the viewport's own
/// frame reported under the viewport's layer.
fn plotted(doc: &CadDocument) -> Vec<String> {
    let options = CompileOptions {
        space: DisplaySpace::Layout("Layout1".to_string()),
        skip_non_plot_layers: true,
        ..CompileOptions::default()
    };
    let mut layers: Vec<String> = compile(doc, &options)
        .strokes
        .iter()
        .map(|s| s.style.layer.clone())
        .collect();
    layers.sort();
    layers
}

#[test]
fn a_viewport_on_a_plotted_layer_shows_its_view_and_frame() {
    assert_eq!(plotted(&sheet("Plain")), ["Plain", "Plain"]);
}

// A viewport on a layer set not to plot still plots what it shows: only its
// frame is left out. This is how drawings hide viewport frames.
#[test]
fn a_viewport_on_a_non_plot_layer_still_plots_its_view() {
    assert_eq!(plotted(&sheet("NoPlot")), ["Plain"]);
}

#[test]
fn a_viewport_on_defpoints_still_plots_its_view() {
    assert_eq!(plotted(&sheet("Defpoints")), ["Plain"]);
}
