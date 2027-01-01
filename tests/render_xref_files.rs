//! `CompileOptions::xref_files`: the drawing of an external reference supplied
//! as DWG or DXF bytes, the way `font_files` supplies fonts, is drawn where the
//! host inserts the xref.
#![cfg(feature = "render")]

use acadrust::entities::{AttributeEntity, EntityType, Insert, Line, Viewport};
use acadrust::render::{compile, CompileOptions, DisplaySpace, Scene};
use acadrust::tables::{LineType, LineTypeElement, TableEntry};
use acadrust::types::{Color, Handle, Vector3};
use acadrust::{BlockRecord, CadDocument, DwgWriter, DxfWriter, Layer};

/// An xref drawing: a red line on layer `WALL` from (0,0) to (1,0), a ByLayer
/// line on layer `0` from (0,1) to (1,1), and its insertion base at (10,0).
fn xref_drawing() -> CadDocument {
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
    doc.header.model_space_insertion_base = Vector3::new(10.0, 0.0, 0.0);
    doc
}

fn dxf(doc: &CadDocument) -> Vec<u8> {
    DxfWriter::new(doc).write_to_vec().unwrap()
}

/// Attach xref `name` saved with `path` to `doc`, inserted at `at` on layer `layer`.
fn attach(doc: &mut CadDocument, name: &str, path: &str, at: Vector3, layer: &str) -> Handle {
    attach_with(doc, name, path, at, layer, |_| {})
}

fn attach_with(
    doc: &mut CadDocument,
    name: &str,
    path: &str,
    at: Vector3,
    layer: &str,
    edit: impl FnOnce(&mut BlockRecord),
) -> Handle {
    let mut record = BlockRecord::new(name);
    record.xref_path = path.to_string();
    record.flags.is_xref = true;
    edit(&mut record);
    doc.block_records.add(record).unwrap();
    let mut insert = Insert::new(name.to_string(), at);
    insert.common.layer = layer.to_string();
    doc.add_entity(EntityType::Insert(Box::new(insert))).unwrap()
}

/// Move entity `handle` of model space into block `block`.
fn move_into(doc: &mut CadDocument, handle: Handle, block: &str) {
    doc.block_records
        .get_mut("*Model_Space")
        .unwrap()
        .entity_handles
        .retain(|&h| h != handle);
    doc.block_records
        .get_mut(block)
        .unwrap()
        .entity_handles
        .push(handle);
}

/// A host with a green layer `HOST` and the xref `REF` inserted on it at (100,0).
fn host() -> (CadDocument, Handle) {
    let mut doc = CadDocument::new();
    doc.layers
        .add(Layer::with_color("HOST", Color::Index(3)))
        .unwrap();
    let insert = attach(
        &mut doc,
        "REF",
        r"..\plans\Ground Floor.dwg",
        Vector3::new(100.0, 0.0, 0.0),
        "HOST",
    );
    (doc, insert)
}

fn with_xrefs(files: Vec<(&str, Vec<u8>)>) -> CompileOptions {
    CompileOptions {
        xref_files: files
            .into_iter()
            .map(|(name, bytes)| (name.to_string(), bytes))
            .collect(),
        ..CompileOptions::default()
    }
}

/// The stroke that starts at `(x, y)`.
fn stroke_at(scene: &Scene, x: f64, y: f64) -> &acadrust::render::Stroke {
    scene
        .strokes
        .iter()
        .find(|stroke| {
            let start = stroke.points[0];
            (start.x - x).abs() < 1e-9 && (start.y - y).abs() < 1e-9
        })
        .unwrap_or_else(|| {
            panic!(
                "no stroke at ({x}, {y}): {:?}",
                scene
                    .strokes
                    .iter()
                    .map(|s| s.points[0])
                    .collect::<Vec<_>>()
            )
        })
}

#[test]
fn a_supplied_dxf_xref_is_drawn_at_the_insert() {
    let (doc, insert) = host();
    let scene = compile(
        &doc,
        &with_xrefs(vec![("ground floor.dwg", dxf(&xref_drawing()))]),
    );
    assert!(scene.skipped.is_empty(), "{:?}", scene.skipped);
    assert_eq!(scene.strokes.len(), 2);
    // The insertion base (10,0) of the xref sits at the insert point (100,0).
    let wall = stroke_at(&scene, 90.0, 0.0);
    assert_eq!(wall.source.selection_handle(), insert);
    assert!((wall.points.last().unwrap().x - 91.0).abs() < 1e-9);
}

