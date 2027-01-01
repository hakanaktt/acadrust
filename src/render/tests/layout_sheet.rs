//! Layouts, viewports, layers and block references: the sheet of a layout,
//! viewport layer overrides, clip boundaries and clip planes, annotation
//! scales, point figures.

use std::f64::consts::{FRAC_1_SQRT_2, FRAC_PI_2};

use super::{add_block_line, add_layer, doc, layout, model_window, two_point_strokes};
use crate::document::CadDocument;
use crate::entities::{
    Circle, Ellipse, EntityType, Insert, Line, LwPolyline, LwVertex, Point, Spline, Text, Viewport,
    Wipeout, XLine,
};
use crate::objects::{
    Dictionary, KnownXRecordKind, ObjectContextData, ObjectContextKind, ObjectType, Scale,
    SpatialFilter, XRecordValue,
};
use crate::render::{compile, CompileOptions, DrawPath, PaperStyle, Scene, Stroke, View};
use crate::tables::{BlockRecord, Layer, LineType, LineTypeElement, TableEntry};
use crate::types::{Color, Handle, LineWeight, Matrix4, Vector2, Vector3};

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-6
}

/// A layer with a handle, which viewport overrides and freezes refer to.
fn layer_with_handle(doc: &mut CadDocument, name: &str, color: Color) -> Handle {
    let mut layer = Layer::new(name);
    layer.color = color;
    layer.set_handle(doc.allocate_handle());
    let handle = layer.handle;
    doc.layers.add(layer).unwrap();
    handle
}

fn line_on(layer: &str, from: (f64, f64), to: (f64, f64)) -> Line {
    let mut line = Line::from_coords(from.0, from.1, 0.0, to.0, to.1, 0.0);
    line.common.layer = layer.to_string();
    line
}

/// Strokes of straight lines that lie on the horizontal `y`.
fn strokes_at_y(scene: &Scene, y: f64) -> Vec<&Stroke> {
    scene
        .strokes
        .iter()
        .filter(|stroke| {
            stroke.path == DrawPath::Dedicated
                && stroke.points.len() >= 2
                && stroke.points.iter().all(|point| (point.y - y).abs() < 1e-6)
        })
        .collect()
}

/// `[min x, min y, max x, max y]` of the strokes of `source`.
fn extent_of(scene: &Scene, source: Handle) -> [f64; 4] {
    let mut extent = [
        f64::INFINITY,
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::NEG_INFINITY,
    ];
    for stroke in &scene.strokes {
        if !stroke.source.selected_by(source) {
            continue;
        }
        for point in &stroke.points {
            extent = [
                extent[0].min(point.x),
                extent[1].min(point.y),
                extent[2].max(point.x),
                extent[3].max(point.y),
            ];
        }
    }
    extent
}

fn layout_object<'a>(doc: &'a mut CadDocument, name: &str) -> &'a mut crate::objects::Layout {
    doc.objects
        .values_mut()
        .find_map(|object| match object {
            ObjectType::Layout(layout) if layout.name == name => Some(layout),
            _ => None,
        })
        .unwrap()
}

/// Layout1 as an ISO A4 portrait sheet in millimetres with the margins of a
/// common desktop printer.
fn a4_sheet(doc: &mut CadDocument) {
    let sheet = layout_object(doc, "Layout1");
    sheet.paper_width = 210.0;
    sheet.paper_height = 297.0;
    sheet.plot_margin_left = 7.5;
    sheet.plot_margin_bottom = 20.0;
    sheet.plot_margin_right = 7.5;
    sheet.plot_margin_top = 20.0;
    sheet.plot_paper_units = 1;
    sheet.plot_rotation = 0;
    sheet.plot_scale_numerator = 1.0;
    sheet.plot_scale_denominator = 1.0;
}

// --- 1. viewport layer overrides -------------------------------------------

/// Two viewports beside each other on Layout1, each showing the model around
/// the origin at 1:1; the first is centred at x = 0, the second at x = 100.
fn two_windows(doc: &mut CadDocument) -> (Handle, Handle) {
    let first = doc
        .add_entity_to_layout(
            EntityType::Viewport(Box::new(model_window(Vector3::ZERO, 40.0, 40.0, 40.0))),
            "Layout1",
        )
        .unwrap();
    let mut second = model_window(Vector3::new(100.0, 0.0, 0.0), 40.0, 40.0, 40.0);
    second.id = 3;
    let second = doc
        .add_entity_to_layout(EntityType::Viewport(Box::new(second)), "Layout1")
        .unwrap();
    (first, second)
}

#[test]
fn viewport_layer_overrides_apply_inside_their_viewport_only() {
    let mut doc = doc();
    doc.header.lineweight_display = true;
    let walls = layer_with_handle(&mut doc, "Walls", Color::RED);
    doc.layers.get_mut("Walls").unwrap().line_weight = LineWeight::Value(50);
    let mut dashed = LineType::new("DASHED");
    dashed.elements = vec![LineTypeElement::dash(1.0), LineTypeElement::space(1.0)];
    dashed.pattern_length = 2.0;
    dashed.set_handle(doc.allocate_handle());
    let dashed_handle = dashed.handle;
    doc.line_types.add(dashed).unwrap();
    doc.add_entity(EntityType::Line(line_on("Walls", (-5.0, 0.0), (5.0, 0.0))))
        .unwrap();
    // An explicit colour is not ByLayer: the override leaves it alone.
    let mut own = line_on("Walls", (-5.0, 3.0), (5.0, 3.0));
    own.common.color = Color::GREEN;
    doc.add_entity(EntityType::Line(own)).unwrap();
    let (first, _second) = two_windows(&mut doc);

    // AcCmEntityColor: 0xC3 is an ACI (5, blue), 0xC2 an RGB.
    assert!(doc.set_layer_viewport_override(
        walls,
        KnownXRecordKind::LayerViewportColorOverride,
        first,
        XRecordValue::Int32(0xC300_0005_u32 as i32),
    ));
    assert!(doc.set_layer_viewport_override(
        walls,
        KnownXRecordKind::LayerViewportLineweightOverride,
        first,
        XRecordValue::Int32(100),
    ));
    assert!(doc.set_layer_viewport_override(
        walls,
        KnownXRecordKind::LayerViewportLinetypeOverride,
        first,
        XRecordValue::Handle(dashed_handle),
    ));
    // AcCmTransparency: method 2 with alpha 127, about 50 % transparent.
    assert!(doc.set_layer_viewport_override(
        walls,
        KnownXRecordKind::LayerViewportAlphaOverride,
        first,
        XRecordValue::Int32(0x0200_007F),
    ));

    let scene = compile(&doc, &layout("Layout1"));
    let (in_first, in_second): (Vec<_>, Vec<_>) = strokes_at_y(&scene, 0.0)
        .into_iter()
        .partition(|stroke| stroke.points[0].x < 50.0);
    assert!(
        in_first.len() > 1,
        "the linetype override dashes the line: {} strokes",
        in_first.len()
    );
    for stroke in &in_first {
        assert_eq!(stroke.style.rgb, [0, 0, 255], "colour override");
        assert!(
            close(stroke.style.lineweight_mm, 1.0),
            "lineweight override"
        );
        assert!(
            (stroke.style.opacity - 0.5).abs() < 0.01,
            "transparency override: {}",
            stroke.style.opacity
        );
    }
    assert_eq!(
        in_second.len(),
        1,
        "the other viewport keeps the layer's own"
    );
    assert_eq!(in_second[0].style.rgb, [255, 0, 0]);
    assert!(close(in_second[0].style.lineweight_mm, 0.5));
    assert!((in_second[0].style.opacity - 1.0).abs() < 1e-6);
    for stroke in strokes_at_y(&scene, 3.0) {
        assert_eq!(stroke.style.rgb, [0, 255, 0], "explicit colour stays");
    }

    // Model space knows no viewport: the layer's own properties.
    let model = compile(&doc, &CompileOptions::default());
    assert_eq!(strokes_at_y(&model, 0.0).len(), 1);
    assert_eq!(strokes_at_y(&model, 0.0)[0].style.rgb, [255, 0, 0]);
}

#[test]
fn viewport_layer_override_reaches_layer_zero_content_of_an_insert() {
    check_insert_override(Line::from_coords(-5.0, 0.0, 0.0, 5.0, 0.0, 0.0), "Walls");
}

#[test]
fn a_byblock_child_on_its_own_layer_uses_the_inserts_viewport_override() {
    let mut line = line_on("Detail", (-5.0, 0.0), (5.0, 0.0));
    line.common.color = Color::ByBlock;
    check_insert_override(line, "Detail");
}

fn check_insert_override(line: Line, expected_layer: &str) {
    let mut doc = doc();
    let walls = layer_with_handle(&mut doc, "Walls", Color::RED);
    add_layer(&mut doc, "Detail", Color::BLUE);
    add_block_line(&mut doc, "WIDGET", line);
    let mut insert = Insert::new("WIDGET", Vector3::ZERO);
    insert.common.layer = "Walls".to_string();
    doc.add_entity(EntityType::Insert(Box::new(insert))).unwrap();
    let (first, _second) = two_windows(&mut doc);
    assert!(doc.set_layer_viewport_override(
        walls,
        KnownXRecordKind::LayerViewportColorOverride,
        first,
        XRecordValue::Int32(0xC200_FF00_u32 as i32),
    ));

    let scene = compile(&doc, &layout("Layout1"));
    let lines = strokes_at_y(&scene, 0.0);
    assert_eq!(lines.len(), 2);
    for stroke in lines {
        let expected = if stroke.points[0].x < 50.0 {
            [0, 255, 0]
        } else {
            [255, 0, 0]
        };
        assert_eq!(stroke.style.rgb, expected);
        assert_eq!(stroke.style.layer, expected_layer);
    }
}

