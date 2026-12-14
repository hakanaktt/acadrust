//! A true colour set inside a note (`\c`, packed blue-green-red) is drawn.
#![cfg(feature = "render")]

use acadrust::entities::{EntityType, MText};
use acadrust::render::{compile, CompileOptions};
use acadrust::types::{Color, Vector3};
use acadrust::CadDocument;

fn colours(value: &str) -> Vec<[u8; 3]> {
    let mut mtext = MText::with_value(value, Vector3::ZERO).with_height(10.0);
    mtext.common.color = Color::Index(3);
    let mut doc = CadDocument::new();
    doc.add_entity(EntityType::MText(Box::new(mtext))).unwrap();
    let scene = compile(&doc, &CompileOptions::default());
    scene.strokes.iter().map(|s| s.style.rgb).collect()
}

#[test]
fn a_true_colour_code_is_drawn() {
    let red = colours("\\c255;EEE");
    assert!(!red.is_empty() && red.iter().all(|c| *c == [255, 0, 0]), "{red:?}");
    // A later ACI code takes over, and the other way round.
    assert!(colours("\\c255;\\C5;EEE").iter().all(|c| *c == [0, 0, 255]));
    assert!(colours("\\C5;\\c255;EEE").iter().all(|c| *c == [255, 0, 0]));
}
