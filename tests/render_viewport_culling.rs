//! A layout viewport draws model space and clips it to its window. Drawing
//! every model entity for every viewport made a sheet with dozens of detail
//! viewports over a large model cost (viewports x model) and took minutes.
//! Top-level model entities whose extents fall outside a viewport's window
//! are now not drawn for it; what a viewport shows is unchanged.
#![cfg(feature = "render")]

use std::time::{Duration, Instant};

use acadrust::entities::{
    Arc, AttributeEntity, EntityType, Face3D, Insert, InvisibleEdgeFlags, Line, Viewport,
    ViewportRenderMode,
};
use acadrust::render::{compile, CompileOptions, DisplaySpace};
use acadrust::tables::{
    BlockRecord, LineType, LineTypeComplexContent, LineTypeComplexData, LineTypeElement, TableEntry,
};
use acadrust::types::{Handle, Vector3};
use acadrust::CadDocument;

/// A plan viewport of `width` x `height` paper units at `center`, showing
/// model space around `view_center` at a scale of 2 paper units per unit.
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

fn layout() -> CompileOptions {
    CompileOptions {
        space: DisplaySpace::Layout("Layout1".to_string()),
        ..CompileOptions::default()
    }
}

fn line(doc: &mut CadDocument, x0: f64, y0: f64, x1: f64, y1: f64) -> Handle {
    doc.add_entity(EntityType::Line(Line::from_coords(
        x0, y0, 0.0, x1, y1, 0.0,
    )))
    .unwrap()
}

#[test]
fn viewport_still_shows_what_reaches_its_window() {
    let mut doc = CadDocument::new();
    let inside = line(&mut doc, 0.0, 0.0, 4.0, 0.0);
    let outside = line(&mut doc, 1_000.0, 0.0, 1_004.0, 0.0);
    // Far endpoints, but it crosses the window: drawn and clipped.
    let crossing = line(&mut doc, -1_000.0, 1.0, 1_000.0, 1.0);
    // Culling starts with the second model viewport of a sheet: the first
    // one looks at an empty area elsewhere on the sheet.
    let empty = window(
        Vector3::new(200.0, 200.0, 0.0),
        30.0,
        20.0,
        Vector3::new(5_000.0, 5_000.0, 0.0),
    );
    doc.add_entity_to_layout(EntityType::Viewport(Box::new(empty)), "Layout1")
        .unwrap();
    // Window: model x in [-5.5, 9.5], y in [-5, 5].
    let viewport = window(Vector3::ZERO, 30.0, 20.0, Vector3::new(2.0, 0.0, 0.0));
    doc.add_entity_to_layout(EntityType::Viewport(Box::new(viewport)), "Layout1")
        .unwrap();
    let scene = compile(&doc, &layout());
    let from = |h: Handle| {
        scene
            .strokes
            .iter()
            .filter(|s| s.source.handle == h)
            .count()
    };
    assert_eq!(from(inside), 1);
    assert_eq!(from(outside), 0);
    assert_eq!(from(crossing), 1);
    let crossed = scene
        .strokes
        .iter()
        .find(|s| s.source.handle == crossing)
        .unwrap();
    let xs: Vec<f64> = crossed.points.iter().map(|p| p.x).collect();
    assert!(
        (xs[0] + 15.0).abs() < 1e-6 && (xs[1] - 15.0).abs() < 1e-6,
        "{xs:?}"
    );
}

