//! Layers of external references in a layout: viewport layer overrides reach
//! an xref's layers through the host's `<block>|<layer>` rows, a reference on
//! a layer that is off keeps the xref's own layers, and xref fading.
#![cfg(feature = "render")]

use acadrust::entities::{EntityType, Insert, Line, Viewport};
use acadrust::objects::{KnownXRecordKind, XRecordValue};
use acadrust::render::{compile, CompileOptions, DisplaySpace, Scene, Stroke};
use acadrust::types::{Color, Handle, Vector3};
use acadrust::{BlockRecord, CadDocument, DxfWriter, Layer};

/// An xref drawing: a red line on layer `WALL` along y = 0 and a ByLayer line
/// on layer `0` along y = 1, both from x = 0 to 1.
fn xref_drawing() -> Vec<u8> {
    let mut doc = CadDocument::new();
    doc.layers
        .add(Layer::with_color("WALL", Color::Index(1)))
        .unwrap();
    let mut wall = Line::from_coords(0.0, 0.0, 0.0, 1.0, 0.0, 0.0);
    wall.common.layer = "WALL".to_string();
    doc.add_entity(EntityType::Line(wall)).unwrap();
    doc.add_entity(EntityType::Line(Line::from_coords(
        0.0, 1.0, 0.0, 1.0, 1.0, 0.0,
    )))
    .unwrap();
    DxfWriter::new(&doc).write_to_vec().unwrap()
}

/// A host with a green layer `HOST`, a line of its own along y = 5, and the
/// xref `REF` inserted at the origin on `HOST`.
fn host() -> (CadDocument, Handle) {
    let mut doc = CadDocument::new();
    doc.layers
        .add(Layer::with_color("HOST", Color::Index(3)))
        .unwrap();
    doc.add_entity(EntityType::Line(Line::from_coords(
        0.0, 5.0, 0.0, 1.0, 5.0, 0.0,
    )))
    .unwrap();
    let mut record = BlockRecord::new("REF");
    record.xref_path = "ref.dxf".to_string();
    record.flags.is_xref = true;
    doc.block_records.add(record).unwrap();
    let mut insert = Insert::new("REF", Vector3::ZERO);
    insert.common.layer = "HOST".to_string();
    let insert = doc.add_entity(EntityType::Insert(Box::new(insert))).unwrap();
    (doc, insert)
}

fn with_xref() -> CompileOptions {
    CompileOptions {
        xref_files: vec![("ref.dxf".to_string(), xref_drawing())],
        ..CompileOptions::default()
    }
}

/// A viewport 20 x 20 centred at `center` that shows the model around the
/// origin at 1:1.
fn window(doc: &mut CadDocument, id: i16, center: Vector3) -> Handle {
    let mut viewport = Viewport::new();
    viewport.id = id;
    viewport.center = center;
    viewport.width = 20.0;
    viewport.height = 20.0;
    viewport.view_height = 20.0;
    viewport.view_direction = Vector3::new(0.0, 0.0, 1.0);
    doc.add_entity_to_layout(EntityType::Viewport(Box::new(viewport)), "Layout1")
        .unwrap()
}

/// The strokes of two points drawn on layer `layer`.
fn on_layer<'a>(scene: &'a Scene, layer: &str) -> Vec<&'a Stroke> {
    scene
        .strokes
        .iter()
        .filter(|stroke| stroke.points.len() == 2 && stroke.style.layer == layer)
        .collect()
}

#[test]
fn a_viewport_overrides_an_xref_layer_through_the_hosts_row() {
    let (mut doc, _) = host();
    let wall = doc
        .add_xref_layer("REF", "WALL", &Layer::with_color("WALL", Color::Index(1)))
        .unwrap();
    let first = window(&mut doc, 2, Vector3::ZERO);
    window(&mut doc, 3, Vector3::new(100.0, 0.0, 0.0));
    // ACI 5 for the xref's layer in the first viewport only.
    assert!(doc.set_layer_viewport_override(
        wall,
        KnownXRecordKind::LayerViewportColorOverride,
        first,
        XRecordValue::Int32(0xC300_0005_u32 as i32),
    ));

    let scene = compile(
        &doc,
        &CompileOptions {
            space: DisplaySpace::Layout("Layout1".to_string()),
            ..with_xref()
        },
    );
    let walls = on_layer(&scene, "REF|WALL");
    assert_eq!(walls.len(), 2, "one per viewport");
    for stroke in walls {
        let expected = if stroke.points[0].x < 50.0 {
            [0, 0, 255]
        } else {
            [255, 0, 0]
        };
        assert_eq!(stroke.style.rgb, expected);
    }
}

/// The xref's layer-0 content takes the layer of the reference, which is
/// off; the xref's own layers stay. A frozen layer hides the whole reference.
#[test]
fn an_xref_on_an_off_layer_keeps_its_own_layers() {
    let (mut doc, insert) = host();
    doc.layers.get_mut("HOST").unwrap().flags.off = true;
    let scene = compile(&doc, &with_xref());
    assert_eq!(on_layer(&scene, "REF|WALL").len(), 1);
    assert!(on_layer(&scene, "HOST").is_empty());
    assert!(scene
        .skipped
        .iter()
        .any(|entry| entry.reason == "layer HOST is off or frozen"));

    let flags = &mut doc.layers.get_mut("HOST").unwrap().flags;
    flags.off = false;
    flags.frozen = true;
    let scene = compile(&doc, &with_xref());
    assert!(on_layer(&scene, "REF|WALL").is_empty());
    assert!(scene
        .skipped
        .iter()
        .any(|entry| entry.kind == "Insert" && entry.source.handle == insert));
}

#[test]
fn xref_fade_dims_the_reference_and_not_the_host() {
    let (doc, insert) = host();
    let plain = compile(&doc, &with_xref());
    assert!(plain
        .strokes
        .iter()
        .all(|stroke| (stroke.style.opacity - 1.0).abs() < 1e-6));

    let scene = compile(
        &doc,
        &CompileOptions {
            xref_fade: Some(0.7),
            ..with_xref()
        },
    );
    assert_eq!(scene.strokes.len(), 3);
    for stroke in &scene.strokes {
        let expected = if stroke.source.selected_by(insert) {
            0.3
        } else {
            1.0
        };
        assert!(
            (stroke.style.opacity - expected).abs() < 1e-6,
            "layer {} has opacity {}",
            stroke.style.layer,
            stroke.style.opacity
        );
    }
}
