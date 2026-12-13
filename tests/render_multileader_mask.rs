//! A multileader's text mask is drawn, in the colour it names.
#![cfg(feature = "render")]

use acadrust::entities::{EntityType, MultiLeader};
use acadrust::render::{compile, CompileOptions, Scene};
use acadrust::types::{Color, Vector3};
use acadrust::CadDocument;

/// The two flags as read: 291 (window colour) and 292 (has a fill).
fn scene(window_colour: bool, filled: bool) -> Scene {
    let mut leader = MultiLeader::with_text(
        "NOTE",
        Vector3::new(20.0, 10.0, 0.0),
        vec![Vector3::new(0.0, 0.0, 0.0), Vector3::new(15.0, 10.0, 0.0)],
    );
    leader.context.background_fill_enabled = window_colour;
    leader.context.background_mask_fill_on = filled;
    leader.context.background_fill_color = Color::Index(3);
    leader.context.background_scale_factor = 1.3;
    let mut document = CadDocument::new();
    document
        .add_entity(EntityType::MultiLeader(Box::new(leader)))
        .unwrap();
    compile(&document, &CompileOptions::default())
}

#[test]
fn a_mask_with_its_own_colour_is_that_colour() {
    let scene = scene(false, true);
    assert!(
        scene.fills.iter().any(|f| f.style.rgb == [0, 255, 0]),
        "no green box behind the text"
    );
}

#[test]
fn a_window_colour_mask_is_a_background_fill() {
    let scene = scene(true, true);
    assert!(
        scene.fills.iter().any(|f| f.background),
        "no mask behind the text"
    );
}

#[test]
fn no_flag_no_mask() {
    let scene = scene(false, false);
    assert!(scene
        .fills
        .iter()
        .all(|f| !f.background && f.style.rgb != [0, 255, 0]));
}
