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
    let dashes: Vec<_> = scene.strokes.iter().filter(|stroke| !stroke.dot).collect();
    assert_eq!(dashes.len(), 2);
    assert!((dashes[0].points[0].x - 0.0).abs() < 1e-6);
    assert!((dashes[0].points[1].x - 1.0).abs() < 1e-6);
    assert!((dashes[1].points[0].x - 2.0).abs() < 1e-6);
    assert!((dashes[1].points[1].x - 3.0).abs() < 1e-6);
}

#[test]
fn plinegen_continues_the_pattern_across_vertices() {
    let mut doc = doc();
    add_dashed(&mut doc);
    let mut restarted = LwPolyline::new();
    restarted.common.linetype = "DASHED".to_string();
    restarted.vertices = vec![
        LwVertex::new(Vector2::new(0.0, 0.0)),
        LwVertex::new(Vector2::new(2.0, 0.0)),
        LwVertex::new(Vector2::new(4.0, 0.0)),
    ];
    let mut continuous = restarted.clone();
    continuous.plinegen = true;
    doc.add_entity(EntityType::LwPolyline(restarted)).unwrap();
    doc.add_entity(EntityType::LwPolyline(continuous)).unwrap();

    let scene = compile(&doc, &CompileOptions::default());
    let dedicated: Vec<_> = scene
        .strokes
        .iter()
        .filter(|stroke| stroke.path == DrawPath::Dedicated && !stroke.dot)
        .collect();
    // Each 2-unit segment, fitted on its own, contributes one dash. The
    // generated polyline covers length 4 with the same pattern and also
    // contributes two dashes. Four dashes in total, against two per segment
    // when generation is off (two segments, one dash each, plus two more).
    assert_eq!(dedicated.len(), 4);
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
        b"*0,4,TEST\n6,2,0,0\n*65,12,A\n1,8,(4,6),8,(4,-6),2,8,(2,0),0\n".to_vec(),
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
fn a_multiline_attribute_breaks_its_lines_as_its_mtext_does() {
    let mut mtext = MText::with_value("AB\\PC", Vector3::new(3.0, 7.0, 0.0));
    mtext.height = CODE_TEXT_HEIGHT;
    mtext.rotation = 0.5;
    let mut attribute = crate::entities::AttributeEntity::new("TAG".to_string(), "AB\\PC".to_string());
    attribute.height = CODE_TEXT_HEIGHT;
    attribute.is_multiline = true;
    attribute.embedded_mtext = Some(Box::new(mtext.clone()));
    let drawn: Vec<Vec<Vector3>> = attribute_on_green(attribute, Color::ByLayer)
        .strokes
        .iter()
        .map(|stroke| stroke.points.clone())
        .collect();
    let expected = label_strokes(EntityType::MText(Box::new(mtext)));
    assert!(!expected.is_empty(), "the MTEXT draws");
    assert_same_strokes("AB\\PC", &drawn, &expected);
}

#[test]
fn a_multiline_attribute_takes_its_own_look_not_its_mtexts() {
    let mut mtext = MText::with_value("AB\\PC", Vector3::ZERO);
    mtext.height = CODE_TEXT_HEIGHT;
    mtext.common.color = Color::BLUE;
    let mut attribute = crate::entities::AttributeEntity::new("TAG".to_string(), "AB\\PC".to_string());
    attribute.height = CODE_TEXT_HEIGHT;
    attribute.is_multiline = true;
    attribute.common.handle = Handle::new(0xABC);
    attribute.common.color = Color::RED;
    attribute.embedded_mtext = Some(Box::new(mtext));
    let scene = attribute_on_green(attribute, Color::ByLayer);
    assert!(!scene.strokes.is_empty(), "the attribute draws");
    for stroke in &scene.strokes {
        assert_eq!(stroke.style.rgb, [255, 0, 0]);
        assert_eq!(stroke.source.handle, Handle::new(0xABC));
    }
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
    // it, measured with the font's advances as the atlas places the glyphs.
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
    let end: f64 = "AB"
        .chars()
        .map(|ch| font.metrics(ch, 1.0).advance_width as f64 * CODE_TEXT_HEIGHT)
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
    assert_eq!(dashes.len(), 4);
    for dash in dashes {
        let length = dash.points[1].x - dash.points[0].x;
        assert!((length - 1.0).abs() < 1e-5, "paper dash was {length}");
    }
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
                && (stroke.points[1].x - stroke.points[0].x).abs() > 1.5
        })
        .collect();
    assert_eq!(dashes.len(), 2);
    for dash in dashes {
        let length = (dash.points[1].x - dash.points[0].x).abs();
        assert!(
            (length - 2.0).abs() < 1e-5,
            "model dash was {length} paper units"
        );
    }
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
    assert_eq!(pattern.len(), cut.len(), "pattern {pattern:?}\ncut {cut:?}");
    for (index, (left, right)) in pattern.iter().zip(cut).enumerate() {
        assert!(
            (left.0 - right.0).abs() < 1e-9 && (left.1 - right.1).abs() < 1e-9,
            "run {index}: pattern {left:?}, cut {right:?}"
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
        assert_eq!(pattern.phase, 0.0);
        // 40 / 0.75 rounds to 53 repeats.
        assert!((pattern.stretch - 40.0 / (53.0 * 0.75)).abs() < 1e-12);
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

#[test]
fn pattern_runs_reproduce_fit_runs() {
    let cases: [(f64, &[f64]); 5] = [
        (41.3, &[0.5, -0.25, 0.0, -0.25]),
        (10.0, &[0.0, -1.0]),
        (10.0, &[-1.0, 0.0]),
        (7.7, &[1.0]),
        (3.0, &[2.0, -0.5, 0.0, -0.5, 1.0, -1.0]),
    ];
    for (length, elements) in cases {
        let period: f64 = elements.iter().map(|element| element.abs()).sum();
        let repeats = super::dash::pattern_repeats(length, period).unwrap();
        let stretch = length / (repeats * period);
        let spans = |runs: Vec<super::Run>| -> Vec<(f64, f64)> {
            runs.into_iter()
                .map(|run| match run {
                    super::Run::Dash { start, end } => (start, end),
                    super::Run::Dot { at } => (at, at),
                })
                .collect()
        };
        assert_same_spans(
            &spans(super::pattern_runs(length, elements, stretch, 0.0)),
            &spans(super::dash::fit_runs(length, elements)),
        );
    }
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
    poly.vertices = [(0.0, 0.0), (10.3, 0.0), (10.3, 6.1), (0.0, 6.1)]
        .into_iter()
        .map(|(x, y)| LwVertex::new(Vector2::new(x, y)))
        .collect();
    poly.common.linetype = "DASHDOT".to_string();
    let handle = doc.add_entity(EntityType::LwPolyline(poly)).unwrap();

    let scene = compile(&doc, &pattern_mode());
    assert_eq!(scene.strokes.len(), 1);
    let stroke = &scene.strokes[0];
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
    assert_eq!(dashes, 3, "the dashes are still cut");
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

/// End points of the runs of every patterned stroke of `handle`, against the
/// end points of its `Cut` strokes, in either order (a clip may turn a piece
/// of curve around), to `tolerance`.
fn assert_same_end_points(
    pattern: &super::Scene,
    cut: &super::Scene,
    handle: Handle,
    tolerance: f64,
) {
    let mut expected = Vec::new();
    for stroke in pattern
        .strokes
        .iter()
        .filter(|stroke| stroke.source.handle == handle)
    {
        for (start, end) in pattern_spans(pattern, stroke) {
            expected.push((stroke_point(stroke, start), stroke_point(stroke, end)));
        }
    }
    let actual: Vec<(Vector3, Vector3)> = cut
        .strokes
        .iter()
        .filter(|stroke| stroke.source.handle == handle)
        .map(|stroke| (stroke.points[0], *stroke.points.last().unwrap()))
        .collect();
    assert!(!expected.is_empty());
    assert_eq!(
        expected.len(),
        actual.len(),
        "pattern {expected:?}\ncut {actual:?}"
    );
    let near = |a: Vector3, b: Vector3| (a - b).length() < tolerance;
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
        assert_eq!(strokes.len(), 1);
        assert!(!strokes[0].curves.is_empty(), "analytic curves kept");
        assert!(cut
            .strokes
            .iter()
            .any(|stroke| stroke.source.handle == handle && stroke.dot));
        assert_same_end_points(&scene, &cut, handle, 1e-9);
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
        assert!(size_of::<EntityRef>() <= 16, "EntityRef is {} bytes", size_of::<EntityRef>());
        assert!(size_of::<Stroke>() <= 56, "Stroke is {} bytes", size_of::<Stroke>());
    }
    #[cfg(target_pointer_width = "64")]
    {
        assert!(size_of::<EntityRef>() <= 24, "EntityRef is {} bytes", size_of::<EntityRef>());
        assert!(size_of::<Stroke>() <= 96, "Stroke is {} bytes", size_of::<Stroke>());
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
    assert!(std::sync::Arc::ptr_eq(&source.insert_path, &copy.insert_path));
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
        assert_eq!(dashes.len(), 2, "scale {scale}: {} dashes", dashes.len());
        for dash in dashes {
            assert!((dash - scale).abs() < 1e-6 * scale, "scale {scale}: dash {dash}");
        }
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
    assert_eq!(dashes.len(), 2, "{} dashes", dashes.len());
    for dash in dashes {
        assert!((dash - 1000.0).abs() < 1e-3, "dash {dash}");
    }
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
        let spans = pattern_spans(&scene, strokes[0]);
        assert_eq!(spans.len(), 2, "scale {scale}: {spans:?}");
        for (start, end) in spans {
            assert!(((end - start) - scale).abs() < 1e-6 * scale, "{start}..{end}");
        }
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
        assert_eq!(dashes.len(), 3, "scale {scale}: {} dashes", dashes.len());
        let height = scene
            .strokes
            .iter()
            .filter(|stroke| stroke.source.handle == line)
            .flat_map(|stroke| &stroke.points)
            .map(|point| point.y)
            .fold(0.0_f64, f64::max);
        assert!(height > 0.0, "scale {scale}: no mark drawn");
        measured.push((dashes[0], height));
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
    let big = lengths(&|s| s.source.handle == inner && s.source.insert_path.first() != Some(&sibling));
    let small = lengths(&|s| s.source.handle == inner && s.source.insert_path.first() == Some(&sibling));
    let model = lengths(&|s| s.source.handle == after);
    assert_eq!(big.len(), 2, "{big:?}");
    assert!(big.iter().all(|dash| (dash - 1000.0).abs() < 1e-6), "{big:?}");
    for dashes in [&small, &model] {
        assert_eq!(dashes.len(), 2, "{dashes:?}");
        assert!(dashes.iter().all(|dash| (dash - 1.0).abs() < 1e-9), "{dashes:?}");
    }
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
    let span = ys.iter().cloned().fold(f64::MIN, f64::max) - ys.iter().cloned().fold(f64::MAX, f64::min);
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
    assert_eq!(dashes.len(), 6 * 2, "{} dashes", dashes.len());
    assert!(dashes.iter().all(|dash| (dash - 1000.0).abs() < 1e-6), "{dashes:?}");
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
        assert!(low > 0.0, "scale {scale}: the mark is not lifted off the line ({low})");
        measured.push((low, high));
    }
    let ((low_1, high_1), (low_k, high_k)) = (measured[0], measured[1]);
    assert!((low_k / low_1 - 1000.0).abs() < 1e-3, "bottom grew {}x", low_k / low_1);
    assert!((high_k / high_1 - 1000.0).abs() < 1e-3, "top grew {}x", high_k / high_1);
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
        let expected = (40.0 / (2.0 * paper_dash)) as usize;
        assert_eq!(dashes.len(), expected, "PSLTSCALE {psltscale}: {} dashes", dashes.len());
        assert!(
            dashes.iter().all(|dash| (dash - paper_dash).abs() < 1e-6),
            "PSLTSCALE {psltscale}: {dashes:?}"
        );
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
        include_bytes!("../../tests/data/acadrust-test.ttf").to_vec(),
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
    add_linetype(doc, "FLAGGED", elements().into_iter().map(empty_shape).collect());
    let mut plain = Line::from_coords(0.0, 0.0, 0.0, 20.0, 0.0, 0.0);
    plain.common.linetype = "PLAIN".to_string();
    let plain = doc.add_entity(EntityType::Line(plain)).unwrap();
    let mut flagged = Line::from_coords(0.0, 0.0, 0.0, 20.0, 0.0, 0.0);
    flagged.common.linetype = "FLAGGED".to_string();
    let flagged = doc.add_entity(EntityType::Line(flagged)).unwrap();
    (plain, flagged)
}

fn strokes_of(scene: &super::Scene, handle: Handle) -> Vec<(Vec<Vector3>, bool, Option<super::StrokePattern>)> {
    scene
        .strokes
        .iter()
        .filter(|stroke| stroke.source.handle == handle)
        .map(|stroke| (stroke.points.clone(), stroke.dot, stroke.pattern.as_deref().copied()))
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
        b"*0,4,TEST\n6,2,0,0\n*65,12,A\n1,8,(4,6),8,(4,-6),2,8,(2,0),0\n".to_vec(),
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
    assert!(max.y - min.y > 5.0, "{:.2} tall: not wrapped", max.y - min.y);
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
    let options = CompileOptions { max_hatch_pattern_lines: Some(1_000), ..Default::default() };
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
    hatch.paths.push(ring(&[(0.0, 0.0), (40.0, 0.0), (40.0, 20.0), (20.0, 20.0), (20.0, 40.0), (0.0, 40.0)], 1));
    hatch.paths.push(ring(&[(4.0, 4.0), (10.0, 4.0), (10.0, 10.0), (4.0, 10.0)], 0));
    hatch.paths.push(ring(&[(60.0, 0.0), (80.0, 0.0), (80.0, 20.0), (60.0, 20.0)], 1));
    // Label boxes outside the area, one bridging the islands' gap.
    hatch.paths.push(ring(&[(42.0, 5.0), (58.0, 5.0), (58.0, 9.0), (42.0, 9.0)], 8));
    hatch.paths.push(ring(&[(25.0, 25.0), (35.0, 25.0), (35.0, 30.0), (25.0, 30.0)], 8));
    doc.add_entity(EntityType::Hatch(Box::new(hatch))).unwrap();
    let options = CompileOptions { max_hatch_pattern_lines: Some(16), ..Default::default() };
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
    hatch.paths.push(ring(&[(0.0, 0.0), (40.0, 0.0), (40.0, 20.0), (20.0, 20.0), (20.0, 40.0), (0.0, 40.0)], 1));
    // Starts inside the L, crosses the concavity and leaves through its far side.
    hatch.paths.push(ring(&[(10.0, 18.0), (38.0, 18.0), (38.0, 24.0), (10.0, 24.0)], 8));
    doc.add_entity(EntityType::Hatch(Box::new(hatch))).unwrap();
    let options = CompileOptions { max_hatch_pattern_lines: Some(16), ..Default::default() };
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
    assert!((area - 1200.0).abs() < 1e-6, "the fill covers {area}, the L 1200");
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
    let l = [(0.0, 0.0), (40.0, 0.0), (40.0, 20.0), (20.0, 20.0), (20.0, 40.0), (0.0, 40.0)];
    let island = [(2.0, 12.0), (18.0, 12.0), (18.0, 18.0), (2.0, 18.0)];
    // Each box lies wholly inside the L; the first overlaps the island, the
    // third the second (kept, being listed first).
    let boxes = [
        [(4.0, 15.0), (16.0, 15.0), (16.0, 26.0), (4.0, 26.0)],
        [(30.0, 2.0), (38.0, 2.0), (38.0, 10.0), (30.0, 10.0)],
        [(24.0, 4.0), (34.0, 4.0), (34.0, 8.0), (24.0, 8.0)],
    ];
    for style in [crate::entities::HatchStyleType::Outer, crate::entities::HatchStyleType::Normal] {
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
        let options = CompileOptions { max_hatch_pattern_lines: Some(16), ..Default::default() };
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
            assert!(!painted(x, y), "{style:?}: the concavity at ({x}, {y}) is painted");
        }
        assert!(painted(2.0, 30.0), "{style:?}: the L's band is painted");
        assert!(!painted(10.0, 13.0), "{style:?}: the island is painted");
        // The box listed first keeps its label clear; the ones that overlap
        // a hole do not.
        assert!(!painted(34.0, 9.0), "{style:?}: the kept text box is painted");
        assert!(painted(26.0, 6.0), "{style:?}: the dropped text box is not painted");
        assert!(painted(10.0, 22.0), "{style:?}: the box over the island is not painted");
        let area: f64 = triangles
            .as_chunks::<3>().0.iter()
            .map(|t| ((t[1].x - t[0].x) * (t[2].y - t[0].y) - (t[2].x - t[0].x) * (t[1].y - t[0].y)).abs() / 2.0)
            .sum();
        // The L (1200) less the island (96) and the kept box (64).
        assert!((area - 1040.0).abs() < 1e-6, "{style:?}: the fill covers {area}");
    }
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
