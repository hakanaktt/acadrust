//! `CompileOptions::linetypes` overrides the linetypes of the resolved visual
//! style. A shaded style turns them off: `Some(true)` keeps the dashes of the
//! 2D geometry while the solids stay shaded, `Some(false)` draws every curve
//! continuous. `Scene::dash_vertices` counts the vertices the dashes cost.
#![cfg(feature = "render")]

use acadrust::entities::{EntityType, Line};
use acadrust::render::{compile, CompileOptions, StandardVisualStyle, VisualStyleRequest};
use acadrust::tables::LineType;
use acadrust::CadDocument;

fn dashed_line() -> CadDocument {
    let mut doc = CadDocument::new();
    doc.line_types.add(LineType::dashed()).unwrap();
    let mut line = Line::from_coords(0.0, 0.0, 0.0, 40.0, 0.0, 0.0);
    line.common.linetype = "DASHED".to_string();
    doc.add_entity(EntityType::Line(line)).unwrap();
    doc
}

fn shaded(linetypes: Option<bool>) -> CompileOptions {
    CompileOptions {
        visual_style: VisualStyleRequest::Standard(StandardVisualStyle::ShadedWithEdges),
        linetypes,
        ..Default::default()
    }
}

#[test]
fn a_shaded_style_draws_a_dashed_line_continuous() {
    let scene = compile(&dashed_line(), &shaded(None));
    assert_eq!(scene.strokes.len(), 1);
    assert_eq!(scene.dash_vertices, 0);
}

#[test]
fn linetypes_on_keeps_the_dashes_under_a_shaded_style() {
    let scene = compile(&dashed_line(), &shaded(Some(true)));
    assert!(scene.strokes.len() > 1, "{} stroke(s)", scene.strokes.len());
    let wireframe = compile(&dashed_line(), &CompileOptions::default());
    assert_eq!(scene.strokes.len(), wireframe.strokes.len(), "same dashes as the 2D wireframe");
}

#[test]
fn linetypes_off_draws_continuous_under_a_wireframe_style() {
    let options = CompileOptions { linetypes: Some(false), ..Default::default() };
    let scene = compile(&dashed_line(), &options);
    assert_eq!(scene.strokes.len(), 1);
    assert_eq!(scene.dash_vertices, 0);
}

#[test]
fn dash_vertices_counts_the_vertices_of_the_dashes() {
    let mut doc = dashed_line();
    doc.add_entity(EntityType::Line(Line::from_coords(0.0, 5.0, 0.0, 40.0, 5.0, 0.0))).unwrap();
    let scene = compile(&doc, &CompileOptions::default());
    let total: usize = scene.strokes.iter().map(|s| s.points.len()).sum();
    // The continuous line adds its two vertices; everything else is dashes.
    assert!(scene.dash_vertices > 2);
    assert_eq!(scene.dash_vertices, total - 2);
}