/// 20 000 short lines over 2000 x 1000 model units, one per 10 x 10 cell,
/// either loose in model space or in one block inserted once (a bound
/// reference), and 100 viewports that each show one cell.
fn detail_sheet(in_one_insert: bool) -> CadDocument {
    let mut doc = CadDocument::new();
    let owner = in_one_insert.then(|| {
        let mut record = BlockRecord::new("REFERENCE");
        let handle = doc.allocate_handle();
        record.set_handle(handle);
        doc.block_records.add(record).unwrap();
        handle
    });
    for i in 0..200 {
        for j in 0..100 {
            let (x, y) = (i as f64 * 10.0 + 2.0, j as f64 * 10.0 + 5.0);
            let mut line = Line::from_coords(x, y, 0.0, x + 6.0, y, 0.0);
            if let Some(owner) = owner {
                line.common.owner_handle = owner;
            }
            doc.add_entity(EntityType::Line(line)).unwrap();
        }
    }
    if in_one_insert {
        doc.add_entity(EntityType::Insert(Box::new(Insert::new("REFERENCE", Vector3::ZERO))))
            .unwrap();
    }
    for k in 0..100 {
        let cell = Vector3::new(
            (k % 10) as f64 * 130.0 + 5.0,
            (k / 10) as f64 * 70.0 + 5.0,
            0.0,
        );
        let paper = Vector3::new((k % 10) as f64 * 25.0, (k / 10) as f64 * 25.0, 0.0);
        let viewport = window(paper, 20.0, 20.0, cell);
        doc.add_entity_to_layout(EntityType::Viewport(Box::new(viewport)), "Layout1")
            .unwrap();
    }
    doc
}

fn assert_one_line_per_viewport_quickly(doc: &CadDocument) {
    let start = Instant::now();
    let scene = compile(doc, &layout());
    let elapsed = start.elapsed();
    // Each window (10 x 10 model units around a cell centre) shows exactly
    // its cell's line, clipped; the 100 viewport borders have 5 points.
    let model: Vec<_> = scene
        .strokes
        .iter()
        .filter(|s| s.points.len() == 2)
        .collect();
    assert_eq!(model.len(), 100, "one line per viewport");
    // Culled, this is one model walk plus 100 small ones; drawing and
    // clipping 20 000 lines per viewport took about 10 s in a debug build.
    assert!(elapsed < Duration::from_secs(4), "compile took {elapsed:?}");
}

#[test]
fn many_detail_viewports_do_not_redraw_the_whole_model_each() {
    assert_one_line_per_viewport_quickly(&detail_sheet(false));
}

#[test]
fn many_detail_viewports_skip_inside_one_big_insert_too() {
    assert_one_line_per_viewport_quickly(&detail_sheet(true));
}

/// The block of `detail_sheet(true)` on a layer frozen in every viewport, so
/// the viewports draw nothing and record one "frozen in this viewport" entry
/// per entity they visit: the visits show whether culling ran.
fn frozen_reference_sheet() -> CadDocument {
    let mut doc = detail_sheet(true);
    let mut layer = acadrust::tables::Layer::new("HIDDEN");
    let frozen = doc.allocate_handle();
    layer.set_handle(frozen);
    doc.layers.add(layer).unwrap();
    let block: Vec<Handle> = doc
        .block_records
        .get("REFERENCE")
        .unwrap()
        .entity_handles
        .clone();
    for handle in block {
        if let Some(entity) = doc.get_entity_mut(handle) {
            entity.common_mut().layer = "HIDDEN".to_string();
        }
    }
    // Ten detail viewports are enough here, and keep the unculled case light.
    let mut kept = 0;
    let mut paper = doc
        .block_records
        .get("*Paper_Space")
        .unwrap()
        .entity_handles
        .clone();
    paper.retain(|handle| match doc.get_entity(*handle) {
        Some(EntityType::Viewport(viewport)) if viewport.id != 1 => {
            kept += 1;
            kept <= 10
        }
        _ => true,
    });
    for handle in &paper {
        if let Some(EntityType::Viewport(viewport)) = doc.get_entity_mut(*handle) {
            viewport.frozen_layers.push(frozen);
        }
    }
    doc.block_records
        .get_mut("*Paper_Space")
        .unwrap()
        .entity_handles = paper;
    doc
}

fn frozen_visits(doc: &CadDocument, max_vertices: Option<usize>) -> (usize, usize) {
    let options = CompileOptions {
        max_vertices,
        ..layout()
    };
    let scene = compile(doc, &options);
    let visits = scene
        .skipped
        .iter()
        .filter(|s| s.reason.contains("frozen in this viewport"))
        .count();
    let over = scene
        .skipped
        .iter()
        .filter(|s| s.reason == acadrust::render::VERTEX_BUDGET_EXCEEDED)
        .count();
    (visits, over)
}