// --- 5. layers and block references ------------------------------------------

/// Block `PART` with a line on layer 0 along y = 0 and one on layer `Other`
/// along y = 1, inserted at the origin on layer `Host`.
fn part_on_host(doc: &mut CadDocument) -> Handle {
    add_layer(doc, "Host", Color::RED);
    add_layer(doc, "Other", Color::BLUE);
    let block = add_block_line(doc, "PART", Line::from_coords(0.0, 0.0, 0.0, 4.0, 0.0, 0.0));
    let mut other = line_on("Other", (0.0, 1.0), (4.0, 1.0));
    other.common.owner_handle = block;
    doc.add_entity(EntityType::Line(other)).unwrap();
    let mut insert = Insert::new("PART", Vector3::ZERO);
    insert.common.layer = "Host".to_string();
    doc.add_entity(EntityType::Insert(Box::new(insert))).unwrap()
}

#[test]
fn insert_on_an_off_layer_keeps_block_entities_on_other_layers() {
    let mut doc = doc();
    part_on_host(&mut doc);
    doc.layers.get_mut("Host").unwrap().flags.off = true;

    let scene = compile(&doc, &CompileOptions::default());
    assert!(
        strokes_at_y(&scene, 0.0).is_empty(),
        "layer-0 content takes the insert's layer, which is off"
    );
    let kept = strokes_at_y(&scene, 1.0);
    assert_eq!(kept.len(), 1, "the entity on its own visible layer stays");
    assert_eq!(kept[0].style.layer, "Other");
    assert!(scene
        .skipped
        .iter()
        .any(|entry| entry.kind == "Line" && entry.reason.contains("Host")));
}

#[test]
fn insert_on_a_frozen_layer_is_hidden_whole() {
    let mut doc = doc();
    let insert = part_on_host(&mut doc);
    doc.layers.get_mut("Host").unwrap().flags.frozen = true;

    let scene = compile(&doc, &CompileOptions::default());
    assert!(scene.strokes.is_empty(), "{:?}", scene.strokes.len());
    assert!(scene
        .skipped
        .iter()
        .any(|entry| entry.kind == "Insert" && entry.source.handle == insert));
}

#[test]
fn nested_insert_inherits_the_off_layer_for_its_layer_zero_content_only() {
    let mut doc = doc();
    part_on_host(&mut doc);
    // OUTER holds an insert of PART on layer 0; OUTER itself is inserted on
    // layer `Off`, which is off, 10 above.
    add_layer(&mut doc, "Off", Color::GREEN);
    doc.layers.get_mut("Off").unwrap().flags.off = true;
    let mut record = BlockRecord::new("OUTER");
    let outer = doc.allocate_handle();
    record.set_handle(outer);
    doc.block_records.add(record).unwrap();
    let mut inner = Insert::new("PART", Vector3::ZERO);
    inner.common.owner_handle = outer;
    doc.add_entity(EntityType::Insert(Box::new(inner))).unwrap();
    let mut insert = Insert::new("OUTER", Vector3::new(0.0, 10.0, 0.0));
    insert.common.layer = "Off".to_string();
    doc.add_entity(EntityType::Insert(Box::new(insert))).unwrap();

    let scene = compile(&doc, &CompileOptions::default());
    assert!(strokes_at_y(&scene, 10.0).is_empty());
    assert_eq!(strokes_at_y(&scene, 11.0).len(), 1);
    // The reference on the visible layer `Host` is whole.
    assert_eq!(strokes_at_y(&scene, 0.0).len(), 1);
    assert_eq!(strokes_at_y(&scene, 1.0).len(), 1);
}

#[test]
fn locked_layer_fade_dims_what_lies_on_a_locked_layer() {
    let mut doc = doc();
    add_layer(&mut doc, "Locked", Color::RED);
    doc.layers.get_mut("Locked").unwrap().flags.locked = true;
    doc.add_entity(EntityType::Line(line_on("Locked", (0.0, 0.0), (4.0, 0.0))))
        .unwrap();
    doc.add_entity(EntityType::Line(line_on("0", (0.0, 1.0), (4.0, 1.0))))
        .unwrap();

    let plain = compile(&doc, &CompileOptions::default());
    assert!((strokes_at_y(&plain, 0.0)[0].style.opacity - 1.0).abs() < 1e-6);
    let faded = compile(
        &doc,
        &CompileOptions {
            locked_layer_fade: Some(0.5),
            ..CompileOptions::default()
        },
    );
    assert!((strokes_at_y(&faded, 0.0)[0].style.opacity - 0.5).abs() < 1e-6);
    assert!((strokes_at_y(&faded, 1.0)[0].style.opacity - 1.0).abs() < 1e-6);
}

/// An insert of block `CLIPPED` (a line from the block origin 10 along x, or
/// `entity`) with a clip boundary. `edit` sets the filter up.
fn xclipped(
    doc: &mut CadDocument,
    mut entity: EntityType,
    mut insert: Insert,
    edit: impl FnOnce(&mut SpatialFilter),
) -> Handle {
    let mut record = BlockRecord::new("CLIPPED");
    let block = doc.allocate_handle();
    record.set_handle(block);
    doc.block_records.add(record).unwrap();
    entity.common_mut().owner_handle = block;
    doc.add_entity(entity).unwrap();

    let mut filter = SpatialFilter::new();
    filter.handle = doc.allocate_handle();
    edit(&mut filter);
    let mut spatial = Dictionary::new();
    spatial.handle = doc.allocate_handle();
    spatial.entries.push(("SPATIAL".to_string(), filter.handle));
    let mut filters = Dictionary::new();
    filters.handle = doc.allocate_handle();
    filters
        .entries
        .push(("ACAD_FILTER".to_string(), spatial.handle));
    let filters_handle = filters.handle;
    doc.objects
        .insert(filter.handle, ObjectType::SpatialFilter(Box::new(filter)));
    doc.objects
        .insert(spatial.handle, ObjectType::Dictionary(spatial));
    doc.objects
        .insert(filters_handle, ObjectType::Dictionary(filters));
    insert.block_name = "CLIPPED".to_string();
    insert.common.xdictionary_handle = Some(filters_handle);
    doc.add_entity(EntityType::Insert(Box::new(insert))).unwrap()
}

/// World to block coordinates of an insert at (100, 0) scaled by 2: what the
/// filter stores as the inverse of the block transform when the clip is made.
fn inverse_of_insert_at_100_scaled_2() -> Matrix4 {
    Matrix4::scaling(0.5, 0.5, 0.5) * Matrix4::translation(-100.0, 0.0, 0.0)
}

fn insert_at_100_scaled_2() -> Insert {
    let mut insert = Insert::new("CLIPPED", Vector3::new(100.0, 0.0, 0.0));
    insert.set_x_scale(2.0);
    insert.set_y_scale(2.0);
    insert.set_z_scale(2.0);
    insert
}

/// The clip boundary of a block reference is stored in the coordinates the
/// reference had in the drawing when it was clipped, with the inverse of the
/// block transform of that moment: here a window from x = 105 to 110 of a
/// reference at (100, 0) scaled by 2, as a corpus drawing stores it.
#[test]
fn insert_clip_boundary_is_in_the_coordinates_of_the_clipped_reference() {
    let mut doc = doc();
    let insert = xclipped(
        &mut doc,
        EntityType::Line(Line::from_coords(0.0, 0.0, 0.0, 10.0, 0.0, 0.0)),
        insert_at_100_scaled_2(),
        |filter| {
            filter.boundary_points = vec![Vector2::new(105.0, -1.0), Vector2::new(110.0, 1.0)];
            filter.inverse_block_transform = inverse_of_insert_at_100_scaled_2();
        },
    );
    let scene = compile(&doc, &CompileOptions::default());
    let extent = extent_of(&scene, insert);
    assert!(
        close(extent[0], 105.0) && close(extent[2], 110.0),
        "clipped to {extent:?}"
    );
}

/// The boundary belongs to the block: a reference that is moved, turned or
/// mirrored after it was clipped takes its boundary along.
#[test]
fn insert_clip_boundary_follows_the_reference_when_it_is_transformed() {
    let mut doc = doc();
    let mut turned = insert_at_100_scaled_2();
    turned.insert_point = Vector3::new(0.0, 50.0, 0.0);
    turned.rotation = FRAC_PI_2;
    turned.set_x_scale(-2.0);
    let insert = xclipped(
        &mut doc,
        EntityType::Line(Line::from_coords(0.0, 0.0, 0.0, 10.0, 0.0, 0.0)),
        turned,
        |filter| {
            filter.boundary_points = vec![Vector2::new(105.0, -1.0), Vector2::new(110.0, 1.0)];
            filter.inverse_block_transform = inverse_of_insert_at_100_scaled_2();
        },
    );
    // The block keeps x from 2.5 to 5; mirrored in x, scaled by 2 and turned
    // a quarter, that is 5 to 10 below the insertion point.
    let scene = compile(&doc, &CompileOptions::default());
    let extent = extent_of(&scene, insert);
    assert!(
        close(extent[0], 0.0) && close(extent[2], 0.0),
        "clipped to {extent:?}"
    );
    assert!(
        close(extent[1], 40.0) && close(extent[3], 45.0),
        "clipped to {extent:?}"
    );
}

