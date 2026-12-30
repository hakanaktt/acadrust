//! A multileader's arrowhead is solid (or its own block), and its landing is drawn.
#![cfg(feature = "render")]

use acadrust::entities::{Circle, EntityType, MultiLeader};
use acadrust::render::{compile, CompileOptions, Scene};
use acadrust::tables::BlockRecord;
use acadrust::types::{Handle, Vector3};
use acadrust::CadDocument;

/// A leader from (0, 0) through (15, 10) to its connection point (20, 10).
fn leader() -> MultiLeader {
    let mut leader = MultiLeader::with_text(
        "NOTE",
        Vector3::new(20.0, 10.0, 0.0),
        vec![Vector3::new(0.0, 0.0, 0.0), Vector3::new(15.0, 10.0, 0.0)],
    );
    leader.context.arrowhead_size = 2.0;
    leader.enable_dogleg = true;
    let root = &mut leader.context.leader_roots[0];
    root.direction = Vector3::UNIT_X;
    root.landing_distance = 3.0;
    leader
}

fn draw(document: &mut CadDocument, leader: MultiLeader) -> Scene {
    document
        .add_entity(EntityType::MultiLeader(Box::new(leader)))
        .unwrap();
    compile(document, &CompileOptions::default())
}

#[test]
fn the_default_arrowhead_is_solid() {
    let scene = draw(&mut CadDocument::new(), leader());
    assert!(!scene.fills.is_empty(), "no filled arrowhead");
}

#[test]
fn the_landing_is_drawn() {
    let scene = draw(&mut CadDocument::new(), leader());
    let landing = scene.strokes.iter().any(|stroke| {
        let has = |x: f64| {
            stroke
                .points
                .iter()
                .any(|p| (p.x - x).abs() < 1e-6 && (p.y - 10.0).abs() < 1e-6)
        };
        stroke.points.len() == 2 && has(20.0) && has(23.0)
    });
    assert!(
        landing,
        "no line from the connection point along the landing"
    );
}

#[test]
fn a_block_arrowhead_is_drawn() {
    let mut document = CadDocument::new();
    let mut record = BlockRecord::new("DOT");
    record.handle = document.allocate_handle();
    record.block_entity_handle = document.allocate_handle();
    record.block_end_handle = document.allocate_handle();
    let block: Handle = record.handle;
    document.block_records.add(record).unwrap();
    let mut circle = Circle::from_center_radius(Vector3::ZERO, 0.5);
    circle.common.owner_handle = block;
    document.add_entity(EntityType::Circle(circle)).unwrap();

    let mut with_block = leader();
    with_block.arrowhead_handle = Some(block);
    let scene = draw(&mut document, with_block);
    // The circle, scaled by the arrowhead size: a curve around the tip.
    let around_tip = scene.strokes.iter().any(|stroke| {
        stroke.points.len() > 8
            && stroke
                .points
                .iter()
                .all(|p| ((p.x * p.x + p.y * p.y).sqrt() - 1.0).abs() < 0.05)
    });
    assert!(around_tip, "the arrowhead block is not at the tip");
}

/// An external reference's `_None` arrow is named `xref|_None`: the line still runs to its point.
#[test]
fn a_line_runs_to_the_point_of_an_xrefs_none_arrowhead() {
    let mut document = CadDocument::new();
    let mut record = BlockRecord::new("XR|_None");
    record.handle = document.allocate_handle();
    let arrow = record.handle;
    document.block_records.add(record).unwrap();

    let mut with_block = leader();
    with_block.arrowhead_handle = Some(arrow);
    let scene = draw(&mut document, with_block);
    let reaches = scene
        .strokes
        .iter()
        .any(|stroke| stroke.points.iter().any(|p| p.length() < 1e-6));
    assert!(reaches, "the line stops short of its point");
}
