//! The picture of an MTEXT (and of any entity drawn through its exploded
//! parts) belongs to that entity: its strokes and glyph runs carry the
//! entity's handle, so a viewer can select it and tell one text from
//! another. An MTEXT with no visible character draws nothing, rather than a
//! box around its insertion point.
#![cfg(feature = "render")]

use acadrust::entities::{EntityType, MText};
use acadrust::render::{compile, CompileOptions};
use acadrust::types::{Handle, Vector3};
use acadrust::CadDocument;

fn mtext(doc: &mut CadDocument, value: &str, x: f64) -> Handle {
    let mut text = MText::new();
    text.value = value.to_string();
    text.height = 2.5;
    text.insertion_point = Vector3::new(x, 0.0, 0.0);
    doc.add_entity(EntityType::MText(Box::new(text))).unwrap()
}

fn sources(scene: &acadrust::render::Scene) -> Vec<Handle> {
    scene
        .strokes
        .iter()
        .map(|stroke| stroke.source.handle)
        .chain(scene.glyphs.iter().map(|run| run.source.handle))
        .collect()
}

#[test]
fn plain_mtext_strokes_carry_the_mtext_handle() {
    let mut doc = CadDocument::new();
    let first = mtext(&mut doc, "FIRST", 0.0);
    let second = mtext(&mut doc, "SECOND", 100.0);
    let scene = compile(&doc, &CompileOptions::default());
    let handles = sources(&scene);
    assert!(!handles.is_empty(), "the texts are drawn");
    assert!(handles.iter().all(|h| *h == first || *h == second), "{handles:?}");
    assert!(handles.contains(&first) && handles.contains(&second));
}

#[test]
fn formatted_mtext_strokes_carry_the_mtext_handle() {
    let mut doc = CadDocument::new();
    let handle = mtext(&mut doc, r"\A1;{\pql;\fArial|b0|i0|c0|p34;two\Plines}", 0.0);
    let scene = compile(&doc, &CompileOptions::default());
    let handles = sources(&scene);
    assert!(!handles.is_empty(), "the text is drawn");
    assert!(handles.iter().all(|h| *h == handle), "{handles:?}");
}

#[test]
fn an_mtext_without_visible_text_draws_nothing() {
    let mut doc = CadDocument::new();
    let empty = mtext(&mut doc, "", 0.0);
    let codes_only = mtext(&mut doc, r"\A1;{\pql;\fArial|b0|i0|c0|p34;}", 50.0);
    let scene = compile(&doc, &CompileOptions::default());
    assert!(scene.strokes.is_empty() && scene.glyphs.is_empty(), "{:?}", scene.strokes.len());
    assert!(scene.fallbacks.is_empty(), "no extents box: {:?}", scene.fallbacks);
    let skipped: Vec<Handle> = scene.skipped.iter().map(|entry| entry.source.handle).collect();
    assert!(skipped.contains(&empty) && skipped.contains(&codes_only), "{:?}", scene.skipped);
}
