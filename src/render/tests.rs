use std::f64::consts::FRAC_PI_2;

use crate::document::CadDocument;
use crate::entities::ViewportRenderMode;
use crate::entities::{
    Arc, AttributeDefinition, BoundaryEdge, BoundaryPath, Circle, EntityCommon, EntityType,
    ExtendedEntity, ExtendedEntityData, Face3D, Hatch, Insert, InvisibleEdgeFlags, Line,
    LwPolyline, LwVertex, MText, Point, Polyline, Polyline2D, Polyline3D, PolylineEdge,
    SectionObjectData, SectionSymbol, SectionSymbolPoint, SectionViewStyle, Solid, Spline, Text,
    Vertex2D, ViewBorder, Viewport,
};
use crate::objects::{ObjectType, SortEntitiesTable, VisualStyle};
use crate::tables::{BlockRecord, Layer, LineType, LineTypeElement, TableEntry, TextStyle};
use crate::types::{Color, Handle, LineWeight, Vector2, Vector3};

use super::visual_style::{
    EdgeMode, FaceColorMode, FaceShading, LightingModel, StandardVisualStyle, VisualStyleRequest,
};
use super::{compile, CompileOptions, Curve, DisplaySpace, DrawPath, SolidStyle, View};

fn doc() -> CadDocument {
    CadDocument::new()
}

fn add_layer(doc: &mut CadDocument, name: &str, color: Color) {
    let mut layer = Layer::new(name);
    layer.color = color;
    layer.line_weight = LineWeight::Value(50);
    doc.layers.add(layer).unwrap();
}

fn add_dashed(doc: &mut CadDocument) {
    let mut linetype = LineType::new("DASHED");
    linetype.elements = vec![LineTypeElement::dash(1.0), LineTypeElement::space(1.0)];
    linetype.pattern_length = 2.0;
    doc.line_types.add(linetype).unwrap();
}

/// `actual` holds the lengths `expected`, in order, to `tolerance`.
fn assert_lengths(actual: &[f64], expected: &[f64], tolerance: f64, what: &str) {
    assert_eq!(
        actual.len(),
        expected.len(),
        "{what}: {actual:?}, expected {expected:?}"
    );
    for (index, (left, right)) in actual.iter().zip(expected).enumerate() {
        assert!(
            (left - right).abs() < tolerance,
            "{what}: length {index} is {left}, expected {right} ({actual:?})"
        );
    }
}

fn add_block_line(doc: &mut CadDocument, name: &str, mut line: Line) -> Handle {
    let mut record = BlockRecord::new(name);
    let handle = doc.allocate_handle();
    record.set_handle(handle);
    doc.block_records.add(record).unwrap();
    line.common.owner_handle = handle;
    doc.add_entity(EntityType::Line(line)).unwrap();
    handle
}

#[test]
fn bylayer_color_comes_from_the_layer() {
    let mut doc = doc();
    add_layer(&mut doc, "Walls", Color::RED);
    let mut line = Line::from_coords(0.0, 0.0, 0.0, 10.0, 0.0, 0.0);
    line.common.layer = "Walls".to_string();
    doc.add_entity(EntityType::Line(line)).unwrap();

    let scene = compile(&doc, &CompileOptions::default());
    assert_eq!(scene.strokes.len(), 1);
    assert_eq!(scene.strokes[0].style.rgb, [255, 0, 0]);
    assert_eq!(scene.strokes[0].style.layer, "Walls");
    assert!(scene.strokes[0].style.cosmetic);
    assert!(scene.fallbacks.is_empty());
}

#[test]
fn byblock_and_layer_zero_follow_the_insert() {
    let mut doc = doc();
    add_layer(&mut doc, "Walls", Color::GREEN);
    let mut line = Line::from_coords(0.0, 0.0, 0.0, 10.0, 0.0, 0.0);
    line.common.layer = "0".to_string();
    line.common.color = Color::ByBlock;
    add_block_line(&mut doc, "WIDGET", line);

    let mut insert = Insert::new("WIDGET", Vector3::new(5.0, 5.0, 0.0));
    insert.rotation = FRAC_PI_2;
    insert.common.layer = "Walls".to_string();
    insert.common.color = Color::RED;
    doc.add_entity(EntityType::Insert(Box::new(insert))).unwrap();

    let scene = compile(&doc, &CompileOptions::default());
    assert_eq!(scene.strokes.len(), 1);
    let stroke = &scene.strokes[0];
    assert_eq!(stroke.style.rgb, [255, 0, 0]);
    assert_eq!(stroke.style.layer, "Walls");
    assert_eq!(stroke.path, DrawPath::Dedicated);
    let start = stroke.points[0];
    let end = stroke.points[1];
    assert!((start.x - 5.0).abs() < 1e-6 && (start.y - 5.0).abs() < 1e-6);
    assert!((end.x - 5.0).abs() < 1e-6 && (end.y - 15.0).abs() < 1e-6);
}

/// A ByBlock line on layer "Inner" in a block, its insert ByLayer on "Walls"; with `nested`, that
/// insert is itself ByBlock on "Middle", in a block whose insert is the one on "Walls".
fn byblock_line_on_its_own_layer(nested: bool) -> super::Scene {
    let mut doc = doc();
    add_layer(&mut doc, "Walls", Color::GREEN);
    for name in ["Inner", "Middle"] {
        add_layer(&mut doc, name, Color::BLUE);
        doc.layers.get_mut(name).unwrap().line_weight = LineWeight::Value(18);
        doc.layers.get_mut(name).unwrap().transparency = crate::types::Transparency::from_percent(0.5);
        doc.layers.get_mut(name).unwrap().line_type = "DASHED".to_string();
    }
    add_dashed(&mut doc);
    let walls = doc.layers.get_mut("Walls").unwrap();
    walls.line_weight = LineWeight::Value(70);
    walls.transparency = crate::types::Transparency::from_percent(0.2);
    doc.header.lineweight_display = true;
    let mut line = Line::from_coords(0.0, 0.0, 0.0, 10.0, 0.0, 0.0);
    line.common.layer = "Inner".to_string();
    line.common.color = Color::ByBlock;
    line.common.line_weight = LineWeight::ByBlock;
    line.common.linetype = "ByBlock".to_string();
    line.common.transparency = crate::types::Transparency::ByBlock;
    add_block_line(&mut doc, "WIDGET", line);
    let mut outer = Insert::new("WIDGET", Vector3::ZERO);
    if nested {
        let mut record = BlockRecord::new("HOLDER");
        let handle = doc.allocate_handle();
        record.set_handle(handle);
        doc.block_records.add(record).unwrap();
        let mut inner = Insert::new("WIDGET", Vector3::ZERO);
        inner.common.owner_handle = handle;
        inner.common.layer = "Middle".to_string();
        inner.common.color = Color::ByBlock;
        inner.common.line_weight = LineWeight::ByBlock;
        inner.common.linetype = "ByBlock".to_string();
        inner.common.transparency = crate::types::Transparency::ByBlock;
        doc.add_entity(EntityType::Insert(Box::new(inner))).unwrap();
        outer = Insert::new("HOLDER", Vector3::ZERO);
    }
    outer.common.layer = "Walls".to_string();
    doc.add_entity(EntityType::Insert(Box::new(outer))).unwrap();
    compile(&doc, &CompileOptions::default())
}

#[test]
fn byblock_on_another_layer_takes_the_layer_of_the_insert() {
    // As BricsCAD plots it: what is ByLayer on the insert is the insert's layer's, not the line's.
    for nested in [false, true] {
        let scene = byblock_line_on_its_own_layer(nested);
        assert_eq!(scene.strokes.len(), 1, "one unbroken line, nested: {nested}");
        let style = &scene.strokes[0].style;
        assert_eq!(style.rgb, [0, 255, 0], "nested: {nested}");
        assert!((style.opacity - 0.8).abs() < 0.01, "nested: {nested}, {}", style.opacity);
        assert!((style.lineweight_mm - 0.7).abs() < 1e-9, "nested: {nested}, {}", style.lineweight_mm);
        // Still on its own layer, to be frozen or switched off with it.
        assert_eq!(style.layer, "Inner", "nested: {nested}");
    }
}

#[test]
fn byblock_linetype_is_continuous_where_the_layer_of_the_insert_is_missing() {
    let mut doc = doc();
    add_dashed(&mut doc);
    add_layer(&mut doc, "Inner", Color::BLUE);
    doc.layers.get_mut("Inner").unwrap().line_type = "DASHED".to_string();
    let mut line = Line::from_coords(0.0, 0.0, 0.0, 10.0, 0.0, 0.0);
    line.common.layer = "Inner".to_string();
    line.common.linetype = "ByBlock".to_string();
    add_block_line(&mut doc, "WIDGET", line);
    let mut insert = Insert::new("WIDGET", Vector3::ZERO);
    insert.common.layer = "Missing".to_string();
    let insert = doc.add_entity(EntityType::Insert(Box::new(insert))).unwrap();
    assert_eq!(compile(&doc, &CompileOptions::default()).strokes.len(), 1);
    // On a layer that is there, with that linetype, the same line is dashed.
    doc.get_entity_mut(insert).unwrap().common_mut().layer = "Inner".to_string();
    assert!(compile(&doc, &CompileOptions::default()).strokes.len() > 1);
}

#[test]
fn linetype_scale_fits_alignment_a() {
    let mut doc = doc();
    add_dashed(&mut doc);
    doc.header.linetype_scale = 1.0;
    let mut line = Line::from_coords(0.0, 0.0, 0.0, 4.0, 0.0, 0.0);
    line.common.linetype = "DASHED".to_string();
    doc.add_entity(EntityType::Line(line)).unwrap();

    let scene = compile(&doc, &CompileOptions::default());
    let dashes: Vec<(f64, f64)> = scene
        .strokes
        .iter()
        .filter(|stroke| !stroke.dot)
        .map(|stroke| (stroke.points[0].x, stroke.points[1].x))
        .collect();
    // Two repeats of dash 1, gap 1 cover the line exactly: nothing is left to
    // lengthen the end dashes with, so each end keeps half of the first dash.
    assert_same_spans(&dashes, &[(0.0, 0.5), (1.5, 2.5), (3.5, 4.0)]);
}

#[test]
fn plinegen_continues_the_pattern_across_vertices() {
    let mut doc = doc();
    add_dashed(&mut doc);
    let mut restarted = LwPolyline::new();
    restarted.common.linetype = "DASHED".to_string();
    restarted.vertices = vec![
        LwVertex::new(Vector2::new(0.0, 0.0)),
        LwVertex::new(Vector2::new(3.0, 0.0)),
        LwVertex::new(Vector2::new(8.0, 0.0)),
    ];
    let mut continuous = restarted.clone();
    continuous.plinegen = true;
    let restarted = doc.add_entity(EntityType::LwPolyline(restarted)).unwrap();
    let continuous = doc.add_entity(EntityType::LwPolyline(continuous)).unwrap();

    let scene = compile(&doc, &CompileOptions::default());
    let along = [
        Vector3::new(0.0, 0.0, 0.0),
        Vector3::new(3.0, 0.0, 0.0),
        Vector3::new(8.0, 0.0, 0.0),
    ];
    // Generation off: the segments of 3 and 5 are fitted each on its own, so
    // a dash ends at the vertex and the next segment starts with one.
    assert_same_spans(
        &cut_spans(&scene, restarted, &along),
        &[(0.0, 1.0), (2.0, 4.0), (5.0, 6.0), (7.0, 8.0)],
    );
    // Generation on: one pattern over the length of 8, which passes the
    // vertex in a gap.
    assert_same_spans(
        &cut_spans(&scene, continuous, &along),
        &[(0.0, 0.5), (1.5, 2.5), (3.5, 4.5), (5.5, 6.5), (7.5, 8.0)],
    );
    assert!(scene.fallbacks.is_empty());
}

#[test]
fn default_model_lineweight_matches_the_chart() {
    let scale = super::DEFAULT_MODEL_LINEWEIGHT_PX_PER_MM;
    assert_eq!(scale, 8.0);
    assert_eq!(super::model_lineweight_pixels(0.00, scale), 1);
    assert_eq!(super::model_lineweight_pixels(0.13, scale), 1);
    assert_eq!(super::model_lineweight_pixels(0.25, scale), 2);
    assert_eq!(super::model_lineweight_pixels(0.50, scale), 4);
    assert_eq!(super::model_lineweight_pixels(1.00, scale), 8);
    assert_eq!(super::model_lineweight_pixels(2.11, scale), 17);
}

#[test]
fn lineweight_display_uses_millimetres() {
    let mut doc = doc();
    doc.header.lineweight_display = true;
    let mut line = Line::from_coords(0.0, 0.0, 0.0, 1.0, 0.0, 0.0);
    line.common.line_weight = LineWeight::Value(25);
    doc.add_entity(EntityType::Line(line)).unwrap();

    let scene = compile(&doc, &CompileOptions::default());
    assert!(!scene.strokes[0].style.cosmetic);
    assert!((scene.strokes[0].style.lineweight_mm - 0.25).abs() < 1e-9);
}

#[test]
fn bulged_polyline_is_more_than_a_chord() {
    let mut doc = doc();
    let mut poly = LwPolyline::new();
    poly.vertices = vec![
        LwVertex::with_bulge(Vector2::new(0.0, 0.0), 1.0),
        LwVertex::new(Vector2::new(10.0, 0.0)),
    ];
    doc.add_entity(EntityType::LwPolyline(poly)).unwrap();

    let scene = compile(&doc, &CompileOptions::default());
    assert_eq!(scene.strokes.len(), 1);
    assert!(scene.strokes[0].points.len() > 2);
    let first = scene.strokes[0].points.first().unwrap();
    let last = scene.strokes[0].points.last().unwrap();
    assert!(first.x.abs() < 1e-6 && first.y.abs() < 1e-6);
    assert!((last.x - 10.0).abs() < 1e-5 && last.y.abs() < 1e-5);
    assert!(
        matches!(scene.strokes[0].curves.as_slice(), [Curve::Elliptic { .. }]),
        "a bulge is an arc, not a polyline"
    );
}

#[test]
fn frozen_layer_is_skipped() {
    let mut doc = doc();
    add_layer(&mut doc, "Hidden", Color::RED);
    doc.layers.get_mut("Hidden").unwrap().flags.frozen = true;
    let mut line = Line::from_coords(0.0, 0.0, 0.0, 1.0, 0.0, 0.0);
    line.common.layer = "Hidden".to_string();
    doc.add_entity(EntityType::Line(line)).unwrap();

    let scene = compile(&doc, &CompileOptions::default());
    assert!(scene.strokes.is_empty());
    assert_eq!(scene.skipped.len(), 1);
    assert!(scene.skipped[0].reason.contains("frozen"));
}

#[test]
fn fallback_list_is_empty_and_a_ray_is_a_line() {
    assert!(super::FALLBACK_KINDS.is_empty());
    let mut doc = doc();
    doc.add_entity(EntityType::Ray(crate::entities::Ray::new(
        Vector3::new(2.0, 3.0, 0.0),
        Vector3::new(1.0, 0.0, 0.0),
    )))
    .unwrap();
    let scene = compile(&doc, &CompileOptions::default());
    assert!(scene.fallbacks.is_empty());
    assert_eq!(scene.strokes.len(), 1);
    assert_eq!(scene.strokes[0].path, DrawPath::Infinite);
    assert!((scene.strokes[0].points[0].x - 2.0).abs() < 1e-9);
    assert!((scene.strokes[0].points[0].y - 3.0).abs() < 1e-9);
    assert!(scene.strokes[0].points[1].x > 2.0);
    assert!((scene.strokes[0].points[1].y - 3.0).abs() < 1e-9);
}

#[test]
fn infinite_entities_do_not_dominate_zoom_extents() {
    let mut doc = doc();
    doc.add_entity(EntityType::Line(Line::from_coords(
        0.0, 0.0, 0.0, 10.0, 0.0, 0.0,
    )))
    .unwrap();
    doc.add_entity(EntityType::Ray(crate::entities::Ray::new(
        Vector3::new(0.0, 20.0, 0.0),
        Vector3::new(1.0, 0.0, 0.0),
    )))
    .unwrap();
    let scene = compile(&doc, &CompileOptions::default());
    let view = View::zoom_extents(&scene, 800, 600);
    assert!(
        view.height < 20.0,
        "synthetic ray endpoint dominated view: {}",
        view.height
    );
    assert!((view.target.x - 5.0).abs() < 1e-6);
    assert!((view.target.y).abs() < 1e-6);
}

#[test]
fn standard_views_match_the_paper_viewport_axes() {
    let axes = |direction: Vector3| {
        View {
            direction,
            ..View::default()
        }
        .basis()
    };
    let (right, up, _) = axes(Vector3::UNIT_Z);
    assert!(right.distance(&Vector3::UNIT_X) < 1e-9);
    assert!(up.distance(&Vector3::UNIT_Y) < 1e-9);
    let (right, up, _) = axes(-Vector3::UNIT_Y);
    assert!(right.distance(&Vector3::UNIT_X) < 1e-9);
    assert!(up.distance(&Vector3::UNIT_Z) < 1e-9);
    let (right, up, _) = axes(Vector3::UNIT_X);
    assert!(right.distance(&Vector3::UNIT_Y) < 1e-9);
    assert!(up.distance(&Vector3::UNIT_Z) < 1e-9);
}

#[test]
fn screen_projection_centers_the_target() {
    let view = View {
        target: Vector3::new(10.0, 5.0, 0.0),
        height: 20.0,
        ..View::default()
    };
    let center = view.project(Vector3::new(10.0, 5.0, 0.0), 400, 200);
    assert!((center.x - 200.0).abs() < 1e-9);
    assert!((center.y - 100.0).abs() < 1e-9);
    let right = view.project(Vector3::new(30.0, 5.0, 0.0), 400, 200);
    assert!((right.x - 400.0).abs() < 1e-9);
    let up = view.project(Vector3::new(10.0, 15.0, 0.0), 400, 200);
    assert!(up.y.abs() < 1e-9);
}

#[test]
fn pick_screen_hits_a_stroke_and_misses_empty_space() {
    let mut doc = doc();
    let handle = doc
        .add_entity(EntityType::Line(Line::from_coords(
            0.0, 0.0, 0.0, 10.0, 0.0, 0.0,
        )))
        .unwrap();
    let scene = compile(&doc, &CompileOptions::default());
    let view = View {
        target: Vector3::new(5.0, 0.0, 0.0),
        height: 20.0,
        ..View::default()
    };
    let hit = scene.pick_screen(&view, (400, 200), 200.0, 101.0, 3.0);
    assert_eq!(hit.map(|source| source.handle), Some(handle));
    assert!(scene
        .pick_screen(&view, (400, 200), 200.0, 160.0, 3.0)
        .is_none());
}

#[test]
fn pick_screen_prefers_the_nearer_fill() {
    let mut doc = doc();
    doc.header.fill_mode = true;
    let far = doc
        .add_entity(EntityType::Solid(Box::new(Solid::triangle(
            Vector3::new(-5.0, -5.0, 0.0),
            Vector3::new(5.0, -5.0, 0.0),
            Vector3::new(-5.0, 5.0, 0.0),
        ))))
        .unwrap();
    let near = doc
        .add_entity(EntityType::Solid(Box::new(Solid::triangle(
            Vector3::new(-5.0, -5.0, 5.0),
            Vector3::new(5.0, -5.0, 5.0),
            Vector3::new(-5.0, 5.0, 5.0),
        ))))
        .unwrap();
    let scene = compile(&doc, &CompileOptions::default());
    let view = View {
        target: Vector3::new(0.0, 0.0, 0.0),
        height: 20.0,
        ..View::default()
    };
    let hit = scene.pick_screen(&view, (400, 200), 180.0, 120.0, 0.0);
    assert_eq!(
        hit.map(|source| source.handle),
        Some(near),
        "the fill closer to a plan camera wins, far was {far}"
    );
}

#[test]
fn picking_a_nested_line_selects_the_insert() {
    let mut doc = doc();
    let mut line = Line::from_coords(0.0, 0.0, 0.0, 10.0, 0.0, 0.0);
    line.common.layer = "0".to_string();
    add_block_line(&mut doc, "WIDGET", line);
    let insert = doc
        .add_entity(EntityType::Insert(Box::new(Insert::new(
            "WIDGET",
            Vector3::new(5.0, 5.0, 0.0),
        ))))
        .unwrap();
    let scene = compile(&doc, &CompileOptions::default());
    let view = View {
        target: Vector3::new(10.0, 5.0, 0.0),
        height: 20.0,
        ..View::default()
    };
    let hit = scene
        .pick_screen(&view, (400, 200), 250.0, 100.0, 3.0)
        .expect("the inserted line is pickable");
    assert_eq!(hit.selection_handle(), insert);
    assert!(hit.insert_path.contains(&insert));
}

#[test]
fn orbit_keeps_an_orthonormal_frame() {
    let mut view = View {
        direction: -Vector3::UNIT_Y,
        twist: 0.2,
        ..View::default()
    };
    for _ in 0..24 {
        view.orbit(0.17, -0.11);
        let (right, up, direction) = view.basis();
        assert!((right.length() - 1.0).abs() < 1e-9);
        assert!((up.length() - 1.0).abs() < 1e-9);
        assert!((direction.length() - 1.0).abs() < 1e-9);
        assert!(right.dot(&up).abs() < 1e-9);
        assert!(right.dot(&direction).abs() < 1e-9);
        assert!(up.dot(&direction).abs() < 1e-9);
        let again = View {
            direction: view.direction,
            twist: view.twist,
            ..View::default()
        }
        .basis();
        assert!(again.0.distance(&right) < 1e-9);
    }
}

#[test]
fn frame_fits_the_current_view_plane() {
    let mut doc = doc();
    doc.add_entity(EntityType::Line(Line::from_coords(
        0.0, 0.0, 0.0, 0.0, 0.0, 100.0,
    )))
    .unwrap();
    let scene = compile(&doc, &CompileOptions::default());
    let mut view = View {
        direction: -Vector3::UNIT_Y,
        ..View::default()
    };
    view.frame(&scene, 100, 100);
    assert!((view.target.z - 50.0).abs() < 1e-6);
    assert!(
        view.height > 100.0 && view.height < 120.0,
        "{}",
        view.height
    );
}

#[cfg(feature = "gpu")]
#[test]
fn front_view_draws_a_vertical_world_z_line() {
    let mut doc = doc();
    doc.header.lineweight_display = true;
    let mut line = Line::from_coords(0.0, 0.0, 0.0, 0.0, 0.0, 100.0);
    line.common.color = Color::RED;
    line.common.line_weight = LineWeight::Value(50);
    doc.add_entity(EntityType::Line(line)).unwrap();
    let image = match pollster::block_on(super::render_rgba_with(
        &doc,
        &View {
            target: Vector3::new(0.0, 0.0, 50.0),
            height: 150.0,
            direction: -Vector3::UNIT_Y,
            ..View::default()
        },
        64,
        64,
        &CompileOptions::default(),
        &super::RendererConfig {
            samples: 1,
            ..super::RendererConfig::default()
        },
    )) {
        Err(super::RenderError::NoAdapter) => return,
        Err(error) => panic!("{error}"),
        Ok(image) => image,
    };
    let x = image.width / 2;
    let mut red = 0u32;
    for y in 0..image.height {
        let index = ((y * image.width + x) * 4) as usize;
        if image.pixels[index] > 80 && image.pixels[index + 1] < 80 {
            red += 1;
        }
    }
    assert!(
        red > 20,
        "front view lost the vertical line, red rows {red}"
    );
}

#[test]
fn every_standard_visual_style_has_a_recipe() {
    assert_eq!(StandardVisualStyle::ALL.len(), 14);
    for kind in StandardVisualStyle::ALL {
        let resolved = super::ResolvedVisualStyle::from_standard(kind);
        assert_eq!(resolved.kind, kind);
        let again = StandardVisualStyle::from_name(kind.as_str()).unwrap();
        assert_eq!(again, kind);
    }
    let hidden = super::ResolvedVisualStyle::from_standard(StandardVisualStyle::Hidden);
    assert_eq!(hidden.faces, FaceShading::Flat);
    assert_eq!(hidden.face_color, FaceColorMode::Background);
    assert!(hidden.hidden_removal);
    let xray = super::ResolvedVisualStyle::from_standard(StandardVisualStyle::XRay);
    assert!(xray.face_opacity < 1.0);
    assert_eq!(xray.edges, EdgeMode::Isolines);
    let sketchy = super::ResolvedVisualStyle::from_standard(StandardVisualStyle::Sketchy);
    assert!(sketchy.sketchy);
    assert_eq!(sketchy.face_color, FaceColorMode::Background);
    let conceptual = super::ResolvedVisualStyle::from_standard(StandardVisualStyle::Conceptual);
    assert_eq!(conceptual.lighting, LightingModel::Gooch);
    assert_eq!(conceptual.face_color, FaceColorMode::Object);
    assert_eq!(conceptual.edges, EdgeMode::Facet);
    let gray = super::ResolvedVisualStyle::from_standard(StandardVisualStyle::ShadesOfGray);
    assert_eq!(gray.face_color, FaceColorMode::Mono);
    let realistic = super::ResolvedVisualStyle::from_standard(StandardVisualStyle::Realistic);
    assert_eq!(realistic.faces, FaceShading::Gouraud);
    assert_eq!(realistic.edges, EdgeMode::None);
    let shaded = super::ResolvedVisualStyle::from_standard(StandardVisualStyle::Shaded);
    assert_eq!(shaded.edges, EdgeMode::None);
    let shaded_edges =
        super::ResolvedVisualStyle::from_standard(StandardVisualStyle::ShadedWithEdges);
    assert_ne!(shaded_edges.edges, EdgeMode::None);
    let wireframe = super::ResolvedVisualStyle::from_standard(StandardVisualStyle::Wireframe2D);
    assert!(!wireframe.hidden_removal);
}

#[test]
fn custom_face_color_modes_follow_the_dxf_values() {
    for (mode, expected) in [
        (0, FaceColorMode::Object),
        (1, FaceColorMode::Object),
        (2, FaceColorMode::Background),
        (3, FaceColorMode::Custom),
        (4, FaceColorMode::Mono),
        (5, FaceColorMode::Tint),
        (6, FaceColorMode::Desaturate),
    ] {
        let mut style = VisualStyle::new();
        style.face_color_mode = mode;
        let resolved = super::ResolvedVisualStyle::from_object(&style);
        assert_eq!(resolved.face_color, expected, "face color mode {mode}");
    }
}

#[test]
fn render_mode_and_named_style_both_resolve() {
    for mode in [
        ViewportRenderMode::Wireframe2D,
        ViewportRenderMode::Wireframe3D,
        ViewportRenderMode::HiddenLine,
        ViewportRenderMode::FlatShaded,
        ViewportRenderMode::GouraudShaded,
        ViewportRenderMode::FlatShadedWithEdges,
        ViewportRenderMode::GouraudShadedWithEdges,
    ] {
        let resolved = super::ResolvedVisualStyle::from_render_mode(mode);
        assert!(!resolved.name.is_empty());
    }

    let mut doc = doc();
    let mut style = VisualStyle::new();
    style.description = "X-Ray".to_string();
    style.handle = doc.allocate_handle();
    let handle = style.handle;
    doc.objects.insert(handle, ObjectType::VisualStyle(style));
    doc.vports.get_mut("*Active").unwrap().visual_style_handle = handle;

    let scene = compile(&doc, &CompileOptions::default());
    assert_eq!(scene.visual_style.kind, StandardVisualStyle::XRay);

    let mut custom = VisualStyle::new();
    custom.description = "SiteShade".to_string();
    custom.face_lighting_model = 2;
    custom.edge_model = 2;
    custom.face_color_mode = 4;
    let resolved = super::ResolvedVisualStyle::from_object(&custom);
    assert_eq!(resolved.kind, StandardVisualStyle::Custom);
    assert_eq!(resolved.faces, FaceShading::Gouraud);
    assert_eq!(resolved.edges, EdgeMode::Facet);
    assert_eq!(resolved.face_color, FaceColorMode::Mono);

    let mut options = CompileOptions {
        visual_style: VisualStyleRequest::RenderMode(ViewportRenderMode::HiddenLine),
        ..CompileOptions::default()
    };
    let scene = compile(&doc, &options);
    assert_eq!(scene.visual_style.kind, StandardVisualStyle::Hidden);

    options.visual_style = VisualStyleRequest::Standard(StandardVisualStyle::Conceptual);
    let scene = compile(&doc, &options);
    assert_eq!(scene.visual_style.kind, StandardVisualStyle::Conceptual);
    assert_eq!(scene.visual_style.lighting, LightingModel::Gooch);
}

#[test]
fn conceptual_keeps_entity_and_layer_colors() {
    let mut doc = doc();
    add_layer(&mut doc, "Walls", Color::Index(1));
    doc.header.fill_mode = true;
    let mut line = Line::from_coords(0.0, 0.0, 0.0, 10.0, 0.0, 0.0);
    line.common.layer = "Walls".to_string();
    doc.add_entity(EntityType::Line(line)).unwrap();
    let mut solid = Solid::triangle(
        Vector3::new(0.0, 0.0, 0.0),
        Vector3::new(10.0, 0.0, 0.0),
        Vector3::new(0.0, 10.0, 0.0),
    );
    solid.common.color = Color::Rgb {
        r: 0,
        g: 96,
        b: 200,
    };
    doc.add_entity(EntityType::Solid(Box::new(solid))).unwrap();

    let options = CompileOptions {
        visual_style: VisualStyleRequest::Standard(StandardVisualStyle::Conceptual),
        ..CompileOptions::default()
    };
    let scene = compile(&doc, &options);

    let line = scene
        .strokes
        .iter()
        .find(|stroke| stroke.style.layer == "Walls")
        .expect("the ByLayer line is compiled");
    assert_eq!(line.style.rgb, [255, 0, 0]);
    assert!(!line.style.aci7);

    let fill = scene
        .fills
        .iter()
        .find(|fill| fill.style.rgb == [0, 96, 200])
        .expect("the object color reaches the fill");
    assert_eq!(fill.lighting, LightingModel::Gooch);
}

#[cfg(feature = "gpu")]
#[test]
fn conceptual_faces_use_the_entity_palette_color() {
    let mut doc = doc();
    let mut solid = solid_from(crate::entities::acis::primitives::build_box(
        [0.0, 0.0, 0.0],
        10.0,
        10.0,
        10.0,
    ));
    solid.common.color = Color::Index(3);
    doc.add_entity(EntityType::Solid3D(Box::new(solid))).unwrap();

    let options = CompileOptions {
        visual_style: VisualStyleRequest::Standard(StandardVisualStyle::Conceptual),
        ..CompileOptions::default()
    };
    let image = match pollster::block_on(super::render_rgba(
        &doc,
        &View {
            target: Vector3::new(5.0, 5.0, 5.0),
            height: 20.0,
            ..View::default()
        },
        96,
        96,
        &options,
    )) {
        Err(super::RenderError::NoAdapter) => return,
        Err(error) => panic!("{error}"),
        Ok(image) => image,
    };

    let mut green_pixels = 0;
    let mut pure_green = 0;
    for pixel in image.pixels.as_chunks::<4>().0 {
        let (r, g, b) = (pixel[0], pixel[1], pixel[2]);
        if g <= 120 || g <= r {
            continue;
        }
        green_pixels += 1;
        assert!(
            r < 64 && b < 64,
            "conceptual face kept non-entity channels at rgb({r}, {g}, {b})"
        );
        if r < 8 && b < 8 {
            pure_green += 1;
        }
    }
    assert!(green_pixels > 100, "the green solid was not drawn");
    assert!(
        pure_green > 100,
        "the conceptual palette did not keep the entity's green"
    );
}

#[test]
fn shaded_styles_drop_linetype_patterns() {
    let mut doc = doc();
    add_dashed(&mut doc);
    doc.vports.get_mut("*Active").unwrap().render_mode = ViewportRenderMode::GouraudShaded;
    let mut line = Line::from_coords(0.0, 0.0, 0.0, 4.0, 0.0, 0.0);
    line.common.linetype = "DASHED".to_string();
    doc.add_entity(EntityType::Line(line)).unwrap();

    let scene = compile(&doc, &CompileOptions::default());
    assert_eq!(scene.visual_style.kind, StandardVisualStyle::GouraudShaded);
    assert_eq!(scene.strokes.len(), 1);
    assert!((scene.strokes[0].points[1].x - 4.0).abs() < 1e-6);
}

#[cfg(feature = "gpu")]
#[test]
fn offscreen_frame_draws_a_red_line() {
    let mut doc = doc();
    let mut line = Line::from_coords(0.0, 0.0, 0.0, 100.0, 0.0, 0.0);
    line.common.color = Color::RED;
    doc.add_entity(EntityType::Line(line)).unwrap();
    let view = View {
        target: Vector3::new(50.0, 0.0, 0.0),
        height: 100.0,
        ..View::default()
    };
    let image = pollster::block_on(super::render_rgba(
        &doc,
        &view,
        64,
        64,
        &CompileOptions::default(),
    ));
    let image = match image {
        Err(super::RenderError::NoAdapter) => return,
        Err(error) => panic!("{error}"),
        Ok(image) => image,
    };
    let mut red_pixels = 0u32;
    for pixel in image.pixels.as_chunks::<4>().0 {
        if pixel[0] > 80 && pixel[1] < 80 {
            red_pixels += 1;
        }
    }
    assert!(
        red_pixels >= 16,
        "expected a red stroke across the frame, found {red_pixels} red pixels"
    );
    assert_eq!(&image.pixels[0..3], &[33, 40, 48]);
}

#[cfg(feature = "gpu")]
#[test]
fn srgb_clear_colors_are_linearized_for_the_swapchain() {
    let srgb = [33.0 / 255.0, 40.0 / 255.0, 48.0 / 255.0, 1.0];
    let linear = super::gpu::clear_color(wgpu::TextureFormat::Rgba8UnormSrgb, srgb);
    assert!(linear[0] < srgb[0]);
    assert!(linear[1] < srgb[1]);
    assert!(linear[2] < srgb[2]);
    assert_eq!(
        super::gpu::clear_color(wgpu::TextureFormat::Rgba8Unorm, srgb),
        srgb
    );
}

#[cfg(feature = "gpu")]
#[test]
fn offscreen_frame_draws_a_zero_length_point() {
    let mut doc = doc();
    let mut point = Point::from_coords(0.0, 0.0, 0.0);
    point.common.color = Color::RED;
    doc.add_entity(EntityType::Point(point)).unwrap();
    let image = match pollster::block_on(super::render_rgba(
        &doc,
        &View {
            target: Vector3::ZERO,
            height: 20.0,
            ..View::default()
        },
        64,
        64,
        &CompileOptions::default(),
    )) {
        Err(super::RenderError::NoAdapter) => return,
        Err(error) => panic!("{error}"),
        Ok(image) => image,
    };
    let red_pixels = image
        .pixels
        .as_chunks::<4>().0.iter()
        .filter(|pixel| pixel[0] > 80 && pixel[1] < 80 && pixel[2] < 80)
        .count();
    assert!(red_pixels > 0, "zero-length point produced no red pixels");
}

#[cfg(feature = "gpu")]
fn red_rows(image: &super::RgbaImage) -> u32 {
    let x = image.width / 2;
    let mut rows = 0;
    for y in 0..image.height {
        let index = ((y * image.width + x) * 4) as usize;
        if image.pixels[index] > 180 && image.pixels[index + 1] < 80 {
            rows += 1;
        }
    }
    rows
}

#[cfg(feature = "gpu")]
#[test]
fn model_lineweight_keeps_its_pixel_width_when_zooming() {
    let mut doc = doc();
    doc.header.lineweight_display = true;
    let mut line = Line::from_coords(-50.0, 0.0, 0.0, 50.0, 0.0, 0.0);
    line.common.color = Color::RED;
    line.common.line_weight = LineWeight::Value(50);
    doc.add_entity(EntityType::Line(line)).unwrap();
    let config = super::RendererConfig {
        samples: 1,
        ..super::RendererConfig::default()
    };
    let render_at = |height: f64| {
        let view = View {
            target: Vector3::ZERO,
            height,
            ..View::default()
        };
        pollster::block_on(super::render_rgba_with(
            &doc,
            &view,
            80,
            40,
            &CompileOptions::default(),
            &config,
        ))
    };
    let near = match render_at(20.0) {
        Err(super::RenderError::NoAdapter) => return,
        Err(error) => panic!("{error}"),
        Ok(image) => image,
    };
    let far = render_at(200.0).expect("adapter already opened");
    let near_rows = red_rows(&near);
    let far_rows = red_rows(&far);
    assert_eq!(near_rows, far_rows, "zoom changed a cosmetic lineweight");
    assert!(
        (3..=5).contains(&near_rows),
        "0.50 mm at 8 px/mm should cover about 4 rows, found {near_rows}"
    );
}

#[test]
fn dashed_circle_stays_on_elliptic_arcs() {
    let mut doc = doc();
    add_dashed(&mut doc);
    let mut circle = Circle::from_coords(0.0, 0.0, 0.0, 5.0);
    circle.common.linetype = "DASHED".to_string();
    doc.add_entity(EntityType::Circle(circle)).unwrap();
    let scene = compile(&doc, &CompileOptions::default());
    let dashes: Vec<_> = scene.strokes.iter().filter(|stroke| !stroke.dot).collect();
    assert!(
        dashes.len() > 2,
        "expected several dashes, got {}",
        dashes.len()
    );
    for dash in dashes {
        match dash.curves.as_slice() {
            [Curve::Elliptic {
                center, u, sweep, ..
            }] => {
                assert!(center.length() < 1e-6);
                assert!((u.length() - 5.0).abs() < 1e-6);
                assert!(sweep.abs() < std::f64::consts::TAU - 0.2);
                assert!(sweep.abs() > 1e-3);
            }
            other => panic!("dashed circle fell back to chords: {other:?}"),
        }
    }
}

#[cfg(feature = "gpu")]
#[test]
fn circle_pixels_follow_the_curve() {
    let mut doc = doc();
    let mut circle = Circle::from_coords(0.0, 0.0, 0.0, 40.0);
    circle.common.color = Color::RED;
    doc.add_entity(EntityType::Circle(circle)).unwrap();
    let crown = 5.0_f64.to_radians();
    let on_curve = Vector3::new(40.0 * crown.cos(), 40.0 * crown.sin(), 0.0);
    let chord_angle = 10.0_f64.to_radians();
    let chord = (Vector3::new(40.0, 0.0, 0.0)
        + Vector3::new(40.0 * chord_angle.cos(), 40.0 * chord_angle.sin(), 0.0))
        * 0.5;
    let view = View {
        target: on_curve,
        height: 1.0,
        ..View::default()
    };
    let image = match pollster::block_on(super::render_rgba(
        &doc,
        &view,
        80,
        80,
        &CompileOptions::default(),
    )) {
        Err(super::RenderError::NoAdapter) => return,
        Err(error) => panic!("{error}"),
        Ok(image) => image,
    };
    let half = view.height * 0.5;
    let mut red = 0u32;
    let mut off_curve = 0u32;
    for y in 0..80usize {
        for x in 0..80usize {
            let pixel = &image.pixels[(y * 80 + x) * 4..];
            if pixel[0] <= 80 || pixel[1] >= 80 {
                continue;
            }
            red += 1;
            let ndc_x = (x as f64 + 0.5) / 80.0 * 2.0 - 1.0;
            let ndc_y = 1.0 - (y as f64 + 0.5) / 80.0 * 2.0;
            let wx = on_curve.x + ndc_x * half;
            let wy = on_curve.y + ndc_y * half;
            let pixels_off = ((wx * wx + wy * wy).sqrt() - 40.0).abs() * 80.0;
            if pixels_off > 2.5 {
                off_curve += 1;
            }
        }
    }
    assert!(red > 8, "the circle stroke did not cross the frame");
    assert_eq!(off_curve, 0, "{off_curve} red pixels left the true circle");
    let ndc_x = (chord.x - on_curve.x) / half;
    let ndc_y = (chord.y - on_curve.y) / half;
    let px = ((ndc_x + 1.0) * 0.5 * 80.0).round() as i32;
    let py = ((1.0 - ndc_y) * 0.5 * 80.0).round() as i32;
    if (0..80).contains(&px) && (0..80).contains(&py) {
        let pixel = &image.pixels[((py as usize) * 80 + px as usize) * 4..];
        assert!(
            pixel[0] < 80 || pixel[1] >= 80,
            "chord midpoint was painted, which is the polyline approximation"
        );
    }
}

#[cfg(feature = "gpu")]
#[test]
fn front_view_circle_follows_the_vertical_plane() {
    let mut doc = doc();
    let mut circle = Circle::from_coords(0.0, 0.0, 0.0, 40.0);
    circle.normal = -Vector3::UNIT_Y;
    circle.common.color = Color::RED;
    doc.add_entity(EntityType::Circle(circle)).unwrap();
    let angle = 5.0_f64.to_radians();
    let (axis_x, axis_y) = {
        let basis = crate::types::Matrix3::arbitrary_axis(-Vector3::UNIT_Y);
        (basis * Vector3::UNIT_X, basis * Vector3::UNIT_Y)
    };
    let on_curve = axis_x * (40.0 * angle.cos()) + axis_y * (40.0 * angle.sin());
    let view = View {
        target: on_curve,
        height: 1.0,
        direction: -Vector3::UNIT_Y,
        ..View::default()
    };
    let image = match pollster::block_on(super::render_rgba(
        &doc,
        &view,
        80,
        80,
        &CompileOptions::default(),
    )) {
        Err(super::RenderError::NoAdapter) => return,
        Err(error) => panic!("{error}"),
        Ok(image) => image,
    };
    let (right, up, _) = view.basis();
    let half = view.height * 0.5;
    let mut red = 0u32;
    let mut off_curve = 0u32;
    for y in 0..80usize {
        for x in 0..80usize {
            let pixel = &image.pixels[(y * 80 + x) * 4..];
            if pixel[0] <= 80 || pixel[1] >= 80 {
                continue;
            }
            red += 1;
            let ndc_x = (x as f64 + 0.5) / 80.0 * 2.0 - 1.0;
            let ndc_y = 1.0 - (y as f64 + 0.5) / 80.0 * 2.0;
            let world = on_curve + right * (ndc_x * half) + up * (ndc_y * half);
            let dx = world.dot(&axis_x);
            let dy = world.dot(&axis_y);
            let pixels_off = ((dx * dx + dy * dy).sqrt() - 40.0).abs() * 80.0;
            if pixels_off > 2.5 {
                off_curve += 1;
            }
        }
    }
    assert!(red > 8, "the front-view circle did not cross the frame");
    assert_eq!(
        off_curve, 0,
        "{off_curve} red pixels left the circle in the vertical plane"
    );
}

#[test]
fn wide_lwpolyline_becomes_a_fill() {
    let mut doc = doc();
    doc.header.fill_mode = true;
    let mut poly = LwPolyline::new();
    poly.constant_width = 2.0;
    poly.vertices = vec![
        LwVertex::new(Vector2::new(0.0, 0.0)),
        LwVertex::new(Vector2::new(10.0, 0.0)),
    ];
    doc.add_entity(EntityType::LwPolyline(poly)).unwrap();
    let scene = compile(&doc, &CompileOptions::default());
    assert!(scene.fallbacks.is_empty());
    assert_eq!(scene.fills.len(), 1);
    assert_eq!(scene.fills[0].triangles.len(), 6);
    let ys: Vec<f64> = scene.fills[0]
        .triangles
        .iter()
        .map(|point| point.y)
        .collect();
    assert!(ys.iter().any(|y| (*y - 1.0).abs() < 1e-6));
    assert!(ys.iter().any(|y| (*y + 1.0).abs() < 1e-6));
}

#[test]
fn circle_and_arc_sample_their_endpoints() {
    let mut doc = doc();
    doc.add_entity(EntityType::Circle(Circle::from_coords(0.0, 0.0, 0.0, 5.0)))
        .unwrap();
    doc.add_entity(EntityType::Arc(Arc::from_center_radius_angles(
        Vector3::new(20.0, 0.0, 0.0),
        5.0,
        0.0,
        FRAC_PI_2,
    )))
    .unwrap();
    let scene = compile(&doc, &CompileOptions::default());
    assert!(scene.fallbacks.is_empty());
    let circle = &scene.strokes[0];
    assert!(circle.points.len() > 8);
    let first = circle.points[0];
    let last = circle.points.last().unwrap();
    assert!((first.x - 5.0).abs() < 1e-6 && first.y.abs() < 1e-6);
    assert!((last.x - first.x).abs() < 1e-6 && (last.y - first.y).abs() < 1e-6);
    match &circle.curves[..] {
        [Curve::Elliptic { u, v, sweep, .. }] => {
            assert!((u.length() - 5.0).abs() < 1e-6);
            assert!((v.length() - 5.0).abs() < 1e-6);
            assert!((sweep.abs() - std::f64::consts::TAU).abs() < 1e-6);
        }
        other => panic!("circle is one elliptic arc, got {other:?}"),
    }
    let arc = &scene.strokes[1];
    let start = arc.points[0];
    let end = arc.points.last().unwrap();
    assert!((start.x - 25.0).abs() < 1e-5 && start.y.abs() < 1e-5);
    assert!((end.x - 20.0).abs() < 1e-5 && (end.y - 5.0).abs() < 1e-5);
    match &arc.curves[..] {
        [Curve::Elliptic { sweep, .. }] => {
            assert!((sweep.abs() - FRAC_PI_2).abs() < 1e-6);
        }
        other => panic!("arc is one elliptic arc, got {other:?}"),
    }
}

#[test]
fn point_plus_and_solid_fill() {
    let mut doc = doc();
    doc.header.point_display_mode = 2;
    doc.header.point_display_size = 4.0;
    doc.header.fill_mode = true;
    doc.add_entity(EntityType::Point(Point::from_coords(0.0, 0.0, 0.0)))
        .unwrap();
    doc.add_entity(EntityType::Solid(Box::new(Solid::triangle(
        Vector3::new(0.0, 0.0, 0.0),
        Vector3::new(10.0, 0.0, 0.0),
        Vector3::new(0.0, 10.0, 0.0),
    ))))
    .unwrap();
    let mut face = Face3D::triangle(
        Vector3::new(0.0, 0.0, 1.0),
        Vector3::new(1.0, 0.0, 1.0),
        Vector3::new(0.0, 1.0, 1.0),
    );
    face.invisible_edges = InvisibleEdgeFlags::FIRST;
    doc.add_entity(EntityType::Face3D(Box::new(face))).unwrap();

    let scene = compile(&doc, &CompileOptions::default());
    assert!(scene.fallbacks.is_empty());
    assert_eq!(
        scene
            .strokes
            .iter()
            .filter(|stroke| stroke.points.len() == 2)
            .count(),
        2 + 2
    );
    assert_eq!(scene.fills.len(), 1);
    assert_eq!(scene.fills[0].triangles.len(), 3);
}

#[test]
fn polyline_spline_and_solid_hatch() {
    let mut doc = doc();
    let mut heavy = Polyline2D::new();
    heavy.vertices = vec![
        Vertex2D::new(Vector3::new(0.0, 0.0, 0.0)),
        Vertex2D::new(Vector3::new(5.0, 0.0, 0.0)),
    ];
    doc.add_entity(EntityType::Polyline2D(Box::new(heavy))).unwrap();
    doc.add_entity(EntityType::Polyline(Polyline::from_points(vec![
        Vector3::new(0.0, 1.0, 0.0),
        Vector3::new(4.0, 1.0, 2.0),
    ])))
    .unwrap();
    let mut poly3 = Polyline3D::new();
    poly3.add_vertex(Vector3::new(0.0, 2.0, 0.0));
    poly3.add_vertex(Vector3::new(3.0, 2.0, 1.0));
    doc.add_entity(EntityType::Polyline3D(Box::new(poly3))).unwrap();
    doc.add_entity(EntityType::Spline(Box::new(Spline::from_control_points(
        3,
        vec![
            Vector3::new(0.0, 3.0, 0.0),
            Vector3::new(1.0, 4.0, 0.0),
            Vector3::new(2.0, 3.0, 0.0),
            Vector3::new(3.0, 4.0, 0.0),
        ],
    ))))
    .unwrap();

    let mut hatch = Hatch::solid();
    let mut path = BoundaryPath::new();
    path.add_edge(BoundaryEdge::Polyline(PolylineEdge::new(
        vec![
            Vector2::new(0.0, 0.0),
            Vector2::new(10.0, 0.0),
            Vector2::new(0.0, 10.0),
        ],
        true,
    )));
    hatch.paths.push(path);
    doc.add_entity(EntityType::Hatch(Box::new(hatch))).unwrap();

    let scene = compile(&doc, &CompileOptions::default());
    assert!(scene.fallbacks.is_empty(), "{:?}", scene.fallback_kinds());
    assert!(scene.strokes.len() >= 4);
    assert_eq!(scene.fills.len(), 1);
    assert_eq!(scene.fills[0].triangles.len(), 3);
    let spline = scene
        .strokes
        .iter()
        .find(|stroke| matches!(stroke.curves.first(), Some(Curve::Cubic { .. })))
        .expect("spline stroke");
    assert!(
        spline
            .curves
            .iter()
            .all(|curve| matches!(curve, Curve::Cubic { .. })),
        "a cubic spline is cubic Bézier spans"
    );
}

fn ring(points: &[(f64, f64)]) -> BoundaryPath {
    let mut path = BoundaryPath::new();
    path.add_edge(BoundaryEdge::Polyline(PolylineEdge::new(
        points.iter().map(|(x, y)| Vector2::new(*x, *y)).collect(),
        true,
    )));
    path
}

fn covered(fill: &super::Fill, x: f64, y: f64) -> bool {
    fill.triangles.as_chunks::<3>().0.iter().any(|triangle| {
        let a = triangle[0];
        let b = triangle[1];
        let c = triangle[2];
        let ab = (b.x - a.x) * (y - a.y) - (b.y - a.y) * (x - a.x);
        let bc = (c.x - b.x) * (y - b.y) - (c.y - b.y) * (x - b.x);
        let ca = (a.x - c.x) * (y - c.y) - (a.y - c.y) * (x - c.x);
        (ab >= -1e-6 && bc >= -1e-6 && ca >= -1e-6) || (ab <= 1e-6 && bc <= 1e-6 && ca <= 1e-6)
    })
}

#[test]
fn solid_hatch_leaves_a_hole_and_keeps_an_island() {
    let mut doc = doc();
    let mut hatch = Hatch::solid();
    hatch.style = crate::entities::HatchStyleType::Normal;
    hatch.paths = vec![
        ring(&[(0.0, 0.0), (30.0, 0.0), (30.0, 30.0), (0.0, 30.0)]),
        ring(&[(5.0, 5.0), (25.0, 5.0), (25.0, 25.0), (5.0, 25.0)]),
        ring(&[(10.0, 10.0), (15.0, 10.0), (15.0, 15.0), (10.0, 15.0)]),
    ];
    doc.add_entity(EntityType::Hatch(Box::new(hatch))).unwrap();
    let scene = compile(&doc, &CompileOptions::default());
    assert!(scene.fallbacks.is_empty(), "{:?}", scene.fallback_kinds());
    let fill = &scene.fills[0];
    assert!(covered(fill, 1.0, 1.0));
    assert!(!covered(fill, 7.0, 7.0));
    assert!(covered(fill, 12.0, 12.0));
}

#[test]
fn linear_gradient_runs_from_red_to_blue() {
    let mut doc = doc();
    let mut hatch = Hatch::solid();
    hatch.gradient_color.enabled = true;
    hatch.gradient_color.name = "LINEAR".to_string();
    hatch.gradient_color.angle = 0.0;
    hatch.gradient_color.add_color(0.0, Color::RED);
    hatch
        .gradient_color
        .add_color(1.0, Color::from_rgb(0, 0, 255));
    hatch.paths = vec![ring(&[(0.0, 0.0), (10.0, 0.0), (10.0, 10.0), (0.0, 10.0)])];
    doc.add_entity(EntityType::Hatch(Box::new(hatch))).unwrap();
    let scene = compile(&doc, &CompileOptions::default());
    let fill = &scene.fills[0];
    assert_eq!(fill.vertex_rgb.len(), fill.triangles.len());
    let left = fill
        .triangles
        .iter()
        .zip(&fill.vertex_rgb)
        .find(|(point, _)| point.x < 1.0)
        .unwrap()
        .1;
    let right = fill
        .triangles
        .iter()
        .zip(&fill.vertex_rgb)
        .find(|(point, _)| point.x > 9.0)
        .unwrap()
        .1;
    assert!(left[0] > left[2]);
    assert!(right[2] > right[0]);
}

#[test]
fn open_chains_in_one_hatch_path_are_closed_each_on_itself() {
    // Two squares written as one "not closed" path, three sides each.
    let mut path = BoundaryPath::with_flags(crate::entities::BoundaryPathFlags::NOT_CLOSED);
    for x in [0.0, 30.0] {
        let corners = [(x, 0.0), (x + 10.0, 0.0), (x + 10.0, 10.0), (x, 10.0)];
        for side in corners.windows(2) {
            path.add_edge(BoundaryEdge::Line(crate::entities::LineEdge {
                start: Vector2::new(side[0].0, side[0].1),
                end: Vector2::new(side[1].0, side[1].1),
            }));
        }
    }
    let mut hatch = Hatch::solid();
    hatch.paths.push(path);
    let mut doc = doc();
    doc.add_entity(EntityType::Hatch(Box::new(hatch))).unwrap();

    let scene = compile(&doc, &CompileOptions::default());
    let area: f64 = scene
        .fills
        .iter()
        .flat_map(|fill| fill.triangles.as_chunks::<3>().0.iter())
        .map(|t| ((t[1].x - t[0].x) * (t[2].y - t[0].y) - (t[2].x - t[0].x) * (t[1].y - t[0].y)).abs() / 2.0)
        .sum();
    assert!((area - 200.0).abs() < 1e-6, "filled {area}, the two squares are 200");
}

#[test]
fn a_hatch_loop_flagged_not_closed_with_unordered_edges_is_one_loop() {
    // Closed, then missing its last bit at one corner.
    for corner in [10.0, 9.9] {
        unordered_square_is_hatched(corner);
    }
}

fn unordered_square_is_hatched(corner: f64) {
    // A square whose sides are stored out of order and in either direction,
    // as some files write their "not closed" paths.
    let mut path = BoundaryPath::with_flags(crate::entities::BoundaryPathFlags::NOT_CLOSED);
    for (a, b) in [
        ((0.0, 10.0), (10.0, 10.0)),
        ((0.0, 0.0), (10.0, 0.0)),
        ((10.0, corner), (10.0, 0.0)),
        ((0.0, 10.0), (0.0, 0.0)),
    ] {
        path.add_edge(BoundaryEdge::Line(crate::entities::LineEdge {
            start: Vector2::new(a.0, a.1),
            end: Vector2::new(b.0, b.1),
        }));
    }
    // Horizontal pattern lines, one every unit.
    let mut pattern = crate::entities::HatchPattern::new("LINES");
    pattern.lines.push(crate::entities::HatchPatternLine {
        angle: 0.0,
        base_point: Vector2::new(0.0, 0.5),
        offset: Vector2::new(0.0, 1.0),
        dash_lengths: Vec::new(),
    });
    let mut hatch = Hatch::with_pattern(pattern);
    hatch.paths.push(path);
    let mut doc = doc();
    doc.add_entity(EntityType::Hatch(Box::new(hatch))).unwrap();

    let scene = compile(&doc, &CompileOptions::default());
    let drawn: f64 = scene
        .strokes
        .iter()
        .flat_map(|stroke| stroke.points.windows(2))
        .map(|pair| (pair[1] - pair[0]).length())
        .sum();
    assert!((drawn - 100.0).abs() < 1e-6, "{drawn} drawn, ten lines of 10 are 100 (corner {corner})");
}

#[test]
fn sortents_draws_the_lower_handle_first() {
    let mut doc = doc();
    let mut first = Line::from_coords(0.0, 0.0, 0.0, 1.0, 0.0, 0.0);
    first.common.color = Color::RED;
    let mut second = Line::from_coords(0.0, 2.0, 0.0, 1.0, 2.0, 0.0);
    second.common.color = Color::from_rgb(0, 0, 255);
    let first_handle = doc.add_entity(EntityType::Line(first)).unwrap();
    let second_handle = doc.add_entity(EntityType::Line(second)).unwrap();
    let block = doc.block_records.get("*Model_Space").unwrap().handle;
    let mut table = SortEntitiesTable::for_block(block);
    table.handle = doc.allocate_handle();
    table.add_entry(second_handle, Handle::new(1));
    table.add_entry(first_handle, Handle::new(20));
    doc.objects
        .insert(table.handle, ObjectType::SortEntitiesTable(table));

    let scene = compile(&doc, &CompileOptions::default());
    assert_eq!(scene.strokes[0].source.handle, second_handle);
    assert_eq!(scene.strokes[1].source.handle, first_handle);
}

#[test]
fn shp_text_draws_the_letter_strokes() {
    let dir = std::env::temp_dir().join("acadrust-render-font");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("mini.shp"),
        "*0,4,TEST\n6,2,0,0\n*65,12,A\n1,8,(4,6),8,(4,-6),2,8,(2,0),0\n",
    )
    .unwrap();
    let mut doc = doc();
    doc.text_styles.get_mut("Standard").unwrap().font_file = "mini".to_string();
    let mut text = Text::with_value("A", Vector3::ZERO).with_height(6.0);
    text.style = "Standard".to_string();
    doc.add_entity(EntityType::Text(Box::new(text))).unwrap();
    let mut options = CompileOptions::default();
    options.font_dirs.push(dir);
    let scene = compile(&doc, &options);
    assert!(scene.fallbacks.is_empty());
    assert!(scene.skipped.is_empty(), "{:?}", scene.skipped);
    assert!(scene
        .strokes
        .iter()
        .flat_map(|stroke| &stroke.points)
        .any(|point| (point.y - 6.0).abs() < 1e-4));
}

#[test]
fn shp_text_accepts_an_in_memory_font_file() {
    let mut doc = doc();
    doc.text_styles.get_mut("Standard").unwrap().font_file = "mini.shp".to_string();
    let text = Text::with_value("A", Vector3::ZERO).with_height(6.0);
    doc.add_entity(EntityType::Text(Box::new(text))).unwrap();
    let mut options = CompileOptions::default();
    options.font_files.push((
        "mini.shp".to_string(),
        b"*0,4,TEST\n6,2,0,0\n*65,12,A\n1,8,(4,6),8,(4,-6),2,8,(2,0),0\n"
            .to_vec()
            .into(),
    ));
    let scene = compile(&doc, &options);
    assert!(scene.fallbacks.is_empty());
    assert!(scene.skipped.is_empty(), "{:?}", scene.skipped);
    assert!(scene
        .strokes
        .iter()
        .flat_map(|stroke| &stroke.points)
        .any(|point| (point.y - 6.0).abs() < 1e-4));
}

#[test]
fn text_style_defaults_are_applied_to_strokes() {
    let dir = std::env::temp_dir().join("acadrust-render-text-style-font");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("mini.shp"),
        "*0,4,TEST\n6,2,0,0\n*65,20,A\n1,8,(8,0),8,(0,6),0\n",
    )
    .unwrap();

    let mut doc = doc();
    let mut narrow = TextStyle::new("Narrow");
    narrow.font_file = "mini".to_string();
    narrow.width_factor = 0.5;
    doc.text_styles.add(narrow).unwrap();
    let mut mirrored = TextStyle::new("Mirrored");
    mirrored.font_file = "mini".to_string();
    mirrored.flags.backward = true;
    doc.text_styles.add(mirrored).unwrap();
    let mut slanted = TextStyle::new("Slanted");
    slanted.font_file = "mini".to_string();
    slanted.oblique_angle = FRAC_PI_2 / 2.0;
    doc.text_styles.add(slanted).unwrap();

    let mut narrow_text = Text::with_value("A", Vector3::ZERO).with_height(6.0);
    narrow_text.style = "Narrow".to_string();
    let narrow_handle = doc.add_entity(EntityType::Text(Box::new(narrow_text))).unwrap();
    let mut mirrored_text = Text::with_value("A", Vector3::new(20.0, 0.0, 0.0)).with_height(6.0);
    mirrored_text.style = "Mirrored".to_string();
    let mirrored_handle = doc.add_entity(EntityType::Text(Box::new(mirrored_text))).unwrap();
    let mut slanted_text = Text::with_value("A", Vector3::new(40.0, 0.0, 0.0)).with_height(6.0);
    slanted_text.style = "Slanted".to_string();
    let slanted_handle = doc.add_entity(EntityType::Text(Box::new(slanted_text))).unwrap();

    let mut options = CompileOptions::default();
    options.font_dirs.push(dir.clone());
    let scene = compile(&doc, &options);
    assert!(scene.skipped.is_empty(), "{:?}", scene.skipped);

    let bounds = |handle: Handle| {
        scene
            .strokes
            .iter()
            .filter(|stroke| stroke.source.handle == handle)
            .flat_map(|stroke| &stroke.points)
            .fold(None, |bounds: Option<(f64, f64, f64, f64)>, point| {
                Some(match bounds {
                    Some((min_x, max_x, min_y, max_y)) => (
                        min_x.min(point.x),
                        max_x.max(point.x),
                        min_y.min(point.y),
                        max_y.max(point.y),
                    ),
                    None => (point.x, point.x, point.y, point.y),
                })
            })
            .expect("text strokes")
    };
    let narrow_bounds = bounds(narrow_handle);
    assert!((narrow_bounds.1 - 4.0).abs() < 1e-6);
    let mirrored_bounds = bounds(mirrored_handle);
    assert!((mirrored_bounds.0 - 12.0).abs() < 1e-6);
    let slanted_bounds = bounds(slanted_handle);
    assert!((slanted_bounds.1 - 54.0).abs() < 1e-6);

    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn formatted_mtext_uses_font_advances_between_color_runs() {
    let dir = std::env::temp_dir().join("acadrust-render-mtext-font");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("mini.shp"),
        "*0,4,TEST\n6,2,0,0\n*65,20,A\n1,8,(8,0),8,(0,6),0\n",
    )
    .unwrap();

    let mut doc = doc();
    doc.text_styles.get_mut("Standard").unwrap().font_file = "mini".to_string();
    let mtext = MText::with_value(r"A{\C1;A}A", Vector3::ZERO).with_height(6.0);
    doc.add_entity(EntityType::MText(Box::new(mtext))).unwrap();
    let mut options = CompileOptions::default();
    options.font_dirs.push(dir.clone());
    let scene = compile(&doc, &options);
    let mut starts: Vec<f64> = scene
        .strokes
        .iter()
        .map(|stroke| {
            stroke
                .points
                .iter()
                .map(|point| point.x)
                .fold(f64::INFINITY, f64::min)
        })
        .collect();
    starts.sort_by(f64::total_cmp);
    assert_eq!(starts.len(), 3);
    assert!((starts[0] - 0.0).abs() < 1e-6, "starts={starts:?}");
    assert!((starts[1] - 8.0).abs() < 1e-6, "starts={starts:?}");
    assert!((starts[2] - 16.0).abs() < 1e-6, "starts={starts:?}");

    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn standalone_attdef_draws_the_tag_instead_of_default_value() {
    let dir = std::env::temp_dir().join("acadrust-render-attdef-font");
    std::fs::create_dir_all(&dir).unwrap();
    // A and T each produce one stroke; G produces two. The fixture's tag
    // (TAG) therefore produces four strokes, while its default value
    // (ATTDEF) would produce only three because D, E and F are absent.
    std::fs::write(
        dir.join("mini.shp"),
        "*0,4,TEST\n6,2,0,0\n*65,8,A\n1,8,(0,6),0\n*84,8,T\n1,8,(0,6),0\n*71,17,G\n1,8,(0,6),2,8,(1,0),1,8,(4,0),0\n",
    )
    .unwrap();
    let mut doc = doc();
    doc.text_styles.get_mut("Standard").unwrap().font_file = "mini".to_string();
    doc.add_entity(EntityType::AttributeDefinition(
        Box::new(AttributeDefinition::constant("TAG", "ATTDEF")),
    ))
    .unwrap();
    let mut options = CompileOptions::default();
    options.font_dirs.push(dir.clone());
    let scene = compile(&doc, &options);
    assert!(scene.fallbacks.is_empty());
    assert!(scene.skipped.is_empty(), "{:?}", scene.skipped);
    assert_eq!(scene.strokes.len(), 4);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn missing_text_font_uses_the_builtin_stroke_font() {
    let mut doc = doc();
    doc.add_entity(EntityType::Text(
        Box::new(Text::with_value("Se", Vector3::ZERO).with_height(72.0)),
    ))
    .unwrap();
    let scene = compile(&doc, &CompileOptions::default());
    assert!(
        scene
            .skipped
            .iter()
            .all(|entry| !entry.reason.contains("font")),
        "{:?}",
        scene.skipped
    );
    let max_y = scene
        .strokes
        .iter()
        .flat_map(|stroke| &stroke.points)
        .map(|point| point.y)
        .fold(0.0, f64::max);
    assert!(max_y > 60.0, "cap height was {max_y}");
    assert!(scene.strokes.len() >= 2, "{}", scene.strokes.len());
}

#[test]
fn missing_shape_file_is_reported_and_not_replaced() {
    let mut doc = doc();
    let style = doc.text_styles.get_mut("Standard").unwrap();
    style.font_file = "ltypeshp.shx".to_string();
    style.is_shape_file = true;
    doc.add_entity(EntityType::Text(Box::new(Text::with_value("BOX", Vector3::ZERO))))
        .unwrap();
    let scene = compile(&doc, &CompileOptions::default());
    assert!(scene.strokes.is_empty());
    assert!(scene
        .skipped
        .iter()
        .any(|entry| entry.reason.contains("font")));
}

/// Height of the labels the `%%` control-code tests draw.
const CODE_TEXT_HEIGHT: f64 = 10.0;

/// Point lists of every stroke `entity` draws, alone in a document whose
/// Standard style falls back to the built-in stroke font.
fn label_strokes(entity: EntityType) -> Vec<Vec<Vector3>> {
    let mut doc = doc();
    doc.add_entity(entity).unwrap();
    let scene = compile(&doc, &CompileOptions::default());
    scene
        .strokes
        .iter()
        .map(|stroke| stroke.points.clone())
        .collect()
}

fn text_strokes(value: &str) -> Vec<Vec<Vector3>> {
    label_strokes(EntityType::Text(
        Box::new(Text::with_value(value, Vector3::ZERO).with_height(CODE_TEXT_HEIGHT)),
    ))
}

fn same_stroke(a: &[Vector3], b: &[Vector3]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(p, q)| (*p - *q).length() < 1e-9)
}

fn assert_same_strokes(value: &str, drawn: &[Vec<Vector3>], expected: &[Vec<Vector3>]) {
    assert!(
        drawn.len() == expected.len() && drawn.iter().zip(expected).all(|(a, b)| same_stroke(a, b)),
        "{value:?} drew {} strokes, not the {} expected or not where expected",
        drawn.len(),
        expected.len()
    );
}

/// Stroke-font advance of `text` at [`CODE_TEXT_HEIGHT`], in drawing units.
fn stroke_advance(text: &str) -> f64 {
    let font = super::stroke_font::font();
    let unit = CODE_TEXT_HEIGHT / font.above();
    text.chars()
        .map(|ch| font.glyph_for_char(ch).1 * unit)
        .sum()
}

/// An underline sits 0.2 text heights below the baseline.
const UNDERLINE_BAND: (f64, f64) = (-0.2 - 1e-9, -0.2 + 1e-9);
/// An overline sits 0.2 text heights above the cap height.
const OVERLINE_BAND: (f64, f64) = (1.2 - 1e-9, 1.2 + 1e-9);

/// Asserts the TEXT `value` draws exactly the glyphs of `plain` plus one
/// horizontal line spanning the advance of `span`, which starts after
/// `before`, at a height inside `band` (fractions of the text height).
fn assert_decorated(value: &str, plain: &str, before: &str, span: &str, band: (f64, f64)) {
    let mut rest = text_strokes(value);
    for stroke in text_strokes(plain) {
        let index = rest
            .iter()
            .position(|drawn| same_stroke(drawn, &stroke))
            .unwrap_or_else(|| panic!("{value:?} does not draw the glyphs of {plain:?}"));
        rest.remove(index);
    }
    assert_eq!(
        rest.len(),
        1,
        "{value:?} drew {} strokes besides its glyphs",
        rest.len()
    );
    let start = stroke_advance(before);
    assert_line(value, &rest[0], start, start + stroke_advance(span), band);
}

/// Asserts `line` is horizontal, runs from `start` to `end` and sits at a
/// height inside `band` (fractions of the text height).
fn assert_line(value: &str, line: &[Vector3], start: f64, end: f64, band: (f64, f64)) {
    let y = line[0].y;
    assert!(
        line.iter().all(|point| (point.y - y).abs() < 1e-9),
        "{value:?}: the decoration is not horizontal: {line:?}"
    );
    assert!(
        y > band.0 * CODE_TEXT_HEIGHT && y < band.1 * CODE_TEXT_HEIGHT,
        "{value:?}: the decoration sits at y={y}"
    );
    let min_x = line
        .iter()
        .map(|point| point.x)
        .fold(f64::INFINITY, f64::min);
    let max_x = line
        .iter()
        .map(|point| point.x)
        .fold(f64::NEG_INFINITY, f64::max);
    assert!(
        (min_x - start).abs() < 1e-6 && (max_x - end).abs() < 1e-6,
        "{value:?}: the decoration runs {min_x}..{max_x}, not {start}..{end}"
    );
}

#[test]
fn text_percent_codes_draw_their_symbols() {
    for (coded, decoded) in [
        ("%%c25", "Ø25"),
        ("45%%d", "45°"),
        ("10%%p0.1", "10±0.1"),
        ("%%176", "°"),
    ] {
        assert_same_strokes(coded, &text_strokes(coded), &text_strokes(decoded));
    }
}

#[test]
fn text_triple_percent_draws_one_percent_sign() {
    assert_same_strokes("50%%%", &text_strokes("50%%%"), &text_strokes("50%"));
}

#[test]
fn text_double_percent_pair_still_draws_one_percent_sign() {
    assert_same_strokes("50%%%%", &text_strokes("50%%%%"), &text_strokes("50%"));
}

#[test]
fn text_without_codes_reaches_the_glyphs_unchanged() {
    // A lone `%` and a backslash are literal in a TEXT: only `%%` codes apply.
    let value = r"50% C:\Plans";
    let expected = super::text_draw::place_label(
        &super::stroke_font::font(),
        &super::text_draw::GlyphLabel {
            text: value,
            shape_number: None,
            insertion: Vector3::ZERO,
            alignment: Vector3::ZERO,
            use_alignment: false,
            height: CODE_TEXT_HEIGHT,
            rotation: 0.0,
            width_factor: 1.0,
            oblique: 0.0,
            horizontal: 0,
            vertical: 0,
            normal: Vector3::UNIT_Z,
            backward: false,
            upside_down: false,
            lines: &[],
        },
        false,
    );
    assert_same_strokes(value, &text_strokes(value), &expected);
}

#[test]
fn text_underline_code_draws_a_line_under_the_span() {
    assert_decorated("%%uAB%%u", "AB", "", "AB", UNDERLINE_BAND);
}

#[test]
fn text_overline_code_draws_a_line_over_the_span() {
    assert_decorated("%%oAB%%o", "AB", "", "AB", OVERLINE_BAND);
}

#[test]
fn text_underline_left_open_runs_to_the_end() {
    assert_decorated("%%uAB", "AB", "", "AB", UNDERLINE_BAND);
}

#[test]
fn text_underline_covers_only_the_toggled_span() {
    assert_decorated("A%%uB%%uC", "ABC", "A", "B", UNDERLINE_BAND);
}

fn attrib_strokes(value: &str) -> Vec<Vec<Vector3>> {
    let mut doc = doc();
    let mut record = BlockRecord::new("TAGGED");
    record.set_handle(doc.allocate_handle());
    doc.block_records.add(record).unwrap();
    let mut attribute = crate::entities::AttributeEntity::new("TAG".to_string(), value.to_string());
    attribute.height = CODE_TEXT_HEIGHT;
    let mut insert = Insert::new("TAGGED", Vector3::ZERO);
    insert.attributes.push(attribute);
    doc.add_entity(EntityType::Insert(Box::new(insert))).unwrap();
    let scene = compile(&doc, &CompileOptions::default());
    scene
        .strokes
        .iter()
        .map(|stroke| stroke.points.clone())
        .collect()
}

#[test]
fn attribute_value_decodes_percent_codes() {
    let expected = attrib_strokes("Ø25");
    assert!(!expected.is_empty(), "the attribute draws");
    assert_same_strokes("%%c25", &attrib_strokes("%%c25"), &expected);
}

/// The scene of one insert on the green layer "Notes" (itself `color`) that holds `attribute`.
fn attribute_on_green(attribute: crate::entities::AttributeEntity, color: Color) -> super::Scene {
    let mut doc = doc();
    add_layer(&mut doc, "Notes", Color::GREEN);
    let mut record = BlockRecord::new("TAGGED");
    record.set_handle(doc.allocate_handle());
    doc.block_records.add(record).unwrap();
    let mut insert = Insert::new("TAGGED", Vector3::ZERO);
    insert.common.layer = "Notes".to_string();
    insert.common.color = color;
    insert.attributes.push(attribute);
    doc.add_entity(EntityType::Insert(Box::new(insert))).unwrap();
    compile(&doc, &CompileOptions::default())
}

#[test]
fn a_byblock_or_layer_zero_attribute_takes_the_look_of_its_insert() {
    // ByBlock takes the insert's colour; ByLayer on layer 0, the colour of the insert's layer.
    for (color, insert, rgb) in [
        (Color::ByBlock, Color::ByLayer, [0, 255, 0]),
        (Color::ByBlock, Color::RED, [255, 0, 0]),
        (Color::ByLayer, Color::RED, [0, 255, 0]),
    ] {
        let mut attribute = crate::entities::AttributeEntity::new("TAG".to_string(), "AB".to_string());
        attribute.height = CODE_TEXT_HEIGHT;
        attribute.common.color = color;
        let scene = attribute_on_green(attribute, insert);
        assert!(!scene.strokes.is_empty(), "the attribute draws");
        for stroke in &scene.strokes {
            assert_eq!(stroke.style.rgb, rgb, "{color:?}, insert colour {insert:?}");
            assert_eq!(stroke.style.layer, "Notes");
        }
    }
}

#[test]
fn truetype_text_run_carries_the_decoded_string() {
    let mut doc = doc();
    let options = ttf_standard(&mut doc, super::LinetypeMode::Cut);
    doc.add_entity(EntityType::Text(
        Box::new(Text::with_value("%%c25", Vector3::ZERO).with_height(CODE_TEXT_HEIGHT)),
    ))
    .unwrap();
    let scene = compile(&doc, &options);
    assert_eq!(scene.glyphs.len(), 1);
    assert_eq!(scene.glyphs[0].text, "Ø25");
}

#[cfg(feature = "render")]
#[test]
fn truetype_text_underline_is_a_stroke_under_the_span() {
    // The glyphs stay a TrueType run; the underline is a scene stroke beside
    // it, measured with the font's advances as the atlas places the glyphs:
    // the em of a run is its height over the font's cap ratio.
    let value = "%%uAB%%u";
    let mut doc = doc();
    let options = ttf_standard(&mut doc, super::LinetypeMode::Cut);
    doc.add_entity(EntityType::Text(
        Box::new(Text::with_value(value, Vector3::ZERO).with_height(CODE_TEXT_HEIGHT)),
    ))
    .unwrap();
    let scene = compile(&doc, &options);
    assert_eq!(
        scene.strokes.len(),
        1,
        "{value:?} drew {} strokes besides its glyph run",
        scene.strokes.len()
    );
    let font = fontdue::Font::from_bytes(
        &include_bytes!("../../tests/data/acadrust-test.ttf")[..],
        fontdue::FontSettings::default(),
    )
    .unwrap();
    let em = CODE_TEXT_HEIGHT / super::ttf_metrics::cap_ratio(&font);
    let end: f64 = "AB"
        .chars()
        .map(|ch| font.metrics(ch, 1.0).advance_width as f64 * em)
        .sum();
    assert_line(value, &scene.strokes[0].points, 0.0, end, UNDERLINE_BAND);
    assert_eq!(scene.glyphs.len(), 1);
    assert_eq!(scene.glyphs[0].text, "AB");
}

#[test]
fn aligned_dimension_explodes_into_strokes() {
    let mut doc = doc();
    let dimension =
        crate::entities::DimensionAligned::new(Vector3::ZERO, Vector3::new(20.0, 0.0, 0.0));
    doc.add_entity(EntityType::Dimension(Box::new(
        crate::entities::Dimension::Aligned(dimension),
    )))
    .unwrap();
    let scene = compile(&doc, &CompileOptions::default());
    assert!(!scene.fallback_kinds().contains(&"Dimension"));
    assert!(!scene.strokes.is_empty());
}

#[test]
fn dimension_draws_its_cached_autocad_block() {
    let mut doc = doc();
    let mut record = BlockRecord::new("*D1");
    let block_handle = doc.allocate_handle();
    record.set_handle(block_handle);
    doc.block_records.add(record).unwrap();

    let mut line = Line::from_coords(100.0, 100.0, 0.0, 110.0, 100.0, 0.0);
    line.common.owner_handle = block_handle;
    doc.add_entity(EntityType::Line(line)).unwrap();
    let mut text = MText::with_value("7", Vector3::new(100.0, 110.0, 0.0));
    text.height = 7.0;
    text.common.owner_handle = block_handle;
    doc.add_entity(EntityType::MText(Box::new(text))).unwrap();

    let mut dimension =
        crate::entities::DimensionLinear::horizontal(Vector3::ZERO, Vector3::new(20.0, 0.0, 0.0));
    dimension.definition_point = Vector3::new(0.0, 5.0, 0.0);
    dimension.base.block_name = "*D1".to_string();
    doc.add_entity(EntityType::Dimension(Box::new(
        crate::entities::Dimension::Linear(dimension),
    )))
    .unwrap();

    let scene = compile(&doc, &CompileOptions::default());
    assert!(!scene.fallback_kinds().contains(&"Dimension"));
    assert!(scene
        .strokes
        .iter()
        .flat_map(|stroke| &stroke.points)
        .any(|point| { (100.0..=110.0).contains(&point.x) && (point.y - 100.0).abs() < 1e-9 }));
    assert!(scene
        .strokes
        .iter()
        .flat_map(|stroke| &stroke.points)
        .any(|point| { point.x >= 99.0 && point.y >= 108.0 && point.y <= 117.0 }));
}

#[test]
fn dimension_block_is_placed_at_its_insertion_point() {
    let mut doc = doc();
    let mut record = BlockRecord::new("*D2");
    let block_handle = doc.allocate_handle();
    record.set_handle(block_handle);
    doc.block_records.add(record).unwrap();
    let mut line = Line::from_coords(0.0, 0.0, 0.0, 10.0, 0.0, 0.0);
    line.common.owner_handle = block_handle;
    doc.add_entity(EntityType::Line(line)).unwrap();

    let mut dimension =
        crate::entities::DimensionLinear::horizontal(Vector3::ZERO, Vector3::new(10.0, 0.0, 0.0));
    dimension.base.block_name = "*D2".to_string();
    dimension.base.insertion_point = Vector3::new(40.0, 7.0, 0.0);
    doc.add_entity(EntityType::Dimension(Box::new(
        crate::entities::Dimension::Linear(dimension),
    )))
    .unwrap();

    let scene = compile(&doc, &CompileOptions::default());
    let points: Vec<_> = scene.strokes.iter().flat_map(|stroke| &stroke.points).collect();
    assert!(points.iter().any(|p| (p.x - 40.0).abs() < 1e-9 && (p.y - 7.0).abs() < 1e-9));
    assert!(points.iter().any(|p| (p.x - 50.0).abs() < 1e-9 && (p.y - 7.0).abs() < 1e-9));
    assert!(!points.iter().any(|p| p.x.abs() < 1e-9 && p.y.abs() < 1e-9));
}

#[test]
fn complex_linetype_places_text_on_the_gap() {
    let dir = std::env::temp_dir().join("acadrust-render-complex");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("mini.shp"),
        "*0,4,TEST\n6,2,0,0\n*65,12,A\n1,8,(4,6),8,(4,-6),2,8,(2,0),0\n",
    )
    .unwrap();
    let mut doc = doc();
    doc.text_styles.get_mut("Standard").unwrap().font_file = "mini".to_string();
    let mut linetype = LineType::new("GAS");
    let mut gap = LineTypeElement::space(4.0);
    gap.complex = Some(crate::tables::LineTypeComplexData {
        content: crate::tables::LineTypeComplexContent::Text {
            text: "A".to_string(),
        },
        scale: 6.0,
        ..crate::tables::LineTypeComplexData::default()
    });
    linetype.elements = vec![LineTypeElement::dash(4.0), gap];
    linetype.pattern_length = 8.0;
    doc.line_types.add(linetype).unwrap();
    let mut line = Line::from_coords(0.0, 0.0, 0.0, 8.0, 0.0, 0.0);
    line.common.linetype = "GAS".to_string();
    doc.add_entity(EntityType::Line(line)).unwrap();
    let mut options = CompileOptions::default();
    options.font_dirs.push(dir);
    let scene = compile(&doc, &options);
    assert!(scene
        .strokes
        .iter()
        .flat_map(|stroke| &stroke.points)
        .any(|point| point.y > 1.0));
}

/// A linetype's text offsets give the lower left corner of its text, as in the
/// linetype file format: with no offset the letter stands on the line.
#[test]
fn linetype_text_stands_on_the_point_its_offsets_give() {
    let dir = std::env::temp_dir().join("acadrust-render-linetype-text");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("mini.shp"),
        "*0,4,TEST\n6,2,0,0\n*65,12,A\n1,8,(4,6),8,(4,-6),2,8,(2,0),0\n",
    )
    .unwrap();
    let extents = |upright: bool| {
        let mut doc = doc();
        doc.text_styles.get_mut("Standard").unwrap().font_file = "mini".to_string();
        let mut linetype = LineType::new("GAS");
        let mut gap = LineTypeElement::space(12.0);
        gap.complex = Some(crate::tables::LineTypeComplexData {
            content: crate::tables::LineTypeComplexContent::Text {
                text: "A".to_string(),
            },
            scale: 6.0,
            upright,
            ..crate::tables::LineTypeComplexData::default()
        });
        linetype.elements = vec![LineTypeElement::dash(4.0), gap];
        linetype.pattern_length = 16.0;
        doc.line_types.add(linetype).unwrap();
        let mut line = Line::from_coords(0.0, 0.0, 0.0, 16.0, 0.0, 0.0);
        line.common.linetype = "GAS".to_string();
        doc.add_entity(EntityType::Line(line)).unwrap();
        let mut options = CompileOptions::default();
        options.font_dirs.push(dir.clone());
        let scene = compile(&doc, &options);
        // The letter's strokes: those that leave the line.
        let text: Vec<_> = scene
            .strokes
            .iter()
            .filter(|stroke| stroke.points.iter().any(|point| point.y.abs() > 0.5))
            .flat_map(|stroke| &stroke.points)
            .copied()
            .collect();
        let low = |f: fn(&Vector3) -> f64| text.iter().map(f).fold(f64::MAX, f64::min);
        let high = |f: fn(&Vector3) -> f64| text.iter().map(f).fold(f64::MIN, f64::max);
        [low(|p| p.x), low(|p| p.y), high(|p| p.x), high(|p| p.y)]
    };
    let [_, bottom, _, top] = extents(false);
    assert!(bottom.abs() < 1e-6, "{bottom} {top}");
    assert!(top > 1.0, "{bottom} {top}");
}

/// Text turned to stay upright keeps the place it had, as BricsCAD plots it:
/// it turns about its own middle, not about its lower left corner.
#[test]
fn upright_linetype_text_stays_where_it_lay() {
    let dir = std::env::temp_dir().join("acadrust-render-upright");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("mini.shp"),
        "*0,4,TEST\n6,2,0,0\n*65,12,A\n1,8,(4,6),8,(4,-6),2,8,(2,0),0\n",
    )
    .unwrap();
    let extents = |upright: bool| {
        let mut doc = doc();
        doc.text_styles.get_mut("Standard").unwrap().font_file = "mini".to_string();
        let mut linetype = LineType::new("GAS");
        let mut gap = LineTypeElement::space(12.0);
        gap.complex = Some(crate::tables::LineTypeComplexData {
            content: crate::tables::LineTypeComplexContent::Text {
                text: "A".to_string(),
            },
            scale: 6.0,
            upright,
            ..crate::tables::LineTypeComplexData::default()
        });
        linetype.elements = vec![LineTypeElement::dash(4.0), gap];
        linetype.pattern_length = 16.0;
        doc.line_types.add(linetype).unwrap();
        // Drawn leftwards, so upright text has to turn.
        let mut line = Line::from_coords(16.0, 0.0, 0.0, 0.0, 0.0, 0.0);
        line.common.linetype = "GAS".to_string();
        doc.add_entity(EntityType::Line(line)).unwrap();
        let mut options = CompileOptions::default();
        options.font_dirs.push(dir.clone());
        let scene = compile(&doc, &options);
        // The letter's strokes: those that leave the line.
        let text: Vec<_> = scene
            .strokes
            .iter()
            .filter(|stroke| stroke.points.iter().any(|point| point.y.abs() > 0.5))
            .flat_map(|stroke| &stroke.points)
            .copied()
            .collect();
        let low = |f: fn(&Vector3) -> f64| text.iter().map(f).fold(f64::MAX, f64::min);
        let high = |f: fn(&Vector3) -> f64| text.iter().map(f).fold(f64::MIN, f64::max);
        [low(|p| p.x), low(|p| p.y), high(|p| p.x), high(|p| p.y)]
    };
    let (turned, as_drawn) = (extents(true), extents(false));
    assert!((turned[1] - as_drawn[1]).abs() < 1e-6, "{turned:?} {as_drawn:?}");
    assert!((turned[3] - as_drawn[3]).abs() < 1e-6, "{turned:?} {as_drawn:?}");
    // The glyph's advance runs two units past its ink, so x may differ by that.
    assert!((turned[0] - as_drawn[0]).abs() <= 2.0 + 1e-6, "{turned:?} {as_drawn:?}");
}

#[test]
fn insert_clip_cuts_a_line_to_the_rectangle() {
    let mut doc = doc();
    let mut record = BlockRecord::new("CLIPPED");
    let block_handle = doc.allocate_handle();
    record.set_handle(block_handle);
    doc.block_records.add(record).unwrap();
    let mut line = Line::from_coords(0.0, 0.0, 0.0, 10.0, 0.0, 0.0);
    line.common.owner_handle = block_handle;
    doc.add_entity(EntityType::Line(line)).unwrap();

    let mut filter = crate::objects::SpatialFilter::new();
    filter.handle = doc.allocate_handle();
    filter.boundary_points = vec![Vector2::new(0.0, -1.0), Vector2::new(5.0, 1.0)];
    let mut spatial = crate::objects::Dictionary::new();
    spatial.handle = doc.allocate_handle();
    spatial.entries.push(("SPATIAL".to_string(), filter.handle));
    let mut filters = crate::objects::Dictionary::new();
    filters.handle = doc.allocate_handle();
    filters
        .entries
        .push(("ACAD_FILTER".to_string(), spatial.handle));
    doc.objects
        .insert(filter.handle, ObjectType::SpatialFilter(Box::new(filter)));
    doc.objects
        .insert(spatial.handle, ObjectType::Dictionary(spatial));
    let filters_handle = filters.handle;
    doc.objects
        .insert(filters_handle, ObjectType::Dictionary(filters));

    let mut insert = Insert::new("CLIPPED", Vector3::ZERO);
    insert.common.xdictionary_handle = Some(filters_handle);
    doc.add_entity(EntityType::Insert(Box::new(insert))).unwrap();
    let scene = compile(&doc, &CompileOptions::default());
    assert!(!scene.strokes.is_empty());
    let max_x = scene
        .strokes
        .iter()
        .flat_map(|stroke| &stroke.points)
        .map(|point| point.x)
        .fold(0.0_f64, f64::max);
    assert!(max_x < 5.1, "clipped line reached x={max_x}");
    assert!(max_x > 4.0, "clipped line was too short, max x={max_x}");
}

/// An INSERT of a block holding `entity`, clipped (XCLIP) to the rectangle
/// from `min` to `max`.
fn clipped_insert(doc: &mut CadDocument, mut entity: EntityType, min: Vector2, max: Vector2) {
    let mut record = BlockRecord::new("CLIPPED");
    let block_handle = doc.allocate_handle();
    record.set_handle(block_handle);
    doc.block_records.add(record).unwrap();
    entity.common_mut().owner_handle = block_handle;
    doc.add_entity(entity).unwrap();

    let mut filter = crate::objects::SpatialFilter::new();
    filter.handle = doc.allocate_handle();
    filter.boundary_points = vec![min, max];
    let mut spatial = crate::objects::Dictionary::new();
    spatial.handle = doc.allocate_handle();
    spatial.entries.push(("SPATIAL".to_string(), filter.handle));
    let mut filters = crate::objects::Dictionary::new();
    filters.handle = doc.allocate_handle();
    filters
        .entries
        .push(("ACAD_FILTER".to_string(), spatial.handle));
    doc.objects
        .insert(filter.handle, ObjectType::SpatialFilter(Box::new(filter)));
    doc.objects
        .insert(spatial.handle, ObjectType::Dictionary(spatial));
    let filters_handle = filters.handle;
    doc.objects
        .insert(filters_handle, ObjectType::Dictionary(filters));

    let mut insert = Insert::new("CLIPPED", Vector3::ZERO);
    insert.common.xdictionary_handle = Some(filters_handle);
    doc.add_entity(EntityType::Insert(Box::new(insert))).unwrap();
}

fn polyline(points: &[(f64, f64)]) -> EntityType {
    let mut poly = LwPolyline::new();
    poly.vertices = points
        .iter()
        .map(|&(x, y)| LwVertex::new(Vector2::new(x, y)))
        .collect();
    EntityType::LwPolyline(poly)
}

#[test]
fn insert_clip_keeps_a_polyline_inside_as_one_stroke() {
    let mut doc = doc();
    let points = [(1.0, 0.0), (2.0, 0.5), (3.0, -0.5), (4.0, 0.0)];
    clipped_insert(
        &mut doc,
        polyline(&points),
        Vector2::new(0.0, -1.0),
        Vector2::new(5.0, 1.0),
    );
    let scene = compile(&doc, &CompileOptions::default());
    assert_eq!(scene.strokes.len(), 1, "one polyline, one stroke");
    let got: Vec<(f64, f64)> = scene.strokes[0]
        .points
        .iter()
        .map(|point| (point.x, point.y))
        .collect();
    assert_eq!(got, points);
}

#[test]
fn insert_clip_splits_a_polyline_where_it_leaves_the_boundary() {
    let mut doc = doc();
    // In, out above the rectangle, back in, then a repeated vertex.
    clipped_insert(
        &mut doc,
        polyline(&[(1.0, 0.0), (2.0, 0.0), (2.5, 3.0), (3.0, 0.0), (4.0, 0.0), (4.0, 0.0)]),
        Vector2::new(0.0, -1.0),
        Vector2::new(5.0, 1.0),
    );
    let scene = compile(&doc, &CompileOptions::default());
    assert_eq!(scene.strokes.len(), 2, "one stroke per piece inside");
    let first = &scene.strokes[0].points;
    let second = &scene.strokes[1].points;
    assert_eq!(first.len(), 3);
    assert_eq!((first[0].x, first[1].x), (1.0, 2.0));
    assert!((first[2].y - 1.0).abs() < 1e-9, "first piece ends on the boundary");
    assert_eq!(second.len(), 3);
    assert!((second[0].y - 1.0).abs() < 1e-9, "second piece starts on the boundary");
    assert_eq!((second[1].x, second[2].x), (3.0, 4.0));
}

#[cfg(feature = "gpu")]
#[test]
fn ttf_style_becomes_a_glyph_run() {
    let Some(path) = [
        r"C:\Windows\Fonts\arial.ttf",
        r"C:\Windows\Fonts\calibri.ttf",
    ]
    .into_iter()
    .map(std::path::PathBuf::from)
    .find(|path| path.is_file()) else {
        return;
    };
    let dir = path.parent().unwrap().to_path_buf();
    let file = path.file_name().unwrap().to_string_lossy().to_string();
    let mut doc = doc();
    doc.text_styles.get_mut("Standard").unwrap().font_file = file;
    doc.add_entity(EntityType::Text(
        Box::new(Text::with_value("A", Vector3::ZERO).with_height(10.0)),
    ))
    .unwrap();
    let mut options = CompileOptions::default();
    options.font_dirs.push(dir);
    let scene = compile(&doc, &options);
    assert_eq!(scene.glyphs.len(), 1);
    assert!(scene.strokes.is_empty());
    let image = match pollster::block_on(super::render_rgba(
        &doc,
        &View {
            target: Vector3::new(4.0, 4.0, 0.0),
            height: 20.0,
            ..View::default()
        },
        64,
        64,
        &options,
    )) {
        Err(super::RenderError::NoAdapter) => return,
        Err(error) => panic!("{error}"),
        Ok(image) => image,
    };
    let ink = image
        .pixels
        .as_chunks::<4>().0.iter()
        .filter(|pixel| pixel[0] > 200)
        .count();
    assert!(
        ink > 8,
        "true type glyph did not cover the frame, ink={ink}"
    );
}

fn layout(name: &str) -> CompileOptions {
    CompileOptions {
        space: DisplaySpace::Layout(name.to_string()),
        ..CompileOptions::default()
    }
}

fn model_window(center: Vector3, width: f64, height: f64, view_height: f64) -> Viewport {
    let mut viewport = Viewport::new();
    viewport.id = 2;
    viewport.center = center;
    viewport.width = width;
    viewport.height = height;
    viewport.view_height = view_height;
    viewport.view_target = Vector3::ZERO;
    viewport.view_center = Vector3::ZERO;
    viewport.view_direction = Vector3::new(0.0, 0.0, 1.0);
    viewport
}

fn two_point_strokes(scene: &super::Scene) -> Vec<&super::Stroke> {
    scene
        .strokes
        .iter()
        .filter(|stroke| stroke.points.len() == 2 && stroke.path == DrawPath::Dedicated)
        .collect()
}

#[test]
fn layout_draws_paper_geometry_and_a_scaled_viewport() {
    let mut doc = doc();
    doc.add_entity(EntityType::Line(Line::from_coords(
        0.0, 0.0, 0.0, 4.0, 0.0, 0.0,
    )))
    .unwrap();
    let mut paper = Line::from_coords(0.0, 30.0, 0.0, 6.0, 30.0, 0.0);
    paper.common.color = Color::RED;
    doc.add_paper_space_entity(EntityType::Line(paper)).unwrap();

    let model_only = compile(&doc, &CompileOptions::default());
    assert_eq!(model_only.strokes.len(), 1);
    assert!(model_only.strokes[0]
        .points
        .iter()
        .all(|point| point.y.abs() < 1e-6));

    let bare = compile(&doc, &layout("Layout1"));
    assert_eq!(two_point_strokes(&bare).len(), 1);
    assert!((two_point_strokes(&bare)[0].points[0].y - 30.0).abs() < 1e-6);

    let mut viewport = model_window(Vector3::ZERO, 30.0, 20.0, 10.0);
    viewport.view_center = Vector3::new(2.0, 0.0, 0.0);
    doc.add_entity_to_layout(EntityType::Viewport(Box::new(viewport)), "Layout1")
        .unwrap();
    let scene = compile(&doc, &layout("Layout1"));
    assert!(scene.fallbacks.is_empty());
    let window: Vec<_> = two_point_strokes(&scene)
        .into_iter()
        .filter(|stroke| stroke.points[0].y.abs() < 1e-6)
        .collect();
    assert_eq!(window.len(), 1);
    let start = window[0].points[0];
    let end = window[0].points[1];
    assert!((start.x + 4.0).abs() < 1e-6 && start.y.abs() < 1e-6);
    assert!((end.x - 4.0).abs() < 1e-6 && end.y.abs() < 1e-6);
    assert!(scene.strokes.iter().any(|stroke| stroke.points.len() == 5));
}

/// AutoCAD hides only the border of a viewport whose layer is off or frozen
/// (the usual way to keep viewport frames off a sheet): the model it shows stays.
#[test]
fn viewport_on_a_hidden_layer_keeps_its_model_view_and_loses_its_border() {
    for frozen in [false, true] {
        let mut doc = doc();
        doc.add_entity(EntityType::Line(Line::from_coords(
            0.0, 0.0, 0.0, 4.0, 0.0, 0.0,
        )))
        .unwrap();
        add_layer(&mut doc, "Frames", Color::RED);
        let flags = &mut doc.layers.get_mut("Frames").unwrap().flags;
        flags.frozen = frozen;
        flags.off = !frozen;
        let mut viewport = model_window(Vector3::ZERO, 30.0, 20.0, 10.0);
        viewport.common.layer = "Frames".to_string();
        doc.add_entity_to_layout(EntityType::Viewport(Box::new(viewport)), "Layout1")
            .unwrap();

        let scene = compile(&doc, &layout("Layout1"));
        let window = two_point_strokes(&scene);
        assert_eq!(window.len(), 1, "frozen {frozen}: the model line shows");
        assert!((window[0].points[1].x - window[0].points[0].x - 8.0).abs() < 1e-6);
        assert!(
            scene.strokes.iter().all(|stroke| stroke.points.len() != 5),
            "frozen {frozen}: the border is hidden"
        );
        assert!(
            scene.skipped.is_empty(),
            "frozen {frozen}: {:?}",
            scene.skipped
        );

        // A caller that asks for hidden layers gets the border as well.
        let shown = compile(
            &doc,
            &CompileOptions {
                include_hidden_layers: true,
                ..layout("Layout1")
            },
        );
        assert_eq!(two_point_strokes(&shown).len(), 1);
        assert!(shown.strokes.iter().any(|stroke| stroke.points.len() == 5));
    }
}

#[test]
fn viewport_twist_rotates_model_geometry_counterclockwise() {
    let mut doc = doc();
    doc.add_entity(EntityType::Line(Line::from_coords(
        0.0, 0.0, 0.0, 4.0, 0.0, 0.0,
    )))
    .unwrap();
    let mut viewport = model_window(Vector3::new(10.0, 20.0, 0.0), 40.0, 40.0, 20.0);
    viewport.twist_angle = FRAC_PI_2;
    doc.add_entity_to_layout(EntityType::Viewport(Box::new(viewport)), "Layout1")
        .unwrap();
    let scene = compile(&doc, &layout("Layout1"));
    let segment = two_point_strokes(&scene)
        .into_iter()
        .find(|stroke| (stroke.points[1] - stroke.points[0]).length() > 1.0)
        .expect("twisted segment");
    let start = segment.points[0];
    let end = segment.points[1];
    assert!((start.x - 10.0).abs() < 1e-5 && (start.y - 20.0).abs() < 1e-5);
    assert!((end.x - 10.0).abs() < 1e-5 && (end.y - 28.0).abs() < 1e-5);
}

#[test]
fn viewport_side_view_maps_world_z_onto_the_sheet() {
    let mut doc = doc();
    doc.add_entity(EntityType::Line(Line::from_coords(
        0.0, 0.0, 0.0, 0.0, 0.0, 4.0,
    )))
    .unwrap();
    let mut viewport = model_window(Vector3::new(5.0, 6.0, 0.0), 20.0, 20.0, 10.0);
    viewport.view_direction = Vector3::new(0.0, -1.0, 0.0);
    doc.add_entity_to_layout(EntityType::Viewport(Box::new(viewport)), "Layout1")
        .unwrap();
    let scene = compile(&doc, &layout("Layout1"));
    let segment = two_point_strokes(&scene)
        .into_iter()
        .find(|stroke| (stroke.points[1] - stroke.points[0]).length() > 1.0)
        .expect("side view");
    let start = segment.points[0];
    let end = segment.points[1];
    assert!((start.x - 5.0).abs() < 1e-5 && (start.y - 6.0).abs() < 1e-5);
    assert!((end.x - 5.0).abs() < 1e-5 && (end.y - 14.0).abs() < 1e-5);
}

#[test]
fn viewport_clips_model_geometry_to_the_window() {
    let mut doc = doc();
    doc.add_entity(EntityType::Line(Line::from_coords(
        -10.0, 0.0, 0.0, 10.0, 0.0, 0.0,
    )))
    .unwrap();
    doc.add_entity_to_layout(
        EntityType::Viewport(Box::new(model_window(Vector3::ZERO, 4.0, 4.0, 4.0))),
        "Layout1",
    )
    .unwrap();
    let scene = compile(&doc, &layout("Layout1"));
    let segment = two_point_strokes(&scene)
        .into_iter()
        .find(|stroke| stroke.points.iter().all(|point| point.y.abs() < 1e-6))
        .expect("clipped line");
    let xs = [segment.points[0].x, segment.points[1].x];
    assert!(xs.iter().any(|x| (*x + 2.0).abs() < 1e-5));
    assert!(xs.iter().any(|x| (*x - 2.0).abs() < 1e-5));
}

#[test]
fn viewport_clip_boundary_replaces_the_rectangle() {
    let mut doc = doc();
    doc.add_entity(EntityType::Line(Line::from_coords(
        -10.0, 0.0, 0.0, 10.0, 0.0, 0.0,
    )))
    .unwrap();
    let mut boundary = LwPolyline::new();
    boundary.is_closed = true;
    boundary.vertices = vec![
        LwVertex::new(Vector2::new(-1.0, -1.0)),
        LwVertex::new(Vector2::new(1.0, -1.0)),
        LwVertex::new(Vector2::new(1.0, 1.0)),
        LwVertex::new(Vector2::new(-1.0, 1.0)),
    ];
    let boundary_handle = doc
        .add_entity_to_layout(EntityType::LwPolyline(boundary), "Layout1")
        .unwrap();
    let mut viewport = model_window(Vector3::ZERO, 40.0, 40.0, 40.0);
    viewport.clip_boundary_handle = boundary_handle;
    viewport.status.non_rectangular_clipping = true;
    doc.add_entity_to_layout(EntityType::Viewport(Box::new(viewport)), "Layout1")
        .unwrap();
    let scene = compile(&doc, &layout("Layout1"));
    let segment = two_point_strokes(&scene)
        .into_iter()
        .find(|stroke| {
            stroke.points.iter().all(|point| point.y.abs() < 1e-6)
                && (stroke.points[1].x - stroke.points[0].x).abs() < 3.0
        })
        .expect("boundary clip");
    let xs = [segment.points[0].x, segment.points[1].x];
    assert!(xs.iter().any(|x| (*x + 1.0).abs() < 1e-4));
    assert!(xs.iter().any(|x| (*x - 1.0).abs() < 1e-4));
    assert!(scene.strokes.iter().all(|stroke| {
        stroke
            .points
            .iter()
            .all(|point| point.x.abs() < 2.0 && point.y.abs() < 2.0)
    }));
}

#[test]
fn viewport_freeze_hides_only_the_model_picture() {
    let mut doc = doc();
    let mut hidden = Layer::new("Hide");
    hidden.set_handle(doc.allocate_handle());
    doc.layers.add(hidden).unwrap();
    let hidden_handle = doc.layers.get("Hide").unwrap().handle;
    let mut hidden_line = Line::from_coords(0.0, 0.0, 0.0, 2.0, 0.0, 0.0);
    hidden_line.common.layer = "Hide".to_string();
    doc.add_entity(EntityType::Line(hidden_line)).unwrap();
    doc.add_entity(EntityType::Line(Line::from_coords(
        0.0, 3.0, 0.0, 2.0, 3.0, 0.0,
    )))
    .unwrap();
    let mut paper = Line::from_coords(0.0, 0.0, 0.0, 5.0, 0.0, 0.0);
    paper.common.layer = "Hide".to_string();
    doc.add_paper_space_entity(EntityType::Line(paper)).unwrap();
    let mut viewport = model_window(Vector3::ZERO, 40.0, 40.0, 40.0);
    viewport.frozen_layers = vec![hidden_handle];
    doc.add_entity_to_layout(EntityType::Viewport(Box::new(viewport)), "Layout1")
        .unwrap();

    let scene = compile(&doc, &layout("Layout1"));
    let horizontal: Vec<_> = two_point_strokes(&scene)
        .into_iter()
        .filter(|stroke| stroke.points.iter().all(|point| point.y.abs() < 1e-6))
        .collect();
    assert_eq!(horizontal.len(), 1);
    assert!((horizontal[0].points[1].x - horizontal[0].points[0].x).abs() - 5.0 < 1e-6);
    assert!(two_point_strokes(&scene).iter().any(|stroke| {
        stroke
            .points
            .iter()
            .all(|point| (point.y - 3.0).abs() < 1e-6)
    }));
    assert!(scene
        .skipped
        .iter()
        .any(|entry| { entry.reason.contains("frozen in this viewport") }));
}

#[test]
fn psltscale_keeps_paper_dash_lengths() {
    let mut doc = doc();
    add_dashed(&mut doc);
    doc.header.linetype_scale = 1.0;
    doc.header.paper_space_linetype_scaling = true;
    let mut line = Line::from_coords(0.0, 0.0, 0.0, 4.0, 0.0, 0.0);
    line.common.linetype = "DASHED".to_string();
    doc.add_entity(EntityType::Line(line)).unwrap();
    let mut viewport = model_window(Vector3::ZERO, 40.0, 20.0, 10.0);
    viewport.view_center = Vector3::new(2.0, 0.0, 0.0);
    doc.add_entity_to_layout(EntityType::Viewport(Box::new(viewport)), "Layout1")
        .unwrap();
    let scene = compile(&doc, &layout("Layout1"));
    let dashes: Vec<_> = scene
        .strokes
        .iter()
        .filter(|stroke| {
            !stroke.dot
                && stroke.points.len() == 2
                && stroke.points.iter().all(|point| point.y.abs() < 1e-6)
                && stroke.points[1].x > stroke.points[0].x
        })
        .collect();
    // The line is 8 long on paper and the pattern (dash 1, gap 1) is sized
    // there: four repeats cover it exactly, so the three dashes inside are
    // whole and each end keeps half a dash.
    let lengths: Vec<f64> = dashes
        .iter()
        .map(|dash| dash.points[1].x - dash.points[0].x)
        .collect();
    assert_lengths(&lengths, &[0.5, 1.0, 1.0, 1.0, 0.5], 1e-5, "paper dashes");
}

#[test]
fn psltscale_off_scales_dashes_with_the_viewport() {
    let mut doc = doc();
    add_dashed(&mut doc);
    doc.header.linetype_scale = 1.0;
    doc.header.paper_space_linetype_scaling = false;
    let mut line = Line::from_coords(0.0, 0.0, 0.0, 4.0, 0.0, 0.0);
    line.common.linetype = "DASHED".to_string();
    doc.add_entity(EntityType::Line(line)).unwrap();
    let mut viewport = model_window(Vector3::ZERO, 40.0, 20.0, 10.0);
    viewport.view_center = Vector3::new(2.0, 0.0, 0.0);
    doc.add_entity_to_layout(EntityType::Viewport(Box::new(viewport)), "Layout1")
        .unwrap();
    let scene = compile(&doc, &layout("Layout1"));
    let dashes: Vec<_> = scene
        .strokes
        .iter()
        .filter(|stroke| {
            !stroke.dot
                && stroke.points.len() == 2
                && stroke.points.iter().all(|point| point.y.abs() < 1e-6)
                && stroke.points[1].x > stroke.points[0].x
        })
        .collect();
    // The pattern is sized in the model: half a dash, a dash and half a dash
    // on the line of 4, each twice as long on paper.
    let lengths: Vec<f64> = dashes
        .iter()
        .map(|dash| dash.points[1].x - dash.points[0].x)
        .collect();
    assert_lengths(&lengths, &[1.0, 2.0, 1.0], 1e-5, "model dashes on paper");
}

#[test]
fn sheet_lineweights_use_paper_units() {
    let mut doc = doc();
    doc.header.measurement = 1;
    doc.header.lineweight_display = true;
    let mut paper = Line::from_coords(0.0, 0.0, 0.0, 10.0, 0.0, 0.0);
    paper.common.line_weight = LineWeight::Value(50);
    doc.add_paper_space_entity(EntityType::Line(paper)).unwrap();
    let mut model = Line::from_coords(0.0, 1.0, 0.0, 2.0, 1.0, 0.0);
    model.common.line_weight = LineWeight::Value(25);
    doc.add_entity(EntityType::Line(model)).unwrap();
    doc.add_entity_to_layout(
        EntityType::Viewport(Box::new(model_window(Vector3::ZERO, 20.0, 20.0, 20.0))),
        "Layout1",
    )
    .unwrap();

    let scene = compile(&doc, &layout("Layout1"));
    assert!((scene.sheet_units_per_mm - 1.0).abs() < 1e-12);
    assert!(scene
        .strokes
        .iter()
        .any(|stroke| { stroke.style.sheet && (stroke.style.lineweight_mm - 0.50).abs() < 1e-9 }));
    assert!(scene
        .strokes
        .iter()
        .any(|stroke| { stroke.style.sheet && (stroke.style.lineweight_mm - 0.25).abs() < 1e-9 }));

    let model_scene = compile(&doc, &CompileOptions::default());
    assert_eq!(model_scene.sheet_units_per_mm, 0.0);
    assert!(model_scene.strokes.iter().all(|stroke| !stroke.style.sheet));
}

#[test]
fn english_sheets_convert_lineweight_millimetres() {
    let mut doc = doc();
    doc.header.measurement = 0;
    doc.header.lineweight_display = true;
    let mut paper = Line::from_coords(0.0, 0.0, 0.0, 1.0, 0.0, 0.0);
    paper.common.line_weight = LineWeight::Value(25);
    doc.add_paper_space_entity(EntityType::Line(paper)).unwrap();
    let scene = compile(&doc, &layout("Layout1"));
    assert!((scene.sheet_units_per_mm - (1.0 / 25.4)).abs() < 1e-12);
    assert!(scene.strokes[0].style.sheet);
    assert!((scene.strokes[0].style.lineweight_mm - 0.25).abs() < 1e-9);
}

#[test]
fn off_and_paper_viewports_do_not_show_model_space() {
    let mut doc = doc();
    doc.add_entity(EntityType::Line(Line::from_coords(
        0.0, 0.0, 0.0, 8.0, 0.0, 0.0,
    )))
    .unwrap();
    doc.add_paper_space_entity(EntityType::Line(Line::from_coords(
        0.0, 40.0, 0.0, 4.0, 40.0, 0.0,
    )))
    .unwrap();
    let mut paper_viewport = model_window(Vector3::ZERO, 500.0, 500.0, 100.0);
    paper_viewport.id = 1;
    doc.add_entity_to_layout(EntityType::Viewport(Box::new(paper_viewport)), "Layout1")
        .unwrap();
    let mut off = model_window(Vector3::ZERO, 80.0, 80.0, 20.0);
    off.id = 3;
    off.status.is_on = false;
    off.status.is_off = true;
    doc.add_entity_to_layout(EntityType::Viewport(Box::new(off)), "Layout1")
        .unwrap();
    let scene = compile(&doc, &layout("Layout1"));
    assert!(!scene.strokes.is_empty());
    assert!(scene.strokes.iter().all(|stroke| {
        stroke
            .points
            .iter()
            .all(|point| (point.y - 40.0).abs() < 1e-6)
    }));
    assert!(scene
        .skipped
        .iter()
        .any(|entry| entry.reason == "paper-space viewport"));
    assert!(scene
        .skipped
        .iter()
        .any(|entry| entry.reason == "viewport is off"));
}

#[test]
fn missing_layout_compiles_nothing() {
    let doc = doc();
    let scene = compile(&doc, &layout("NotALayout"));
    assert!(scene.strokes.is_empty());
    assert!(scene.skipped.iter().any(|entry| entry.kind == "Layout"));
}

#[test]
fn view_border_draws_its_rectangle() {
    let mut doc = doc();
    let mut border = ViewBorder::new();
    border.min = [1.0, 2.0];
    border.max = [11.0, 8.0];
    doc.add_entity(EntityType::ViewBorder(Box::new(border))).unwrap();
    let scene = compile(&doc, &CompileOptions::default());
    assert!(scene.fallbacks.is_empty());
    assert!(!super::FALLBACK_KINDS.contains(&"ViewBorder"));
    assert_eq!(scene.strokes.len(), 1);
    assert_eq!(scene.strokes[0].points.len(), 5);
    assert!((scene.strokes[0].points[0].x - 1.0).abs() < 1e-9);
    assert!((scene.strokes[0].points[0].y - 2.0).abs() < 1e-9);
    assert!(scene.strokes[0]
        .points
        .iter()
        .any(|point| { (point.x - 11.0).abs() < 1e-9 && (point.y - 8.0).abs() < 1e-9 }));
}

#[test]
fn section_symbol_draws_the_cut_line() {
    let mut doc = doc();
    let mut symbol = SectionSymbol::new();
    symbol.end_a = [0.0, 0.0];
    symbol.end_b = [10.0, 0.0];
    doc.add_entity(EntityType::SectionSymbol(Box::new(symbol))).unwrap();
    let scene = compile(&doc, &CompileOptions::default());
    assert!(scene.fallbacks.is_empty());
    assert!(!super::FALLBACK_KINDS.contains(&"SectionSymbol"));
    assert_eq!(scene.strokes.len(), 1);
    assert!((scene.strokes[0].points[0].x).abs() < 1e-9);
    assert!((scene.strokes[0].points.last().unwrap().x - 10.0).abs() < 1e-9);
}

#[test]
fn section_symbol_broken_style_draws_stubs_and_arrows() {
    let mut doc = doc();
    let mut symbol = SectionSymbol::new();
    symbol.points = vec![
        SectionSymbolPoint {
            point: Vector3::new(0.0, 0.0, 0.0),
            bulge: 0.0,
            label: String::new(),
            label_offset: Vector3::ZERO,
            raw_flag_280: 0,
        },
        SectionSymbolPoint {
            point: Vector3::new(20.0, 0.0, 0.0),
            bulge: 0.0,
            label: String::new(),
            label_offset: Vector3::ZERO,
            raw_flag_280: 0,
        },
    ];
    doc.section_view_style = Some(SectionViewStyle {
        show_arrows: true,
        show_plane_line: false,
        show_end_lines: true,
        arrow_size: 1.0,
        arrow_extension: 0.0,
        label_height: 2.5,
        label_offset: 0.0,
        label_position: 0,
        arrow_position: 0,
        end_line_length: 2.0,
        end_line_overshoot: 0.0,
        arrow_start_handle: 0,
        arrow_end_handle: 0,
        arrow_is_default: true,
    });
    doc.add_entity(EntityType::SectionSymbol(Box::new(symbol))).unwrap();
    let scene = compile(&doc, &CompileOptions::default());
    assert!(scene.fallbacks.is_empty());
    assert_eq!(scene.fills.len(), 2);
    let stubs: Vec<_> = scene
        .strokes
        .iter()
        .filter(|stroke| stroke.path == DrawPath::Dedicated)
        .collect();
    assert_eq!(stubs.len(), 2);
    for stub in stubs {
        let length = (stub.points.last().unwrap().x - stub.points[0].x).abs();
        assert!((length - 2.0).abs() < 1e-5, "stub length {length}");
    }
}

#[test]
fn section_object_draws_the_cutting_plane() {
    let mut doc = doc();
    doc.add_entity(EntityType::Extended(Box::new(ExtendedEntity {
        common: EntityCommon::default(),
        data: ExtendedEntityData::SectionObject(SectionObjectData {
            state: 0,
            flags: 0,
            name: "A".to_string(),
            vertical_direction: Vector3::new(0.0, 0.0, 1.0),
            top_height: 1.0,
            bottom_height: 0.0,
            indicator_alpha: 0,
            indicator_color: Color::WHITE,
            vertices: vec![
                Vector3::new(0.0, 0.0, 0.0),
                Vector3::new(10.0, 0.0, 0.0),
                Vector3::new(10.0, 4.0, 0.0),
            ],
            back_line_vertices: vec![
                Vector3::new(0.0, 0.0, 1.0),
                Vector3::new(10.0, 0.0, 1.0),
                Vector3::new(10.0, 4.0, 1.0),
            ],
            settings_handle: Handle::NULL,
        }),
    })))
    .unwrap();
    let scene = compile(&doc, &CompileOptions::default());
    assert!(scene.fallbacks.is_empty());
    assert!(!super::FALLBACK_KINDS.contains(&"SectionObject"));
    assert!(scene.strokes.len() >= 5);
    assert!(scene.strokes.iter().any(|stroke| {
        stroke.points.len() == 4
            && stroke
                .points
                .iter()
                .any(|point| (point.x - 10.0).abs() < 1e-9 && (point.y - 4.0).abs() < 1e-9)
    }));
}

#[cfg(feature = "gpu")]
#[test]
fn sheet_lineweight_grows_when_zooming() {
    let mut doc = doc();
    doc.header.measurement = 1;
    doc.header.lineweight_display = true;
    let mut line = Line::from_coords(-30.0, 0.0, 0.0, 30.0, 0.0, 0.0);
    line.common.color = Color::RED;
    line.common.line_weight = LineWeight::Value(50);
    doc.add_paper_space_entity(EntityType::Line(line)).unwrap();
    let options = layout("Layout1");
    let config = super::RendererConfig {
        samples: 1,
        ..super::RendererConfig::default()
    };
    let render_at = |height: f64| {
        pollster::block_on(super::render_rgba_with(
            &doc,
            &View {
                target: Vector3::ZERO,
                height,
                ..View::default()
            },
            80,
            40,
            &options,
            &config,
        ))
    };
    let near = match render_at(4.0) {
        Err(super::RenderError::NoAdapter) => return,
        Err(error) => panic!("{error}"),
        Ok(image) => image,
    };
    let far = render_at(40.0).expect("adapter already opened");
    let near_rows = red_rows(&near);
    let far_rows = red_rows(&far);
    assert!(
        near_rows > far_rows,
        "sheet lineweight did not grow with zoom: near={near_rows} far={far_rows}"
    );
    assert!(
        (4..=7).contains(&near_rows),
        "0.50 mm on a 4-unit-tall, 40-pixel view should cover about 5 rows, found {near_rows}"
    );
}

fn solid_from(document: crate::entities::acis::SatDocument) -> crate::entities::Solid3D {
    let mut solid = crate::entities::Solid3D::new();
    solid.acis_data = crate::entities::AcisData::from_sat_document(&document);
    solid.common.color = Color::RED;
    solid
}

#[test]
fn shaded_box_has_outward_normals_and_shared_edges() {
    let mut doc = doc();
    doc.add_entity(EntityType::Solid3D(Box::new(solid_from(
        crate::entities::acis::primitives::build_box([0.0, 0.0, 0.0], 10.0, 10.0, 10.0),
    ))))
    .unwrap();
    let options = CompileOptions {
        visual_style: VisualStyleRequest::Standard(StandardVisualStyle::GouraudShadedWithEdges),
        ..CompileOptions::default()
    };
    let scene = compile(&doc, &options);
    assert!(scene.fallbacks.is_empty());
    assert!(!super::FALLBACK_KINDS.contains(&"Solid3D"));
    let fill = &scene.fills[0];
    assert_eq!(fill.triangles.len(), fill.normals.len());
    assert!(
        fill.triangles.len() >= 36,
        "triangles {}",
        fill.triangles.len()
    );
    let top = fill
        .normals
        .iter()
        .zip(&fill.triangles)
        .find(|(_, point)| point.z > 4.9)
        .expect("top face");
    assert!(top.0.z > 0.9, "top normal {:?}", top.0);
    assert!(
        scene.strokes.len() >= 12,
        "boundary edges {}",
        scene.strokes.len()
    );
}

#[test]
fn cylinder_side_stays_on_the_surface_and_matches_the_cap() {
    let tess = super::tess::tessellate(&crate::entities::acis::primitives::build_cylinder(
        [0.0, 0.0, 0.0],
        5.0,
        12.0,
    ));
    assert!(!tess.triangles.is_empty());
    assert!(
        tess.edge_curves
            .iter()
            .any(|curve| matches!(curve, Curve::Elliptic { .. })),
        "a cylinder rim is an analytic circle"
    );
    let mut cap_tops = Vec::new();
    let mut side_tops = Vec::new();
    for corner in tess.triangles.as_chunks::<3>().0 {
        let on_top = corner
            .iter()
            .filter(|point| (point.z - 12.0).abs() < 1e-6)
            .count();
        if on_top == 3 {
            cap_tops.extend(corner.iter().copied());
        } else if on_top > 0 {
            side_tops.extend(
                corner
                    .iter()
                    .filter(|point| (point.z - 12.0).abs() < 1e-6)
                    .copied(),
            );
        }
        for point in corner {
            let radial = (point.x * point.x + point.y * point.y).sqrt();
            let on_wall = (radial - 5.0).abs() < 0.05 && point.z >= -1e-6 && point.z <= 12.0 + 1e-6;
            let on_cap = point.z.abs() < 1e-5 || (point.z - 12.0).abs() < 1e-5;
            assert!(
                on_wall || on_cap && radial <= 5.05,
                "point off the cylinder: {point:?}"
            );
        }
    }
    assert!(!cap_tops.is_empty() && !side_tops.is_empty());
    for side in &side_tops {
        assert!(
            cap_tops.iter().any(|cap| (*cap - *side).length() < 1e-8),
            "side vertex {side:?} is not on the cap"
        );
    }
    for triangle in tess.triangles.as_chunks::<3>().0.iter().filter(|triangle| {
        triangle.iter().any(|point| point.z.abs() < 1e-5)
            && triangle.iter().any(|point| (point.z - 12.0).abs() < 1e-5)
    }) {
        let mut angles = triangle
            .iter()
            .map(|point| point.y.atan2(point.x))
            .collect::<Vec<_>>();
        angles.sort_by(|left, right| left.partial_cmp(right).unwrap_or(std::cmp::Ordering::Equal));
        let largest_gap = angles
            .windows(2)
            .map(|pair| pair[1] - pair[0])
            .chain(std::iter::once(
                angles[0] + std::f64::consts::TAU - angles[2],
            ))
            .fold(0.0_f64, f64::max);
        let covered_angle = std::f64::consts::TAU - largest_gap;
        assert!(
            covered_angle <= std::f64::consts::FRAC_PI_3,
            "cylinder wall triangle spans {covered_angle} radians: {triangle:?}"
        );
    }
}

#[test]
fn placed_cylinder_keeps_its_analytic_surface_and_normals() {
    let mut sat = crate::entities::acis::primitives::build_cylinder([0.0, 0.0, 0.0], 5.0, 12.0);
    let matrix = [[-1.6, 0.2, 0.0], [0.0, 0.8, 0.1], [0.0, 0.0, 1.3]];
    let linear = crate::types::Matrix3 {
        m: [[-2.0, 0.0, 0.0], [0.25, 1.0, 0.0], [0.0, 0.125, 1.625]],
    };
    let inverse = linear.inverse().unwrap();
    let normal_map = inverse.transpose();
    let translation = Vector3::new(7.0, -3.0, 2.0);
    sat.set_placement(matrix, [translation.x, translation.y, translation.z], 1.25);
    let tess = super::tess::tessellate(&sat);
    assert!(!tess.triangles.is_empty());
    for (point, normal) in tess.triangles.iter().zip(&tess.normals) {
        let local = inverse * (*point - translation);
        let radial = local.x.hypot(local.y);
        assert!(
            (radial - 5.0).abs() < 1e-6 || (local.z.abs() < 1e-6 || (local.z - 12.0).abs() < 1e-6),
            "placed cylinder vertex off surface: {local:?}"
        );
        if local.z.abs() > 1e-6 && (local.z - 12.0).abs() > 1e-6 {
            let expected = normal_map * Vector3::new(local.x, local.y, 0.0);
            assert!(normal.dot(&expected.normalize()) > 0.90);
        } else if radial < 4.99 {
            let expected = normal_map
                * if local.z > 6.0 {
                    Vector3::UNIT_Z
                } else {
                    -Vector3::UNIT_Z
                };
            assert!(normal.dot(&expected.normalize()) > 0.90);
        }
    }
}

#[test]
fn sphere_samples_lie_on_the_sphere() {
    let tess = super::tess::tessellate(&crate::entities::acis::primitives::build_sphere(
        [1.0, 2.0, 3.0],
        4.0,
    ));
    assert!(tess.triangles.len() > 200);
    for (point, normal) in tess.triangles.iter().zip(&tess.normals) {
        let radius = (*point - Vector3::new(1.0, 2.0, 3.0)).length();
        assert!((radius - 4.0).abs() < 1e-6, "radius {radius}");
        let expected = (*point - Vector3::new(1.0, 2.0, 3.0)).normalize();
        assert!(
            normal.dot(&expected) > 0.99,
            "normal {normal:?} expected {expected:?}"
        );
    }
}

// Circle center, normal, radius vector, and angular interval, in sphere space.
type SphereTrimArc = (Vector3, Vector3, Vector3, f64, f64);

fn sphere_latitude(z: f64, reversed: bool) -> SphereTrimArc {
    (
        Vector3::new(0.0, 0.0, z),
        Vector3::UNIT_Z,
        Vector3::new((16.0 - z * z).sqrt(), 0.0, 0.0),
        0.0,
        if reversed {
            -std::f64::consts::TAU
        } else {
            std::f64::consts::TAU
        },
    )
}

fn sphere_arc_point(arc: &SphereTrimArc, angle: f64) -> Vector3 {
    arc.0 + arc.2 * angle.cos() + arc.1.cross(&arc.2) * angle.sin()
}

fn sphere_face_with_trims(
    rings: &[Vec<SphereTrimArc>],
    sense: crate::entities::acis::Sense,
) -> crate::entities::acis::SatDocument {
    use crate::entities::acis::{SatDocument, SatPointer, SatToken, Sense, Sidedness};
    let mut sat = SatDocument::new_body();
    let surface = sat.add_sphere_surface([0.0; 3], 4.0, [1.0, 0.0, 0.0], [0.0, 0.0, 1.0]);
    let array = |v: Vector3| [v.x, v.y, v.z];
    let mut loops = Vec::new();
    for ring in rings {
        let vertices: Vec<_> = ring
            .iter()
            .map(|arc| {
                let p = sphere_arc_point(arc, arc.3);
                let point = sat.add_point(p.x, p.y, p.z);
                sat.add_vertex(SatPointer::NULL, SatPointer::new(point))
            })
            .collect();
        let edges: Vec<_> = ring
            .iter()
            .enumerate()
            .map(|(i, arc)| {
                let curve = sat.add_ellipse_curve(array(arc.0), array(arc.1), array(arc.2), 1.0);
                sat.add_edge(
                    SatPointer::new(vertices[i]),
                    arc.3,
                    SatPointer::new(vertices[(i + 1) % ring.len()]),
                    arc.4,
                    SatPointer::NULL,
                    SatPointer::new(curve),
                    Sense::Forward,
                )
            })
            .collect();
        let base = sat.records.len() as i32;
        let loop_index = base + edges.len() as i32;
        // ACIS runs a loop anticlockwise about the face normal, which a
        // reversed face turns over: the same trim is then walked backwards.
        let reversed = sense == Sense::Reversed;
        for (i, edge) in edges.iter().enumerate() {
            let next = base + ((i + 1) % edges.len()) as i32;
            let previous = base + ((i + edges.len() - 1) % edges.len()) as i32;
            let (next, previous) = if reversed { (previous, next) } else { (next, previous) };
            sat.add_coedge(
                SatPointer::new(next),
                SatPointer::new(previous),
                SatPointer::NULL,
                SatPointer::new(*edge),
                if reversed { Sense::Reversed } else { Sense::Forward },
                SatPointer::new(loop_index),
            );
        }
        sat.add_loop(SatPointer::NULL, SatPointer::new(base), SatPointer::NULL);
        loops.push(loop_index);
    }
    let face = sat.records.len() as i32;
    for (i, &index) in loops.iter().enumerate() {
        let record = sat.record_mut(index as usize).unwrap();
        record.tokens[1] = SatToken::Pointer(
            loops
                .get(i + 1)
                .copied()
                .map(SatPointer::new)
                .unwrap_or(SatPointer::NULL),
        );
        record.tokens[3] = SatToken::Pointer(SatPointer::new(face));
    }
    sat.add_face(
        SatPointer::NULL,
        loops
            .first()
            .copied()
            .map(SatPointer::new)
            .unwrap_or(SatPointer::NULL),
        SatPointer::new(face + 1),
        SatPointer::new(surface),
        sense,
        Sidedness::Single,
    );
    sat.add_shell(SatPointer::new(face), SatPointer::new(face + 2));
    sat.add_lump(SatPointer::new(face + 1), SatPointer::new(0));
    sat.record_mut(0).unwrap().tokens[1] = SatToken::Pointer(SatPointer::new(face + 2));
    sat.complete_brep_links();
    sat
}

fn sphere_mesh_area_and_centroid(
    tess: &super::tess::Tessellation,
    reversed: bool,
) -> (f64, Vector3) {
    assert!(tess.triangles.len() > 12, "sphere face has no shaded mesh");
    assert_eq!(tess.triangles.len(), tess.normals.len());
    for (point, normal) in tess.triangles.iter().zip(&tess.normals) {
        assert!(
            (point.length() - 4.0).abs() < 1e-7,
            "sphere vertex {point:?}"
        );
        let expected = point.normalize() * if reversed { -1.0 } else { 1.0 };
        assert!(normal.dot(&expected) > 0.999999, "sphere normal {normal:?}");
    }
    let mut area = 0.0;
    let mut centroid = Vector3::ZERO;
    for (triangle, normals) in tess
        .triangles
        .as_chunks::<3>().0.iter()
        .zip(tess.normals.as_chunks::<3>().0.iter())
    {
        let cross = (triangle[1] - triangle[0]).cross(&(triangle[2] - triangle[0]));
        assert!(cross.dot(&(normals[0] + normals[1] + normals[2])) > 0.0);
        let center = (triangle[0] + triangle[1] + triangle[2]) / 3.0;
        // The model diagonal sets a 0.0278-unit chord tolerance for this sphere.
        assert!(
            4.0 - center.length() < 0.03,
            "coarse spherical triangle at {center:?}"
        );
        let weight = cross.length() * 0.5;
        area += weight;
        centroid = centroid + center * weight;
    }
    (area, centroid / area)
}

fn assert_sphere_trim_samples(tess: &super::tess::Tessellation, rings: &[Vec<SphereTrimArc>]) {
    for arc in rings.iter().flatten() {
        let mut divisions = 1;
        while arc.2.length() * (1.0 - ((arc.4 - arc.3).abs() / (2.0 * divisions as f64)).cos())
            > 8.0 * 3.0_f64.sqrt() * 0.002
        {
            divisions *= 2;
        }
        for i in 0..divisions {
            let angle = arc.3 + (arc.4 - arc.3) * i as f64 / divisions as f64;
            let expected = sphere_arc_point(arc, angle);
            assert!(
                tess.triangles
                    .iter()
                    .any(|p| (*p - expected).length() < 1e-8),
                "lost shared sphere trim sample {expected:?}"
            );
        }
    }
}

#[test]
fn trimmed_sphere_caps_are_refined_and_preserve_circular_boundaries() {
    use crate::entities::acis::Sense;
    for z in [-2.4, 0.0, 2.4] {
        let rings = vec![vec![sphere_latitude(z, false)]];
        for sense in [Sense::Forward, Sense::Reversed] {
            let tess = super::tess::tessellate(&sphere_face_with_trims(&rings, sense));
            let (area, centroid) = sphere_mesh_area_and_centroid(&tess, sense == Sense::Reversed);
            let expected = std::f64::consts::TAU * 4.0 * (4.0 - z);
            assert!(
                (area - expected).abs() < expected * 0.02,
                "cap area {area}, expected {expected}"
            );
            assert!(
                (centroid.z - (4.0 + z) * 0.5).abs() < 0.04,
                "cap centroid {centroid:?}"
            );
            assert!(centroid.x.hypot(centroid.y) < 0.03);
            assert!(tess.triangles.iter().all(|p| p.z >= z - 1e-8));
            assert_sphere_trim_samples(&tess, &rings);
        }
    }
}

#[test]
fn trimmed_sphere_band_and_cap_hole_leave_the_removed_regions_empty() {
    use crate::entities::acis::Sense;
    let hole_axis = Vector3::new(0.3, 0.0, (1.0_f64 - 0.3_f64.powi(2)).sqrt());
    let hole = (
        hole_axis * 3.85,
        hole_axis,
        Vector3::UNIT_Y * (16.0_f64 - 3.85_f64.powi(2)).sqrt(),
        0.0,
        -std::f64::consts::TAU,
    );
    let cases = [
        (
            vec![
                vec![sphere_latitude(0.6, false)],
                vec![sphere_latitude(2.4, true)],
            ],
            1.8,
            true,
        ),
        (
            vec![vec![sphere_latitude(1.0, false)], vec![hole]],
            2.85,
            false,
        ),
    ];
    for (rings, height, band) in cases {
        let tess = super::tess::tessellate(&sphere_face_with_trims(&rings, Sense::Forward));
        let (area, centroid) = sphere_mesh_area_and_centroid(&tess, false);
        let expected = std::f64::consts::TAU * 4.0 * height;
        assert!(
            (area - expected).abs() < expected * 0.025,
            "trim area {area}, expected {expected}"
        );
        for triangle in tess.triangles.as_chunks::<3>().0 {
            let p = ((triangle[0] + triangle[1] + triangle[2]) / 3.0).normalize() * 4.0;
            if band {
                assert!(
                    (0.6 - 0.02..=2.4 + 0.02).contains(&p.z),
                    "triangle fills outside band: {p:?}"
                );
            } else {
                assert!(
                    p.z >= 1.0 - 0.02 && p.dot(&hole_axis) <= 3.85 + 0.02,
                    "triangle fills cap hole: {p:?}"
                );
            }
        }
        if band {
            assert!((centroid.z - 1.5).abs() < 0.04);
        }
        assert_sphere_trim_samples(&tess, &rings);
    }
}

#[test]
fn trimmed_sphere_large_cap_with_an_off_axis_hole_selects_the_retained_region() {
    use crate::entities::acis::Sense;
    let hole = (
        Vector3::UNIT_X * 3.85,
        Vector3::UNIT_X,
        Vector3::UNIT_Y * (16.0_f64 - 3.85_f64.powi(2)).sqrt(),
        0.0,
        -std::f64::consts::TAU,
    );
    for hole_first in [false, true] {
        let mut rings = vec![vec![sphere_latitude(-2.4, false)], vec![hole]];
        if hole_first {
            rings.reverse();
        }
        let tess = super::tess::tessellate(&sphere_face_with_trims(&rings, Sense::Forward));
        let (area, _) = sphere_mesh_area_and_centroid(&tess, false);
        let expected = std::f64::consts::TAU * 4.0 * 6.25;
        assert!(
            (area - expected).abs() < expected * 0.025,
            "large cap with hole area {area}, expected {expected}"
        );
        for triangle in tess.triangles.as_chunks::<3>().0 {
            let point = (triangle[0] + triangle[1] + triangle[2]).normalize() * 4.0;
            assert!(
                point.z >= -2.4 - 0.02 && point.x <= 3.85 + 0.02,
                "triangle fills a removed region: {point:?}"
            );
        }
        assert_sphere_trim_samples(&tess, &rings);
    }
}

#[test]
fn trimmed_sphere_concave_patch_crosses_the_longitude_seam() {
    use crate::entities::acis::Sense;
    let corners = [
        (2.7_f64, 0.15_f64),
        (3.7, 0.15),
        (3.7, 0.95),
        (3.3, 0.95),
        (3.3, 0.55),
        (2.7, 0.55),
    ];
    let ring = corners
        .iter()
        .zip(corners.iter().cycle().skip(1))
        .map(|(&(u0, v0), &(u1, v1))| {
            if v0 == v1 {
                (
                    Vector3::new(0.0, 0.0, 4.0 * v0.sin()),
                    Vector3::UNIT_Z,
                    Vector3::UNIT_X * (4.0 * v0.cos()),
                    u0,
                    u1,
                )
            } else {
                (
                    Vector3::ZERO,
                    Vector3::new(u0.sin(), -u0.cos(), 0.0),
                    Vector3::new(4.0 * u0.cos(), 4.0 * u0.sin(), 0.0),
                    v0,
                    v1,
                )
            }
        })
        .collect();
    let rings = vec![ring];
    let tess = super::tess::tessellate(&sphere_face_with_trims(&rings, Sense::Forward));
    let (area, _) = sphere_mesh_area_and_centroid(&tess, false);
    let expected =
        16.0 * (0.55_f64.sin() - 0.15_f64.sin() + 0.4 * (0.95_f64.sin() - 0.55_f64.sin()));
    assert!(
        (area - expected).abs() < expected * 0.03,
        "concave patch area {area}, expected {expected}"
    );
    for triangle in tess.triangles.as_chunks::<3>().0 {
        let p = (triangle[0] + triangle[1] + triangle[2]).normalize();
        let u = p.y.atan2(p.x).rem_euclid(std::f64::consts::TAU);
        let v = p.z.asin();
        assert!((2.7 - 0.01..=3.7 + 0.01).contains(&u) && (0.15 - 0.01..=0.95 + 0.01).contains(&v));
        assert!(
            u >= 3.3 - 0.01 || v <= 0.55 + 0.01,
            "triangle fills the concavity: u={u}, v={v}"
        );
    }
    assert_sphere_trim_samples(&tess, &rings);
}

#[test]
fn full_and_trimmed_spheres_follow_affine_body_placement() {
    use crate::entities::acis::Sense;
    use crate::types::Matrix3;
    let matrix = [[-1.6, 0.2, 0.0], [0.0, 0.8, 0.1], [0.0, 0.0, 1.3]];
    let linear = Matrix3 {
        m: [[-2.0, 0.0, 0.0], [0.25, 1.0, 0.0], [0.0, 0.125, 1.625]],
    };
    let inverse = linear.inverse().unwrap();
    let normal_map = inverse.transpose();
    let translation = Vector3::new(7.0, -3.0, 2.0);
    for trimmed in [false, true] {
        for sense in [Sense::Forward, Sense::Reversed] {
            let rings = if trimmed {
                vec![vec![sphere_latitude(2.4, false)]]
            } else {
                Vec::new()
            };
            let mut sat = sphere_face_with_trims(&rings, sense);
            sat.set_placement(matrix, [7.0, -3.0, 2.0], 1.25);
            let tess = super::tess::tessellate(&sat);
            assert!(tess.triangles.len() > 12);
            for (point, normal) in tess.triangles.iter().zip(&tess.normals) {
                let local = inverse * (*point - translation);
                assert!(
                    (local.length() - 4.0).abs() < 1e-7,
                    "placed sphere vertex {local:?}"
                );
                if trimmed {
                    assert!(local.z >= 2.4 - 1e-7);
                }
                let expected = (normal_map * local).normalize()
                    * if sense == Sense::Reversed { -1.0 } else { 1.0 };
                assert!(
                    normal.dot(&expected) > 0.99999,
                    "placed sphere normal {normal:?}, expected {expected:?}"
                );
            }
            for (triangle, normals) in tess
                .triangles
                .as_chunks::<3>().0.iter()
                .zip(tess.normals.as_chunks::<3>().0.iter())
            {
                assert!(
                    (triangle[1] - triangle[0])
                        .cross(&(triangle[2] - triangle[0]))
                        .dot(&(normals[0] + normals[1] + normals[2]))
                        > 0.0
                );
            }
        }
    }
}

#[test]
fn cone_reaches_its_apex_and_base() {
    let tess = super::tess::tessellate(&crate::entities::acis::primitives::build_cone(
        [0.0, 0.0, 0.0],
        4.0,
        9.0,
    ));
    assert!(tess
        .triangles
        .iter()
        .any(|point| (point.z - 9.0).abs() < 1e-5 && point.x.abs() < 1e-4 && point.y.abs() < 1e-4));
    assert!(tess.triangles.iter().any(|point| {
        point.z.abs() < 1e-5 && (point.x * point.x + point.y * point.y).sqrt() > 3.5
    }));
}

#[test]
fn closed_spheres_and_tori_get_a_gpu_analytic_surface() {
    let mut document = doc();
    document
        .add_entity(EntityType::Solid3D(Box::new(solid_from(
            crate::entities::acis::primitives::build_sphere([0.0; 3], 5.0),
        ))))
        .unwrap();
    document
        .add_entity(EntityType::Solid3D(Box::new(solid_from(
            crate::entities::acis::primitives::build_torus([0.0; 3], 6.0, 1.5),
        ))))
        .unwrap();
    let options = CompileOptions {
        visual_style: VisualStyleRequest::Standard(StandardVisualStyle::Conceptual),
        ..CompileOptions::default()
    };
    let scene = compile(&document, &options);
    assert_eq!(scene.fills.len(), 2);
    assert!(matches!(
        scene.fills[0].analytic,
        Some(super::scene::CurvedSurface::Sphere { .. })
    ));
    assert!(matches!(
        scene.fills[1].analytic,
        Some(super::scene::CurvedSurface::Torus { .. })
    ));
    // The fallback mesh stays available for clipping and picking.
    assert!(!scene.fills[0].triangles.is_empty());

    // A trimmed torus is not a whole closed surface, so it keeps its mesh.
    let trimmed = trimmed_torus_face(false, crate::entities::acis::Sense::Forward);
    let mut trimmed_doc = doc();
    trimmed_doc
        .add_entity(EntityType::Solid3D(Box::new(solid_from(trimmed))))
        .unwrap();
    let trimmed_scene = compile(&trimmed_doc, &options);
    assert!(!trimmed_scene.fills.is_empty());
    assert!(trimmed_scene.fills[0].analytic.is_none());
}

#[cfg(feature = "gpu")]
/// Walk rays from the frame edge toward the center and measure where the
/// rendered object starts. A faceted mesh loses this test; an analytic
/// surface keeps the silhouette on the true circle.
#[test]
fn analytic_sphere_silhouette_stays_on_the_circle() {
    let mut doc = doc();
    doc.add_entity(EntityType::Solid3D(Box::new(solid_from(
        crate::entities::acis::primitives::build_sphere([0.0; 3], 5.0),
    ))))
    .unwrap();
    let options = CompileOptions {
        visual_style: VisualStyleRequest::Standard(StandardVisualStyle::Conceptual),
        ..CompileOptions::default()
    };
    let width = 512u32;
    let height = 512u32;
    let view_height = 12.0;
    let image = match pollster::block_on(super::render_rgba(
        &doc,
        &View {
            target: Vector3::ZERO,
            height: view_height,
            ..View::default()
        },
        width,
        height,
        &options,
    )) {
        Err(super::RenderError::NoAdapter) => return,
        Err(error) => panic!("{error}"),
        Ok(image) => image,
    };
    let background = [image.pixels[0], image.pixels[1], image.pixels[2]];
    let is_object = |index: usize| {
        (0..3).any(|channel| {
            (image.pixels[index + channel] as i32 - background[channel] as i32).abs() > 24
        })
    };
    let expected = 5.0 * height as f64 / view_height;
    let center = width as f64 / 2.0;
    let mut worst: f64 = 0.0;
    for degree in 0..360 {
        let angle = (degree as f64).to_radians();
        let mut radius = expected + 20.0;
        while radius > 0.0 {
            let x = center + radius * angle.cos();
            let y = center - radius * angle.sin();
            if x < 0.0 || y < 0.0 || x >= width as f64 || y >= height as f64 {
                radius -= 0.5;
                continue;
            }
            let index = ((y as usize) * width as usize + x as usize) * 4;
            if is_object(index) {
                worst = worst.max((radius - expected).abs());
                break;
            }
            radius -= 0.5;
        }
    }
    assert!(
        worst <= 1.0,
        "sphere silhouette deviated {worst:.2}px from the true circle"
    );
}

#[test]
fn torus_samples_satisfy_the_tube_equation() {
    let tess = super::tess::tessellate(&crate::entities::acis::primitives::build_torus(
        [0.0, 0.0, 0.0],
        6.0,
        1.5,
    ));
    assert!(tess.triangles.len() > 100);
    for point in &tess.triangles {
        let radial = (point.x * point.x + point.y * point.y).sqrt();
        let tube = ((radial - 6.0).powi(2) + point.z * point.z).sqrt();
        assert!((tube - 1.5).abs() < 1e-5, "tube radius {tube} at {point:?}");
    }
}

fn trimmed_torus_face(
    full_revolution: bool,
    face_sense: crate::entities::acis::Sense,
) -> crate::entities::acis::SatDocument {
    use crate::entities::acis::{SatDocument, SatPointer, SatToken, Sense, Sidedness};

    let mut sat = SatDocument::new_body();
    let surface =
        sat.add_torus_surface([0.0, 0.0, 0.0], [0.0, 0.0, 1.0], 6.0, 1.5, [1.0, 0.0, 0.0]);
    let (u0, u1) = if full_revolution {
        (0.0, std::f64::consts::TAU)
    } else {
        // Cross the atan2 seam so a trim cannot be mistaken for its complement.
        (2.7, 3.7)
    };
    let (v0, v1) = (0.2_f64, 1.1_f64);
    let parameters = [(u0, v0), (u1, v0), (u1, v1), (u0, v1)];
    let vertices: Vec<_> = parameters
        .iter()
        .map(|&(u, v)| {
            let radius = 6.0 + 1.5 * v.cos();
            let point = sat.add_point(radius * u.cos(), radius * u.sin(), 1.5 * v.sin());
            sat.add_vertex(SatPointer::NULL, SatPointer::new(point))
        })
        .collect();
    let mut circles = Vec::new();
    for v in [v0, v1] {
        circles.push(sat.add_ellipse_curve(
            [0.0, 0.0, 1.5 * v.sin()],
            [0.0, 0.0, 1.0],
            [6.0 + 1.5 * v.cos(), 0.0, 0.0],
            1.0,
        ));
    }
    let mut edge_specs = vec![
        (0, 1, u0, u1, circles[0], Sense::Forward),
        (3, 2, u0, u1, circles[1], Sense::Reversed),
    ];
    if !full_revolution {
        for (u, start, end, sense) in [(u1, 1, 2, Sense::Forward), (u0, 0, 3, Sense::Reversed)] {
            let circle = sat.add_ellipse_curve(
                [6.0 * u.cos(), 6.0 * u.sin(), 0.0],
                [u.sin(), -u.cos(), 0.0],
                [1.5 * u.cos(), 1.5 * u.sin(), 0.0],
                1.0,
            );
            edge_specs.push((start, end, v0, v1, circle, sense));
        }
        edge_specs.swap(1, 2);
    }
    let edges: Vec<_> = edge_specs
        .into_iter()
        .map(|(start, end, t0, t1, curve, sense)| {
            let end = if full_revolution { start } else { end };
            let edge = sat.add_edge(
                SatPointer::new(vertices[start]),
                t0,
                SatPointer::new(vertices[end]),
                t1,
                SatPointer::NULL,
                SatPointer::new(curve),
                Sense::Forward,
            );
            (edge, sense)
        })
        .collect();
    let rings = if full_revolution {
        vec![&edges[..1], &edges[1..]]
    } else {
        vec![&edges[..]]
    };
    let mut loops = Vec::new();
    for ring in rings {
        let base = sat.records.len() as i32;
        let loop_index = base + ring.len() as i32;
        for (i, &(edge, sense)) in ring.iter().enumerate() {
            sat.add_coedge(
                SatPointer::new(base + ((i + 1) % ring.len()) as i32),
                SatPointer::new(base + ((i + ring.len() - 1) % ring.len()) as i32),
                SatPointer::NULL,
                SatPointer::new(edge),
                sense,
                SatPointer::new(loop_index),
            );
        }
        sat.add_loop(SatPointer::NULL, SatPointer::new(base), SatPointer::NULL);
        loops.push(loop_index);
    }
    let face = sat.records.len() as i32;
    for (i, &loop_index) in loops.iter().enumerate() {
        let record = sat.record_mut(loop_index as usize).unwrap();
        record.tokens[1] = SatToken::Pointer(
            loops
                .get(i + 1)
                .copied()
                .map(SatPointer::new)
                .unwrap_or(SatPointer::NULL),
        );
        record.tokens[3] = SatToken::Pointer(SatPointer::new(face));
    }
    sat.add_face(
        SatPointer::NULL,
        SatPointer::new(loops[0]),
        SatPointer::new(face + 1),
        SatPointer::new(surface),
        face_sense,
        Sidedness::Single,
    );
    sat.add_shell(SatPointer::new(face), SatPointer::new(face + 2));
    sat.add_lump(SatPointer::new(face + 1), SatPointer::new(0));
    sat.record_mut(0).unwrap().tokens[1] = SatToken::Pointer(SatPointer::new(face + 2));
    sat.complete_brep_links();
    sat
}

fn assert_trimmed_torus_mesh(
    tess: &super::tess::Tessellation,
    full_revolution: bool,
    reversed: bool,
) {
    assert!(
        tess.triangles.len() > 12,
        "trimmed torus has no shaded faces"
    );
    assert_eq!(tess.triangles.len(), tess.normals.len());
    for (point, normal) in tess.triangles.iter().zip(&tess.normals) {
        let radial = point.x.hypot(point.y);
        let boundary_v = [0.2_f64, 1.1_f64]
            .into_iter()
            .find(|v| full_revolution && (point.z - 1.5 * v.sin()).abs() < 1e-8);
        let v = boundary_v.unwrap_or_else(|| point.z.atan2(radial - 6.0));
        let tube = (radial - 6.0).hypot(point.z);
        // A periodic grid retains the shared boundary chords, including any
        // extra collinear vertices, to meet the neighboring face without gaps.
        let error = if boundary_v.is_some() { 0.06 } else { 1e-6 };
        assert!((tube - 1.5).abs() < error, "point off the torus: {point:?}");
        assert!(
            (0.2 - 1e-6..=1.1 + 1e-6).contains(&v),
            "point outside trim: {point:?}"
        );
        if !full_revolution {
            let u = point.y.atan2(point.x).rem_euclid(std::f64::consts::TAU);
            assert!(
                (2.7 - 1e-6..=3.7 + 1e-6).contains(&u),
                "point outside trim: {point:?}"
            );
        }
        let tube_center = Vector3::new(6.0 * point.x / radial, 6.0 * point.y / radial, 0.0);
        let expected = (*point - tube_center).normalize() * if reversed { -1.0 } else { 1.0 };
        assert!(
            normal.dot(&expected) > 0.999,
            "normal {normal:?}, expected {expected:?}"
        );
        assert!((normal.length() - 1.0).abs() < 1e-6);
    }
    let mut area = 0.0;
    for (triangle, normals) in tess
        .triangles
        .as_chunks::<3>().0.iter()
        .zip(tess.normals.as_chunks::<3>().0.iter())
    {
        let cross = (triangle[1] - triangle[0]).cross(&(triangle[2] - triangle[0]));
        assert!(
            cross.dot(&(normals[0] + normals[1] + normals[2])) > 1e-10,
            "incorrect winding: {triangle:?}"
        );
        area += cross.length() * 0.5;
    }
    let sweep = if full_revolution {
        std::f64::consts::TAU
    } else {
        1.0
    };
    let expected_area =
        sweep * (6.0 * 1.5 * 0.9 + 1.5_f64.powi(2) * (1.1_f64.sin() - 0.2_f64.sin()));
    assert!(
        (area - expected_area).abs() < expected_area * 0.08,
        "trim area {area}, expected {expected_area}"
    );
}

#[test]
fn trimmed_torus_fillet_crosses_the_parameter_seam() {
    use crate::entities::acis::Sense;
    for sense in [Sense::Forward, Sense::Reversed] {
        let tess = super::tess::tessellate(&trimmed_torus_face(false, sense));
        assert_trimmed_torus_mesh(&tess, false, sense == Sense::Reversed);
        assert_eq!(tess.edge_curves.len(), 4);
    }
}

#[test]
fn trimmed_torus_fillet_band_joins_two_circular_loops() {
    let sat = trimmed_torus_face(true, crate::entities::acis::Sense::Forward);
    let tess = super::tess::tessellate(&sat);
    assert_trimmed_torus_mesh(&tess, true, false);
    assert_eq!(tess.edge_curves.len(), 2);
    for direction in [
        Vector3::UNIT_X,
        -Vector3::UNIT_X,
        Vector3::UNIT_Y,
        -Vector3::UNIT_Y,
    ] {
        assert!(tess
            .triangles
            .iter()
            .any(|point| point.dot(&direction) > 6.0));
    }
}

#[test]
fn trimmed_torus_fillet_has_shaded_faces_in_sat_and_sab_entities() {
    use crate::entities::acis::{SabWriter, Sense};
    let sat = trimmed_torus_face(false, Sense::Forward);
    let data = [
        crate::entities::AcisData::from_sat_document(&sat),
        crate::entities::AcisData::from_sab(SabWriter::write(&sat)),
    ];
    for acis_data in data {
        for body in [false, true] {
            let mut doc = doc();
            let entity = if body {
                let mut entity = crate::entities::Body::new();
                entity.acis_data = acis_data.clone();
                EntityType::Body(Box::new(entity))
            } else {
                let mut entity = crate::entities::Solid3D::new();
                entity.acis_data = acis_data.clone();
                EntityType::Solid3D(Box::new(entity))
            };
            doc.add_entity(entity).unwrap();
            let options = CompileOptions {
                visual_style:
                    VisualStyleRequest::Standard(StandardVisualStyle::GouraudShadedWithEdges),
                ..CompileOptions::default()
            };
            let scene = compile(&doc, &options);
            assert!(scene.fallbacks.is_empty());
            assert_eq!(
                scene.fills.len(),
                1,
                "missing fillet face for binary={}, body={body}",
                acis_data.is_binary
            );
            assert!(scene.fills[0].triangles.len() > 12);
            assert_eq!(scene.fills[0].triangles.len(), scene.fills[0].normals.len());
            assert!(!scene.strokes.is_empty());
        }
    }
}

#[test]
fn bilinear_spline_patch_interpolates_its_corners() {
    use crate::entities::acis::{SatDocument, SatPointer, Sense, Sidedness};
    let mut sat = SatDocument::new_body();
    let control = [
        [0.0, 0.0, 0.0],
        [4.0, 0.0, 0.0],
        [0.0, 4.0, 0.0],
        [4.0, 4.0, 2.0],
    ];
    let knots = [(0.0, 2), (1.0, 2)];
    let surface = sat.add_spline_surface(
        false, false, 1, 1, false, false, &knots, &knots, &control, None, 0.0,
    );
    let base = sat.records.len() as i32;
    sat.add_face(
        SatPointer::NULL,
        SatPointer::NULL,
        SatPointer::new(base + 1),
        SatPointer::new(surface),
        Sense::Forward,
        Sidedness::Single,
    );
    sat.add_shell(SatPointer::new(base), SatPointer::new(base + 2));
    sat.add_lump(SatPointer::new(base + 1), SatPointer::new(0));
    if let Some(body) = sat.record_mut(0) {
        body.tokens[1] = crate::entities::acis::SatToken::Pointer(SatPointer::new(base + 2));
    }
    sat.complete_brep_links();
    let tess = super::tess::tessellate(&sat);
    let has = |x: f64, y: f64, z: f64| {
        tess.triangles.iter().any(|point| {
            (point.x - x).abs() < 1e-4 && (point.y - y).abs() < 1e-4 && (point.z - z).abs() < 1e-4
        })
    };
    assert!(has(0.0, 0.0, 0.0), "missing origin corner");
    assert!(has(4.0, 4.0, 2.0), "missing far corner");
    let corner_normal = tess
        .triangles
        .iter()
        .zip(&tess.normals)
        .find_map(|(point, normal)| {
            ((point.x - 4.0).abs() < 1e-4
                && (point.y - 4.0).abs() < 1e-4
                && (point.z - 2.0).abs() < 1e-4)
                .then_some(*normal)
        })
        .expect("missing far corner normal");
    assert!(
        corner_normal.x < -0.2 && corner_normal.y < -0.2 && corner_normal.z > 0.5,
        "boundary normal collapsed at spline corner: {corner_normal:?}"
    );
}

#[test]
fn wireframe_style_draws_isolines_instead_of_faces() {
    let mut doc = doc();
    doc.add_entity(EntityType::Solid3D(Box::new(solid_from(
        crate::entities::acis::primitives::build_sphere([0.0, 0.0, 0.0], 5.0),
    ))))
    .unwrap();
    let options = CompileOptions {
        solid_style: SolidStyle::Wireframe,
        ..CompileOptions::default()
    };
    let scene = compile(&doc, &options);
    assert!(scene.fills.is_empty());
    assert!(scene.strokes.len() > 6, "isolines {}", scene.strokes.len());
    assert!(scene.fallbacks.is_empty());
}

#[test]
fn wireframe_styles_do_not_fill_mesh_faces() {
    let mut doc = doc();
    let mut mesh = crate::entities::Mesh::new();
    mesh.vertices = vec![
        Vector3::new(0.0, 0.0, 0.0),
        Vector3::new(2.0, 0.0, 0.0),
        Vector3::new(2.0, 2.0, 1.0),
        Vector3::new(0.0, 2.0, 1.0),
    ];
    mesh.faces.push(crate::entities::MeshFace::quad(0, 1, 2, 3));
    doc.add_entity(EntityType::Mesh(Box::new(mesh))).unwrap();
    let scene = compile(&doc, &CompileOptions::default());
    assert!(scene.fills.is_empty(), "2D wireframe must not fill faces");
    assert!(!scene.strokes.is_empty(), "2D wireframe must draw edges");
}

#[test]
fn shaded_style_draws_no_facet_edges() {
    let mut doc = doc();
    let mut mesh = crate::entities::Mesh::new();
    mesh.vertices = vec![
        Vector3::new(0.0, 0.0, 0.0),
        Vector3::new(2.0, 0.0, 0.0),
        Vector3::new(2.0, 2.0, 1.0),
        Vector3::new(0.0, 2.0, 1.0),
    ];
    mesh.faces.push(crate::entities::MeshFace::quad(0, 1, 2, 3));
    doc.add_entity(EntityType::Mesh(Box::new(mesh))).unwrap();
    let options = CompileOptions {
        visual_style: VisualStyleRequest::Standard(StandardVisualStyle::GouraudShaded),
        ..CompileOptions::default()
    };
    let scene = compile(&doc, &options);
    assert_eq!(scene.fills.len(), 1);
    assert!(scene.strokes.is_empty(), "plain shaded style has no edges");
}

#[test]
fn hidden_style_uses_background_faces_as_occluders() {
    let mut doc = doc();
    let mut mesh = crate::entities::Mesh::new();
    mesh.vertices = vec![
        Vector3::new(0.0, 0.0, 0.0),
        Vector3::new(2.0, 0.0, 0.0),
        Vector3::new(2.0, 2.0, 1.0),
        Vector3::new(0.0, 2.0, 1.0),
    ];
    mesh.faces.push(crate::entities::MeshFace::quad(0, 1, 2, 3));
    doc.add_entity(EntityType::Mesh(Box::new(mesh))).unwrap();
    let options = CompileOptions {
        visual_style: VisualStyleRequest::Standard(StandardVisualStyle::Hidden),
        ..CompileOptions::default()
    };
    let scene = compile(&doc, &options);
    assert_eq!(scene.fills.len(), 1);
    assert!(
        scene.fills[0].background,
        "hidden faces paint the background"
    );
    assert_eq!(scene.fills[0].lighting, LightingModel::None);
    assert!(!scene.strokes.is_empty(), "hidden style keeps facet edges");
}

#[test]
fn mesh_and_light_have_dedicated_pictures() {
    let mut doc = doc();
    let mut mesh = crate::entities::Mesh::new();
    mesh.common.color = Color::RED;
    mesh.vertices = vec![
        Vector3::new(0.0, 0.0, 0.0),
        Vector3::new(2.0, 0.0, 0.0),
        Vector3::new(2.0, 2.0, 1.0),
        Vector3::new(0.0, 2.0, 1.0),
    ];
    mesh.faces.push(crate::entities::MeshFace::quad(0, 1, 2, 3));
    doc.add_entity(EntityType::Mesh(Box::new(mesh))).unwrap();
    let mut light = crate::entities::Light::new();
    light.position = Vector3::new(5.0, 5.0, 5.0);
    light.target = Vector3::new(0.0, 0.0, 0.0);
    doc.add_entity(EntityType::Light(Box::new(light))).unwrap();
    let options = CompileOptions {
        visual_style: VisualStyleRequest::Standard(StandardVisualStyle::GouraudShadedWithEdges),
        ..CompileOptions::default()
    };
    let scene = compile(&doc, &options);
    assert!(scene.fallbacks.is_empty());
    assert!(!super::FALLBACK_KINDS
        .iter()
        .any(|kind| { matches!(*kind, "Mesh" | "Light" | "Solid3D" | "Camera") }));
    assert_eq!(scene.fills[0].triangles.len(), 6);
    assert!(scene.fills[0]
        .normals
        .iter()
        .any(|normal| normal.z.abs() > 0.2));
    assert!(scene.strokes.len() >= 4);
}

#[cfg(feature = "gpu")]
#[test]
fn closer_face_wins_the_depth_test() {
    let mut doc = doc();
    let mut near = crate::entities::Mesh::new();
    near.common.color = Color::RED;
    near.vertices = vec![
        Vector3::new(-8.0, -8.0, 4.0),
        Vector3::new(8.0, -8.0, 4.0),
        Vector3::new(8.0, 8.0, 4.0),
        Vector3::new(-8.0, 8.0, 4.0),
    ];
    near.faces.push(crate::entities::MeshFace::quad(0, 1, 2, 3));
    let mut far = crate::entities::Mesh::new();
    far.common.color = Color::from_index(5);
    far.vertices = vec![
        Vector3::new(-8.0, -8.0, 0.0),
        Vector3::new(8.0, -8.0, 0.0),
        Vector3::new(8.0, 8.0, 0.0),
        Vector3::new(-8.0, 8.0, 0.0),
    ];
    far.faces.push(crate::entities::MeshFace::quad(0, 1, 2, 3));
    doc.add_entity(EntityType::Mesh(Box::new(near))).unwrap();
    doc.add_entity(EntityType::Mesh(Box::new(far))).unwrap();
    let options = CompileOptions {
        visual_style: VisualStyleRequest::Standard(StandardVisualStyle::GouraudShaded),
        ..CompileOptions::default()
    };
    let image = match pollster::block_on(super::render_rgba(
        &doc,
        &View {
            target: Vector3::ZERO,
            height: 20.0,
            ..View::default()
        },
        48,
        48,
        &options,
    )) {
        Err(super::RenderError::NoAdapter) => return,
        Err(error) => panic!("{error}"),
        Ok(image) => image,
    };
    let center = ((24 * image.width + 24) * 4) as usize;
    let pixel = &image.pixels[center..center + 3];
    assert!(
        pixel[0] > pixel[2] + 40,
        "the higher face should cover the lower one, pixel {pixel:?}"
    );
}

#[test]
fn arc_text_characters_follow_the_circle() {
    let anchors = compile::arc_anchors(
        Vector3::ZERO,
        10.0,
        0.0,
        &[std::f64::consts::PI * 5.0, std::f64::consts::PI * 5.0],
        false,
    );
    assert_eq!(anchors.len(), 2);
    assert!((anchors[0].position.x - 10.0 * (std::f64::consts::FRAC_PI_4).cos()).abs() < 1e-6);
    assert!((anchors[0].position.y - 10.0 * (std::f64::consts::FRAC_PI_4).sin()).abs() < 1e-6);
    assert!((anchors[1].position.y - anchors[0].position.x).abs() < 1e-5);
}

#[cfg(feature = "render")]
#[test]
fn a_bmp_image_keeps_its_pixel_and_its_frame() {
    let dir = std::env::temp_dir().join(format!("acadrust-image-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("swatch.bmp");
    let mut bytes = vec![0u8; 54 + 4];
    bytes[0..2].copy_from_slice(b"BM");
    bytes[2..6].copy_from_slice(&58u32.to_le_bytes());
    bytes[10..14].copy_from_slice(&54u32.to_le_bytes());
    bytes[14..18].copy_from_slice(&40u32.to_le_bytes());
    bytes[18..22].copy_from_slice(&1u32.to_le_bytes());
    bytes[22..26].copy_from_slice(&1u32.to_le_bytes());
    bytes[26..28].copy_from_slice(&1u16.to_le_bytes());
    bytes[28..30].copy_from_slice(&24u16.to_le_bytes());
    bytes[54] = 0;
    bytes[55] = 0;
    bytes[56] = 255;
    std::fs::write(&path, &bytes).unwrap();
    let mut doc = doc();
    let image = crate::entities::RasterImage::with_size(
        path.to_str().unwrap(),
        Vector3::ZERO,
        1.0,
        1.0,
        8.0,
        4.0,
    );
    doc.add_entity(EntityType::RasterImage(Box::new(image))).unwrap();
    let mut options = CompileOptions::default();
    options.resource_dirs.push(dir.clone());
    let scene = compile(&doc, &options);
    assert!(scene.fallbacks.is_empty());
    assert_eq!(scene.pictures.len(), 1);
    assert_eq!(&scene.pictures[0].rgba[0..3], &[255, 0, 0]);
    assert!((scene.pictures[0].triangles[1].x - 8.0).abs() < 1e-6);
    let absent = crate::entities::RasterImage::new("missing-photo.png", Vector3::ZERO, 4.0, 4.0);
    let mut bare = CadDocument::new();
    bare.add_entity(EntityType::RasterImage(Box::new(absent))).unwrap();
    let missing_scene = compile(&bare, &CompileOptions::default());
    assert!(missing_scene.pictures.is_empty());
    assert!(missing_scene
        .skipped
        .iter()
        .any(|entry| entry.reason.contains("was not found")));
    assert!(!missing_scene.strokes.is_empty());
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn pdf_underlay_draws_the_page_line_in_paper_coordinates() {
    let dir = std::env::temp_dir().join(format!("acadrust-pdf-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("sheet.pdf");
    std::fs::write(
        &path,
        b"%PDF-1.4\n\
1 0 obj << /Type /Catalog /Pages 2 0 R >> endobj\n\
2 0 obj << /Type /Pages /Kids [3 0 R] /Count 1 >> endobj\n\
3 0 obj << /Type /Page /Parent 2 0 R /MediaBox [0 0 200 100] /Contents 4 0 R >> endobj\n\
4 0 obj << /Length 28 >> stream\n\
10 10 m 40 10 l S\n\
endstream\n\
endobj\n\
trailer << /Root 1 0 R >>\n",
    )
    .unwrap();
    let mut doc = doc();
    let mut definition = crate::entities::UnderlayDefinition::pdf(path.to_str().unwrap(), "1");
    definition.handle = doc.allocate_handle();
    let handle = definition.handle;
    doc.objects.insert(
        handle,
        ObjectType::UnderlayDefinition(definition),
    );
    let mut underlay = crate::entities::Underlay::pdf();
    underlay.definition_handle = handle;
    underlay.insertion_point = Vector3::new(5.0, 6.0, 0.0);
    // 72 points of a page are one unit at scale 1.
    underlay.x_scale = 72.0;
    underlay.y_scale = 72.0;
    doc.add_entity(EntityType::Underlay(Box::new(underlay))).unwrap();
    let mut options = CompileOptions::default();
    options.resource_dirs.push(dir.clone());
    let scene = compile(&doc, &options);
    assert!(scene.fallbacks.is_empty());
    let line = scene
        .strokes
        .iter()
        .find(|stroke| stroke.points.len() == 2)
        .expect("pdf line");
    assert!((line.points[0].x - 15.0).abs() < 1e-4 && (line.points[0].y - 16.0).abs() < 1e-4);
    assert!((line.points[1].x - 45.0).abs() < 1e-4 && (line.points[1].y - 16.0).abs() < 1e-4);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn geo_marker_draws_its_circle() {
    let mut doc = doc();
    doc.add_entity(EntityType::Extended(Box::new(
        ExtendedEntity {
            common: EntityCommon::default(),
            data: ExtendedEntityData::GeoPositionMarker(
                crate::entities::GeoPositionMarkerData {
                    class_version: 0,
                    position: Vector3::new(3.0, 4.0, 0.0),
                    radius: 2.0,
                    notes: String::new(),
                    landing_gap: 0.0,
                    mtext_visible: false,
                    text_alignment: 0,
                    enable_frame_text: false,
                    embedded_mtext: None,
                },
            ),
        },
    )))
    .unwrap();
    let scene = compile(&doc, &CompileOptions::default());
    assert!(scene.fallbacks.is_empty());
    assert!(scene.strokes[0].points.len() > 8);
    assert!(scene.strokes[0]
        .points
        .iter()
        .any(|point| { ((point.x - 5.0).abs() < 1e-4) && ((point.y - 4.0).abs() < 1e-4) }));
}

#[test]
fn dwf_line_is_placed_at_the_underlay_insertion() {
    let dir = std::env::temp_dir().join(format!("acadrust-dwf-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("sheet.dwf");
    std::fs::write(&path, b"(DWF V06.00)\n(Line 1,2 4,2)\n").unwrap();
    let mut doc = doc();
    let mut definition = crate::entities::UnderlayDefinition::dwf(path.to_str().unwrap(), "");
    definition.handle = doc.allocate_handle();
    let handle = definition.handle;
    doc.objects.insert(
        handle,
        ObjectType::UnderlayDefinition(definition),
    );
    let mut underlay = crate::entities::Underlay::dwf();
    underlay.definition_handle = handle;
    underlay.insertion_point = Vector3::new(10.0, 20.0, 0.0);
    doc.add_entity(EntityType::Underlay(Box::new(underlay))).unwrap();
    let mut options = CompileOptions::default();
    options.resource_dirs.push(dir.clone());
    let scene = compile(&doc, &options);
    assert!(scene.fallbacks.is_empty());
    let line = scene
        .strokes
        .iter()
        .find(|stroke| stroke.points.len() == 2)
        .expect("dwf line");
    assert!((line.points[0].x - 11.0).abs() < 1e-6 && (line.points[0].y - 22.0).abs() < 1e-6);
    assert!((line.points[1].x - 14.0).abs() < 1e-6 && (line.points[1].y - 22.0).abs() < 1e-6);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn point_cloud_draws_its_stored_extents() {
    let mut doc = doc();
    doc.add_entity(EntityType::Extended(Box::new(
        ExtendedEntity {
            common: EntityCommon::default(),
            data: ExtendedEntityData::PointCloud(
                crate::entities::PointCloudData {
                    class_version: 0,
                    origin: Vector3::ZERO,
                    saved_filename: String::new(),
                    source_files: Vec::new(),
                    extents_min: Vector3::new(1.0, 2.0, 3.0),
                    extents_max: Vector3::new(4.0, 5.0, 6.0),
                    point_count: 0,
                    ucs_name: String::new(),
                    ucs_origin: Vector3::ZERO,
                    ucs_x_direction: Vector3::UNIT_X,
                    ucs_y_direction: Vector3::UNIT_Y,
                    ucs_z_direction: Vector3::UNIT_Z,
                    definition_handle: Handle::NULL,
                    reactor_handle: Handle::NULL,
                    show_intensity: false,
                    intensity_scheme: 0,
                    minimum_intensity: 0.0,
                    maximum_intensity: 0.0,
                    low_intensity_threshold: 0.0,
                    high_intensity_threshold: 0.0,
                    show_clipping: false,
                    clippings: Vec::new(),
                },
            ),
        },
    )))
    .unwrap();
    let scene = compile(&doc, &CompileOptions::default());
    assert!(scene.fallbacks.is_empty());
    assert_eq!(scene.strokes.len(), 12);
    assert!(scene.strokes.iter().any(|stroke| {
        stroke.points.contains(&Vector3::new(1.0, 2.0, 3.0))
            && stroke.points.contains(&Vector3::new(4.0, 2.0, 3.0))
    }));
}

#[test]
fn coordination_model_draws_the_definition_box() {
    let mut doc = doc();
    let mut definition = crate::objects::ClassObject::new(
        crate::objects::ClassObjectData::NavisworksModelDefinition(
            crate::objects::NavisworksModelDefinition {
                extents_min: Vector3::ZERO,
                extents_max: Vector3::new(2.0, 2.0, 2.0),
                ..crate::objects::NavisworksModelDefinition::default()
            },
        ),
    );
    definition.handle = doc.allocate_handle();
    let handle = definition.handle;
    doc.objects
        .insert(handle, ObjectType::ClassObject(definition));
    doc.add_entity(EntityType::Extended(Box::new(
        ExtendedEntity {
            common: EntityCommon::default(),
            data: ExtendedEntityData::CoordinationModel(
                crate::entities::CoordinationModelData {
                    flags: 0,
                    definition_handle: handle,
                    transform: [
                        1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0,
                        1.0,
                    ],
                    unit_factor: 1.0,
                },
            ),
        },
    )))
    .unwrap();
    let scene = compile(&doc, &CompileOptions::default());
    assert!(scene.fallbacks.is_empty());
    assert!(scene
        .strokes
        .iter()
        .any(|stroke| stroke.points.contains(&Vector3::new(2.0, 2.0, 2.0))));
}

#[test]
#[cfg(feature = "arch")]
fn arch_profile_and_proxy_polyline_are_dedicated() {
    let mut doc = doc();
    doc.add_entity(EntityType::Extended(Box::new(
        ExtendedEntity {
            common: EntityCommon::default(),
            data: ExtendedEntityData::Arch(crate::classes::ToolsetEntity {
                dxf_name: "AEC_WALL".to_string(),
                cpp_class_name: String::new(),
                profiles: vec![vec![Vector3::ZERO, Vector3::new(4.0, 0.0, 0.0)]],
                dwg_type_code: 0,
                dwg_handle_bits: 0,
                dwg_source_version: None,
                raw_dwg_data: None,
                raw_dxf_codes: None,
                fields: Vec::new(),
                preview: Vec::new(),
            }),
        },
    )))
    .unwrap();
    let mut payload = Vec::new();
    payload.extend_from_slice(&2u32.to_le_bytes());
    for value in [0.0_f64, 1.0, 0.0, 6.0, 1.0, 0.0] {
        payload.extend_from_slice(&value.to_le_bytes());
    }
    let graphics = crate::entities::ProxyGraphics {
        records: vec![crate::entities::ProxyGraphicRecord::Unknown {
            record_type: 6,
            data: payload,
        }],
    };
    let mut unknown = crate::entities::UnknownEntity::new("CUSTOM");
    unknown.common.graphic_data = graphics.encode();
    doc.add_entity(EntityType::Unknown(Box::new(unknown))).unwrap();
    let scene = compile(&doc, &CompileOptions::default());
    assert!(scene.fallbacks.is_empty());
    assert!(scene.strokes.iter().any(|stroke| {
        stroke.points.first() == Some(&Vector3::ZERO)
            && stroke.points.last() == Some(&Vector3::new(4.0, 0.0, 0.0))
    }));
    assert!(scene.strokes.iter().any(|stroke| {
        stroke.points.first() == Some(&Vector3::new(0.0, 1.0, 0.0))
            && stroke.points.last() == Some(&Vector3::new(6.0, 1.0, 0.0))
    }));
}

#[cfg(feature = "arch")]
#[test]
fn constructed_aec_door_draws_the_opening_and_leaf() {
    let doc = crate::classes::aec::arch::door(900.0, 2100.0, None).expect("door");
    let scene = compile(&doc, &CompileOptions::default());
    assert!(scene.fallbacks.is_empty());
    assert!(scene.strokes.len() >= 9);
    let (min, max) = scene.bounds_min_max().expect("bounds");
    assert!(max.z >= 2100.0 - 1e-6);
    assert!(max.x - min.x >= 900.0);
}

#[cfg(feature = "arch")]
#[test]
fn constructed_aec_window_draws_the_frame_and_glazing() {
    let doc = crate::classes::aec::arch::window(1200.0, 1500.0, None).expect("window");
    let scene = compile(&doc, &CompileOptions::default());
    assert!(scene.fallbacks.is_empty());
    assert!(scene.strokes.len() >= 8);
    let (_, max) = scene.bounds_min_max().expect("bounds");
    assert!(max.z >= 1500.0 - 1e-6);
}

/// Sphere corner blends of 0.3 to 0.7 mm in real lift models came out as
/// 2 600 to 3 700 folded triangles each at an export tolerance of 0.1 mm:
/// the trimmed-sphere path caps any tolerance at 0.1 % of the radius. That
/// cap protects the renderer's derived tolerance; an explicitly requested
/// chord tolerance must apply as given, so a coarser request yields fewer
/// facets while the cap stays on the sphere and keeps its area.
#[test]
fn explicit_chord_tolerance_applies_to_trimmed_spheres() {
    use crate::entities::acis::Sense;
    let rings = vec![vec![sphere_latitude(2.4, false)]];
    let sat = sphere_face_with_trims(&rings, Sense::Forward);
    // 0.004 is 0.1 % of the radius: the old cap made every request this fine.
    let fine = super::tess::tessellate_with_tolerance(&sat, Some(0.004));
    // Coarse, yet inside the 0.03 sag that `sphere_mesh_area_and_centroid`
    // allows for this sphere.
    let coarse = super::tess::tessellate_with_tolerance(&sat, Some(0.025));
    let (fine_count, coarse_count) = (fine.triangles.len() / 3, coarse.triangles.len() / 3);
    assert!(
        coarse_count * 3 < fine_count,
        "tolerance 0.025 gave {coarse_count} triangles, 0.004 gave {fine_count}"
    );
    let (area, _) = sphere_mesh_area_and_centroid(&coarse, false);
    let expected = std::f64::consts::TAU * 4.0 * (4.0 - 2.4);
    assert!(
        (area - expected).abs() < expected * 0.02,
        "cap area {area}, expected {expected}"
    );
}

/// Y range of the strokes a table draws, under a table style flowing `flow`.
fn table_strokes_y(flow: crate::objects::TableFlowDirection) -> (f64, f64) {
    use crate::entities::Table;
    use crate::objects::TableStyle;

    let mut doc = doc();
    let mut style = TableStyle::new("FLOW");
    style.handle = doc.allocate_handle();
    style.flow_direction = flow;
    let style_handle = style.handle;
    doc.objects
        .insert(style_handle, ObjectType::TableStyle(Box::new(style)));
    let mut table = Table::new(Vector3::new(0.0, 100.0, 0.0), 2, 2);
    table.set_uniform_row_height(5.0);
    table.set_uniform_column_width(10.0);
    table.table_style_handle = Some(style_handle);
    doc.add_entity(EntityType::Table(Box::new(table))).unwrap();

    let scene = compile(&doc, &CompileOptions::default());
    assert!(!scene.strokes.is_empty());
    let ys = scene
        .strokes
        .iter()
        .flat_map(|s| s.points.iter().map(|p| p.y));
    ys.fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), y| {
        (lo.min(y), hi.max(y))
    })
}

#[test]
fn a_table_draws_its_rows_down_from_its_insertion_point() {
    let (lo, hi) = table_strokes_y(crate::objects::TableFlowDirection::Down);
    assert!(
        (lo - 90.0).abs() < 1e-9 && (hi - 100.0).abs() < 1e-9,
        "{lo}..{hi}"
    );
}

#[test]
fn a_table_whose_style_flows_up_draws_its_rows_up() {
    let (lo, hi) = table_strokes_y(crate::objects::TableFlowDirection::Up);
    assert!(
        (lo - 100.0).abs() < 1e-9 && (hi - 110.0).abs() < 1e-9,
        "{lo}..{hi}"
    );
}

/// Every entity of `scene`'s primitives, as `(source handle, order)` over all
/// four lists.
fn orders_by_source(scene: &super::Scene) -> Vec<(Handle, u32)> {
    let mut all: Vec<(Handle, u32)> = Vec::new();
    all.extend(scene.strokes.iter().map(|p| (p.source.handle, p.order)));
    all.extend(scene.fills.iter().map(|p| (p.source.handle, p.order)));
    all.extend(scene.glyphs.iter().map(|p| (p.source.handle, p.order)));
    all.extend(scene.pictures.iter().map(|p| (p.source.handle, p.order)));
    all
}

#[test]
fn order_follows_entity_emission_across_primitive_kinds() {
    let mut doc = doc();
    let first = doc
        .add_entity(EntityType::Line(Line::from_coords(
            0.0, 0.0, 0.0, 4.0, 0.0, 0.0,
        )))
        .unwrap();
    let mask = doc
        .add_entity(EntityType::Wipeout(Box::new(crate::entities::Wipeout::rectangular(
            Vector3::new(1.0, -1.0, 0.0),
            2.0,
            2.0,
        ))))
        .unwrap();
    let second = doc
        .add_entity(EntityType::Line(Line::from_coords(
            0.0, 1.0, 0.0, 4.0, 1.0, 0.0,
        )))
        .unwrap();
    let text = doc
        .add_entity(EntityType::Text(
            Box::new(Text::with_value("A", Vector3::ZERO).with_height(2.0)),
        ))
        .unwrap();
    let scene = compile(&doc, &CompileOptions::default());
    let orders = orders_by_source(&scene);
    let order_of = |handle: Handle| {
        let found: Vec<u32> = orders
            .iter()
            .filter(|(source, _)| *source == handle)
            .map(|(_, order)| *order)
            .collect();
        assert!(!found.is_empty(), "no primitive for {handle:?}");
        assert!(
            found.iter().all(|order| *order == found[0]),
            "one entity, several ranks: {found:?}"
        );
        found[0]
    };
    assert!(!scene.fills.is_empty(), "the wipeout draws a fill");
    let ranks = [first, mask, second, text].map(order_of);
    assert!(
        ranks.windows(2).all(|pair| pair[0] < pair[1]),
        "ranks must grow in emission order: {ranks:?}"
    );
}

#[test]
fn every_primitive_of_a_mixed_drawing_has_a_rank() {
    let mut doc = doc();
    doc.add_entity(EntityType::Line(Line::from_coords(
        0.0, 0.0, 0.0, 4.0, 0.0, 0.0,
    )))
    .unwrap();
    add_dashed(&mut doc);
    let mut dashed = Circle::from_coords(0.0, 0.0, 0.0, 3.0);
    dashed.common.linetype = "DASHED".to_string();
    doc.add_entity(EntityType::Circle(dashed)).unwrap();
    doc.add_entity(EntityType::Wipeout(Box::new(crate::entities::Wipeout::rectangular(
        Vector3::ZERO,
        2.0,
        2.0,
    ))))
    .unwrap();
    doc.add_entity(EntityType::Text(
        Box::new(Text::with_value("A", Vector3::ZERO).with_height(2.0)),
    ))
    .unwrap();
    let mut wide = LwPolyline::new();
    wide.vertices = vec![
        LwVertex::new(Vector2::new(0.0, 5.0)),
        LwVertex::new(Vector2::new(4.0, 5.0)),
    ];
    wide.constant_width = 0.5;
    doc.add_entity(EntityType::LwPolyline(wide)).unwrap();
    doc.add_entity(EntityType::Point(Point::new())).unwrap();
    let scene = compile(&doc, &CompileOptions::default());
    assert!(scene.strokes.len() > 3 && !scene.fills.is_empty());
    assert!(
        orders_by_source(&scene).iter().all(|(_, order)| *order > 0),
        "a primitive was left without a rank"
    );
    // A sheet with a model viewport goes through the clip and the viewport frame.
    doc.add_entity_to_layout(
        EntityType::Viewport(Box::new(model_window(Vector3::ZERO, 4.0, 4.0, 4.0))),
        "Layout1",
    )
    .unwrap();
    let sheet = compile(&doc, &layout("Layout1"));
    assert!(!sheet.strokes.is_empty());
    assert!(
        orders_by_source(&sheet).iter().all(|(_, order)| *order > 0),
        "a sheet primitive was left without a rank"
    );
}

#[test]
fn insert_children_get_their_own_order() {
    let mut doc = doc();
    let mut record = BlockRecord::new("PAIR");
    let block = doc.allocate_handle();
    record.set_handle(block);
    doc.block_records.add(record).unwrap();
    let mut a = Line::from_coords(0.0, 0.0, 0.0, 1.0, 0.0, 0.0);
    a.common.owner_handle = block;
    let a = doc.add_entity(EntityType::Line(a)).unwrap();
    let mut b = Line::from_coords(0.0, 1.0, 0.0, 1.0, 1.0, 0.0);
    b.common.owner_handle = block;
    let b = doc.add_entity(EntityType::Line(b)).unwrap();
    doc.add_entity(EntityType::Insert(Box::new(Insert::new("PAIR", Vector3::ZERO))))
        .unwrap();
    let scene = compile(&doc, &CompileOptions::default());
    let rank = |handle: Handle| {
        scene
            .strokes
            .iter()
            .find(|stroke| stroke.source.handle == handle)
            .expect("child stroke")
            .order
    };
    let (first, second) = (rank(a), rank(b));
    assert!(first > 0);
    assert_eq!(second, first + 1, "children take consecutive ranks");
}

#[test]
fn viewport_clip_keeps_order() {
    let mut doc = doc();
    let circle = doc
        .add_entity(EntityType::Circle(Circle::from_coords(0.0, 0.0, 0.0, 2.5)))
        .unwrap();
    let window = doc
        .add_entity_to_layout(
        EntityType::Viewport(Box::new(model_window(Vector3::ZERO, 4.0, 4.0, 4.0))),
            "Layout1",
        )
        .unwrap();
    let scene = compile(&doc, &layout("Layout1"));
    let pieces: Vec<u32> = scene
        .strokes
        .iter()
        .filter(|stroke| stroke.source.handle == circle)
        .map(|stroke| stroke.order)
        .collect();
    assert!(pieces.len() > 1, "the window cuts the circle in pieces");
    assert!(pieces[0] > 0);
    // The rank is the circle's own, and the border, drawn last, ranks after it.
    let border = scene
        .strokes
        .iter()
        .filter(|stroke| stroke.source.handle == window)
        .map(|stroke| stroke.order)
        .collect::<Vec<_>>();
    assert!(!border.is_empty(), "the viewport border is drawn");
    assert!(
        border.iter().all(|rank| pieces.iter().all(|piece| rank > piece)),
        "border {border:?} must rank after content {pieces:?}"
    );
    assert!(
        pieces.iter().all(|order| *order == pieces[0]),
        "pieces of one stroke keep its rank: {pieces:?}"
    );
}

fn single_rank(scene: &super::Scene, handle: Handle) -> usize {
    let mut ranks: Vec<u32> = orders_by_source(scene)
        .into_iter()
        .filter(|(source, _)| *source == handle)
        .map(|(_, order)| order)
        .collect();
    assert!(ranks.len() > 1, "expected several primitives, got {ranks:?}");
    ranks.sort_unstable();
    ranks.dedup();
    ranks.len()
}

#[test]
fn a_multiline_mtext_has_one_rank() {
    let mut doc = doc();
    let text = MText::with_value(r"first\Psecond", Vector3::ZERO).with_height(2.0);
    let handle = doc.add_entity(EntityType::MText(Box::new(text))).unwrap();
    let scene = compile(&doc, &CompileOptions::default());
    assert_eq!(single_rank(&scene, handle), 1);
}

#[test]
fn a_multileader_with_text_has_one_rank() {
    let mut doc = doc();
    let leader = crate::entities::MultiLeader::with_text(
        "note",
        Vector3::new(10.0, 5.0, 0.0),
        vec![Vector3::ZERO, Vector3::new(8.0, 4.0, 0.0)],
    );
    let handle = doc
        .add_entity(EntityType::MultiLeader(Box::new(leader)))
        .unwrap();
    let scene = compile(&doc, &CompileOptions::default());
    assert_eq!(single_rank(&scene, handle), 1);
}

fn without_curve_samples() -> CompileOptions {
    CompileOptions {
        curve_samples: false,
        ..CompileOptions::default()
    }
}

/// A stroke compiled without chord samples carries the start of each curve
/// and the end of the last one.
fn assert_curve_ends_only(stroke: &super::Stroke) {
    assert!(!stroke.curves.is_empty());
    assert_eq!(stroke.points.len(), stroke.curves.len() + 1, "{stroke:?}");
    for (point, curve) in stroke.points.iter().zip(&stroke.curves) {
        let start = super::curves::sample_curve(curve, 1)[0];
        assert!((*point - start).length() < 1e-9, "{point:?} vs {start:?}");
    }
    let last = *super::curves::sample_curve(stroke.curves.last().unwrap(), 1)
        .last()
        .unwrap();
    assert!((*stroke.points.last().unwrap() - last).length() < 1e-9);
}

#[test]
fn without_curve_samples_a_circle_keeps_two_points() {
    let mut doc = doc();
    doc.add_entity(EntityType::Circle(Circle::from_coords(0.0, 0.0, 0.0, 5.0)))
        .unwrap();
    let scene = compile(&doc, &without_curve_samples());
    assert_eq!(scene.strokes.len(), 1);
    assert_eq!(scene.strokes[0].curves.len(), 1);
    assert_eq!(scene.strokes[0].points.len(), 2);
    assert_curve_ends_only(&scene.strokes[0]);
}

#[test]
fn without_curve_samples_a_polyline_keeps_its_vertices() {
    let mut doc = doc();
    let mut poly = LwPolyline::new();
    poly.vertices = vec![
        LwVertex::with_bulge(Vector2::new(0.0, 0.0), 1.0),
        LwVertex::new(Vector2::new(10.0, 0.0)),
        LwVertex::new(Vector2::new(10.0, 10.0)),
    ];
    doc.add_entity(EntityType::LwPolyline(poly)).unwrap();
    let scene = compile(&doc, &without_curve_samples());
    assert_eq!(scene.strokes.len(), 1);
    let stroke = &scene.strokes[0];
    let expected = [
        Vector3::new(0.0, 0.0, 0.0),
        Vector3::new(10.0, 0.0, 0.0),
        Vector3::new(10.0, 10.0, 0.0),
    ];
    assert_eq!(stroke.points.len(), expected.len(), "{:?}", stroke.points);
    for (point, vertex) in stroke.points.iter().zip(expected) {
        assert!((*point - vertex).length() < 1e-9, "{point:?} vs {vertex:?}");
    }
    assert_curve_ends_only(stroke);
}

#[test]
fn without_curve_samples_dashes_keep_their_ends() {
    let mut doc = doc();
    add_dashed(&mut doc);
    let mut circle = Circle::from_coords(0.0, 0.0, 0.0, 5.0);
    circle.common.linetype = "DASHED".to_string();
    doc.add_entity(EntityType::Circle(circle)).unwrap();
    let scene = compile(&doc, &without_curve_samples());
    let dashes: Vec<_> = scene
        .strokes
        .iter()
        .filter(|stroke| !stroke.curves.is_empty())
        .collect();
    assert!(dashes.len() > 2, "expected several dashes");
    for dash in dashes {
        assert_curve_ends_only(dash);
    }
    let vertices: usize = scene.strokes.iter().map(|stroke| stroke.points.len()).sum();
    assert_eq!(scene.dash_vertices, vertices);
}

#[test]
fn without_curve_samples_viewport_clip_pieces_keep_their_ends() {
    let mut doc = doc();
    doc.add_entity(EntityType::Circle(Circle::from_coords(0.0, 0.0, 0.0, 2.5)))
        .unwrap();
    doc.add_entity_to_layout(
        EntityType::Viewport(Box::new(model_window(Vector3::ZERO, 4.0, 4.0, 4.0))),
        "Layout1",
    )
    .unwrap();
    let options = CompileOptions {
        curve_samples: false,
        ..layout("Layout1")
    };
    let scene = compile(&doc, &options);
    let pieces: Vec<_> = scene
        .strokes
        .iter()
        .filter(|stroke| !stroke.curves.is_empty())
        .collect();
    assert!(pieces.len() >= 4, "the window cuts the circle in four arcs");
    for piece in pieces {
        assert_curve_ends_only(piece);
    }
}

#[test]
fn curve_bounds_cover_the_whole_arc() {
    let curve = Curve::Elliptic {
        center: Vector3::ZERO,
        u: Vector3::UNIT_X,
        v: Vector3::UNIT_Y,
        start: 10f64.to_radians(),
        sweep: 160f64.to_radians(),
    };
    let (min, max) = super::curve_bounds(&curve);
    assert!((max.y - 1.0).abs() < 1e-12, "{max:?}");
    assert!((min.y - 10f64.to_radians().sin()).abs() < 1e-12, "{min:?}");
    assert!((max.x - 10f64.to_radians().cos()).abs() < 1e-12, "{max:?}");
    assert!((min.x + 10f64.to_radians().cos()).abs() < 1e-12, "{min:?}");
    assert!(min.z.abs() < 1e-12 && max.z.abs() < 1e-12);

    // A clockwise sweep through the bottom of the circle.
    let curve = Curve::Elliptic {
        center: Vector3::new(1.0, 2.0, 3.0),
        u: Vector3::new(2.0, 0.0, 0.0),
        v: Vector3::new(0.0, 2.0, 0.0),
        start: 0.0,
        sweep: -FRAC_PI_2 * 2.0,
    };
    let (min, max) = super::curve_bounds(&curve);
    assert!((min.y - 0.0).abs() < 1e-12 && (max.y - 2.0).abs() < 1e-12);
    assert!((min.x + 1.0).abs() < 1e-12 && (max.x - 3.0).abs() < 1e-12);
    assert!((min.z - 3.0).abs() < 1e-12 && (max.z - 3.0).abs() < 1e-12);

    let line = Curve::Line {
        start: Vector3::new(4.0, -1.0, 0.0),
        end: Vector3::new(-2.0, 5.0, 1.0),
    };
    let (min, max) = super::curve_bounds(&line);
    assert_eq!(min, Vector3::new(-2.0, -1.0, 0.0));
    assert_eq!(max, Vector3::new(4.0, 5.0, 1.0));
}

fn rational_cubic_point(points: [Vector3; 4], weights: [f64; 4], t: f64) -> Vector3 {
    let s = 1.0 - t;
    let basis = [s * s * s, 3.0 * s * s * t, 3.0 * s * t * t, t * t * t];
    let mut sum = Vector3::ZERO;
    let mut weight = 0.0;
    for index in 0..4 {
        sum = sum + points[index] * (basis[index] * weights[index]);
        weight += basis[index] * weights[index];
    }
    sum * (1.0 / weight)
}

fn assert_cubic_inside_its_bounds(points: [Vector3; 4], weights: [f64; 4]) {
    let curve = Curve::Cubic {
        p0: points[0],
        p1: points[1],
        p2: points[2],
        p3: points[3],
        weights,
    };
    let (min, max) = super::curve_bounds(&curve);
    for step in 0..1000 {
        let point = rational_cubic_point(points, weights, step as f64 / 999.0);
        if !(point.x.is_finite() && point.y.is_finite() && point.z.is_finite()) {
            continue;
        }
        let slack = 1e-9 * (1.0 + point.length());
        assert!(
            point.x >= min.x - slack && point.y >= min.y - slack && point.z >= min.z - slack,
            "{point:?} below {min:?}"
        );
        assert!(
            point.x <= max.x + slack && point.y <= max.y + slack && point.z <= max.z + slack,
            "{point:?} above {max:?}"
        );
    }
}

#[test]
fn curve_bounds_contain_a_rational_cubic() {
    let points = [
        Vector3::new(0.0, 0.0, 0.0),
        Vector3::new(1.0, 4.0, 2.0),
        Vector3::new(5.0, -3.0, -1.0),
        Vector3::new(6.0, 1.0, 0.5),
    ];
    assert_cubic_inside_its_bounds(points, [1.0, 3.0, 0.5, 1.0]);
}

#[test]
fn curve_bounds_sample_a_cubic_with_a_non_positive_weight() {
    let points = [
        Vector3::new(0.0, 0.0, 0.0),
        Vector3::new(1.0, 4.0, 2.0),
        Vector3::new(5.0, -3.0, -1.0),
        Vector3::new(6.0, 1.0, 0.5),
    ];
    let weights = [1.0, -0.2, 0.5, 1.0];
    let (min, max) = super::curve_bounds(&Curve::Cubic {
        p0: points[0],
        p1: points[1],
        p2: points[2],
        p3: points[3],
        weights,
    });
    // The box is that of 64 evaluated samples: the ends are in it, the
    // control points need not be.
    for t in [0.0, 1.0] {
        let point = rational_cubic_point(points, weights, t);
        assert!(point.x >= min.x - 1e-9 && point.x <= max.x + 1e-9);
        assert!(point.y >= min.y - 1e-9 && point.y <= max.y + 1e-9);
    }
    assert!(min.x.is_finite() && max.x.is_finite());
}

#[test]
fn scene_bounds_include_curve_extents() {
    let mut doc = doc();
    doc.add_entity(EntityType::Circle(Circle::from_coords(0.0, 0.0, 0.0, 5.0)))
        .unwrap();
    let scene = compile(&doc, &without_curve_samples());
    let (min, max) = scene.bounds_min_max().expect("bounds");
    assert!(
        (min.x + 5.0).abs() < 1e-9 && (max.x - 5.0).abs() < 1e-9,
        "{min:?} {max:?}"
    );
    assert!(
        (min.y + 5.0).abs() < 1e-9 && (max.y - 5.0).abs() < 1e-9,
        "{min:?} {max:?}"
    );
}

#[test]
fn curve_samples_default_is_unchanged() {
    assert!(CompileOptions::default().curve_samples);
    let mut doc = doc();
    doc.add_entity(EntityType::Circle(Circle::from_coords(0.0, 0.0, 0.0, 5.0)))
        .unwrap();
    let scene = compile(&doc, &CompileOptions::default());
    assert_eq!(scene.strokes.len(), 1);
    // 10° steps over a full turn.
    assert_eq!(scene.strokes[0].points.len(), 37);
    assert_eq!(scene.strokes[0].curves.len(), 1);
}

fn points_box(scene: &super::Scene) -> (Vector3, Vector3) {
    let mut min = Vector3::new(f64::INFINITY, f64::INFINITY, f64::INFINITY);
    let mut max = Vector3::new(f64::NEG_INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
    for point in scene.strokes.iter().flat_map(|stroke| &stroke.points) {
        min = Vector3::new(min.x.min(point.x), min.y.min(point.y), min.z.min(point.z));
        max = Vector3::new(max.x.max(point.x), max.y.max(point.y), max.z.max(point.z));
    }
    (min, max)
}

fn arc_and_spline() -> CadDocument {
    let mut doc = doc();
    doc.add_entity(EntityType::Arc(Arc::from_center_radius_angles(
        Vector3::new(20.0, 0.0, 0.0),
        5.0,
        0.3,
        2.0,
    )))
    .unwrap();
    // The control points reach y = 4, the curve stays below.
    doc.add_entity(EntityType::Spline(Box::new(Spline::from_control_points(
        3,
        vec![
            Vector3::new(0.0, 3.0, 0.0),
            Vector3::new(1.0, 4.0, 0.0),
            Vector3::new(2.0, 3.0, 0.0),
            Vector3::new(3.0, 4.0, 0.0),
        ],
    ))))
    .unwrap();
    doc
}

#[test]
fn default_scene_bounds_are_the_bounds_of_the_points() {
    let scene = compile(&arc_and_spline(), &CompileOptions::default());
    assert!(scene.strokes.iter().all(|stroke| !stroke.curves.is_empty()));
    assert_eq!(scene.bounds_min_max(), Some(points_box(&scene)));
}

#[test]
fn without_curve_samples_scene_bounds_cover_the_curves() {
    let scene = compile(&arc_and_spline(), &without_curve_samples());
    let (mut min, mut max) = points_box(&scene);
    for curve in scene.strokes.iter().flat_map(|stroke| &stroke.curves) {
        let (low, high) = super::curve_bounds(curve);
        min = Vector3::new(min.x.min(low.x), min.y.min(low.y), min.z.min(low.z));
        max = Vector3::new(max.x.max(high.x), max.y.max(high.y), max.z.max(high.z));
    }
    assert_eq!(scene.bounds_min_max(), Some((min, max)));
    // The top of the arc (radius 5 around (20, 0), through 90°) is between
    // its ends.
    assert!((max.y - 5.0).abs() < 1e-9, "{max:?}");
    assert!(points_box(&scene).1.y < 5.0 - 1e-3);
}

#[test]
fn curve_bounds_of_a_full_or_longer_sweep_is_the_whole_ellipse() {
    for sweep in [std::f64::consts::TAU, -std::f64::consts::TAU, 7.0] {
        let curve = Curve::Elliptic {
            center: Vector3::new(1.0, 1.0, 0.0),
            u: Vector3::new(3.0, 0.0, 0.0),
            v: Vector3::new(0.0, 2.0, 0.0),
            start: 0.4,
            sweep,
        };
        let (min, max) = super::curve_bounds(&curve);
        assert!(
            (min.x + 2.0).abs() < 1e-12 && (max.x - 4.0).abs() < 1e-12,
            "{sweep}"
        );
        assert!(
            (min.y + 1.0).abs() < 1e-12 && (max.y - 3.0).abs() < 1e-12,
            "{sweep}"
        );
    }
}

#[test]
fn curve_bounds_accept_start_angles_outside_one_turn() {
    // 10°..170° shifted by whole turns: same arc, same box.
    for turns in [-2.0, -1.0, 1.0, 3.0] {
        let curve = Curve::Elliptic {
            center: Vector3::ZERO,
            u: Vector3::UNIT_X,
            v: Vector3::UNIT_Y,
            start: 10f64.to_radians() + turns * std::f64::consts::TAU,
            sweep: 160f64.to_radians(),
        };
        let (min, max) = super::curve_bounds(&curve);
        assert!((max.y - 1.0).abs() < 1e-12, "{turns}: {max:?}");
        assert!(
            (min.y - 10f64.to_radians().sin()).abs() < 1e-9,
            "{turns}: {min:?}"
        );
        assert!(
            (max.x - 10f64.to_radians().cos()).abs() < 1e-9,
            "{turns}: {max:?}"
        );
        assert!(
            (min.x + 10f64.to_radians().cos()).abs() < 1e-9,
            "{turns}: {min:?}"
        );
    }
}

// `LinetypeMode::Pattern`: a patterned curve stays one stroke that carries a
// description of its dashes, and `pattern_runs` rebuilds the runs the `Cut`
// mode emits as separate strokes.

fn pattern_mode() -> CompileOptions {
    CompileOptions {
        linetype_mode: super::LinetypeMode::Pattern,
        ..CompileOptions::default()
    }
}

fn add_linetype(doc: &mut CadDocument, name: &str, elements: Vec<LineTypeElement>) {
    let mut linetype = LineType::new(name);
    linetype.pattern_length = elements.iter().map(|element| element.length.abs()).sum();
    linetype.elements = elements;
    doc.line_types.add(linetype).unwrap();
}

/// Dash, gap, dot, gap: every kind of run.
fn add_dash_dot(doc: &mut CadDocument) {
    add_linetype(
        doc,
        "DASHDOT",
        vec![
            LineTypeElement::dash(0.5),
            LineTypeElement::space(0.25),
            LineTypeElement::dot(),
            LineTypeElement::space(0.25),
        ],
    );
}

/// The runs of a patterned stroke along its own arc length, from
/// `pattern_runs`. A dot is a run whose start and end are equal.
fn pattern_spans(scene: &super::Scene, stroke: &super::Stroke) -> Vec<(f64, f64)> {
    let pattern = stroke.pattern.as_deref().expect("a patterned stroke");
    let length = if stroke.curves.is_empty() {
        super::dash::polyline_length(&stroke.points)
    } else {
        super::curves::path_length(&stroke.curves)
    };
    super::pattern_runs(
        length,
        &scene.patterns[pattern.pattern as usize],
        pattern.stretch,
        pattern.phase,
    )
    .into_iter()
    .map(|run| match run {
        super::Run::Dash { start, end } => (start, end),
        super::Run::Dot { at } => (at, at),
    })
    .collect()
}

/// Arc length of `point` along the polyline `points`, the first position at or
/// after `from` (a closed polyline passes its first vertex twice).
fn locate_on_polyline(points: &[Vector3], point: Vector3, from: f64) -> f64 {
    let mut origin = 0.0;
    let mut best: Option<f64> = None;
    for pair in points.windows(2) {
        let delta = pair[1] - pair[0];
        let length = delta.length();
        let along = ((point - pair[0]).dot(&delta) / length).clamp(0.0, length);
        let foot = pair[0] + delta * (along / length);
        if (foot - point).length() < 1e-9 && origin + along >= from - 1e-9 {
            best = Some(best.map_or(origin + along, |found: f64| found.min(origin + along)));
        }
        origin += length;
    }
    best.unwrap_or_else(|| panic!("{point:?} is not on the polyline after {from}"))
}

/// The runs of the `Cut` strokes of `handle` along the polyline `points`. A
/// dash that `Cut` split at a vertex is joined back into one run.
fn cut_spans(scene: &super::Scene, handle: Handle, points: &[Vector3]) -> Vec<(f64, f64)> {
    let mut spans: Vec<(f64, f64, bool)> = Vec::new();
    for stroke in scene
        .strokes
        .iter()
        .filter(|stroke| stroke.source.handle == handle)
    {
        let from = spans.last().map_or(0.0, |span| span.1);
        let start = locate_on_polyline(points, stroke.points[0], from);
        let end = locate_on_polyline(points, *stroke.points.last().unwrap(), start);
        match spans.last_mut() {
            Some(last) if !stroke.dot && !last.2 && (last.1 - start).abs() < 1e-9 => last.1 = end,
            _ => spans.push((start, end, stroke.dot)),
        }
    }
    spans
        .into_iter()
        .map(|(start, end, _)| (start, end))
        .collect()
}

fn assert_same_spans(pattern: &[(f64, f64)], cut: &[(f64, f64)]) {
    assert_spans_near(pattern, cut, 1e-9);
}

fn assert_spans_near(actual: &[(f64, f64)], expected: &[(f64, f64)], tolerance: f64) {
    assert_eq!(
        actual.len(),
        expected.len(),
        "runs {actual:?}\nexpected {expected:?}"
    );
    for (index, (left, right)) in actual.iter().zip(expected).enumerate() {
        assert!(
            (left.0 - right.0).abs() < tolerance && (left.1 - right.1).abs() < tolerance,
            "run {index}: {left:?}, expected {right:?}\nruns {actual:?}"
        );
    }
}

#[test]
fn pattern_mode_keeps_a_dashed_line_whole() {
    let mut doc = doc();
    doc.line_types.add(LineType::dashed()).unwrap();
    for y in [0.0, 5.0] {
        let mut line = Line::from_coords(0.0, y, 0.0, 40.0, y, 0.0);
        line.common.linetype = "DASHED".to_string();
        doc.add_entity(EntityType::Line(line)).unwrap();
    }
    let scene = compile(&doc, &pattern_mode());
    assert_eq!(scene.strokes.len(), 2, "one stroke per line");
    assert_eq!(scene.dash_vertices, 0);
    assert_eq!(scene.patterns, vec![vec![0.5, -0.25]], "one shared pattern");
    for stroke in &scene.strokes {
        assert_eq!(stroke.points.len(), 2);
        assert!(!stroke.dot);
        let pattern = stroke.pattern.as_deref().expect("pattern");
        assert_eq!(pattern.pattern, 0);
        // The pattern keeps its lengths. 53 repeats of 0.75 fit in 40 and
        // leave 0.25: an eighth at each end, where the first dash of 0.5
        // stands with its middle. It starts 0.125 before the line.
        assert!((pattern.stretch - 1.0).abs() < 1e-12);
        assert!((pattern.phase - 0.125).abs() < 1e-12);
    }
    let cut = compile(&doc, &CompileOptions::default());
    assert!(cut.strokes.len() > 2);
    assert!(cut.patterns.is_empty());
    assert!(cut.strokes.iter().all(|stroke| stroke.pattern.is_none()));
}

#[test]
fn linetypes_off_draws_no_pattern_in_pattern_mode() {
    let mut doc = doc();
    doc.line_types.add(LineType::dashed()).unwrap();
    let mut line = Line::from_coords(0.0, 0.0, 0.0, 40.0, 0.0, 0.0);
    line.common.linetype = "DASHED".to_string();
    doc.add_entity(EntityType::Line(line)).unwrap();
    let options = CompileOptions {
        linetypes: Some(false),
        ..pattern_mode()
    };
    let scene = compile(&doc, &options);
    assert_eq!(scene.strokes.len(), 1);
    assert!(scene.strokes.iter().all(|stroke| stroke.pattern.is_none()));
    assert!(scene.patterns.is_empty());
}

/// `(start, end)` of each run, a dot as an empty span.
fn run_spans(runs: Vec<super::Run>) -> Vec<(f64, f64)> {
    runs.into_iter()
        .map(|run| match run {
            super::Run::Dash { start, end } => (start, end),
            super::Run::Dot { at } => (at, at),
        })
        .collect()
}

/// A closed curve: whole repeats, stretched to go round it.
#[test]
fn pattern_runs_reproduce_fit_runs_on_a_closed_curve() {
    let cases: [(f64, &[f64]); 5] = [
        (41.3, &[0.5, -0.25, 0.0, -0.25]),
        (10.0, &[0.0, -1.0]),
        (10.0, &[-1.0, 0.0]),
        (7.7, &[1.0]),
        (3.0, &[2.0, -0.5, 0.0, -0.5, 1.0, -1.0]),
    ];
    for (length, elements) in cases {
        let super::dash::Fit::Closed { stretch, repeats } =
            super::dash::fit(length, elements, true)
        else {
            panic!("{length} {elements:?} is not fitted");
        };
        let period: f64 = elements.iter().map(|element| element.abs()).sum();
        assert!((stretch * repeats as f64 * period - length).abs() < 1e-9);
        assert_same_spans(
            &run_spans(super::pattern_runs(length, elements, stretch, 0.0)),
            &run_spans(super::dash::fit_runs(length, elements, true)),
        );
    }
}

/// An open curve (AutoCAD's alignment A): the pattern keeps its lengths, as
/// many repeats as fit are centred, both ends stand in a dash of at least
/// half the first one, lengthened where the leftover asks for it, and a curve
/// shorter than a repeat is continuous.
#[test]
fn an_open_curve_starts_and_ends_with_a_dash() {
    let spans =
        |length: f64, elements: &[f64]| run_spans(super::dash::fit_runs(length, elements, false));
    // Dash 1, gap 1 on 4: one repeat fits twice; the leftover is nothing, so
    // each end keeps half a dash.
    assert_same_spans(
        &spans(4.0, &[1.0, -1.0]),
        &[(0.0, 0.5), (1.5, 2.5), (3.5, 4.0)],
    );
    // On 5 the leftover of 1 lengthens both end dashes by a half.
    assert_same_spans(
        &spans(5.0, &[1.0, -1.0]),
        &[(0.0, 1.0), (2.0, 3.0), (4.0, 5.0)],
    );
    // On 5.8 the end dashes are 1.4 long: longer than the pattern's own.
    assert_same_spans(
        &spans(5.8, &[1.0, -1.0]),
        &[(0.0, 1.4), (2.4, 3.4), (4.4, 5.8)],
    );
    // Shorter than one repeat: continuous.
    assert_same_spans(&spans(1.9, &[1.0, -1.0]), &[(0.0, 1.9)]);
    // Dots: a short dash at each end, as AutoCAD draws a dotted line.
    assert_same_spans(
        &spans(2.5, &[0.0, -1.0]),
        &[
            (0.0, 0.25),
            (0.25, 0.25),
            (1.25, 1.25),
            (2.25, 2.25),
            (2.25, 2.5),
        ],
    );
    // An exact fit of dots puts one on each end.
    assert_same_spans(
        &spans(2.0, &[0.0, -1.0]),
        &[(0.0, 0.0), (1.0, 1.0), (2.0, 2.0)],
    );
    // Dash, gap, dot, gap: the dash-dot of a centre line.
    assert_same_spans(
        &spans(4.0, &[1.0, -0.25, 0.0, -0.25]),
        &[
            (0.0, 1.0),
            (1.25, 1.25),
            (1.5, 2.5),
            (2.75, 2.75),
            (3.0, 4.0),
        ],
    );
}

#[test]
fn pattern_runs_match_cut_strokes() {
    let mut doc = doc();
    add_dash_dot(&mut doc);
    let mut line = Line::from_coords(1.0, 2.0, 0.0, 30.0, 31.0, 0.0);
    line.common.linetype = "DASHDOT".to_string();
    let handle = doc.add_entity(EntityType::Line(line)).unwrap();
    let points = [Vector3::new(1.0, 2.0, 0.0), Vector3::new(30.0, 31.0, 0.0)];

    let scene = compile(&doc, &pattern_mode());
    assert_eq!(scene.strokes.len(), 1);
    let cut = compile(&doc, &CompileOptions::default());
    assert!(cut.strokes.iter().any(|stroke| stroke.dot));
    assert_same_spans(
        &pattern_spans(&scene, &scene.strokes[0]),
        &cut_spans(&cut, handle, &points),
    );
}

#[test]
fn closed_polyline_pattern_phase_is_continuous() {
    let mut doc = doc();
    add_dash_dot(&mut doc);
    let mut poly = LwPolyline::new();
    poly.is_closed = true;
    // Linetype generation on: the pattern runs round the whole loop. Without
    // it each side is fitted, and emitted, on its own.
    poly.plinegen = true;
    poly.vertices = [(0.0, 0.0), (10.3, 0.0), (10.3, 6.1), (0.0, 6.1)]
        .into_iter()
        .map(|(x, y)| LwVertex::new(Vector2::new(x, y)))
        .collect();
    poly.common.linetype = "DASHDOT".to_string();
    let handle = doc.add_entity(EntityType::LwPolyline(poly)).unwrap();

    let scene = compile(&doc, &pattern_mode());
    assert_eq!(scene.strokes.len(), 1);
    let stroke = &scene.strokes[0];
    // A loop has no ends: 33 repeats of 1 are stretched to its 32.8.
    let pattern = stroke.pattern.as_deref().expect("a patterned stroke");
    assert!((pattern.stretch - 32.8 / 33.0).abs() < 1e-12);
    assert!(pattern.phase.abs() < 1e-12);
    assert_eq!(
        stroke.points.first(),
        stroke.points.last(),
        "closing segment included"
    );
    let cut = compile(&doc, &CompileOptions::default());
    let spans = pattern_spans(&scene, stroke);
    assert!(
        spans.last().unwrap().1 > 2.0 * (10.3 + 6.1) - 1.0,
        "runs reach the closing segment"
    );
    assert_same_spans(&spans, &cut_spans(&cut, handle, &stroke.points));
}

#[test]
fn dense_or_degenerate_pattern_stays_continuous() {
    let mut doc = doc();
    add_dashed(&mut doc);
    // Period 0.01 over 1000 units: past `MAX_PATTERN_REPEATS`.
    doc.header.linetype_scale = 0.005;
    let mut dense = Line::from_coords(0.0, 0.0, 0.0, 1_000.0, 0.0, 0.0);
    dense.common.linetype = "DASHED".to_string();
    doc.add_entity(EntityType::Line(dense)).unwrap();
    add_linetype(
        &mut doc,
        "TINY",
        vec![LineTypeElement::dash(1e-14), LineTypeElement::space(1e-14)],
    );
    let mut tiny = Line::from_coords(0.0, 5.0, 0.0, 10.0, 5.0, 0.0);
    tiny.common.linetype = "TINY".to_string();
    doc.add_entity(EntityType::Line(tiny)).unwrap();

    let scene = compile(&doc, &pattern_mode());
    let cut = compile(&doc, &CompileOptions::default());
    assert_eq!(scene.strokes.len(), 2);
    assert_eq!(scene.strokes, cut.strokes, "drawn exactly as in Cut mode");
    assert!(scene.patterns.is_empty());
}

#[test]
fn complex_linetype_is_still_cut_in_pattern_mode() {
    let dir = std::env::temp_dir().join("acadrust-render-pattern-complex");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("mini.shp"),
        "*0,4,TEST\n6,2,0,0\n*65,12,A\n1,8,(4,6),8,(4,-6),2,8,(2,0),0\n",
    )
    .unwrap();
    let mut doc = doc();
    doc.text_styles.get_mut("Standard").unwrap().font_file = "mini".to_string();
    let mut gap = LineTypeElement::space(4.0);
    gap.complex = Some(crate::tables::LineTypeComplexData {
        content: crate::tables::LineTypeComplexContent::Text {
            text: "A".to_string(),
        },
        scale: 6.0,
        ..crate::tables::LineTypeComplexData::default()
    });
    add_linetype(&mut doc, "GAS", vec![LineTypeElement::dash(4.0), gap]);
    let mut line = Line::from_coords(0.0, 0.0, 0.0, 24.0, 0.0, 0.0);
    line.common.linetype = "GAS".to_string();
    let handle = doc.add_entity(EntityType::Line(line)).unwrap();

    let mut cut_options = CompileOptions::default();
    cut_options.font_dirs.push(dir.clone());
    let mut pattern_options = pattern_mode();
    pattern_options.font_dirs.push(dir);
    let scene = compile(&doc, &pattern_options);
    let cut = compile(&doc, &cut_options);
    let dashes = scene
        .strokes
        .iter()
        .filter(|stroke| stroke.source.handle == handle && stroke.points.iter().all(|p| p.y == 0.0))
        .count();
    // Three repeats of 8 cover the 24: half a dash at each end and two whole
    // ones between.
    assert_eq!(dashes, 4, "the dashes are still cut");
    assert_eq!(scene.strokes, cut.strokes);
    assert!(scene.patterns.is_empty());
}

/// Point at arc length `distance` along a stroke.
fn stroke_point(stroke: &super::Stroke, distance: f64) -> Vector3 {
    if stroke.curves.is_empty() {
        let start = stroke.points[0];
        let end = stroke.points[1];
        start + (end - start) * (distance / (end - start).length())
    } else {
        super::curves::point_at_distance(&stroke.curves, distance).unwrap()
    }
}

/// End points of the runs of every stroke of `handle` in `Pattern` mode (the
/// runs of a patterned stroke, a solid stroke or a dot as it is), against
/// the end points of its `Cut` strokes, in either order (a clip may turn a
/// piece of curve around), to `tolerance`. On both sides a run that starts
/// where the one before it ended continues it: a lengthened end dash and the
/// dash it touches, or a dash cut at a vertex or at a clip boundary.
fn assert_same_end_points(
    pattern: &super::Scene,
    cut: &super::Scene,
    handle: Handle,
    tolerance: f64,
) {
    let near = |a: Vector3, b: Vector3| (a - b).length() < tolerance;
    let joined = |runs: Vec<(Vector3, Vector3, bool)>| -> Vec<(Vector3, Vector3)> {
        let mut out: Vec<(Vector3, Vector3, bool)> = Vec::new();
        for run in runs {
            match out.last_mut() {
                Some(last) if !run.2 && !last.2 && near(last.1, run.0) => last.1 = run.1,
                _ => out.push(run),
            }
        }
        out.into_iter()
            .map(|(start, end, _)| (start, end))
            .collect()
    };
    let whole =
        |stroke: &super::Stroke| (stroke.points[0], *stroke.points.last().unwrap(), stroke.dot);
    let mut runs = Vec::new();
    for stroke in pattern
        .strokes
        .iter()
        .filter(|stroke| stroke.source.handle == handle)
    {
        if stroke.pattern.is_none() {
            runs.push(whole(stroke));
            continue;
        }
        for (start, end) in pattern_spans(pattern, stroke) {
            runs.push((
                stroke_point(stroke, start),
                stroke_point(stroke, end),
                start == end,
            ));
        }
    }
    let expected = joined(runs);
    let actual = joined(
        cut.strokes
            .iter()
            .filter(|stroke| stroke.source.handle == handle)
            .map(whole)
            .collect(),
    );
    assert!(!expected.is_empty());
    assert_eq!(
        expected.len(),
        actual.len(),
        "pattern {expected:?}\ncut {actual:?}"
    );
    for (start, end) in &expected {
        assert!(
            actual
                .iter()
                .any(|(from, to)| (near(*start, *from) && near(*end, *to))
                    || (near(*start, *to) && near(*end, *from))),
            "no Cut stroke from {start:?} to {end:?}"
        );
    }
}

#[test]
fn viewport_clip_keeps_each_piece_phase() {
    let mut doc = doc();
    doc.line_types.add(LineType::dashed()).unwrap();
    // Crosses the 4 x 4 window twice, so each crossing starts at its own phase.
    let mut poly = LwPolyline::new();
    poly.vertices = [(-5.0, -1.0), (5.0, -1.0), (5.0, 1.3), (-5.0, 1.3)]
        .into_iter()
        .map(|(x, y)| LwVertex::new(Vector2::new(x, y)))
        .collect();
    poly.common.linetype = "DASHED".to_string();
    let polyline = doc.add_entity(EntityType::LwPolyline(poly)).unwrap();
    // Four arcs of it fall inside the window.
    let mut circle = Circle::from_center_radius(Vector3::ZERO, 2.5);
    circle.common.linetype = "DASHED".to_string();
    let circle = doc.add_entity(EntityType::Circle(circle)).unwrap();
    // A negative bulge: a clockwise arc, whose parameter decreases.
    let mut bulged = LwPolyline::new();
    bulged.vertices = vec![
        LwVertex::new(Vector2::new(-3.0, 1.0)),
        LwVertex::new(Vector2::new(3.0, -1.0)),
    ];
    bulged.vertices[0].bulge = -0.4;
    bulged.common.linetype = "DASHED".to_string();
    let arc = doc.add_entity(EntityType::LwPolyline(bulged)).unwrap();
    let mut spline = Spline::from_control_points(
        3,
        vec![
            Vector3::new(-4.0, -1.5, 0.0),
            Vector3::new(-1.0, 3.0, 0.0),
            Vector3::new(1.0, -3.0, 0.0),
            Vector3::new(4.0, 1.5, 0.0),
        ],
    );
    spline.common.linetype = "DASHED".to_string();
    let spline = doc.add_entity(EntityType::Spline(Box::new(spline))).unwrap();
    doc.add_entity_to_layout(
        EntityType::Viewport(Box::new(model_window(Vector3::ZERO, 4.0, 4.0, 4.0))),
        "Layout1",
    )
    .unwrap();

    let cut = compile(&doc, &layout("Layout1"));
    let scene = compile(
        &doc,
        &CompileOptions {
            linetype_mode: super::LinetypeMode::Pattern,
            ..layout("Layout1")
        },
    );
    for handle in [polyline, circle, arc] {
        let pieces: Vec<_> = scene
            .strokes
            .iter()
            .filter(|stroke| stroke.source.handle == handle)
            .collect();
        assert!(!pieces.is_empty());
        assert!(pieces.iter().all(|piece| piece.pattern.is_some()));
        assert!(pieces
            .iter()
            .any(|piece| piece.pattern.as_deref().unwrap().phase > 0.0));
        for piece in &pieces {
            let pattern = piece.pattern.as_deref().unwrap();
            let period: f64 = scene.patterns[pattern.pattern as usize]
                .iter()
                .map(|element| element.abs())
                .sum();
            assert!(
                (0.0..period * pattern.stretch).contains(&pattern.phase),
                "phase {} outside one period",
                pattern.phase
            );
        }
        // A point at an arc length along an elliptic curve is found by a
        // 24-step bisection of the parameter over the curve's sweep: `Cut`
        // places its dashes on the whole circle, the pattern on the shorter
        // clipped piece, so they agree to that bisection only.
        let tolerance = if handle == polyline { 1e-9 } else { 2e-6 };
        assert_same_end_points(&scene, &cut, handle, tolerance);
    }
    // A clipped cubic comes out in many short pieces (the clip bisects it near
    // the window edges), which `Cut` splits its dashes at too: rather than
    // matching dashes, check that each piece starts where the previous one
    // ended along the curve. Cubic arc lengths are 16-chord estimates, taken
    // here over different parameter ranges, so they agree to about 1e-3 of the
    // length of the curve.
    let pieces: Vec<_> = scene
        .strokes
        .iter()
        .filter(|stroke| stroke.source.handle == spline)
        .collect();
    let period = 0.75 * pieces[0].pattern.as_deref().unwrap().stretch;
    assert!(
        pieces[0].pattern.as_deref().unwrap().phase > 0.0,
        "the spline enters the window after its start"
    );
    let mut joined = 0;
    for pair in pieces.windows(2) {
        let phase = pair[1].pattern.as_deref().unwrap().phase;
        assert!(
            (0.0..period).contains(&phase),
            "phase {phase} outside one period"
        );
        let end = *pair[0].points.last().unwrap();
        if (end - pair[1].points[0]).length() < 1e-9 {
            let length = super::curves::path_length(&pair[0].curves);
            let expected = pair[0].pattern.as_deref().unwrap().phase + length;
            // Both are reduced to one period.
            let apart = (phase - expected).rem_euclid(period);
            assert!(
                apart.min(period - apart) < 1e-2,
                "phase {phase}, expected {expected} modulo {period}"
            );
            joined += 1;
        }
    }
    assert!(joined > 0);
}

#[test]
fn curve_pattern_matches_cut() {
    let mut doc = doc();
    add_dash_dot(&mut doc);
    let mut arc = Arc::from_center_radius_angles(Vector3::new(1.0, 1.0, 0.0), 7.3, 0.2, 4.4);
    arc.common.linetype = "DASHDOT".to_string();
    let arc = doc.add_entity(EntityType::Arc(arc)).unwrap();
    let mut spline = Spline::from_control_points(
        3,
        vec![
            Vector3::new(0.0, 20.0, 0.0),
            Vector3::new(4.0, 26.0, 0.0),
            Vector3::new(9.0, 17.0, 0.0),
            Vector3::new(13.0, 24.0, 0.0),
            Vector3::new(18.0, 21.0, 0.0),
        ],
    );
    spline.common.linetype = "DASHDOT".to_string();
    let spline = doc.add_entity(EntityType::Spline(Box::new(spline))).unwrap();

    let scene = compile(&doc, &pattern_mode());
    let cut = compile(&doc, &CompileOptions::default());
    for handle in [arc, spline] {
        let strokes: Vec<_> = scene
            .strokes
            .iter()
            .filter(|stroke| stroke.source.handle == handle)
            .collect();
        // One stroke carries the pattern; where the end dashes are lengthened
        // a solid stroke stands before and after it.
        let patterned = strokes
            .iter()
            .filter(|stroke| stroke.pattern.is_some())
            .count();
        assert_eq!(patterned, 1);
        assert!(
            strokes.len() == 1 || strokes.len() == 3,
            "{}",
            strokes.len()
        );
        assert!(
            strokes.iter().all(|stroke| !stroke.curves.is_empty()),
            "analytic curves kept"
        );
        assert!(cut
            .strokes
            .iter()
            .any(|stroke| stroke.source.handle == handle && stroke.dot));
        // A point at an arc length along a curve is found by a 24-step
        // bisection of its parameter. The patterned stroke is a piece cut out
        // of the curve (one bisection for its start, one for the run in it),
        // a `Cut` dash is cut from the whole curve (a third): each is good to
        // 2^-25 of the 30.66, so they agree to 3e-6.
        assert_same_end_points(&scene, &cut, handle, 3e-6);
    }
    // The arc is 30.66 long: 30 repeats of 1 leave 0.33 at each end, 0.08
    // more than half of the first dash of 0.5 takes.
    let arc_strokes: Vec<_> = scene
        .strokes
        .iter()
        .filter(|stroke| stroke.source.handle == arc)
        .collect();
    assert_eq!(arc_strokes.len(), 3);
    for end in [arc_strokes[0], arc_strokes[2]] {
        assert!(end.pattern.is_none());
        assert!((super::curves::path_length(&end.curves) - 0.08).abs() < 1e-6);
    }
}


#[test]
fn pattern_mode_strokes_and_clipped_pieces_keep_their_source_order() {
    let mut doc = doc();
    doc.line_types.add(LineType::dashed()).unwrap();
    let first = doc
        .add_entity(EntityType::Line(Line::from_coords(
            0.0, 0.0, 0.0, 4.0, 0.0, 0.0,
        )))
        .unwrap();
    // Crosses the 4 x 4 window twice, so the viewport cuts it into pieces.
    let mut poly = LwPolyline::new();
    poly.vertices = [(-5.0, -1.0), (5.0, -1.0), (5.0, 1.3), (-5.0, 1.3)]
        .into_iter()
        .map(|(x, y)| LwVertex::new(Vector2::new(x, y)))
        .collect();
    poly.common.linetype = "DASHED".to_string();
    let dashed = doc.add_entity(EntityType::LwPolyline(poly)).unwrap();
    let mut line = Line::from_coords(-5.0, 0.5, 0.0, 5.0, 0.5, 0.0);
    line.common.linetype = "DASHED".to_string();
    let dashed_line = doc.add_entity(EntityType::Line(line)).unwrap();
    doc.add_entity_to_layout(
        EntityType::Viewport(Box::new(model_window(Vector3::ZERO, 4.0, 4.0, 4.0))),
        "Layout1",
    )
    .unwrap();
    let scene = compile(
        &doc,
        &CompileOptions {
            linetype_mode: super::LinetypeMode::Pattern,
            ..layout("Layout1")
        },
    );
    let ranks = |handle: Handle| -> Vec<u32> {
        let mut found: Vec<u32> = scene
            .strokes
            .iter()
            .filter(|stroke| stroke.source.handle == handle)
            .map(|stroke| stroke.order)
            .collect();
        found.dedup();
        found
    };
    for handle in [first, dashed, dashed_line] {
        let found = ranks(handle);
        assert!(!found.is_empty());
        assert!(found.iter().all(|order| *order > 0), "{found:?}");
    }
    // The viewport cut the polyline and the line into several patterned pieces
    // that all keep the rank of their source.
    for handle in [dashed, dashed_line] {
        let pieces = scene
            .strokes
            .iter()
            .filter(|stroke| stroke.source.handle == handle && stroke.pattern.is_some())
            .count();
        assert!(pieces >= 1);
        let found = ranks(handle);
        assert!(found.iter().all(|order| *order == found[0]), "{found:?}");
    }
    assert!(ranks(dashed)[0] > ranks(first)[0]);
    assert!(ranks(dashed_line)[0] > ranks(dashed)[0]);
}

// How a pattern lies on a curve. An open curve (AutoCAD's alignment A) starts
// and ends with a dash and keeps the pattern's lengths; a closed one carries
// whole repeats, stretched to go round it; a polyline without linetype
// generation is fitted segment by segment.

/// `(start, end)` of each stroke of `handle` (a dot is an empty span), where
/// `along` gives the arc length of a point of the curve.
fn spans_by(
    scene: &super::Scene,
    handle: Handle,
    along: impl Fn(Vector3) -> f64,
) -> Vec<(f64, f64)> {
    scene
        .strokes
        .iter()
        .filter(|stroke| stroke.source.handle == handle)
        .map(|stroke| {
            (
                along(stroke.points[0]),
                along(*stroke.points.last().unwrap()),
            )
        })
        .collect()
}

/// Arc length from the point at angle `from` to `point`, counter-clockwise
/// round the circle of `radius` about `center`.
fn round_circle(center: Vector3, radius: f64, from: f64, point: Vector3) -> f64 {
    let turn = std::f64::consts::TAU;
    let angle = ((point.y - center.y).atan2(point.x - center.x) - from).rem_euclid(turn);
    // The start itself, a rounding error before it.
    radius * if angle > turn - 1e-9 { 0.0 } else { angle }
}

fn dashed_line(doc: &mut CadDocument, linetype: &str, start: (f64, f64), length: f64) -> Handle {
    let mut line = Line::from_coords(start.0, start.1, 0.0, start.0 + length, start.1, 0.0);
    line.common.linetype = linetype.to_string();
    doc.add_entity(EntityType::Line(line)).unwrap()
}

#[test]
fn a_dashed_line_starts_and_ends_with_a_dash() {
    let mut doc = doc();
    add_dashed(&mut doc);
    let cut_ends = dashed_line(&mut doc, "DASHED", (0.0, 0.0), 4.6);
    let lengthened = dashed_line(&mut doc, "DASHED", (0.0, 1.0), 5.8);
    let short = dashed_line(&mut doc, "DASHED", (0.0, 2.0), 1.9);
    let scene = compile(&doc, &CompileOptions::default());
    let spans = |handle: Handle| spans_by(&scene, handle, |point| point.x);
    // Two repeats of dash 1, gap 1 leave 0.6: 0.3 at each end, where half of
    // the first dash would take 0.5. The end dashes are cut to 0.8, the dash
    // between keeps the pattern's length.
    assert_same_spans(&spans(cut_ends), &[(0.0, 0.8), (1.8, 2.8), (3.8, 4.6)]);
    // Two repeats leave 1.8: 0.9 at each end, 0.4 more than half a dash
    // takes. The end dashes are lengthened to 1.4, each one stroke.
    assert_same_spans(&spans(lengthened), &[(0.0, 1.4), (2.4, 3.4), (4.4, 5.8)]);
    // Shorter than one repeat: one continuous stroke.
    assert_same_spans(&spans(short), &[(0.0, 1.9)]);
}

#[test]
fn open_curves_fit_their_pattern_by_arc_length() {
    let turn = std::f64::consts::TAU;
    let mut doc = doc();
    add_dashed(&mut doc);
    // Radius 2 over 2.3 radians: 4.6 long, like the line with cut end dashes.
    let mut arc = Arc::from_center_radius_angles(Vector3::ZERO, 2.0, 0.0, 2.3);
    arc.common.linetype = "DASHED".to_string();
    let arc = doc.add_entity(EntityType::Arc(arc)).unwrap();
    // One bulged segment: half a circle of radius 2 under its chord, 2 pi long.
    let mut bulged = LwPolyline::new();
    bulged.vertices = vec![
        LwVertex::with_bulge(Vector2::new(10.0, 0.0), 1.0),
        LwVertex::new(Vector2::new(14.0, 0.0)),
    ];
    bulged.common.linetype = "DASHED".to_string();
    let bulged = doc.add_entity(EntityType::LwPolyline(bulged)).unwrap();
    let mut spline = Spline::from_control_points(
        3,
        vec![
            Vector3::new(0.0, 20.0, 0.0),
            Vector3::new(4.0, 26.0, 0.0),
            Vector3::new(9.0, 17.0, 0.0),
            Vector3::new(13.0, 24.0, 0.0),
            Vector3::new(18.0, 21.0, 0.0),
        ],
    );
    spline.common.linetype = "DASHED".to_string();
    let spline = doc.add_entity(EntityType::Spline(Box::new(spline))).unwrap();

    let scene = compile(&doc, &CompileOptions::default());
    // A point at an arc length is found by bisection, to 2^-25 of the curve.
    assert_spans_near(
        &spans_by(&scene, arc, |point| {
            round_circle(Vector3::ZERO, 2.0, 0.0, point)
        }),
        &[(0.0, 0.8), (1.8, 2.8), (3.8, 4.6)],
        1e-6,
    );
    // Three repeats leave 2 pi - 6: half of it at each end, less than half a
    // dash, so the first dash starts before the curve.
    let origin = (turn - 6.0) / 2.0 - 0.5;
    let center = Vector3::new(12.0, 0.0, 0.0);
    assert_spans_near(
        &spans_by(&scene, bulged, |point| {
            round_circle(center, 2.0, std::f64::consts::PI, point)
        }),
        &[
            (0.0, origin + 1.0),
            (origin + 2.0, origin + 3.0),
            (origin + 4.0, origin + 5.0),
            (origin + 6.0, turn),
        ],
        1e-6,
    );
    // The spline, by the length of its dashes: as many repeats as fit, each
    // dash between the ends as long as the pattern's, and the two end dashes
    // alike, half a dash plus half of what the repeats leave. The length of a
    // cubic is a 16-chord estimate, good to about 1e-3 of the curve.
    let solid = compile(
        &doc,
        &CompileOptions {
            linetypes: Some(false),
            ..CompileOptions::default()
        },
    );
    let whole: Vec<_> = solid
        .strokes
        .iter()
        .filter(|stroke| stroke.source.handle == spline)
        .collect();
    assert_eq!(whole.len(), 1);
    let length = super::curves::path_length(&whole[0].curves);
    let repeats = (length / 2.0).floor();
    let mut expected = vec![1.0; repeats as usize + 1];
    let end = (length - repeats * 2.0) / 2.0 + 0.5;
    expected[0] = end;
    expected[repeats as usize] = end;
    let dashes: Vec<f64> = scene
        .strokes
        .iter()
        .filter(|stroke| stroke.source.handle == spline)
        .map(|stroke| super::curves::path_length(&stroke.curves))
        .collect();
    assert_lengths(&dashes, &expected, 2e-3 * length, "spline dashes");
}

#[test]
fn closed_curves_keep_whole_stretched_repeats() {
    let mut doc = doc();
    add_dashed(&mut doc);
    let mut circle = Circle::from_center_radius(Vector3::ZERO, 1.6);
    circle.common.linetype = "DASHED".to_string();
    let circle = doc.add_entity(EntityType::Circle(circle)).unwrap();
    let corners = [(10.0, 0.0), (12.6, 0.0), (12.6, 2.6), (10.0, 2.6)];
    let mut square = LwPolyline::new();
    square.is_closed = true;
    square.plinegen = true;
    square.vertices = corners
        .into_iter()
        .map(|(x, y)| LwVertex::new(Vector2::new(x, y)))
        .collect();
    square.common.linetype = "DASHED".to_string();
    let square = doc.add_entity(EntityType::LwPolyline(square)).unwrap();

    let scene = compile(&doc, &CompileOptions::default());
    // 3.2 pi is 10.05: five repeats of 2, each stretched by a half percent.
    let stretch = 3.2 * std::f64::consts::PI / 10.0;
    let expected: Vec<(f64, f64)> = (0..5)
        .map(|repeat| {
            let start = f64::from(repeat) * 2.0 * stretch;
            (start, start + stretch)
        })
        .collect();
    assert_spans_near(
        &spans_by(&scene, circle, |point| {
            round_circle(Vector3::ZERO, 1.6, 0.0, point)
        }),
        &expected,
        1e-6,
    );
    // The square of 10.4 with linetype generation: five repeats of 2.08,
    // from its first vertex. The second dash turns the first corner.
    let ring: Vec<Vector3> = corners
        .into_iter()
        .chain([corners[0]])
        .map(|(x, y)| Vector3::new(x, y, 0.0))
        .collect();
    let expected: Vec<(f64, f64)> = (0..5)
        .map(|repeat| {
            let start = f64::from(repeat) * 2.08;
            (start, start + 1.04)
        })
        .collect();
    assert_same_spans(&cut_spans(&scene, square, &ring), &expected);
}

/// The polyline of segments 4.6, 1.5 and 5.8 long of the PLINEGEN tests.
const THREE_SEGMENTS: [(f64, f64); 4] = [(0.0, 0.0), (4.6, 0.0), (4.6, 1.5), (10.4, 1.5)];

/// Runs along [`THREE_SEGMENTS`] without linetype generation: the first
/// segment has its end dashes cut, the second is shorter than a repeat and
/// continuous, the third has its end dashes lengthened. Runs that meet at a
/// vertex are one here.
const SEGMENT_BY_SEGMENT: [(f64, f64); 5] =
    [(0.0, 0.8), (1.8, 2.8), (3.8, 7.5), (8.5, 9.5), (10.5, 11.9)];

/// Runs along [`THREE_SEGMENTS`] with linetype generation: five repeats on
/// the 11.9 leave 0.95 at each end, 0.45 more than half a dash takes.
const THROUGH_THE_VERTICES: [(f64, f64); 6] = [
    (0.0, 1.45),
    (2.45, 3.45),
    (4.45, 5.45),
    (6.45, 7.45),
    (8.45, 9.45),
    (10.45, 11.9),
];

fn three_segments() -> Vec<Vector3> {
    THREE_SEGMENTS
        .into_iter()
        .map(|(x, y)| Vector3::new(x, y, 0.0))
        .collect()
}

#[test]
fn lwpolyline_without_linetype_generation_is_fitted_segment_by_segment() {
    let mut doc = doc();
    add_dashed(&mut doc);
    let mut restarted = LwPolyline::new();
    restarted.vertices = THREE_SEGMENTS
        .into_iter()
        .map(|(x, y)| LwVertex::new(Vector2::new(x, y)))
        .collect();
    restarted.common.linetype = "DASHED".to_string();
    let mut generated = restarted.clone();
    generated.plinegen = true;
    let restarted = doc.add_entity(EntityType::LwPolyline(restarted)).unwrap();
    let generated = doc.add_entity(EntityType::LwPolyline(generated)).unwrap();

    let scene = compile(&doc, &CompileOptions::default());
    let along = three_segments();
    assert_same_spans(&cut_spans(&scene, restarted, &along), &SEGMENT_BY_SEGMENT);
    assert_same_spans(&cut_spans(&scene, generated, &along), &THROUGH_THE_VERTICES);
    // Three dashes on each long segment and the short one whole.
    let strokes = |handle: Handle| {
        scene
            .strokes
            .iter()
            .filter(|stroke| stroke.source.handle == handle)
            .count()
    };
    assert_eq!(strokes(restarted), 7);
}

#[test]
fn polyline2d_follows_its_linetype_generation_flag() {
    let mut doc = doc();
    add_dashed(&mut doc);
    let mut restarted = Polyline2D::new();
    restarted.vertices = three_segments().into_iter().map(Vertex2D::new).collect();
    restarted.common.linetype = "DASHED".to_string();
    let mut generated = restarted.clone();
    generated.flags = crate::entities::PolylineFlags::LINETYPE_CONTINUOUS;
    let restarted = doc.add_entity(EntityType::Polyline2D(Box::new(restarted))).unwrap();
    let generated = doc.add_entity(EntityType::Polyline2D(Box::new(generated))).unwrap();

    let scene = compile(&doc, &CompileOptions::default());
    let along = three_segments();
    assert_same_spans(&cut_spans(&scene, restarted, &along), &SEGMENT_BY_SEGMENT);
    assert_same_spans(&cut_spans(&scene, generated, &along), &THROUGH_THE_VERTICES);
}

#[test]
fn polyline3d_follows_its_linetype_generation_flag() {
    let mut doc = doc();
    add_dashed(&mut doc);
    let mut restarted = Polyline3D::new();
    for point in three_segments() {
        restarted.add_vertex(point);
    }
    restarted.common.linetype = "DASHED".to_string();
    let mut generated = restarted.clone();
    generated.flags.linetype_continuous = true;
    let restarted = doc.add_entity(EntityType::Polyline3D(Box::new(restarted))).unwrap();
    let generated = doc.add_entity(EntityType::Polyline3D(Box::new(generated))).unwrap();

    let scene = compile(&doc, &CompileOptions::default());
    let along = three_segments();
    assert_same_spans(&cut_spans(&scene, restarted, &along), &SEGMENT_BY_SEGMENT);
    assert_same_spans(&cut_spans(&scene, generated, &along), &THROUGH_THE_VERTICES);
}

#[test]
fn bulged_polyline_follows_its_linetype_generation_flag() {
    let turn = std::f64::consts::TAU;
    let mut doc = doc();
    add_dashed(&mut doc);
    // Half a circle of radius 2 under its chord (2 pi long), then 4.6 up.
    let mut restarted = LwPolyline::new();
    restarted.vertices = vec![
        LwVertex::with_bulge(Vector2::new(0.0, 0.0), 1.0),
        LwVertex::new(Vector2::new(4.0, 0.0)),
        LwVertex::new(Vector2::new(4.0, 4.6)),
    ];
    restarted.common.linetype = "DASHED".to_string();
    let mut generated = restarted.clone();
    generated.plinegen = true;
    let restarted = doc.add_entity(EntityType::LwPolyline(restarted)).unwrap();
    let generated = doc.add_entity(EntityType::LwPolyline(generated)).unwrap();

    let scene = compile(&doc, &CompileOptions::default());
    let center = Vector3::new(2.0, 0.0, 0.0);
    let along = |point: Vector3| {
        if point.y > 1e-9 {
            turn + point.y
        } else {
            round_circle(center, 2.0, std::f64::consts::PI, point)
        }
    };
    // The arc as a curve of its own: three repeats, the end dashes cut. Then
    // the line, as the line of 4.6.
    let origin = (turn - 6.0) / 2.0 - 0.5;
    assert_spans_near(
        &spans_by(&scene, restarted, along),
        &[
            (0.0, origin + 1.0),
            (origin + 2.0, origin + 3.0),
            (origin + 4.0, origin + 5.0),
            (origin + 6.0, turn),
            (turn, turn + 0.8),
            (turn + 1.8, turn + 2.8),
            (turn + 3.8, turn + 4.6),
        ],
        1e-6,
    );
    // One pattern over both: five repeats on the 10.88, and the fourth dash
    // passes the vertex.
    let origin = (turn + 4.6 - 10.0) / 2.0 - 0.5;
    let mut expected: Vec<(f64, f64)> = (0..6)
        .map(|repeat| {
            let start = origin + f64::from(repeat) * 2.0;
            (start, start + 1.0)
        })
        .collect();
    expected[0].0 = 0.0;
    expected[5].1 = turn + 4.6;
    assert_spans_near(&spans_by(&scene, generated, along), &expected, 1e-6);
}

#[test]
fn closed_polyline_without_linetype_generation_is_fitted_side_by_side() {
    let mut doc = doc();
    add_dashed(&mut doc);
    let corners = [(0.0, 0.0), (4.6, 0.0), (4.6, 1.5), (0.0, 1.5)];
    let mut poly = LwPolyline::new();
    poly.is_closed = true;
    poly.vertices = corners
        .into_iter()
        .map(|(x, y)| LwVertex::new(Vector2::new(x, y)))
        .collect();
    poly.common.linetype = "DASHED".to_string();
    let poly = doc.add_entity(EntityType::LwPolyline(poly)).unwrap();

    let scene = compile(&doc, &CompileOptions::default());
    let ring: Vec<Vector3> = corners
        .into_iter()
        .chain([corners[0]])
        .map(|(x, y)| Vector3::new(x, y, 0.0))
        .collect();
    // The long sides as the line of 4.6, the closing side included; the
    // short sides continuous. Runs that meet at a corner are one here.
    assert_same_spans(
        &cut_spans(&scene, poly, &ring),
        &[(0.0, 0.8), (1.8, 2.8), (3.8, 6.9), (7.9, 8.9), (9.9, 12.2)],
    );
}

/// A polyline of many segments shorter than a repeat is drawn continuous
/// without linetype generation: as one stroke, not one for each segment.
#[test]
fn short_segments_without_linetype_generation_stay_one_stroke() {
    let mut doc = doc();
    add_dashed(&mut doc);
    let mut poly = LwPolyline::new();
    // Forty segments of 0.51 in a zigzag, then one of 4.6.
    poly.vertices = (0..=40)
        .map(|index| (f64::from(index) * 0.5, f64::from(index % 2) * 0.1))
        .chain([(24.6, 0.0)])
        .map(|(x, y)| LwVertex::new(Vector2::new(x, y)))
        .collect();
    poly.common.linetype = "DASHED".to_string();
    let poly = doc.add_entity(EntityType::LwPolyline(poly)).unwrap();
    for (options, dashes) in [(CompileOptions::default(), 3), (pattern_mode(), 1)] {
        let scene = compile(&doc, &options);
        let strokes: Vec<_> = scene
            .strokes
            .iter()
            .filter(|stroke| stroke.source.handle == poly)
            .collect();
        assert_eq!(strokes.len(), 1 + dashes);
        assert_eq!(strokes[0].points.len(), 41, "the zigzag is one stroke");
        assert!(strokes[0].pattern.is_none());
        assert_eq!(strokes[1].pattern.is_some(), dashes == 1);
    }
}

/// A stroke as `Pattern` mode emits it: the stretch and phase of its pattern
/// (`None` for a solid stroke or a dot), whether it is a dot, and the x of its
/// ends.
type PatternStroke = (Option<(f64, f64)>, bool, f64, f64);

fn pattern_strokes(scene: &super::Scene, handle: Handle) -> Vec<PatternStroke> {
    scene
        .strokes
        .iter()
        .filter(|stroke| stroke.source.handle == handle)
        .map(|stroke| {
            (
                stroke
                    .pattern
                    .as_deref()
                    .map(|pattern| (pattern.stretch, pattern.phase)),
                stroke.dot,
                stroke.points[0].x,
                stroke.points.last().unwrap().x,
            )
        })
        .collect()
}

fn assert_pattern_strokes(actual: &[PatternStroke], expected: &[PatternStroke]) {
    assert_eq!(actual.len(), expected.len(), "{actual:?}");
    for (left, right) in actual.iter().zip(expected) {
        let same = match (left.0, right.0) {
            (Some(a), Some(b)) => (a.0 - b.0).abs() < 1e-9 && (a.1 - b.1).abs() < 1e-9,
            (None, None) => true,
            _ => false,
        };
        assert!(
            same && left.1 == right.1
                && (left.2 - right.2).abs() < 1e-9
                && (left.3 - right.3).abs() < 1e-9,
            "{left:?}, expected {right:?}\n{actual:?}"
        );
    }
}

#[test]
fn pattern_mode_emits_lengthened_end_dashes_as_solid_strokes() {
    let mut doc = doc();
    add_dashed(&mut doc);
    add_linetype(
        &mut doc,
        "DOTS",
        vec![LineTypeElement::dot(), LineTypeElement::space(1.0)],
    );
    let cut_ends = dashed_line(&mut doc, "DASHED", (0.0, 0.0), 4.6);
    let lengthened = dashed_line(&mut doc, "DASHED", (0.0, 1.0), 5.8);
    let dotted = dashed_line(&mut doc, "DOTS", (0.0, 2.0), 2.5);
    let dots_fit = dashed_line(&mut doc, "DOTS", (0.0, 3.0), 2.0);
    // 5.8 long, like the line with lengthened end dashes.
    let mut arc = Arc::from_center_radius_angles(Vector3::new(0.0, 10.0, 0.0), 2.0, 0.0, 2.9);
    arc.common.linetype = "DASHED".to_string();
    let arc = doc.add_entity(EntityType::Arc(arc)).unwrap();
    let mut circle = Circle::from_center_radius(Vector3::new(10.0, 10.0, 0.0), 1.6);
    circle.common.linetype = "DASHED".to_string();
    let circle = doc.add_entity(EntityType::Circle(circle)).unwrap();

    let scene = compile(&doc, &pattern_mode());
    let cut = compile(&doc, &CompileOptions::default());
    assert_eq!(scene.dash_vertices, 0);
    let pattern = |stretch: f64, phase: f64| Some((stretch, phase));
    // The first dash starts 0.2 before the line: the pattern says it all.
    assert_pattern_strokes(
        &pattern_strokes(&scene, cut_ends),
        &[(pattern(1.0, 0.2), false, 0.0, 4.6)],
    );
    // The pattern starts 0.4 into the line and ends, with a whole dash, 0.4
    // before its end: both stretches are solid.
    assert_pattern_strokes(
        &pattern_strokes(&scene, lengthened),
        &[
            (None, false, 0.0, 0.4),
            (pattern(1.0, 0.0), false, 0.4, 5.4),
            (None, false, 5.4, 5.8),
        ],
    );
    // Two repeats of the dots leave a quarter at each end, drawn as short
    // dashes. The pattern gives the dots at 0.25 and 1.25, the one that
    // ends it is a stroke of its own.
    assert_pattern_strokes(
        &pattern_strokes(&scene, dotted),
        &[
            (None, false, 0.0, 0.25),
            (pattern(1.0, 0.0), false, 0.25, 2.25),
            (None, true, 2.25, 2.25),
            (None, false, 2.25, 2.5),
        ],
    );
    assert_pattern_strokes(
        &pattern_strokes(&scene, dots_fit),
        &[(pattern(1.0, 0.0), false, 0.0, 2.0), (None, true, 2.0, 2.0)],
    );
    for handle in [cut_ends, lengthened, dotted, dots_fit] {
        assert_same_end_points(&scene, &cut, handle, 1e-9);
    }

    let arcs: Vec<_> = scene
        .strokes
        .iter()
        .filter(|stroke| stroke.source.handle == arc)
        .collect();
    assert_eq!(arcs.len(), 3);
    assert!(arcs.iter().all(|stroke| !stroke.curves.is_empty()));
    for (stroke, length) in arcs.iter().zip([0.4, 5.0, 0.4]) {
        assert!((super::curves::path_length(&stroke.curves) - length).abs() < 1e-6);
    }
    assert!(arcs[0].pattern.is_none() && arcs[2].pattern.is_none());
    let body = arcs[1].pattern.as_deref().expect("a patterned stroke");
    assert!((body.stretch - 1.0).abs() < 1e-12 && body.phase.abs() < 1e-12);

    let circles: Vec<_> = scene
        .strokes
        .iter()
        .filter(|stroke| stroke.source.handle == circle)
        .collect();
    assert_eq!(circles.len(), 1, "a closed curve is one stroke");
    let round = circles[0].pattern.as_deref().expect("a patterned stroke");
    assert!((round.stretch - 3.2 * std::f64::consts::PI / 10.0).abs() < 1e-12);
    assert!(round.phase.abs() < 1e-12);
    // Pieces of a curve are found by bisection, to 2^-25 of its length.
    for handle in [arc, circle] {
        assert_same_end_points(&scene, &cut, handle, 2e-6);
    }
}

/// A viewport that cuts a dashed line leaves the dashes where the whole line
/// has them, in both modes: the solid strokes of the lengthened end dashes
/// are clipped like the patterned one between them.
#[test]
fn viewport_clip_keeps_the_dashes_of_an_open_line() {
    let mut doc = doc();
    add_dashed(&mut doc);
    add_linetype(
        &mut doc,
        "DOTS",
        vec![LineTypeElement::dot(), LineTypeElement::space(1.0)],
    );
    // Each 5.8 long, dashes 1.4, 1, 1.4. The window shows x and y from -2 to
    // 2, at 1:1. It cuts the first line in its first and last dash, past
    // their lengthened part.
    let inside_pattern = dashed_line(&mut doc, "DASHED", (-2.9, 0.0), 5.8);
    // It cuts the second line in the lengthened part of the first dash.
    let inside_head = dashed_line(&mut doc, "DASHED", (-2.2, 1.0), 5.8);
    // Dots at 0.55, 1.55 and 2.55, short dashes of 0.25 before and after:
    // the last dot and dash are outside.
    let dots_cut = dashed_line(&mut doc, "DOTS", (0.3, -1.0), 2.5);
    // Dots at -0.05, 0.95 and 1.95: the window cuts the last short dash.
    let tail_cut = dashed_line(&mut doc, "DOTS", (-0.3, -1.5), 2.5);
    doc.add_entity_to_layout(
        EntityType::Viewport(Box::new(model_window(Vector3::ZERO, 4.0, 4.0, 4.0))),
        "Layout1",
    )
    .unwrap();

    let cut = compile(&doc, &layout("Layout1"));
    let scene = compile(
        &doc,
        &CompileOptions {
            linetype_mode: super::LinetypeMode::Pattern,
            ..layout("Layout1")
        },
    );
    let by_x = |scene: &super::Scene, handle: Handle| spans_by(scene, handle, |point| point.x);
    assert_same_spans(
        &by_x(&cut, inside_pattern),
        &[(-2.0, -1.5), (-0.5, 0.5), (1.5, 2.0)],
    );
    assert_same_spans(&by_x(&cut, inside_head), &[(-2.0, -0.8), (0.2, 1.2)]);
    assert_same_spans(
        &by_x(&cut, dots_cut),
        &[(0.3, 0.55), (0.55, 0.55), (1.55, 1.55)],
    );
    assert_same_spans(
        &by_x(&cut, tail_cut),
        &[
            (-0.3, -0.05),
            (-0.05, -0.05),
            (0.95, 0.95),
            (1.95, 1.95),
            (1.95, 2.0),
        ],
    );
    let pattern = |stretch: f64, phase: f64| Some((stretch, phase));
    // The patterned stroke starts at -2.5: the piece from -2 is 0.5 into it.
    assert_pattern_strokes(
        &pattern_strokes(&scene, inside_pattern),
        &[(pattern(1.0, 0.5), false, -2.0, 2.0)],
    );
    assert_pattern_strokes(
        &pattern_strokes(&scene, inside_head),
        &[
            (None, false, -2.0, -1.8),
            (pattern(1.0, 0.0), false, -1.8, 2.0),
        ],
    );
    assert_pattern_strokes(
        &pattern_strokes(&scene, dots_cut),
        &[
            (None, false, 0.3, 0.55),
            (pattern(1.0, 0.0), false, 0.55, 2.0),
        ],
    );
    assert_pattern_strokes(
        &pattern_strokes(&scene, tail_cut),
        &[
            (None, false, -0.3, -0.05),
            (pattern(1.0, 0.0), false, -0.05, 1.95),
            (None, true, 1.95, 1.95),
            (None, false, 1.95, 2.0),
        ],
    );
    for handle in [inside_pattern, inside_head, dots_cut, tail_cut] {
        assert_same_end_points(&scene, &cut, handle, 1e-9);
    }
}

// The text or shape of a complex linetype stands where its element ends,
// moved by its offsets: the linetype file writes it after the dash or gap the
// pen has just passed.

/// Where each mark of `handle` is anchored: the first point of the
/// three-point chain that draws the "A" of [`mini_shape_dir`].
fn mark_anchors(scene: &super::Scene, handle: Handle) -> Vec<Vector3> {
    scene
        .strokes
        .iter()
        .filter(|stroke| stroke.source.handle == handle && stroke.points.len() == 3)
        .map(|stroke| stroke.points[0])
        .collect()
}

fn assert_anchors(actual: &[Vector3], expected: &[(f64, f64)]) {
    assert_eq!(actual.len(), expected.len(), "{actual:?}");
    for (point, (x, y)) in actual.iter().zip(expected) {
        assert!(
            (point.x - x).abs() < 1e-9 && (point.y - y).abs() < 1e-9,
            "mark at {point:?}, expected ({x}, {y})\n{actual:?}"
        );
    }
}

#[test]
fn linetype_text_stands_at_the_end_of_its_gap() {
    let dir = mini_shape_dir("acadrust-render-mark-text");
    // Dash 4, then a gap of 4 with the letter A: 1.5 high and 2 wide, 3
    // back from the end of the gap and half a unit above the line.
    let compiled = |length: f64| {
        let mut doc = doc();
        doc.text_styles.get_mut("Standard").unwrap().font_file = "mini".to_string();
        let mut gap = LineTypeElement::space(4.0);
        gap.complex = Some(crate::tables::LineTypeComplexData {
            content: crate::tables::LineTypeComplexContent::Text {
                text: "A".to_string(),
            },
            scale: 1.5,
            offset: [-3.0, 0.5],
            ..crate::tables::LineTypeComplexData::default()
        });
        add_linetype(&mut doc, "GAS", vec![LineTypeElement::dash(4.0), gap]);
        let line = dashed_line(&mut doc, "GAS", (0.0, 0.0), length);
        let mut options = CompileOptions::default();
        options.font_dirs.push(dir.clone());
        let scene = compile(&doc, &options);
        let dashes: Vec<(f64, f64)> = scene
            .strokes
            .iter()
            .filter(|stroke| stroke.source.handle == line && stroke.points.len() == 2)
            .map(|stroke| (stroke.points[0].x, stroke.points[1].x))
            .collect();
        (dashes, mark_anchors(&scene, line))
    };
    // Each letter lies in its gap, clear of the dashes.
    let assert_clear = |dashes: &[(f64, f64)], anchors: &[Vector3]| {
        for anchor in anchors {
            assert!(
                dashes
                    .iter()
                    .all(|(start, end)| *end <= anchor.x || *start >= anchor.x + 2.0),
                "the letter at {} overlaps a dash of {dashes:?}",
                anchor.x
            );
        }
    };
    // Three repeats of 8 on 24: the first dash starts 2 before the line, the
    // gaps end at 6, 14 and 22.
    let (dashes, anchors) = compiled(24.0);
    assert_same_spans(
        &dashes,
        &[(0.0, 2.0), (6.0, 10.0), (14.0, 18.0), (22.0, 24.0)],
    );
    assert_anchors(&anchors, &[(3.0, 0.5), (11.0, 0.5), (19.0, 0.5)]);
    assert_clear(&dashes, &anchors);
    // On 30 the pattern starts 1 into the line: the gaps end at 9, 17, 25.
    let (dashes, anchors) = compiled(30.0);
    assert_same_spans(
        &dashes,
        &[(0.0, 5.0), (9.0, 13.0), (17.0, 21.0), (25.0, 30.0)],
    );
    assert_anchors(&anchors, &[(6.0, 0.5), (14.0, 0.5), (22.0, 0.5)]);
    assert_clear(&dashes, &anchors);
}

#[test]
fn linetype_shape_stands_at_the_end_of_its_dash() {
    // A shape on the dash of dash 4, gap 4, half a unit past the dash end.
    let anchors = |length: f64| {
        let mut doc = doc();
        let mut shapes = TextStyle::new("SHAPES");
        shapes.font_file = "marks.shp".to_string();
        shapes.is_shape_file = true;
        let style = doc.allocate_handle();
        shapes.set_handle(style);
        doc.text_styles.add(shapes).unwrap();
        let mut dash = LineTypeElement::dash(4.0);
        dash.complex = Some(crate::tables::LineTypeComplexData {
            content: crate::tables::LineTypeComplexContent::Shape { shape_number: 65 },
            style_handle: style,
            scale: 1.5,
            offset: [0.5, 0.0],
            source_flags: 0x04,
            ..crate::tables::LineTypeComplexData::default()
        });
        add_linetype(&mut doc, "SHAPED", vec![dash, LineTypeElement::space(4.0)]);
        let line = dashed_line(&mut doc, "SHAPED", (0.0, 0.0), length);
        let mut options = CompileOptions::default();
        options.font_files.push((
            "marks.shp".to_string(),
            b"*0,4,TEST\n6,2,0,0\n*65,12,A\n1,8,(4,6),8,(4,-6),2,8,(2,0),0\n"
                .to_vec()
                .into(),
        ));
        mark_anchors(&compile(&doc, &options), line)
    };
    // On 24 the dashes end at 2, 10 and 18; the last one is cut by the end
    // of the line, before the point where its shape would stand.
    assert_anchors(&anchors(24.0), &[(2.5, 0.0), (10.5, 0.0), (18.5, 0.0)]);
    // On 30 they end at 5, 13 and 21, and the dash that closes the line,
    // the pattern's first element once more, at 29.
    assert_anchors(
        &anchors(30.0),
        &[(5.5, 0.0), (13.5, 0.0), (21.5, 0.0), (29.5, 0.0)],
    );
}

#[test]
fn linetype_marks_go_round_a_closed_polyline() {
    let dir = mini_shape_dir("acadrust-render-mark-loop");
    let mut doc = doc();
    doc.text_styles.get_mut("Standard").unwrap().font_file = "mini".to_string();
    let mut gap = LineTypeElement::space(4.0);
    gap.complex = Some(crate::tables::LineTypeComplexData {
        content: crate::tables::LineTypeComplexContent::Text {
            text: "A".to_string(),
        },
        scale: 1.5,
        ..crate::tables::LineTypeComplexData::default()
    });
    add_linetype(&mut doc, "GAS", vec![LineTypeElement::dash(4.0), gap]);
    let mut poly = LwPolyline::new();
    poly.is_closed = true;
    poly.plinegen = true;
    poly.vertices = [(0.0, 0.0), (9.0, 0.0), (9.0, 4.0), (0.0, 4.0)]
        .into_iter()
        .map(|(x, y)| LwVertex::new(Vector2::new(x, y)))
        .collect();
    poly.common.linetype = "GAS".to_string();
    let poly = doc.add_entity(EntityType::LwPolyline(poly)).unwrap();
    let mut options = CompileOptions::default();
    options.font_dirs.push(dir);
    let scene = compile(&doc, &options);
    // Three repeats of 8 stretched to the 26 round the rectangle: the gaps
    // end 8.67 along the first side, 4.33 along the third and at the first
    // vertex, where the loop closes.
    let third = 26.0 / 3.0;
    assert_anchors(
        &mark_anchors(&scene, poly),
        &[(third, 0.0), (9.0 - (2.0 * third - 13.0), 4.0), (0.0, 0.0)],
    );
}

/// The marks are laid along the chords of an arc, the dashes on the arc
/// itself, which is a little longer: all along a long arc each mark still
/// stands where its gap ends.
#[test]
fn linetype_marks_stay_with_their_gaps_along_a_long_arc() {
    let dir = mini_shape_dir("acadrust-render-mark-arc");
    let mut doc = doc();
    doc.text_styles.get_mut("Standard").unwrap().font_file = "mini".to_string();
    let mut gap = LineTypeElement::space(4.0);
    gap.complex = Some(crate::tables::LineTypeComplexData {
        content: crate::tables::LineTypeComplexContent::Text {
            text: "A".to_string(),
        },
        scale: 1.5,
        ..crate::tables::LineTypeComplexData::default()
    });
    add_linetype(&mut doc, "GAS", vec![LineTypeElement::dash(4.0), gap]);
    // 300 long: 37 repeats of 8 leave 2 at each end, which half of the
    // first dash takes, so the gaps end at 8, 16 ... 296.
    let mut arc = Arc::from_center_radius_angles(Vector3::ZERO, 100.0, 0.0, 3.0);
    arc.common.linetype = "GAS".to_string();
    let arc = doc.add_entity(EntityType::Arc(arc)).unwrap();
    let mut options = CompileOptions::default();
    options.font_dirs.push(dir);
    let scene = compile(&doc, &options);
    let anchors = mark_anchors(&scene, arc);
    assert_eq!(anchors.len(), 37);
    for (index, anchor) in anchors.iter().enumerate() {
        let along = round_circle(Vector3::ZERO, 100.0, 0.0, *anchor);
        let expected = 8.0 * (index + 1) as f64;
        // A point of a chord of 10 degrees is within 0.01 of the arc length
        // it stands for. Measured along the chords alone, the first and last
        // marks would be 0.19 off.
        assert!(
            (along - expected).abs() < 0.02,
            "mark {index} at {along}, expected {expected}"
        );
    }
}

/// A stroke cut out of an arc, or a bulged segment drawn on its own, has
/// points as close together as those of a whole arc: one for each 10 degrees.
#[test]
fn parts_of_a_long_arc_are_sampled_like_a_whole_one() {
    let mut doc = doc();
    add_dashed(&mut doc);
    // 11.4 long: the pattern starts 0.2 into the arc and covers 315 degrees.
    let mut arc = Arc::from_center_radius_angles(Vector3::ZERO, 2.0, 0.0, 5.7);
    arc.common.linetype = "DASHED".to_string();
    let arc = doc.add_entity(EntityType::Arc(arc)).unwrap();
    // Half a circle shorter than a repeat, then a line: without linetype
    // generation the arc is a continuous stroke of its own.
    let mut bulged = LwPolyline::new();
    bulged.vertices = vec![
        LwVertex::with_bulge(Vector2::new(10.0, 0.0), 1.0),
        LwVertex::new(Vector2::new(11.0, 0.0)),
        LwVertex::new(Vector2::new(11.0, 4.6)),
    ];
    bulged.common.linetype = "DASHED".to_string();
    let bulged = doc.add_entity(EntityType::LwPolyline(bulged)).unwrap();

    let scene = compile(&doc, &pattern_mode());
    let body = scene
        .strokes
        .iter()
        .find(|stroke| stroke.source.handle == arc && stroke.pattern.is_some())
        .expect("the patterned part of the arc");
    assert_eq!(body.points.len(), 33, "32 chords of 9.8 degrees");
    let half = scene
        .strokes
        .iter()
        .find(|stroke| stroke.source.handle == bulged && !stroke.curves.is_empty())
        .expect("the bulged segment");
    assert!(half.pattern.is_none());
    assert!(half.points.len() >= 19, "18 chords of 10 degrees");
}

/// A dense dashed sheet compiles to tens of millions of strokes, so every byte
/// of `Stroke` costs tens of megabytes, and twice that while the list grows.
/// The pattern stays behind a pointer and the insert path is shared so a
/// stroke keeps the size it had before both fields were added.
#[test]
fn stroke_size_stays_bounded() {
    use super::{EntityRef, Stroke, StrokePattern};
    use std::mem::size_of;

    assert_eq!(size_of::<Option<Box<StrokePattern>>>(), size_of::<usize>());
    #[cfg(target_pointer_width = "32")]
    {
        assert!(
            size_of::<EntityRef>() <= 16,
            "EntityRef is {} bytes",
            size_of::<EntityRef>()
        );
        assert!(
            size_of::<Stroke>() <= 56,
            "Stroke is {} bytes",
            size_of::<Stroke>()
        );
    }
    #[cfg(target_pointer_width = "64")]
    {
        assert!(
            size_of::<EntityRef>() <= 24,
            "EntityRef is {} bytes",
            size_of::<EntityRef>()
        );
        assert!(
            size_of::<Stroke>() <= 96,
            "Stroke is {} bytes",
            size_of::<Stroke>()
        );
    }
}

/// Clones of a source share its insert path instead of copying it.
#[test]
fn entity_ref_clone_shares_insert_path() {
    use super::EntityRef;

    let source = EntityRef {
        handle: Handle::new(0x30),
        insert_path: vec![Handle::new(0x10), Handle::new(0x20)].into(),
    };
    let copy = source.clone();
    assert!(std::sync::Arc::ptr_eq(
        &source.insert_path,
        &copy.insert_path
    ));
    assert_eq!(copy.selection_handle(), Handle::new(0x10));
    assert!(copy.selected_by(Handle::new(0x30)));
}

// A block's linetype is generated in block space: inserted at scale `s`, the
// dashes, gaps and marks of its entities all grow by `s` together.

/// A block named `name` holding one line from x = 0 to `length` drawn with
/// `linetype`, inserted at the origin at uniform `scale`. Returns the line.
fn insert_patterned_line(
    doc: &mut CadDocument,
    name: &str,
    linetype: &str,
    length: f64,
    scale: f64,
) -> Handle {
    let mut line = Line::from_coords(0.0, 0.0, 0.0, length, 0.0, 0.0);
    line.common.linetype = linetype.to_string();
    let (_, handle) = add_block_patterned_line(doc, name, line);
    doc.add_entity(EntityType::Insert(
        Box::new(Insert::new(name, Vector3::ZERO).with_uniform_scale(scale)),
    ))
    .unwrap();
    handle
}

/// A block named `name` holding `line`. Returns the block and line handles.
fn add_block_patterned_line(doc: &mut CadDocument, name: &str, mut line: Line) -> (Handle, Handle) {
    let mut record = BlockRecord::new(name);
    let block = doc.allocate_handle();
    record.set_handle(block);
    doc.block_records.add(record).unwrap();
    line.common.owner_handle = block;
    let handle = doc.add_entity(EntityType::Line(line)).unwrap();
    (block, handle)
}

/// Lengths of the dash strokes of `handle`: the strokes that lie on y = 0.
fn dash_lengths(scene: &super::Scene, handle: Handle, scale: f64) -> Vec<f64> {
    scene
        .strokes
        .iter()
        .filter(|stroke| stroke.source.handle == handle && !stroke.dot)
        .filter(|stroke| stroke.points.iter().all(|p| p.y.abs() <= 1e-9 * scale))
        .map(|stroke| super::dash::polyline_length(&stroke.points))
        .collect()
}

#[test]
fn dashes_in_a_scaled_insert_scale_with_it() {
    for scale in [1.0, 1000.0] {
        let mut doc = doc();
        add_dashed(&mut doc);
        let line = insert_patterned_line(&mut doc, "DASHES", "DASHED", 4.0, scale);
        let scene = compile(&doc, &CompileOptions::default());
        let dashes = dash_lengths(&scene, line, scale);
        // Dash 1, gap 1 on the block's line of 4: half a dash, a dash and
        // half a dash, all of them `scale` times as long.
        assert_lengths(
            &dashes,
            &[0.5 * scale, scale, 0.5 * scale],
            1e-6 * scale,
            &format!("scale {scale}"),
        );
    }
}

#[test]
fn dashes_in_nested_and_mirrored_inserts_scale_with_them() {
    let mut doc = doc();
    add_dashed(&mut doc);
    let mut line = Line::from_coords(0.0, 0.0, 0.0, 4.0, 0.0, 0.0);
    line.common.linetype = "DASHED".to_string();
    let (_, line) = add_block_patterned_line(&mut doc, "INNER", line);
    let mut outer = BlockRecord::new("OUTER");
    let outer_handle = doc.allocate_handle();
    outer.set_handle(outer_handle);
    doc.block_records.add(outer).unwrap();
    let mut nested = Insert::new("INNER", Vector3::ZERO).with_scale(-10.0, 10.0, 10.0);
    nested.common.owner_handle = outer_handle;
    doc.add_entity(EntityType::Insert(Box::new(nested))).unwrap();
    doc.add_entity(EntityType::Insert(
        Box::new(Insert::new("OUTER", Vector3::ZERO).with_uniform_scale(100.0)),
    ))
    .unwrap();

    let scene = compile(&doc, &CompileOptions::default());
    let dashes = dash_lengths(&scene, line, 1000.0);
    // Half a dash, a dash and half a dash of the block's line of 4, at
    // 10 x 100.
    assert_lengths(&dashes, &[500.0, 1000.0, 500.0], 1e-3, "nested");
}

#[test]
fn patterned_stroke_in_a_scaled_insert_carries_the_scaled_pattern() {
    for scale in [1.0, 1000.0] {
        let mut doc = doc();
        add_dashed(&mut doc);
        let line = insert_patterned_line(&mut doc, "DASHES", "DASHED", 4.0, scale);
        let scene = compile(&doc, &pattern_mode());
        let strokes: Vec<_> = scene
            .strokes
            .iter()
            .filter(|stroke| stroke.source.handle == line)
            .collect();
        assert_eq!(strokes.len(), 1, "scale {scale}");
        let pattern = strokes[0].pattern.as_deref().expect("a patterned stroke");
        let elements = &scene.patterns[pattern.pattern as usize];
        assert_eq!(elements.len(), 2, "scale {scale}: {elements:?}");
        assert!((elements[0] - scale).abs() < 1e-6 * scale, "{elements:?}");
        assert!((elements[1] + scale).abs() < 1e-6 * scale, "{elements:?}");
        // The pattern is not stretched, and starts half a (scaled) dash
        // before the line.
        assert!((pattern.stretch - 1.0).abs() < 1e-12, "scale {scale}");
        assert!(
            (pattern.phase - 0.5 * scale).abs() < 1e-6 * scale,
            "scale {scale}"
        );
        let spans: Vec<f64> = pattern_spans(&scene, strokes[0])
            .into_iter()
            .map(|(start, end)| end - start)
            .collect();
        assert_lengths(
            &spans,
            &[0.5 * scale, scale, 0.5 * scale],
            1e-6 * scale,
            &format!("scale {scale}"),
        );
    }
}

#[test]
fn complex_linetype_in_a_scaled_insert_scales_dashes_and_marks_together() {
    let dir = std::env::temp_dir().join("acadrust-render-insert-complex");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("mini.shp"),
        "*0,4,TEST\n6,2,0,0\n*65,12,A\n1,8,(4,6),8,(4,-6),2,8,(2,0),0\n",
    )
    .unwrap();
    // (dash length, mark height) at each scale.
    let mut measured = Vec::new();
    for scale in [1.0, 1000.0] {
        let mut doc = doc();
        doc.text_styles.get_mut("Standard").unwrap().font_file = "mini".to_string();
        let mut gap = LineTypeElement::space(4.0);
        gap.complex = Some(crate::tables::LineTypeComplexData {
            content: crate::tables::LineTypeComplexContent::Text {
                text: "A".to_string(),
            },
            scale: 6.0,
            ..crate::tables::LineTypeComplexData::default()
        });
        add_linetype(&mut doc, "GAS", vec![LineTypeElement::dash(4.0), gap]);
        let line = insert_patterned_line(&mut doc, "GASLINE", "GAS", 24.0, scale);
        let mut options = CompileOptions::default();
        options.font_dirs.push(dir.clone());
        let scene = compile(&doc, &options);
        let dashes = dash_lengths(&scene, line, scale);
        // Three repeats of 8 on the 24: half a dash at each end, two whole
        // ones between.
        assert_eq!(dashes.len(), 4, "scale {scale}: {} dashes", dashes.len());
        let height = scene
            .strokes
            .iter()
            .filter(|stroke| stroke.source.handle == line)
            .flat_map(|stroke| &stroke.points)
            .map(|point| point.y)
            .fold(0.0_f64, f64::max);
        assert!(height > 0.0, "scale {scale}: no mark drawn");
        assert!(
            (dashes[0] * 2.0 - dashes[1]).abs() < 1e-6 * scale,
            "scale {scale}: {dashes:?}"
        );
        // A whole dash.
        measured.push((dashes[1], height));
    }
    let (dash_1, height_1) = measured[0];
    let (dash_k, height_k) = measured[1];
    assert!((dash_1 - 4.0).abs() < 1e-6, "dash at scale 1: {dash_1}");
    assert!(
        (dash_k / dash_1 - 1000.0).abs() < 1e-3,
        "dash grew {}x",
        dash_k / dash_1
    );
    assert!(
        (height_k / height_1 - 1000.0).abs() < 1e-3,
        "mark grew {}x",
        height_k / height_1
    );
}

/// The shape file of the complex linetype tests: a text mark "A" 6 high.
fn mini_shape_dir(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(name);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("mini.shp"),
        "*0,4,TEST\n6,2,0,0\n*65,12,A\n1,8,(4,6),8,(4,-6),2,8,(2,0),0\n",
    )
    .unwrap();
    dir
}

#[test]
fn insert_scale_does_not_leak_to_what_is_drawn_after_it() {
    let mut doc = doc();
    add_dashed(&mut doc);
    let mut line = Line::from_coords(0.0, 0.0, 0.0, 4.0, 0.0, 0.0);
    line.common.linetype = "DASHED".to_string();
    let (_, inner) = add_block_patterned_line(&mut doc, "DASHES", line);
    doc.add_entity(EntityType::Insert(
        Box::new(Insert::new("DASHES", Vector3::ZERO).with_uniform_scale(1000.0)),
    ))
    .unwrap();
    // Drawn after the big insert: a sibling insert at scale 1 and a model line.
    let sibling = doc
        .add_entity(EntityType::Insert(Box::new(Insert::new(
            "DASHES",
            Vector3::new(0.0, -10.0, 0.0),
        ))))
        .unwrap();
    let mut after = Line::from_coords(0.0, -20.0, 0.0, 4.0, -20.0, 0.0);
    after.common.linetype = "DASHED".to_string();
    let after = doc.add_entity(EntityType::Line(after)).unwrap();

    let scene = compile(&doc, &CompileOptions::default());
    let lengths = |keep: &dyn Fn(&super::Stroke) -> bool| -> Vec<f64> {
        scene
            .strokes
            .iter()
            .filter(|stroke| !stroke.dot && keep(stroke))
            .map(|stroke| super::dash::polyline_length(&stroke.points))
            .collect()
    };
    let big =
        lengths(&|s| s.source.handle == inner && s.source.insert_path.first() != Some(&sibling));
    let small =
        lengths(&|s| s.source.handle == inner && s.source.insert_path.first() == Some(&sibling));
    let model = lengths(&|s| s.source.handle == after);
    // Each line of 4 shows half a dash, a dash and half a dash.
    assert_lengths(&big, &[500.0, 1000.0, 500.0], 1e-6, "scale 1000");
    assert_lengths(&small, &[0.5, 1.0, 0.5], 1e-9, "sibling insert");
    assert_lengths(&model, &[0.5, 1.0, 0.5], 1e-9, "model line");
}

#[test]
fn attributes_of_a_scaled_insert_keep_their_own_size() {
    // Attributes live in the space of the insert's owner: the insert scale
    // reaches neither their text nor the linetype of anything drawn with it.
    let dir = mini_shape_dir("acadrust-render-insert-attribute");
    let mut doc = doc();
    doc.text_styles.get_mut("Standard").unwrap().font_file = "mini".to_string();
    add_dashed(&mut doc);
    let mut line = Line::from_coords(0.0, 0.0, 0.0, 4.0, 0.0, 0.0);
    line.common.linetype = "DASHED".to_string();
    add_block_patterned_line(&mut doc, "TAGGED", line);
    let mut attribute = crate::entities::AttributeEntity::new("TAG".to_string(), "A".to_string());
    attribute.insertion_point = Vector3::new(0.0, 100.0, 0.0);
    attribute.height = 6.0;
    attribute.common.handle = doc.allocate_handle();
    let tag = attribute.common.handle;
    let mut insert = Insert::new("TAGGED", Vector3::ZERO).with_uniform_scale(1000.0);
    insert.attributes.push(attribute);
    doc.add_entity(EntityType::Insert(Box::new(insert))).unwrap();
    let mut options = CompileOptions::default();
    options.font_dirs.push(dir);
    let scene = compile(&doc, &options);
    let ys: Vec<f64> = scene
        .strokes
        .iter()
        .filter(|stroke| stroke.source.handle == tag)
        .flat_map(|stroke| stroke.points.iter().map(|p| p.y))
        .collect();
    assert!(!ys.is_empty(), "the attribute draws");
    let span =
        ys.iter().cloned().fold(f64::MIN, f64::max) - ys.iter().cloned().fold(f64::MAX, f64::min);
    assert!((span - 6.0).abs() < 1e-6, "attribute text is {span} high");
}

#[test]
fn every_minsert_cell_scales_its_dashes_once() {
    let mut doc = doc();
    add_dashed(&mut doc);
    let mut line = Line::from_coords(0.0, 0.0, 0.0, 4.0, 0.0, 0.0);
    line.common.linetype = "DASHED".to_string();
    let (_, inner) = add_block_patterned_line(&mut doc, "CELL", line);
    let mut insert = Insert::new("CELL", Vector3::ZERO).with_uniform_scale(1000.0);
    insert.column_count = 3;
    insert.row_count = 2;
    insert.column_spacing = 10_000.0;
    insert.row_spacing = 10_000.0;
    doc.add_entity(EntityType::Insert(Box::new(insert))).unwrap();
    let scene = compile(&doc, &CompileOptions::default());
    let dashes: Vec<f64> = scene
        .strokes
        .iter()
        .filter(|stroke| stroke.source.handle == inner && !stroke.dot)
        .map(|stroke| super::dash::polyline_length(&stroke.points))
        .collect();
    // Six cells, each with half a dash, a dash and half a dash.
    let expected: Vec<f64> = (0..6).flat_map(|_| [500.0, 1000.0, 500.0]).collect();
    assert_lengths(&dashes, &expected, 1e-6, "cells");
}

#[test]
fn complex_linetype_mark_offset_scales_with_the_insert() {
    let dir = mini_shape_dir("acadrust-render-insert-offset");
    // (lowest, highest) y of the mark strokes at each scale.
    let mut measured = Vec::new();
    for scale in [1.0, 1000.0] {
        let mut doc = doc();
        doc.text_styles.get_mut("Standard").unwrap().font_file = "mini".to_string();
        let mut gap = LineTypeElement::space(4.0);
        gap.complex = Some(crate::tables::LineTypeComplexData {
            content: crate::tables::LineTypeComplexContent::Text {
                text: "A".to_string(),
            },
            scale: 6.0,
            offset: [0.0, 10.0],
            ..crate::tables::LineTypeComplexData::default()
        });
        add_linetype(&mut doc, "RAISED", vec![LineTypeElement::dash(4.0), gap]);
        let line = insert_patterned_line(&mut doc, "RAISED", "RAISED", 24.0, scale);
        let mut options = CompileOptions::default();
        options.font_dirs.push(dir.clone());
        let scene = compile(&doc, &options);
        let ys: Vec<f64> = scene
            .strokes
            .iter()
            .filter(|stroke| stroke.source.handle == line)
            .filter(|stroke| stroke.points.iter().any(|p| p.y.abs() > 1e-9 * scale))
            .flat_map(|stroke| stroke.points.iter().map(|p| p.y))
            .collect();
        assert!(!ys.is_empty(), "scale {scale}: no mark drawn");
        let low = ys.iter().cloned().fold(f64::MAX, f64::min);
        let high = ys.iter().cloned().fold(f64::MIN, f64::max);
        assert!(
            low > 0.0,
            "scale {scale}: the mark is not lifted off the line ({low})"
        );
        measured.push((low, high));
    }
    let ((low_1, high_1), (low_k, high_k)) = (measured[0], measured[1]);
    assert!(
        (low_k / low_1 - 1000.0).abs() < 1e-3,
        "bottom grew {}x",
        low_k / low_1
    );
    assert!(
        (high_k / high_1 - 1000.0).abs() < 1e-3,
        "top grew {}x",
        high_k / high_1
    );
}

#[test]
fn viewport_of_a_scaled_insert_applies_each_scale_once() {
    // A 40-long dashed line in a block inserted at 1000 (40 000 in model
    // space), seen at 1/1000 in a viewport (40 on paper). With PSLTSCALE the
    // pattern is sized on paper: LTSCALE 0.01 x insert 1000 = dashes of 10.
    // Without, in model units: LTSCALE 1 x insert 1000 = 1000 in model space,
    // 1 on paper.
    for (psltscale, ltscale, paper_dash) in [(true, 0.01, 10.0), (false, 1.0, 1.0)] {
        let mut doc = doc();
        doc.header.paper_space_linetype_scaling = psltscale;
        doc.header.linetype_scale = ltscale;
        add_dashed(&mut doc);
        let line = insert_patterned_line(&mut doc, "LONG", "DASHED", 40.0, 1000.0);
        let mut viewport = model_window(Vector3::new(25.0, 5.0, 0.0), 50.0, 10.0, 10_000.0);
        viewport.view_center = Vector3::new(20_000.0, 0.0, 0.0);
        doc.add_entity_to_layout(EntityType::Viewport(Box::new(viewport)), "Layout1")
            .unwrap();
        let scene = compile(&doc, &layout("Layout1"));
        let dashes: Vec<f64> = scene
            .strokes
            .iter()
            .filter(|stroke| stroke.source.handle == line && !stroke.dot)
            .map(|stroke| super::dash::polyline_length(&stroke.points))
            .collect();
        // The repeats cover the 40 exactly: half a dash at each end and a
        // whole one at each repeat between.
        let repeats = (40.0 / (2.0 * paper_dash)) as usize;
        let mut expected = vec![paper_dash; repeats + 1];
        expected[0] = 0.5 * paper_dash;
        expected[repeats] = 0.5 * paper_dash;
        assert_lengths(&dashes, &expected, 1e-6, &format!("PSLTSCALE {psltscale}"));
    }
}

/// The text or shape of a complex linetype is sized like its dashes: in model
/// units seen through the viewport without PSLTSCALE (6 at 1:2 is 3 on
/// paper), in paper units with it (6, whatever the viewport scale).
#[test]
fn viewport_sizes_complex_linetype_marks_like_the_dashes() {
    let dir = mini_shape_dir("acadrust-render-viewport-marks");
    for (psltscale, on_paper) in [(false, 3.0), (true, 6.0)] {
        for truetype in [false, true] {
            let mut doc = doc();
            doc.header.paper_space_linetype_scaling = psltscale;
            let mut options = if truetype {
                ttf_standard(&mut doc, super::LinetypeMode::Cut)
            } else {
                doc.text_styles.get_mut("Standard").unwrap().font_file = "mini".to_string();
                CompileOptions::default()
            };
            options.font_dirs.push(dir.clone());
            options.space = DisplaySpace::Layout("Layout1".to_string());
            let mut gap = LineTypeElement::space(4.0);
            gap.complex = Some(crate::tables::LineTypeComplexData {
                content: crate::tables::LineTypeComplexContent::Text {
                    text: "A".to_string(),
                },
                scale: 6.0,
                ..crate::tables::LineTypeComplexData::default()
            });
            add_linetype(&mut doc, "GAS", vec![LineTypeElement::dash(4.0), gap]);
            let mut line = Line::from_coords(0.0, 0.0, 0.0, 40.0, 0.0, 0.0);
            line.common.linetype = "GAS".to_string();
            let line = doc.add_entity(EntityType::Line(line)).unwrap();
            // 1:2, the model line lying on the paper line y = 10.
            let mut viewport = model_window(Vector3::new(25.0, 10.0, 0.0), 50.0, 20.0, 40.0);
            viewport.view_center = Vector3::new(20.0, 0.0, 0.0);
            doc.add_entity_to_layout(EntityType::Viewport(Box::new(viewport)), "Layout1")
                .unwrap();

            let scene = compile(&doc, &options);
            let what = format!("PSLTSCALE {psltscale}, TrueType {truetype}");
            if truetype {
                let heights: Vec<f64> = scene
                    .glyphs
                    .iter()
                    .filter(|run| run.source.handle == line)
                    .map(|run| run.height)
                    .collect();
                assert!(!heights.is_empty(), "{what}: no mark drawn");
                assert!(
                    heights
                        .iter()
                        .all(|height| (height - on_paper).abs() < 1e-6),
                    "{what}: {heights:?}"
                );
            } else {
                let top = scene
                    .strokes
                    .iter()
                    .filter(|stroke| stroke.source.handle == line)
                    .flat_map(|stroke| &stroke.points)
                    .map(|point| point.y - 10.0)
                    .fold(0.0_f64, f64::max);
                assert!((top - on_paper).abs() < 1e-6, "{what}: mark is {top} high");
            }
        }
    }
}

// Linetype elements that carry the shape flag with shape 0, no style and
// scale 0, as some files store plain dashes, have nothing to draw: they are
// plain dashes, gaps and dots.

/// Options with the Standard style resolved to a TrueType font.
fn ttf_standard(doc: &mut CadDocument, mode: super::LinetypeMode) -> CompileOptions {
    doc.text_styles.get_mut("Standard").unwrap().font_file = "acadrust-test.ttf".to_string();
    let mut options = CompileOptions {
        linetype_mode: mode,
        ..CompileOptions::default()
    };
    options.font_files.push((
        "acadrust-test.ttf".to_string(),
        include_bytes!("../../tests/data/acadrust-test.ttf")
            .to_vec()
            .into(),
    ));
    options
}

/// `element` flagged as a shape with nothing to draw: shape 0, no style,
/// scale 0, flag 0x04.
fn empty_shape(mut element: LineTypeElement) -> LineTypeElement {
    element.complex = Some(crate::tables::LineTypeComplexData {
        content: crate::tables::LineTypeComplexContent::Shape { shape_number: 0 },
        style_handle: Handle::NULL,
        scale: 0.0,
        source_flags: 0x04,
        ..crate::tables::LineTypeComplexData::default()
    });
    element
}

/// The same 1 / -2 / 0 / -2 pattern, plain as `PLAIN` and with every element
/// flagged as an empty shape as `FLAGGED`. Returns a line drawn with each.
fn plain_and_flagged(doc: &mut CadDocument) -> (Handle, Handle) {
    let elements = || {
        vec![
            LineTypeElement::dash(1.0),
            LineTypeElement::space(2.0),
            LineTypeElement::dot(),
            LineTypeElement::space(2.0),
        ]
    };
    add_linetype(doc, "PLAIN", elements());
    add_linetype(
        doc,
        "FLAGGED",
        elements().into_iter().map(empty_shape).collect(),
    );
    let mut plain = Line::from_coords(0.0, 0.0, 0.0, 20.0, 0.0, 0.0);
    plain.common.linetype = "PLAIN".to_string();
    let plain = doc.add_entity(EntityType::Line(plain)).unwrap();
    let mut flagged = Line::from_coords(0.0, 0.0, 0.0, 20.0, 0.0, 0.0);
    flagged.common.linetype = "FLAGGED".to_string();
    let flagged = doc.add_entity(EntityType::Line(flagged)).unwrap();
    (plain, flagged)
}

fn strokes_of(
    scene: &super::Scene,
    handle: Handle,
) -> Vec<(Vec<Vector3>, bool, Option<super::StrokePattern>)> {
    scene
        .strokes
        .iter()
        .filter(|stroke| stroke.source.handle == handle)
        .map(|stroke| {
            (
                stroke.points.clone(),
                stroke.dot,
                stroke.pattern.as_deref().copied(),
            )
        })
        .collect()
}

#[test]
fn empty_shape_marks_cut_like_plain_dashes_and_draw_no_glyph() {
    let mut doc = doc();
    let (plain, flagged) = plain_and_flagged(&mut doc);
    let options = ttf_standard(&mut doc, super::LinetypeMode::Cut);
    let scene = compile(&doc, &options);
    let expected = strokes_of(&scene, plain);
    assert!(expected.len() > 1, "the plain line is cut");
    assert_eq!(strokes_of(&scene, flagged), expected);
    assert!(scene.glyphs.is_empty(), "{} glyph runs", scene.glyphs.len());
}

#[test]
fn empty_shape_marks_keep_a_gpu_pattern_and_draw_no_glyph() {
    let mut doc = doc();
    let (plain, flagged) = plain_and_flagged(&mut doc);
    let options = ttf_standard(&mut doc, super::LinetypeMode::Pattern);
    let scene = compile(&doc, &options);
    let expected = strokes_of(&scene, plain);
    assert_eq!(expected.len(), 1);
    assert!(expected[0].2.is_some(), "the plain line keeps its pattern");
    assert_eq!(strokes_of(&scene, flagged), expected);
    assert!(scene.glyphs.is_empty(), "{} glyph runs", scene.glyphs.len());
}

#[test]
fn empty_text_mark_draws_no_glyph() {
    let mut doc = doc();
    let mut gap = LineTypeElement::space(2.0);
    gap.complex = Some(crate::tables::LineTypeComplexData {
        content: crate::tables::LineTypeComplexContent::Text {
            text: String::new(),
        },
        ..crate::tables::LineTypeComplexData::default()
    });
    add_linetype(&mut doc, "BLANK", vec![LineTypeElement::dash(2.0), gap]);
    let mut line = Line::from_coords(0.0, 0.0, 0.0, 20.0, 0.0, 0.0);
    line.common.linetype = "BLANK".to_string();
    let line = doc.add_entity(EntityType::Line(line)).unwrap();
    let options = ttf_standard(&mut doc, super::LinetypeMode::Pattern);
    let scene = compile(&doc, &options);
    assert!(scene.glyphs.is_empty(), "{} glyph runs", scene.glyphs.len());
    let strokes = strokes_of(&scene, line);
    assert_eq!(strokes.len(), 1);
    assert!(strokes[0].2.is_some(), "the line keeps its pattern");
}

#[test]
fn genuine_text_and_shape_marks_still_draw() {
    // A text mark in a TrueType style: one glyph run per repeat.
    let mut doc = doc();
    let mut gap = LineTypeElement::space(4.0);
    gap.complex = Some(crate::tables::LineTypeComplexData {
        content: crate::tables::LineTypeComplexContent::Text {
            text: "A".to_string(),
        },
        scale: 2.0,
        ..crate::tables::LineTypeComplexData::default()
    });
    add_linetype(&mut doc, "LABELLED", vec![LineTypeElement::dash(4.0), gap]);
    let mut line = Line::from_coords(0.0, 0.0, 0.0, 24.0, 0.0, 0.0);
    line.common.linetype = "LABELLED".to_string();
    doc.add_entity(EntityType::Line(line)).unwrap();
    let options = ttf_standard(&mut doc, super::LinetypeMode::Pattern);
    let scene = compile(&doc, &options);
    assert_eq!(scene.glyphs.len(), 3, "{:?}", scene.glyphs);
    assert!(scene.glyphs.iter().all(|glyph| glyph.text == "A"));

    // A shape mark from a shape file.
    let mut doc = super::tests::doc();
    let mut shapes = TextStyle::new("SHAPES");
    shapes.font_file = "marks.shp".to_string();
    shapes.is_shape_file = true;
    let style = doc.allocate_handle();
    shapes.set_handle(style);
    doc.text_styles.add(shapes).unwrap();
    let mut gap = LineTypeElement::space(4.0);
    gap.complex = Some(crate::tables::LineTypeComplexData {
        content: crate::tables::LineTypeComplexContent::Shape { shape_number: 65 },
        style_handle: style,
        scale: 6.0,
        source_flags: 0x04,
        ..crate::tables::LineTypeComplexData::default()
    });
    add_linetype(&mut doc, "SHAPED", vec![LineTypeElement::dash(4.0), gap]);
    let mut line = Line::from_coords(0.0, 0.0, 0.0, 24.0, 0.0, 0.0);
    line.common.linetype = "SHAPED".to_string();
    let line = doc.add_entity(EntityType::Line(line)).unwrap();
    let mut options = pattern_mode();
    options.font_files.push((
        "marks.shp".to_string(),
        b"*0,4,TEST\n6,2,0,0\n*65,12,A\n1,8,(4,6),8,(4,-6),2,8,(2,0),0\n"
            .to_vec()
            .into(),
    ));
    let scene = compile(&doc, &options);
    assert!(
        strokes_of(&scene, line)
            .iter()
            .any(|(points, _, _)| points.iter().any(|p| p.y > 1.0)),
        "the shape is drawn above the line"
    );
}

#[test]
fn a_shape_mark_is_drawn_from_its_own_file_when_two_styles_share_a_name() {
    // A drawing with xrefs holds one shape style called "SHAPE|REF" for each
    // shape file of theirs.
    let mut doc = doc();
    let mut handles = Vec::new();
    for file in ["other.shp", "marks.shp"] {
        let mut shapes = TextStyle::new("SHAPE|REF");
        shapes.font_file = file.to_string();
        shapes.is_shape_file = true;
        shapes.set_handle(doc.allocate_handle());
        handles.push(shapes.handle);
        doc.text_styles.add_allow_duplicate(shapes);
    }
    for (i, (name, style)) in ["OTHER", "MARKS"].into_iter().zip(handles).enumerate() {
        let mut dash = LineTypeElement::dash(4.0);
        dash.complex = Some(crate::tables::LineTypeComplexData {
            content: crate::tables::LineTypeComplexContent::Shape { shape_number: 65 },
            style_handle: style,
            scale: 6.0,
            source_flags: 0x04,
            ..crate::tables::LineTypeComplexData::default()
        });
        add_linetype(&mut doc, name, vec![dash]);
        let y = i as f64 * 100.0;
        let mut line = Line::from_coords(0.0, y, 0.0, 24.0, y, 0.0);
        line.common.linetype = name.to_string();
        doc.add_entity(EntityType::Line(line)).unwrap();
    }
    // Only one of the two files is there.
    let mut options = CompileOptions::default();
    options.font_files.push((
        "marks.shp".to_string(),
        b"*0,4,TEST\n6,2,0,0\n*65,12,A\n1,8,(4,6),8,(4,-6),2,8,(2,0),0\n".to_vec().into(),
    ));
    let scene = compile(&doc, &options);
    let above = |y: f64| {
        let points = scene.strokes.iter().flat_map(|stroke| &stroke.points);
        points.filter(|p| p.y > y + 1.0 && p.y < y + 50.0).count()
    };
    assert_eq!(above(0.0), 0, "drawn from the other style's file");
    assert!(above(100.0) > 0, "the shape is not drawn");
    assert_eq!(scene.missing_fonts, ["other.shp"]);
}

#[test]
fn shape_mark_in_a_truetype_style_emits_no_empty_glyph_run() {
    // A TrueType font has no shape numbers: whatever the mark, no glyph run
    // without text reaches the scene.
    let mut doc = doc();
    let mut gap = LineTypeElement::space(4.0);
    gap.complex = Some(crate::tables::LineTypeComplexData {
        content: crate::tables::LineTypeComplexContent::Shape { shape_number: 65 },
        scale: 2.0,
        source_flags: 0x04,
        ..crate::tables::LineTypeComplexData::default()
    });
    add_linetype(&mut doc, "TTFSHAPE", vec![LineTypeElement::dash(4.0), gap]);
    let mut line = Line::from_coords(0.0, 0.0, 0.0, 24.0, 0.0, 0.0);
    line.common.linetype = "TTFSHAPE".to_string();
    doc.add_entity(EntityType::Line(line)).unwrap();
    let options = ttf_standard(&mut doc, super::LinetypeMode::Cut);
    let scene = compile(&doc, &options);
    assert!(scene.glyphs.iter().all(|glyph| !glyph.text.is_empty()));
    assert!(scene.glyphs.is_empty(), "{} glyph runs", scene.glyphs.len());
}

#[test]
fn formatted_mtext_wraps_at_its_width() {
    let mut doc = doc();
    let words = "word ".repeat(40);
    let mut mtext = MText::with_value(format!(r"{{\C8;{words}}}"), Vector3::ZERO).with_height(1.0);
    mtext.rectangle_width = 20.0;
    doc.add_entity(EntityType::MText(Box::new(mtext))).unwrap();
    let scene = compile(&doc, &CompileOptions::default());
    let (min, max) = scene.bounds_min_max().unwrap();
    assert!(max.x - min.x < 21.0, "one line {:.2} wide", max.x - min.x);
    assert!(
        max.y - min.y > 5.0,
        "{:.2} tall: not wrapped",
        max.y - min.y
    );
}

#[test]
fn mtext_background_mask_and_frame_are_drawn() {
    let compile_with = |flags: i32| {
        let mut doc = doc();
        let mut mtext = MText::with_value("HUONE 101", Vector3::ZERO).with_height(2.5);
        mtext.background_fill_flags = flags;
        mtext.background_color = Color::from_index(1);
        doc.add_entity(EntityType::MText(Box::new(mtext))).unwrap();
        compile(&doc, &CompileOptions::default())
    };
    let plain = compile_with(0);
    assert!(plain.fills.is_empty());
    let masked = compile_with(1);
    assert_eq!(masked.fills.len(), 1);
    assert!(!masked.fills[0].background);
    assert!(compile_with(3).fills[0].background);
    let framed = compile_with(19);
    assert_eq!(framed.fills.len(), 1);
    assert_eq!(framed.strokes.len(), plain.strokes.len() + 1);
}

/// The strokes of a paragraph are those of the level one carried to its plane, with its slanted run and its frame.
#[test]
fn an_mtext_is_drawn_in_the_plane_it_stands_in() {
    let front = Vector3::new(0.0, -1.0, 0.0);
    let paragraph = |at: Vector3, direction: Vector3, normal: Vector3| {
        let mut text = MText::with_value("AB {\\Q15;C}\\PDE", at);
        text.height = 2.0;
        text.background_fill_flags = 16;
        text.normal = normal;
        text.dwg_x_direction = Some(direction);
        text.rotation = if direction.z == 1.0 { 0.0 } else { direction.y.atan2(direction.x) };
        text
    };
    let strokes = |text: MText| label_strokes(EntityType::MText(Box::new(text)));
    let level = strokes(paragraph(Vector3::ZERO, Vector3::UNIT_X, Vector3::UNIT_Z));
    let carried = |at: Vector3, direction: Vector3, normal: Vector3| -> Vec<Vec<Vector3>> {
        let up = normal.cross(&direction);
        let place = |p: &Vector3| at + direction * p.x + up * p.y;
        level.iter().map(|stroke| stroke.iter().map(place).collect()).collect()
    };
    let at = Vector3::new(10.0, 20.0, 30.0);
    for (name, direction, normal) in [
        ("on a front wall", Vector3::UNIT_X, front),
        ("up a front wall", Vector3::UNIT_Z, front),
        ("climbing a front wall", Vector3::new(0.8, 0.0, 0.6), front),
        ("on a side wall", Vector3::UNIT_Y, Vector3::UNIT_X),
        ("seen from below", Vector3::UNIT_X, -Vector3::UNIT_Z),
    ] {
        assert_same_strokes(name, &strokes(paragraph(at, direction, normal)), &carried(at, direction, normal));
    }
    // An angle set after reading: the direction that came from the file no longer holds.
    let mut turned = paragraph(at, Vector3::UNIT_X, Vector3::UNIT_Z);
    turned.rotation = FRAC_PI_2;
    assert_same_strokes("turned", &strokes(turned), &carried(at, Vector3::UNIT_Y, Vector3::UNIT_Z));
}

/// A leader whose content is a block draws the block, with the values it holds for it.
#[test]
fn a_leader_draws_the_block_it_shows() {
    use crate::entities::{BlockAttribute, MultiLeader};
    let mut doc = doc();
    let block = add_block_line(&mut doc, "BALLOON", Line::from_coords(0.0, 0.0, 0.0, 6.0, 0.0, 0.0));
    let mut number = AttributeDefinition::new("NUM".into(), String::new(), "7".into());
    (number.height, number.common.owner_handle) = (2.0, block);
    let number = doc.add_entity(EntityType::AttributeDefinition(Box::new(number))).unwrap();
    let mut leader = MultiLeader::new();
    let at = Vector3::new(30.0, 10.0, 0.0);
    leader.set_block_content(block, at);
    let mut value = BlockAttribute::new("12");
    value.attribute_definition_handle = Some(number);
    leader.block_attributes.push(value);
    doc.add_entity(EntityType::MultiLeader(Box::new(leader))).unwrap();
    let scene = compile(&doc, &CompileOptions::default());
    let drawn = |stroke: &[Vector3]| scene.strokes.iter().any(|other| same_stroke(&other.points, stroke));
    assert!(drawn(&[at, at + Vector3::new(6.0, 0.0, 0.0)]), "the line of the block");
    let text = label_strokes(EntityType::Text(Box::new(Text::with_value("12", at).with_height(2.0))));
    assert!(!text.is_empty() && text.iter().all(|stroke| drawn(stroke)), "the number");
}

#[test]
fn hatch_over_the_pattern_line_cap_is_a_light_fill() {
    let mut doc = doc();
    let mut pattern = crate::entities::HatchPattern::new("FINE");
    pattern.lines.push(crate::entities::HatchPatternLine {
        angle: 0.0,
        base_point: Vector2::new(0.0, 0.0),
        offset: Vector2::new(0.0, 0.01),
        dash_lengths: Vec::new(),
    });
    let mut hatch = Hatch::with_pattern(pattern);
    let mut path = BoundaryPath::new();
    path.add_edge(BoundaryEdge::Polyline(PolylineEdge::new(
        vec![
            Vector2::new(0.0, 0.0),
            Vector2::new(50.0, 0.0),
            Vector2::new(50.0, 30.0),
            Vector2::new(0.0, 30.0),
        ],
        true,
    )));
    hatch.paths.push(path);
    doc.add_entity(EntityType::Hatch(Box::new(hatch))).unwrap();
    let options = CompileOptions {
        max_hatch_pattern_lines: Some(1_000),
        ..Default::default()
    };
    let scene = compile(&doc, &options);
    assert!(scene.strokes.is_empty());
    assert_eq!(scene.fills.len(), 1);
    assert_eq!(scene.fallbacks.len(), 1);
    assert!(compile(&doc, &CompileOptions::default()).strokes.len() > 2_000);
}

/// #1087: the light fill standing in for an over-dense pattern stays inside
/// the contours. An Outer hatch with a concave ring, a hole in it, a second
/// island and text box paths outside the area paints none of the concavity,
/// the hole, the space between the islands or the text boxes.
#[test]
fn over_dense_outer_hatch_fill_keeps_to_its_contours() {
    use crate::entities::BoundaryPathFlags;
    let mut doc = doc();
    let mut pattern = crate::entities::HatchPattern::new("ANSI31");
    pattern.lines.push(crate::entities::HatchPatternLine {
        angle: std::f64::consts::FRAC_PI_4,
        base_point: Vector2::new(0.0, 0.0),
        offset: Vector2::new(-0.0884, 0.0884),
        dash_lengths: Vec::new(),
    });
    let mut hatch = Hatch::with_pattern(pattern);
    hatch.style = crate::entities::HatchStyleType::Outer;
    let ring = |points: &[(f64, f64)], flags: u32| {
        let mut path = BoundaryPath::new();
        path.flags = BoundaryPathFlags::from_bits(flags);
        path.add_edge(BoundaryEdge::Polyline(PolylineEdge::new(
            points.iter().map(|&(x, y)| Vector2::new(x, y)).collect(),
            true,
        )));
        path
    };
    // An L: the concavity is the square (20..40, 20..40).
    hatch.paths.push(ring(
        &[
            (0.0, 0.0),
            (40.0, 0.0),
            (40.0, 20.0),
            (20.0, 20.0),
            (20.0, 40.0),
            (0.0, 40.0),
        ],
        1,
    ));
    hatch.paths.push(ring(
        &[(4.0, 4.0), (10.0, 4.0), (10.0, 10.0), (4.0, 10.0)],
        0,
    ));
    hatch.paths.push(ring(
        &[(60.0, 0.0), (80.0, 0.0), (80.0, 20.0), (60.0, 20.0)],
        1,
    ));
    // Label boxes outside the area, one bridging the islands' gap.
    hatch.paths.push(ring(
        &[(42.0, 5.0), (58.0, 5.0), (58.0, 9.0), (42.0, 9.0)],
        8,
    ));
    hatch.paths.push(ring(
        &[(25.0, 25.0), (35.0, 25.0), (35.0, 30.0), (25.0, 30.0)],
        8,
    ));
    doc.add_entity(EntityType::Hatch(Box::new(hatch))).unwrap();
    let options = CompileOptions {
        max_hatch_pattern_lines: Some(16),
        ..Default::default()
    };
    let scene = compile(&doc, &options);
    assert_eq!(scene.fallbacks.len(), 1);
    assert_eq!(scene.fills.len(), 1);
    let painted = |x: f64, y: f64| {
        scene.fills[0].triangles.as_chunks::<3>().0.iter().any(|t| {
            let side = |a: Vector3, b: Vector3| (b.x - a.x) * (y - a.y) - (b.y - a.y) * (x - a.x);
            let (d1, d2, d3) = (side(t[0], t[1]), side(t[1], t[2]), side(t[2], t[0]));
            !((d1 < 0.0 || d2 < 0.0 || d3 < 0.0) && (d1 > 0.0 || d2 > 0.0 || d3 > 0.0))
        })
    };
    assert!(painted(2.0, 30.0), "the L's band is painted");
    assert!(painted(70.0, 10.0), "the second island is painted");
    for (x, y, what) in [
        (30.0, 32.0, "the concavity"),
        (7.0, 7.0, "the hole"),
        (50.0, 7.0, "the text box between the islands"),
        (50.0, 15.0, "the space between the islands"),
        (30.0, 27.0, "the text box in the concavity"),
    ] {
        assert!(!painted(x, y), "{what} at ({x}, {y}) is painted");
    }
}

/// #1087: a text box that starts inside a concave ring and crosses into its
/// concavity cuts no hole that leaks: the fill keeps out of the concavity.
#[test]
fn over_dense_hatch_fill_ignores_a_text_box_crossing_its_ring() {
    use crate::entities::BoundaryPathFlags;
    let mut doc = doc();
    let mut pattern = crate::entities::HatchPattern::new("ANSI31");
    pattern.lines.push(crate::entities::HatchPatternLine {
        angle: std::f64::consts::FRAC_PI_4,
        base_point: Vector2::new(0.0, 0.0),
        offset: Vector2::new(-0.0884, 0.0884),
        dash_lengths: Vec::new(),
    });
    let mut hatch = Hatch::with_pattern(pattern);
    let ring = |points: &[(f64, f64)], flags: u32| {
        let mut path = BoundaryPath::new();
        path.flags = BoundaryPathFlags::from_bits(flags);
        path.add_edge(BoundaryEdge::Polyline(PolylineEdge::new(
            points.iter().map(|&(x, y)| Vector2::new(x, y)).collect(),
            true,
        )));
        path
    };
    hatch.paths.push(ring(
        &[
            (0.0, 0.0),
            (40.0, 0.0),
            (40.0, 20.0),
            (20.0, 20.0),
            (20.0, 40.0),
            (0.0, 40.0),
        ],
        1,
    ));
    // Starts inside the L, crosses the concavity and leaves through its far side.
    hatch.paths.push(ring(
        &[(10.0, 18.0), (38.0, 18.0), (38.0, 24.0), (10.0, 24.0)],
        8,
    ));
    doc.add_entity(EntityType::Hatch(Box::new(hatch))).unwrap();
    let options = CompileOptions {
        max_hatch_pattern_lines: Some(16),
        ..Default::default()
    };
    let scene = compile(&doc, &options);
    assert_eq!(scene.fills.len(), 1);
    let painted = |x: f64, y: f64| {
        scene.fills[0].triangles.as_chunks::<3>().0.iter().any(|t| {
            let side = |a: Vector3, b: Vector3| (b.x - a.x) * (y - a.y) - (b.y - a.y) * (x - a.x);
            let (d1, d2, d3) = (side(t[0], t[1]), side(t[1], t[2]), side(t[2], t[0]));
            !((d1 < 0.0 || d2 < 0.0 || d3 < 0.0) && (d1 > 0.0 || d2 > 0.0 || d3 > 0.0))
        })
    };
    assert!(painted(2.0, 30.0), "the L's band is painted");
    for (x, y) in [(25.0, 22.0), (30.0, 32.0), (35.0, 30.0)] {
        assert!(!painted(x, y), "the concavity at ({x}, {y}) is painted");
    }
    let area: f64 = scene.fills[0]
        .triangles
        .as_chunks::<3>().0.iter()
        .map(|t| ((t[1].x - t[0].x) * (t[2].y - t[0].y) - (t[2].x - t[0].x) * (t[1].y - t[0].y)).abs() / 2.0)
        .sum();
    assert!(
        (area - 1200.0).abs() < 1e-6,
        "the fill covers {area}, the L 1200"
    );
}

/// #1087: a text box that lies inside its ring but overlaps another hole of
/// that ring (an island or another text box) cuts no hole: overlapping holes
/// make the triangulation spill past the boundary.
#[test]
fn over_dense_hatch_fill_ignores_a_text_box_overlapping_another_hole() {
    use crate::entities::BoundaryPathFlags;
    let ring = |points: &[(f64, f64)], flags: u32| {
        let mut path = BoundaryPath::new();
        path.flags = BoundaryPathFlags::from_bits(flags);
        path.add_edge(BoundaryEdge::Polyline(PolylineEdge::new(
            points.iter().map(|&(x, y)| Vector2::new(x, y)).collect(),
            true,
        )));
        path
    };
    let l = [
        (0.0, 0.0),
        (40.0, 0.0),
        (40.0, 20.0),
        (20.0, 20.0),
        (20.0, 40.0),
        (0.0, 40.0),
    ];
    let island = [(2.0, 12.0), (18.0, 12.0), (18.0, 18.0), (2.0, 18.0)];
    // Each box lies wholly inside the L; the first overlaps the island, the
    // third the second (kept, being listed first).
    let boxes = [
        [(4.0, 15.0), (16.0, 15.0), (16.0, 26.0), (4.0, 26.0)],
        [(30.0, 2.0), (38.0, 2.0), (38.0, 10.0), (30.0, 10.0)],
        [(24.0, 4.0), (34.0, 4.0), (34.0, 8.0), (24.0, 8.0)],
    ];
    for style in [
        crate::entities::HatchStyleType::Outer,
        crate::entities::HatchStyleType::Normal,
    ] {
        let mut doc = doc();
        let mut pattern = crate::entities::HatchPattern::new("ANSI31");
        pattern.lines.push(crate::entities::HatchPatternLine {
            angle: std::f64::consts::FRAC_PI_4,
            base_point: Vector2::new(0.0, 0.0),
            offset: Vector2::new(-0.0884, 0.0884),
            dash_lengths: Vec::new(),
        });
        let mut hatch = Hatch::with_pattern(pattern);
        hatch.style = style;
        hatch.paths.push(ring(&l, 1));
        hatch.paths.push(ring(&island, 16));
        for b in &boxes {
            hatch.paths.push(ring(b, 8));
        }
        doc.add_entity(EntityType::Hatch(Box::new(hatch))).unwrap();
        let options = CompileOptions {
            max_hatch_pattern_lines: Some(16),
            ..Default::default()
        };
        let scene = compile(&doc, &options);
        assert_eq!(scene.fills.len(), 1);
        let triangles = &scene.fills[0].triangles;
        let painted = |x: f64, y: f64| {
            triangles.as_chunks::<3>().0.iter().any(|t| {
                let side = |a: Vector3, b: Vector3| (b.x - a.x) * (y - a.y) - (b.y - a.y) * (x - a.x);
                let (d1, d2, d3) = (side(t[0], t[1]), side(t[1], t[2]), side(t[2], t[0]));
                !((d1 < 0.0 || d2 < 0.0 || d3 < 0.0) && (d1 > 0.0 || d2 > 0.0 || d3 > 0.0))
            })
        };
        for (x, y) in [(25.0, 22.0), (30.0, 32.0), (35.0, 30.0), (22.0, 38.0)] {
            assert!(
                !painted(x, y),
                "{style:?}: the concavity at ({x}, {y}) is painted"
            );
        }
        assert!(painted(2.0, 30.0), "{style:?}: the L's band is painted");
        assert!(!painted(10.0, 13.0), "{style:?}: the island is painted");
        // The box listed first keeps its label clear; the ones that overlap
        // a hole do not.
        assert!(
            !painted(34.0, 9.0),
            "{style:?}: the kept text box is painted"
        );
        assert!(
            painted(26.0, 6.0),
            "{style:?}: the dropped text box is not painted"
        );
        assert!(
            painted(10.0, 22.0),
            "{style:?}: the box over the island is not painted"
        );
        let area: f64 = triangles
            .as_chunks::<3>().0.iter()
            .map(|t| ((t[1].x - t[0].x) * (t[2].y - t[0].y) - (t[2].x - t[0].x) * (t[1].y - t[0].y)).abs() / 2.0)
            .sum();
        // The L (1200) less the island (96) and the kept box (64).
        assert!(
            (area - 1040.0).abs() < 1e-6,
            "{style:?}: the fill covers {area}"
        );
    }
}

// Text as AutoCAD lays it out. The stroke font of these tests is the `A` of
// `mini_shape_dir`: 6 units high, 8 of ink and 10 of advance; a space, which
// the font lacks, advances 3.6.

/// A document whose Standard style draws with the `A` font, and the options
/// that find it.
fn mini_text_doc(name: &str) -> (CadDocument, CompileOptions) {
    let mut doc = doc();
    doc.text_styles.get_mut("Standard").unwrap().font_file = "mini".to_string();
    let mut options = CompileOptions::default();
    options.font_dirs.push(mini_shape_dir(name));
    (doc, options)
}

/// An MTEXT 6 high at the origin, without a defined width.
fn mini_mtext(value: &str) -> MText {
    let mut mtext = MText::with_value(value, Vector3::ZERO).with_height(6.0);
    mtext.rectangle_width = 0.0;
    mtext
}

fn mini_mtext_scene(name: &str, mtext: MText) -> super::Scene {
    let (mut doc, options) = mini_text_doc(name);
    doc.add_entity(EntityType::MText(Box::new(mtext))).unwrap();
    compile(&doc, &options)
}

/// Where each `A` of the scene starts on its baseline, from the top line
/// down and from left to right, in hundredths.
fn letter_starts(scene: &super::Scene) -> Vec<(f64, f64)> {
    let round = |v: f64| (v * 100.0).round() / 100.0;
    let mut starts: Vec<(f64, f64)> = scene
        .strokes
        .iter()
        .filter(|stroke| stroke.points.len() == 3)
        .map(|stroke| {
            let low = |pick: fn(&Vector3) -> f64| {
                stroke.points.iter().map(pick).fold(f64::INFINITY, f64::min)
            };
            (round(low(|p| p.x)) + 0.0, round(low(|p| p.y)) + 0.0)
        })
        .collect();
    starts.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.total_cmp(&b.0)));
    starts
}

/// The straight strokes of the scene, each as (x, y) of its two ends.
fn rules_of(scene: &super::Scene) -> Vec<[(f64, f64); 2]> {
    let round = |v: f64| (v * 100.0).round() / 100.0 + 0.0;
    scene
        .strokes
        .iter()
        .filter(|stroke| stroke.points.len() == 2)
        .map(|stroke| stroke.points.clone())
        .map(|p| {
            [
                (round(p[0].x), round(p[0].y)),
                (round(p[1].x), round(p[1].y)),
            ]
        })
        .collect()
}

#[test]
fn mtext_attachment_places_plain_and_formatted_text_alike() {
    use crate::entities::AttachmentPoint as At;
    // Two lines of one `A`: 10 wide, baselines 10 apart, 16 from top to bottom.
    let cases = [
        (At::TopLeft, 0.0, -6.0),
        (At::TopCenter, -5.0, -6.0),
        (At::TopRight, -10.0, -6.0),
        (At::MiddleLeft, 0.0, 2.0),
        (At::MiddleCenter, -5.0, 2.0),
        (At::MiddleRight, -10.0, 2.0),
        (At::BottomLeft, 0.0, 10.0),
        (At::BottomCenter, -5.0, 10.0),
        (At::BottomRight, -10.0, 10.0),
    ];
    for value in [r"A\PA", r"{\C1;A}\PA"] {
        for (attachment, x, first) in cases {
            let mut mtext = mini_mtext(value);
            mtext.attachment_point = attachment;
            let starts = letter_starts(&mini_mtext_scene("acadrust-render-mtext-attach", mtext));
            assert_eq!(
                starts,
                [(x, first), (x, first - 10.0)],
                "{value} attached {attachment:?}"
            );
        }
    }
}

#[test]
fn mtext_wraps_by_the_advances_of_its_font() {
    // "A A" is 23.6 wide and a third word would reach 37.2: two lines of two.
    let mut mtext = mini_mtext("A A A A");
    mtext.rectangle_width = 30.0;
    let starts = letter_starts(&mini_mtext_scene("acadrust-render-mtext-wrap", mtext));
    assert_eq!(
        starts,
        [(0.0, -6.0), (13.6, -6.0), (0.0, -16.0), (13.6, -16.0)]
    );
    // A word longer than the width is not cut, and a width of 0 never wraps.
    let mut long = mini_mtext("AAAA A");
    long.rectangle_width = 30.0;
    let starts = letter_starts(&mini_mtext_scene("acadrust-render-mtext-wrap", long));
    assert_eq!(starts.iter().filter(|start| start.1 == -6.0).count(), 4);
    assert_eq!(starts[4], (0.0, -16.0));
    let unbounded = letter_starts(&mini_mtext_scene(
        "acadrust-render-mtext-wrap",
        mini_mtext("A A A A"),
    ));
    assert!(
        unbounded.iter().all(|start| start.1 == -6.0),
        "{unbounded:?}"
    );
}

#[test]
fn mtext_underline_overline_and_strike_are_strokes_in_the_run_colour() {
    for (code, y) in [(r"\L", -7.2), (r"\O", 1.2), (r"\K", -3.0)] {
        let off = code.to_lowercase();
        let value = format!(r"{{\C1;{code}A A{off}}} A");
        let scene = mini_mtext_scene("acadrust-render-mtext-rules", mini_mtext(&value));
        assert_eq!(rules_of(&scene), [[(0.0, y), (23.6, y)]], "{value}");
        let rule = scene.strokes.iter().find(|s| s.points.len() == 2).unwrap();
        assert_eq!(rule.style.rgb, [255, 0, 0], "{value}");
        assert_eq!(letter_starts(&scene).len(), 3);
    }
}

#[test]
fn mtext_stacks_are_drawn_by_their_kind() {
    // The halves are as high as their run: the lower on the baseline, the
    // upper a third of a height over it, the bar halfway between.
    let stack = |value: &str| mini_mtext_scene("acadrust-render-mtext-stack", mini_mtext(value));
    let fraction = stack(r"\SAA/A;");
    assert_eq!(
        letter_starts(&fraction),
        [(0.0, -6.0), (10.0, -6.0), (5.0, -14.0)]
    );
    assert_eq!(rules_of(&fraction), [[(0.0, -7.0), (20.0, -7.0)]]);
    let tolerance = stack(r"\SAA^A;");
    assert_eq!(
        letter_starts(&tolerance),
        [(0.0, -6.0), (10.0, -6.0), (0.0, -14.0)]
    );
    assert!(rules_of(&tolerance).is_empty());
    let diagonal = stack(r"\SA#A;");
    assert_eq!(letter_starts(&diagonal), [(0.0, -6.0), (13.0, -12.0)]);
    let slash = rules_of(&diagonal);
    assert_eq!(slash, [[(10.6, -12.0), (12.4, 0.0)]]);
}

#[test]
fn mtext_paragraph_alignment_and_tabs_place_the_runs() {
    let starts = |value: &str| {
        let mut mtext = mini_mtext(value);
        mtext.rectangle_width = 40.0;
        letter_starts(&mini_mtext_scene("acadrust-render-mtext-para", mtext))
    };
    assert_eq!(starts(r"\pqc;A"), [(15.0, -6.0)]);
    assert_eq!(starts(r"\pqr;A"), [(30.0, -6.0)]);
    assert_eq!(starts(r"\pt25;A^IA"), [(0.0, -6.0), (25.0, -6.0)]);
    assert_eq!(starts(r"\ptr25;A^IA"), [(0.0, -6.0), (15.0, -6.0)]);
    assert_eq!(starts(r"\pi4,l2;A"), [(6.0, -6.0)]);
}

#[test]
fn mtext_line_spacing_follows_its_style() {
    use crate::entities::LineSpacingStyle;
    let baselines = |style: LineSpacingStyle| -> Vec<f64> {
        let mut mtext = mini_mtext(r"A\P{\H2x;A}\PA");
        mtext.line_spacing_style = style;
        let scene = mini_mtext_scene("acadrust-render-mtext-spacing", mtext);
        letter_starts(&scene).iter().map(|start| start.1).collect()
    };
    // At least: the line of the taller run takes more room, above and below.
    assert_eq!(baselines(LineSpacingStyle::AtLeast), [-6.0, -22.0, -34.0]);
    assert_eq!(baselines(LineSpacingStyle::Exactly), [-6.0, -16.0, -26.0]);
}

#[test]
fn mtext_columns_flow_across_the_gutter() {
    let mut mtext = mini_mtext(r"A\PA\PA\PA");
    mtext.rectangle_width = 20.0;
    mtext.rectangle_height = Some(18.0);
    mtext.column_data.column_type = 1;
    mtext.column_data.column_count = 2;
    mtext.column_data.width = 20.0;
    mtext.column_data.gutter = 5.0;
    let flow = |mtext: &MText| {
        letter_starts(&mini_mtext_scene(
            "acadrust-render-mtext-columns",
            mtext.clone(),
        ))
    };
    assert_eq!(
        flow(&mtext),
        [(0.0, -6.0), (25.0, -6.0), (0.0, -16.0), (25.0, -16.0)]
    );
    // Reversed, the text starts in the last column.
    let mut reversed = mtext.clone();
    reversed.value = r"A\PA\PA".to_string();
    reversed.column_data.flow_reversed = true;
    assert_eq!(flow(&reversed), [(0.0, -6.0), (25.0, -6.0), (25.0, -16.0)]);
}

#[test]
fn mtext_mask_fits_the_laid_out_text_for_any_attachment() {
    use crate::entities::AttachmentPoint as At;
    // One `A`: ink 8 wide and 6 high; a factor of 1.5 adds half a height.
    for (attachment, left, bottom) in [
        (At::TopLeft, 0.0, -6.0),
        (At::MiddleCenter, -5.0, -3.0),
        (At::BottomRight, -10.0, 0.0),
    ] {
        let mut mtext = mini_mtext(r"{\C1;A}");
        mtext.attachment_point = attachment;
        mtext.background_fill_flags = 1 | 16;
        mtext.background_scale = 1.5;
        mtext.background_color = Color::from_index(5);
        let scene = mini_mtext_scene("acadrust-render-mtext-mask", mtext);
        assert_eq!(scene.fills.len(), 1);
        let (min, max) = scene.fills[0].triangles.iter().fold(
            ([f64::MAX; 2], [f64::MIN; 2]),
            |(min, max), p| {
                (
                    [min[0].min(p.x), min[1].min(p.y)],
                    [max[0].max(p.x), max[1].max(p.y)],
                )
            },
        );
        let expected = ([left - 3.0, bottom - 3.0], [left + 11.0, bottom + 9.0]);
        for (got, want) in [min, max]
            .iter()
            .flatten()
            .zip([expected.0, expected.1].iter().flatten())
        {
            assert!((got - want).abs() < 1e-6, "{attachment:?}: {min:?} {max:?}");
        }
        // The mask comes with the text of its entity, the frame around it.
        assert!(scene
            .strokes
            .iter()
            .all(|s| s.order == scene.fills[0].order));
        assert!(scene.strokes.iter().any(|s| s.points.len() == 5));
    }
    // With a defined width the mask is as wide as it.
    let mut wide = mini_mtext("A");
    wide.rectangle_width = 50.0;
    wide.background_fill_flags = 1;
    wide.background_scale = 1.0;
    let scene = mini_mtext_scene("acadrust-render-mtext-mask", wide);
    let right = scene.fills[0]
        .triangles
        .iter()
        .map(|p| p.x)
        .fold(f64::MIN, f64::max);
    assert!((right - 50.0).abs() < 1e-6, "{right}");
}

/// The test TrueType font and the part of its em an `H` is high.
#[cfg(feature = "render")]
fn test_ttf() -> (fontdue::Font, f64) {
    let font = fontdue::Font::from_bytes(
        &include_bytes!("../../tests/data/acadrust-test.ttf")[..],
        fontdue::FontSettings::default(),
    )
    .unwrap();
    let cap = super::ttf_metrics::cap_ratio(&font);
    (font, cap)
}

/// Width `text` is drawn at in the test TrueType font at `height`.
#[cfg(feature = "render")]
fn ttf_width(text: &str, height: f64) -> f64 {
    let (font, cap) = test_ttf();
    text.chars()
        .map(|ch| f64::from(font.metrics(ch, 1.0).advance_width))
        .sum::<f64>()
        * height
        / cap
}

#[test]
#[cfg(feature = "render")]
fn truetype_text_is_sized_by_its_capitals() {
    // The run keeps the text height, which is the height of an `H`: its em
    // is `height / cap_ratio`, and so are the advances of what follows it.
    let (_, cap) = test_ttf();
    assert!(cap > 0.3 && cap < 1.0, "cap ratio {cap}");
    let mut doc = doc();
    let options = ttf_standard(&mut doc, super::LinetypeMode::Cut);
    let mut mtext = MText::with_value(r"HH{\C1;H}", Vector3::ZERO).with_height(10.0);
    mtext.rectangle_width = 0.0;
    doc.add_entity(EntityType::MText(Box::new(mtext))).unwrap();
    let scene = compile(&doc, &options);
    assert_eq!(scene.glyphs.len(), 2);
    assert_eq!(scene.glyphs[0].height, 10.0);
    let second = scene.glyphs[1].anchor.x;
    assert!(
        (second - ttf_width("HH", 10.0)).abs() < 1e-6,
        "the second run starts at {second}, not {}",
        ttf_width("HH", 10.0)
    );
}

#[test]
#[cfg(feature = "render")]
fn truetype_mtext_wraps_by_cap_sized_advances() {
    let mut doc = doc();
    let options = ttf_standard(&mut doc, super::LinetypeMode::Cut);
    // Wide enough for "HH HH" with an em of the text height, not for the
    // em it is drawn at.
    let mut mtext = MText::with_value("HH HH", Vector3::ZERO).with_height(10.0);
    mtext.rectangle_width = (ttf_width("HH HH", 10.0) + ttf_width("HH", 10.0)) / 2.0;
    doc.add_entity(EntityType::MText(Box::new(mtext))).unwrap();
    let scene = compile(&doc, &options);
    let texts: Vec<&str> = scene.glyphs.iter().map(|run| run.text.as_str()).collect();
    assert_eq!(texts, ["HH", "HH"]);
}

/// A TEXT of the test TrueType font between (0, 0) and (40, 0).
#[cfg(feature = "render")]
fn ttf_between(horizontal: crate::entities::TextHorizontalAlignment) -> super::GlyphRun {
    let mut doc = doc();
    let options = ttf_standard(&mut doc, super::LinetypeMode::Cut);
    let mut text = Text::with_value("HH", Vector3::ZERO).with_height(2.0);
    text.alignment_point = Some(Vector3::new(40.0, 0.0, 0.0));
    text.horizontal_alignment = horizontal;
    doc.add_entity(EntityType::Text(Box::new(text))).unwrap();
    let scene = compile(&doc, &options);
    assert_eq!(scene.glyphs.len(), 1);
    scene.glyphs[0].clone()
}

#[test]
#[cfg(feature = "render")]
fn truetype_aligned_and_fit_text_starts_at_its_first_point() {
    use crate::entities::TextHorizontalAlignment as H;
    let natural = ttf_width("HH", 2.0);
    // Fit keeps the height and stretches the width over the two points.
    let fit = ttf_between(H::Fit);
    assert_eq!(fit.anchor, Vector3::ZERO);
    assert_eq!((fit.horizontal, fit.height), (0, 2.0));
    assert!(
        (fit.width_factor - 40.0 / natural).abs() < 1e-5,
        "{}",
        fit.width_factor
    );
    // Aligned keeps the proportions: the height grows with the width.
    let aligned = ttf_between(H::Aligned);
    assert_eq!(aligned.anchor, Vector3::ZERO);
    assert_eq!(aligned.horizontal, 0);
    assert!(
        (aligned.height - 2.0 * 40.0 / natural).abs() < 1e-5,
        "{}",
        aligned.height
    );
    assert!((aligned.width_factor - 1.0).abs() < 1e-9);
}

#[test]
fn stroke_aligned_and_fit_text_spans_its_two_points() {
    use crate::entities::TextHorizontalAlignment as H;
    let extent = |horizontal: H| {
        let (mut doc, options) = mini_text_doc("acadrust-render-text-fit");
        // Two letters: 20 of advance, 18 of ink.
        let mut text = Text::with_value("AA", Vector3::new(0.0, 5.0, 0.0)).with_height(6.0);
        text.alignment_point = Some(Vector3::new(40.0, 5.0, 0.0));
        text.horizontal_alignment = horizontal;
        doc.add_entity(EntityType::Text(Box::new(text))).unwrap();
        compile(&doc, &options).bounds_min_max().unwrap()
    };
    let (min, max) = extent(H::Fit);
    assert_eq!((min.x, min.y), (0.0, 5.0));
    assert!(
        (max.x - 36.0).abs() < 1e-9 && (max.y - 11.0).abs() < 1e-9,
        "{max:?}"
    );
    let (min, max) = extent(H::Aligned);
    assert_eq!((min.x, min.y), (0.0, 5.0));
    assert!(
        (max.x - 36.0).abs() < 1e-9 && (max.y - 17.0).abs() < 1e-9,
        "{max:?}"
    );
}

/// Lowest and highest ink of the TEXT "g" justified at the origin.
fn justified_g(
    horizontal: crate::entities::TextHorizontalAlignment,
    vertical: crate::entities::TextVerticalAlignment,
) -> (f64, f64) {
    let mut text = Text::with_value("g", Vector3::ZERO).with_height(CODE_TEXT_HEIGHT);
    text.alignment_point = Some(Vector3::ZERO);
    text.horizontal_alignment = horizontal;
    text.vertical_alignment = vertical;
    let strokes = label_strokes(EntityType::Text(Box::new(text)));
    let ys = || strokes.iter().flatten().map(|point| point.y);
    (
        ys().fold(f64::INFINITY, f64::min),
        ys().fold(f64::NEG_INFINITY, f64::max),
    )
}

#[test]
fn bottom_text_stands_on_the_font_descent_and_baseline_text_on_its_letters() {
    use crate::entities::{TextHorizontalAlignment as H, TextVerticalAlignment as V};
    let (baseline, _) = justified_g(H::Center, V::Baseline);
    assert!(
        baseline < -0.1 * CODE_TEXT_HEIGHT,
        "the g descends to {baseline}"
    );
    // Bottom text stands on the descent the font declares, which the tail of
    // this `g` does not reach all the way down: it ends a little over the
    // point, never under it.
    let (bottom, _) = justified_g(H::Center, V::Bottom);
    assert!(
        bottom > -1e-9 && bottom < 0.05 * CODE_TEXT_HEIGHT,
        "the descender ends at {bottom}"
    );
    assert!(bottom - baseline > 0.1 * CODE_TEXT_HEIGHT);
}

#[test]
fn middle_text_is_centred_on_its_ink() {
    use crate::entities::{TextHorizontalAlignment as H, TextVerticalAlignment as V};
    let (low, high) = justified_g(H::Middle, V::Baseline);
    assert!((low + high).abs() < 1e-9, "ink from {low} to {high}");
    // Middle centre is centred on the capitals instead.
    let (low, high) = justified_g(H::Center, V::Middle);
    assert!(
        low + high < -0.1 * CODE_TEXT_HEIGHT,
        "ink from {low} to {high}"
    );
}

#[test]
fn text_points_are_in_the_plane_of_its_normal() {
    // A normal of -Z mirrors the plane about the Y axis: x is negated.
    let (mut doc, options) = mini_text_doc("acadrust-render-text-ocs");
    let mut text = Text::with_value("A", Vector3::new(5.0, 2.0, 0.0)).with_height(6.0);
    text.normal = Vector3::new(0.0, 0.0, -1.0);
    doc.add_entity(EntityType::Text(Box::new(text))).unwrap();
    let mut attribute = AttributeDefinition::constant("A", "A").with_height(6.0);
    attribute.insertion_point = Vector3::new(5.0, 20.0, 0.0);
    attribute.normal = Vector3::new(0.0, 0.0, -1.0);
    doc.add_entity(EntityType::AttributeDefinition(Box::new(attribute)))
        .unwrap();
    let scene = compile(&doc, &options);
    assert_eq!(scene.strokes.len(), 2);
    for (stroke, y) in scene.strokes.iter().zip([2.0, 20.0]) {
        let xs = || stroke.points.iter().map(|point| point.x);
        assert_eq!(xs().fold(f64::NEG_INFINITY, f64::max), -5.0);
        assert_eq!(xs().fold(f64::INFINITY, f64::min), -13.0);
        assert_eq!(stroke.points[0].y, y);
    }
}

/// A block `TAGGED` holding `definition`, inserted at the origin with
/// `attributes`; the scene of it with the `A` font.
fn tagged_insert_scene(
    name: &str,
    definition: Option<AttributeDefinition>,
    attributes: Vec<crate::entities::AttributeEntity>,
    edit: impl FnOnce(&mut CadDocument, &mut Insert),
) -> super::Scene {
    let (mut doc, options) = mini_text_doc(name);
    let mut record = BlockRecord::new("TAGGED");
    let block = doc.allocate_handle();
    record.set_handle(block);
    doc.block_records.add(record).unwrap();
    if let Some(mut definition) = definition {
        definition.common.owner_handle = block;
        doc.add_entity(EntityType::AttributeDefinition(Box::new(definition)))
            .unwrap();
    }
    let mut insert = Insert::new("TAGGED", Vector3::ZERO);
    insert.attributes = attributes;
    edit(&mut doc, &mut insert);
    doc.add_entity(EntityType::Insert(Box::new(insert))).unwrap();
    compile(&doc, &options)
}

fn mini_attribute(value: &str) -> crate::entities::AttributeEntity {
    let mut attribute = crate::entities::AttributeEntity::new("TAG".to_string(), value.to_string());
    attribute.height = 6.0;
    attribute
}

#[test]
fn constant_attdef_is_drawn_with_each_insert_of_its_block() {
    let scene = |definition: AttributeDefinition| {
        tagged_insert_scene(
            "acadrust-render-attdef-constant",
            Some(definition.with_height(6.0)),
            Vec::new(),
            |_, _| {},
        )
    };
    // The value, not the tag: one `A`, not three.
    let constant = scene(AttributeDefinition::constant("AAA", "A"));
    assert_eq!(letter_starts(&constant), [(0.0, 0.0)]);
    // A definition that is not constant is stood in for by the insert's
    // attributes, and an invisible one is not shown.
    let variable = scene(AttributeDefinition::new(
        "AAA".to_string(),
        String::new(),
        "A".to_string(),
    ));
    assert!(variable.strokes.is_empty());
    let hidden = scene(AttributeDefinition::constant("AAA", "A").with_invisible());
    assert!(hidden.strokes.is_empty());
}

#[test]
fn multiline_attribute_is_laid_out_as_mtext() {
    let mut attribute = mini_attribute(r"A\PA");
    attribute.is_multiline = true;
    let mut embedded = mini_mtext(r"A\PA");
    embedded.insertion_point = Vector3::new(0.0, 6.0, 0.0);
    attribute.embedded_mtext = Some(Box::new(embedded));
    let scene = tagged_insert_scene(
        "acadrust-render-attrib-multiline",
        None,
        vec![attribute],
        |_, _| {},
    );
    assert_eq!(letter_starts(&scene), [(0.0, 0.0), (0.0, -10.0)]);
}

#[test]
fn byblock_attribute_takes_the_colour_of_its_insert() {
    let mut attribute = mini_attribute("A");
    attribute.common.color = Color::ByBlock;
    let scene = tagged_insert_scene(
        "acadrust-render-attrib-byblock",
        None,
        vec![attribute],
        |_, insert| insert.common.color = Color::from_index(1),
    );
    assert_eq!(scene.strokes.len(), 1);
    assert_eq!(scene.strokes[0].style.rgb, [255, 0, 0]);
}

#[test]
fn attmode_overrides_the_invisible_flag_of_attributes() {
    let strokes = |mode: i16, invisible: bool| {
        let mut attribute = mini_attribute("A");
        attribute.flags.invisible = invisible;
        tagged_insert_scene(
            "acadrust-render-attrib-attmode",
            Some(AttributeDefinition::constant("C", "A").with_height(6.0)),
            vec![attribute],
            |doc, _| doc.header.attribute_visibility = mode,
        )
        .strokes
        .len()
    };
    // The attribute and the constant definition of the block.
    assert_eq!(strokes(1, false), 2);
    assert_eq!(strokes(1, true), 1);
    assert_eq!(strokes(2, true), 2);
    assert_eq!(strokes(0, false), 0);
}

#[test]
fn text_strike_through_code_draws_a_line_through_the_span() {
    assert_decorated("A%%kB%%kC", "ABC", "A", "B", (0.5 - 1e-9, 0.5 + 1e-9));
}

#[test]
fn text_escapes_and_code_page_characters_draw_their_glyphs() {
    assert_same_strokes(
        r"\U+00D8",
        &text_strokes(r"\U+00D825"),
        &text_strokes("Ø25"),
    );
    // %%nnn is a byte of the drawing's code page: 200 is Č in 1250, È in
    // 1252. A font numbered by bytes (a `shapes` file) draws its shape 200
    // for either: the stroke that goes up.
    let paged = |page: &str| {
        let mut doc = doc();
        doc.header.code_page = page.to_string();
        doc.text_styles.get_mut("Standard").unwrap().font_file = "paged.shp".to_string();
        doc.add_entity(EntityType::Text(
            Box::new(Text::with_value("%%200", Vector3::ZERO).with_height(6.0)),
        ))
        .unwrap();
        let mut options = CompileOptions::default();
        options.font_files.push((
            "paged.shp".to_string(),
            b"*0,4,TEST\n6,2,0,0\n*200,5,EG\n1,8,(0,6),0\n*268,5,CC\n1,8,(4,0),0\n"
                .to_vec()
                .into(),
        ));
        let scene = compile(&doc, &options);
        assert_eq!(scene.strokes.len(), 1, "{page}");
        scene.strokes[0].points[1]
    };
    assert_eq!(paged("ANSI_1250"), Vector3::new(0.0, 6.0, 0.0));
    assert_eq!(paged("ANSI_1252"), Vector3::new(0.0, 6.0, 0.0));
}

#[test]
#[cfg(feature = "render")]
fn glyph_run_bounds_follow_the_cap_sized_width() {
    let mut doc = doc();
    let options = ttf_standard(&mut doc, super::LinetypeMode::Cut);
    doc.add_entity(EntityType::Text(
        Box::new(Text::with_value("HHHHHHHHHH", Vector3::ZERO).with_height(10.0)),
    ))
    .unwrap();
    let scene = compile(&doc, &options);
    let (_, max) = scene.bounds_min_max().unwrap();
    let drawn = ttf_width("HHHHHHHHHH", 10.0);
    assert!(
        max.x > 0.75 * drawn,
        "bounds end at {} for a run {drawn} wide",
        max.x
    );
}

/// Pixel tests of the wgpu draw path: draw order, precision far from the
/// origin, colours, joins and linetype patterns.
///
/// Each returns early on a machine without a wgpu adapter. Set
/// `ACADRUST_REQUIRE_GPU` to make that a failure instead, so a run that was
/// meant to draw cannot pass by skipping.
#[cfg(feature = "gpu")]
mod gpu_draw {
    use super::*;
    use crate::render::{RenderError, Renderer, RendererConfig, RgbaImage, Scene};
    use crate::types::Transparency;
    use std::sync::{Mutex, MutexGuard, PoisonError};

    const BACKGROUND: [u8; 3] = [33, 40, 48];
    const RED: [u8; 3] = [255, 0, 0];
    const GREEN: [u8; 3] = [0, 255, 0];
    const BLUE: [u8; 3] = [0, 0, 255];

    // Opening many wgpu devices at once can stall these tests on Windows.
    // Hold the guard until the device and queue have both been dropped.
    fn lock_gpu() -> MutexGuard<'static, ()> {
        static LOCK: Mutex<()> = Mutex::new(());
        LOCK.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn no_adapter() {
        assert!(
            std::env::var_os("ACADRUST_REQUIRE_GPU").is_none(),
            "ACADRUST_REQUIRE_GPU is set and there is no wgpu adapter"
        );
    }

    /// One sample per pixel: a covered pixel holds exactly the primitive's colour.
    fn crisp() -> RendererConfig {
        RendererConfig {
            samples: 1,
            ..RendererConfig::default()
        }
    }

    /// A rendered frame and the camera it was drawn with.
    struct Frame {
        image: RgbaImage,
        view: View,
    }

    impl Frame {
        fn px(&self, column: u32, row: u32) -> [u8; 3] {
            let index = ((row * self.image.width + column) * 4) as usize;
            [
                self.image.pixels[index],
                self.image.pixels[index + 1],
                self.image.pixels[index + 2],
            ]
        }

        /// Column and row of the pixel that holds the world point `(x, y)`.
        fn pixel_of(&self, x: f64, y: f64) -> (u32, u32) {
            let point = self.view.project(
                Vector3::new(x, y, self.view.target.z),
                self.image.width,
                self.image.height,
            );
            (point.x.floor() as u32, point.y.floor() as u32)
        }

        /// Colour of the pixel that holds the world point `(x, y)`.
        fn at(&self, x: f64, y: f64) -> [u8; 3] {
            let (column, row) = self.pixel_of(x, y);
            self.px(column, row)
        }

        /// Rows of `column` whose pixel satisfies `test`.
        fn rows(&self, column: u32, test: impl Fn([u8; 3]) -> bool) -> Vec<u32> {
            (0..self.image.height)
                .filter(|row| test(self.px(column, *row)))
                .collect()
        }

        /// Columns of `row` whose pixel satisfies `test`.
        fn columns(&self, row: u32, test: impl Fn([u8; 3]) -> bool) -> Vec<u32> {
            (0..self.image.width)
                .filter(|column| test(self.px(*column, row)))
                .collect()
        }

        fn count(&self, test: impl Fn([u8; 3]) -> bool) -> usize {
            (0..self.image.height)
                .map(|row| self.columns(row, &test).len())
                .sum()
        }
    }

    fn frame_with(
        doc: &CadDocument,
        view: &View,
        size: (u32, u32),
        options: &CompileOptions,
        config: &RendererConfig,
    ) -> Option<Frame> {
        let _guard = lock_gpu();
        match pollster::block_on(crate::render::render_rgba_with(
            doc, view, size.0, size.1, options, config,
        )) {
            Err(RenderError::NoAdapter) => {
                no_adapter();
                None
            }
            Err(error) => panic!("{error}"),
            Ok(image) => Some(Frame {
                image,
                view: view.clone(),
            }),
        }
    }

    /// With `ACADRUST_TEST_FRAMES` set to a directory, a failing test can be
    /// looked at: every frame it rendered is saved there as `<name>.png`.
    fn save(frame: &Frame, name: &str) {
        let Some(dir) = std::env::var_os("ACADRUST_TEST_FRAMES") else {
            return;
        };
        let image = image::RgbaImage::from_raw(
            frame.image.width,
            frame.image.height,
            frame.image.pixels.clone(),
        )
        .expect("frame size");
        image
            .save(std::path::Path::new(&dir).join(format!("{name}.png")))
            .expect("frame saved");
    }

    fn frame(doc: &CadDocument, view: &View, size: (u32, u32)) -> Option<Frame> {
        frame_with(doc, view, size, &CompileOptions::default(), &crisp())
    }

    /// A device for the tests that drive [`Renderer`] themselves.
    struct Gpu {
        device: wgpu::Device,
        queue: wgpu::Queue,
        _guard: MutexGuard<'static, ()>,
    }

    fn gpu() -> Option<Gpu> {
        let guard = lock_gpu();
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
        let Ok(adapter) =
            pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions::default()))
        else {
            no_adapter();
            return None;
        };
        let (device, queue) =
            pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor::default()))
                .expect("device");
        Some(Gpu {
            device,
            queue,
            _guard: guard,
        })
    }

    impl Gpu {
        /// Draw what `renderer` has prepared, as seen by `view`.
        fn draw(
            &self,
            renderer: &mut Renderer,
            view: &View,
            size: (u32, u32),
            format: wgpu::TextureFormat,
        ) -> Frame {
            let (width, height) = size;
            let extent = wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            };
            let target = self.device.create_texture(&wgpu::TextureDescriptor {
                label: None,
                size: extent,
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
                view_formats: &[],
            });
            let target_view = target.create_view(&wgpu::TextureViewDescriptor::default());
            let mut encoder = self
                .device
                .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
            renderer.render(&mut encoder, &target_view, view, size, &self.queue);
            let stride = (width * 4).div_ceil(256) * 256;
            let buffer = self.device.create_buffer(&wgpu::BufferDescriptor {
                label: None,
                size: u64::from(stride) * u64::from(height),
                usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
                mapped_at_creation: false,
            });
            encoder.copy_texture_to_buffer(
                target.as_image_copy(),
                wgpu::TexelCopyBufferInfo {
                    buffer: &buffer,
                    layout: wgpu::TexelCopyBufferLayout {
                        offset: 0,
                        bytes_per_row: Some(stride),
                        rows_per_image: Some(height),
                    },
                },
                extent,
            );
            self.queue.submit(Some(encoder.finish()));
            let slice = buffer.slice(..);
            slice.map_async(wgpu::MapMode::Read, |result| result.expect("map"));
            self.device
                .poll(wgpu::PollType::wait_indefinitely())
                .expect("poll");
            let mapped = slice.get_mapped_range().expect("mapped");
            let mut pixels = Vec::with_capacity((width * height * 4) as usize);
            for row in mapped.chunks_exact(stride as usize) {
                pixels.extend_from_slice(&row[..(width * 4) as usize]);
            }
            Frame {
                image: RgbaImage {
                    width,
                    height,
                    pixels,
                },
                view: view.clone(),
            }
        }

        /// A renderer holding `scene`, prepared for `view`.
        fn prepared(
            &self,
            scene: &Scene,
            view: &View,
            size: (u32, u32),
            config: &RendererConfig,
        ) -> Renderer {
            let mut renderer = Renderer::new(&self.device, &self.queue, config);
            renderer.resize(&self.device, size.0, size.1);
            renderer.prepare(&self.device, &self.queue, scene, view, size);
            renderer
        }
    }

    fn line(doc: &mut CadDocument, from: (f64, f64), to: (f64, f64), color: Color) -> Handle {
        let mut line = Line::from_coords(from.0, from.1, 0.0, to.0, to.1, 0.0);
        line.common.color = color;
        doc.add_entity(EntityType::Line(line)).unwrap()
    }

    /// A SOLID over the rectangle `low`..`high` at elevation `z`.
    fn solid(low: (f64, f64), high: (f64, f64), z: f64, color: Color) -> Solid {
        let mut solid = Solid::new(
            Vector3::new(low.0, low.1, z),
            Vector3::new(high.0, low.1, z),
            Vector3::new(low.0, high.1, z),
            Vector3::new(high.0, high.1, z),
        );
        solid.common.color = color;
        solid
    }

    /// A 10 x 10 unit view over the origin on 100 x 100 pixels: ten pixels a unit.
    fn ten_by_ten() -> View {
        View {
            target: Vector3::ZERO,
            height: 10.0,
            ..View::default()
        }
    }

    const SIZE: (u32, u32) = (100, 100);

    #[test]
    fn wipeout_hides_what_is_drawn_before_it_only() {
        let mut doc = doc();
        line(&mut doc, (-4.0, 0.05), (4.0, 0.05), Color::RED);
        doc.add_entity(EntityType::Wipeout(Box::new(crate::entities::Wipeout::rectangular(
            Vector3::new(-2.0, -1.0, 0.0),
            4.0,
            3.0,
        ))))
        .unwrap();
        line(&mut doc, (-4.0, 1.05), (4.0, 1.05), Color::GREEN);
        let Some(frame) = frame(&doc, &ten_by_ten(), SIZE) else {
            return;
        };
        assert_eq!(frame.at(-3.0, 0.05), RED, "the line left of the wipeout");
        assert_eq!(frame.at(3.0, 0.05), RED, "the line right of the wipeout");
        for x in [-1.5, 0.0, 1.5] {
            assert_eq!(
                frame.at(x, 0.05),
                BACKGROUND,
                "the wipeout hides the earlier line at x = {x}"
            );
            assert_eq!(
                frame.at(x, 1.05),
                GREEN,
                "the later line stays over the wipeout at x = {x}"
            );
        }
    }

    /// The box of a scene's first fill, shrunk by `inset` on every side.
    fn fill_box(scene: &Scene, inset: f64) -> ((f64, f64), (f64, f64)) {
        let triangles = &scene.fills[0].triangles;
        let low = triangles.iter().fold((f64::MAX, f64::MAX), |low, point| {
            (low.0.min(point.x), low.1.min(point.y))
        });
        let high = triangles.iter().fold((f64::MIN, f64::MIN), |high, point| {
            (high.0.max(point.x), high.1.max(point.y))
        });
        (
            (low.0 + inset, low.1 + inset),
            (high.0 - inset, high.1 - inset),
        )
    }

    /// A green line under an MTEXT with a background mask, then the frame and
    /// the box of the mask.
    fn masked_mtext(
        value: &str,
        options: impl Fn(&mut CadDocument) -> CompileOptions,
    ) -> Option<(Frame, Scene)> {
        let mut doc = doc();
        let options = options(&mut doc);
        line(&mut doc, (-4.5, 0.55), (4.5, 0.55), Color::GREEN);
        let mut mtext = MText::with_value(value, Vector3::new(-2.0, 1.2, 0.0)).with_height(1.0);
        mtext.common.color = Color::RED;
        // The mask goes round the text, not a column.
        mtext.rectangle_width = 0.0;
        // 1: a mask, 2: in the colour of the view background.
        mtext.background_fill_flags = 3;
        doc.add_entity(EntityType::MText(Box::new(mtext))).unwrap();
        let scene = compile(&doc, &options);
        assert_eq!(scene.fills.len(), 1, "the mask");
        assert!(scene.fills[0].background);
        let frame = frame_with(&doc, &ten_by_ten(), SIZE, &options, &crisp())?;
        Some((frame, scene))
    }

    fn assert_mask_hides_the_line(frame: &Frame, scene: &Scene) {
        let (low, high) = fill_box(scene, 0.15);
        assert!(
            low.1 < 0.55 && high.1 > 0.55 && low.0 > -4.0 && high.0 < 4.0,
            "the line crosses the mask: {low:?} {high:?}"
        );
        let (_, row) = frame.pixel_of(0.0, 0.55);
        let (first, _) = frame.pixel_of(low.0, 0.55);
        let (last, _) = frame.pixel_of(high.0, 0.55);
        let green = frame.columns(row, |pixel| pixel == GREEN);
        assert!(
            green.iter().any(|column| *column < first) && green.iter().any(|column| *column > last),
            "the line shows on both sides of the mask: {green:?}"
        );
        assert!(
            green.iter().all(|column| *column < first || *column > last),
            "the mask ({first}..{last}) hides the line under it: {green:?}"
        );
    }

    #[test]
    fn mtext_mask_hides_the_line_under_it_and_keeps_its_stroke_text() {
        let Some((frame, scene)) = masked_mtext("HIM", |_| CompileOptions::default()) else {
            return;
        };
        assert!(scene.glyphs.is_empty(), "stroke font text");
        assert_mask_hides_the_line(&frame, &scene);
        let text = frame.count(|pixel| pixel == RED);
        assert!(
            text > 30,
            "the text is drawn over its mask: {text} red pixels"
        );
    }

    #[test]
    fn mtext_mask_hides_the_line_under_it_and_keeps_its_truetype_text() {
        let Some((frame, scene)) = masked_mtext("ABA", |doc| {
            ttf_standard(doc, crate::render::LinetypeMode::Cut)
        }) else {
            return;
        };
        assert!(!scene.glyphs.is_empty(), "TrueType text");
        assert_mask_hides_the_line(&frame, &scene);
        let text = frame.count(|pixel| pixel[0] > 200 && pixel[1] < 60 && pixel[2] < 60);
        assert!(
            text > 30,
            "the text is drawn over its mask: {text} red pixels"
        );
    }

    #[test]
    fn a_fill_covers_the_line_drawn_before_it_and_not_the_one_after() {
        let mut doc = doc();
        doc.header.fill_mode = true;
        line(&mut doc, (-4.0, 0.05), (4.0, 0.05), Color::RED);
        doc.add_entity(EntityType::Solid(Box::new(solid(
            (-2.0, -2.0),
            (2.0, 2.0),
            0.0,
            Color::BLUE,
        ))))
        .unwrap();
        line(&mut doc, (-4.0, 1.05), (4.0, 1.05), Color::GREEN);
        let Some(frame) = frame(&doc, &ten_by_ten(), SIZE) else {
            return;
        };
        assert_eq!(frame.at(-3.0, 0.05), RED);
        assert_eq!(
            frame.at(0.0, 0.05),
            BLUE,
            "the fill covers the earlier line"
        );
        assert_eq!(
            frame.at(0.0, 1.05),
            GREEN,
            "the later line is over the fill"
        );
        assert_eq!(frame.at(0.0, -1.0), BLUE);
    }

    #[test]
    fn a_solid_hatch_follows_the_draw_order_too() {
        let mut doc = doc();
        doc.header.fill_mode = true;
        line(&mut doc, (-4.0, 0.05), (4.0, 0.05), Color::RED);
        let mut hatch = Hatch::solid();
        hatch.common.color = Color::BLUE;
        hatch
            .paths
            .push(ring(&[(-2.0, -2.0), (2.0, -2.0), (2.0, 2.0), (-2.0, 2.0)]));
        doc.add_entity(EntityType::Hatch(Box::new(hatch))).unwrap();
        line(&mut doc, (-4.0, 1.05), (4.0, 1.05), Color::GREEN);
        let Some(frame) = frame(&doc, &ten_by_ten(), SIZE) else {
            return;
        };
        assert_eq!(
            frame.at(0.0, 0.05),
            BLUE,
            "the hatch covers the earlier line"
        );
        assert_eq!(
            frame.at(0.0, 1.05),
            GREEN,
            "the later line is over the hatch"
        );
    }

    #[test]
    fn truetype_text_follows_the_draw_order() {
        let glyph_pixels = |text_first: bool| -> Option<usize> {
            let mut doc = doc();
            doc.header.fill_mode = true;
            let options = ttf_standard(&mut doc, crate::render::LinetypeMode::Cut);
            let mut text = Text::with_value("ABA", Vector3::new(-3.0, -1.0, 0.0)).with_height(2.0);
            text.common.color = Color::RED;
            let cover = solid((-4.0, -2.0), (4.0, 2.0), 0.0, Color::BLUE);
            if text_first {
                doc.add_entity(EntityType::Text(Box::new(text))).unwrap();
                doc.add_entity(EntityType::Solid(Box::new(cover))).unwrap();
            } else {
                doc.add_entity(EntityType::Solid(Box::new(cover))).unwrap();
                doc.add_entity(EntityType::Text(Box::new(text))).unwrap();
            }
            assert!(!compile(&doc, &options).glyphs.is_empty(), "a glyph run");
            let frame = frame_with(&doc, &ten_by_ten(), SIZE, &options, &crisp())?;
            assert_eq!(frame.at(-3.9, 1.9), BLUE, "the fill is drawn");
            Some(frame.count(|pixel| pixel[0] > 200 && pixel[2] < 60))
        };
        let Some(over) = glyph_pixels(false) else {
            return;
        };
        assert!(
            over > 50,
            "text drawn after the fill shows on it: {over} pixels"
        );
        let under = glyph_pixels(true).expect("adapter already opened");
        assert_eq!(under, 0, "text drawn before the fill is covered by it");
    }

    #[test]
    fn later_fill_wins_whatever_its_elevation() {
        let mut doc = doc();
        doc.header.fill_mode = true;
        doc.add_entity(EntityType::Solid(Box::new(solid(
            (-3.0, -3.0),
            (1.0, 1.0),
            5.0,
            Color::RED,
        ))))
        .unwrap();
        doc.add_entity(EntityType::Solid(Box::new(solid(
            (-1.0, -1.0),
            (3.0, 3.0),
            0.0,
            Color::BLUE,
        ))))
        .unwrap();
        // A line below both, drawn last.
        let mut last = Line::from_coords(-4.0, 0.05, -5.0, 4.0, 0.05, -5.0);
        last.common.color = Color::GREEN;
        doc.add_entity(EntityType::Line(last)).unwrap();
        let Some(frame) = frame(&doc, &ten_by_ten(), SIZE) else {
            return;
        };
        assert_eq!(frame.at(-2.0, -2.0), RED);
        assert_eq!(frame.at(2.0, 2.0), BLUE);
        assert_eq!(
            frame.at(0.0, 0.5),
            BLUE,
            "the later fill covers the earlier one, though it lies lower"
        );
        assert_eq!(
            frame.at(0.0, 0.05),
            GREEN,
            "the last line is over both fills"
        );
    }

    #[test]
    fn a_transparent_fill_tints_what_is_under_it_and_not_what_is_over_it() {
        let mut doc = doc();
        doc.header.fill_mode = true;
        line(&mut doc, (-4.0, 0.05), (4.0, 0.05), Color::RED);
        let mut glass = solid((-2.0, -2.0), (2.0, 2.0), 0.0, Color::BLUE);
        glass.common.transparency = Transparency::from_percent_points(50.0);
        doc.add_entity(EntityType::Solid(Box::new(glass))).unwrap();
        line(&mut doc, (-4.0, 1.05), (4.0, 1.05), Color::GREEN);
        // A linear target blends the bytes themselves: half blue over red.
        let config = RendererConfig {
            format: wgpu::TextureFormat::Rgba8Unorm,
            ..crisp()
        };
        let Some(frame) = frame_with(
            &doc,
            &ten_by_ten(),
            SIZE,
            &CompileOptions::default(),
            &config,
        ) else {
            return;
        };
        let near = |pixel: [u8; 3], want: [u8; 3]| {
            pixel
                .iter()
                .zip(want)
                .all(|(got, want)| got.abs_diff(want) <= 3)
        };
        assert_eq!(frame.at(-3.0, 0.05), RED, "the line outside the fill");
        let tinted = frame.at(0.0, 0.05);
        assert!(
            near(tinted, [128, 0, 127]),
            "the line shows through the fill, tinted: {tinted:?}"
        );
        let glass = frame.at(0.0, -1.0);
        assert!(
            near(glass, [17, 20, 151]),
            "the fill over the background: {glass:?}"
        );
        assert_eq!(frame.at(0.0, 1.05), GREEN, "the later line is not tinted");
    }

    /// A one-pixel BMP of `rgb` in a fresh directory, and that directory.
    fn swatch(name: &str, rgb: [u8; 3]) -> (std::path::PathBuf, std::path::PathBuf) {
        let dir = std::env::temp_dir().join(format!("acadrust-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("swatch.bmp");
        let mut bytes = vec![0u8; 54 + 4];
        bytes[0..2].copy_from_slice(b"BM");
        bytes[2..6].copy_from_slice(&58u32.to_le_bytes());
        bytes[10..14].copy_from_slice(&54u32.to_le_bytes());
        bytes[14..18].copy_from_slice(&40u32.to_le_bytes());
        bytes[18..22].copy_from_slice(&1u32.to_le_bytes());
        bytes[22..26].copy_from_slice(&1u32.to_le_bytes());
        bytes[26..28].copy_from_slice(&1u16.to_le_bytes());
        bytes[28..30].copy_from_slice(&24u16.to_le_bytes());
        bytes[54..57].copy_from_slice(&[rgb[2], rgb[1], rgb[0]]);
        std::fs::write(&path, &bytes).unwrap();
        (dir, path)
    }

    #[test]
    fn a_raster_image_follows_the_draw_order() {
        let (dir, path) = swatch("image-order", [0, 0, 255]);
        let mut doc = doc();
        line(&mut doc, (-4.0, 0.05), (4.0, 0.05), Color::RED);
        let image = crate::entities::RasterImage::with_size(
            path.to_str().unwrap(),
            Vector3::new(-2.0, -2.0, 0.0),
            1.0,
            1.0,
            4.0,
            4.0,
        );
        doc.add_entity(EntityType::RasterImage(Box::new(image))).unwrap();
        line(&mut doc, (-4.0, 1.05), (4.0, 1.05), Color::GREEN);
        let mut options = CompileOptions::default();
        options.resource_dirs.push(dir.clone());
        assert_eq!(compile(&doc, &options).pictures.len(), 1);
        let frame = frame_with(&doc, &ten_by_ten(), SIZE, &options, &crisp());
        std::fs::remove_dir_all(dir).unwrap();
        let Some(frame) = frame else {
            return;
        };
        assert_eq!(frame.at(-3.0, 0.05), RED);
        assert_eq!(frame.at(0.0, -1.0), BLUE, "the image");
        assert_eq!(
            frame.at(0.0, 0.05),
            BLUE,
            "the image covers the earlier line"
        );
        assert_eq!(
            frame.at(0.0, 1.05),
            GREEN,
            "the later line is over the image"
        );
    }

    #[test]
    fn shaded_views_keep_the_depth_test_over_the_draw_order() {
        // Wireframe: the later face wins. Shaded: the nearer one does.
        let mut doc = doc();
        let mut face = |z: f64, color: Color| {
            let mut mesh = crate::entities::Mesh::new();
            mesh.common.color = color;
            mesh.vertices = vec![
                Vector3::new(-3.0, -3.0, z),
                Vector3::new(3.0, -3.0, z),
                Vector3::new(3.0, 3.0, z),
                Vector3::new(-3.0, 3.0, z),
            ];
            mesh.faces.push(crate::entities::MeshFace::quad(0, 1, 2, 3));
            doc.add_entity(EntityType::Mesh(Box::new(mesh))).unwrap();
        };
        face(4.0, Color::RED);
        face(0.0, Color::BLUE);
        let options = CompileOptions {
            visual_style: VisualStyleRequest::Standard(StandardVisualStyle::FlatShaded),
            ..CompileOptions::default()
        };
        let Some(frame) = frame_with(&doc, &ten_by_ten(), SIZE, &options, &crisp()) else {
            return;
        };
        let pixel = frame.at(0.0, 0.0);
        assert!(
            pixel[0] > pixel[2] + 40,
            "the nearer face covers the later one in a shaded view: {pixel:?}"
        );
    }

    // --- Precision far from the origin ------------------------------------

    const FAR: f64 = 5_000_000.0;

    /// A 0.1 x 0.1 unit view on 100 x 100 pixels (a pixel is 0.001 units) whose
    /// centre lies `(dx, dy)` from `(FAR, FAR)`.
    fn far_view(dx: f64, dy: f64) -> View {
        View {
            target: Vector3::new(FAR + dx, FAR + dy, 0.0),
            height: 0.1,
            ..View::default()
        }
    }

    fn far_line(doc: &mut CadDocument, from: (f64, f64), to: (f64, f64), color: Color) {
        line(
            doc,
            (FAR + from.0, FAR + from.1),
            (FAR + to.0, FAR + to.1),
            color,
        );
    }

    /// Two red lines 0.01 apart, the lower one through `(FAR, FAR)`.
    fn far_pair(doc: &mut CadDocument) {
        far_line(doc, (-1.0, 0.0), (1.0, 0.0), Color::RED);
        far_line(doc, (-1.0, 0.01), (1.0, 0.01), Color::RED);
    }

    /// Rows of the two lines of [`far_pair`] in a view whose centre lies `dy`
    /// above `FAR`: the pixel centres are 0.0005 off the lines.
    fn assert_far_pair(frame: &Frame, dy: f64, what: &str) {
        let low = (50.0 + dy / 0.001).floor() as u32;
        for column in [5, 50, 95] {
            let rows = frame.rows(column, |pixel| pixel == RED);
            assert_eq!(
                rows,
                vec![low - 10, low],
                "{what}: two lines ten pixels apart in column {column}"
            );
        }
    }

    #[test]
    fn lines_far_from_the_origin_stay_apart() {
        let mut doc = doc();
        far_pair(&mut doc);
        let Some(frame) = frame(&doc, &far_view(0.0, 0.0045), SIZE) else {
            return;
        };
        assert_far_pair(&frame, 0.0045, "at the prepared view");
    }

    #[test]
    fn precision_survives_geometry_left_at_the_origin() {
        // A stray point at the world origin makes the extents ten million wide.
        let mut doc = doc();
        far_pair(&mut doc);
        doc.add_entity(EntityType::Point(Point::from_coords(0.0, 0.0, 0.0)))
            .unwrap();
        let Some(frame) = frame(&doc, &far_view(0.0, 0.0045), SIZE) else {
            return;
        };
        assert_far_pair(&frame, 0.0045, "with a point at the origin");
    }

    #[test]
    fn a_pan_without_prepare_stays_exact() {
        let mut doc = doc();
        far_pair(&mut doc);
        far_line(&mut doc, (0.2, -1.0), (0.2, 1.0), Color::GREEN);
        let scene = compile(&doc, &CompileOptions::default());
        let Some(gpu) = gpu() else {
            return;
        };
        let format = wgpu::TextureFormat::Rgba8UnormSrgb;
        let mut renderer = gpu.prepared(&scene, &far_view(0.0, 0.0045), SIZE, &crisp());
        let frame = gpu.draw(&mut renderer, &far_view(0.0, 0.0045), SIZE, format);
        assert_far_pair(&frame, 0.0045, "prepared view");
        // Pan up by 2.2 pixels and right by 200: only the camera changes.
        let frame = gpu.draw(&mut renderer, &far_view(0.2005, 0.0067), SIZE, format);
        assert_far_pair(&frame, 0.0067, "after the pan");
        let green = frame.columns(20, |pixel| pixel == GREEN);
        assert_eq!(
            green,
            vec![49],
            "the vertical line, half a pixel left of the centre"
        );
        // Zoom in ten times on the lower line: a pixel is 0.0001 units.
        let close = View {
            target: Vector3::new(FAR, FAR + 0.00005, 0.0),
            height: 0.01,
            ..View::default()
        };
        let frame = gpu.draw(&mut renderer, &close, SIZE, format);
        assert_eq!(frame.rows(50, |pixel| pixel == RED), vec![50], "zoomed in");
    }

    #[test]
    fn curves_and_fills_far_from_the_origin_land_on_their_pixels() {
        let mut doc = doc();
        doc.header.fill_mode = true;
        let mut circle = Circle::from_coords(FAR, FAR, 0.0, 0.03);
        circle.common.color = Color::RED;
        doc.add_entity(EntityType::Circle(circle)).unwrap();
        let mut arc = Arc::from_coords(FAR, FAR, 0.0, 0.04, 0.0, FRAC_PI_2);
        arc.common.color = Color::GREEN;
        doc.add_entity(EntityType::Arc(arc)).unwrap();
        doc.add_entity(EntityType::Solid(Box::new(solid(
            (FAR - 0.01, FAR - 0.01),
            (FAR + 0.01, FAR + 0.005),
            0.0,
            Color::BLUE,
        ))))
        .unwrap();
        let mut hatch = Hatch::solid();
        hatch.common.color = Color::Index(6);
        hatch.paths.push(ring(&[
            (FAR - 0.045, FAR - 0.045),
            (FAR - 0.035, FAR - 0.045),
            (FAR - 0.035, FAR - 0.04),
            (FAR - 0.045, FAR - 0.04),
        ]));
        doc.add_entity(EntityType::Hatch(Box::new(hatch))).unwrap();
        let view = far_view(0.0, 0.0);
        let Some(frame) = frame(&doc, &view, SIZE) else {
            return;
        };
        // Every red pixel lies on the circle, every green one on the arc.
        let (mut red, mut green) = (0, 0);
        for row in 0..100u32 {
            for column in 0..100u32 {
                let pixel = frame.px(column, row);
                let x = (f64::from(column) + 0.5 - 50.0) * 0.001;
                let y = (50.0 - (f64::from(row) + 0.5)) * 0.001;
                let radius = x.hypot(y);
                if pixel == RED {
                    red += 1;
                    assert!(
                        (radius - 0.03).abs() < 0.0015,
                        "red pixel {column},{row} off the circle"
                    );
                } else if pixel == GREEN {
                    green += 1;
                    assert!(
                        (radius - 0.04).abs() < 0.0015,
                        "green pixel {column},{row} off the arc"
                    );
                    assert!(
                        x > -0.0015 && y > -0.0015,
                        "green pixel {column},{row} outside the quarter"
                    );
                }
            }
        }
        assert!(
            (150..260).contains(&red),
            "the circle is about 188 pixels round: {red}"
        );
        assert!(
            (40..90).contains(&green),
            "the quarter arc is about 63 pixels long: {green}"
        );
        // The solid covers columns 40..60 and rows 45..60.
        assert_eq!(
            frame.rows(50, |pixel| pixel == BLUE),
            (45..60).collect::<Vec<_>>()
        );
        assert_eq!(
            frame.columns(52, |pixel| pixel == BLUE),
            (40..60).collect::<Vec<_>>()
        );
        // The hatch covers columns 5..15 and rows 90..95.
        let magenta = [255, 0, 255];
        assert_eq!(
            frame.rows(10, |pixel| pixel == magenta),
            (90..95).collect::<Vec<_>>()
        );
        assert_eq!(
            frame.columns(92, |pixel| pixel == magenta),
            (5..15).collect::<Vec<_>>()
        );
    }

    #[test]
    fn a_construction_line_passes_through_its_point_far_from_the_origin() {
        let mut doc = doc();
        far_pair(&mut doc);
        let mut xline = crate::entities::XLine::new(
            Vector3::new(FAR, FAR + 0.0005, 0.0),
            Vector3::new(1.0, 0.25, 0.0),
        );
        xline.common.color = Color::GREEN;
        doc.add_entity(EntityType::XLine(xline)).unwrap();
        let mut ray = crate::entities::Ray::new(
            Vector3::new(FAR + 0.0205, FAR - 0.05, 0.0),
            Vector3::new(0.0, 1.0, 0.0),
        );
        ray.common.color = Color::BLUE;
        doc.add_entity(EntityType::Ray(ray)).unwrap();
        let Some(frame) = frame(&doc, &far_view(0.0, 0.0), SIZE) else {
            return;
        };
        // The construction line climbs one pixel every four columns.
        for column in [2u32, 30, 50, 75, 97] {
            let rows = frame.rows(column, |pixel| pixel == GREEN);
            let expected = 49.5 - (f64::from(column) + 0.5 - 50.0) * 0.25;
            assert!(
                rows.len() == 1 && (f64::from(rows[0]) + 0.5 - expected).abs() <= 1.0,
                "column {column}: the construction line at rows {rows:?}, expected {expected}"
            );
        }
        for row in [3u32, 45, 96] {
            assert_eq!(
                frame.columns(row, |pixel| pixel == BLUE),
                vec![70],
                "the ray in row {row}"
            );
        }
    }

    // --- Large scenes -------------------------------------------------------

    #[test]
    fn a_scene_split_over_many_buffers_draws_the_same_picture() {
        let mut doc = doc();
        doc.header.fill_mode = true;
        // Neighbours differ in colour, so each line has its own appearance.
        for index in 0..90 {
            let y = -4.45 + 0.1 * f64::from(index);
            let color = if index % 2 == 0 {
                Color::RED
            } else {
                Color::GREEN
            };
            line(
                &mut doc,
                (-4.0, y),
                (2.0 + 0.01 * f64::from(index), y),
                color,
            );
        }
        for index in 0..12 {
            let x = -4.5 + 0.7 * f64::from(index);
            let mut circle = Circle::from_coords(x, 0.0, 0.0, 0.3);
            circle.common.color = Color::Index(5);
            doc.add_entity(EntityType::Circle(circle)).unwrap();
            let mut glass = solid((x, -3.0), (x + 0.5, 3.0), 0.0, Color::Index(6));
            glass.common.transparency = Transparency::from_percent_points(60.0);
            doc.add_entity(EntityType::Solid(Box::new(glass))).unwrap();
            let mut faint = Line::from_coords(x, -4.0, 0.0, x + 0.6, 4.0, 0.0);
            faint.common.color = Color::Index(2);
            faint.common.transparency = Transparency::from_percent_points(30.0);
            doc.add_entity(EntityType::Line(faint)).unwrap();
        }
        let scene = compile(&doc, &CompileOptions::default());
        let Some(gpu) = gpu() else {
            return;
        };
        let format = wgpu::TextureFormat::Rgba8UnormSrgb;
        let view = ten_by_ten();
        let mut whole = gpu.prepared(&scene, &view, SIZE, &crisp());
        let expected = gpu.draw(&mut whole, &view, SIZE, format);
        let red = expected.count(|pixel| pixel == RED);
        assert!(red > 1000, "the lines are drawn: {red} red pixels");
        let (calls, buffers) = whole.frame_stats();
        assert_eq!(
            buffers,
            [1, 1, 1, 1],
            "one buffer of each kind and one table"
        );
        assert!(calls < 60, "{calls} draw calls");

        // Sixteen segments a buffer, twenty-one strokes a table.
        let mut split = Renderer::new(&gpu.device, &gpu.queue, &crisp());
        split.limit_buffers(512, 8);
        split.resize(&gpu.device, SIZE.0, SIZE.1);
        split.prepare(&gpu.device, &gpu.queue, &scene, &view, SIZE);
        let (_, buffers) = split.frame_stats();
        assert!(buffers[0] >= 4, "fill buffers: {buffers:?}");
        assert!(buffers[1] >= 7, "line buffers: {buffers:?}");
        assert!(buffers[2] >= 2, "curve buffers: {buffers:?}");
        assert!(buffers[3] >= 5, "stroke tables: {buffers:?}");
        let frame = gpu.draw(&mut split, &view, SIZE, format);
        assert!(
            frame.image.pixels == expected.image.pixels,
            "the split scene draws another picture"
        );
    }

    // --- Colours ------------------------------------------------------------

    /// A line, a fill, a circle and a picture, each with a colour of its own.
    fn swatches(dir: &std::path::Path, path: &std::path::Path) -> (CadDocument, CompileOptions) {
        let mut doc = doc();
        doc.header.fill_mode = true;
        line(
            &mut doc,
            (-4.0, 3.05),
            (4.0, 3.05),
            Color::Rgb {
                r: 128,
                g: 128,
                b: 128,
            },
        );
        doc.add_entity(EntityType::Solid(Box::new(solid(
            (-4.0, 1.0),
            (-2.0, 2.0),
            0.0,
            Color::Index(8),
        ))))
        .unwrap();
        doc.add_entity(EntityType::Solid(Box::new(solid(
            (-1.0, 1.0),
            (1.0, 2.0),
            0.0,
            Color::Rgb { r: 1, g: 2, b: 3 },
        ))))
        .unwrap();
        let mut circle = Circle::from_coords(0.0, -2.0, 0.0, 1.55);
        circle.common.color = Color::Rgb {
            r: 200,
            g: 100,
            b: 50,
        };
        doc.add_entity(EntityType::Circle(circle)).unwrap();
        let image = crate::entities::RasterImage::with_size(
            path.to_str().unwrap(),
            Vector3::new(2.0, 1.0, 0.0),
            1.0,
            1.0,
            2.0,
            1.0,
        );
        doc.add_entity(EntityType::RasterImage(Box::new(image))).unwrap();
        // A wipeout paints the background.
        doc.add_entity(EntityType::Wipeout(Box::new(crate::entities::Wipeout::rectangular(
            Vector3::new(-3.5, 1.2, 0.0),
            1.0,
            0.6,
        ))))
        .unwrap();
        let mut options = CompileOptions::default();
        options.resource_dirs.push(dir.to_path_buf());
        (doc, options)
    }

    #[test]
    fn colours_come_out_as_the_drawing_names_them_on_either_target() {
        let (dir, path) = swatch("colours", [90, 160, 230]);
        let (doc, options) = swatches(&dir, &path);
        let scene = compile(&doc, &options);
        std::fs::remove_dir_all(dir).unwrap();
        assert_eq!(scene.pictures.len(), 1);
        let Some(gpu) = gpu() else {
            return;
        };
        let aci8 = crate::types::aci_to_rgb(8).unwrap();
        for format in [
            wgpu::TextureFormat::Rgba8UnormSrgb,
            wgpu::TextureFormat::Rgba8Unorm,
        ] {
            for samples in [1, 4] {
                let config = RendererConfig {
                    format,
                    samples,
                    ..RendererConfig::default()
                };
                let what = format!("{format:?} with {samples} samples");
                let view = ten_by_ten();
                let mut renderer = gpu.prepared(&scene, &view, SIZE, &config);
                let frame = gpu.draw(&mut renderer, &view, SIZE, format);
                assert_eq!(frame.px(0, 0), BACKGROUND, "{what}: the background");
                assert_eq!(
                    frame.at(0.0, 3.05),
                    [128, 128, 128],
                    "{what}: a true colour hairline"
                );
                assert_eq!(
                    frame.at(-2.2, 1.5),
                    [aci8.0, aci8.1, aci8.2],
                    "{what}: ACI 8 fill"
                );
                assert_eq!(
                    frame.at(0.0, 1.5),
                    [1, 2, 3],
                    "{what}: a dark true colour fill"
                );
                assert_eq!(frame.at(3.0, 1.5), [90, 160, 230], "{what}: the picture");
                assert_eq!(frame.at(-3.0, 1.5), BACKGROUND, "{what}: the wipeout");
                // The top of the circle runs along the middle of a pixel row.
                assert_eq!(frame.at(0.0, -0.45), [200, 100, 50], "{what}: a curve");
            }
        }
    }

    // --- Wide strokes -------------------------------------------------------

    /// A red L, 16 pixels wide, with its corner at (-3, -3), and a hairline.
    fn thick_corner(transparency: Option<f64>) -> CadDocument {
        let mut doc = doc();
        doc.header.lineweight_display = true;
        let mut corner = LwPolyline::from_points(vec![
            Vector2::new(-3.0, 3.0),
            Vector2::new(-3.0, -3.0),
            Vector2::new(3.0, -3.0),
        ]);
        corner.common.color = Color::RED;
        corner.common.line_weight = LineWeight::Value(200);
        if let Some(percent) = transparency {
            corner.common.transparency = Transparency::from_percent_points(percent);
        }
        doc.add_entity(EntityType::LwPolyline(corner)).unwrap();
        line(&mut doc, (0.0, 0.05), (2.0, 0.05), Color::GREEN);
        doc
    }

    #[test]
    fn wide_strokes_have_round_joins_and_ends() {
        let Some(frame) = frame(&thick_corner(None), &ten_by_ten(), SIZE) else {
            return;
        };
        assert_eq!(frame.at(-3.0, 0.0), RED, "the vertical leg");
        assert_eq!(frame.at(0.0, -3.0), RED, "the horizontal leg");
        assert_eq!(frame.at(-3.75, 0.0), RED, "eight pixels each side");
        assert_eq!(frame.at(-3.85, 0.0), BACKGROUND);
        // Seven pixels out along the diagonal of the corner: inside the join.
        assert_eq!(frame.at(-3.5, -3.5), RED, "the outer corner is filled");
        // Ten pixels out: a mitred or square corner would reach it.
        assert_eq!(frame.at(-3.75, -3.75), BACKGROUND, "the join is round");
        // The ends: a half disc past the last vertex.
        assert_eq!(frame.at(-3.0, 3.55), RED, "the end is capped");
        assert_eq!(frame.at(-3.0, 3.95), BACKGROUND);
        assert_eq!(frame.at(-2.35, 3.65), BACKGROUND, "the cap is round");
        assert_eq!(frame.at(3.55, -3.0), RED, "the other end is capped");
        // A hairline keeps its butt ends, to the pixel.
        assert_eq!(
            frame.columns(49, |pixel| pixel == GREEN),
            (50..70).collect::<Vec<_>>()
        );
    }

    #[test]
    fn a_transparent_wide_stroke_blends_once_at_its_joins() {
        let config = RendererConfig {
            format: wgpu::TextureFormat::Rgba8Unorm,
            ..crisp()
        };
        let doc = thick_corner(Some(50.0));
        let Some(frame) = frame_with(
            &doc,
            &ten_by_ten(),
            SIZE,
            &CompileOptions::default(),
            &config,
        ) else {
            return;
        };
        let leg = frame.at(-3.0, 0.0);
        assert!(
            leg[0] > 130 && leg[0] < 160 && leg[1] < 30,
            "half red over the background: {leg:?}"
        );
        // Where the two segments overlap the colour is that of one of them.
        for (x, y) in [(-3.0, -3.0), (-3.3, -3.3), (-2.7, -2.7), (-3.4, -2.9)] {
            assert_eq!(frame.at(x, y), leg, "the join at ({x}, {y})");
        }
    }

    // --- TrueType text ------------------------------------------------------

    /// How many pixels of `scene`, drawn on white, are dark.
    fn dark_pixels(gpu: &Gpu, scene: &Scene) -> usize {
        let paper = RendererConfig {
            background: [1.0, 1.0, 1.0, 1.0],
            ..crisp()
        };
        let format = wgpu::TextureFormat::Rgba8UnormSrgb;
        let mut renderer = gpu.prepared(scene, &ten_by_ten(), SIZE, &paper);
        let frame = gpu.draw(&mut renderer, &ten_by_ten(), SIZE, format);
        frame.count(|pixel| pixel[0] < 128)
    }

    #[test]
    fn a_glyph_run_draws_after_its_font_file_is_gone() {
        let dir = empty_dir("acadrust-render-atlas-file-gone");
        std::fs::write(
            dir.join("acadrust-test.ttf"),
            include_bytes!("../../tests/data/acadrust-test.ttf"),
        )
        .unwrap();
        let (doc, _) = letter();
        let mut options = CompileOptions::default();
        options.font_dirs.push(dir.clone());
        let scene = compile(&doc, &options);
        assert_eq!(scene.glyphs.len(), 1);
        assert_eq!(scene.glyphs[0].font_path, dir.join("acadrust-test.ttf"));
        // The scene holds the bytes: the file is not opened again.
        std::fs::remove_dir_all(&dir).unwrap();
        let Some(gpu) = gpu() else {
            return;
        };
        let dark = dark_pixels(&gpu, &scene);
        assert!((1000..=1400).contains(&dark), "{dark} dark pixels");
    }

    #[test]
    fn a_later_face_of_a_collection_is_rasterised_from_that_face() {
        // Every glyph of the test faces is the same box but the blank one,
        // which is what the second face gives 中; in the first face 中 has no
        // glyph and draws the box of a missing one. `A` is a box in the
        // first face only, which is where the compiler takes it from.
        let han = Made {
            only: Some('中'),
            ..Made::family("Gothic UI")
        };
        let pack = collection(&[Made::family("Gothic"), han]);
        let mut doc = doc();
        let style = doc.text_styles.get_mut("Standard").unwrap();
        style.font_file = String::new();
        style.true_type_font = "Gothic UI".to_string();
        style.true_type_font_flags = 34;
        let text = Text::with_value("中A", Vector3::new(-4.0, -2.0, 0.0)).with_height(4.0);
        doc.add_entity(EntityType::Text(Box::new(text))).unwrap();
        let options = CompileOptions {
            font_files: vec![("pack.ttc".to_string(), pack)],
            ..CompileOptions::default()
        };
        let scene = compile(&doc, &options);
        let fonts: Vec<&str> = scene.glyphs.iter().map(|run| run.font.as_str()).collect();
        assert_eq!(fonts, ["pack.ttc#1", "pack.ttc"]);
        let Some(gpu) = gpu() else {
            return;
        };
        // One box, not two: 中 came from the face that has it blank.
        let dark = dark_pixels(&gpu, &scene);
        assert!((1000..=1400).contains(&dark), "{dark} dark pixels");
    }

    #[test]
    fn a_renderer_parses_a_font_once_for_all_its_prepares() {
        let (doc, options) = letter();
        let scene = compile(&doc, &options);
        let Some(gpu) = gpu() else {
            return;
        };
        let mut renderer = gpu.prepared(&scene, &ten_by_ten(), SIZE, &crisp());
        assert_eq!(renderer.parsed_fonts(), 1);
        // Another view, and the same scene compiled again from the same bytes.
        let closer = View {
            height: 5.0,
            ..ten_by_ten()
        };
        renderer.prepare(&gpu.device, &gpu.queue, &scene, &closer, SIZE);
        renderer.prepare(
            &gpu.device,
            &gpu.queue,
            &compile(&doc, &options),
            &closer,
            SIZE,
        );
        assert_eq!(renderer.parsed_fonts(), 1);
    }

    /// A TrueType `A`, 4 units high with its baseline at -2, in the layer
    /// colour 7, and the options that draw it. The test font's `A` is a box
    /// as tall as its capitals and five sevenths as wide.
    fn letter() -> (CadDocument, CompileOptions) {
        let mut doc = doc();
        let options = ttf_standard(&mut doc, crate::render::LinetypeMode::Cut);
        let text = Text::with_value("A", Vector3::new(-2.0, -2.0, 0.0)).with_height(4.0);
        doc.add_entity(EntityType::Text(Box::new(text))).unwrap();
        (doc, options)
    }

    #[test]
    fn truetype_text_is_as_tall_as_its_height_and_solid_inside() {
        let (doc, options) = letter();
        let scene = compile(&doc, &options);
        assert_eq!(scene.glyphs.len(), 1);
        assert_eq!(scene.glyphs[0].height, 4.0);
        for format in [
            wgpu::TextureFormat::Rgba8UnormSrgb,
            wgpu::TextureFormat::Rgba8Unorm,
        ] {
            let paper = RendererConfig {
                format,
                background: [1.0, 1.0, 1.0, 1.0],
                ..crisp()
            };
            let Some(frame) = frame_with(&doc, &ten_by_ten(), SIZE, &options, &paper) else {
                return;
            };
            // Colour 7 on white paper is black, and the inside of the letter
            // is all ink.
            assert_eq!(frame.px(0, 0), [255, 255, 255], "{format:?}");
            for (x, y) in [(-0.3, 0.0), (-1.0, -1.5), (0.5, 1.5)] {
                assert_eq!(
                    frame.at(x, y),
                    [0, 0, 0],
                    "{format:?}: inside the letter at ({x}, {y})"
                );
            }
            // Forty pixels from the baseline to the cap line.
            let dark = frame.rows(47, |pixel| pixel[0] < 128);
            assert!(
                (39..=41).contains(&dark.len()) && dark[0].abs_diff(30) <= 1,
                "{format:?}: the letter covers rows {:?}..{:?}",
                dark.first(),
                dark.last()
            );
            // 28.6 pixels wide, 2.9 pixels in from the text's start.
            let dark = frame.columns(50, |pixel| pixel[0] < 128);
            assert!(
                (28..=30).contains(&dark.len()) && dark[0].abs_diff(33) <= 1,
                "{format:?}: the letter covers columns {:?}..{:?}",
                dark.first(),
                dark.last()
            );
        }
    }

    #[test]
    fn glyph_edges_blend_alike_on_either_target() {
        // Small text is mostly edge: 0.37 units is 3.7 pixels. The letters
        // stand apart, so no pixel is shared by two of them.
        let build = || {
            let mut doc = doc();
            let options = ttf_standard(&mut doc, crate::render::LinetypeMode::Cut);
            for row in 0..8 {
                let at = Vector3::new(-4.43, -3.87 + 0.93 * f64::from(row), 0.0);
                let text =
                    Text::with_value("A B A B A B", at).with_height(0.37 + 0.03 * f64::from(row));
                doc.add_entity(EntityType::Text(Box::new(text))).unwrap();
            }
            (doc, options)
        };
        let (doc, options) = build();
        for background in [[1.0, 1.0, 1.0, 1.0], RendererConfig::default().background] {
            let render = |format: wgpu::TextureFormat| {
                let config = RendererConfig {
                    format,
                    background,
                    ..crisp()
                };
                frame_with(&doc, &ten_by_ten(), SIZE, &options, &config)
            };
            let Some(encoded) = render(wgpu::TextureFormat::Rgba8UnormSrgb) else {
                return;
            };
            let plain = render(wgpu::TextureFormat::Rgba8Unorm).expect("adapter already opened");
            save(
                &encoded,
                &format!("glyph-edges-srgb-{}", (background[0] * 255.0) as u8),
            );
            save(
                &plain,
                &format!("glyph-edges-plain-{}", (background[0] * 255.0) as u8),
            );
            let ground = plain.px(0, 0);
            let edges = plain.count(|pixel| {
                let apart = pixel[0].abs_diff(ground[0]);
                apart > 40 && apart < 180
            });
            assert!(edges > 150, "the text has partly covered pixels: {edges}");
            let worst = encoded
                .image
                .pixels
                .iter()
                .zip(&plain.image.pixels)
                .map(|(a, b)| a.abs_diff(*b))
                .max()
                .unwrap_or(0);
            assert!(
                worst <= 6,
                "text over {ground:?} differs by {worst} levels between the targets"
            );
        }
    }

    // --- Linetype patterns --------------------------------------------------

    /// Dash 1, gap 0.5, dot, gap 0.5.
    fn dash_dot(doc: &mut CadDocument) {
        doc.header.linetype_scale = 1.0;
        add_linetype(
            doc,
            "MARKS",
            vec![
                LineTypeElement::dash(1.0),
                LineTypeElement::space(0.5),
                LineTypeElement::dot(),
                LineTypeElement::space(0.5),
            ],
        );
    }

    /// The frame of `doc` with its dashes cut by the compiler, then with the
    /// patterns left to the renderer.
    fn cut_and_patterned(
        doc: &CadDocument,
        view: &View,
        space: &DisplaySpace,
    ) -> Option<(Frame, Frame)> {
        let options = |linetype_mode| CompileOptions {
            linetype_mode,
            space: space.clone(),
            ..CompileOptions::default()
        };
        let whole = options(crate::render::LinetypeMode::Pattern);
        assert!(
            compile(doc, &whole)
                .strokes
                .iter()
                .any(|stroke| stroke.pattern.is_some()),
            "a stroke keeps its pattern"
        );
        let cut = frame_with(
            doc,
            view,
            SIZE,
            &options(crate::render::LinetypeMode::Cut),
            &crisp(),
        )?;
        let patterned = frame_with(doc, view, SIZE, &whole, &crisp())?;
        let name = std::thread::current()
            .name()
            .unwrap_or("frame")
            .replace("::", "-");
        save(&cut, &format!("{name}-cut"));
        save(&patterned, &format!("{name}-patterned"));
        Some((cut, patterned))
    }

    /// Lengths of the runs of red and other pixels along `row`, from the
    /// first red pixel to the last.
    fn red_runs(frame: &Frame, row: u32) -> Vec<u32> {
        let red: Vec<bool> = (0..frame.image.width)
            .map(|column| frame.px(column, row) == RED)
            .collect();
        let (Some(first), Some(last)) = (
            red.iter().position(|pixel| *pixel),
            red.iter().rposition(|pixel| *pixel),
        ) else {
            return Vec::new();
        };
        let mut runs = vec![0];
        for pair in red[first..=last].windows(2) {
            *runs.last_mut().unwrap() += 1;
            if pair[0] != pair[1] {
                runs.push(0);
            }
        }
        *runs.last_mut().unwrap() += 1;
        runs
    }

    fn assert_same_runs(cut: &Frame, patterned: &Frame, row: u32, what: &str) {
        let (expected, got) = (red_runs(cut, row), red_runs(patterned, row));
        assert!(
            expected.len() > 8,
            "{what}: the cut line is dashed: {expected:?}"
        );
        assert!(
            expected.len() == got.len()
                && expected.iter().zip(&got).all(|(a, b)| a.abs_diff(*b) <= 1),
            "{what}: cut {expected:?}\n patterned {got:?}"
        );
        let first = |frame: &Frame| frame.columns(row, |pixel| pixel == RED)[0];
        assert!(
            first(cut).abs_diff(first(patterned)) <= 1,
            "{what}: the dashes start alike"
        );
    }

    /// Pixels that are red in one frame and not in the other, and the red
    /// pixels of the first.
    fn red_difference(cut: &Frame, patterned: &Frame) -> (usize, usize) {
        let differing = (0..cut.image.height)
            .map(|row| {
                (0..cut.image.width)
                    .filter(|column| {
                        (cut.px(*column, row) == RED) != (patterned.px(*column, row) == RED)
                    })
                    .count()
            })
            .sum();
        (differing, cut.count(|pixel| pixel == RED))
    }

    #[test]
    fn a_patterned_line_draws_the_dashes_and_dots_the_compiler_cuts() {
        let mut doc = doc();
        dash_dot(&mut doc);
        let mut dashed = Line::from_coords(-4.5, 0.05, 0.0, 4.5, 0.05, 0.0);
        dashed.common.color = Color::RED;
        dashed.common.linetype = "MARKS".to_string();
        doc.add_entity(EntityType::Line(dashed)).unwrap();
        // The same pattern over three segments of a polyline.
        let mut bent = LwPolyline::from_points(vec![
            Vector2::new(-4.5, 2.05),
            Vector2::new(-1.0, 2.05),
            Vector2::new(1.5, 2.05),
            Vector2::new(4.5, 2.05),
        ]);
        bent.common.color = Color::RED;
        bent.common.linetype = "MARKS".to_string();
        bent.plinegen = true;
        doc.add_entity(EntityType::LwPolyline(bent)).unwrap();
        let Some((cut, patterned)) = cut_and_patterned(&doc, &ten_by_ten(), &DisplaySpace::Model)
        else {
            return;
        };
        let runs = red_runs(&cut, 49);
        assert!(runs.contains(&1), "the dots are single pixels: {runs:?}");
        assert_same_runs(&cut, &patterned, 49, "a line");
        assert_same_runs(&cut, &patterned, 29, "a polyline");
    }

    #[test]
    fn a_patterned_arc_and_spline_draw_the_dashes_the_compiler_cuts() {
        let mut doc = doc();
        dash_dot(&mut doc);
        let mut arc = Arc::from_coords(0.0, -1.0, 0.0, 4.0, 0.3, 2.9);
        arc.common.color = Color::RED;
        arc.common.linetype = "MARKS".to_string();
        doc.add_entity(EntityType::Arc(arc)).unwrap();
        let mut spline = Spline::from_control_points(
            3,
            vec![
                Vector3::new(-4.5, -4.0, 0.0),
                Vector3::new(-1.5, -1.0, 0.0),
                Vector3::new(1.5, -4.5, 0.0),
                Vector3::new(4.5, -2.0, 0.0),
            ],
        );
        spline.common.color = Color::RED;
        spline.common.linetype = "MARKS".to_string();
        doc.add_entity(EntityType::Spline(Box::new(spline))).unwrap();
        let Some((cut, patterned)) = cut_and_patterned(&doc, &ten_by_ten(), &DisplaySpace::Model)
        else {
            return;
        };
        // Two curves, about 200 pixels of dashes.
        let (differing, red) = red_difference(&cut, &patterned);
        assert!(red > 100, "the cut curves are drawn: {red}");
        assert!(
            differing * 8 <= red,
            "{differing} of {red} pixels differ between cut and patterned curves"
        );
        // Gaps stay gaps: both leave about a third of the curves undrawn.
        let drawn = patterned.count(|pixel| pixel == RED);
        assert!(
            drawn.abs_diff(red) * 12 <= red,
            "patterned {drawn}, cut {red}"
        );
    }

    #[test]
    fn a_patterned_stroke_clipped_by_a_viewport_keeps_its_phase() {
        let mut doc = doc();
        dash_dot(&mut doc);
        let mut dashed = Line::from_coords(-9.3, 0.05, 0.0, 10.7, 0.05, 0.0);
        dashed.common.color = Color::RED;
        dashed.common.linetype = "MARKS".to_string();
        doc.add_entity(EntityType::Line(dashed)).unwrap();
        // The window shows the line from 5.3 to 13.3 along it.
        doc.add_entity_to_layout(
            EntityType::Viewport(Box::new(model_window(Vector3::ZERO, 8.0, 4.0, 4.0))),
            "Layout1",
        )
        .unwrap();
        let space = DisplaySpace::Layout("Layout1".to_string());
        let sheet = compile(
            &doc,
            &CompileOptions {
                linetype_mode: crate::render::LinetypeMode::Pattern,
                space: space.clone(),
                ..CompileOptions::default()
            },
        );
        let phase = sheet
            .strokes
            .iter()
            .find_map(|stroke| stroke.pattern.as_deref())
            .expect("the clipped piece keeps its pattern")
            .phase;
        assert!(phase > 0.1, "the piece starts inside a repeat: {phase}");
        let Some((cut, patterned)) = cut_and_patterned(&doc, &ten_by_ten(), &space) else {
            return;
        };
        assert_same_runs(&cut, &patterned, 49, "a clipped line");
    }

    #[test]
    fn wide_patterned_strokes_cap_their_dashes_like_cut_ones() {
        let mut doc = doc();
        doc.header.lineweight_display = true;
        doc.header.linetype_scale = 1.0;
        add_linetype(
            &mut doc,
            "BROAD",
            vec![LineTypeElement::dash(1.2), LineTypeElement::space(1.0)],
        );
        let mut dashed = Line::from_coords(-4.0, 0.0, 0.0, 4.0, 0.0, 0.0);
        dashed.common.color = Color::RED;
        dashed.common.linetype = "BROAD".to_string();
        dashed.common.line_weight = LineWeight::Value(100);
        doc.add_entity(EntityType::Line(dashed)).unwrap();
        let mut arc = Arc::from_coords(0.0, -6.0, 0.0, 4.0, 0.6, 2.6);
        arc.common.color = Color::RED;
        arc.common.linetype = "BROAD".to_string();
        arc.common.line_weight = LineWeight::Value(100);
        doc.add_entity(EntityType::Arc(arc)).unwrap();
        let Some((cut, patterned)) = cut_and_patterned(&doc, &ten_by_ten(), &DisplaySpace::Model)
        else {
            return;
        };
        // Eight pixels wide: a dash is a capsule four pixels longer each end.
        assert_eq!(cut.at(-4.3, 0.0), RED, "a cut dash has a round end");
        assert_eq!(
            patterned.at(-4.3, 0.0),
            RED,
            "a patterned dash has a round end"
        );
        let (differing, red) = red_difference(&cut, &patterned);
        assert!(red > 700, "the cut strokes are drawn: {red}");
        assert!(
            differing * 20 <= red,
            "{differing} of {red} pixels differ between cut and patterned strokes"
        );
    }

    #[test]
    fn dashes_smaller_than_a_pixel_draw_a_continuous_line() {
        let mut doc = doc();
        doc.header.linetype_scale = 1.0;
        // A period of a fifth of a pixel in the ten by ten view.
        add_linetype(
            &mut doc,
            "FINE",
            vec![LineTypeElement::dash(0.01), LineTypeElement::space(0.01)],
        );
        let mut dashed = Line::from_coords(-4.0, 0.05, 0.0, 4.0, 0.05, 0.0);
        dashed.common.color = Color::RED;
        dashed.common.linetype = "FINE".to_string();
        doc.add_entity(EntityType::Line(dashed)).unwrap();
        let mut arc = Arc::from_coords(0.0, -8.0, 0.0, 6.0, 1.0, 2.1);
        arc.common.color = Color::RED;
        arc.common.linetype = "FINE".to_string();
        doc.add_entity(EntityType::Arc(arc)).unwrap();
        let options = CompileOptions {
            linetype_mode: crate::render::LinetypeMode::Pattern,
            ..CompileOptions::default()
        };
        assert!(compile(&doc, &options)
            .strokes
            .iter()
            .all(|stroke| stroke.pattern.is_some()));
        let Some(frame) = frame_with(&doc, &ten_by_ten(), SIZE, &options, &crisp()) else {
            return;
        };
        assert_eq!(
            frame.columns(49, |pixel| pixel == RED),
            (10..90).collect::<Vec<_>>(),
            "the line has no holes"
        );
        // The arc crosses every column between its ends once.
        for column in 20..80 {
            let rows = frame.rows(column, |pixel| pixel == RED);
            assert!(!rows.is_empty(), "the arc has a hole in column {column}");
        }
        // Zoomed in until a dash is two pixels, the gaps are back.
        let close = View {
            target: Vector3::new(0.0, 0.0525, 0.0),
            height: 0.5,
            ..View::default()
        };
        let frame =
            frame_with(&doc, &close, SIZE, &options, &crisp()).expect("adapter already opened");
        let runs = red_runs(&frame, 50);
        assert!(
            runs.len() > 40 && runs.iter().all(|run| (1..=3).contains(run)),
            "{runs:?}"
        );
    }
}

/// TOLERANCE, MLINE, MLEADER, LEADER, and TABLE and DIMENSION without a block.
mod annotation;

// Fonts: how a style's font is found, what stands in for one that is not
// there, the code pages of SHX fonts, and bytes shared with the scene.

#[cfg(feature = "render")]
use super::fonts::tests::collection;
use super::fonts::tests::{empty_dir, Made, FONT as TEST_FONT};

/// A shape source font 6 high whose `A` is one stroke, up to 6 and back.
const MINI_SHP: &str = "*0,4,TEST\n6,2,0,0\n*65,12,A\n1,8,(4,6),8,(4,-6),2,8,(2,0),0\n";

/// A drawing with one TEXT 6 high in the Standard style, which names
/// `font_file`.
fn text_doc(font_file: &str, value: &str) -> CadDocument {
    let mut doc = doc();
    doc.text_styles.get_mut("Standard").unwrap().font_file = font_file.to_string();
    let text = Text::with_value(value, Vector3::ZERO).with_height(6.0);
    doc.add_entity(EntityType::Text(Box::new(text))).unwrap();
    doc
}

/// The same with a TrueType family and its flags beside the file name.
#[cfg(feature = "render")]
fn family_doc(font_file: &str, family: &str, flags: i32, value: &str) -> CadDocument {
    let mut doc = text_doc(font_file, value);
    let style = doc.text_styles.get_mut("Standard").unwrap();
    style.true_type_font = family.to_string();
    style.true_type_font_flags = flags;
    doc
}

fn with_fonts(files: &[(&str, std::sync::Arc<[u8]>)]) -> CompileOptions {
    CompileOptions {
        font_files: files
            .iter()
            .map(|(name, bytes)| (name.to_string(), std::sync::Arc::clone(bytes)))
            .collect(),
        ..CompileOptions::default()
    }
}

/// True when the text was drawn with [`MINI_SHP`]: its `A` is one stroke of
/// three points, which the built-in font's is not.
fn drawn_with_mini(scene: &super::Scene) -> bool {
    scene.strokes.len() == 1 && scene.strokes[0].points.len() == 3
}

/// A shapes font 6 high of horizontal bars: each number draws a line of its
/// length.
fn bars(glyphs: &[(u16, u8)]) -> std::sync::Arc<[u8]> {
    let mut records = vec![(0, "BARS".to_string(), vec![6, 2, 0, 0])];
    records.extend(
        glyphs
            .iter()
            .map(|(code, length)| (*code, String::new(), vec![1, length << 4, 0])),
    );
    super::shx::write_shapes10(&records).into()
}

/// The right end of what was drawn.
fn reach(scene: &super::Scene) -> f64 {
    scene
        .strokes
        .iter()
        .flat_map(|stroke| &stroke.points)
        .fold(0.0, |reach, point| reach.max(point.x))
}

#[test]
fn a_style_finds_its_font_whatever_the_case_the_extension_or_the_saved_path() {
    let dir = empty_dir("acadrust-render-font-case");
    std::fs::write(dir.join("Mini.SHP"), MINI_SHP).unwrap();
    for asked in [
        "mini.shp",
        "MINI",
        "mini.shx",
        "Mini.ttf",
        r"C:\Program Files\Fonts\MINI.SHX",
        "support/mini",
    ] {
        let mut options = CompileOptions::default();
        options.font_dirs.push(dir.clone());
        let scene = compile(&text_doc(asked, "A"), &options);
        assert_eq!(scene.missing_fonts, Vec::<String>::new(), "{asked}");
        assert!(drawn_with_mini(&scene), "{asked}: {:?}", scene.strokes);
        assert!(scene.font_substitutions.is_empty(), "{asked}");
    }
    let mut options = CompileOptions::default();
    options.font_dirs.push(dir);
    let scene = compile(&text_doc("maxi.shx", "A"), &options);
    assert_eq!(scene.missing_fonts, ["maxi.shx"]);
    assert!(!drawn_with_mini(&scene));
}

#[test]
fn a_missing_font_is_drawn_with_the_fallback_font_and_reported() {
    let mini: std::sync::Arc<[u8]> = MINI_SHP.as_bytes().into();
    let doc = text_doc("gone.shx", "A");
    let mut options = with_fonts(&[("Mini.shp", mini)]);
    // Nothing stands in but the built-in font.
    let scene = compile(&doc, &options);
    assert_eq!(scene.missing_fonts, ["gone.shx"]);
    assert!(scene.font_substitutions.is_empty());
    assert!(!drawn_with_mini(&scene) && !scene.strokes.is_empty());
    // What FONTALT names, looked up like any other font.
    options.fallback_font = Some("MINI".to_string());
    let scene = compile(&doc, &options);
    assert_eq!(scene.missing_fonts, ["gone.shx"]);
    assert_eq!(
        scene.font_substitutions,
        [("gone.shx".to_string(), "mini.shp".to_string())]
    );
    assert!(drawn_with_mini(&scene));
    // A fallback that is not there either leaves the built-in font.
    options.fallback_font = Some("simplex.shx".to_string());
    let scene = compile(&doc, &options);
    assert!(scene.font_substitutions.is_empty());
    assert!(!drawn_with_mini(&scene) && !scene.strokes.is_empty());
}

#[test]
fn a_font_map_replaces_a_font_before_it_is_looked_up() {
    let mini: std::sync::Arc<[u8]> = MINI_SHP.as_bytes().into();
    let mut options = with_fonts(&[("mini.shp", mini)]);
    options.font_map = super::parse_font_map("other;x.shx\nGONE;Mini.shp\n");
    for asked in ["gone.shx", "Gone", r"D:\fonts\gone.shx"] {
        let scene = compile(&text_doc(asked, "A"), &options);
        assert!(drawn_with_mini(&scene), "{asked}");
        assert_eq!(scene.missing_fonts, Vec::<String>::new(), "{asked}");
        let asked = asked.rsplit('\\').next().unwrap().to_lowercase();
        assert_eq!(scene.font_substitutions, [(asked, "mini.shp".to_string())]);
    }
    // A substitute that is not there: the font the style asked for is missing.
    options.font_map = super::parse_font_map("gone;nowhere.shx");
    let scene = compile(&text_doc("gone.shx", "A"), &options);
    assert_eq!(scene.missing_fonts, ["gone.shx"]);
    assert!(scene.font_substitutions.is_empty());
}

#[test]
fn a_shape_file_is_never_replaced() {
    let mut doc = doc();
    let mut shapes = TextStyle::new("SHAPES");
    shapes.font_file = "gone.shx".to_string();
    shapes.is_shape_file = true;
    let style = doc.allocate_handle();
    shapes.set_handle(style);
    doc.text_styles.add(shapes).unwrap();
    let mut gap = LineTypeElement::space(4.0);
    gap.complex = Some(crate::tables::LineTypeComplexData {
        content: crate::tables::LineTypeComplexContent::Shape { shape_number: 65 },
        style_handle: style,
        scale: 1.0,
        source_flags: 0x04,
        ..crate::tables::LineTypeComplexData::default()
    });
    add_linetype(&mut doc, "SHAPED", vec![LineTypeElement::dash(4.0), gap]);
    let mut line = Line::from_coords(0.0, 0.0, 0.0, 24.0, 0.0, 0.0);
    line.common.linetype = "SHAPED".to_string();
    doc.add_entity(EntityType::Line(line)).unwrap();
    // Shape 65 of another file is another shape: neither the map nor the
    // fallback font may draw it.
    let mini: std::sync::Arc<[u8]> = MINI_SHP.as_bytes().into();
    let mut options = with_fonts(&[("mini.shp", mini)]);
    options.font_map = super::parse_font_map("gone;mini.shp");
    options.fallback_font = Some("mini.shp".to_string());
    let scene = compile(&doc, &options);
    assert_eq!(scene.missing_fonts, ["gone.shx"]);
    assert!(scene.font_substitutions.is_empty());
    assert!(!scene.strokes.is_empty());
    let lifted = scene
        .strokes
        .iter()
        .flat_map(|stroke| &stroke.points)
        .any(|point| point.y.abs() > 1e-9);
    assert!(!lifted, "a shape of another file was drawn");
}

#[cfg(feature = "render")]
#[test]
fn a_truetype_style_is_found_by_its_family_and_its_bold_and_italic_bits() {
    const BOLD: i32 = 0x0200_0000;
    const ITALIC: i32 = 0x0100_0000;
    let options = with_fonts(&[
        ("one.ttf", Made::family("Arial").file()),
        ("two.ttf", Made::styled("Arial", true, false).file()),
        ("three.ttf", Made::styled("Arial", false, true).file()),
        ("four.ttf", Made::styled("Arial", true, true).file()),
    ]);
    for (family, flags, file) in [
        ("Arial", 34, "one.ttf"),
        ("arial", 34 | BOLD, "two.ttf"),
        ("Arial CE", 34 | 238 << 8 | ITALIC, "three.ttf"),
        ("Arial", 34 | BOLD | ITALIC, "four.ttf"),
    ] {
        // The file the style names is not there: the family finds the face.
        let scene = compile(&family_doc("arial.ttf", family, flags, "A"), &options);
        assert_eq!(scene.glyphs.len(), 1, "{family} {flags:#x}");
        assert_eq!(scene.glyphs[0].font, file, "{family} {flags:#x}");
        assert_eq!(scene.missing_fonts, Vec::<String>::new());
        assert!(scene.strokes.is_empty());
    }
    // The file it names is the regular face; the bits ask for the bold one.
    let options = with_fonts(&[
        ("arial.ttf", Made::family("Arial").file()),
        ("arialbd.ttf", Made::styled("Arial", true, false).file()),
    ]);
    let scene = compile(&family_doc("arial.ttf", "Arial", 34 | BOLD, "A"), &options);
    assert_eq!(scene.glyphs[0].font, "arialbd.ttf");
    let scene = compile(&family_doc("arial.ttf", "Arial", 34, "A"), &options);
    assert_eq!(scene.glyphs[0].font, "arial.ttf");
    // A file of another family is still the file the style names.
    let scene = compile(
        &family_doc("ARIAL.TTF", "Helvetica Neue", 34, "A"),
        &options,
    );
    assert_eq!(scene.glyphs[0].font, "arial.ttf");
    assert!(scene.missing_fonts.is_empty());
}

#[cfg(feature = "render")]
#[test]
fn a_face_of_a_collection_is_named_with_its_index() {
    let pack = collection(&[
        Made::family("Gothic"),
        Made::styled("Gothic UI", false, false),
    ]);
    let options = with_fonts(&[("Pack.ttc", std::sync::Arc::clone(&pack))]);
    let scene = compile(&family_doc("", "Gothic UI", 34, "A"), &options);
    assert_eq!(scene.glyphs[0].font, "pack.ttc#1");
    let (bytes, index) = scene.font(&scene.glyphs[0].font).unwrap();
    assert!(std::sync::Arc::ptr_eq(bytes, &pack));
    assert_eq!(index, 1);
    // The file itself, as a style names it without a family, is its first face.
    let scene = compile(&text_doc("pack.ttc", "A"), &options);
    assert_eq!(scene.glyphs[0].font, "pack.ttc");
    assert_eq!(scene.font("pack.ttc").unwrap().1, 0);
    assert_eq!(scene.font("pack.ttc#1"), None);
}

#[cfg(feature = "render")]
#[test]
fn a_missing_truetype_family_is_replaced_and_reported() {
    let serif = Made {
        serif_style: 2,
        ..Made::family("Some Serif")
    };
    let options = with_fonts(&[
        ("serif.ttf", serif.file()),
        ("sans.ttf", Made::family("Some Sans").file()),
        (
            "LiberationSans-Regular.ttf",
            Made::family("Liberation Sans").file(),
        ),
        ("mini.shp", MINI_SHP.as_bytes().into()),
    ]);
    let replaced = |doc: &CadDocument, options: &CompileOptions| {
        let scene = compile(doc, options);
        let font = scene.glyphs.first().map(|run| run.font.clone());
        (font, scene.missing_fonts, scene.font_substitutions)
    };
    let pair = |from: &str, to: &str| vec![(from.to_string(), to.to_string())];
    // A family with the same advances first.
    let (font, missing, substitutions) =
        replaced(&family_doc("arial.ttf", "Arial", 34, "A"), &options);
    assert_eq!(font.as_deref(), Some("liberationsans-regular.ttf"));
    assert_eq!(missing, ["arial.ttf", "arial"]);
    assert_eq!(
        substitutions,
        pair("arial.ttf", "liberationsans-regular.ttf")
    );
    // A file named without its family is known by its name.
    let (font, missing, _) = replaced(&text_doc("ARIALBD.TTF", "A"), &options);
    assert_eq!(font.as_deref(), Some("liberationsans-regular.ttf"));
    assert_eq!(missing, ["arialbd.ttf"]);
    // Then a family of the kind the pitch-and-family byte names: 18 is roman.
    let (font, missing, substitutions) = replaced(&family_doc("", "Garamond", 18, "A"), &options);
    assert_eq!(font.as_deref(), Some("serif.ttf"));
    assert_eq!(missing, ["garamond"]);
    assert_eq!(substitutions, pair("garamond", "serif.ttf"));
    let (font, _, _) = replaced(&family_doc("verdana.ttf", "Verdana", 34, "A"), &options);
    assert_eq!(font.as_deref(), Some("sans.ttf"));
    // Then the fallback font, here for a script face (66), and at last the
    // built-in one.
    let script = family_doc("script.ttf", "Brush Script", 66, "A");
    let mut with_fallback = options;
    let options = &mut with_fallback;
    let scene = compile(&script, options);
    assert!(scene.glyphs.is_empty() && !drawn_with_mini(&scene) && !scene.strokes.is_empty());
    assert!(scene.font_substitutions.is_empty());
    options.fallback_font = Some("mini".to_string());
    let scene = compile(&script, options);
    assert!(drawn_with_mini(&scene));
    assert_eq!(scene.missing_fonts, ["script.ttf", "brush script"]);
    assert_eq!(scene.font_substitutions, pair("script.ttf", "mini.shp"));
}

#[cfg(feature = "render")]
#[test]
fn characters_a_truetype_face_lacks_are_drawn_from_a_face_that_has_them() {
    let han = Made {
        only: Some('中'),
        ..Made::family("Han")
    };
    let options = with_fonts(&[("standard.ttf", TEST_FONT.into()), ("han.ttf", han.file())]);
    let scene = compile(&text_doc("standard.ttf", "A中中 A"), &options);
    let runs: Vec<(&str, &str)> = scene
        .glyphs
        .iter()
        .map(|run| (run.text.as_str(), run.font.as_str()))
        .collect();
    assert_eq!(
        runs,
        [
            ("A", "standard.ttf"),
            ("中中 ", "han.ttf"),
            ("A", "standard.ttf")
        ]
    );
    // Each piece starts where the one before it ended.
    let starts: Vec<f64> = scene.glyphs.iter().map(|run| run.anchor.x).collect();
    assert!(
        starts[0] == 0.0 && starts[0] < starts[1] && starts[1] < starts[2],
        "{starts:?}"
    );
    assert!(scene.glyphs.iter().all(|run| run.horizontal == 0));
    assert!(scene.fallbacks.is_empty());
    assert_eq!(
        scene.font_substitutions,
        [("standard.ttf".to_string(), "han.ttf".to_string())]
    );
    let listed: Vec<&str> = scene.fonts.iter().map(|(name, _)| name.as_str()).collect();
    assert_eq!(listed, ["standard.ttf", "han.ttf"]);
    // Centred text stays centred on its point.
    let mut doc = text_doc("standard.ttf", "中A");
    for entity in doc.entities_mut() {
        if let EntityType::Text(text) = entity {
            text.horizontal_alignment = crate::entities::TextHorizontalAlignment::Center;
            text.alignment_point = Some(Vector3::ZERO);
        }
    }
    let scene = compile(&doc, &options);
    assert_eq!(scene.glyphs.len(), 2);
    assert!(scene.glyphs[0].anchor.x < 0.0 && scene.glyphs[1].anchor.x > scene.glyphs[0].anchor.x);
    // A character no face has stays in its run, which is reported.
    let scene = compile(&text_doc("standard.ttf", "A文"), &options);
    assert_eq!(scene.glyphs.len(), 1);
    assert_eq!(scene.glyphs[0].text, "A文");
    assert_eq!(scene.fallbacks.len(), 1);
    assert_eq!(scene.fallbacks[0].kind, "Text");
}

/// The strokes a scene drew, each by its first and last x.
fn spans(scene: &super::Scene) -> Vec<(f64, f64)> {
    scene
        .strokes
        .iter()
        .filter_map(|stroke| Some((stroke.points.first()?.x, stroke.points.last()?.x)))
        .collect()
}

#[cfg(feature = "render")]
#[test]
fn a_character_the_shx_fonts_lack_is_drawn_by_a_truetype_fallback_font() {
    // The SHX font has `A` (a bar 4 units long) and its question mark (2);
    // a western drawing has no `č` in it.
    let shx = bars(&[(0x3F, 2), (0x41, 4)]);
    let sans = Made {
        only: Some('č'),
        ..Made::family("Sans")
    };
    let mut options = with_fonts(&[("bars.shx", shx), ("sans.ttf", sans.file())]);
    let doc = text_doc("bars.shx", "AčA");
    // Without a fallback font the question mark stands in, reported.
    let scene = compile(&doc, &options);
    assert!(scene.glyphs.is_empty());
    assert_eq!(scene.fallbacks.len(), 1);
    assert!((reach(&scene) - 10.0).abs() < 1e-9, "{}", reach(&scene));
    // With one, its glyph takes the room it needs between the bars.
    options.fallback_font = Some("sans.ttf".to_string());
    let scene = compile(&doc, &options);
    assert!(scene.fallbacks.is_empty(), "{:?}", scene.fallbacks);
    let runs: Vec<(&str, &str)> = scene
        .glyphs
        .iter()
        .map(|run| (run.text.as_str(), run.font.as_str()))
        .collect();
    assert_eq!(runs, [("č", "sans.ttf")]);
    let run = &scene.glyphs[0];
    // At the SHX capitals' height, on the baseline after the first bar.
    assert!((run.height - 6.0).abs() < 1e-9, "{}", run.height);
    assert!((run.anchor.x - 4.0).abs() < 1e-9 && run.anchor.y.abs() < 1e-9);
    assert_eq!((run.horizontal, run.vertical), (0, 0));
    let spans = spans(&scene);
    assert_eq!(spans.len(), 2, "{spans:?}");
    assert!((spans[0].0 - 0.0).abs() < 1e-9 && (spans[0].1 - 4.0).abs() < 1e-9);
    // The second bar starts where the stand-in's room ends.
    let room = spans[1].0 - 4.0;
    assert!(room > 0.0, "{spans:?}");
    assert!((spans[1].1 - spans[1].0 - 4.0).abs() < 1e-9);
    assert!(
        (run.width_factor - 1.0).abs() < 1e-6,
        "{}",
        run.width_factor
    );
    let listed: Vec<&str> = scene.fonts.iter().map(|(name, _)| name.as_str()).collect();
    assert_eq!(listed, ["sans.ttf"]);
    // The scene says which font drew characters of which.
    assert_eq!(
        scene.font_substitutions,
        [("bars.shx".to_string(), "sans.ttf".to_string())]
    );
    // Centred text is centred on its point with the stand-in's room.
    let mut doc = text_doc("bars.shx", "AčA");
    for entity in doc.entities_mut() {
        if let EntityType::Text(text) = entity {
            text.horizontal_alignment = crate::entities::TextHorizontalAlignment::Center;
            text.alignment_point = Some(Vector3::ZERO);
        }
    }
    let scene = compile(&doc, &options);
    let spans = super_spans(&scene);
    let half = (8.0 + room) / 2.0;
    assert!(
        (spans.0 + half).abs() < 1e-9 && (spans.1 - half).abs() < 1e-9,
        "{spans:?}"
    );
    assert!((scene.glyphs[0].anchor.x - (4.0 - half)).abs() < 1e-9);
    // A character the fallback font lacks too keeps the question mark.
    let scene = compile(&text_doc("bars.shx", "AžA"), &options);
    assert!(scene.glyphs.is_empty());
    assert_eq!(scene.fallbacks.len(), 1);
    assert!(scene.font_substitutions.is_empty());
}

/// Without the `render` feature a glyph cannot be measured: a TrueType
/// fallback font stands in for no character of an SHX style.
#[cfg(not(feature = "render"))]
#[test]
fn without_glyph_metrics_a_truetype_fallback_font_leaves_the_question_mark() {
    let sans = Made {
        only: Some('č'),
        ..Made::family("Sans")
    };
    let options = CompileOptions {
        fallback_font: Some("sans.ttf".to_string()),
        ..with_fonts(&[
            ("bars.shx", bars(&[(0x3F, 2), (0x41, 4)])),
            ("sans.ttf", sans.file()),
        ])
    };
    let scene = compile(&text_doc("bars.shx", "AčA"), &options);
    assert!(scene.glyphs.is_empty(), "{:?}", scene.glyphs);
    assert_eq!(scene.fallbacks.len(), 1);
    assert!(scene.font_substitutions.is_empty());
    let lengths: Vec<f64> = spans(&scene)
        .iter()
        .map(|(start, end)| end - start)
        .collect();
    assert_eq!(lengths, [4.0, 2.0, 4.0]);
    assert!((reach(&scene) - 10.0).abs() < 1e-9, "{}", reach(&scene));
}

/// The leftmost and rightmost x of what a scene stroked.
fn super_spans(scene: &super::Scene) -> (f64, f64) {
    scene
        .strokes
        .iter()
        .flat_map(|stroke| &stroke.points)
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(low, high), point| {
            (low.min(point.x), high.max(point.x))
        })
}

#[test]
fn a_character_the_shx_fonts_lack_is_drawn_by_an_shx_fallback_font() {
    // `é` is 0xE9 in a western drawing: the fallback font has it (5 units
    // long), the style's font does not.
    let options = CompileOptions {
        fallback_font: Some("more.shx".to_string()),
        ..with_fonts(&[
            ("bars.shx", bars(&[(0x3F, 2), (0x41, 4)])),
            ("more.shx", bars(&[(0xE9, 5)])),
        ])
    };
    let scene = compile(&text_doc("bars.shx", "AéA"), &options);
    assert!(scene.fallbacks.is_empty() && scene.glyphs.is_empty());
    let spans = spans(&scene);
    let lengths: Vec<f64> = spans.iter().map(|(start, end)| end - start).collect();
    assert_eq!(lengths, [4.0, 5.0, 4.0], "{spans:?}");
    assert!((reach(&scene) - 13.0).abs() < 1e-9, "{}", reach(&scene));
    // The scene says which font drew characters of which.
    assert_eq!(
        scene.font_substitutions,
        [("bars.shx".to_string(), "more.shx".to_string())]
    );
    // Nothing is listed for a text the font draws all of.
    let scene = compile(&text_doc("bars.shx", "AA"), &options);
    assert!(scene.font_substitutions.is_empty());
}

#[cfg(feature = "render")]
#[test]
fn an_mtext_measures_the_room_of_an_shx_stand_in() {
    // The words wrap where the stand-in's width puts them: the room of `č`
    // in the fallback face counts, not the question mark's 2 units.
    let shx = bars(&[(0x3F, 2), (0x41, 4), (0x20, 1)]);
    let sans = Made {
        only: Some('č'),
        ..Made::family("Sans")
    };
    let options = CompileOptions {
        fallback_font: Some("sans.ttf".to_string()),
        ..with_fonts(&[("bars.shx", shx), ("sans.ttf", sans.file())])
    };
    let mut doc = doc();
    doc.text_styles.get_mut("Standard").unwrap().font_file = "bars.shx".to_string();
    let mut mtext = MText::with_value("AčA", Vector3::ZERO).with_height(6.0);
    mtext.rectangle_width = 0.0;
    doc.add_entity(EntityType::MText(Box::new(mtext))).unwrap();
    let scene = compile(&doc, &options);
    assert!(scene.fallbacks.is_empty(), "{:?}", scene.fallbacks);
    assert_eq!(scene.glyphs.len(), 1);
    let drawn = spans(&scene);
    assert_eq!(drawn.len(), 2, "{drawn:?}");
    // The bars stand as far apart as in a TEXT: the stand-in's room.
    let text = spans(&compile(&text_doc("bars.shx", "AčA"), &options));
    let gap = |spans: &[(f64, f64)]| spans[1].0 - spans[0].0;
    assert!(
        (gap(&drawn) - gap(&text)).abs() < 1e-9,
        "{drawn:?} {text:?}"
    );
}

/// `text_doc`, its TEXT changed by `change`.
#[cfg(feature = "render")]
fn changed_text_doc(font_file: &str, value: &str, change: impl Fn(&mut Text)) -> CadDocument {
    let mut doc = text_doc(font_file, value);
    for entity in doc.entities_mut() {
        if let EntityType::Text(text) = entity {
            change(text);
        }
    }
    doc
}

#[cfg(feature = "render")]
#[test]
fn a_truetype_stand_in_is_a_glyph_run_with_the_labels_slant_mirroring_and_width() {
    let shx = bars(&[(0x3F, 2), (0x41, 4)]);
    let sans = Made {
        only: Some('č'),
        ..Made::family("Sans")
    };
    let options = CompileOptions {
        fallback_font: Some("sans.ttf".to_string()),
        ..with_fonts(&[("bars.shx", shx), ("sans.ttf", sans.file())])
    };
    let near = |a: Vector3, b: Vector3| (a - b).length() < 1e-9;
    // The one glyph run of a scene, which has unit axes whatever the label.
    let only_run = |doc: &CadDocument| {
        let scene = compile(doc, &options);
        assert_eq!(scene.glyphs.len(), 1, "{:?}", scene.fallbacks);
        let run = scene.glyphs[0].clone();
        assert!(
            (run.axis_x.length() - 1.0).abs() < 1e-12,
            "{:?}",
            run.axis_x
        );
        assert!(
            (run.axis_y.length() - 1.0).abs() < 1e-12,
            "{:?}",
            run.axis_y
        );
        assert!(run.axis_x.dot(&run.axis_y).abs() < 1e-12);
        assert_eq!((run.horizontal, run.vertical, run.rotation), (0, 0, 0.0));
        (run, spans(&scene))
    };
    // The room the stand-in takes in the plain text.
    let (plain, bars_drawn) = only_run(&text_doc("bars.shx", "AčA"));
    assert_eq!(bars_drawn.len(), 2, "{bars_drawn:?}");
    let room = bars_drawn[1].0 - 4.0;
    assert!(room > 0.0, "{bars_drawn:?}");
    assert!(near(plain.axis_x, Vector3::UNIT_X) && near(plain.axis_y, Vector3::UNIT_Y));
    assert!(plain.oblique == 0.0 && !plain.backward && !plain.upside_down);
    // Slanted text: the run carries the angle, its axes stay square.
    let (run, _) = only_run(&changed_text_doc("bars.shx", "AčA", |text| {
        text.oblique_angle = 0.3;
    }));
    assert!((run.oblique - 0.3).abs() < 1e-12, "{}", run.oblique);
    assert!(near(run.axis_x, Vector3::UNIT_X) && near(run.axis_y, Vector3::UNIT_Y));
    assert!(
        near(run.anchor, Vector3::new(4.0, 0.0, 0.0)),
        "{:?}",
        run.anchor
    );
    assert!((run.height - 6.0).abs() < 1e-9 && (run.width_factor - 1.0).abs() < 1e-9);
    // Backwards text: the flag, not a mirrored axis; the run starts where
    // the first bar ends, left of the insertion point, and the second bar
    // begins where the mirrored room ends.
    let (run, drawn) = only_run(&changed_text_doc("bars.shx", "AčA", |text| {
        text.generation_flags = 2;
    }));
    assert!(run.backward && !run.upside_down);
    assert!(near(run.axis_x, Vector3::UNIT_X) && near(run.axis_y, Vector3::UNIT_Y));
    assert!(
        near(run.anchor, Vector3::new(-4.0, 0.0, 0.0)),
        "{:?}",
        run.anchor
    );
    assert!((drawn[1].0 + 4.0 + room).abs() < 1e-9, "{drawn:?}");
    // Upside-down text.
    let (run, _) = only_run(&changed_text_doc("bars.shx", "AčA", |text| {
        text.generation_flags = 4;
    }));
    assert!(run.upside_down && !run.backward);
    assert!(near(run.axis_x, Vector3::UNIT_X) && near(run.axis_y, Vector3::UNIT_Y));
    assert!(
        near(run.anchor, Vector3::new(4.0, 0.0, 0.0)),
        "{:?}",
        run.anchor
    );
    // A width factor widens the run as it widens the bars and the room.
    let (run, drawn) = only_run(&changed_text_doc("bars.shx", "AčA", |text| {
        text.width_factor = 2.0;
    }));
    assert!(
        (run.width_factor - 2.0).abs() < 1e-9,
        "{}",
        run.width_factor
    );
    assert!((run.height - 6.0).abs() < 1e-9, "{}", run.height);
    assert!(
        near(run.anchor, Vector3::new(8.0, 0.0, 0.0)),
        "{:?}",
        run.anchor
    );
    assert!((drawn[1].0 - 8.0 - 2.0 * room).abs() < 1e-9, "{drawn:?}");
    // Turned text: the axes turn, and stay unit vectors.
    let (run, _) = only_run(&changed_text_doc("bars.shx", "AčA", |text| {
        text.rotation = FRAC_PI_2;
    }));
    assert!(near(run.axis_x, Vector3::UNIT_Y), "{:?}", run.axis_x);
    assert!(
        near(run.anchor, Vector3::new(0.0, 4.0, 0.0)),
        "{:?}",
        run.anchor
    );
    // Middle text is centred on the ink of the stand-in, as the same glyph
    // is when the face draws the whole text.
    let middle = |text: &mut Text| {
        text.horizontal_alignment = crate::entities::TextHorizontalAlignment::Middle;
        text.alignment_point = Some(Vector3::ZERO);
    };
    let (run, _) = only_run(&changed_text_doc("bars.shx", "č", middle));
    let whole = compile(&changed_text_doc("sans.ttf", "č", middle), &options);
    assert_eq!(whole.glyphs.len(), 1);
    let rise = whole.glyphs[0].anchor.y;
    assert!(
        (run.anchor.y - rise).abs() < 1e-9,
        "{} {rise}",
        run.anchor.y
    );
}

#[cfg(feature = "render")]
#[test]
fn hebrew_a_truetype_stand_in_draws_is_set_in_the_order_it_is_shown() {
    // A text that begins with a Hebrew letter runs from right to left: the
    // letter, stored first, stands right of the Latin word, as it does when
    // a TrueType face draws the whole text.
    let sans = Made {
        only: Some('א'),
        ..Made::family("Sans")
    };
    let options = CompileOptions {
        fallback_font: Some("sans.ttf".to_string()),
        ..with_fonts(&[
            ("bars.shx", bars(&[(0x3F, 2), (0x41, 4)])),
            ("sans.ttf", sans.file()),
        ])
    };
    let scene = compile(&text_doc("bars.shx", "אA"), &options);
    assert!(scene.fallbacks.is_empty(), "{:?}", scene.fallbacks);
    assert_eq!(scene.glyphs.len(), 1);
    assert_eq!(scene.glyphs[0].text, "א");
    let drawn = spans(&scene);
    assert_eq!(drawn, [(0.0, 4.0)]);
    assert!((scene.glyphs[0].anchor.x - 4.0).abs() < 1e-9);
    // A fallback font that lacks the letter too draws nothing, so nothing
    // is turned: the strokes are those drawn without a fallback font, the
    // question mark first.
    let other = Made {
        only: Some('č'),
        ..Made::family("Sans")
    };
    let fonts = [
        ("bars.shx", bars(&[(0x3F, 2), (0x41, 4)])),
        ("sans.ttf", other.file()),
    ];
    let without = compile(&text_doc("bars.shx", "אA"), &with_fonts(&fonts));
    assert_eq!(spans(&without), [(0.0, 2.0), (2.0, 6.0)]);
    let lacking = CompileOptions {
        fallback_font: Some("sans.ttf".to_string()),
        ..with_fonts(&fonts)
    };
    let scene = compile(&text_doc("bars.shx", "אA"), &lacking);
    assert_eq!(spans(&scene), spans(&without));
    assert!(scene.glyphs.is_empty(), "{:?}", scene.glyphs);
    assert_eq!(scene.fallbacks.len(), 1);
    assert!(scene.font_substitutions.is_empty());
}

#[cfg(feature = "render")]
#[test]
fn a_truetype_stand_in_is_stretched_with_aligned_and_fit_text() {
    use crate::entities::TextHorizontalAlignment as Justify;
    let sans = Made {
        only: Some('č'),
        ..Made::family("Sans")
    };
    let options = CompileOptions {
        fallback_font: Some("sans.ttf".to_string()),
        ..with_fonts(&[
            ("bars.shx", bars(&[(0x3F, 2), (0x41, 4)])),
            ("sans.ttf", sans.file()),
        ])
    };
    // The room the stand-in takes in plain text 6 high: the text is
    // 8 + room long.
    let plain = compile(&text_doc("bars.shx", "AčA"), &options);
    assert_eq!(plain.glyphs.len(), 1, "{:?}", plain.fallbacks);
    let room = spans(&plain)[1].0 - 4.0;
    assert!(room > 0.0);
    // Between two points twice as far apart.
    let far = 2.0 * (8.0 + room);
    let between = |justify: Justify, to: Vector3| {
        let doc = changed_text_doc("bars.shx", "AčA", |text| {
            text.horizontal_alignment = justify;
            text.alignment_point = Some(to);
        });
        let scene = compile(&doc, &options);
        assert_eq!(scene.glyphs.len(), 1, "{:?}", scene.fallbacks);
        scene
    };
    // Fit text keeps its height and is twice as wide: so is the run, which
    // starts where the first bar ends; the second bar ends at the point.
    let scene = between(Justify::Fit, Vector3::new(far, 0.0, 0.0));
    let run = &scene.glyphs[0];
    assert!((run.height - 6.0).abs() < 1e-9, "{}", run.height);
    assert!((run.width_factor - 2.0).abs() < 1e-9, "{}", run.width_factor);
    assert!((run.anchor - Vector3::new(8.0, 0.0, 0.0)).length() < 1e-9);
    let drawn = spans(&scene);
    assert!((drawn[1].0 - (8.0 + 2.0 * room)).abs() < 1e-9, "{drawn:?}");
    assert!((drawn[1].1 - far).abs() < 1e-9, "{drawn:?}");
    // Aligned text grows with its width: the run is twice as high at its
    // own proportions, in the same room.
    let scene = between(Justify::Aligned, Vector3::new(far, 0.0, 0.0));
    let run = &scene.glyphs[0];
    assert!((run.height - 12.0).abs() < 1e-9, "{}", run.height);
    assert!((run.width_factor - 1.0).abs() < 1e-9, "{}", run.width_factor);
    assert!((run.anchor - Vector3::new(8.0, 0.0, 0.0)).length() < 1e-9);
    let drawn = spans(&scene);
    assert!((drawn[1].0 - (8.0 + 2.0 * room)).abs() < 1e-9, "{drawn:?}");
    // The baseline runs to the second point wherever it is.
    let scene = between(Justify::Fit, Vector3::new(0.0, far, 0.0));
    let run = &scene.glyphs[0];
    assert!((run.axis_x - Vector3::UNIT_Y).length() < 1e-9, "{:?}", run.axis_x);
    assert!((run.axis_x.length() - 1.0).abs() < 1e-12);
    assert!((run.anchor - Vector3::new(0.0, 8.0, 0.0)).length() < 1e-9);
    assert!((run.width_factor - 2.0).abs() < 1e-9, "{}", run.width_factor);
}

/// Fonts whose `é` the style's font lacks and the fallback font draws 5
/// units long; `A` is 4 long and the question mark 2, all 6 high.
fn bars_with_a_fallback() -> CompileOptions {
    CompileOptions {
        fallback_font: Some("more.shx".to_string()),
        ..with_fonts(&[
            ("bars.shx", bars(&[(0x3F, 2), (0x41, 4)])),
            ("more.shx", bars(&[(0xE9, 5)])),
        ])
    }
}

#[test]
fn arc_aligned_text_is_spaced_by_the_stand_ins_it_draws() {
    let mut doc = doc();
    doc.text_styles.get_mut("Standard").unwrap().font_file = "bars.shx".to_string();
    doc.add_entity(EntityType::Extended(Box::new(ExtendedEntity {
        common: EntityCommon::default(),
        data: ExtendedEntityData::ArcAlignedText(crate::entities::ArcAlignedTextData {
            text: "AéA".to_string(),
            font_name: String::new(),
            big_font_name: String::new(),
            style_name: "Standard".to_string(),
            center: Vector3::ZERO,
            radius: 100.0,
            x_scale: 1.0,
            text_size: 6.0,
            character_spacing: 0.0,
            offset_from_arc: 0.0,
            right_offset: 0.0,
            left_offset: 0.0,
            start_angle: 0.0,
            end_angle: 1.0,
            reverse: false,
            text_direction: 0,
            alignment: 0,
            text_position: 0,
            bold: false,
            italic: false,
            underlined: false,
            character_set: 0,
            pitch_and_family: 0,
            is_shx: true,
            text_color: 0,
            normal: Vector3::UNIT_Z,
            wizard_flag: false,
            arc_handle: Handle::NULL,
        }),
    })))
    .unwrap();
    let scene = compile(&doc, &bars_with_a_fallback());
    assert!(scene.fallbacks.is_empty(), "{:?}", scene.fallbacks);
    // Each character is a bar, as long as its own font draws it.
    let lengths: Vec<f64> = scene
        .strokes
        .iter()
        .map(|stroke| {
            let (first, last) = (stroke.points[0], stroke.points[stroke.points.len() - 1]);
            ((last - first).length() * 1e6).round() / 1e6
        })
        .collect();
    assert_eq!(lengths, [4.0, 5.0, 4.0]);
    // A character stands at the middle of its share of the arc: the shares
    // are the advances of what is drawn, 4, 5 and 4 along a radius of 100.
    let along: Vec<f64> = scene
        .strokes
        .iter()
        .map(|stroke| stroke.points[0].y.atan2(stroke.points[0].x) * 100.0)
        .collect();
    for (got, want) in along.iter().zip([2.0, 6.5, 11.0]) {
        assert!((got - want).abs() < 1e-6, "{along:?}");
    }
}

#[test]
fn a_tolerance_box_is_as_wide_as_the_stand_ins_of_its_text() {
    let mut doc = doc();
    doc.text_styles.get_mut("Standard").unwrap().font_file = "bars.shx".to_string();
    let style = doc.dim_styles.get_mut("Standard").unwrap();
    style.dimtxt = 2.0;
    style.dimgap = 0.5;
    style.dimscale = 1.0;
    doc.add_entity(EntityType::Tolerance(Box::new(
        crate::entities::Tolerance::with_text(Vector3::new(10.0, 20.0, 0.0), "AéA"),
    )))
    .unwrap();
    let scene = compile(&doc, &bars_with_a_fallback());
    assert!(scene.fallbacks.is_empty(), "{:?}", scene.fallbacks);
    // Text 2 high in a font 6 high: 4 + 5 + 4 units are 13 / 3 wide, with
    // a gap of 0.5 either side, from the insertion point.
    let right = super_spans(&scene).1;
    assert!((right - (10.0 + 13.0 / 3.0 + 1.0)).abs() < 1e-9, "{right}");
    // The bars end a gap before the frame does.
    let ink = scene
        .strokes
        .iter()
        .filter(|stroke| {
            stroke
                .points
                .iter()
                .all(|point| (point.y - 20.0).abs() < 1.4)
        })
        .flat_map(|stroke| &stroke.points)
        .fold(f64::NEG_INFINITY, |reach, point| reach.max(point.x));
    assert!((ink - (right - 0.5)).abs() < 1e-9, "{ink} {right}");
}

#[test]
fn an_mtext_frame_goes_round_the_ink_of_a_stand_in() {
    let mut doc = doc();
    doc.text_styles.get_mut("Standard").unwrap().font_file = "bars.shx".to_string();
    let mut mtext = MText::with_value("Aé", Vector3::ZERO).with_height(6.0);
    mtext.rectangle_width = 0.0;
    mtext.background_fill_flags = 16;
    mtext.background_scale = 1.0;
    doc.add_entity(EntityType::MText(Box::new(mtext))).unwrap();
    let scene = compile(&doc, &bars_with_a_fallback());
    assert!(scene.fallbacks.is_empty(), "{:?}", scene.fallbacks);
    // Without a defined width the frame goes round the ink sideways: the
    // 4 units of `A` and the 5 of the stand-in, not the question mark's 2.
    let frames: Vec<(f64, f64)> = scene
        .strokes
        .iter()
        .filter(|stroke| stroke.points.len() == 5)
        .map(|stroke| {
            stroke
                .points
                .iter()
                .fold((f64::INFINITY, f64::NEG_INFINITY), |(low, high), point| {
                    (low.min(point.x), high.max(point.x))
                })
        })
        .collect();
    assert_eq!(frames.len(), 1, "{frames:?}");
    assert!(
        frames[0].0.abs() < 1e-9 && (frames[0].1 - 9.0).abs() < 1e-9,
        "{frames:?}"
    );
}

#[cfg(feature = "render")]
#[test]
fn a_fallback_only_face_never_stands_in_for_a_family() {
    // A drawing asks for Arial; Arimo was supplied as a font, Liberation
    // Sans only as the fallback. Arial's look-alikes are Helvetica,
    // Liberation Sans, Arimo and Nimbus Sans, in that order: a plain face
    // of Liberation Sans would stand in ahead of Arimo, a fallback-only one
    // does not.
    let doc = family_doc("arial.ttf", "Arial", 0x22, "A");
    let arimo = Made::family("Arimo").file();
    let liberation = Made::family("Liberation Sans").file();
    let fonts = super::FontLibrary::new()
        .add_file("arimo.ttf", std::sync::Arc::clone(&arimo))
        .add_fallback_file("liberation.ttf", std::sync::Arc::clone(&liberation));
    let options = CompileOptions {
        fonts: Some(fonts),
        fallback_font: Some("liberation.ttf".to_string()),
        ..CompileOptions::default()
    };
    let scene = compile(&doc, &options);
    assert_eq!(scene.glyphs.len(), 1);
    assert_eq!(scene.glyphs[0].font, "arimo.ttf");
    assert_eq!(
        scene.font_substitutions,
        [("arial.ttf".to_string(), "arimo.ttf".to_string())]
    );
    // Supplied as a plain font, Liberation Sans comes first.
    let plain = CompileOptions {
        fonts: Some(
            super::FontLibrary::new()
                .add_file("arimo.ttf", arimo)
                .add_file("liberation.ttf", liberation),
        ),
        ..options
    };
    assert_eq!(compile(&doc, &plain).glyphs[0].font, "liberation.ttf");
}

#[cfg(feature = "render")]
#[test]
fn a_fallback_only_face_draws_only_as_the_fallback_font() {
    let liberation = Made::family("Liberation Sans").file();
    let only = |fallback: Option<&str>| CompileOptions {
        fonts: Some(
            super::FontLibrary::new()
                .add_fallback_file("liberation.ttf", std::sync::Arc::clone(&liberation)),
        ),
        fallback_font: fallback.map(str::to_string),
        ..CompileOptions::default()
    };
    // Not by the file a style names, its family or a generic kind.
    for doc in [
        text_doc("liberation.ttf", "A"),
        family_doc("gone.ttf", "Liberation Sans", 0x22, "A"),
        family_doc("gone.ttf", "Verdana", 0x22, "A"),
    ] {
        let scene = compile(&doc, &only(None));
        assert!(scene.glyphs.is_empty(), "{:?}", scene.glyphs);
        assert!(!scene.missing_fonts.is_empty());
    }
    // As the fallback font: a whole text whose font is missing...
    let scene = compile(&text_doc("gone.shx", "A"), &only(Some("liberation.ttf")));
    assert_eq!(scene.glyphs.len(), 1);
    assert_eq!(scene.glyphs[0].font, "liberation.ttf");
    assert_eq!(
        scene.font_substitutions,
        [("gone.shx".to_string(), "liberation.ttf".to_string())]
    );
    // ...and a character a face lacks, TrueType or SHX.
    let han = Made {
        only: Some('中'),
        ..Made::family("Han")
    };
    let library = super::FontLibrary::new()
        .add_file("standard.ttf", std::sync::Arc::<[u8]>::from(TEST_FONT))
        .add_file("bars.shx", bars(&[(0x3F, 2), (0x41, 4)]))
        .add_fallback_file("han.ttf", han.file());
    let options = |fallback: Option<&str>| CompileOptions {
        fonts: Some(library.clone()),
        fallback_font: fallback.map(str::to_string),
        ..CompileOptions::default()
    };
    let runs = |scene: &super::Scene| -> Vec<(String, String)> {
        scene
            .glyphs
            .iter()
            .map(|run| (run.text.clone(), run.font.clone()))
            .collect()
    };
    let scene = compile(&text_doc("standard.ttf", "A中"), &options(Some("han.ttf")));
    assert_eq!(
        runs(&scene),
        [
            ("A".to_string(), "standard.ttf".to_string()),
            ("中".to_string(), "han.ttf".to_string())
        ]
    );
    assert!(scene.fallbacks.is_empty());
    // Not named as the fallback, it is no face a character is taken from.
    let scene = compile(&text_doc("standard.ttf", "A中"), &options(None));
    assert_eq!(
        runs(&scene),
        [("A中".to_string(), "standard.ttf".to_string())]
    );
    assert_eq!(scene.fallbacks.len(), 1);
    let scene = compile(&text_doc("bars.shx", "A中"), &options(Some("han.ttf")));
    assert_eq!(runs(&scene), [("中".to_string(), "han.ttf".to_string())]);
    assert!(scene.fallbacks.is_empty());
}

#[test]
fn a_fallback_only_shx_font_draws_only_as_the_fallback_font() {
    let library = super::FontLibrary::new()
        .add_file("bars.shx", bars(&[(0x3F, 2), (0x41, 4)]))
        .add_fallback_file("more.shx", bars(&[(0x41, 3), (0xE9, 5)]));
    let options = |fallback: Option<&str>| CompileOptions {
        fonts: Some(library.clone()),
        fallback_font: fallback.map(str::to_string),
        ..CompileOptions::default()
    };
    let lengths = |scene: &super::Scene| -> Vec<f64> {
        spans(scene).iter().map(|(start, end)| end - start).collect()
    };
    // Not by the file a style names, fallback font or not.
    for fallback in [None, Some("bars.shx")] {
        let scene = compile(&text_doc("more.shx", "A"), &options(fallback));
        assert_eq!(scene.missing_fonts, ["more.shx"]);
        assert_ne!(lengths(&scene), [3.0]);
    }
    // A style that names it while it is the fallback font does not find it
    // either and is drawn by it as the fallback: missing, and not listed
    // as replaced by itself.
    let scene = compile(&text_doc("more.shx", "A"), &options(Some("more.shx")));
    assert_eq!(scene.missing_fonts, ["more.shx"]);
    assert_eq!(lengths(&scene), [3.0]);
    assert!(
        scene.font_substitutions.is_empty(),
        "{:?}",
        scene.font_substitutions
    );
    // As the fallback font: a whole text whose font is missing...
    let scene = compile(&text_doc("gone.shx", "A"), &options(Some("more.shx")));
    assert_eq!(lengths(&scene), [3.0]);
    assert_eq!(
        scene.font_substitutions,
        [("gone.shx".to_string(), "more.shx".to_string())]
    );
    // ...and a character the font of a style lacks.
    let scene = compile(&text_doc("bars.shx", "AéA"), &options(Some("more.shx")));
    assert_eq!(lengths(&scene), [4.0, 5.0, 4.0]);
    assert!(scene.fallbacks.is_empty(), "{:?}", scene.fallbacks);
    // Not named as the fallback font, it is not where a character is taken
    // from.
    let scene = compile(&text_doc("bars.shx", "AéA"), &options(None));
    assert_eq!(lengths(&scene), [4.0, 2.0, 4.0]);
    assert_eq!(scene.fallbacks.len(), 1);
    // A font like any other added under its name after it was used is what
    // the name means from then on: found by a style, and drawn as itself.
    let library = library.add_file("more.shx", bars(&[(0x41, 7)]));
    let later = CompileOptions {
        fonts: Some(library),
        ..CompileOptions::default()
    };
    let scene = compile(&text_doc("more.shx", "A"), &later);
    assert!(scene.missing_fonts.is_empty(), "{:?}", scene.missing_fonts);
    assert_eq!(lengths(&scene), [7.0]);
}

#[test]
fn a_shapes_font_is_read_in_the_drawings_code_page() {
    // Windows-1250 has č at 0xE8: the font draws 5 units there, 2 for `?`.
    let options = with_fonts(&[("CZ.SHX", bars(&[(0x3F, 2), (0x41, 4), (0xE8, 5)]))]);
    let mut doc = text_doc("cz.shx", "Ač");
    doc.header.code_page = "ANSI_1250".to_string();
    let scene = compile(&doc, &options);
    assert!(scene.fallbacks.is_empty() && scene.missing_fonts.is_empty());
    assert!((reach(&scene) - 9.0).abs() < 1e-9, "{}", reach(&scene));
    // In a western drawing the font has no č: its question mark, reported.
    doc.header.code_page = "ANSI_1252".to_string();
    let scene = compile(&doc, &options);
    assert_eq!(scene.fallbacks.len(), 1);
    assert!((reach(&scene) - 6.0).abs() < 1e-9, "{}", reach(&scene));
}

#[test]
fn percent_codes_take_the_classic_shapes_of_a_shapes_font() {
    let options = with_fonts(&[(
        "old.shx",
        bars(&[(0x3F, 9), (127, 1), (128, 2), (129, 3), (0xB0, 7)]),
    )]);
    for (value, width) in [("%%d", 1.0), ("%%p", 2.0), ("%%c", 3.0), ("%%d%%p%%c", 6.0)] {
        let scene = compile(&text_doc("old.shx", value), &options);
        assert!(
            (reach(&scene) - width).abs() < 1e-9,
            "{value}: {}",
            reach(&scene)
        );
        assert!(scene.fallbacks.is_empty(), "{value}");
    }
}

#[test]
fn a_style_with_a_big_font_draws_its_double_byte_characters() {
    // 中 is D6 D0 in GBK; the big font is 12 high, the font beside it 6.
    let big: std::sync::Arc<[u8]> =
        super::shx::tests::bigfont_bytes(12, (0xD6, 0xD6), &[(0xD6D0, vec![1, 0xC0, 0])]).into();
    let options = with_fonts(&[
        ("txt.shx", bars(&[(0x3F, 2), (0x41, 4)])),
        ("GBCBIG.shx", std::sync::Arc::clone(&big)),
    ]);
    let styled = |value: &str, font: &str, big: &str, page: &str| {
        let mut doc = text_doc(font, value);
        doc.text_styles.get_mut("Standard").unwrap().big_font_file = big.to_string();
        doc.header.code_page = page.to_string();
        compile(&doc, &options)
    };
    let scene = styled("A中A", "txt.shx", "gbcbig.shx", "ANSI_936");
    assert!(scene.fallbacks.is_empty() && scene.missing_fonts.is_empty());
    assert!((reach(&scene) - 14.0).abs() < 1e-9, "{}", reach(&scene));
    // The font is known by its name in a drawing of another page too.
    let scene = styled("中", "txt", "GBCBIG", "ANSI_1252");
    assert!(scene.fallbacks.is_empty());
    assert!((reach(&scene) - 6.0).abs() < 1e-9, "{}", reach(&scene));
    // A character the big font lacks is the question mark, and reported.
    let scene = styled("文", "txt.shx", "gbcbig.shx", "ANSI_936");
    assert_eq!(scene.fallbacks.len(), 1);
    assert!((reach(&scene) - 2.0).abs() < 1e-9, "{}", reach(&scene));
    // A style whose font is the big font, and one whose font is missing.
    let scene = styled("中", "gbcbig.shx", "", "ANSI_936");
    assert!(scene.fallbacks.is_empty() && scene.missing_fonts.is_empty());
    assert!((reach(&scene) - 6.0).abs() < 1e-9, "{}", reach(&scene));
    let scene = styled("中", "gone.shx", "gbcbig.shx", "ANSI_936");
    assert_eq!(scene.missing_fonts, ["gone.shx"]);
    assert!(scene.fallbacks.is_empty());
    // A big font that is not there is missing, and its characters reported.
    let scene = styled("A中", "txt.shx", "hztxt.shx", "ANSI_936");
    assert_eq!(scene.missing_fonts, ["hztxt.shx"]);
    assert_eq!(scene.fallbacks.len(), 1);
}

#[test]
fn font_bytes_are_shared_with_the_scene_not_copied() {
    let bytes: std::sync::Arc<[u8]> = TEST_FONT.into();
    let options = with_fonts(&[("Standard.TTF", std::sync::Arc::clone(&bytes))]);
    let scene = compile(&text_doc("standard.ttf", "A"), &options);
    assert_eq!(scene.fonts.len(), 1);
    assert_eq!(scene.fonts[0].0, scene.glyphs[0].font);
    assert!(std::sync::Arc::ptr_eq(&scene.fonts[0].1, &bytes));
    assert!(scene.glyphs[0].font_path.as_os_str().is_empty());
}

#[test]
fn two_compiles_with_one_library_read_a_font_once_and_share_its_bytes() {
    let dir = empty_dir("acadrust-render-font-library");
    std::fs::write(dir.join("Standard.TTF"), TEST_FONT).unwrap();
    std::fs::write(dir.join("Mini.shp"), MINI_SHP).unwrap();
    let library = super::FontLibrary::new().add_dir(&dir);
    let options = CompileOptions {
        fonts: Some(library.clone()),
        ..CompileOptions::default()
    };
    let (ttf, shp) = (text_doc("standard.ttf", "A"), text_doc("mini", "A"));
    let first = compile(&ttf, &options);
    assert!(drawn_with_mini(&compile(&shp, &options)));
    // The files are gone: the next compiles have them from the library.
    std::fs::remove_file(dir.join("Standard.TTF")).unwrap();
    std::fs::remove_file(dir.join("Mini.shp")).unwrap();
    let second = compile(&ttf, &options);
    assert!(drawn_with_mini(&compile(&shp, &options)));
    for scene in [&first, &second] {
        assert_eq!(scene.glyphs.len(), 1, "{:?}", scene.missing_fonts);
        assert_eq!(scene.glyphs[0].font, "standard.ttf");
        // The path says where the font was; the scene holds its bytes.
        assert_eq!(scene.glyphs[0].font_path, dir.join("Standard.TTF"));
        assert_eq!(&scene.font("standard.ttf").unwrap().0[..], TEST_FONT);
    }
    assert!(std::sync::Arc::ptr_eq(
        &first.fonts[0].1,
        &second.fonts[0].1
    ));
    assert_eq!(library.reads(), 2, "one read a file");
    // A compile's own folders come before the library, and are its own.
    let own = empty_dir("acadrust-render-font-library-own");
    std::fs::write(dir.join("Other.ttf"), TEST_FONT).unwrap();
    std::fs::write(own.join("standard.ttf"), TEST_FONT).unwrap();
    let mut with_own = options;
    with_own.font_dirs.push(own.clone());
    let third = compile(&ttf, &with_own);
    assert_eq!(third.glyphs[0].font_path, own.join("standard.ttf"));
    assert!(!std::sync::Arc::ptr_eq(
        &first.fonts[0].1,
        &third.fonts[0].1
    ));
    assert_eq!(library.reads(), 2);
}

mod layout_sheet;
mod display;

// Stroke text drawn as whole strings: one pen, two bytes paired into a big
// font code, text running down the page; the fonts MTEXT runs name; and
// which face draws a character another lacks.

/// A shapes font 6 high, 2 under the baseline, with these programs. `modes`
/// 2 says the glyphs have a form for text running down the page.
fn programmed(modes: u8, glyphs: &[(u16, &[u8])]) -> std::sync::Arc<[u8]> {
    let mut records = vec![(0, "PROG".to_string(), vec![6, 2, modes, 0])];
    records.extend(
        glyphs
            .iter()
            .map(|(code, program)| (*code, String::new(), program.to_vec())),
    );
    super::shx::write_shapes10(&records).into()
}

/// A drawing whose Standard style names `font` and `big`, with `entity`.
fn styled_doc(font: &str, big: &str, entity: EntityType) -> CadDocument {
    let mut doc = doc();
    let style = doc.text_styles.get_mut("Standard").unwrap();
    style.font_file = font.to_string();
    style.big_font_file = big.to_string();
    doc.add_entity(entity).unwrap();
    doc
}

/// The straight strokes at `y`, each as its two x.
fn rules_at(scene: &super::Scene, y: f64) -> Vec<(f64, f64)> {
    scene
        .strokes
        .iter()
        .filter(|stroke| stroke.points.len() == 2)
        .filter(|stroke| stroke.points.iter().all(|point| (point.y - y).abs() < 1e-9))
        .map(|stroke| (stroke.points[0].x, stroke.points[1].x))
        .collect()
}

#[test]
fn a_string_is_drawn_with_one_pen() {
    // `a` doubles the scale and leaves it so: the `b` after it is 2 long,
    // which a `b` drawn on its own is not.
    let odd = programmed(0, &[(0x61, &[4, 2, 1, 0x10, 0]), (0x62, &[1, 0x10, 0])]);
    let options = with_fonts(&[("odd.shx", odd)]);
    let text = Text::with_value("ab", Vector3::ZERO).with_height(6.0);
    let scene = compile(&styled_doc("odd.shx", "", EntityType::Text(Box::new(text))), &options);
    assert!((reach(&scene) - 4.0).abs() < 1e-9, "{}", reach(&scene));
    let text = Text::with_value("b", Vector3::ZERO).with_height(6.0);
    let scene = compile(&styled_doc("odd.shx", "", EntityType::Text(Box::new(text))), &options);
    assert!((reach(&scene) - 1.0).abs() < 1e-9, "{}", reach(&scene));
    // An MTEXT measures its words the same way: the run after `ab` starts
    // where its pen ended.
    let mtext = mini_mtext(r"ab{\C1;b}");
    let scene = compile(
        &styled_doc("odd.shx", "", EntityType::MText(Box::new(mtext))),
        &options,
    );
    assert!((reach(&scene) - 5.0).abs() < 1e-9, "{}", reach(&scene));
}

#[test]
fn two_bytes_pair_into_one_big_font_shape_across_a_string() {
    // special.shx is addressed by `~` and a letter: `~A` is one shape 9 long.
    let special: std::sync::Arc<[u8]> =
        super::shx::tests::bigfont_bytes(6, (0x7E, 0x7E), &[(0x7E41, vec![1, 0x90, 0])]).into();
    // 中 is D6 D0 in GBK; the big font is 12 high, the font beside it 6.
    let chinese: std::sync::Arc<[u8]> =
        super::shx::tests::bigfont_bytes(12, (0xD6, 0xD6), &[(0xD6D0, vec![1, 0xC0, 0])]).into();
    let options = with_fonts(&[
        ("txt.shx", bars(&[(0x3F, 2), (0x41, 4), (0x7E, 1)])),
        ("special.shx", special),
        ("gbcbig.shx", chinese),
    ]);
    let text =
        |value: &str| EntityType::Text(Box::new(Text::with_value(value, Vector3::ZERO).with_height(6.0)));
    let scene = compile(
        &styled_doc("txt.shx", "special.shx", text("A~A~")),
        &options,
    );
    assert!(scene.fallbacks.is_empty());
    assert!((reach(&scene) - 14.0).abs() < 1e-9, "{}", reach(&scene));
    // The underline stops where the pair ends, not in the middle of it.
    let scene = compile(
        &styled_doc("txt.shx", "special.shx", text("%%uA~A%%u~")),
        &options,
    );
    assert_eq!(rules_at(&scene, -1.2), [(0.0, 13.0)]);
    assert!((reach(&scene) - 14.0).abs() < 1e-9, "{}", reach(&scene));
    // An MTEXT measures the pair as one shape too.
    let mtext = mini_mtext(r"\LA~A\l~");
    let scene = compile(
        &styled_doc("txt.shx", "special.shx", EntityType::MText(Box::new(mtext))),
        &options,
    );
    assert_eq!(
        rules_of(&scene)
            .iter()
            .filter(|rule| rule[0].1 < -6.0)
            .count(),
        1
    );
    assert!(
        rules_of(&scene).contains(&[(0.0, -7.2), (13.0, -7.2)]),
        "{:?}",
        rules_of(&scene)
    );
    assert!((reach(&scene) - 14.0).abs() < 1e-9, "{}", reach(&scene));
    // A character of a double-byte page is its pair in the big font, and one
    // no font has is the question mark: the line runs under all three.
    let mut doc = styled_doc("txt.shx", "gbcbig.shx", text("%%uA中文"));
    doc.header.code_page = "ANSI_936".to_string();
    let scene = compile(&doc, &options);
    assert_eq!(rules_at(&scene, -1.2), [(0.0, 12.0)]);
    assert_eq!(scene.fallbacks.len(), 1);
    let mtext = mini_mtext("A中文");
    let mut doc = styled_doc("txt.shx", "gbcbig.shx", EntityType::MText(Box::new(mtext)));
    doc.header.code_page = "ANSI_936".to_string();
    let scene = compile(&doc, &options);
    assert!((reach(&scene) - 12.0).abs() < 1e-9, "{}", reach(&scene));
    assert_eq!(scene.fallbacks.len(), 1);
}

#[test]
fn bottom_text_stands_on_the_descent_its_font_declares() {
    // The font is 6 high and says 2 under the baseline; none of its shapes
    // goes there.
    let options = with_fonts(&[("txt.shx", bars(&[(0x41, 4)]))]);
    let mut text = Text::with_value("A", Vector3::ZERO).with_height(6.0);
    text.alignment_point = Some(Vector3::ZERO);
    text.vertical_alignment = crate::entities::TextVerticalAlignment::Bottom;
    let scene = compile(&styled_doc("txt.shx", "", EntityType::Text(Box::new(text))), &options);
    assert_eq!(scene.strokes.len(), 1);
    assert!(scene.strokes[0]
        .points
        .iter()
        .all(|point| (point.y - 2.0).abs() < 1e-9));
}

/// A font with vertical forms. Across: a bar of 4 on the baseline. Down:
/// from the top centre to the left of the baseline 6 under it, the same bar,
/// and on to the top centre of the next character 8 under this one.
fn dual_font() -> std::sync::Arc<[u8]> {
    programmed(
        2,
        &[(0x41, &[2, 14, 8, 0xFE, 0xFA, 1, 0x40, 2, 14, 8, 0xFE, 0xFE, 0])],
    )
}

/// The two ends of each stroke, rounded to thousandths.
fn bars_of(scene: &super::Scene) -> Vec<[(f64, f64); 2]> {
    let round = |v: f64| (v * 1000.0).round() / 1000.0 + 0.0;
    scene
        .strokes
        .iter()
        .map(|stroke| {
            let (first, last) = (stroke.points[0], stroke.points[stroke.points.len() - 1]);
            [
                (round(first.x), round(first.y)),
                (round(last.x), round(last.y)),
            ]
        })
        .collect()
}

#[test]
fn text_of_a_vertical_style_runs_down_from_the_top_centre_of_its_first_character() {
    use crate::entities::TextHorizontalAlignment as H;
    let options = with_fonts(&[("dual.shx", dual_font())]);
    let scene = |vertical: bool, edit: &dyn Fn(&mut Text)| {
        let mut text = Text::with_value("AA", Vector3::new(10.0, 20.0, 0.0)).with_height(6.0);
        // AutoCAD gives vertical text a rotation of 270 degrees.
        text.rotation = 1.5 * std::f64::consts::PI;
        edit(&mut text);
        let mut doc = styled_doc("dual.shx", "", EntityType::Text(Box::new(text)));
        doc.text_styles.get_mut("Standard").unwrap().is_vertical = vertical;
        compile(&doc, &options)
    };
    // Upright letters, one under the other, the column through the point.
    let down = scene(true, &|_| {});
    assert_eq!(
        bars_of(&down),
        [[(8.0, 14.0), (12.0, 14.0)], [(8.0, 6.0), (12.0, 6.0)]]
    );
    // The rotation is the direction the text runs in: at 0 it runs to the
    // right, its letters lying on their backs.
    let across = scene(true, &|text| text.rotation = 0.0);
    assert_eq!(
        bars_of(&across),
        [[(16.0, 18.0), (16.0, 22.0)], [(24.0, 18.0), (24.0, 22.0)]]
    );
    // Centre and right justify along the column: 16 long.
    let centred = scene(true, &|text| {
        text.horizontal_alignment = H::Center;
        text.alignment_point = Some(Vector3::new(10.0, 20.0, 0.0));
    });
    assert_eq!(
        bars_of(&centred),
        [[(8.0, 22.0), (12.0, 22.0)], [(8.0, 14.0), (12.0, 14.0)]]
    );
    let ended = scene(true, &|text| {
        text.horizontal_alignment = H::Right;
        text.alignment_point = Some(Vector3::new(10.0, 20.0, 0.0));
    });
    assert_eq!(
        bars_of(&ended),
        [[(8.0, 30.0), (12.0, 30.0)], [(8.0, 22.0), (12.0, 22.0)]]
    );
    // A style that is not vertical draws the same font along its baseline.
    let plain = scene(false, &|text| text.rotation = 0.0);
    assert_eq!(
        bars_of(&plain),
        [[(10.0, 20.0), (14.0, 20.0)], [(14.0, 20.0), (18.0, 20.0)]]
    );
    // A vertical style whose font has no vertical forms runs across too.
    let options = with_fonts(&[("dual.shx", bars(&[(0x41, 4)]))]);
    let mut text = Text::with_value("AA", Vector3::ZERO).with_height(6.0);
    text.rotation = 0.0;
    let mut doc = styled_doc("dual.shx", "", EntityType::Text(Box::new(text)));
    doc.text_styles.get_mut("Standard").unwrap().is_vertical = true;
    assert!((reach(&compile(&doc, &options)) - 8.0).abs() < 1e-9);
}

#[test]
fn an_attribute_of_a_vertical_style_runs_down() {
    let options = with_fonts(&[("dual.shx", dual_font())]);
    let mut attribute = mini_attribute("AA");
    attribute.insertion_point = Vector3::new(10.0, 20.0, 0.0);
    attribute.rotation = 1.5 * std::f64::consts::PI;
    let mut doc = doc();
    let style = doc.text_styles.get_mut("Standard").unwrap();
    style.font_file = "dual.shx".to_string();
    style.is_vertical = true;
    let mut record = BlockRecord::new("TAGGED");
    record.set_handle(doc.allocate_handle());
    doc.block_records.add(record).unwrap();
    let mut insert = Insert::new("TAGGED", Vector3::ZERO);
    insert.attributes = vec![attribute];
    doc.add_entity(EntityType::Insert(Box::new(insert))).unwrap();
    assert_eq!(
        bars_of(&compile(&doc, &options)),
        [[(8.0, 14.0), (12.0, 14.0)], [(8.0, 6.0), (12.0, 6.0)]]
    );
}

#[test]
fn mtext_running_down_stands_its_lines_in_columns_from_left_to_right() {
    use crate::entities::DrawingDirection;
    let options = with_fonts(&[("dual.shx", dual_font())]);
    let scene = |direction: DrawingDirection, vertical_style: bool| {
        let mut mtext = mini_mtext(r"AA\PA");
        mtext.drawing_direction = direction;
        let mut doc = styled_doc("dual.shx", "", EntityType::MText(Box::new(mtext)));
        doc.text_styles.get_mut("Standard").unwrap().is_vertical = vertical_style;
        compile(&doc, &options)
    };
    // Two columns 10 apart (the line pitch of text 6 high), each a cell of
    // the text height wide: the first column's axis is 3 from the left.
    let wanted = [
        [(1.0, -6.0), (5.0, -6.0)],
        [(1.0, -14.0), (5.0, -14.0)],
        [(11.0, -6.0), (15.0, -6.0)],
    ];
    assert_eq!(
        bars_of(&scene(DrawingDirection::TopToBottom, false)),
        wanted
    );
    assert_eq!(bars_of(&scene(DrawingDirection::ByStyle, true)), wanted);
    // Left to right, and by a style that is not vertical: lines.
    for (direction, vertical_style) in [
        (DrawingDirection::LeftToRight, true),
        (DrawingDirection::ByStyle, false),
    ] {
        assert_eq!(
            bars_of(&scene(direction, vertical_style)),
            [
                [(0.0, -6.0), (4.0, -6.0)],
                [(4.0, -6.0), (8.0, -6.0)],
                [(0.0, -16.0), (4.0, -16.0)]
            ],
            "{direction:?} {vertical_style}"
        );
    }
}

#[cfg(feature = "render")]
#[test]
fn an_mtext_run_names_its_family_its_bold_and_its_italic() {
    let options = with_fonts(&[
        ("standard.ttf", TEST_FONT.into()),
        ("one.ttf", Made::family("Arial").file()),
        ("two.ttf", Made::styled("Arial", true, false).file()),
        ("three.ttf", Made::styled("Arial", false, true).file()),
        ("four.ttf", Made::styled("Arial", true, true).file()),
        ("mini.shp", MINI_SHP.as_bytes().into()),
    ]);
    let fonts_of = |value: &str| {
        let scene = compile(
            &styled_doc(
                "standard.ttf",
                "",
                EntityType::MText(Box::new(mini_mtext(value))),
            ),
            &options,
        );
        let fonts: Vec<String> = scene.glyphs.iter().map(|run| run.font.clone()).collect();
        (fonts, scene)
    };
    for (code, file) in [
        (r"\fArial|b0|i0|c238|p34;", "one.ttf"),
        (r"\fArial|b1|i0|c238|p34;", "two.ttf"),
        (r"\fArial CE|b0|i1|c238|p34;", "three.ttf"),
        (r"\farial|b1|i1|c0|p34;", "four.ttf"),
        (r"\FArial|b1;", "two.ttf"),
    ] {
        let (fonts, scene) = fonts_of(&format!("A{{{code}A}}"));
        assert_eq!(fonts, ["standard.ttf", file], "{code}");
        assert!(
            scene.missing_fonts.is_empty(),
            "{code}: {:?}",
            scene.missing_fonts
        );
    }
    // Two runs of one family in two styles are two faces.
    let (fonts, _) = fonts_of(r"{\fArial|b1|i0;A}{\fArial|b0|i1;A}");
    assert_eq!(fonts, ["two.ttf", "three.ttf"]);
    // An SHX font by its file name or by its stem.
    for code in [r"\Fmini.shp;", r"\Fmini|c0;", r"\fMINI;"] {
        let (fonts, scene) = fonts_of(&format!("A{{{code}A}}"));
        assert_eq!(fonts, ["standard.ttf"], "{code}");
        assert_eq!(scene.strokes.len(), 1, "{code}");
        assert_eq!(scene.strokes[0].points.len(), 3, "{code}");
    }
    // A family that is not there keeps the style's font and is reported.
    let (fonts, scene) = fonts_of(r"{\fGaramond|b1|i0|c0|p18;A}");
    assert_eq!(fonts, ["standard.ttf"]);
    assert_eq!(scene.missing_fonts, ["garamond"]);
    // A bold face the family lacks is its regular one: nothing emboldens it.
    let regular_only = with_fonts(&[
        ("standard.ttf", TEST_FONT.into()),
        ("one.ttf", Made::family("Arial").file()),
    ]);
    let scene = compile(
        &styled_doc(
            "standard.ttf",
            "",
            EntityType::MText(Box::new(mini_mtext(r"{\fArial|b1|i0;A}"))),
        ),
        &regular_only,
    );
    assert_eq!(scene.glyphs[0].font, "one.ttf");
}

#[test]
fn an_mtext_without_a_font_code_takes_the_bold_and_italic_of_its_style() {
    const BOLD: i32 = 0x0200_0000;
    const ITALIC: i32 = 0x0100_0000;
    let options = with_fonts(&[
        ("one.ttf", Made::family("Arial").file()),
        ("two.ttf", Made::styled("Arial", true, false).file()),
        ("four.ttf", Made::styled("Arial", true, true).file()),
    ]);
    for (flags, file) in [
        (34, "one.ttf"),
        (34 | BOLD, "two.ttf"),
        (34 | BOLD | ITALIC, "four.ttf"),
    ] {
        let mut doc = styled_doc(
            "arial.ttf",
            "",
            EntityType::MText(Box::new(mini_mtext("A"))),
        );
        let style = doc.text_styles.get_mut("Standard").unwrap();
        style.true_type_font = "Arial".to_string();
        style.true_type_font_flags = flags;
        let scene = compile(&doc, &options);
        assert_eq!(scene.glyphs.len(), 1);
        assert_eq!(scene.glyphs[0].font, file, "{flags:#x}");
    }
}

#[test]
fn a_multiline_attribute_definition_is_laid_out_as_mtext() {
    let multiline = |mut definition: AttributeDefinition| {
        definition.is_multiline = true;
        let mut embedded = mini_mtext(r"A\PA");
        embedded.insertion_point = Vector3::new(0.0, 6.0, 0.0);
        definition.embedded_mtext = Some(Box::new(embedded));
        definition.with_height(6.0)
    };
    // In a reference, a constant definition shows its value: two lines.
    let scene = tagged_insert_scene(
        "acadrust-render-attdef-multiline",
        Some(multiline(AttributeDefinition::constant("AAA", r"A\PA"))),
        Vec::new(),
        |_, _| {},
    );
    assert_eq!(letter_starts(&scene), [(0.0, 0.0), (0.0, -10.0)]);
    // On its own it shows its tag, where the MTEXT stands: under its top
    // left corner, not on the insertion point of the definition.
    let (mut doc, options) = mini_text_doc("acadrust-render-attdef-multiline");
    let mut definition = multiline(AttributeDefinition::new(
        "AA".to_string(),
        String::new(),
        r"A\PA".to_string(),
    ));
    definition.insertion_point = Vector3::new(50.0, 50.0, 0.0);
    doc.add_entity(EntityType::AttributeDefinition(Box::new(definition)))
        .unwrap();
    let scene = compile(&doc, &options);
    assert_eq!(letter_starts(&scene), [(0.0, 0.0), (10.0, 0.0)]);
}

#[cfg(feature = "render")]
#[test]
fn a_character_a_face_lacks_comes_from_the_nearest_face_that_has_it() {
    let han = |family: &'static str, serif_style: u8, bold: bool| Made {
        only: Some('中'),
        serif_style,
        bold,
        ..Made::family(family)
    };
    // In lookup order: the serif face comes first and is the last choice.
    let candidates = [
        ("a-serif.ttf", han("Some Serif", 2, false)),
        ("b-sans.ttf", han("Some Sans", 11, false)),
        ("c-liberation.ttf", han("Liberation Sans", 11, false)),
        ("d-arialbd.ttf", han("Arial", 11, true)),
    ];
    for (count, wanted) in [
        (4, "d-arialbd.ttf"),
        (3, "c-liberation.ttf"),
        (2, "b-sans.ttf"),
        (1, "a-serif.ttf"),
    ] {
        let mut files = vec![("arial.ttf", Made::family("Arial").file())];
        files.extend(
            candidates[..count]
                .iter()
                .map(|(name, made)| (*name, made.file())),
        );
        let scene = compile(
            &family_doc("arial.ttf", "Arial", 34, "A中"),
            &with_fonts(&files),
        );
        let runs: Vec<(&str, &str)> = scene
            .glyphs
            .iter()
            .map(|run| (run.text.as_str(), run.font.as_str()))
            .collect();
        assert_eq!(
            runs,
            [("A", "arial.ttf"), ("中", wanted)],
            "{count} candidates"
        );
    }
}

#[test]
fn hebrew_truetype_text_is_shown_in_visual_order() {
    let mut doc = doc();
    let options = ttf_standard(&mut doc, super::LinetypeMode::Cut);
    for (at, value) in ["אבג", "אב 12.5 גד", "AB", "AB אב CD"]
        .into_iter()
        .enumerate()
    {
        let text =
            Text::with_value(value, Vector3::new(0.0, at as f64 * 10.0, 0.0)).with_height(2.0);
        doc.add_entity(EntityType::Text(Box::new(text))).unwrap();
    }
    let scene = compile(&doc, &options);
    let shown: Vec<&str> = scene.glyphs.iter().map(|run| run.text.as_str()).collect();
    assert_eq!(shown, ["גבא", "דג 12.5 בא", "AB", "AB בא CD"]);
}

#[test]
fn leader_hook_line_runs_one_arrow_toward_the_annotation() {
    let mut doc = doc();
    let style = doc.dim_styles.get_mut("Standard").unwrap();
    style.dimasz = 2.0;
    style.dimscale = 1.0;
    let mut leader = crate::entities::Leader::new();
    leader.add_vertex(Vector3::new(0.0, 0.0, 0.0));
    leader.add_vertex(Vector3::new(10.0, 10.0, 0.0));
    leader.hookline_enabled = true;
    doc.add_entity(EntityType::Leader(Box::new(leader))).unwrap();
    let scene = compile(&doc, &CompileOptions::default());
    let at = |p: Vector3, x: f64, y: f64| (p.x - x).abs() < 1e-6 && (p.y - y).abs() < 1e-6;
    // How far a point is from the nearest stroke.
    let off = |x: f64, y: f64| {
        let mut nearest = f64::MAX;
        for pair in scene.strokes.iter().flat_map(|stroke| stroke.points.windows(2)) {
            let (ax, ay, bx, by) = (pair[0].x, pair[0].y, pair[1].x, pair[1].y);
            let (dx, dy) = (bx - ax, by - ay);
            let length = dx * dx + dy * dy;
            let t = if length > 0.0 {
                (((x - ax) * dx + (y - ay) * dy) / length).clamp(0.0, 1.0)
            } else {
                0.0
            };
            nearest = nearest.min((ax + dx * t - x).hypot(ay + dy * t - y));
        }
        nearest
    };
    // The last vertex is where the hook ends: the leader's last segment
    // runs to one arrow before it, and nothing is drawn past it.
    let hook = scene.strokes.iter().flat_map(|stroke| stroke.points.windows(2)).any(|pair| {
        (at(pair[0], 8.0, 10.0) && at(pair[1], 10.0, 10.0))
            || (at(pair[0], 10.0, 10.0) && at(pair[1], 8.0, 10.0))
    });
    assert!(hook, "no hook from (8, 10) to (10, 10)");
    assert!(off(4.0, 5.0) < 1e-6, "the last segment does not run to the start of the hook");
    assert!(off(9.5, 9.5) > 0.3, "the last segment runs to the last vertex");
    assert!(off(11.0, 10.0) > 0.9, "something is drawn past the last vertex");
}