#[test]
fn byblock_linework_of_an_xref_takes_the_layer_the_xref_is_inserted_on() {
    let (doc, _) = host();
    let mut file = xref_drawing();
    let mut line = Line::from_coords(0.0, 2.0, 0.0, 1.0, 2.0, 0.0);
    line.common.layer = "WALL".to_string();
    line.common.color = Color::ByBlock;
    file.add_entity(EntityType::Line(line)).unwrap();
    let scene = compile(&doc, &with_xrefs(vec![("ground floor.dwg", dxf(&file))]));
    assert_eq!(stroke_at(&scene, 90.0, 0.0).style.rgb, [255, 0, 0]);
    assert_eq!(stroke_at(&scene, 90.0, 2.0).style.rgb, [0, 255, 0]);
}

#[test]
fn a_supplied_dwg_xref_is_drawn() {
    let (doc, _) = host();
    let bytes = DwgWriter::write_to_vec(&xref_drawing()).unwrap();
    let scene = compile(&doc, &with_xrefs(vec![("Ground Floor.dwg", bytes)]));
    assert!(scene.skipped.is_empty(), "{:?}", scene.skipped);
    assert_eq!(scene.strokes.len(), 2);
    stroke_at(&scene, 90.0, 0.0);
}

#[test]
fn the_whole_saved_path_wins_over_the_file_name() {
    let (doc, _) = host();
    let mut other = xref_drawing();
    other.header.model_space_insertion_base = Vector3::ZERO;
    let scene = compile(
        &doc,
        &with_xrefs(vec![
            ("elsewhere/ground floor.dwg", dxf(&other)),
            ("../plans/ground floor.dwg", dxf(&xref_drawing())),
        ]),
    );
    stroke_at(&scene, 90.0, 0.0);
}

#[test]
fn xref_layers_are_named_after_the_xref_and_layer_zero_takes_the_inserts_layer() {
    let (doc, _) = host();
    let scene = compile(
        &doc,
        &with_xrefs(vec![("ground floor.dwg", dxf(&xref_drawing()))]),
    );
    let wall = stroke_at(&scene, 90.0, 0.0);
    assert_eq!(wall.style.layer, "REF|WALL");
    assert_eq!(wall.style.rgb, [255, 0, 0]);
    let zero = stroke_at(&scene, 90.0, 1.0);
    assert_eq!(zero.style.layer, "HOST");
    assert_eq!(zero.style.rgb, [0, 255, 0]);
}

/// The host's `REF|WALL` row: off, and blue.
fn host_with_wall_row(retain: bool) -> CadDocument {
    let (mut doc, _) = host();
    let template = Layer::with_color("WALL", Color::Index(5));
    doc.add_xref_layer("REF", "WALL", &template).unwrap();
    doc.header.retain_xref_visibility = retain;
    doc
}

#[test]
fn with_visretain_the_hosts_xref_layer_rows_override_the_xref() {
    let mut doc = host_with_wall_row(true);
    let scene = compile(
        &doc,
        &with_xrefs(vec![("ground floor.dwg", dxf(&xref_drawing()))]),
    );
    assert_eq!(stroke_at(&scene, 90.0, 0.0).style.rgb, [0, 0, 255]);

    doc.layers.get_mut("REF|WALL").unwrap().flags.off = true;
    let scene = compile(
        &doc,
        &with_xrefs(vec![("ground floor.dwg", dxf(&xref_drawing()))]),
    );
    assert_eq!(
        scene.strokes.len(),
        1,
        "the line on the host's REF|WALL row, which is off, is not drawn"
    );
    stroke_at(&scene, 90.0, 1.0);
}

#[test]
fn without_visretain_the_xref_keeps_its_own_layers() {
    let mut doc = host_with_wall_row(false);
    doc.layers.get_mut("REF|WALL").unwrap().flags.off = true;
    let scene = compile(
        &doc,
        &with_xrefs(vec![("ground floor.dwg", dxf(&xref_drawing()))]),
    );
    assert_eq!(scene.strokes.len(), 2);
    assert_eq!(stroke_at(&scene, 90.0, 0.0).style.rgb, [255, 0, 0]);
}

