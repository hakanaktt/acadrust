//! A shaded visual style turns linetypes off. `CompileOptions::force_linetypes`
//! keeps the dashes of the 2D geometry while the solids stay shaded.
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

fn shaded(force: bool) -> CompileOptions {
    CompileOptions {
        visual_style: VisualStyleRequest::Standard(StandardVisualStyle::ShadedWithEdges),
        force_linetypes: force,
        ..Default::default()
    }
}

#[test]
fn a_shaded_style_draws_a_dashed_line_continuous() {
    assert_eq!(compile(&dashed_line(), &shaded(false)).strokes.len(), 1);
}

#[test]
fn force_linetypes_keeps_the_dashes_under_a_shaded_style() {
    let scene = compile(&dashed_line(), &shaded(true));
    assert!(scene.strokes.len() > 1, "{} stroke(s)", scene.strokes.len());
    let wireframe = compile(&dashed_line(), &CompileOptions::default());
    assert_eq!(scene.strokes.len(), wireframe.strokes.len(), "same dashes as the 2D wireframe");
}