/// An inverted clip (XCLIP, Invert) is stored as the polygon of what stays:
/// the outer frame joined to the hole by a slit.
#[test]
fn inverted_insert_clip_keeps_what_lies_outside_the_hole() {
    let mut doc = doc();
    let insert = xclipped(
        &mut doc,
        EntityType::Line(Line::from_coords(0.0, 0.0, 0.0, 10.0, 0.0, 0.0)),
        Insert::new("CLIPPED", Vector3::ZERO),
        |filter| {
            filter.boundary_points = [
                (-20.0, -20.0),
                (30.0, -20.0),
                (30.0, 20.0),
                (-20.0, 20.0),
                (-20.0, -20.0),
                (4.0, -1.0),
                (4.0, 1.0),
                (6.0, 1.0),
                (6.0, -1.0),
                (4.0, -1.0),
            ]
            .iter()
            .map(|&(x, y)| Vector2::new(x, y))
            .collect();
        },
    );
    let scene = compile(&doc, &CompileOptions::default());
    let mut spans: Vec<(f64, f64)> = scene
        .strokes
        .iter()
        .filter(|stroke| stroke.source.selected_by(insert))
        .flat_map(|stroke| stroke.points.windows(2))
        .map(|pair| (pair[0].x.min(pair[1].x), pair[0].x.max(pair[1].x)))
        .collect();
    spans.sort_by(|a, b| a.0.total_cmp(&b.0));
    let covered: f64 = spans.iter().map(|span| span.1 - span.0).sum();
    assert!(close(covered, 8.0), "kept {spans:?}");
    assert!(
        spans
            .iter()
            .all(|span| span.1 <= 4.0 + 1e-6 || span.0 >= 6.0 - 1e-6),
        "the hole from 4 to 6 is empty: {spans:?}"
    );
}

/// AutoCAD's slit is a hair wide, not closed. With the record that names the
/// boundary the clip was drawn with, the hole is cut exactly and what
/// crosses the slit is not broken there.
#[test]
fn inverted_insert_clip_with_its_record_has_no_slit() {
    // The hole (4, -1)..(6, 1) in the frame (-20, -20)..(30, 20), the slit
    // running left from the hole's corner at y = 1, 0.00004 wide.
    let stored: Vec<Vector2> = [
        (4.0, -1.0),
        (6.0, -1.0),
        (6.0, 1.0),
        (4.0, 1.0),
        (-20.0, 1.0),
        (-20.0, 20.0),
        (30.0, 20.0),
        (30.0, -20.0),
        (-20.0, -20.0),
        (-20.0, 0.99996),
        (4.0, 0.99996),
    ]
    .iter()
    .map(|&(x, y)| Vector2::new(x, y))
    .collect();
    // The gaps between the pieces kept of a line up the block at x = 0,
    // which crosses the slit, and of one along y = 0, which crosses the hole.
    let gaps = |record: bool| {
        let mut doc = doc();
        let insert = xclipped(
            &mut doc,
            EntityType::Line(Line::from_coords(0.0, -5.0, 0.0, 0.0, 5.0, 0.0)),
            Insert::new("CLIPPED", Vector3::ZERO),
            |filter| filter.boundary_points.clone_from(&stored),
        );
        let block = doc.block_records.get("CLIPPED").unwrap().handle;
        let mut across = Line::from_coords(0.0, 0.0, 0.0, 10.0, 0.0, 0.0);
        across.common.owner_handle = block;
        doc.add_entity(EntityType::Line(across)).unwrap();
        if record {
            let filter = doc
                .objects
                .values()
                .find_map(|object| match object {
                    ObjectType::SpatialFilter(filter) => Some(filter.handle),
                    _ => None,
                })
                .unwrap();
            doc.set_inverted_clip(
                filter,
                &[Vector2::new(4.0, -1.0), Vector2::new(6.0, 1.0)],
            )
            .unwrap();
        }
        let scene = compile(&doc, &CompileOptions::default());
        let spans = |upright: bool| {
            let mut spans: Vec<(f64, f64)> = scene
                .strokes
                .iter()
                .filter(|stroke| stroke.source.selected_by(insert))
                .flat_map(|stroke| stroke.points.windows(2))
                .filter(|pair| ((pair[0].x - pair[1].x).abs() < 1e-9) == upright)
                .map(|pair| {
                    if upright {
                        (pair[0].y.min(pair[1].y), pair[0].y.max(pair[1].y))
                    } else {
                        (pair[0].x.min(pair[1].x), pair[0].x.max(pair[1].x))
                    }
                })
                .collect();
            spans.sort_by(|a, b| a.0.total_cmp(&b.0));
            spans
                .windows(2)
                .map(|pair| pair[1].0 - pair[0].1)
                .filter(|gap| *gap > 1e-9)
                .collect::<Vec<f64>>()
        };
        (spans(true), spans(false))
    };
    // As stored, the slit leaves its hair of a gap in the upright line.
    let (upright, level) = gaps(false);
    assert_eq!(upright.len(), 1, "{upright:?}");
    assert!((upright[0] - 0.00004).abs() < 1e-7, "{upright:?}");
    assert_eq!(level.len(), 1, "{level:?}");
    // With the record there is none, and the hole is as it was drawn.
    let (upright, level) = gaps(true);
    assert!(upright.is_empty(), "{upright:?}");
    assert_eq!(level.len(), 1, "{level:?}");
    assert!(close(level[0], 2.0), "{level:?}");
}

#[test]
fn insert_clip_depth_cuts_at_the_front_and_back_planes() {
    let mut doc = doc();
    let insert = xclipped(
        &mut doc,
        EntityType::Line(Line::from_coords(0.0, 0.0, 0.0, 10.0, 0.0, 10.0)),
        Insert::new("CLIPPED", Vector3::ZERO),
        |filter| {
            filter.boundary_points = vec![Vector2::new(-50.0, -50.0), Vector2::new(50.0, 50.0)];
            filter.front_clip = Some(7.0);
            filter.back_clip = Some(2.0);
        },
    );
    let scene = compile(&doc, &CompileOptions::default());
    let extent = extent_of(&scene, insert);
    assert!(
        close(extent[0], 2.0) && close(extent[2], 7.0),
        "cut to {extent:?}"
    );
}

// --- 6. points ----------------------------------------------------------------

/// The chains of the point figure drawn for `mode` and `size` at the origin,
/// with a view 200 high.
fn point_figure(mode: i16, size: f64) -> Scene {
    let mut doc = doc();
    doc.header.point_display_mode = mode;
    doc.header.point_display_size = size;
    doc.add_entity(EntityType::Point(Point::from_coords(0.0, 0.0, 0.0)))
        .unwrap();
    compile(
        &doc,
        &CompileOptions {
            point_view_height: Some(200.0),
            ..CompileOptions::default()
        },
    )
}

fn scene_extent(scene: &Scene) -> [f64; 4] {
    let (min, max) = scene.bounds_min_max().unwrap();
    [min.x, min.y, max.x, max.y]
}

#[test]
fn point_figures_follow_pdmode() {
    // 0: a dot.
    let dot = point_figure(0, 4.0);
    assert_eq!(dot.strokes.len(), 1);
    assert!(dot.strokes[0].dot);
    // 1: nothing.
    assert!(point_figure(1, 4.0).strokes.is_empty());
    // 2: a plus whose arms reach PDSIZE from the point.
    let plus = point_figure(2, 4.0);
    assert_eq!(plus.strokes.len(), 2);
    assert_eq!(scene_extent(&plus), [-4.0, -4.0, 4.0, 4.0]);
    assert!(plus
        .strokes
        .iter()
        .all(|stroke| close(stroke.points[0].x, stroke.points[1].x)
            || close(stroke.points[0].y, stroke.points[1].y)));
    // 3: an X to the corners of that box.
    let cross = point_figure(3, 4.0);
    assert_eq!(cross.strokes.len(), 2);
    assert_eq!(scene_extent(&cross), [-4.0, -4.0, 4.0, 4.0]);
    assert!(cross.strokes.iter().all(|stroke| {
        close(
            (stroke.points[1].x - stroke.points[0].x).abs(),
            (stroke.points[1].y - stroke.points[0].y).abs(),
        )
    }));
    // 4: a tick up from the point, half of PDSIZE long.
    let tick = point_figure(4, 4.0);
    assert_eq!(tick.strokes.len(), 1);
    assert_eq!(scene_extent(&tick), [0.0, 0.0, 0.0, 2.0]);
    // 32: a circle of diameter PDSIZE around the figure; alone it has the dot.
    let circle = point_figure(32, 4.0);
    assert_eq!(circle.strokes.iter().filter(|stroke| stroke.dot).count(), 1);
    let round = circle
        .strokes
        .iter()
        .find(|stroke| !stroke.curves.is_empty())
        .expect("circle");
    assert!(round
        .points
        .iter()
        .all(|point| (point.x.hypot(point.y) - 2.0).abs() < 1e-6));
    // 33: the circle alone.
    let ring = point_figure(33, 4.0);
    assert_eq!(ring.strokes.len(), 1);
    assert!(!ring.strokes[0].curves.is_empty());
    // 64: a square of side PDSIZE; 96 adds the circle; 98 the plus as well.
    let square = point_figure(65, 4.0);
    assert_eq!(square.strokes.len(), 1);
    assert_eq!(square.strokes[0].points.len(), 5);
    assert_eq!(scene_extent(&square), [-2.0, -2.0, 2.0, 2.0]);
    let all = point_figure(98, 4.0);
    assert_eq!(all.strokes.len(), 4);
    assert_eq!(scene_extent(&all), [-4.0, -4.0, 4.0, 4.0]);
}

