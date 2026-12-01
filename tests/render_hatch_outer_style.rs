//! The OUTER hatch style fills each outermost area and stops at its first
//! island, like the solid fill of the same hatch does. The pattern lines
//! used to fill the single largest loop only: they ran across its islands
//! and left every other outer loop empty.
#![cfg(feature = "render")]

use acadrust::entities::{
    BoundaryEdge, BoundaryPath, EntityType, Hatch, HatchPattern, HatchPatternLine, HatchStyleType,
    PolylineEdge,
};
use acadrust::render::{compile, CompileOptions};
use acadrust::types::Vector2;
use acadrust::CadDocument;

fn square(x: f64, y: f64, size: f64) -> BoundaryPath {
    let mut path = BoundaryPath::new();
    let points = [(x, y), (x + size, y), (x + size, y + size), (x, y + size)];
    let mut edge = PolylineEdge::new(points.iter().map(|&(a, b)| Vector2::new(a, b)).collect(), true);
    edge.is_closed = true;
    path.add_edge(BoundaryEdge::Polyline(edge));
    path
}

fn hatch(paths: Vec<BoundaryPath>, style: HatchStyleType) -> Hatch {
    let mut pattern = HatchPattern::new("LINES");
    pattern.add_line(HatchPatternLine {
        angle: std::f64::consts::FRAC_PI_4,
        base_point: Vector2::new(0.0, 0.0),
        offset: Vector2::new(-0.25, 0.25),
        dash_lengths: Vec::new(),
    });
    let mut hatch = Hatch::with_pattern(pattern);
    hatch.style = style;
    hatch.paths = paths;
    hatch
}

/// Midpoints of the compiled pattern segments.
fn midpoints(hatch: Hatch) -> Vec<(f64, f64)> {
    let mut doc = CadDocument::new();
    doc.add_entity(EntityType::Hatch(Box::new(hatch))).unwrap();
    let scene = compile(&doc, &CompileOptions::default());
    scene
        .strokes
        .iter()
        .flat_map(|s| s.points.windows(2).map(|w| ((w[0].x + w[1].x) / 2.0, (w[0].y + w[1].y) / 2.0)).collect::<Vec<_>>())
        .collect()
}

fn inside(p: (f64, f64), x: f64, y: f64, size: f64) -> bool {
    p.0 > x && p.0 < x + size && p.1 > y && p.1 < y + size
}

#[test]
fn outer_style_leaves_an_island_empty() {
    let mids = midpoints(hatch(vec![square(0.0, 0.0, 10.0), square(4.0, 4.0, 2.0)], HatchStyleType::Outer));
    assert!(!mids.is_empty());
    assert!(mids.iter().all(|&p| !inside(p, 4.0, 4.0, 2.0)), "a pattern segment crosses the island");
}

#[test]
fn outer_style_fills_every_outermost_loop() {
    let mids = midpoints(hatch(vec![square(0.0, 0.0, 10.0), square(20.0, 0.0, 4.0)], HatchStyleType::Outer));
    assert!(mids.iter().any(|&p| inside(p, 0.0, 0.0, 10.0)));
    assert!(mids.iter().any(|&p| inside(p, 20.0, 0.0, 4.0)), "the smaller outer loop is left empty");
}

#[test]
fn outer_style_does_not_refill_an_island_inside_an_island() {
    let mids = midpoints(hatch(
        vec![square(0.0, 0.0, 10.0), square(2.0, 2.0, 6.0), square(4.0, 4.0, 2.0)],
        HatchStyleType::Outer,
    ));
    assert!(mids.iter().any(|&p| inside(p, 0.0, 0.0, 10.0) && !inside(p, 2.0, 2.0, 6.0)));
    assert!(mids.iter().all(|&p| !inside(p, 2.0, 2.0, 6.0)), "nothing inside the first island");
}

#[test]
fn normal_style_still_alternates() {
    let mids = midpoints(hatch(
        vec![square(0.0, 0.0, 10.0), square(2.0, 2.0, 6.0), square(4.0, 4.0, 2.0)],
        HatchStyleType::Normal,
    ));
    assert!(mids.iter().any(|&p| inside(p, 4.0, 4.0, 2.0)), "the island inside the island is filled again");
    assert!(mids.iter().all(|&p| !(inside(p, 2.0, 2.0, 6.0) && !inside(p, 4.0, 4.0, 2.0))));
}

/// Two outer loops that overlap without nesting are both outermost, as the
/// solid fill nests them: the overlap is hatched, like the solid fill fills
/// it.
#[test]
fn outer_style_overlapping_outer_loops_are_both_filled_like_the_solid_fill() {
    // Neither loop contains the first vertex of the other.
    let mids = midpoints(hatch(vec![square(0.0, 0.0, 10.0), square(6.0, -4.0, 10.0)], HatchStyleType::Outer));
    assert!(mids.iter().any(|&p| inside(p, 6.0, 0.0, 4.0) && p.1 < 6.0), "the overlap is left empty");
    assert!(mids.iter().any(|&p| inside(p, 10.0, -4.0, 6.0)));
}
