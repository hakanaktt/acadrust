//! A patterned hatch bounded by a long spline (a contour line, a river bank)
//! must explode in time linear in scan lines plus spline spans. The spline used
//! to be evaluated again for every scan line, so one hatch with a few thousand
//! spans took tens of seconds and a drawing with several of them, drawn once
//! per layout viewport, never finished.

use std::time::{Duration, Instant};

use acadrust::entities::{
    BoundaryEdge, BoundaryPath, EntityType, Hatch, HatchPattern, HatchPatternLine, SplineEdge,
};
use acadrust::types::{Vector2, Vector3};

/// Closed cubic B-spline through `spans` control points on a circle of
/// radius 100, hatched with horizontal lines 0.5 apart (about 400 scan lines).
fn spline_hatch(spans: usize) -> Hatch {
    let mut control_points: Vec<Vector3> = (0..spans)
        .map(|i| {
            let a = std::f64::consts::TAU * i as f64 / spans as f64;
            Vector3::new(100.0 * a.cos(), 100.0 * a.sin(), 1.0)
        })
        .collect();
    control_points.extend(control_points[..3].to_vec());
    let mut path = BoundaryPath::new();
    path.add_edge(BoundaryEdge::Spline(SplineEdge {
        degree: 3,
        rational: false,
        periodic: false,
        knots: Vec::new(),
        control_points,
        fit_points: Vec::new(),
        start_tangent: Vector2::ZERO,
        end_tangent: Vector2::ZERO,
    }));
    let mut pattern = HatchPattern::new("LINES");
    pattern.lines.push(HatchPatternLine {
        angle: 0.0,
        base_point: Vector2::ZERO,
        offset: Vector2::new(0.0, 0.5),
        dash_lengths: Vec::new(),
    });
    let mut hatch = Hatch::with_pattern(pattern);
    hatch.paths.push(path);
    hatch
}

#[test]
fn long_spline_boundary_explodes_quickly() {
    let entity = EntityType::Hatch(Box::new(spline_hatch(2_000)));
    let start = Instant::now();
    let lines = entity.explode();
    let elapsed = start.elapsed();
    // One segment per scan line crossing the disc of diameter 200.
    assert!((390..=410).contains(&lines.len()), "{} lines", lines.len());
    // Linear cost is well under a second even in a debug build; evaluating
    // the spline per scan line took over thirty seconds here.
    assert!(elapsed < Duration::from_secs(5), "explode took {elapsed:?}");
}
