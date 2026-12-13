//! The mask behind an MTEXT: when there is one, and how far it reaches.
#![cfg(feature = "render")]

use acadrust::entities::{EntityType, MText};
use acadrust::render::{compile, CompileOptions};
use acadrust::types::Vector3;
use acadrust::CadDocument;

/// The height of each mask drawn behind one line of text, 10 high.
fn masks(flags: i32, scale: f64) -> Vec<f64> {
    let mut mtext = MText::with_value("EEE", Vector3::ZERO).with_height(10.0);
    mtext.background_fill_flags = flags;
    mtext.background_scale = scale;
    let mut doc = CadDocument::new();
    doc.add_entity(EntityType::MText(Box::new(mtext))).unwrap();
    compile(&doc, &CompileOptions::default())
        .fills
        .iter()
        .map(|fill| {
            let ys = fill.triangles.iter().map(|p| p.y);
            ys.clone().fold(f64::MIN, f64::max) - ys.fold(f64::MAX, f64::min)
        })
        .collect()
}

/// Flag 2 says which colour a mask takes, not that there is one.
#[test]
fn the_window_colour_flag_alone_draws_no_mask() {
    assert_eq!(masks(2, 1.5).len(), 0);
    assert_eq!(masks(3, 1.5).len(), 1);
    assert_eq!(masks(1, 1.5).len(), 1);
}

/// The border is (scale - 1) text heights all round.
#[test]
fn the_mask_stands_the_whole_border_off_the_text() {
    let high = masks(3, 1.5)[0];
    assert!((high - 20.0).abs() < 1e-6, "mask is {high} high");
}

/// A text frame stands off by the same border, mask or no mask.
#[test]
fn a_frame_without_a_mask_keeps_the_border() {
    let mut mtext = MText::with_value("EEE", Vector3::ZERO).with_height(10.0);
    mtext.background_fill_flags = 16 | 2;
    mtext.background_scale = 1.5;
    let mut doc = CadDocument::new();
    doc.add_entity(EntityType::MText(Box::new(mtext))).unwrap();
    let scene = compile(&doc, &CompileOptions::default());
    assert!(scene.fills.is_empty());
    let ys = scene.strokes.iter().flat_map(|s| &s.points).map(|p| p.y);
    let high = ys.clone().fold(f64::MIN, f64::max) - ys.fold(f64::MAX, f64::min);
    assert!((high - 20.0).abs() < 1e-6, "frame is {high} high");
}
