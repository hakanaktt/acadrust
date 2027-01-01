//! A layout plots the frame of a wipeout only when the drawing's wipeout frame
//! setting is "plotted" (WIPEOUTFRAME = 1, which it is unless set otherwise).
//! Model space shows it unless it is hidden (0).
#![cfg(feature = "render")]

use acadrust::entities::{EntityType, Line, Wipeout, WipeoutClipMode};
use acadrust::render::{compile, CompileOptions, DisplaySpace, Scene};
use acadrust::types::Vector2;
use acadrust::CadDocument;

fn triangle() -> Wipeout {
    let corners = [(0.0, 0.0), (40.0, 5.0), (20.0, 30.0)].map(|(x, y)| Vector2::new(x, y));
    Wipeout::polygonal(&corners, 0.0)
}

fn scene(doc: &mut CadDocument, wipeout: Wipeout, on_sheet: bool) -> Scene {
    let mut options = CompileOptions::default();
    if on_sheet {
        doc.add_entity_to_layout(EntityType::Wipeout(Box::new(wipeout)), "Layout1").unwrap();
        options.space = DisplaySpace::Layout("Layout1".to_string());
    } else {
        doc.add_entity(EntityType::Wipeout(Box::new(wipeout))).unwrap();
    }
    compile(doc, &options)
}

fn frames(mode: i16, on_sheet: bool) -> usize {
    let mut doc = CadDocument::new();
    doc.set_wipeout_frame(mode);
    let scene = scene(&mut doc, triangle(), on_sheet);
    assert!(!scene.fills.is_empty(), "the wipeout covers, framed or not");
    scene.strokes.len()
}

#[test]
fn only_a_plotted_frame_is_plotted() {
    assert_eq!([0, 1, 2].map(|mode| frames(mode, true)), [0, 1, 0]);
}

#[test]
fn model_space_shows_a_display_only_frame() {
    assert_eq!([0, 1, 2].map(|mode| frames(mode, false)), [0, 1, 1]);
}

#[test]
fn a_drawing_without_the_setting_plots_the_frame() {
    assert_eq!(scene(&mut CadDocument::new(), triangle(), true).strokes.len(), 1);
}

/// BricsCAD keeps "displayed, not plotted" as a drawing variable, and leaves 1 in the older object.
#[test]
fn the_drawing_variable_goes_before_the_older_object() {
    let mut doc = CadDocument::new();
    doc.set_wipeout_frame(1);
    assert!(doc.set_drawing_variable("WIPEOUTFRAME", "2"));
    assert_eq!(doc.wipeout_frame(), 2);
    assert_eq!(scene(&mut doc, triangle(), true).strokes.len(), 0);
    doc.set_wipeout_frame(1);
    assert_eq!(doc.wipeout_frame(), 1, "setting it changes both");
    assert!(doc.set_drawing_variable("WIPEOUTFRAME", "yes"));
    assert_eq!(doc.wipeout_frame(), 1, "a value that is no mode is passed over");
}

/// Round the clip: the corners of the wipeout, not its box.
#[test]
fn the_frame_follows_the_corners() {
    let drawn = scene(&mut CadDocument::new(), triangle(), true);
    let points = &drawn.strokes[0].points;
    for (x, y) in [(0.0, 0.0), (40.0, 5.0), (20.0, 30.0)] {
        assert!(
            points.iter().any(|p| (p.x - x).abs() < 1e-6 && (p.y - y).abs() < 1e-6),
            "no corner at {x},{y}: {points:?}"
        );
    }
    assert!(!points.iter().any(|p| p.x < 1.0 && p.y > 1.0), "the box's own corner");
}

#[test]
fn an_inside_out_wipeout_has_a_frame_round_the_hole_too() {
    let mut wipeout = triangle();
    wipeout.clip_mode = WipeoutClipMode::Inside;
    assert_eq!(scene(&mut CadDocument::new(), wipeout, true).strokes.len(), 2);
}

/// The frame has the wipeout's own turn: over what it covers, under what is drawn later.
#[test]
fn the_frame_is_drawn_in_the_turn_of_the_wipeout() {
    let mut doc = CadDocument::new();
    let line = |y| EntityType::Line(Line::from_coords(-10.0, y, 0.0, 50.0, y, 0.0));
    doc.add_entity_to_layout(line(10.0), "Layout1").unwrap();
    let mask = doc.add_entity_to_layout(EntityType::Wipeout(Box::new(triangle())), "Layout1").unwrap();
    doc.add_entity_to_layout(line(12.0), "Layout1").unwrap();
    let options = CompileOptions { space: DisplaySpace::Layout("Layout1".to_string()), ..CompileOptions::default() };
    let scene = compile(&doc, &options);
    let turn = |i: usize| scene.strokes[i].order;
    let frame = scene.strokes.iter().position(|s| s.source.handle == mask).expect("no frame");
    assert_eq!(turn(frame), scene.fills[0].order);
    assert_eq!(scene.strokes.iter().filter(|s| s.order < turn(frame)).count(), 1);
    assert_eq!(scene.strokes.iter().filter(|s| s.order > turn(frame)).count(), 1);
}