#[test]
fn measuring_for_culling_stays_under_the_vertex_budget() {
    let doc = frozen_reference_sheet();
    // Room to measure the 20 000-line block (40 000 vertices): the first
    // viewport visits every line, the 9 culled ones about one each.
    let (culled, over) = frozen_visits(&doc, Some(100_000));
    assert_eq!(over, 0);
    assert!(culled < 20_000 + 100, "{culled}");
    // A budget the block does not fit in: measuring stops at the budget and
    // gives culling up, so every viewport visits every line. The viewports
    // themselves draw nothing, so the budget is never reported as spent.
    let (unculled, over) = frozen_visits(&doc, Some(10_000));
    assert_eq!(over, 0);
    assert_eq!(unculled, 10 * 20_000);
}

// Culling must be conservative: an entity is skipped only when nothing it
// would draw in that viewport can reach the window. Each case below draws
// something inside the window that the measured extents used to miss.

/// Sheet with a first viewport over an empty model area (culling starts with
/// the second model viewport), then `viewports` in order.
fn sheet(doc: &mut CadDocument, viewports: Vec<Viewport>) {
    let empty = window(
        Vector3::new(-500.0, -500.0, 0.0),
        30.0,
        20.0,
        Vector3::new(-50_000.0, -50_000.0, 0.0),
    );
    for viewport in std::iter::once(empty).chain(viewports) {
        doc.add_entity_to_layout(EntityType::Viewport(Box::new(viewport)), "Layout1")
            .unwrap();
    }
}

fn block(doc: &mut CadDocument, name: &str) -> Handle {
    let mut record = BlockRecord::new(name);
    let handle = doc.allocate_handle();
    record.set_handle(handle);
    doc.block_records.add(record).unwrap();
    handle
}

fn strokes_from(scene: &acadrust::render::Scene, handle: Handle) -> usize {
    scene
        .strokes
        .iter()
        .filter(|s| s.source.handle == handle)
        .count()
}

#[test]
fn attribute_of_a_nested_insert_shows_when_its_block_is_outside() {
    let mut doc = CadDocument::new();
    doc.header.quick_text_mode = true;
    // Block geometry far from the window...
    let inner = block(&mut doc, "INNER");
    let mut far = Line::from_coords(1_000.0, 0.0, 0.0, 1_004.0, 0.0, 0.0);
    far.common.owner_handle = inner;
    doc.add_entity(EntityType::Line(far)).unwrap();
    // ...inserted with an attribute that sits inside it, the insert itself
    // inside the block of the one top-level insert.
    let outer = block(&mut doc, "OUTER");
    let mut attribute = AttributeEntity::simple("TAG", "A1");
    attribute.common.handle = doc.allocate_handle();
    attribute.insertion_point = Vector3::new(2.0, 0.0, 0.0);
    attribute.height = 1.0;
    let tag = attribute.common.handle;
    let mut nested = Insert::new("INNER", Vector3::ZERO);
    nested.common.owner_handle = outer;
    nested.attributes.push(attribute);
    doc.add_entity(EntityType::Insert(Box::new(nested))).unwrap();
    doc.add_entity(EntityType::Insert(Box::new(Insert::new("OUTER", Vector3::ZERO))))
        .unwrap();
    // Window: model x in [-5.5, 9.5], y in [-5, 5].
    sheet(
        &mut doc,
        vec![window(
            Vector3::ZERO,
            30.0,
            20.0,
            Vector3::new(2.0, 0.0, 0.0),
        )],
    );
    let scene = compile(&doc, &layout());
    assert!(strokes_from(&scene, tag) > 0, "the attribute was culled");
}