#[test]
fn an_xref_without_a_supplied_file_stays_unresolved() {
    let (doc, insert) = host();
    let scene = compile(
        &doc,
        &with_xrefs(vec![("first floor.dwg", dxf(&xref_drawing()))]),
    );
    assert!(scene.strokes.is_empty());
    assert!(scene
        .skipped
        .iter()
        .any(|s| s.source.handle == insert && s.reason == "unresolved xref"));
}

#[test]
fn an_unreadable_file_is_reported() {
    let (doc, insert) = host();
    let scene = compile(
        &doc,
        &with_xrefs(vec![("ground floor.dwg", b"AC1032 not a drawing".to_vec())]),
    );
    assert!(scene.strokes.is_empty());
    let skipped = scene
        .skipped
        .iter()
        .find(|s| s.source.handle == insert)
        .expect("insert skipped");
    assert!(
        skipped
            .reason
            .starts_with("xref ground floor.dwg could not be read"),
        "{}",
        skipped.reason
    );
}

#[test]
fn nested_xrefs_are_resolved_from_the_same_files() {
    let (doc, _) = host();
    let mut outer = xref_drawing();
    attach(
        &mut outer,
        "INNER",
        "inner.dxf",
        Vector3::new(0.0, 5.0, 0.0),
        "0",
    );
    let mut inner = CadDocument::new();
    inner
        .add_entity(EntityType::Line(Line::from_coords(
            0.0, 0.0, 0.0, 2.0, 0.0, 0.0,
        )))
        .unwrap();
    let scene = compile(
        &doc,
        &with_xrefs(vec![
            ("ground floor.dwg", dxf(&outer)),
            ("inner.dxf", dxf(&inner)),
        ]),
    );
    assert!(scene.skipped.is_empty(), "{:?}", scene.skipped);
    // Inner (0,0) at outer (0,5), outer (10,0) at host (100,0).
    stroke_at(&scene, 90.0, 5.0);
}

#[test]
fn an_xref_that_attaches_itself_is_drawn_once() {
    let (doc, _) = host();
    let mut looped = xref_drawing();
    attach(&mut looped, "SELF", "ground floor.dwg", Vector3::ZERO, "0");
    let scene = compile(&doc, &with_xrefs(vec![("ground floor.dwg", dxf(&looped))]));
    assert_eq!(scene.strokes.len(), 2);
    assert!(
        scene
            .skipped
            .iter()
            .any(|s| s.reason == "xref ground floor.dwg refers back to itself"),
        "{:?}",
        scene.skipped
    );
}

#[test]
fn layer_zero_content_of_an_insert_on_layer_zero_takes_the_hosts_layer_zero() {
    let mut doc = CadDocument::new();
    doc.layers.get_mut("0").unwrap().color = Color::Index(3);
    attach(&mut doc, "REF", "ground floor.dwg", Vector3::ZERO, "0");
    let mut xref = xref_drawing();
    xref.layers.get_mut("0").unwrap().color = Color::Index(5);
    let scene = compile(&doc, &with_xrefs(vec![("ground floor.dwg", dxf(&xref))]));
    let zero = stroke_at(&scene, -10.0, 1.0);
    assert_eq!(zero.style.layer, "0");
    assert_eq!(zero.style.rgb, [0, 255, 0]);
}

#[test]
fn an_xref_minsert_draws_every_cell() {
    let mut doc = CadDocument::new();
    let handle = attach(
        &mut doc,
        "REF",
        "ground floor.dwg",
        Vector3::new(100.0, 0.0, 0.0),
        "0",
    );
    if let Some(EntityType::Insert(insert)) = doc.get_entity_mut(handle) {
        insert.column_count = 2;
        insert.column_spacing = 50.0;
    }
    let scene = compile(
        &doc,
        &with_xrefs(vec![("ground floor.dwg", dxf(&xref_drawing()))]),
    );
    assert_eq!(scene.strokes.len(), 4, "{:?}", scene.skipped);
    stroke_at(&scene, 90.0, 0.0);
    stroke_at(&scene, 140.0, 0.0);
}

