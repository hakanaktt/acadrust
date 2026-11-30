//! `CompileOptions::max_vertices` must hold where one entity used to carry
//! the compile far past it, and must not refuse a sheet for geometry its
//! viewports clip away.
#![cfg(feature = "render")]

use acadrust::entities::{
    BoundaryEdge, BoundaryPath, EntityType, Hatch, HatchPattern, HatchPatternLine, Line, LineEdge,
    Viewport,
};
use acadrust::render::{compile, CompileOptions, DisplaySpace, Scene, VERTEX_BUDGET_EXCEEDED};
use acadrust::types::{Vector2, Vector3};
use acadrust::CadDocument;

fn vertices(scene: &Scene) -> usize {
    scene.strokes.iter().map(|s| s.points.len()).sum::<usize>()
        + scene.fills.iter().map(|f| f.triangles.len()).sum::<usize>()
}

fn over_budget(scene: &Scene) -> usize {
    scene
        .skipped
        .iter()
        .filter(|s| s.reason == VERTEX_BUDGET_EXCEEDED)
        .count()
}

/// A square hatch of side `side` with horizontal pattern lines `spacing` apart.
fn square_hatch(side: f64, spacing: f64) -> Hatch {
    let mut path = BoundaryPath::new();
    let corners = [(0.0, 0.0), (side, 0.0), (side, side), (0.0, side)];
    for i in 0..4 {
        let (a, b) = (corners[i], corners[(i + 1) % 4]);
        path.add_edge(BoundaryEdge::Line(LineEdge {
            start: Vector2::new(a.0, a.1),
            end: Vector2::new(b.0, b.1),
        }));
    }
    let mut pattern = HatchPattern::new("LINES");
    pattern.lines.push(HatchPatternLine {
        angle: 0.0,
        base_point: Vector2::ZERO,
        offset: Vector2::new(0.0, spacing),
        dash_lengths: Vec::new(),
    });
    let mut hatch = Hatch::with_pattern(pattern);
    hatch.paths.push(path);
    hatch
}

#[test]
fn budget_holds_inside_one_patterned_hatch() {
    // 20 000 pattern lines (40 000 vertices) in one entity, budget 1 000.
    let mut doc = CadDocument::new();
    doc.add_entity(EntityType::Hatch(Box::new(square_hatch(100.0, 0.005))))
        .unwrap();
    let options = CompileOptions {
        max_vertices: Some(1_000),
        ..CompileOptions::default()
    };
    let scene = compile(&doc, &options);
    // Re-checked every 1 024 lines while the hatch is emitted.
    assert!(
        vertices(&scene) <= 1_000 + 2 * 1_024,
        "{}",
        vertices(&scene)
    );
    assert_eq!(over_budget(&scene), 1);
}

#[test]
fn too_dense_hatch_draws_its_boundary_and_reports_a_fallback() {
    // Spacing 5e-4 over 1000 units: two million scan lines, past the bound.
    let mut doc = CadDocument::new();
    doc.add_entity(EntityType::Hatch(Box::new(square_hatch(1_000.0, 5e-4))))
        .unwrap();
    let scene = compile(&doc, &CompileOptions::default());
    assert_eq!(scene.fallbacks.len(), 1);
    assert_eq!(scene.fallbacks[0].kind, "Hatch");
    // The boundary: one closed ring of 4 sides.
    assert_eq!(scene.strokes.len(), 1);
    assert_eq!(scene.strokes[0].points.len(), 5);
}

#[test]
fn viewport_pictures_are_charged_after_clipping() {
    // 2 000 short lines (4 000 vertices) along the model, seen through 10
    // small viewports: each draws them all and keeps a few. Counted unclipped
    // and summed over the sheet that is 40 000, past a budget of 10 000 that
    // the clipped sheet stays far below.
    let mut doc = CadDocument::new();
    for i in 0..2_000 {
        let x = i as f64;
        doc.add_entity(EntityType::Line(Line::from_coords(
            x,
            0.0,
            0.0,
            x + 0.5,
            1.0,
            0.0,
        )))
        .unwrap();
    }
    for k in 0..10 {
        let mut viewport = Viewport::new();
        viewport.id = 2;
        viewport.center = Vector3::new(k as f64 * 30.0, 0.0, 0.0);
        viewport.width = 20.0;
        viewport.height = 20.0;
        viewport.view_height = 10.0;
        viewport.view_center = Vector3::new(k as f64 * 150.0 + 5.0, 0.5, 0.0);
        viewport.view_direction = Vector3::UNIT_Z;
        doc.add_entity_to_layout(EntityType::Viewport(Box::new(viewport)), "Layout1")
            .unwrap();
    }
    let options = CompileOptions {
        space: DisplaySpace::Layout("Layout1".to_string()),
        max_vertices: Some(10_000),
        ..CompileOptions::default()
    };
    let scene = compile(&doc, &options);
    assert_eq!(
        over_budget(&scene),
        0,
        "the clipped sheet holds {} vertices",
        vertices(&scene)
    );
    assert!(vertices(&scene) < 1_000, "{}", vertices(&scene));
}