#[test]
fn shaded_viewport_shows_a_face_measured_in_wireframe() {
    let mut doc = CadDocument::new();
    // A square face with only its bottom edge visible: in wireframe it is that
    // edge, shaded it is the whole square.
    let face = Face3D::new(
        Vector3::new(0.0, 0.0, 0.0),
        Vector3::new(4.0, 0.0, 0.0),
        Vector3::new(4.0, 4.0, 0.0),
        Vector3::new(0.0, 4.0, 0.0),
    )
    .with_invisible_edges(InvisibleEdgeFlags::from_bits(2 | 4 | 8));
    let face = doc.add_entity(EntityType::Face3D(Box::new(face))).unwrap();
    // The second viewport, in wireframe, measures; the third, shaded, looks
    // at the inside of the face only: model x in [1, 3], y in [2.5, 3.5].
    let mut wire = window(
        Vector3::new(500.0, 500.0, 0.0),
        30.0,
        20.0,
        Vector3::new(50_000.0, 50_000.0, 0.0),
    );
    wire.render_mode = ViewportRenderMode::Wireframe2D;
    let mut shaded = window(Vector3::ZERO, 4.0, 2.0, Vector3::new(2.0, 3.0, 0.0));
    shaded.render_mode = ViewportRenderMode::FlatShaded;
    sheet(&mut doc, vec![wire, shaded]);
    let scene = compile(&doc, &layout());
    let fills = scene
        .fills
        .iter()
        .filter(|f| f.source.handle == face)
        .count();
    assert!(fills > 0, "the shaded face was culled");
}

/// A line along y = `y` from x = -20 to 20, with a linetype that draws a
/// text 3 units above the line every 8 units along it.
fn tagged_line(doc: &mut CadDocument, y: f64) -> Handle {
    if doc.line_types.get("TAGGED").is_none() {
        let mut linetype = LineType::new("TAGGED");
        let mut gap = LineTypeElement::space(4.0);
        gap.complex = Some(LineTypeComplexData {
            content: LineTypeComplexContent::Text {
                text: "G".to_string(),
            },
            scale: 1.0,
            offset: [0.0, 3.0],
            ..LineTypeComplexData::default()
        });
        linetype.elements = vec![LineTypeElement::dash(4.0), gap];
        linetype.pattern_length = 8.0;
        doc.line_types.add(linetype).unwrap();
    }
    let mut tagged = Line::from_coords(-20.0, y, 0.0, 20.0, y, 0.0);
    tagged.common.linetype = "TAGGED".to_string();
    doc.add_entity(EntityType::Line(tagged)).unwrap()
}

#[test]
fn text_of_a_complex_linetype_shows_when_its_line_is_outside() {
    let mut doc = CadDocument::new();
    doc.header.quick_text_mode = true;
    // The line runs just below the window (y = -6), its text inside (y = -3).
    let tagged = tagged_line(&mut doc, -6.0);
    sheet(
        &mut doc,
        vec![window(
            Vector3::ZERO,
            30.0,
            20.0,
            Vector3::new(2.0, 0.0, 0.0),
        )],
    );
    let scene = compile(&doc, &layout());
    assert!(
        strokes_from(&scene, tagged) > 0,
        "the linetype text was culled"
    );
}

#[test]
fn complex_linetype_far_from_the_window_is_still_culled() {
    let mut doc = CadDocument::new();
    doc.header.quick_text_mode = true;
    // Text 3 units above a line 100 units below the window: neither shows.
    let tagged = tagged_line(&mut doc, -100.0);
    // On a layer frozen in every viewport: each viewport that visits the line
    // records it as frozen, so the records count the visits.
    let mut layer = acadrust::tables::Layer::new("PIPES");
    let frozen = doc.allocate_handle();
    layer.set_handle(frozen);
    doc.layers.add(layer).unwrap();
    doc.get_entity_mut(tagged).unwrap().common_mut().layer = "PIPES".to_string();
    sheet(
        &mut doc,
        vec![window(
            Vector3::ZERO,
            30.0,
            20.0,
            Vector3::new(2.0, 0.0, 0.0),
        )],
    );
    let paper = doc
        .block_records
        .get("*Paper_Space")
        .unwrap()
        .entity_handles
        .clone();
    for handle in paper {
        if let Some(EntityType::Viewport(viewport)) = doc.get_entity_mut(handle) {
            viewport.frozen_layers.push(frozen);
        }
    }
    let scene = compile(&doc, &layout());
    let visits = scene
        .skipped
        .iter()
        .filter(|s| s.source.handle == tagged && s.reason.contains("frozen in this viewport"))
        .count();
    // The first viewport draws model space whole; the second culls the line.
    assert_eq!(visits, 1);
}

