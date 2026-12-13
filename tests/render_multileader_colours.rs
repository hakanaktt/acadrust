//! A multileader's lines and arrowheads take the leader's line colour, and its
//! text the text colour, not the entity's.
#![cfg(feature = "render")]

use acadrust::entities::{EntityType, MultiLeader};
use acadrust::render::{compile, CompileOptions, Scene};
use acadrust::types::{Color, Vector3};
use acadrust::CadDocument;

const RED: [u8; 3] = [255, 0, 0];
const BLUE: [u8; 3] = [0, 0, 255];

fn scene(change: impl FnOnce(&mut MultiLeader)) -> Scene {
    let mut leader = MultiLeader::with_text(
        "NOTE",
        Vector3::new(20.0, 10.0, 0.0),
        vec![Vector3::new(0.0, 0.0, 0.0), Vector3::new(15.0, 10.0, 0.0)],
    );
    leader.common.color = Color::Index(1);
    leader.line_color = Color::Index(5);
    leader.context.text_color = Color::Index(3);
    change(&mut leader);
    let mut doc = CadDocument::new();
    doc.add_entity(EntityType::MultiLeader(Box::new(leader))).unwrap();
    compile(&doc, &CompileOptions::default())
}

#[test]
fn leader_lines_and_arrow_take_the_line_colour() {
    let scene = scene(|_| {});
    assert!(!scene.strokes.is_empty());
    // The text is in the stroke font, so it is strokes too: green.
    let green = [0, 255, 0];
    assert!(scene.strokes.iter().all(|s| s.style.rgb != RED), "a stroke kept the entity colour");
    assert!(scene.strokes.iter().any(|s| s.style.rgb == BLUE), "no leader line");
    assert!(scene.strokes.iter().any(|s| s.style.rgb == green), "the text lost its colour");
    assert!(scene.fills.iter().all(|f| f.style.rgb == BLUE), "the arrow kept the entity colour");
}

#[test]
fn a_line_colour_by_block_is_the_entity_colour() {
    let scene = scene(|leader| leader.line_color = Color::ByBlock);
    assert!(scene.strokes.iter().any(|s| s.style.rgb == RED));
    assert!(scene.strokes.iter().all(|s| s.style.rgb != BLUE));
}
