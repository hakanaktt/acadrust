//! A justified TEXT stands on the baseline the drawing saved for it (the
//! insertion point); measuring descenders again would move it.
#![cfg(feature = "render")]

use acadrust::entities::{EntityType, Text, TextHorizontalAlignment, TextVerticalAlignment};
use acadrust::render::{compile, CompileOptions};
use acadrust::types::Vector3;
use acadrust::CadDocument;

/// The lowest ink of "EEE", 10 high, justified at the origin.
fn baseline(
    horizontal: TextHorizontalAlignment,
    vertical: TextVerticalAlignment,
    insertion: Vector3,
) -> f64 {
    let mut text = Text::with_value("EEE", insertion).with_height(10.0);
    text.alignment_point = Some(Vector3::ZERO);
    text.horizontal_alignment = horizontal;
    text.vertical_alignment = vertical;
    let mut doc = CadDocument::new();
    doc.add_entity(EntityType::Text(Box::new(text))).unwrap();
    compile(&doc, &CompileOptions::default())
        .strokes
        .iter()
        .flat_map(|s| s.points.clone())
        .map(|p| p.y)
        .fold(f64::MAX, f64::min)
}

#[test]
fn middle_and_bottom_text_use_the_saved_baseline() {
    use TextHorizontalAlignment::{Center, Middle};
    use TextVerticalAlignment::{Baseline, Bottom};
    let y = baseline(Middle, Baseline, Vector3::new(-12.0, -6.5, 0.0));
    assert!((y + 6.5).abs() < 1e-6, "middle: {y}");
    let y = baseline(Center, Bottom, Vector3::new(-12.0, 2.9, 0.0));
    assert!((y - 2.9).abs() < 1e-6, "bottom: {y}");
}

/// Writers that leave the insertion point on the alignment point, or far off,
/// have saved nothing to go by.
#[test]
fn an_unusable_insertion_point_is_ignored() {
    use TextHorizontalAlignment::Center;
    use TextVerticalAlignment::Middle;
    let measured = baseline(Center, Middle, Vector3::ZERO);
    assert!((measured + 5.0).abs() < 1e-6, "{measured}");
    let far = baseline(Center, Middle, Vector3::new(500.0, 500.0, 0.0));
    assert!((far - measured).abs() < 1e-6, "{far}");
}
