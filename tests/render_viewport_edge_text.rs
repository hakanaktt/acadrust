//! Text that a layout viewport shows only part of is still drawn, wherever
//! its anchor is: the run keeps the window to be clipped with.
#![cfg(feature = "render")]

use acadrust::entities::{EntityType, Text, TextHorizontalAlignment, Viewport};
use acadrust::render::{compile, CompileOptions, DisplaySpace};
use acadrust::types::Vector3;
use acadrust::CadDocument;

const FONT: &[u8] = include_bytes!("data/acadrust-test.ttf");

/// A plan viewport of 30 x 20 paper units showing model space around
/// `view_center` at 2 paper units per unit: x -5.5..9.5, y -5..5 around
/// (2, 0).
fn window(center: Vector3, view_center: Vector3) -> Viewport {
    let mut viewport = Viewport::new();
    viewport.id = 2;
    viewport.center = center;
    viewport.width = 30.0;
    viewport.height = 20.0;
    viewport.view_height = 10.0;
    viewport.view_target = Vector3::ZERO;
    viewport.view_center = view_center;
    viewport.view_direction = Vector3::new(0.0, 0.0, 1.0);
    viewport
}

/// The number of glyph runs the sheet draws for `text` in model space, seen
/// through a window at x -5.5..9.5 that is the sheet's only viewport, or its
/// second.
fn runs_shown(text: Text, second: bool) -> usize {
    let mut doc = CadDocument::new();
    doc.text_styles.get_mut("Standard").unwrap().font_file = "arial.ttf".to_string();
    doc.add_entity(EntityType::Text(Box::new(text))).unwrap();
    if second {
        let empty = window(
            Vector3::new(200.0, 200.0, 0.0),
            Vector3::new(5_000.0, 5_000.0, 0.0),
        );
        doc.add_entity_to_layout(EntityType::Viewport(Box::new(empty)), "Layout1")
            .unwrap();
    }
    let viewport = window(Vector3::ZERO, Vector3::new(2.0, 0.0, 0.0));
    doc.add_entity_to_layout(EntityType::Viewport(Box::new(viewport)), "Layout1")
        .unwrap();
    let options = CompileOptions {
        space: DisplaySpace::Layout("Layout1".to_string()),
        font_files: vec![("arial.ttf".to_string(), FONT.to_vec())],
        ..CompileOptions::default()
    };
    compile(&doc, &options).glyphs.len()
}

/// Left aligned text that starts left of the window and ends right of it.
fn across() -> Text {
    Text::with_value("AB".repeat(30), Vector3::new(-30.0, 0.0, 0.0)).with_height(2.0)
}

/// Right aligned text whose anchor is right of the window: it runs back in.
fn from_the_right() -> Text {
    let end = Vector3::new(14.0, 0.0, 0.0);
    let mut text = Text::with_value("AB".repeat(6), end).with_height(2.0);
    text.alignment_point = Some(end);
    text.horizontal_alignment = TextHorizontalAlignment::Right;
    text
}

#[test]
fn text_crossing_the_window_with_both_ends_outside_is_drawn() {
    assert_eq!(runs_shown(across(), false), 1);
}

#[test]
fn right_aligned_text_anchored_outside_the_window_is_drawn() {
    assert_eq!(runs_shown(from_the_right(), false), 1);
}

#[test]
fn a_second_viewport_draws_the_right_aligned_text_too() {
    assert_eq!(runs_shown(from_the_right(), true), 1);
}

/// Left aligned text that starts beyond the window's right edge runs away
/// from it.
#[test]
fn left_aligned_text_right_of_the_window_is_not_drawn() {
    let start = Vector3::new(10.0, 0.0, 0.0);
    let text = Text::with_value("AB".repeat(6), start).with_height(2.0);
    assert_eq!(runs_shown(text, false), 0);
}

#[test]
fn right_aligned_text_left_of_the_window_is_not_drawn() {
    let end = Vector3::new(-6.0, 0.0, 0.0);
    let mut text = Text::with_value("AB".repeat(6), end).with_height(2.0);
    text.alignment_point = Some(end);
    text.horizontal_alignment = TextHorizontalAlignment::Right;
    assert_eq!(runs_shown(text, false), 0);
}

#[test]
fn centred_text_well_clear_of_the_window_is_not_drawn() {
    let middle = Vector3::new(25.0, 0.0, 0.0);
    let mut text = Text::with_value("AB".repeat(6), middle).with_height(2.0);
    text.alignment_point = Some(middle);
    text.horizontal_alignment = TextHorizontalAlignment::Center;
    assert_eq!(runs_shown(text, false), 0);
}