#[test]
fn point_size_is_absolute_or_a_share_of_the_view_height() {
    // PDSIZE 0 is 5 % of the view height (200 high: 10), a negative PDSIZE
    // that percentage (2 %: 4).
    assert_eq!(
        scene_extent(&point_figure(2, 0.0)),
        [-10.0, -10.0, 10.0, 10.0]
    );
    assert_eq!(scene_extent(&point_figure(2, -2.0)), [-4.0, -4.0, 4.0, 4.0]);

    // Without a view height the extents the drawing stores stand in.
    let mut doc = doc();
    doc.header.point_display_mode = 2;
    doc.header.point_display_size = 0.0;
    doc.header.model_space_extents_min = Vector3::new(0.0, 0.0, 0.0);
    doc.header.model_space_extents_max = Vector3::new(300.0, 100.0, 0.0);
    doc.add_entity(EntityType::Point(Point::from_coords(0.0, 0.0, 0.0)))
        .unwrap();
    let scene = compile(&doc, &CompileOptions::default());
    assert_eq!(scene_extent(&scene), [-5.0, -5.0, 5.0, 5.0]);
}

#[test]
fn point_size_in_a_viewport_is_relative_to_that_viewport() {
    let mut doc = doc();
    doc.header.point_display_mode = 2;
    doc.header.point_display_size = 0.0;
    doc.add_entity(EntityType::Point(Point::from_coords(0.0, 0.0, 0.0)))
        .unwrap();
    // 40 high on paper showing 400 of the model, and 40 showing 40.
    doc.add_entity_to_layout(
        EntityType::Viewport(Box::new(model_window(Vector3::ZERO, 40.0, 40.0, 400.0))),
        "Layout1",
    )
    .unwrap();
    let mut second = model_window(Vector3::new(100.0, 0.0, 0.0), 40.0, 40.0, 40.0);
    second.id = 3;
    doc.add_entity_to_layout(EntityType::Viewport(Box::new(second)), "Layout1")
        .unwrap();
    let scene = compile(
        &doc,
        &CompileOptions {
            point_view_height: Some(10_000.0),
            ..layout("Layout1")
        },
    );
    // 5 % of each viewport's height, 40 on paper, whatever its scale: arms of 2.
    let arms: Vec<_> = two_point_strokes(&scene)
        .into_iter()
        .filter(|stroke| close(stroke.points[0].y, stroke.points[1].y))
        .map(|stroke| (stroke.points[0].x, stroke.points[1].x))
        .collect();
    assert_eq!(arms.len(), 2, "{arms:?}");
    for (start, end) in arms {
        assert!(close((end - start).abs(), 4.0), "arm {start}..{end}");
    }
}

/// The definition points of a dimension are POINT entities of its block.
/// AutoCAD shows them as plain points whatever PDMODE says.
#[test]
fn points_of_a_dimension_block_stay_dots() {
    use crate::entities::{Dimension, DimensionLinear};
    let mut doc = doc();
    doc.header.point_display_mode = 3;
    doc.header.point_display_size = 4.0;
    let mut record = BlockRecord::new("*D1");
    let block = doc.allocate_handle();
    record.set_handle(block);
    doc.block_records.add(record).unwrap();
    let mut point = Point::from_coords(1.0, 2.0, 0.0);
    point.common.layer = "Defpoints".to_string();
    point.common.owner_handle = block;
    doc.add_entity(EntityType::Point(point)).unwrap();
    let mut dimension = DimensionLinear::new(Vector3::ZERO, Vector3::new(10.0, 0.0, 0.0));
    dimension.base.block_name = "*D1".to_string();
    doc.add_entity(EntityType::Dimension(Box::new(Dimension::Linear(
        dimension,
    ))))
    .unwrap();
    // A point the user drew on that layer follows PDMODE like any other.
    let mut own = Point::from_coords(20.0, 0.0, 0.0);
    own.common.layer = "Defpoints".to_string();
    doc.add_entity(EntityType::Point(own)).unwrap();

    let scene = compile(&doc, &CompileOptions::default());
    let at_definition: Vec<_> = scene
        .strokes
        .iter()
        .filter(|stroke| close(stroke.points[0].x, 1.0) && close(stroke.points[0].y, 2.0))
        .collect();
    assert_eq!(at_definition.len(), 1);
    assert!(at_definition[0].dot);
    assert_eq!(
        scene
            .strokes
            .iter()
            .filter(|stroke| !stroke.dot && stroke.points.iter().all(|point| point.x > 10.0))
            .count(),
        2,
        "the X of the user's point"
    );
}

// --- 2. the sheet -----------------------------------------------------------------

#[test]
fn layout_scene_knows_its_paper() {
    let mut doc = doc();
    a4_sheet(&mut doc);
    let scene = compile(&doc, &layout("Layout1"));
    let paper = scene.paper.expect("paper");
    // The layout origin is the lower-left corner of the printable area.
    assert_eq!(paper.min, Vector2::new(-7.5, -20.0));
    assert_eq!(paper.max, Vector2::new(202.5, 277.0));
    assert_eq!(paper.printable_min, Vector2::new(0.0, 0.0));
    assert_eq!(paper.printable_max, Vector2::new(195.0, 257.0));
    // Nothing is drawn for it unless asked.
    assert!(scene.fills.is_empty() && scene.strokes.is_empty());
    assert!(compile(&doc, &CompileOptions::default()).paper.is_none());

    // A layout without a paper size has none of its own. An empty one is a
    // layout that was never opened and gets the default sheet (see
    // `display.rs`), unless the caller declines it.
    layout_object(&mut doc, "Layout1").paper_width = 0.0;
    let plain = CompileOptions {
        unopened_layout_sheet: false,
        ..layout("Layout1")
    };
    assert!(compile(&doc, &plain).paper.is_none());
}

#[test]
fn paper_is_the_lowest_ranked_fill_of_the_scene() {
    let mut doc = doc();
    a4_sheet(&mut doc);
    doc.add_paper_space_entity(EntityType::Line(Line::from_coords(
        0.0, 0.0, 0.0, 50.0, 0.0, 0.0,
    )))
    .unwrap();
    let scene = compile(
        &doc,
        &CompileOptions {
            paper: Some(PaperStyle {
                rgb: [250, 250, 240],
                margin_rgb: Some([128, 128, 128]),
            }),
            ..layout("Layout1")
        },
    );
    let sheet = &scene.fills[0];
    assert_eq!(sheet.order, 0, "below every entity, whose ranks start at 1");
    assert_eq!(sheet.style.rgb, [250, 250, 240]);
    assert!(!sheet.style.aci7 && !sheet.background);
    let xs: Vec<f64> = sheet.triangles.iter().map(|point| point.x).collect();
    let ys: Vec<f64> = sheet.triangles.iter().map(|point| point.y).collect();
    assert!(close(
        xs.iter().copied().fold(f64::INFINITY, f64::min),
        -7.5
    ));
    assert!(close(
        xs.iter().copied().fold(f64::NEG_INFINITY, f64::max),
        202.5
    ));
    assert!(close(
        ys.iter().copied().fold(f64::INFINITY, f64::min),
        -20.0
    ));
    assert!(close(
        ys.iter().copied().fold(f64::NEG_INFINITY, f64::max),
        277.0
    ));

    // The printable area is outlined with dashes in the margin colour.
    let dashes: Vec<_> = scene
        .strokes
        .iter()
        .filter(|stroke| stroke.order == 0)
        .collect();
    assert!(dashes.len() > 20, "{} dashes", dashes.len());
    for dash in &dashes {
        assert_eq!(dash.style.rgb, [128, 128, 128]);
        for point in &dash.points {
            let on_x = close(point.x, 0.0) || close(point.x, 195.0);
            let on_y = close(point.y, 0.0) || close(point.y, 257.0);
            assert!(on_x || on_y, "dash point {point:?} is off the outline");
        }
    }
    // The entity keeps its own rank and comes after the sheet in every list.
    let line = scene
        .strokes
        .iter()
        .position(|stroke| stroke.order > 0)
        .expect("the line");
    assert!(scene.strokes[..line].iter().all(|stroke| stroke.order == 0));
    assert!(scene.strokes[line..].iter().all(|stroke| stroke.order > 0));
}

