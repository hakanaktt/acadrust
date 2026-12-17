//! How far an MTEXT mask reaches sideways: the border either side of the ink
//! of the letters, or of the text's frame when it has a width.
#![cfg(feature = "render")]

use acadrust::entities::{AttachmentPoint, EntityType, MText};
use acadrust::render::{compile, CompileOptions};
use acadrust::types::Vector3;
use acadrust::CadDocument;

/// Left and right of the mask, and of the ink drawn on it. Text 10 high, border 5.
fn spans(value: &str, attachment: AttachmentPoint, width: f64) -> ([f64; 2], [f64; 2]) {
    let mut mtext = MText::with_value(value, Vector3::ZERO).with_height(10.0);
    mtext.attachment_point = attachment;
    mtext.rectangle_width = width;
    mtext.background_fill_flags = 1;
    mtext.background_scale = 1.5;
    let mut doc = CadDocument::new();
    doc.add_entity(EntityType::MText(Box::new(mtext))).unwrap();
    let scene = compile(&doc, &CompileOptions::default());
    let span = |xs: Vec<f64>| {
        [
            xs.iter().copied().fold(f64::MAX, f64::min),
            xs.iter().copied().fold(f64::MIN, f64::max),
        ]
    };
    let mask = scene
        .fills
        .iter()
        .flat_map(|fill| fill.triangles.iter().map(|p| p.x))
        .collect();
    let ink = scene
        .strokes
        .iter()
        .flat_map(|stroke| stroke.points.iter().map(|p| p.x))
        .collect();
    (span(mask), span(ink))
}

fn around_the_ink(value: &str, attachment: AttachmentPoint) {
    let (mask, ink) = spans(value, attachment, 0.0);
    assert!(
        (mask[0] - (ink[0] - 5.0)).abs() < 0.05 && (mask[1] - (ink[1] + 5.0)).abs() < 0.05,
        "{value:?} {attachment:?}: mask {mask:?}, ink {ink:?}"
    );
}

#[test]
fn a_narrow_letter() {
    around_the_ink("1", AttachmentPoint::MiddleCenter);
    around_the_ink("iiii", AttachmentPoint::MiddleCenter);
}

#[test]
fn a_figure() {
    for attachment in [
        AttachmentPoint::MiddleLeft,
        AttachmentPoint::MiddleCenter,
        AttachmentPoint::MiddleRight,
    ] {
        around_the_ink("120.00", attachment);
    }
}

#[test]
fn a_space_at_the_end_is_not_ink() {
    around_the_ink("1 ", AttachmentPoint::MiddleLeft);
}

#[test]
fn several_lines() {
    around_the_ink("12\\P3456", AttachmentPoint::TopLeft);
    around_the_ink("1111\\P2", AttachmentPoint::TopCenter);
}

#[test]
fn a_width_is_masked_whole_from_where_the_text_is_attached() {
    for (attachment, left) in [
        (AttachmentPoint::MiddleLeft, 0.0),
        (AttachmentPoint::MiddleCenter, -200.0),
        (AttachmentPoint::MiddleRight, -400.0),
    ] {
        let (mask, _) = spans("120.00", attachment, 400.0);
        assert!(
            (mask[0] - (left - 5.0)).abs() < 0.05 && (mask[1] - (left + 405.0)).abs() < 0.05,
            "{attachment:?}: mask {mask:?}"
        );
    }
}