#[test]
fn an_xref_inserted_inside_a_host_block_is_drawn() {
    let mut doc = CadDocument::new();
    doc.block_records.add(BlockRecord::new("WRAP")).unwrap();
    let inner = attach(&mut doc, "REF", "ground floor.dwg", Vector3::ZERO, "0");
    move_into(&mut doc, inner, "WRAP");
    let outer = doc
        .add_entity(EntityType::Insert(Box::new(Insert::new(
            "WRAP".to_string(),
            Vector3::new(0.0, 50.0, 0.0),
        ))))
        .unwrap();
    let scene = compile(
        &doc,
        &with_xrefs(vec![("ground floor.dwg", dxf(&xref_drawing()))]),
    );
    assert!(scene.skipped.is_empty(), "{:?}", scene.skipped);
    let wall = stroke_at(&scene, -10.0, 50.0);
    assert_eq!(wall.source.selection_handle(), outer);
    assert_eq!(wall.source.insert_path.as_ref(), [outer, inner]);
}

#[test]
fn xrefs_that_attach_each_other_are_drawn_once_each() {
    let mut doc = CadDocument::new();
    attach(&mut doc, "A", "a.dxf", Vector3::ZERO, "0");
    let mut a = CadDocument::new();
    a.add_entity(EntityType::Line(Line::from_coords(
        0.0, 0.0, 0.0, 1.0, 0.0, 0.0,
    )))
    .unwrap();
    attach(&mut a, "B", "b.dxf", Vector3::new(0.0, 10.0, 0.0), "0");
    let mut b = CadDocument::new();
    b.add_entity(EntityType::Line(Line::from_coords(
        0.0, 0.0, 0.0, 1.0, 0.0, 0.0,
    )))
    .unwrap();
    attach(&mut b, "A", "a.dxf", Vector3::new(0.0, 10.0, 0.0), "0");
    let scene = compile(
        &doc,
        &with_xrefs(vec![("a.dxf", dxf(&a)), ("b.dxf", dxf(&b))]),
    );
    assert_eq!(scene.strokes.len(), 2);
    stroke_at(&scene, 0.0, 0.0);
    stroke_at(&scene, 0.0, 10.0);
    assert!(
        scene
            .skipped
            .iter()
            .any(|s| s.reason == "xref a.dxf refers back to itself"),
        "{:?}",
        scene.skipped
    );
}

#[test]
fn a_nested_overlay_is_not_shown() {
    let (doc, _) = host();
    let mut outer = xref_drawing();
    attach_with(
        &mut outer,
        "INNER",
        "inner.dxf",
        Vector3::ZERO,
        "0",
        |record| {
            record.flags.is_xref_overlay = true;
        },
    );
    let mut inner = CadDocument::new();
    inner
        .add_entity(EntityType::Line(Line::from_coords(
            0.0, 0.0, 0.0, 2.0, 0.0, 0.0,
        )))
        .unwrap();
    let scene = compile(
        &doc,
        &with_xrefs(vec![
            ("ground floor.dwg", dxf(&outer)),
            ("inner.dxf", dxf(&inner)),
        ]),
    );
    assert_eq!(scene.strokes.len(), 2);
    assert!(
        scene
            .skipped
            .iter()
            .any(|s| s.reason == "xref overlay nested in another xref is not shown"),
        "{:?}",
        scene.skipped
    );
}

/// A plan viewport of `width` x `height` paper units at `center`, showing
/// model space around `view_center` at 2 paper units per unit.
fn window(center: Vector3, width: f64, height: f64, view_center: Vector3) -> Viewport {
    let mut viewport = Viewport::new();
    viewport.id = 2;
    viewport.center = center;
    viewport.width = width;
    viewport.height = height;
    viewport.view_height = height / 2.0;
    viewport.view_target = Vector3::ZERO;
    viewport.view_center = view_center;
    viewport.view_direction = Vector3::new(0.0, 0.0, 1.0);
    viewport
}

/// A sheet whose first viewport looks at an empty model area (culling starts
/// with the second model viewport), then `viewport`, whose window shows model
/// x in [-5.5, 9.5], y in [-5, 5].
fn sheet(doc: &mut CadDocument, edit: impl FnOnce(&mut Viewport)) {
    let empty = window(
        Vector3::new(-500.0, -500.0, 0.0),
        30.0,
        20.0,
        Vector3::new(-50_000.0, -50_000.0, 0.0),
    );
    let mut viewport = window(Vector3::ZERO, 30.0, 20.0, Vector3::new(2.0, 0.0, 0.0));
    edit(&mut viewport);
    for viewport in [empty, viewport] {
        doc.add_entity_to_layout(EntityType::Viewport(Box::new(viewport)), "Layout1")
            .unwrap();
    }
}