/// ACI 7 is black on a light sheet and white on a dark one. A renderer
/// resolves it against its clear colour, which is the desk around the paper
/// when the paper is part of the scene: the compiler decides against the
/// paper instead.
#[test]
fn colour_seven_contrasts_with_the_paper_not_with_the_desk() {
    let mut doc = doc();
    a4_sheet(&mut doc);
    let line = doc
        .add_paper_space_entity(EntityType::Line(Line::from_coords(
            0.0, 0.0, 0.0, 50.0, 0.0, 0.0,
        )))
        .unwrap();
    let wipeout = doc
        .add_paper_space_entity(EntityType::Wipeout(Box::new(Wipeout::rectangular(
            Vector3::new(10.0, 10.0, 0.0),
            20.0,
            20.0,
        ))))
        .unwrap();
    for (rgb, ink) in [
        ([255, 255, 255], [0, 0, 0]),
        ([20, 20, 30], [255, 255, 255]),
    ] {
        let scene = compile(
            &doc,
            &CompileOptions {
                paper: Some(PaperStyle {
                    rgb,
                    margin_rgb: None,
                }),
                ..layout("Layout1")
            },
        );
        let stroke = scene
            .strokes
            .iter()
            .find(|stroke| stroke.source.handle == line)
            .unwrap();
        assert!(!stroke.style.aci7, "resolved against the paper");
        assert_eq!(stroke.style.rgb, ink);
        // A wipeout paints the background, which on a sheet is the paper.
        let mask = scene
            .fills
            .iter()
            .find(|fill| fill.source.handle == wipeout)
            .expect("wipeout fill");
        assert!(!mask.background);
        assert_eq!(mask.style.rgb, rgb);
    }
    // Without a paper style the choice stays with the renderer.
    let scene = compile(&doc, &layout("Layout1"));
    assert!(scene.strokes.iter().any(|stroke| stroke.style.aci7));
}

#[test]
fn zoom_paper_frames_the_sheet_and_falls_back_to_the_extents() {
    let mut doc = doc();
    a4_sheet(&mut doc);
    // Spare geometry far beside the sheet.
    doc.add_paper_space_entity(EntityType::Line(Line::from_coords(
        5000.0, 0.0, 0.0, 5100.0, 0.0, 0.0,
    )))
    .unwrap();
    let scene = compile(&doc, &layout("Layout1"));
    let view = View::zoom_paper(&scene, 800, 800);
    assert!(close(view.target.x, 97.5) && close(view.target.y, 128.5));
    assert!(
        view.height >= 297.0 && view.height < 297.0 * 1.1,
        "height {}",
        view.height
    );
    // A wide picture is bound by the paper width.
    let wide = View::zoom_paper(&scene, 2100, 100);
    assert!(wide.height >= 297.0);

    let model = compile(&doc, &CompileOptions::default());
    assert_eq!(
        View::zoom_paper(&model, 800, 600),
        View::zoom_extents(&model, 800, 600)
    );
}

#[test]
fn zoom_extents_frames_the_base_points_of_infinite_lines_when_nothing_else_is_drawn() {
    let mut doc = doc();
    doc.add_entity(EntityType::XLine(XLine::new(
        Vector3::new(10.0, 20.0, 0.0),
        Vector3::new(1.0, 1.0, 0.0),
    )))
    .unwrap();
    doc.add_entity(EntityType::Ray(crate::entities::Ray::new(
        Vector3::new(30.0, 40.0, 0.0),
        Vector3::new(1.0, 0.0, 0.0),
    )))
    .unwrap();
    let scene = compile(&doc, &CompileOptions::default());
    assert!(scene.bounds_min_max().is_none(), "nothing finite is drawn");
    let view = View::zoom_extents(&scene, 800, 600);
    assert!(
        close(view.target.x, 20.0) && close(view.target.y, 30.0),
        "target {:?}",
        view.target
    );
    assert!(view.height > 20.0 && view.height < 100.0, "{}", view.height);

    // A single construction line still gets a view around its base point.
    let mut doc = super::doc();
    doc.add_entity(EntityType::XLine(XLine::new(
        Vector3::new(10.0, 20.0, 0.0),
        Vector3::new(1.0, 0.0, 0.0),
    )))
    .unwrap();
    let view = View::zoom_extents(&compile(&doc, &CompileOptions::default()), 800, 600);
    assert!(close(view.target.x, 10.0) && close(view.target.y, 20.0));
    assert!(view.height > 0.0 && view.height.is_finite());
}

// --- 3. viewports ------------------------------------------------------------------

/// A viewport 40 x 40 at the origin showing the model 1:1, clipped by `boundary`.
fn clipped_window(doc: &mut CadDocument, boundary: EntityType) {
    let boundary = doc.add_entity_to_layout(boundary, "Layout1").unwrap();
    let mut viewport = model_window(Vector3::ZERO, 40.0, 40.0, 40.0);
    viewport.clip_boundary_handle = boundary;
    viewport.status.non_rectangular_clipping = true;
    doc.add_entity_to_layout(EntityType::Viewport(Box::new(viewport)), "Layout1")
        .unwrap();
}

/// The x range of the model line along y = `y` that a viewport clipped by
/// `boundary` shows.
fn shown_span(boundary: EntityType, y: f64) -> (f64, f64) {
    let mut doc = doc();
    let line = doc
        .add_entity(EntityType::Line(Line::from_coords(
            -30.0, y, 0.0, 30.0, y, 0.0,
        )))
        .unwrap();
    clipped_window(&mut doc, boundary);
    let scene = compile(&doc, &layout("Layout1"));
    let extent = extent_of(&scene, line);
    (extent[0], extent[2])
}

#[test]
fn viewport_clipped_by_a_circle_or_an_ellipse_follows_the_curve() {
    let (low, high) = shown_span(
        EntityType::Circle(Circle::from_center_radius(Vector3::ZERO, 10.0)),
        6.0,
    );
    assert!(
        (low + 8.0).abs() < 0.05 && (high - 8.0).abs() < 0.05,
        "{low}..{high}"
    );
    let (low, high) = shown_span(
        EntityType::Ellipse(Box::new(Ellipse::from_center_axes(
            Vector3::ZERO,
            Vector3::new(10.0, 0.0, 0.0),
            0.5,
        ))),
        3.0,
    );
    assert!(
        (low + 8.0).abs() < 0.05 && (high - 8.0).abs() < 0.05,
        "{low}..{high}"
    );
}

/// A planar region as ACIS 7.0 SAT text: one face in the plane z = 0 whose
/// loops are the closed `rings` of straight edges, the first the outline.
fn region_of_rings(rings: &[&[(f64, f64)]]) -> String {
    use std::fmt::Write as _;
    // Records 0..5 are the body, lump, shell, face and surface; then one
    // loop per ring, then a coedge, edge, vertex, point and curve per edge.
    let first_loop = 5;
    let first_edge = first_loop + rings.len();
    let mut starts = Vec::new();
    let mut next = first_edge;
    for ring in rings {
        starts.push(next);
        next += 5 * ring.len();
    }
    let mut records = vec![
        "body $-1 -1 $-1 $1 $-1 $-1".to_string(),
        "lump $-1 -1 $-1 $-1 $2 $0".to_string(),
        "shell $-1 -1 $-1 $-1 $-1 $3 $-1 $1".to_string(),
        format!("face $-1 -1 $-1 $-1 ${first_loop} $2 $-1 $4 forward double out"),
        "plane-surface $-1 -1 $-1 0 0 0 0 0 1 1 0 0 forward_v I I I I".to_string(),
    ];
    for (index, start) in starts.iter().enumerate() {
        let following = if index + 1 < rings.len() {
            format!("${}", first_loop + index + 1)
        } else {
            "$-1".to_string()
        };
        records.push(format!("loop $-1 -1 $-1 {following} ${start} $3"));
    }
    for (ring, start) in rings.iter().zip(&starts) {
        let n = ring.len();
        let at = |i: usize, k: usize| start + 5 * (i % n) + k;
        for (i, from) in ring.iter().enumerate() {
            let to = ring[(i + 1) % n];
            let (dx, dy) = (to.0 - from.0, to.1 - from.1);
            let length = dx.hypot(dy);
            records.push(format!(
                "coedge $-1 -1 $-1 ${} ${} $-1 ${} forward $5 $-1",
                at(i + 1, 0),
                at(i + n - 1, 0),
                at(i, 1)
            ));
            records.push(format!(
                "edge $-1 -1 $-1 ${} 0 ${} {length} ${} ${} forward @7 unknown",
                at(i, 2),
                at(i + 1, 2),
                at(i, 0),
                at(i, 4)
            ));
            records.push(format!("vertex $-1 -1 $-1 ${} ${}", at(i, 1), at(i, 3)));
            records.push(format!("point $-1 -1 $-1 {} {} 0", from.0, from.1));
            records.push(format!(
                "straight-curve $-1 -1 $-1 {} {} 0 {} {} 0 I I",
                from.0,
                from.1,
                dx / length,
                dy / length
            ));
        }
    }
    let mut text = String::from(
        "700 0 1 0\n@8 acadrust @8 ACIS 7.0 @24 Thu Jan 01 00:00:00 2026\n1e-06 9.9999999999999995e-07\n",
    );
    for (index, record) in records.iter().enumerate() {
        writeln!(text, "-{index} {record} #").unwrap();
    }
    text.push_str("End-of-ACIS-data\n");
    text
}

