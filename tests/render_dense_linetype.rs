//! A linetype whose period is tiny against the curve length (a small
//! `LTSCALE` in a millimetre drawing, a long site boundary, a construction
//! line) must not emit one stroke per dash: one line used to produce millions
//! of strokes and a few thousand such entities exhausted memory. Past a bound
//! the curve is drawn continuous; an ordinary dashed line keeps its dashes.
//!
//! The dense cases stay small enough (a few hundred thousand dashes at most)
//! to run without the bound, where they fail on the stroke count.
#![cfg(feature = "render")]

use acadrust::entities::{Circle, EntityType, Line, XLine};
use acadrust::render::{compile, CompileOptions};
use acadrust::tables::{LineType, LineTypeElement};
use acadrust::types::Vector3;
use acadrust::CadDocument;

/// Dash 1, gap 1 (period 2) at `LTSCALE` = `ltscale`.
fn dashed_doc(ltscale: f64) -> CadDocument {
    let mut doc = CadDocument::new();
    let mut linetype = LineType::new("DASHED");
    linetype.elements = vec![LineTypeElement::dash(1.0), LineTypeElement::space(1.0)];
    linetype.pattern_length = 2.0;
    doc.line_types.add(linetype).unwrap();
    doc.header.linetype_scale = ltscale;
    doc
}

fn add_line(doc: &mut CadDocument, length: f64) {
    let mut line = Line::from_coords(0.0, 0.0, 0.0, length, 0.0, 0.0);
    line.common.linetype = "DASHED".to_string();
    doc.add_entity(EntityType::Line(line)).unwrap();
}

#[test]
fn ordinary_dashed_line_keeps_its_dashes() {
    let mut doc = dashed_doc(1.0);
    add_line(&mut doc, 2_000.0);
    let scene = compile(&doc, &CompileOptions::default());
    // 1000 repeats cover the line: half a dash at each end, 999 between.
    assert_eq!(scene.strokes.len(), 1_001);
}

#[test]
fn long_outline_with_a_fine_pattern_keeps_its_dashes() {
    // A 110 m slab outline in millimetres with a 6 mm pattern is about
    // 18 000 repeats: still a pattern a reader zooms into, not noise.
    let mut doc = dashed_doc(1.0);
    add_line(&mut doc, 40_000.0);
    let scene = compile(&doc, &CompileOptions::default());
    assert_eq!(scene.strokes.len(), 20_001);
}

#[test]
fn dense_linetype_on_a_long_line_is_drawn_continuous() {
    // Period 0.01 over 1000 units: 100 000 repeats.
    let mut doc = dashed_doc(0.005);
    add_line(&mut doc, 1_000.0);
    let scene = compile(&doc, &CompileOptions::default());
    assert_eq!(
        scene.strokes.len(),
        1,
        "one continuous stroke, not one per dash"
    );
    let points = &scene.strokes[0].points;
    assert!((points[0].x - 0.0).abs() < 1e-9);
    assert!((points.last().unwrap().x - 1_000.0).abs() < 1e-9);
}

#[test]
fn dense_linetype_on_a_circle_is_drawn_continuous() {
    // Circumference about 6283, period 0.02: over 300 000 repeats.
    let mut doc = dashed_doc(0.01);
    let mut circle = Circle::new();
    circle.center = Vector3::ZERO;
    circle.radius = 1_000.0;
    circle.common.linetype = "DASHED".to_string();
    doc.add_entity(EntityType::Circle(circle)).unwrap();
    let scene = compile(&doc, &CompileOptions::default());
    assert_eq!(
        scene.strokes.len(),
        1,
        "one continuous stroke, not one per dash"
    );
}

#[test]
fn dashed_construction_line_is_drawn_continuous() {
    // An XLINE reaches a million times the drawing extents both ways: about
    // 2.8e6 units here, so even a period of 20 gives 140 000 repeats. Any
    // ordinary scale on a real drawing gives millions.
    let mut doc = dashed_doc(10.0);
    doc.header.model_space_extents_min = Vector3::ZERO;
    doc.header.model_space_extents_max = Vector3::new(1.0, 1.0, 0.0);
    let mut xline = XLine::new(Vector3::ZERO, Vector3::new(1.0, 1.0, 0.0));
    xline.common.linetype = "DASHED".to_string();
    doc.add_entity(EntityType::XLine(xline)).unwrap();
    let scene = compile(&doc, &CompileOptions::default());
    assert_eq!(
        scene.strokes.len(),
        1,
        "one continuous stroke, not one per dash"
    );
}