fn layout_with_xref(bytes: Vec<u8>) -> CompileOptions {
    CompileOptions {
        space: DisplaySpace::Layout("Layout1".to_string()),
        ..with_xrefs(vec![("ground floor.dwg", bytes)])
    }
}

#[test]
fn a_viewport_culls_no_attribute_of_a_block_inside_an_xref() {
    // In the xref: a block far outside the window, inserted with an attribute
    // that sits inside it.
    let mut xref = CadDocument::new();
    let mut record = BlockRecord::new("INNER");
    let inner = xref.allocate_handle();
    record.set_handle(inner);
    xref.block_records.add(record).unwrap();
    let mut far = Line::from_coords(1_000.0, 0.0, 0.0, 1_004.0, 0.0, 0.0);
    far.common.owner_handle = inner;
    xref.add_entity(EntityType::Line(far)).unwrap();
    let mut attribute = AttributeEntity::simple("TAG", "A1");
    attribute.common.handle = xref.allocate_handle();
    attribute.insertion_point = Vector3::new(2.0, 0.0, 0.0);
    attribute.height = 1.0;
    let mut nested = Insert::new("INNER", Vector3::ZERO);
    nested.attributes.push(attribute);
    xref.add_entity(EntityType::Insert(Box::new(nested))).unwrap();

    let mut doc = CadDocument::new();
    doc.header.quick_text_mode = true;
    let reference = attach(&mut doc, "REF", "ground floor.dwg", Vector3::ZERO, "0");
    sheet(&mut doc, |_| {});
    let scene = compile(&doc, &layout_with_xref(dxf(&xref)));
    // An attribute is drawn beside its insert: in the xref, under the host's insert.
    let attribute = scene
        .strokes
        .iter()
        .filter(|s| s.source.insert_path.as_ref() == [reference])
        .count();
    assert!(
        attribute > 0,
        "the attribute was culled: {:?}",
        scene.skipped
    );
}

#[test]
fn a_viewport_freezes_an_xref_layer_through_the_hosts_row() {
    let mut doc = CadDocument::new();
    attach(
        &mut doc,
        "REF",
        "ground floor.dwg",
        Vector3::new(10.0, 0.0, 0.0),
        "0",
    );
    let wall = doc
        .add_xref_layer("REF", "WALL", &Layer::new("WALL"))
        .unwrap();
    sheet(&mut doc, |viewport| viewport.frozen_layers.push(wall));
    let scene = compile(&doc, &layout_with_xref(dxf(&xref_drawing())));
    let layers: Vec<&str> = scene
        .strokes
        .iter()
        .filter(|s| !s.source.insert_path.is_empty())
        .map(|s| s.style.layer.as_str())
        .collect();
    assert_eq!(layers, ["0"], "only the layer-0 line shows");
    assert!(
        scene
            .skipped
            .iter()
            .any(|s| s.reason == "layer REF|WALL is frozen in this viewport"),
        "{:?}",
        scene.skipped
    );
}

fn dashed(dash: f64) -> LineType {
    let mut linetype = LineType::new("DASHED");
    linetype.elements = vec![LineTypeElement::dash(dash), LineTypeElement::space(dash)];
    linetype
}

#[test]
fn an_xref_keeps_its_linetypes_and_layer_zero_content_takes_the_inserts() {
    // The xref's DASHED has 0.25 dashes, the host's 0.1 dashes. The WALL line
    // uses the xref's own; the layer-0 line takes the insert's layer, HOST,
    // and that layer's linetype, the host's DASHED.
    let mut xref = xref_drawing();
    xref.line_types.add(dashed(0.25)).unwrap();
    xref.layers.get_mut("WALL").unwrap().line_type = "DASHED".to_string();
    let (mut doc, _) = host();
    doc.line_types.add(dashed(0.1)).unwrap();
    doc.layers.get_mut("HOST").unwrap().line_type = "DASHED".to_string();
    let scene = compile(&doc, &with_xrefs(vec![("ground floor.dwg", dxf(&xref))]));
    let dashes_at = |y: f64| {
        scene
            .strokes
            .iter()
            .filter(|s| (s.points[0].y - y).abs() < 1e-9)
            .count()
    };
    let (wall, zero) = (dashes_at(0.0), dashes_at(1.0));
    assert!(
        (2..=3).contains(&wall),
        "the xref's DASHED gives 2 to 3 dashes, got {wall}"
    );
    assert!(
        zero >= 5,
        "the host's DASHED gives about 5 dashes, got {zero}"
    );
}