#[test]
fn arc_extremum_between_samples_shows() {
    for in_insert in [false, true] {
        let mut doc = CadDocument::new();
        // A large arc whose top (x = 0, y = 1000) falls between two samples.
        let mut arc =
            Arc::from_center_radius_angles(Vector3::ZERO, 1_000.0, 0.0, 97f64.to_radians());
        if in_insert {
            arc.common.owner_handle = block(&mut doc, "ARC");
        }
        let arc = doc.add_entity(EntityType::Arc(arc)).unwrap();
        if in_insert {
            doc.add_entity(EntityType::Insert(Box::new(Insert::new("ARC", Vector3::ZERO))))
                .unwrap();
        }
        let model = compile(&doc, &CompileOptions::default());
        let sampled_top = model
            .strokes
            .iter()
            .filter(|s| s.source.handle == arc || s.source.insert_path.contains(&arc))
            .flat_map(|s| &s.points)
            .map(|p| p.y)
            .fold(f64::NEG_INFINITY, f64::max);
        assert!(
            sampled_top < 1_000.0 - 1e-3,
            "a sample hits the top: {sampled_top}"
        );
        // Window between the highest sample and the top of the arc.
        let low = (sampled_top + 1_000.0) * 0.5;
        let high = 1_001.0;
        sheet(
            &mut doc,
            vec![window(
                Vector3::ZERO,
                4.0,
                2.0 * (high - low),
                Vector3::new(0.0, (low + high) * 0.5, 0.0),
            )],
        );
        let scene = compile(&doc, &layout());
        assert!(
            strokes_from(&scene, arc) > 0,
            "the top of the arc was culled (in insert: {in_insert})"
        );
    }
}

#[test]
fn fitted_dashes_under_psltscale_still_show_in_a_zoomed_viewport() {
    // A line from x = 0 to 4 with a [1, -1] pattern. With PSLTSCALE the
    // pattern is sized on paper, so at a viewport scale of 2 the dashes are
    // fitted differently than in model units: they cannot be measured once
    // with no viewport transform. On paper the line is 8 long and shows half
    // a dash, three dashes and half a dash: the second one covers model x in
    // [0.75, 1.25]. Sized in the model the pattern has a gap from 0.5 to
    // 1.5. The window covers model x in [0.85, 1.35].
    let dashed = |culled: bool| {
        let mut doc = CadDocument::new();
        doc.header.paper_space_linetype_scaling = true;
        let mut linetype = LineType::new("HALF");
        linetype.elements = vec![LineTypeElement::dash(1.0), LineTypeElement::space(1.0)];
        linetype.pattern_length = 2.0;
        doc.line_types.add(linetype).unwrap();
        let mut line = Line::from_coords(0.0, 0.0, 0.0, 4.0, 0.0, 0.0);
        line.common.linetype = "HALF".to_string();
        let line = doc.add_entity(EntityType::Line(line)).unwrap();
        let zoomed = window(
            Vector3::new(100.0, 100.0, 0.0),
            1.0,
            1.0,
            Vector3::new(1.1, 0.0, 0.0),
        );
        if culled {
            // Second model viewport: culling applies.
            sheet(&mut doc, vec![zoomed]);
        } else {
            // First model viewport: drawn whole, then clipped.
            doc.add_entity_to_layout(EntityType::Viewport(Box::new(zoomed)), "Layout1")
                .unwrap();
        }
        let scene = compile(&doc, &layout());
        strokes_from(&scene, line)
    };
    let drawn = dashed(false);
    assert!(drawn > 0, "the window shows part of a dash");
    assert_eq!(dashed(true), drawn, "culling changed what the window shows");
}
