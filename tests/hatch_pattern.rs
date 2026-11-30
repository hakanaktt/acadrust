//! A patterned hatch compiles to the lines of its pattern, clipped to its
//! boundary: never to an extents box.
//!
//! The definition lines are built as DWG and DXF store them: already rotated
//! and scaled, the offset being the world vector from one line of a family to
//! the next (it may slide along the line as well as across it).
#![cfg(feature = "render")]

use acadrust::entities::{
    BoundaryEdge, BoundaryPath, EntityType, Hatch, HatchPattern, HatchPatternLine, LineEdge,
};
use acadrust::render::{compile, CompileOptions, DrawPath, Scene};
use acadrust::types::{Vector2, Vector3};
use acadrust::CadDocument;

const EPS: f64 = 1e-9;

fn rectangle(x0: f64, y0: f64, x1: f64, y1: f64) -> BoundaryPath {
    let mut path = BoundaryPath::new();
    let corners = [(x0, y0), (x1, y0), (x1, y1), (x0, y1)];
    for i in 0..4 {
        let (a, b) = (corners[i], corners[(i + 1) % 4]);
        path.add_edge(BoundaryEdge::Line(LineEdge {
            start: Vector2::new(a.0, a.1),
            end: Vector2::new(b.0, b.1),
        }));
    }
    path
}

fn family(
    angle_deg: f64,
    base: (f64, f64),
    offset: (f64, f64),
    dashes: Vec<f64>,
) -> HatchPatternLine {
    HatchPatternLine {
        angle: angle_deg.to_radians(),
        base_point: Vector2::new(base.0, base.1),
        offset: Vector2::new(offset.0, offset.1),
        dash_lengths: dashes,
    }
}

/// One ANSI31 family (45 degrees, 3.175 apart) at `scale`, as stored.
fn ansi31(scale: f64) -> HatchPattern {
    let spacing = 3.175 * scale;
    let a = 45f64.to_radians();
    let mut pattern = HatchPattern::new("ANSI31");
    // The file offset (0, spacing), rotated by the line angle.
    pattern.lines.push(family(
        45.0,
        (0.0, 0.0),
        (-spacing * a.sin(), spacing * a.cos()),
        Vec::new(),
    ));
    pattern
}

fn compile_hatch(pattern: HatchPattern, paths: Vec<BoundaryPath>) -> Scene {
    let mut hatch = Hatch::with_pattern(pattern);
    hatch.paths = paths;
    let mut doc = CadDocument::new();
    doc.add_entity(EntityType::Hatch(Box::new(hatch))).unwrap();
    compile(&doc, &CompileOptions::default())
}

/// Every stroke's straight segments.
fn segments(scene: &Scene) -> Vec<(Vector3, Vector3)> {
    scene
        .strokes
        .iter()
        .flat_map(|s| {
            s.points
                .windows(2)
                .map(|w| (w[0], w[1]))
                .collect::<Vec<_>>()
        })
        .collect()
}

fn assert_no_fallback(scene: &Scene) {
    assert!(scene.fallbacks.is_empty(), "{:?}", scene.fallbacks);
    assert!(scene.strokes.iter().all(|s| s.path == DrawPath::Dedicated));
}

fn inside(p: Vector3, x0: f64, y0: f64, x1: f64, y1: f64) -> bool {
    p.x >= x0 - EPS && p.x <= x1 + EPS && p.y >= y0 - EPS && p.y <= y1 + EPS
}

#[test]
fn ansi31_fills_a_rectangle_with_clipped_45_degree_lines() {
    let scale = 0.5;
    let scene = compile_hatch(ansi31(scale), vec![rectangle(0.0, 0.0, 10.0, 10.0)]);
    assert_no_fallback(&scene);
    let segments = segments(&scene);
    // Lines x - y = k * spacing * sqrt(2) cross the square while
    // |k| * spacing < 10 / sqrt(2).
    let spacing = 3.175 * scale;
    let half = (10.0 / 2f64.sqrt() / spacing).floor() as usize;
    assert_eq!(segments.len(), 2 * half + 1);
    for (a, b) in &segments {
        assert!(
            inside(*a, 0.0, 0.0, 10.0, 10.0) && inside(*b, 0.0, 0.0, 10.0, 10.0),
            "{a:?} {b:?}"
        );
        let (dx, dy) = (b.x - a.x, b.y - a.y);
        assert!(
            (dx.abs() - dy.abs()).abs() < 1e-9 && dx * dy > 0.0,
            "not at 45 degrees: {a:?} {b:?}"
        );
        // Each end lies on the boundary.
        for p in [a, b] {
            let on_edge = [p.x, p.y, 10.0 - p.x, 10.0 - p.y]
                .iter()
                .any(|d| d.abs() < 1e-9);
            assert!(on_edge, "{p:?}");
        }
    }
}

