//! A multileader's text is drawn in the text style the multileader names.
#![cfg(feature = "render")]

use acadrust::entities::{EntityType, MultiLeader};
use acadrust::render::{compile, CompileOptions, Scene};
use acadrust::tables::TextStyle;
use acadrust::types::Vector3;
use acadrust::CadDocument;

const FONT: &[u8] = include_bytes!("data/acadrust-test.ttf");

fn scene(on_context: bool) -> Scene {
    let mut doc = CadDocument::new();
    doc.text_styles.get_mut("Standard").unwrap().font_file = "standard.ttf".to_string();
    let mut notes = TextStyle::new("NOTES");
    notes.font_file = "notes.ttf".to_string();
    notes.handle = doc.allocate_handle();
    let handle = notes.handle;
    doc.text_styles.add(notes).unwrap();

    let mut leader = MultiLeader::with_text("AB", Vector3::new(5.0, 3.0, 0.0), vec![Vector3::ZERO, Vector3::new(4.0, 3.0, 0.0)]);
    leader.context.text_height = 10.0;
    if on_context {
        leader.context.text_style_handle = Some(handle);
    } else {
        leader.text_style_handle = Some(handle);
    }
    doc.add_entity(EntityType::MultiLeader(Box::new(leader))).unwrap();

    // The same test font under both names: only the name tells us which style was used.
    let options = CompileOptions {
        font_files: vec![("standard.ttf".to_string(), FONT.to_vec()), ("notes.ttf".to_string(), FONT.to_vec())],
        ..CompileOptions::default()
    };
    compile(&doc, &options)
}

fn fonts(scene: &Scene) -> Vec<String> {
    scene.glyphs.iter().map(|run| run.font.clone()).collect()
}

#[test]
fn the_style_named_by_the_context_is_used() {
    let scene = scene(true);
    assert_eq!(fonts(&scene), ["notes.ttf"], "{:?}", scene.skipped);
}

#[test]
fn the_style_named_by_the_multileader_is_used_when_the_context_names_none() {
    let scene = scene(false);
    assert_eq!(fonts(&scene), ["notes.ttf"], "{:?}", scene.skipped);
}