#[test]
fn viewport_clipped_by_a_region_follows_its_outline() {
    // The crate's own region: the quadrilateral (20, 20), (75, 20), (65, 60),
    // (20, 55). The viewport's rectangle is 80 x 80 about (45, 40) and shows
    // the model at 1:1 with the same coordinates.
    let mut doc = doc();
    let line = doc
        .add_entity(EntityType::Line(Line::from_coords(
            0.0, 40.0, 0.0, 100.0, 40.0, 0.0,
        )))
        .unwrap();
    let region = crate::entities::Region::from_sat(include_str!(
        "../../../examples/entity_atlas_assets/region.sat"
    ));
    let boundary = doc
        .add_entity_to_layout(EntityType::Region(Box::new(region)), "Layout1")
        .unwrap();
    let mut viewport = model_window(Vector3::new(45.0, 40.0, 0.0), 80.0, 80.0, 80.0);
    viewport.view_center = Vector3::new(45.0, 40.0, 0.0);
    viewport.clip_boundary_handle = boundary;
    viewport.status.non_rectangular_clipping = true;
    doc.add_entity_to_layout(EntityType::Viewport(Box::new(viewport)), "Layout1")
        .unwrap();
    let scene = compile(&doc, &layout("Layout1"));
    let extent = extent_of(&scene, line);
    // Along y = 40 the region runs from its left side at x = 20 to its
    // slanted right side at x = 70; the rectangle would show 5 to 85.
    assert!(
        close(extent[0], 20.0) && close(extent[2], 70.0),
        "shown from {} to {}",
        extent[0],
        extent[2]
    );
}

#[test]
fn viewport_clipped_by_a_region_with_a_hole_shows_nothing_in_the_hole() {
    // A square from -10 to 10 with a square hole from -3 to 3.
    let sat = region_of_rings(&[
        &[(-10.0, -10.0), (10.0, -10.0), (10.0, 10.0), (-10.0, 10.0)],
        &[(-3.0, -3.0), (-3.0, 3.0), (3.0, 3.0), (3.0, -3.0)],
    ]);
    let mut doc = doc();
    let line = doc
        .add_entity(EntityType::Line(Line::from_coords(
            -30.0, 0.0, 0.0, 30.0, 0.0, 0.0,
        )))
        .unwrap();
    clipped_window(
        &mut doc,
        EntityType::Region(Box::new(crate::entities::Region::from_sat(&sat))),
    );
    let scene = compile(&doc, &layout("Layout1"));
    let mut spans: Vec<(f64, f64)> = scene
        .strokes
        .iter()
        .filter(|stroke| stroke.source.selected_by(line))
        .flat_map(|stroke| stroke.points.windows(2))
        .map(|pair| (pair[0].x.min(pair[1].x), pair[0].x.max(pair[1].x)))
        .collect();
    spans.sort_by(|a, b| a.0.total_cmp(&b.0));
    let shown: f64 = spans.iter().map(|span| span.1 - span.0).sum();
    assert!(close(shown, 14.0), "{spans:?}");
    assert!(close(spans[0].0, -10.0) && close(spans[spans.len() - 1].1, 10.0));
    assert!(
        spans
            .iter()
            .all(|span| span.1 <= -3.0 + 1e-6 || span.0 >= 3.0 - 1e-6),
        "the hole from -3 to 3 is empty: {spans:?}"
    );
}

#[test]
fn viewport_clipped_by_a_polyline_follows_its_arcs() {
    // A square from -5 to 5 whose right side bulges out as a half circle.
    let mut boundary = LwPolyline::new();
    boundary.is_closed = true;
    boundary.vertices = vec![
        LwVertex::new(Vector2::new(-5.0, -5.0)),
        LwVertex::with_bulge(Vector2::new(5.0, -5.0), 1.0),
        LwVertex::new(Vector2::new(5.0, 5.0)),
        LwVertex::new(Vector2::new(-5.0, 5.0)),
    ];
    let (low, high) = shown_span(EntityType::LwPolyline(boundary), 0.0);
    assert!(close(low, -5.0), "{low}");
    assert!((high - 10.0).abs() < 0.05, "the arc reaches x = 10: {high}");
}

#[test]
fn viewport_clipped_by_a_closed_spline_follows_the_spline() {
    // A closed fit-point spline through the four points of a diamond of
    // radius 10: a rounded shape, well inside the 40 x 40 rectangle.
    let mut spline = Spline::from_fit_points(vec![
        Vector3::new(10.0, 0.0, 0.0),
        Vector3::new(0.0, 10.0, 0.0),
        Vector3::new(-10.0, 0.0, 0.0),
        Vector3::new(0.0, -10.0, 0.0),
        Vector3::new(10.0, 0.0, 0.0),
    ]);
    spline.flags.closed = true;
    let (low, high) = shown_span(EntityType::Spline(Box::new(spline)), 0.0);
    assert!(
        (low + 10.0).abs() < 1.5 && (high - 10.0).abs() < 1.5,
        "the spline bounds the line near -10..10, not the rectangle: {low}..{high}"
    );
}

/// Model line and wide polyline standing along world z, seen through a
/// viewport that looks down at 45 degrees from the front, so that depth along
/// the view direction is z / sqrt 2 and so is the paper y.
fn slanted_view(edit: impl FnOnce(&mut Viewport)) -> (Scene, Handle, Handle) {
    let mut doc = doc();
    doc.header.fill_mode = true;
    let line = doc
        .add_entity(EntityType::Line(Line::from_coords(
            5.0, 0.0, 0.0, 5.0, 0.0, 10.0,
        )))
        .unwrap();
    // OCS of the normal -y: x is world x, y is world z.
    let mut band = LwPolyline::new();
    band.normal = Vector3::new(0.0, -1.0, 0.0);
    band.constant_width = 2.0;
    band.vertices = vec![
        LwVertex::new(Vector2::new(0.0, 0.0)),
        LwVertex::new(Vector2::new(0.0, 10.0)),
    ];
    let band = doc.add_entity(EntityType::LwPolyline(band)).unwrap();
    let mut viewport = model_window(Vector3::ZERO, 60.0, 60.0, 60.0);
    viewport.view_direction = Vector3::new(0.0, -1.0, 1.0);
    edit(&mut viewport);
    doc.add_entity_to_layout(EntityType::Viewport(Box::new(viewport)), "Layout1")
        .unwrap();
    (compile(&doc, &layout("Layout1")), line, band)
}

fn fill_y_range(scene: &Scene, source: Handle) -> (f64, f64) {
    scene
        .fills
        .iter()
        .filter(|fill| fill.source.handle == source)
        .flat_map(|fill| &fill.triangles)
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(low, high), point| {
            (low.min(point.y), high.max(point.y))
        })
}

#[test]
fn viewport_clip_planes_cut_strokes_and_fills() {
    let (whole, line, band) = slanted_view(|_| {});
    let extent = extent_of(&whole, line);
    assert!(close(extent[1], 0.0) && close(extent[3], 10.0 * FRAC_1_SQRT_2));
    let (low, high) = fill_y_range(&whole, band);
    assert!(close(low, 0.0) && close(high, 10.0 * FRAC_1_SQRT_2));

    // Front plane at depth 5 / sqrt 2 (z = 5), back plane at z = 2: the
    // direction is not a unit vector, the distances are drawing units.
    let (cut, line, band) = slanted_view(|viewport| {
        viewport.status.front_clipping = true;
        viewport.status.front_clip_not_at_eye = true;
        viewport.front_clip_z = 5.0 * FRAC_1_SQRT_2;
        viewport.status.back_clipping = true;
        viewport.back_clip_z = 2.0 * FRAC_1_SQRT_2;
    });
    let extent = extent_of(&cut, line);
    assert!(
        close(extent[1], 2.0 * FRAC_1_SQRT_2) && close(extent[3], 5.0 * FRAC_1_SQRT_2),
        "the line is cut at both planes: {extent:?}"
    );
    let (low, high) = fill_y_range(&cut, band);
    assert!(
        close(low, 2.0 * FRAC_1_SQRT_2) && close(high, 5.0 * FRAC_1_SQRT_2),
        "the fill is cut at both planes: {low}..{high}"
    );
}

