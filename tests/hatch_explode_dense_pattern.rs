//! A patterned hatch whose pattern is far too dense for its boundary (a tiny
//! pattern scale over a large area) is not exploded into tens of millions of
//! lines: past a bound, after AutoCAD's HPMAXLINES default, explode gives it
//! up quickly, and an ordinary dense hatch still explodes.

use std::time::{Duration, Instant};

use acadrust::entities::{
    BoundaryEdge, BoundaryPath, EntityType, Hatch, HatchPattern, HatchPatternLine, LineEdge,
};
use acadrust::types::Vector2;

fn square_hatch(side: f64, spacing: f64, dashes: Vec<f64>) -> EntityType {
    let mut path = BoundaryPath::new();
    let corners = [(0.0, 0.0), (side, 0.0), (side, side), (0.0, side)];
    for i in 0..4 {
        let (a, b) = (corners[i], corners[(i + 1) % 4]);
        path.add_edge(BoundaryEdge::Line(LineEdge {
            start: Vector2::new(a.0, a.1),
            end: Vector2::new(b.0, b.1),
        }));
    }
    let mut pattern = HatchPattern::new("LINES");
    pattern.lines.push(HatchPatternLine {
        angle: 0.0,
        base_point: Vector2::ZERO,
        offset: Vector2::new(0.0, spacing),
        dash_lengths: dashes,
    });
    let mut hatch = Hatch::with_pattern(pattern);
    hatch.paths.push(path);
    EntityType::Hatch(Box::new(hatch))
}

#[test]
fn ordinary_dense_hatch_still_explodes() {
    // 10 000 scan lines.
    let lines = square_hatch(100.0, 0.01, Vec::new()).explode();
    assert!((9_990..=10_010).contains(&lines.len()), "{}", lines.len());
}

#[test]
fn too_many_scan_lines_are_given_up_quickly() {
    // Spacing 5e-4 over 1000 units: two million scan lines.
    let start = Instant::now();
    let lines = square_hatch(1_000.0, 5e-4, Vec::new()).explode();
    assert!(lines.is_empty());
    assert!(
        start.elapsed() < Duration::from_secs(2),
        "{:?}",
        start.elapsed()
    );
}

#[test]
fn too_many_dashes_on_few_scan_lines_are_given_up_quickly() {
    // 1 000 scan lines, each cut into 1 250 dashes: 1.25 million parts.
    let start = Instant::now();
    let lines = square_hatch(100.0, 0.1, vec![0.04, -0.04]).explode();
    assert!(lines.is_empty());
    // The walk stops once the bound is passed, so the time is about that of
    // building one million dashes; an unoptimised build on a shared macOS
    // runner took 5-6 s for that, so the ceiling only catches a runaway.
    assert!(
        start.elapsed() < Duration::from_secs(30),
        "{:?}",
        start.elapsed()
    );
}