#[test]
fn offset_sliding_along_the_line_still_finds_every_line() {
    // Vertical lines (270 degrees) whose offset moves 0.1 across and 0.1
    // along the line, over a narrow strip far from the base point: the scan
    // lines must be counted across the line, not along the offset.
    let mut pattern = HatchPattern::new("SLIDING");
    pattern
        .lines
        .push(family(270.0, (0.2, -0.2), (0.1, -0.1), Vec::new()));
    let (x0, y0, x1, y1) = (-81.86, 9.0, -81.36, 9.7);
    let scene = compile_hatch(pattern, vec![rectangle(x0, y0, x1, y1)]);
    assert_no_fallback(&scene);
    let segments = segments(&scene);
    // x = 0.2 + 0.1 k strictly inside the strip: 5 lines (one may graze an edge).
    assert!((4..=6).contains(&segments.len()), "{}", segments.len());
    for (a, b) in &segments {
        assert!((a.x - b.x).abs() < 1e-9, "not vertical: {a:?} {b:?}");
        assert!(
            ((a.y - b.y).abs() - (y1 - y0)).abs() < 1e-9,
            "not clipped to the strip: {a:?} {b:?}"
        );
        assert!(inside(*a, x0, y0, x1, y1) && inside(*b, x0, y0, x1, y1));
    }
}

#[test]
fn dashed_family_follows_its_dash_pattern() {
    // Horizontal lines 1 apart, dash 0.5 then gap 0.25, phase from x = 0.
    let mut pattern = HatchPattern::new("DASHED");
    pattern
        .lines
        .push(family(0.0, (0.0, 0.5), (0.0, 1.0), vec![0.5, -0.25]));
    let scene = compile_hatch(pattern, vec![rectangle(0.0, 0.0, 3.0, 2.0)]);
    assert_no_fallback(&scene);
    let segments = segments(&scene);
    // Two lines (y = 0.5, 1.5), four dashes each: [0, .5] [.75, 1.25] [1.5, 2] [2.25, 2.75].
    assert_eq!(segments.len(), 8);
    for (a, b) in &segments {
        let (lo, hi) = (a.x.min(b.x), a.x.max(b.x));
        assert!((hi - lo - 0.5).abs() < 1e-9, "dash length {}", hi - lo);
        let phase = lo.rem_euclid(0.75);
        assert!(phase < 1e-9 || (0.75 - phase) < 1e-9, "dash starts at {lo}");
    }
}

#[test]
fn hole_stays_empty() {
    let scene = compile_hatch(
        ansi31(0.1),
        vec![
            rectangle(0.0, 0.0, 10.0, 10.0),
            rectangle(3.0, 3.0, 7.0, 7.0),
        ],
    );
    assert_no_fallback(&scene);
    let segments = segments(&scene);
    assert!(!segments.is_empty());
    for (a, b) in &segments {
        let mid = Vector3::new((a.x + b.x) * 0.5, (a.y + b.y) * 0.5, 0.0);
        assert!(
            !(mid.x > 3.0 + EPS && mid.x < 7.0 - EPS && mid.y > 3.0 + EPS && mid.y < 7.0 - EPS),
            "{a:?} {b:?}"
        );
        assert!(
            !(a.x > 3.0 + EPS && a.x < 7.0 - EPS && a.y > 3.0 + EPS && a.y < 7.0 - EPS),
            "{a:?}"
        );
        assert!(
            !(b.x > 3.0 + EPS && b.x < 7.0 - EPS && b.y > 3.0 + EPS && b.y < 7.0 - EPS),
            "{b:?}"
        );
    }
}

#[test]
fn boundary_smaller_than_the_line_spacing_draws_nothing() {
    // AutoCAD draws no pattern line in a region no line crosses; neither does
    // compile, and the hatch is not an approximation.
    let scene = compile_hatch(ansi31(1.0), vec![rectangle(0.3, 0.1, 0.32, 0.12)]);
    assert!(scene.fallbacks.is_empty(), "{:?}", scene.fallbacks);
    assert!(scene.strokes.is_empty(), "{:?}", scene.strokes.len());
}

#[test]
fn dots_of_a_pattern_are_drawn() {
    // A dot every 1 along horizontal lines 1 apart.
    let mut pattern = HatchPattern::new("DOTS");
    pattern
        .lines
        .push(family(0.0, (0.0, 0.5), (0.0, 1.0), vec![0.0, -1.0]));
    let scene = compile_hatch(pattern, vec![rectangle(0.25, 0.0, 3.25, 2.0)]);
    assert_no_fallback(&scene);
    // Two lines, dots at x = 1, 2, 3 only (none where the boundary cuts a gap).
    let mut dots: Vec<(f64, f64)> = scene
        .strokes
        .iter()
        .filter(|s| s.dot)
        .map(|s| (s.points[0].x, s.points[0].y))
        .collect();
    dots.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let expected = [
        (1.0, 0.5),
        (1.0, 1.5),
        (2.0, 0.5),
        (2.0, 1.5),
        (3.0, 0.5),
        (3.0, 1.5),
    ];
    assert_eq!(dots.len(), expected.len(), "{dots:?}");
    for (dot, want) in dots.iter().zip(expected) {
        assert!(
            (dot.0 - want.0).abs() < 1e-9 && (dot.1 - want.1).abs() < 1e-9,
            "{dots:?}"
        );
    }
}