#[test]
fn viewport_ucs_lock_and_maxactvp_do_not_change_the_picture() {
    let build = |edit: &dyn Fn(&mut Viewport), maxactvp: i16| {
        let mut doc = doc();
        doc.header.max_active_viewports = maxactvp;
        doc.add_entity(EntityType::Line(Line::from_coords(
            -5.0, 0.0, 0.0, 5.0, 2.0, 0.0,
        )))
        .unwrap();
        for index in 0..4_i16 {
            let center = Vector3::new(f64::from(index) * 100.0, 0.0, 0.0);
            let mut viewport = model_window(center, 40.0, 40.0, 40.0);
            viewport.id = index + 2;
            edit(&mut viewport);
            doc.add_entity_to_layout(EntityType::Viewport(Box::new(viewport)), "Layout1")
                .unwrap();
        }
        let scene = compile(&doc, &layout("Layout1"));
        let mut lines: Vec<(i64, i64, i64, i64)> = scene
            .strokes
            .iter()
            .filter(|stroke| stroke.points.len() == 2)
            .map(|stroke| {
                let key = |value: f64| (value * 1e6).round() as i64;
                (
                    key(stroke.points[0].x),
                    key(stroke.points[0].y),
                    key(stroke.points[1].x),
                    key(stroke.points[1].y),
                )
            })
            .collect();
        lines.sort_unstable();
        lines
    };
    let plain = build(&|_| {}, 64);
    assert_eq!(plain.len(), 4, "one model line per viewport");
    let with_ucs = build(
        &|viewport| {
            viewport.ucs_per_viewport = true;
            viewport.ucs_origin = Vector3::new(3.0, 4.0, 5.0);
            viewport.ucs_x_axis = Vector3::new(0.0, 1.0, 0.0);
            viewport.ucs_y_axis = Vector3::new(-1.0, 0.0, 0.0);
            viewport.status.locked = true;
        },
        64,
    );
    assert_eq!(with_ucs, plain);
    // MAXACTVP limits the viewports that are live on screen; a plot shows
    // them all, and so does the scene.
    assert_eq!(build(&|_| {}, 2), plain);
}

#[test]
fn off_screen_viewport_shows_nothing() {
    let mut doc = doc();
    doc.add_entity(EntityType::Line(Line::from_coords(
        0.0, 0.0, 0.0, 8.0, 0.0, 0.0,
    )))
    .unwrap();
    let mut viewport = model_window(Vector3::ZERO, 80.0, 80.0, 20.0);
    viewport.off_screen = true;
    doc.add_entity_to_layout(EntityType::Viewport(Box::new(viewport)), "Layout1")
        .unwrap();
    let scene = compile(&doc, &layout("Layout1"));
    assert!(scene.strokes.is_empty());
}

/// A perspective viewport: the camera stands at the target plus the view
/// direction, and what is nearer to it is drawn larger.
#[test]
fn perspective_viewport_foreshortens_with_the_distance_from_the_camera() {
    let mut doc = doc();
    // Two equal lines across the view axis, at the target and 50 behind it.
    let near = doc
        .add_entity(EntityType::Line(Line::from_coords(
            -10.0, 0.0, 0.0, 10.0, 0.0, 0.0,
        )))
        .unwrap();
    let far = doc
        .add_entity(EntityType::Line(Line::from_coords(
            -10.0, 0.0, -50.0, 10.0, 0.0, -50.0,
        )))
        .unwrap();
    let mut viewport = model_window(Vector3::ZERO, 100.0, 100.0, 100.0);
    viewport.status.perspective = true;
    viewport.lens_length = 50.0;
    viewport.view_direction = Vector3::new(0.0, 0.0, 100.0);
    doc.add_entity_to_layout(EntityType::Viewport(Box::new(viewport)), "Layout1")
        .unwrap();
    let scene = compile(&doc, &layout("Layout1"));
    let near = extent_of(&scene, near);
    let far = extent_of(&scene, far);
    let near_length = near[2] - near[0];
    let far_length = far[2] - far[0];
    // 100 and 150 from the camera.
    assert!(
        (near_length / far_length - 1.5).abs() < 1e-6,
        "near {near_length}, far {far_length}"
    );
    assert!(close((near[0] + near[2]) / 2.0, 0.0) && close((far[0] + far[2]) / 2.0, 0.0));
    // The target plane fills the viewport like the picture of a 50 mm lens
    // on 35 mm film: its diagonal is 42 * distance / lens units, here 84 of
    // which the square viewport is 100 on paper across.
    let field = 84.0 / std::f64::consts::SQRT_2;
    assert!(
        (near_length - 20.0 * 100.0 / field).abs() < 1e-6,
        "near {near_length}"
    );
}

// --- 4. annotative objects -----------------------------------------------------------

/// An annotation scale `paper:drawing` in the drawing's scale list.
fn add_scale(doc: &mut CadDocument, name: &str, paper: f64, drawing: f64) -> Handle {
    let mut scale = Scale::new(name, paper, drawing);
    scale.handle = doc.allocate_handle();
    let handle = scale.handle;
    doc.objects.insert(handle, ObjectType::Scale(scale));
    handle
}

/// Gives `entity` one representation per `(scale, kind)`; the first is the
/// default one, whose placement the entity itself stores.
fn annotate(doc: &mut CadDocument, entity: Handle, leaves: Vec<(Handle, ObjectContextKind)>) {
    let mut scales = Dictionary::new();
    scales.handle = doc.allocate_handle();
    for (index, (scale, kind)) in leaves.into_iter().enumerate() {
        let handle = doc.allocate_handle();
        doc.objects.insert(
            handle,
            ObjectType::ObjectContextData(Box::new(ObjectContextData {
                handle,
                owner_handle: scales.handle,
                reactors: vec![scales.handle],
                xdictionary_handle: None,
                class_version: 4,
                has_file_to_extension_dictionary: true,
                uses_legacy_mleader_context_base: false,
                is_default: index == 0,
                scale,
                kind,
            })),
        );
        scales.entries.push((format!("*A{}", index + 1), handle));
    }
    let mut manager = Dictionary::new();
    manager.handle = doc.allocate_handle();
    manager
        .entries
        .push(("ACDB_ANNOTATIONSCALES".to_string(), scales.handle));
    let xdictionary = doc.ensure_extension_dictionary(entity);
    if let Some(ObjectType::Dictionary(dictionary)) = doc.objects.get_mut(&xdictionary) {
        dictionary
            .entries
            .push(("AcDbContextDataManager".to_string(), manager.handle));
    }
    doc.objects
        .insert(scales.handle, ObjectType::Dictionary(scales));
    doc.objects
        .insert(manager.handle, ObjectType::Dictionary(manager));
}

fn blkref(at: (f64, f64), scale: f64) -> ObjectContextKind {
    ObjectContextKind::BlkRef {
        rotation: 0.0,
        insertion: Vector3::new(at.0, at.1, 0.0),
        scale_factor: Vector3::new(scale, scale, scale),
    }
}

/// `ANNOALLVISIBLE` of a layout tab, which AutoCAD keeps as `AcadAnnoAV`
/// extended data on the LAYOUT object.
fn set_anno_all_visible(doc: &mut CadDocument, layout_name: &str, on: bool) {
    use crate::xdata::{ExtendedData, ExtendedDataRecord, XDataValue};
    let handle = layout_object(doc, layout_name).handle;
    let mut record = ExtendedDataRecord::new("AcadAnnoAV");
    record.add_value(XDataValue::Integer16(i16::from(on)));
    let mut xdata = ExtendedData::new();
    xdata.add_record(record);
    doc.object_xdata.insert(handle, xdata);
}

/// An annotative reference of a unit line: stored for 1:1 at the origin, with
/// a second representation for 1:50 at (100, 0), 50 times the size.
fn annotative_symbol(doc: &mut CadDocument) -> (Handle, Handle, Handle) {
    let one = add_scale(doc, "1:1", 1.0, 1.0);
    let fifty = add_scale(doc, "1:50", 1.0, 50.0);
    add_block_line(
        doc,
        "SYMBOL",
        Line::from_coords(0.0, 0.0, 0.0, 1.0, 0.0, 0.0),
    );
    let insert = doc
        .add_entity(EntityType::Insert(Box::new(Insert::new("SYMBOL", Vector3::ZERO))))
        .unwrap();
    annotate(
        doc,
        insert,
        vec![
            (one, blkref((0.0, 0.0), 1.0)),
            (fifty, blkref((100.0, 0.0), 50.0)),
        ],
    );
    (insert, one, fifty)
}

#[test]
fn model_space_shows_the_representation_of_the_current_annotation_scale() {
    let mut doc = doc();
    let (insert, _one, _fifty) = annotative_symbol(&mut doc);
    doc.header.current_annotation_scale = "1:1".to_string();
    let scene = compile(&doc, &CompileOptions::default());
    assert_eq!(extent_of(&scene, insert), [0.0, 0.0, 1.0, 0.0]);

    doc.header.current_annotation_scale = "1:50".to_string();
    let scene = compile(&doc, &CompileOptions::default());
    assert_eq!(extent_of(&scene, insert), [100.0, 0.0, 150.0, 0.0]);
}

#[test]
fn each_viewport_shows_the_representation_of_its_own_annotation_scale() {
    let mut doc = doc();
    let (insert, one, fifty) = annotative_symbol(&mut doc);
    // Both look at the model around (75, 0), 400 wide on 40 of paper.
    let mut first = model_window(Vector3::ZERO, 40.0, 40.0, 400.0);
    first.view_center = Vector3::new(75.0, 0.0, 0.0);
    let first = doc
        .add_entity_to_layout(EntityType::Viewport(Box::new(first)), "Layout1")
        .unwrap();
    let mut second = model_window(Vector3::new(100.0, 0.0, 0.0), 40.0, 40.0, 400.0);
    second.view_center = Vector3::new(75.0, 0.0, 0.0);
    second.id = 3;
    let second = doc
        .add_entity_to_layout(EntityType::Viewport(Box::new(second)), "Layout1")
        .unwrap();
    doc.set_viewport_annotation_scale(first, one);
    doc.set_viewport_annotation_scale(second, fifty);

    let scene = compile(&doc, &layout("Layout1"));
    let lines: Vec<_> = scene
        .strokes
        .iter()
        .filter(|stroke| stroke.source.selected_by(insert))
        .map(|stroke| (stroke.points[0].x, stroke.points[1].x))
        .collect();
    assert_eq!(lines.len(), 2, "{lines:?}");
    // Model x maps to paper (x - 75) / 10 + centre.
    assert!(lines
        .iter()
        .any(|&(start, end)| close(start, -7.5) && close(end, -7.4)));
    assert!(lines
        .iter()
        .any(|&(start, end)| close(start, 102.5) && close(end, 107.5)));
}

