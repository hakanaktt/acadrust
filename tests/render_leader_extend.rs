//! A multileader set to extend its leader to the text runs the landing on to
//! the end of the line it is attached to, not just to the text's box.
#![cfg(feature = "render")]

use acadrust::entities::{EntityType, MultiLeader, TextAttachmentType};
use acadrust::render::{compile, CompileOptions};
use acadrust::types::Vector3;
use acadrust::CadDocument;

/// Where the landing ends and where the ink of the first line ends.
fn ends(extend: bool) -> (f64, f64) {
    let text_at = Vector3::new(-60.0, 100.0, 0.0);
    let mut leader = MultiLeader::with_text(
        "HH\\PHHHHHHHHHH",
        text_at,
        vec![Vector3::new(20.0, -20.0, 0.0)],
    );
    leader.extend_leader_to_text = extend;
    leader.enable_dogleg = true;
    leader.context.text_height = 2.0;
    leader.context.text_width = 50.0;
    leader.context.landing_gap = 1.0;
    leader.context.text_right_attachment = TextAttachmentType::MiddleOfTopLine;
    leader.context.text_location = text_at;
    let root = &mut leader.context.leader_roots[0];
    root.connection_point = Vector3::ZERO;
    root.direction = Vector3::new(-1.0, 0.0, 0.0);
    root.landing_distance = 1.0;
    let mut doc = CadDocument::new();
    doc.add_entity(EntityType::MultiLeader(Box::new(leader))).unwrap();
    let scene = compile(&doc, &CompileOptions::default());
    let points: Vec<Vector3> = scene.strokes.iter().flat_map(|s| s.points.clone()).collect();
    let landing = points
        .iter()
        .filter(|p| p.y.abs() < 1e-6)
        .map(|p| p.x)
        .fold(f64::MAX, f64::min);
    let top = points.iter().map(|p| p.y).fold(f64::MIN, f64::max);
    let ink = points
        .iter()
        .filter(|p| p.y > top - 2.5)
        .map(|p| p.x)
        .fold(f64::MIN, f64::max);
    (landing, ink)
}

#[test]
fn the_landing_reaches_the_end_of_the_top_line() {
    let (landing, ink) = ends(true);
    // A gap of 1 past the line, give or take the last letter's side bearing.
    assert!((landing - ink - 1.0).abs() < 1.0, "landing {landing}, text {ink}");
}

#[test]
fn without_the_setting_the_landing_is_the_dogleg() {
    let (landing, _) = ends(false);
    assert!((landing + 1.0).abs() < 1e-6, "landing {landing}");
}
