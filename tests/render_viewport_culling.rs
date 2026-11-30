//! A layout viewport draws model space and clips it to its window. Drawing
//! every model entity for every viewport made a sheet with dozens of detail
//! viewports over a large model cost (viewports x model) and took minutes.
//! Top-level model entities whose extents fall outside a viewport's window
//! are now not drawn for it; what a viewport shows is unchanged.
#![cfg(feature = "render")]

use std::time::{Duration, Instant};

use acadrust::entities::{EntityType, Insert, Line, Viewport};
use acadrust::render::{compile, CompileOptions, DisplaySpace};
use acadrust::tables::{BlockRecord, TableEntry};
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
        doc.add_entity(EntityType::Insert(Insert::new("REFERENCE", Vector3::ZERO)))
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