#[test]
fn annotative_object_without_the_scale_shows_only_when_all_are_visible() {
    let mut doc = doc();
    let one = add_scale(&mut doc, "1:1", 1.0, 1.0);
    let fifty = add_scale(&mut doc, "1:50", 1.0, 50.0);
    add_block_line(
        &mut doc,
        "SYMBOL",
        Line::from_coords(0.0, 0.0, 0.0, 1.0, 0.0, 0.0),
    );
    let insert = doc
        .add_entity(EntityType::Insert(Box::new(Insert::new("SYMBOL", Vector3::ZERO))))
        .unwrap();
    annotate(&mut doc, insert, vec![(one, blkref((0.0, 0.0), 1.0))]);
    let viewport = doc
        .add_entity_to_layout(
            EntityType::Viewport(Box::new(model_window(Vector3::ZERO, 40.0, 40.0, 40.0))),
            "Layout1",
        )
        .unwrap();
    doc.set_viewport_annotation_scale(viewport, fifty);

    // ANNOALLVISIBLE is 1 unless the layout says otherwise: the object shows
    // with the representation it has.
    let scene = compile(&doc, &layout("Layout1"));
    assert_eq!(extent_of(&scene, insert), [0.0, 0.0, 1.0, 0.0]);

    set_anno_all_visible(&mut doc, "Layout1", false);
    let scene = compile(&doc, &layout("Layout1"));
    assert!(scene
        .strokes
        .iter()
        .all(|stroke| !stroke.source.selected_by(insert)));
    assert!(scene.skipped.iter().any(|entry| {
        entry.source.handle == insert && entry.reason.contains("annotation scale")
    }));

    // The same in model space, with the Model tab's own setting.
    doc.header.current_annotation_scale = "1:50".to_string();
    let scene = compile(&doc, &CompileOptions::default());
    assert_eq!(extent_of(&scene, insert), [0.0, 0.0, 1.0, 0.0]);
    set_anno_all_visible(&mut doc, "Model", false);
    let scene = compile(&doc, &CompileOptions::default());
    assert!(scene.strokes.is_empty());
}

#[test]
fn annotative_text_is_placed_and_sized_for_the_scale_in_effect() {
    let mut doc = doc();
    let one = add_scale(&mut doc, "1:1", 1.0, 1.0);
    let fifty = add_scale(&mut doc, "1:50", 1.0, 50.0);
    let text = doc
        .add_entity(EntityType::Text(
            Box::new(Text::with_value("H", Vector3::ZERO).with_height(2.0)),
        ))
        .unwrap();
    let placed = |x: f64| ObjectContextKind::Text {
        horizontal_mode: 0,
        rotation: 0.0,
        insertion: Vector2::new(x, 0.0),
        alignment: Vector2::new(0.0, 0.0),
    };
    annotate(
        &mut doc,
        text,
        vec![(one, placed(0.0)), (fifty, placed(500.0))],
    );

    doc.header.current_annotation_scale = "1:1".to_string();
    let stored = extent_of(&compile(&doc, &CompileOptions::default()), text);
    assert!(stored[0] >= -0.5 && stored[2] < 5.0 && (stored[3] - 2.0).abs() < 0.5);

    // 1:50 shows the text 50 times the stored size, where that representation is.
    doc.header.current_annotation_scale = "1:50".to_string();
    let scaled = extent_of(&compile(&doc, &CompileOptions::default()), text);
    assert!(scaled[0] >= 475.0 && scaled[2] < 750.0, "{scaled:?}");
    assert!(
        ((scaled[3] - scaled[1]) / (stored[3] - stored[1]) - 50.0).abs() < 1e-6,
        "{stored:?} -> {scaled:?}"
    );
}

// --- 3b. the default viewport of a layout that was never opened -----------------

/// The viewport AutoCAD leaves in a layout it has not opened since the model
/// was drawn: 8.4 x 6.4 on the sheet, looking at the default 12 x 9 limits.
fn default_viewport() -> Viewport {
    let mut viewport = model_window(Vector3::new(5.0, 4.0, 0.0), 8.4, 6.4, 9.254_129_106_571_316);
    viewport.view_center = Vector3::new(6.0, 4.5, 0.0);
    viewport
}

/// The x range and the y of the strokes of `source` on Layout1 of `doc`.
fn shown_on_sheet(doc: &CadDocument, source: Handle) -> [f64; 4] {
    extent_of(&compile(doc, &layout("Layout1")), source)
}

/// AutoCAD fits such a viewport to the model the first time the layout is
/// opened; a file saved before that still holds the view of the empty limits.
#[test]
fn stale_default_viewport_is_fitted_to_the_model() {
    let mut doc = doc();
    let line = doc
        .add_entity(EntityType::Line(Line::from_coords(
            60.0, 37.0, 0.0, 70.0, 37.0, 0.0,
        )))
        .unwrap();
    doc.add_entity_to_layout(EntityType::Viewport(Box::new(default_viewport())), "Layout1")
        .unwrap();
    let extent = shown_on_sheet(&doc, line);
    // The 10 wide model fills the 8.4 wide viewport but for the margin of a
    // zoom to the extents, centred on the viewport.
    let width = extent[2] - extent[0];
    assert!(
        width > 8.4 * 0.95 && width < 8.4,
        "the model is fitted to the viewport: {extent:?}"
    );
    assert!(close((extent[0] + extent[2]) / 2.0, 5.0), "{extent:?}");
    assert!(close(extent[1], 4.0) && close(extent[3], 4.0), "{extent:?}");
}

#[test]
fn a_viewport_that_shows_part_of_the_model_keeps_its_view() {
    let mut doc = doc();
    // Reaches into the default frame (x from about -0.07 to 12.07) and far
    // out of it.
    let line = doc
        .add_entity(EntityType::Line(Line::from_coords(
            6.0, 4.5, 0.0, 500.0, 4.5, 0.0,
        )))
        .unwrap();
    doc.add_entity_to_layout(EntityType::Viewport(Box::new(default_viewport())), "Layout1")
        .unwrap();
    let extent = shown_on_sheet(&doc, line);
    // Drawn at the stored scale from the centre to the right edge.
    assert!(
        close(extent[0], 5.0) && close(extent[2], 9.2),
        "the stored view is kept: {extent:?}"
    );
}

#[test]
fn views_that_are_not_a_stale_default_are_left_alone() {
    let aimed = |edit: &dyn Fn(&mut Viewport)| {
        let mut doc = doc();
        let line = doc
            .add_entity(EntityType::Line(Line::from_coords(
                60.0, 37.0, 0.0, 70.0, 37.0, 0.0,
            )))
            .unwrap();
        let mut viewport = default_viewport();
        edit(&mut viewport);
        doc.add_entity_to_layout(EntityType::Viewport(Box::new(viewport)), "Layout1")
            .unwrap();
        let scene = compile(&doc, &layout("Layout1"));
        scene
            .strokes
            .iter()
            .filter(|stroke| stroke.source.selected_by(line))
            .count()
    };
    // Aimed on purpose at an empty place: a target says so.
    assert_eq!(
        aimed(&|viewport| viewport.view_target = Vector3::new(500.0, 500.0, 0.0)),
        0
    );
    // Panned away from the drawing limits, also to an empty place: a view
    // the user set, target or not.
    assert_eq!(
        aimed(&|viewport| viewport.view_center = Vector3::new(-500.0, -500.0, 0.0)),
        0
    );
    // Target and centre both zero: a placeholder, not a view of the limits.
    assert_eq!(aimed(&|viewport| viewport.view_center = Vector3::ZERO), 0);
    // Locked, twisted, or not a plan view: the user set these up.
    assert_eq!(aimed(&|viewport| viewport.status.locked = true), 0);
    assert_eq!(aimed(&|viewport| viewport.twist_angle = 0.3), 0);
    assert_eq!(
        aimed(&|viewport| viewport.view_direction = Vector3::new(0.0, -1.0, 0.0)),
        0
    );
    assert_eq!(aimed(&|viewport| viewport.status.perspective = true), 0);
    // The stale default itself shows the line.
    assert_eq!(aimed(&|_| {}), 1);
}

#[test]
fn default_viewport_of_an_empty_model_keeps_its_view() {
    let mut doc = doc();
    doc.add_entity_to_layout(EntityType::Viewport(Box::new(default_viewport())), "Layout1")
        .unwrap();
    let scene = compile(&doc, &layout("Layout1"));
    // Only the border of the viewport.
    assert_eq!(scene.strokes.len(), 1);
    assert_eq!(scene.strokes[0].points.len(), 5);
    assert!(scene.fallbacks.is_empty());
}
