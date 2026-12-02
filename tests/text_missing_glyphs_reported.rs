//! Characters the shape font cannot draw (CJK under the stroke font that
//! stands in for a missing SHX big font) are reported as a fallback (#871).
#![cfg(feature = "render")]

use acadrust::render::{compile, CompileOptions};
use acadrust::DxfReader;
use std::io::Cursor;

fn scene_for(text: &str) -> acadrust::render::Scene {
    let dxf = format!("0\nSECTION\n2\nTABLES\n0\nTABLE\n2\nSTYLE\n70\n1\n0\nSTYLE\n2\nNOTES\n70\n0\n40\n0\n41\n1\n50\n0\n71\n0\n42\n2.5\n3\ngbenor.shx\n4\ngbcbig.shx\n0\nENDTAB\n0\nENDSEC\n0\nSECTION\n2\nENTITIES\n0\nTEXT\n8\n0\n7\nNOTES\n10\n0\n20\n0\n30\n0\n40\n2.5\n1\n{text}\n0\nENDSEC\n0\nEOF\n");
    let doc = DxfReader::from_reader(Cursor::new(dxf.into_bytes()))
        .unwrap()
        .read()
        .unwrap();
    compile(&doc, &CompileOptions::default())
}

#[test]
fn cjk_under_the_stroke_font_is_reported() {
    let scene = scene_for("AB 中文");
    assert_eq!(scene.fallbacks.len(), 1);
    assert_eq!(scene.fallbacks[0].kind, "Text");
}

#[test]
fn drawable_text_is_not_reported() {
    assert!(scene_for("AB 12").fallbacks.is_empty());
}
