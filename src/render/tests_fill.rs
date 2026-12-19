//! Scene-level tests of fills, wide lines, stored graphics and pictures:
//! hatches, wide polylines, splines, thickness, proxy graphics, images,
//! wipeouts, OLE frames and underlays. Documents are built in code.

use crate::document::CadDocument;
use crate::entities::{
    BoundaryEdge, BoundaryPath, BoundaryPathFlags, EntityType, Hatch, HatchPattern,
    HatchPatternLine, HatchStyleType, LineEdge, PolylineEdge, SplineEdge,
};
use crate::tables::{LineType, LineTypeElement};
use crate::types::{Color, Vector2, Vector3};

use super::{compile, CompileOptions, Fill, Scene};

fn doc() -> CadDocument {
    CadDocument::new()
}

fn add_dashed(doc: &mut CadDocument) {
    let mut linetype = LineType::new("DASHED");
    linetype.elements = vec![LineTypeElement::dash(1.0), LineTypeElement::space(1.0)];
    linetype.pattern_length = 2.0;
    doc.line_types.add(linetype).unwrap();
}

fn ring(points: &[(f64, f64)]) -> BoundaryPath {
    let mut path = BoundaryPath::new();
    path.add_edge(BoundaryEdge::Polyline(PolylineEdge::new(
        points.iter().map(|(x, y)| Vector2::new(*x, *y)).collect(),
        true,
    )));
    path
}

fn square(x: f64, y: f64, side: f64) -> BoundaryPath {
    ring(&[(x, y), (x + side, y), (x + side, y + side), (x, y + side)])
}

fn covered(fill: &Fill, x: f64, y: f64) -> bool {
    fill.triangles.as_chunks::<3>().0.iter().any(|t| {
        let side = |a: Vector3, b: Vector3| (b.x - a.x) * (y - a.y) - (b.y - a.y) * (x - a.x);
        let (ab, bc, ca) = (side(t[0], t[1]), side(t[1], t[2]), side(t[2], t[0]));
        (ab >= -1e-9 && bc >= -1e-9 && ca >= -1e-9) || (ab <= 1e-9 && bc <= 1e-9 && ca <= 1e-9)
    })
}

fn scene_covers(scene: &Scene, x: f64, y: f64) -> bool {
    scene.fills.iter().any(|fill| covered(fill, x, y))
}

fn triangle_area(triangles: &[Vector3]) -> f64 {
    triangles
        .as_chunks::<3>().0.iter()
        .map(|t| (t[1] - t[0]).cross(&(t[2] - t[0])).length() / 2.0)
        .sum()
}

fn fill_area(scene: &Scene) -> f64 {
    scene
        .fills
        .iter()
        .map(|fill| triangle_area(&fill.triangles))
        .sum()
}

fn solid(paths: Vec<BoundaryPath>) -> Hatch {
    let mut hatch = Hatch::solid();
    hatch.paths = paths;
    hatch
}

fn compiled(hatch: Hatch) -> Scene {
    let mut doc = doc();
    doc.add_entity(EntityType::Hatch(Box::new(hatch))).unwrap();
    compile(&doc, &CompileOptions::default())
}

fn line_family(
    angle: f64,
    base: (f64, f64),
    offset: (f64, f64),
    dashes: &[f64],
) -> HatchPatternLine {
    HatchPatternLine {
        angle,
        base_point: Vector2::new(base.0, base.1),
        offset: Vector2::new(offset.0, offset.1),
        dash_lengths: dashes.to_vec(),
    }
}

fn patterned(name: &str, lines: Vec<HatchPatternLine>, paths: Vec<BoundaryPath>) -> Hatch {
    let mut pattern = HatchPattern::new(name);
    pattern.lines = lines;
    let mut hatch = Hatch::with_pattern(pattern);
    hatch.paths = paths;
    hatch
}

/// The colour of the fill vertex nearest to (`x`, `y`) and its distance.
fn color_near(scene: &Scene, x: f64, y: f64) -> ([u8; 3], f64) {
    let mut best = ([0, 0, 0], f64::MAX);
    for fill in &scene.fills {
        for (point, rgb) in fill.triangles.iter().zip(&fill.vertex_rgb) {
            let distance = (point.x - x).hypot(point.y - y);
            if distance < best.1 {
                best = (*rgb, distance);
            }
        }
    }
    best
}

fn gradient(name: &str, angle: f64, shift: f64) -> Hatch {
    let mut hatch = solid(vec![ring(&[
        (0.0, 0.0),
        (40.0, 0.0),
        (40.0, 20.0),
        (0.0, 20.0),
    ])]);
    hatch.gradient_color.enabled = true;
    hatch.gradient_color.name = name.to_string();
    hatch.gradient_color.angle = angle;
    hatch.gradient_color.shift = shift;
    hatch
        .gradient_color
        .add_color(0.0, Color::from_rgb(255, 0, 0));
    hatch
        .gradient_color
        .add_color(1.0, Color::from_rgb(0, 0, 255));
    hatch
}

/// How blue (the second colour) the gradient is near a point: 0 to 1.
fn blue_near(scene: &Scene, x: f64, y: f64) -> f64 {
    let (rgb, distance) = color_near(scene, x, y);
    assert!(
        distance < 1.5,
        "no fill vertex within 1.5 of ({x}, {y}): nearest is {distance:.2} away"
    );
    f64::from(rgb[2]) / 255.0
}

// ───────────────────────────── 1. Hatches ─────────────────────────────

/// AutoCAD draws the lines of a hatch pattern continuous whatever linetype
/// the hatch entity has: the dashes of a pattern come from its definition.
#[test]
fn hatch_pattern_lines_are_not_dashed_by_the_entity_linetype() {
    let mut doc = doc();
    add_dashed(&mut doc);
    let mut hatch = patterned(
        "ROWS",
        vec![line_family(0.0, (0.0, 0.5), (0.0, 1.0), &[])],
        vec![square(0.0, 0.0, 10.0)],
    );
    hatch.common.linetype = "DASHED".to_string();
    doc.add_entity(EntityType::Hatch(Box::new(hatch))).unwrap();
    let scene = compile(&doc, &CompileOptions::default());
    assert_eq!(scene.strokes.len(), 10, "one stroke per pattern line");
    for stroke in &scene.strokes {
        let length = (stroke.points[stroke.points.len() - 1] - stroke.points[0]).length();
        assert!(
            (length - 10.0).abs() < 1e-9,
            "a pattern line of length {length}"
        );
        assert!(stroke.pattern.is_none());
    }
}

/// The stored definition lines already hold the pattern angle, scale and
/// origin (HPORIGIN): they are drawn as stored.
#[test]
fn stored_pattern_lines_are_used_as_they_are_with_their_origin() {
    let mut hatch = patterned(
        "ROWS",
        vec![line_family(0.0, (0.3, 0.25), (0.0, 2.0), &[])],
        vec![square(0.0, 0.0, 10.0)],
    );
    // Describing values only: the lines above are what is drawn.
    hatch.pattern_angle = 1.0;
    hatch.pattern_scale = 7.0;
    let scene = compiled(hatch);
    let mut heights: Vec<f64> = scene
        .strokes
        .iter()
        .map(|stroke| stroke.points[0].y)
        .collect();
    heights.sort_by(f64::total_cmp);
    assert_eq!(heights.len(), 5);
    for (index, y) in heights.iter().enumerate() {
        assert!(
            (y - (0.25 + 2.0 * index as f64)).abs() < 1e-9,
            "line {index} at {y}"
        );
    }
    assert!(scene.fallbacks.is_empty());
}

/// A spline edge of a solid fill is the curve, not its control polygon.
#[test]
fn solid_fill_follows_a_spline_boundary_edge() {
    let mut path = BoundaryPath::new();
    path.add_edge(BoundaryEdge::Spline(SplineEdge {
        degree: 2,
        rational: false,
        periodic: false,
        knots: vec![0.0, 0.0, 0.0, 1.0, 1.0, 1.0],
        control_points: vec![
            Vector3::new(0.0, 0.0, 1.0),
            Vector3::new(5.0, 10.0, 1.0),
            Vector3::new(10.0, 0.0, 1.0),
        ],
        fit_points: Vec::new(),
        start_tangent: Vector2::ZERO,
        end_tangent: Vector2::ZERO,
    }));
    path.add_edge(BoundaryEdge::Line(LineEdge {
        start: Vector2::new(10.0, 0.0),
        end: Vector2::new(0.0, 0.0),
    }));
    let scene = compiled(solid(vec![path]));
    // A parabola over its chord holds two thirds of the control triangle.
    let area = fill_area(&scene);
    assert!(
        (area - 100.0 / 3.0).abs() < 0.05,
        "filled {area}, the parabola holds 33.33"
    );
    assert!(
        !scene_covers(&scene, 5.0, 6.0),
        "the fill reaches the control point"
    );
}

/// A rational spline edge (a quarter circle as a conic) is sampled on the
/// curve too.
#[test]
fn solid_fill_follows_a_rational_spline_edge() {
    let weight = std::f64::consts::FRAC_1_SQRT_2;
    let mut path = BoundaryPath::new();
    path.add_edge(BoundaryEdge::Spline(SplineEdge {
        degree: 2,
        rational: true,
        periodic: false,
        knots: vec![0.0, 0.0, 0.0, 1.0, 1.0, 1.0],
        control_points: vec![
            Vector3::new(10.0, 0.0, 1.0),
            Vector3::new(10.0, 10.0, weight),
            Vector3::new(0.0, 10.0, 1.0),
        ],
        fit_points: Vec::new(),
        start_tangent: Vector2::ZERO,
        end_tangent: Vector2::ZERO,
    }));
    for (from, to) in [((0.0, 10.0), (0.0, 0.0)), ((0.0, 0.0), (10.0, 0.0))] {
        path.add_edge(BoundaryEdge::Line(LineEdge {
            start: Vector2::new(from.0, from.1),
            end: Vector2::new(to.0, to.1),
        }));
    }
    let area = fill_area(&compiled(solid(vec![path])));
    let quarter = std::f64::consts::PI * 25.0;
    assert!(
        (area - quarter).abs() < 0.05,
        "filled {area}, the quarter disc holds {quarter}"
    );
}

fn circle_path(x: f64, y: f64, radius: f64) -> BoundaryPath {
    let mut path = BoundaryPath::new();
    path.add_edge(BoundaryEdge::CircularArc(
        crate::entities::CircularArcEdge {
            center: Vector2::new(x, y),
            radius,
            start_angle: 0.0,
            end_angle: std::f64::consts::TAU,
            counter_clockwise: true,
        },
    ));
    path
}

/// Curved boundaries are flattened by a chord tolerance, not in 1° steps: a
/// disc needs far fewer than 360 triangles and still holds its area.
#[test]
fn curved_hatch_boundaries_are_flattened_by_a_chord_tolerance() {
    let scene = compiled(solid(vec![circle_path(0.0, 0.0, 10.0)]));
    let triangles = scene.fills[0].triangles.len() / 3;
    assert!(triangles <= 200, "{triangles} triangles for one disc");
    let exact = std::f64::consts::PI * 100.0;
    let area = fill_area(&scene);
    assert!(
        (area - exact).abs() / exact < 2e-3,
        "filled {area} of {exact}"
    );

    // Many small discs in one large hatch: each keeps a round outline, and
    // the whole stays bounded.
    let mut paths = vec![square(0.0, 0.0, 1000.0)];
    for row in 0..10 {
        for column in 0..10 {
            paths.push(circle_path(
                50.0 + 100.0 * f64::from(column),
                50.0 + 100.0 * f64::from(row),
                1.0,
            ));
        }
    }
    let scene = compiled(solid(paths));
    let triangles = scene.fills[0].triangles.len() / 3;
    assert!(
        triangles <= 100 * 40,
        "{triangles} triangles for a hundred small holes"
    );
    assert!(!scene_covers(&scene, 50.0, 50.0));
    assert!(scene_covers(&scene, 50.0, 51.2));
}

#[test]
fn spherical_gradient_glows_in_the_middle_of_a_rectangle() {
    let scene = compiled(gradient("SPHERICAL", 0.0, 0.0));
    assert!(
        blue_near(&scene, 20.0, 10.0) > 0.9,
        "the second colour is in the middle"
    );
    assert!(
        blue_near(&scene, 0.0, 0.0) < 0.1,
        "the first colour is in the corners"
    );
    let between = blue_near(&scene, 10.0, 10.0);
    assert!(
        between > 0.3 && between < 0.9,
        "falls off between: {between}"
    );
    let inverted = compiled(gradient("INVSPHERICAL", 0.0, 0.0));
    assert!(blue_near(&inverted, 20.0, 10.0) < 0.1);
    assert!(blue_near(&inverted, 0.0, 0.0) > 0.9);
    let fill = &scene.fills[0];
    assert_eq!(fill.vertex_rgb.len(), fill.triangles.len());
    assert!(fill.triangles.len() / 3 <= 48_000);
    assert!(
        (fill_area(&scene) - 800.0).abs() < 1e-6,
        "the cut keeps the area"
    );
}

#[test]
fn cylinder_gradient_is_a_band_across_its_angle() {
    let scene = compiled(gradient("CYLINDER", 0.0, 0.0));
    assert!(blue_near(&scene, 20.0, 1.0) > 0.9);
    assert!(blue_near(&scene, 20.0, 19.0) > 0.9);
    assert!(blue_near(&scene, 0.0, 0.0) < 0.1);
    assert!(blue_near(&scene, 40.0, 20.0) < 0.1);
    let inverted = compiled(gradient("INVCYLINDER", 0.0, 0.0));
    assert!(blue_near(&inverted, 20.0, 0.0) < 0.1);
    assert!(blue_near(&inverted, 0.0, 20.0) > 0.9);
    // Turned a quarter, the band lies along x.
    let turned = compiled(gradient("CYLINDER", std::f64::consts::FRAC_PI_2, 0.0));
    assert!(blue_near(&turned, 0.0, 10.0) > 0.9);
    assert!(blue_near(&turned, 0.0, 0.0) < 0.1);
}

#[test]
fn hemispherical_and_curved_gradients_are_lit_from_below() {
    for name in ["HEMISPHERICAL", "CURVED"] {
        let scene = compiled(gradient(name, 0.0, 0.0));
        let (bottom, top) = (blue_near(&scene, 20.0, 0.0), blue_near(&scene, 20.0, 20.0));
        assert!(bottom > 0.85, "{name}: bottom {bottom}");
        assert!(top < bottom - 0.3, "{name}: top {top}, bottom {bottom}");
        let side = blue_near(&scene, 0.0, 0.0);
        assert!(
            side < bottom - 0.02,
            "{name}: the light is under the middle ({side} vs {bottom})"
        );
        let inverted = compiled(gradient(&format!("INV{name}"), 0.0, 0.0));
        assert!(
            (blue_near(&inverted, 20.0, 0.0) - (1.0 - bottom)).abs() < 0.02,
            "{name} inverted"
        );
    }
}

#[test]
fn linear_gradient_follows_its_angle_and_shift() {
    // A linear gradient is linear between the corners: it is not cut.
    let plain = compiled(gradient("LINEAR", 0.0, 0.0));
    assert_eq!(plain.fills[0].triangles.len(), 6);
    assert!(blue_near(&plain, 0.0, 0.0) < 0.02);
    assert!(blue_near(&plain, 40.0, 20.0) > 0.98);
    // Half a turn: the colours change sides.
    let reversed = compiled(gradient("LINEAR", std::f64::consts::PI, 0.0));
    assert!(blue_near(&reversed, 0.0, 0.0) > 0.98);
    assert!(blue_near(&reversed, 40.0, 20.0) < 0.02);
    // A quarter turn: bottom to top.
    let up = compiled(gradient("LINEAR", std::f64::consts::FRAC_PI_2, 0.0));
    assert!(blue_near(&up, 40.0, 0.0) < 0.02);
    assert!(blue_near(&up, 0.0, 20.0) > 0.98);
    // "Centered" off: the light (second colour) moves towards the start.
    let shifted = compiled(gradient("LINEAR", 0.0, 1.0));
    assert!(blue_near(&shifted, 20.0, 10.0) > 0.6);
    let sphere = compiled(gradient("SPHERICAL", 0.0, 1.0));
    assert!(
        blue_near(&sphere, 10.0, 20.0) > blue_near(&sphere, 30.0, 0.0) + 0.3,
        "a shifted sphere is lit at the upper left"
    );
}

#[test]
fn one_colour_gradient_runs_to_its_tint_or_shade() {
    let one = |tint: f64| {
        let mut hatch = gradient("LINEAR", 0.0, 0.0);
        hatch.gradient_color.is_single_color = true;
        hatch.gradient_color.color_tint = tint;
        compiled(hatch)
    };
    let tinted = one(1.0);
    assert_eq!(
        color_near(&tinted, 0.0, 0.0).0,
        [255, 0, 0],
        "the colour itself comes first"
    );
    assert_eq!(
        color_near(&tinted, 40.0, 0.0).0,
        [255, 255, 255],
        "tint 1 is white"
    );
    assert_eq!(
        color_near(&one(0.0), 40.0, 0.0).0,
        [0, 0, 0],
        "tint 0 is black"
    );
    assert_eq!(
        color_near(&one(0.5), 40.0, 0.0).0,
        [255, 0, 0],
        "tint 0.5 is the colour"
    );
}

fn nested_squares() -> Vec<BoundaryPath> {
    vec![
        square(0.0, 0.0, 40.0),
        square(5.0, 5.0, 30.0),
        square(10.0, 10.0, 20.0),
        square(15.0, 15.0, 10.0),
    ]
}

/// (in the outer band, first island, second, third) for a style.
fn nested_cover(scene: &Scene) -> [bool; 4] {
    [
        scene_covers(scene, 2.0, 2.0),
        scene_covers(scene, 7.0, 7.0),
        scene_covers(scene, 12.0, 12.0),
        scene_covers(scene, 20.0, 20.0),
    ]
}

#[test]
fn island_styles_fill_solid_and_pattern_alike() {
    let cases = [
        (HatchStyleType::Normal, [true, false, true, false]),
        (HatchStyleType::Outer, [true, false, false, false]),
        (HatchStyleType::Ignore, [true, true, true, true]),
    ];
    for (style, expected) in cases {
        // Loops in any order and winding.
        for order in [[0, 1, 2, 3], [3, 1, 0, 2], [2, 3, 1, 0]] {
            let squares = nested_squares();
            let mut paths: Vec<BoundaryPath> = order.iter().map(|&i| squares[i].clone()).collect();
            if let BoundaryEdge::Polyline(edge) = &mut paths[1].edges[0] {
                edge.vertices.reverse();
            }
            let mut hatch = solid(paths.clone());
            hatch.style = style;
            assert_eq!(
                nested_cover(&compiled(hatch)),
                expected,
                "solid {style:?} order {order:?}"
            );

            let mut hatch = patterned(
                "ROWS",
                vec![line_family(0.0, (0.0, 0.0), (0.0, 0.5), &[])],
                paths,
            );
            hatch.style = style;
            let scene = compiled(hatch);
            let on_line = |x: f64, y: f64| {
                scene.strokes.iter().any(|stroke| {
                    let (a, b) = (stroke.points[0], stroke.points[stroke.points.len() - 1]);
                    (a.y - y).abs() < 1e-9 && a.x.min(b.x) <= x && x <= a.x.max(b.x)
                })
            };
            let drawn = [
                on_line(2.0, 2.0),
                on_line(7.0, 7.0),
                on_line(12.0, 12.0),
                on_line(20.0, 20.0),
            ];
            assert_eq!(drawn, expected, "pattern {style:?} order {order:?}");
        }
    }
}

/// The flags of a loop (external, derived, outermost) describe how it was
/// picked; the islands are found from the geometry whatever they say.
#[test]
fn boundary_flags_do_not_change_what_is_filled() {
    let flag_sets = [
        [
            BoundaryPathFlags::EXTERNAL.bits(),
            BoundaryPathFlags::OUTERMOST.bits(),
            0,
            0,
        ],
        [0, 0, 0, 0],
        [
            BoundaryPathFlags::EXTERNAL.bits() | BoundaryPathFlags::DERIVED.bits(),
            BoundaryPathFlags::DERIVED.bits(),
            BoundaryPathFlags::DERIVED.bits() | BoundaryPathFlags::OUTERMOST.bits(),
            BoundaryPathFlags::EXTERNAL.bits(),
        ],
    ];
    for flags in flag_sets {
        let mut paths = nested_squares();
        for (path, bits) in paths.iter_mut().zip(flags) {
            path.flags = BoundaryPathFlags::from_bits(bits | BoundaryPathFlags::POLYLINE.bits());
        }
        let scene = compiled(solid(paths));
        assert_eq!(
            nested_cover(&scene),
            [true, false, true, false],
            "flags {flags:?}"
        );
        assert!((fill_area(&scene) - (1600.0 - 900.0 + 400.0 - 100.0)).abs() < 1e-6);
    }
}

/// A text box loop keeps a label clear inside the fill and never fills on
/// its own.
#[test]
fn text_islands_stay_clear() {
    let mut text_box = square(10.0, 10.0, 5.0);
    text_box.flags = BoundaryPathFlags::from_bits(
        BoundaryPathFlags::TEXTBOX.bits() | BoundaryPathFlags::POLYLINE.bits(),
    );
    let mut outside = square(60.0, 0.0, 5.0);
    outside.flags = text_box.flags;
    for style in [HatchStyleType::Normal, HatchStyleType::Outer] {
        let mut hatch = solid(vec![
            square(0.0, 0.0, 40.0),
            text_box.clone(),
            outside.clone(),
        ]);
        hatch.style = style;
        let scene = compiled(hatch);
        assert!(scene_covers(&scene, 2.0, 2.0));
        assert!(
            !scene_covers(&scene, 12.0, 12.0),
            "{style:?}: the label area is filled"
        );
        assert!(
            !scene_covers(&scene, 62.0, 2.0),
            "{style:?}: a text box filled on its own"
        );
    }
}

/// A loop that touches itself at a vertex (two squares sharing a corner,
/// drawn in one go) fills both parts.
#[test]
fn self_touching_loop_fills_both_parts() {
    let path = ring(&[
        (0.0, 0.0),
        (10.0, 0.0),
        (10.0, 10.0),
        (20.0, 10.0),
        (20.0, 20.0),
        (10.0, 20.0),
        (10.0, 10.0),
        (0.0, 10.0),
    ]);
    let scene = compiled(solid(vec![path]));
    assert!(
        (fill_area(&scene) - 200.0).abs() < 1e-6,
        "filled {}",
        fill_area(&scene)
    );
    assert!(scene_covers(&scene, 5.0, 5.0) && scene_covers(&scene, 15.0, 15.0));
    assert!(!scene_covers(&scene, 15.0, 5.0) && !scene_covers(&scene, 5.0, 15.0));
}

/// Edges that miss each other by a tolerance gap still bound a fill, for a
/// solid and for a pattern.
#[test]
fn loop_with_tolerance_gaps_still_fills() {
    let gap = 1e-4;
    let corners = [
        ((0.0, 0.0), (10.0 - gap, 0.0)),
        ((10.0, gap), (10.0, 10.0)),
        ((10.0 - gap, 10.0 + gap), (0.0, 10.0)),
        ((gap, 10.0), (0.0, gap)),
    ];
    let mut path = BoundaryPath::new();
    for (from, to) in corners {
        path.add_edge(BoundaryEdge::Line(LineEdge {
            start: Vector2::new(from.0, from.1),
            end: Vector2::new(to.0, to.1),
        }));
    }
    let scene = compiled(solid(vec![path.clone()]));
    assert!(
        (fill_area(&scene) - 100.0).abs() < 0.01,
        "filled {}",
        fill_area(&scene)
    );
    let scene = compiled(patterned(
        "ROWS",
        vec![line_family(0.0, (0.0, 0.5), (0.0, 1.0), &[])],
        vec![path],
    ));
    assert_eq!(scene.strokes.len(), 10);
}

/// A solid hatch whose only loop holds no area (one line: what some
/// arrowhead blocks carry) draws nothing in AutoCAD: that is not an
/// approximation to report.
#[test]
fn solid_hatch_without_area_draws_nothing_and_is_no_fallback() {
    let mut path = BoundaryPath::with_flags(BoundaryPathFlags::from_bits(33));
    path.add_edge(BoundaryEdge::Line(LineEdge {
        start: Vector2::new(2.0, 3.1),
        end: Vector2::new(1.75, 2.6),
    }));
    let scene = compiled(solid(vec![path]));
    assert!(scene.fills.is_empty() && scene.strokes.is_empty());
    assert!(scene.fallbacks.is_empty(), "{:?}", scene.fallback_kinds());
}

/// A predefined pattern stored without its definition lines is drawn from
/// the standard definition of its name.
#[test]
fn named_pattern_without_stored_lines_uses_the_standard_definition() {
    let mut hatch = patterned("ANSI31", Vec::new(), vec![square(0.0, 0.0, 10.0)]);
    hatch.pattern_scale = 8.0;
    let scene = compiled(hatch);
    assert!(scene.fallbacks.is_empty(), "{:?}", scene.fallback_kinds());
    // ANSI31: lines at 45°, an eighth of a unit apart; at scale 8 one unit,
    // across the 14.1 of the square's diagonal.
    assert!(
        (13..=16).contains(&scene.strokes.len()),
        "{} lines",
        scene.strokes.len()
    );
    for stroke in &scene.strokes {
        let run = stroke.points[stroke.points.len() - 1] - stroke.points[0];
        assert!(
            (run.x.abs() - run.y.abs()).abs() < 1e-9,
            "a line that is not at 45°"
        );
    }
    // A user-defined hatch: lines at the hatch angle, its scale apart;
    // "double" adds the crossing family.
    let mut user = patterned("_USER", Vec::new(), vec![square(0.0, 0.0, 10.0)]);
    user.pattern_type = crate::entities::HatchPatternType::UserDefined;
    user.pattern_scale = 2.0;
    let single = compiled(user.clone()).strokes.len();
    user.is_double = true;
    let double = compiled(user).strokes.len();
    assert!((4..=6).contains(&single), "{single} lines");
    assert!(
        double >= single * 2 - 1,
        "{double} lines with the crossing family"
    );
    // An unknown name has no definition: the boundary stands in, reported.
    let scene = compiled(patterned(
        "NO-SUCH-PATTERN",
        Vec::new(),
        vec![square(0.0, 0.0, 10.0)],
    ));
    assert_eq!(scene.fallbacks.len(), 1);
}

/// The light fill standing in for a pattern over the density cap is as dark
/// as the pattern's ink: a dashed pattern is lighter than a continuous one.
#[test]
fn dense_pattern_tone_follows_its_dash_coverage() {
    let tone = |dashes: &[f64]| {
        let mut doc = doc();
        let hatch = patterned(
            "FINE",
            vec![line_family(0.0, (0.0, 0.0), (0.0, 0.01), dashes)],
            vec![square(0.0, 0.0, 50.0)],
        );
        doc.add_entity(EntityType::Hatch(Box::new(hatch))).unwrap();
        let options = CompileOptions {
            max_hatch_pattern_lines: Some(1_000),
            ..Default::default()
        };
        let scene = compile(&doc, &options);
        assert_eq!(scene.fills.len(), 1);
        assert_eq!(scene.fallbacks.len(), 1, "the lines were dropped: reported");
        scene.fills[0].style.opacity
    };
    let (full, quarter) = (tone(&[]), tone(&[0.25, -0.75]));
    assert!((full - 0.35).abs() < 1e-6, "continuous lines: {full}");
    assert!(
        (quarter - 0.35 * 0.25).abs() < 1e-6,
        "a quarter dashed: {quarter}"
    );
}

/// Transparency and the background colour of a pattern hatch keep working.
#[test]
fn hatch_transparency_reaches_fill_and_pattern() {
    let mut hatch = solid(vec![square(0.0, 0.0, 10.0)]);
    hatch.common.transparency = crate::types::Transparency::from_percent_points(50.0);
    let scene = compiled(hatch);
    assert!((scene.fills[0].style.opacity - 0.5).abs() < 0.02);
    let mut hatch = patterned(
        "ROWS",
        vec![line_family(0.0, (0.0, 0.5), (0.0, 1.0), &[])],
        vec![square(0.0, 0.0, 10.0)],
    );
    hatch.common.transparency = crate::types::Transparency::from_percent_points(50.0);
    let scene = compiled(hatch);
    assert!(scene
        .strokes
        .iter()
        .all(|stroke| (stroke.style.opacity - 0.5).abs() < 0.02));
}

// ─────────────────── 2. Wide polylines, traces, donuts ───────────────────

use crate::entities::{LwPolyline, LwVertex, Polyline2D, Vertex2D};

fn lw(points: &[(f64, f64)], width: f64, closed: bool) -> LwPolyline {
    let mut poly = LwPolyline::new();
    poly.constant_width = width;
    poly.is_closed = closed;
    poly.vertices = points.iter().map(|(x, y)| LwVertex::new(Vector2::new(*x, *y))).collect();
    poly
}

fn compiled_entity(entity: EntityType) -> Scene {
    let mut doc = doc();
    doc.add_entity(entity).unwrap();
    compile(&doc, &CompileOptions::default())
}

fn compiled_lw(poly: LwPolyline) -> Scene {
    compiled_entity(EntityType::LwPolyline(poly))
}

/// AutoCAD joins consecutive wide segments where their edges meet.
#[test]
fn wide_polyline_corner_is_mitered() {
    let scene = compiled_lw(lw(&[(0.0, 0.0), (10.0, 0.0), (10.0, 10.0)], 2.0, false));
    assert!(scene_covers(&scene, 10.9, -0.9), "the outer corner is open");
    assert!(scene_covers(&scene, 5.0, 0.9) && scene_covers(&scene, 10.9, 5.0));
    assert!(!scene_covers(&scene, 11.2, 5.0) && !scene_covers(&scene, 5.0, 1.2));
    // Each segment is a trapezoid cut on the diagonal of the corner.
    assert!((fill_area(&scene) - 40.0).abs() < 1e-9, "filled {}", fill_area(&scene));
    assert!(scene.fallbacks.is_empty());
}

/// A very acute corner is not extended to a spike: the segments keep their
/// square ends.
#[test]
fn very_acute_wide_corner_is_not_mitered() {
    let angle = 10.0_f64.to_radians();
    let scene = compiled_lw(lw(
        &[(0.0, 0.0), (20.0, 0.0), (20.0 - 20.0 * angle.cos(), 20.0 * angle.sin())],
        2.0,
        false,
    ));
    assert!(!scene_covers(&scene, 24.0, -0.5), "a spike past the corner");
    assert!((fill_area(&scene) - 80.0).abs() < 1e-9, "two plain rectangles, got {}", fill_area(&scene));
}

#[test]
fn closed_wide_polyline_is_joined_at_the_closing_vertex() {
    let scene = compiled_lw(lw(&[(0.0, 0.0), (10.0, 0.0), (10.0, 10.0), (0.0, 10.0)], 2.0, true));
    for (x, y) in [(-0.9, -0.9), (10.9, -0.9), (10.9, 10.9), (-0.9, 10.9)] {
        assert!(scene_covers(&scene, x, y), "corner ({x}, {y}) is open");
    }
    assert!(!scene_covers(&scene, 5.0, 5.0));
    assert!((fill_area(&scene) - 80.0).abs() < 1e-9, "filled {}", fill_area(&scene));
}

#[test]
fn wide_segments_taper_to_and_from_zero() {
    for (start, end) in [(2.0, 0.0), (0.0, 2.0), (2.0, 4.0), (4.0, 2.0)] {
        let mut poly = lw(&[(0.0, 0.0), (10.0, 0.0)], 0.0, false);
        poly.vertices[0].start_width = start;
        poly.vertices[0].end_width = end;
        let scene = compiled_lw(poly);
        let expected = (start + end) / 2.0 * 10.0;
        assert!(
            (fill_area(&scene) - expected).abs() < 1e-9,
            "widths {start} to {end}: filled {}, expected {expected}",
            fill_area(&scene)
        );
        assert_eq!(scene_covers(&scene, 0.1, start / 2.0 - 0.05), start > 0.0);
        assert_eq!(scene_covers(&scene, 9.9, end / 2.0 - 0.05), end > 0.0);
    }
}

/// The constant width of an LWPOLYLINE (DXF 43) stands for every segment;
/// without it each vertex has its own widths.
#[test]
fn constant_width_wins_over_vertex_widths() {
    let mut poly = lw(&[(0.0, 0.0), (10.0, 0.0), (20.0, 0.0)], 2.0, false);
    poly.vertices[0].start_width = 6.0;
    poly.vertices[0].end_width = 6.0;
    assert!((fill_area(&compiled_lw(poly.clone())) - 40.0).abs() < 1e-9);
    poly.constant_width = 0.0;
    // The second segment has no width of its own: a hairline.
    let scene = compiled_lw(poly);
    assert!((fill_area(&scene) - 60.0).abs() < 1e-9, "filled {}", fill_area(&scene));
    assert!(
        scene.strokes.iter().any(|stroke| stroke.points.iter().any(|p| (p.x - 20.0).abs() < 1e-9)),
        "the segment without width is drawn as a line"
    );
}

#[test]
fn polyline2d_default_widths_apply_where_no_vertex_has_one() {
    let mut poly = Polyline2D::new();
    poly.vertices = vec![
        Vertex2D::new(Vector3::new(0.0, 0.0, 0.0)),
        Vertex2D::new(Vector3::new(10.0, 0.0, 0.0)),
        Vertex2D::new(Vector3::new(20.0, 0.0, 0.0)),
    ];
    poly.start_width = 2.0;
    poly.end_width = 2.0;
    let scene = compiled_entity(EntityType::Polyline2D(Box::new(poly.clone())));
    assert!((fill_area(&scene) - 40.0).abs() < 1e-9, "filled {}", fill_area(&scene));
    // Vertex widths, once present, are the widths: the second segment
    // tapers from 2 to nothing.
    poly.vertices[0].start_width = 2.0;
    poly.vertices[0].end_width = 2.0;
    poly.vertices[1].start_width = 2.0;
    poly.vertices[1].end_width = 0.0;
    let scene = compiled_entity(EntityType::Polyline2D(Box::new(poly)));
    assert!((fill_area(&scene) - 30.0).abs() < 1e-9, "filled {}", fill_area(&scene));
}

/// A donut is two half circles with a width: a clean ring.
#[test]
fn donut_is_a_clean_ring() {
    let mut poly = lw(&[(-5.0, 0.0), (5.0, 0.0)], 2.0, true);
    poly.vertices[0].bulge = 1.0;
    poly.vertices[1].bulge = 1.0;
    let scene = compiled_lw(poly);
    let exact = std::f64::consts::PI * (36.0 - 16.0);
    let area = fill_area(&scene);
    assert!((area - exact).abs() / exact < 5e-3, "filled {area} of {exact}");
    for fill in &scene.fills {
        for point in &fill.triangles {
            let radius = point.x.hypot(point.y);
            assert!(
                (radius - 4.0).abs() < 1e-9 || (radius - 6.0).abs() < 1e-9,
                "a vertex at radius {radius}"
            );
        }
    }
    assert!(!scene_covers(&scene, 0.0, 0.0) && scene_covers(&scene, 0.0, 5.0));
    assert!(scene_covers(&scene, 5.9, 0.0) && scene_covers(&scene, -5.9, 0.0), "a gap at the seam");
    let triangles: usize = scene.fills.iter().map(|fill| fill.triangles.len() / 3).sum();
    assert!(triangles <= 600, "{triangles} triangles for one donut");
}

#[test]
fn wide_arc_tapers_along_its_sweep() {
    let mut poly = lw(&[(-5.0, 0.0), (5.0, 0.0)], 0.0, false);
    poly.vertices[0].bulge = 1.0;
    poly.vertices[0].start_width = 0.0;
    poly.vertices[0].end_width = 2.0;
    let scene = compiled_lw(poly);
    // A half circle of radius 5 whose width grows from 0 to 2 with the angle.
    let exact = 5.0 * std::f64::consts::PI;
    let area = fill_area(&scene);
    assert!((area - exact).abs() / exact < 5e-3, "filled {area} of {exact}");
    assert!(scene_covers(&scene, 5.9, -0.05) && !scene_covers(&scene, -5.5, -0.05));
    // Half way the band is one unit wide.
    assert!(scene_covers(&scene, 0.0, -5.45) && !scene_covers(&scene, 0.0, -5.6));
}

#[test]
fn zero_length_wide_segments_are_passed_over() {
    let scene = compiled_lw(lw(&[(0.0, 0.0), (0.0, 0.0), (10.0, 0.0), (10.0, 0.0), (10.0, 10.0)], 2.0, false));
    assert!((fill_area(&scene) - 40.0).abs() < 1e-9, "filled {}", fill_area(&scene));
    assert!(scene_covers(&scene, 10.9, -0.9), "the corner is joined across the doubled vertex");
    for fill in &scene.fills {
        assert!(fill.triangles.iter().all(|p| p.x.is_finite() && p.y.is_finite()));
    }
}

/// With FILLMODE off a wide polyline shows its outline: both edges and the
/// ends, not the centre line.
#[test]
fn fill_mode_off_draws_the_outline_of_a_wide_polyline() {
    let mut doc = doc();
    doc.header.fill_mode = false;
    doc.add_entity(EntityType::LwPolyline(lw(&[(0.0, 0.0), (10.0, 0.0)], 2.0, false))).unwrap();
    let scene = compile(&doc, &CompileOptions::default());
    assert!(scene.fills.is_empty());
    let on = |x: f64, y: f64| {
        scene.strokes.iter().any(|stroke| {
            stroke.points.windows(2).any(|pair| {
                let (a, b) = (pair[0], pair[1]);
                let along = (b - a).length();
                let d = ((x - a.x) * (b.y - a.y) - (y - a.y) * (b.x - a.x)).abs() / along.max(1e-12);
                let t = ((x - a.x) * (b.x - a.x) + (y - a.y) * (b.y - a.y)) / (along * along).max(1e-12);
                d < 1e-9 && (-1e-9..=1.0 + 1e-9).contains(&t)
            })
        })
    };
    assert!(on(5.0, 1.0) && on(5.0, -1.0), "both edges");
    assert!(on(0.0, 0.5) && on(10.0, -0.5), "both ends");
    assert!(!on(5.0, 0.0), "the centre line is drawn");
}

/// A wide polyline with a dashed linetype is dashed: each dash is a wide
/// piece.
#[test]
fn wide_polyline_is_cut_by_its_linetype() {
    let mut doc = doc();
    add_dashed(&mut doc);
    let mut poly = lw(&[(0.0, 0.0), (21.0, 0.0)], 2.0, false);
    poly.common.linetype = "DASHED".to_string();
    poly.plinegen = true;
    doc.add_entity(EntityType::LwPolyline(poly)).unwrap();
    let scene = compile(&doc, &CompileOptions::default());
    let area = fill_area(&scene);
    assert!(area > 16.0 && area < 28.0, "about half of 42 is ink, got {area}");
    // Dashes and gaps alternate along the line.
    let pattern: Vec<bool> = (0..84).map(|i| scene_covers(&scene, 0.125 + 0.25 * f64::from(i), 0.9)).collect();
    let changes = pattern.windows(2).filter(|pair| pair[0] != pair[1]).count();
    assert!(changes >= 18, "{changes} changes between dash and gap");
    assert!(pattern[0] && pattern[83], "a dashed line starts and ends with ink");
}

fn fit_polyline(width: f64) -> Polyline2D {
    use crate::entities::VertexFlags;
    let mut poly = Polyline2D::new();
    poly.flags = crate::entities::PolylineFlags::SPLINE_FIT;
    // The fitted curve, then the control points of its frame.
    for (x, y, flags) in [
        (0.0, 0.0, VertexFlags::SPLINE_VERTEX),
        (5.0, 3.0, VertexFlags::SPLINE_VERTEX),
        (10.0, 0.0, VertexFlags::SPLINE_VERTEX),
        (0.0, 0.0, VertexFlags::SPLINE_CONTROL),
        (5.0, 8.0, VertexFlags::SPLINE_CONTROL),
        (10.0, 0.0, VertexFlags::SPLINE_CONTROL),
    ] {
        let mut vertex = Vertex2D::new(Vector3::new(x, y, 0.0));
        vertex.flags = flags;
        poly.vertices.push(vertex);
    }
    poly.start_width = width;
    poly.end_width = width;
    poly
}

fn reaches(scene: &Scene, x: f64, y: f64) -> bool {
    scene
        .strokes
        .iter()
        .any(|stroke| stroke.points.iter().any(|p| (p.x - x).abs() < 1e-9 && (p.y - y).abs() < 1e-9))
}

/// A spline-fit polyline stores its fitted vertices and its frame: only the
/// curve is drawn, the frame with SPLFRAME on.
#[test]
fn fit_polyline_draws_its_curve_and_the_frame_only_with_splframe() {
    let mut doc = doc();
    doc.add_entity(EntityType::Polyline2D(Box::new(fit_polyline(0.0)))).unwrap();
    let scene = compile(&doc, &CompileOptions::default());
    assert!(reaches(&scene, 5.0, 3.0), "the fitted curve");
    assert!(!reaches(&scene, 5.0, 8.0), "the frame control point is drawn");
    assert_eq!(scene.strokes.len(), 1);
    assert_eq!(scene.strokes[0].points.len(), 3, "the curve does not run on into the frame");
    doc.header.spline_frame = true;
    let scene = compile(&doc, &CompileOptions::default());
    assert!(reaches(&scene, 5.0, 3.0) && reaches(&scene, 5.0, 8.0));
    assert_eq!(scene.strokes.len(), 2);

    // With a width the band follows the fitted vertices only.
    let scene = compiled_entity(EntityType::Polyline2D(Box::new(fit_polyline(1.0))));
    assert!(scene_covers(&scene, 2.5, 1.5) && !scene_covers(&scene, 5.0, 7.5));
}

#[test]
fn fit_polyline3d_draws_its_curve_and_the_frame_only_with_splframe() {
    let mut poly = crate::entities::Polyline3D::new();
    for (x, y, flags) in [(0.0, 0.0, 8), (5.0, 3.0, 8), (10.0, 0.0, 8), (0.0, 0.0, 16), (5.0, 8.0, 16), (10.0, 0.0, 16)] {
        poly.add_vertex(Vector3::new(x, y, 1.0));
        poly.vertices.last_mut().unwrap().flags = flags | 32;
    }
    let mut doc = doc();
    doc.add_entity(EntityType::Polyline3D(Box::new(poly))).unwrap();
    let scene = compile(&doc, &CompileOptions::default());
    assert!(reaches(&scene, 5.0, 3.0) && !reaches(&scene, 5.0, 8.0));
    assert_eq!(scene.strokes.len(), 1);
    doc.header.spline_frame = true;
    let scene = compile(&doc, &CompileOptions::default());
    assert!(reaches(&scene, 5.0, 8.0));
}

/// A smoothed polygon mesh stores the fitted surface (its densities) and
/// the control mesh (flag 16): the surface is drawn.
#[test]
fn smoothed_polygon_mesh_draws_the_fitted_surface() {
    use crate::entities::polygon_mesh::{PolygonMesh, PolygonMeshVertex};
    let mut mesh = PolygonMesh::new();
    mesh.m_vertex_count = 2;
    mesh.n_vertex_count = 2;
    mesh.m_smooth_density = 3;
    mesh.n_smooth_density = 3;
    mesh.smooth_type = crate::entities::polygon_mesh::SurfaceSmoothType::Cubic;
    let mut push = |x: f64, y: f64, z: f64, flags: i16| {
        let mut vertex = PolygonMeshVertex::at(Vector3::new(x, y, z));
        vertex.flags = flags;
        mesh.vertices.push(vertex);
    };
    for row in 0..3 {
        for column in 0..3 {
            push(f64::from(column), f64::from(row), 0.0, 64 | 8);
        }
    }
    for (x, y) in [(-5.0, -5.0), (7.0, -5.0), (-5.0, 7.0), (7.0, 7.0)] {
        push(x, y, 0.0, 64 | 16);
    }
    let mut doc = doc();
    doc.add_entity(EntityType::PolygonMesh(mesh)).unwrap();
    let scene = compile(&doc, &CompileOptions::default());
    assert!(!scene.strokes.is_empty(), "the mesh draws nothing");
    let all = |scene: &Scene| -> Vec<Vector3> {
        scene.strokes.iter().flat_map(|stroke| stroke.points.clone()).collect()
    };
    assert!(all(&scene).iter().all(|p| (0.0..=2.0).contains(&p.x) && (0.0..=2.0).contains(&p.y)), "the control mesh is drawn");
    assert!(reaches(&scene, 1.0, 1.0), "the 3 x 3 surface has a middle vertex");
    doc.header.spline_frame = true;
    assert!(all(&compile(&doc, &CompileOptions::default())).iter().any(|p| p.x < -4.0));
}

// ─────────────────────────────── Splines ───────────────────────────────

use crate::entities::Spline;

use super::Curve;

fn fit_spline(points: &[(f64, f64)]) -> Spline {
    let mut spline = Spline::new();
    spline.degree = 3;
    spline.fit_points = points.iter().map(|(x, y)| Vector3::new(*x, *y, 0.0)).collect();
    spline
}

/// The cubic spans of the one stroke a spline compiles to.
fn cubics(scene: &Scene) -> Vec<[Vector3; 4]> {
    assert_eq!(scene.strokes.len(), 1, "one stroke for the spline");
    scene.strokes[0]
        .curves
        .iter()
        .map(|curve| match curve {
            Curve::Cubic { p0, p1, p2, p3, .. } => [*p0, *p1, *p2, *p3],
            other => panic!("not a cubic: {other:?}"),
        })
        .collect()
}

/// A spline given by its fit points interpolates them with a C2 cubic whose
/// knots are the chord lengths, and whose ends are natural when no tangent
/// is stored.
#[test]
fn fit_point_spline_is_a_c2_chord_length_interpolation() {
    let points = [(0.0, 0.0), (1.0, 2.0), (7.0, 3.0), (10.0, 0.0)];
    let spans = cubics(&compiled_entity(EntityType::Spline(Box::new(fit_spline(&points)))));
    assert_eq!(spans.len(), 3);
    let chord: Vec<f64> = points
        .windows(2)
        .map(|pair| (pair[1].0 - pair[0].0).hypot(pair[1].1 - pair[0].1))
        .collect();
    for (index, span) in spans.iter().enumerate() {
        let (from, to) = (points[index], points[index + 1]);
        assert!((span[0] - Vector3::new(from.0, from.1, 0.0)).length() < 1e-9, "span {index} starts off its fit point");
        assert!((span[3] - Vector3::new(to.0, to.1, 0.0)).length() < 1e-9, "span {index} ends off its fit point");
    }
    for index in 0..2 {
        let (a, b) = (&spans[index], &spans[index + 1]);
        let (ha, hb) = (chord[index], chord[index + 1]);
        // First and second derivative with respect to the chord-length
        // parameter agree across the fit point.
        let first = (a[3] - a[2]) * (3.0 / ha) - (b[1] - b[0]) * (3.0 / hb);
        let second = (a[3] - a[2] * 2.0 + a[1]) * (6.0 / (ha * ha)) - (b[0] - b[1] * 2.0 + b[2]) * (6.0 / (hb * hb));
        assert!(first.length() < 1e-9, "first derivative jumps by {} at fit point {}", first.length(), index + 1);
        assert!(second.length() < 1e-9, "second derivative jumps by {} at fit point {}", second.length(), index + 1);
    }
    // Natural ends: no curvature.
    let (first, last) = (&spans[0], &spans[2]);
    assert!((first[0] - first[1] * 2.0 + first[2]).length() < 1e-9);
    assert!((last[1] - last[2] * 2.0 + last[3]).length() < 1e-9);
}

#[test]
fn fit_point_spline_honours_end_tangents_and_parameterization() {
    let mut spline = fit_spline(&[(0.0, 0.0), (5.0, 5.0), (10.0, 0.0)]);
    spline.begin_tangent = Vector3::new(0.0, 3.0, 0.0);
    spline.end_tangent = Vector3::new(0.0, -0.5, 0.0);
    let spans = cubics(&compiled_entity(EntityType::Spline(Box::new(spline))));
    let leaves = (spans[0][1] - spans[0][0]).normalize();
    let arrives = (spans[1][3] - spans[1][2]).normalize();
    assert!((leaves - Vector3::new(0.0, 1.0, 0.0)).length() < 1e-9, "leaves along {leaves:?}");
    assert!((arrives - Vector3::new(0.0, -1.0, 0.0)).length() < 1e-9, "arrives along {arrives:?}");

    // Uniform knots (2) against chord-length ones (0) on uneven points.
    let uneven = [(0.0, 0.0), (1.0, 1.0), (10.0, 0.0), (12.0, 3.0)];
    let handle = |parameterization: i32| {
        let mut spline = fit_spline(&uneven);
        spline.knot_parameterization = parameterization;
        let spans = cubics(&compiled_entity(EntityType::Spline(Box::new(spline))));
        // Uniform: equal parameter spans, so the handles on both sides of a
        // fit point are equally long.
        ((spans[0][3] - spans[0][2]).length(), (spans[1][1] - spans[1][0]).length())
    };
    let (before, after) = handle(2);
    assert!((before - after).abs() < 1e-9, "uniform: {before} and {after}");
    let (before, after) = handle(0);
    let ratio = 2.0_f64.sqrt() / 82.0_f64.sqrt();
    assert!((before / after - ratio).abs() < 1e-9, "chord: {before} and {after}");
    let (before, after) = handle(1);
    assert!((before / after - ratio.sqrt()).abs() < 1e-9, "square root: {before} and {after}");
}

#[test]
fn closed_fit_point_spline_is_smooth_all_the_way_round() {
    let mut spline = fit_spline(&[(0.0, 0.0), (10.0, 0.0), (10.0, 10.0), (0.0, 10.0)]);
    spline.flags.closed = true;
    let spans = cubics(&compiled_entity(EntityType::Spline(Box::new(spline))));
    assert_eq!(spans.len(), 4, "a span back to the first fit point");
    let (first, last) = (&spans[0], &spans[3]);
    assert!((last[3] - first[0]).length() < 1e-9);
    let jump = (last[3] - last[2]).normalize() - (first[1] - first[0]).normalize();
    assert!(jump.length() < 1e-9, "a corner at the closing fit point");
    // The four-fold symmetry of the square is kept.
    assert!(((first[1] - first[0]).length() - (spans[2][1] - spans[2][0]).length()).abs() < 1e-9);
}

/// A periodic spline has an unclamped knot vector: its curve runs over the
/// inner knots only, and comes back to its start.
#[test]
fn periodic_spline_draws_the_whole_closed_curve() {
    let ring = [(0.0, 0.0), (10.0, 0.0), (10.0, 10.0), (0.0, 10.0)];
    let mut spline = Spline::new();
    spline.degree = 3;
    spline.flags.closed = true;
    spline.flags.periodic = true;
    spline.control_points = (0..7).map(|i| Vector3::new(ring[i % 4].0, ring[i % 4].1, 0.0)).collect();
    spline.knots = (0..11).map(f64::from).collect();
    let spans = cubics(&compiled_entity(EntityType::Spline(Box::new(spline))));
    assert_eq!(spans.len(), 4);
    // A uniform cubic B-spline starts at (c0 + 4 c1 + c2) / 6.
    let start = Vector3::new((0.0 + 40.0 + 10.0) / 6.0, (0.0 + 0.0 + 10.0) / 6.0, 0.0);
    assert!((spans[0][0] - start).length() < 1e-9, "starts at {:?}", spans[0][0]);
    assert!((spans[3][3] - start).length() < 1e-9, "ends at {:?}", spans[3][3]);
    for pair in spans.windows(2) {
        assert!((pair[0][3] - pair[1][0]).length() < 1e-9);
    }
}

/// Showing the control-vertex frame does not close an open spline.
#[test]
fn cv_frame_visible_does_not_close_the_curve() {
    let mut spline = Spline::from_control_points(
        3,
        vec![
            Vector3::new(0.0, 0.0, 0.0),
            Vector3::new(1.0, 4.0, 0.0),
            Vector3::new(5.0, 4.0, 0.0),
            Vector3::new(6.0, 0.0, 0.0),
        ],
    );
    spline.cv_frame_visible = true;
    let scene = compiled_entity(EntityType::Spline(Box::new(spline)));
    let curve = scene
        .strokes
        .iter()
        .find(|stroke| !stroke.curves.is_empty())
        .expect("the curve");
    assert_eq!(curve.curves.len(), 1, "a closing segment was added");
    let (first, last) = (curve.points[0], curve.points[curve.points.len() - 1]);
    assert!((first - last).length() > 5.0, "the open spline was closed");
    // The frame itself is shown: the control polygon.
    assert!(reaches(&scene, 1.0, 4.0), "the control-vertex frame is not drawn");
}

// ───────────────────────────── 3. Thickness ─────────────────────────────

use crate::entities::{Line, Viewport};

use super::visual_style::{StandardVisualStyle, VisualStyleRequest};
use super::DisplaySpace;

fn thick_line() -> Line {
    let mut line = Line::from_coords(0.0, 0.0, 0.0, 4.0, 0.0, 0.0);
    line.thickness = 3.0;
    line
}

fn z_range(scene: &Scene) -> (f64, f64) {
    let all = scene.strokes.iter().flat_map(|stroke| stroke.points.iter().map(|p| p.z));
    all.fold((f64::MAX, f64::MIN), |(low, high), z| (low.min(z), high.max(z)))
}

fn shaded() -> CompileOptions {
    CompileOptions {
        visual_style: VisualStyleRequest::Standard(StandardVisualStyle::Shaded),
        ..CompileOptions::default()
    }
}

/// An entity with a thickness is extruded along its normal: in a wireframe
/// its top copy and the edges that connect the two.
#[test]
fn line_with_thickness_is_a_wall_frame() {
    let scene = compiled_entity(EntityType::Line(thick_line()));
    assert_eq!(scene.strokes.len(), 4, "the line, its top copy and two edges");
    assert_eq!(z_range(&scene), (0.0, 3.0));
    let vertical = scene
        .strokes
        .iter()
        .filter(|stroke| (stroke.points[0].z - stroke.points[stroke.points.len() - 1].z).abs() > 2.9)
        .count();
    assert_eq!(vertical, 2);
    assert!(scene.fills.is_empty(), "a wireframe has no walls");
    // The extrusion follows the normal, and a negative thickness goes back.
    let mut line = thick_line();
    line.normal = Vector3::new(0.0, -1.0, 0.0);
    line.thickness = -3.0;
    let scene = compiled_entity(EntityType::Line(line));
    assert!(scene.strokes.iter().any(|stroke| stroke.points.iter().all(|p| (p.y - 3.0).abs() < 1e-9)));
}

/// In a layout viewport that looks from the side the extrusion shows.
#[test]
fn thickness_shows_in_a_side_looking_viewport() {
    let build = |thickness: f64| {
        let mut doc = doc();
        let mut line = thick_line();
        line.thickness = thickness;
        doc.add_entity(EntityType::Line(line)).unwrap();
        let mut viewport = Viewport::new();
        viewport.id = 2;
        viewport.center = Vector3::ZERO;
        viewport.width = 30.0;
        viewport.height = 20.0;
        viewport.view_height = 20.0;
        viewport.view_target = Vector3::ZERO;
        viewport.view_center = Vector3::ZERO;
        // From the front: the sheet's up is the model's z.
        viewport.view_direction = Vector3::new(0.0, -1.0, 0.0);
        doc.add_entity_to_layout(EntityType::Viewport(Box::new(viewport)), "Layout1").unwrap();
        let options = CompileOptions { space: DisplaySpace::Layout("Layout1".to_string()), ..CompileOptions::default() };
        compile(&doc, &options)
    };
    // What the viewport shows of the model: strokes between x 0 and 4 that
    // are not its 30 x 20 border.
    let height = |scene: &Scene| {
        scene
            .strokes
            .iter()
            .filter(|stroke| stroke.points.iter().all(|p| p.x > -0.5 && p.x < 4.5 && p.y.abs() < 9.0))
            .flat_map(|stroke| stroke.points.iter().map(|p| p.y))
            .fold((f64::MAX, f64::MIN), |(low, high), y| (low.min(y), high.max(y)))
    };
    let (low, high) = height(&build(0.0));
    assert!((high - low).abs() < 1e-9, "a line without thickness is flat from the side");
    let (low, high) = height(&build(3.0));
    assert!((high - low - 3.0).abs() < 1e-6, "the wall is 3 high on the sheet, got {}", high - low);
}

/// A style that shades faces gets the walls as fills with normals.
#[test]
fn shaded_styles_fill_the_walls_of_a_thickness() {
    let mut doc = doc();
    doc.add_entity(EntityType::Line(thick_line())).unwrap();
    let scene = compile(&doc, &shaded());
    assert_eq!(scene.fills.len(), 1);
    let wall = &scene.fills[0];
    assert!((triangle_area(&wall.triangles) - 12.0).abs() < 1e-9);
    assert_eq!(wall.normals.len(), wall.triangles.len());
    assert!(wall.normals.iter().all(|n| (n.y.abs() - 1.0).abs() < 1e-9), "the wall faces along y");
}

#[test]
fn circle_arc_and_polyline_thickness() {
    use crate::entities::{Arc, Circle};
    // A circle: its top copy, an analytic curve too, and no edges (a
    // cylinder has none); shaded, the wall all the way round.
    let mut circle = Circle::from_coords(0.0, 0.0, 0.0, 5.0);
    circle.thickness = 2.0;
    let scene = compiled_entity(EntityType::Circle(circle.clone()));
    assert_eq!(scene.strokes.len(), 2);
    let top = scene.strokes.iter().find(|stroke| stroke.points[0].z > 1.0).expect("the top circle");
    assert_eq!(top.curves.len(), 1, "the top copy keeps its curve");
    assert!(top.points.iter().all(|p| (p.z - 2.0).abs() < 1e-9));
    let mut doc = doc();
    doc.add_entity(EntityType::Circle(circle)).unwrap();
    let walls = fill_area(&compile(&doc, &shaded()));
    let exact = std::f64::consts::TAU * 5.0 * 2.0;
    assert!((walls - exact).abs() / exact < 0.02, "wall of {walls}, a cylinder has {exact}");

    // An arc: two edges at its ends.
    let mut arc = Arc::from_center_radius_angles(Vector3::ZERO, 5.0, 0.0, 1.0);
    arc.thickness = 2.0;
    assert_eq!(compiled_entity(EntityType::Arc(arc)).strokes.len(), 4);

    // A polyline: an edge at each vertex.
    let mut poly = lw(&[(0.0, 0.0), (4.0, 0.0), (4.0, 4.0)], 0.0, false);
    poly.thickness = 2.0;
    let scene = compiled_lw(poly);
    let vertical = scene.strokes.iter().filter(|stroke| stroke.points.len() == 2 && (stroke.points[1].z - stroke.points[0].z).abs() > 1.9).count();
    assert_eq!(vertical, 3);
    assert_eq!(z_range(&scene), (0.0, 2.0));
}

#[test]
fn point_solid_and_text_thickness() {
    use crate::entities::{Point, Solid, Text};
    // A point with a thickness is a line along its normal.
    let mut point = Point::new();
    point.location = Vector3::new(1.0, 1.0, 0.0);
    point.thickness = 2.0;
    let scene = compiled_entity(EntityType::Point(point));
    assert!(
        scene.strokes.iter().any(|stroke| !stroke.dot
            && stroke.points.len() == 2
            && (stroke.points[1] - stroke.points[0] - Vector3::new(0.0, 0.0, 2.0)).length() < 1e-9),
        "no line of the point's thickness"
    );

    // A solid: its top face and an edge at each corner.
    let mut solid = Solid::new(
        Vector3::new(0.0, 0.0, 0.0),
        Vector3::new(4.0, 0.0, 0.0),
        Vector3::new(0.0, 4.0, 0.0),
        Vector3::new(4.0, 4.0, 0.0),
    );
    solid.thickness = 2.0;
    let scene = compiled_entity(EntityType::Solid(Box::new(solid.clone())));
    assert_eq!(scene.fills.len(), 2, "the solid and its top face");
    assert!(scene.fills.iter().any(|fill| fill.triangles.iter().all(|p| (p.z - 2.0).abs() < 1e-9)));
    assert_eq!(scene.strokes.len(), 4, "an edge at each corner");
    let mut doc = doc();
    doc.add_entity(EntityType::Solid(Box::new(solid))).unwrap();
    let scene = compile(&doc, &shaded());
    assert!((fill_area(&scene) - (16.0 * 2.0 + 16.0 * 2.0)).abs() < 1e-9, "two faces and four walls, got {}", fill_area(&scene));

    // Text in a stroke font: every stroke has its copy.
    let flat = compiled_entity(EntityType::Text(Box::new(Text::with_value("L", Vector3::ZERO).with_height(10.0))));
    let mut text = Text::with_value("L", Vector3::ZERO).with_height(10.0);
    text.thickness = 2.0;
    let thick = compiled_entity(EntityType::Text(Box::new(text)));
    assert!(!flat.strokes.is_empty(), "the built-in font draws strokes");
    assert!(thick.strokes.len() >= flat.strokes.len() * 2, "{} strokes for {} flat ones", thick.strokes.len(), flat.strokes.len());
    assert_eq!(z_range(&thick), (0.0, 2.0));
}

// ─────────────────────────── 4. Proxy graphics ───────────────────────────

use crate::entities::{
    CheckedProxyGraphicRecord, CheckedProxyGraphics, ProxyGraphicCommand as Cmd, UnknownEntity,
};

fn proxy_scene_with(doc: &mut CadDocument, commands: Vec<Cmd>) -> Scene {
    let graphics = CheckedProxyGraphics {
        records: commands.into_iter().map(CheckedProxyGraphicRecord::Command).collect(),
    };
    let mut unknown = UnknownEntity::new("CUSTOM");
    unknown.common.graphic_data = Some(graphics.encode_checked().unwrap());
    doc.add_entity(EntityType::Unknown(Box::new(unknown))).unwrap();
    compile(doc, &CompileOptions::default())
}

fn proxy_scene(commands: Vec<Cmd>) -> Scene {
    proxy_scene_with(&mut doc(), commands)
}

/// Every stroke point lies on the circle about `center` with `radius`.
fn on_circle(scene: &Scene, center: Vector3, radius: f64) -> bool {
    !scene.strokes.is_empty()
        && scene
            .strokes
            .iter()
            .flat_map(|stroke| &stroke.points)
            .all(|p| ((*p - center).length() - radius).abs() < 1e-6)
}

#[test]
fn proxy_circles_and_arcs_are_drawn() {
    let z = Vector3::new(0.0, 0.0, 1.0);
    let scene = proxy_scene(vec![Cmd::Circle { center: Vector3::new(5.0, 5.0, 0.0), radius: 2.0, normal: z }]);
    assert!(on_circle(&scene, Vector3::new(5.0, 5.0, 0.0), 2.0));
    assert!(scene.strokes[0].curves.len() == 1, "a circle is an analytic curve");
    assert!(scene.skipped.is_empty() && scene.fallbacks.is_empty());

    let scene = proxy_scene(vec![Cmd::Circle3([
        Vector3::new(1.0, 0.0, 0.0),
        Vector3::new(0.0, 1.0, 0.0),
        Vector3::new(-1.0, 0.0, 0.0),
    ])]);
    assert!(on_circle(&scene, Vector3::ZERO, 1.0));

    // A quarter arc from +x, counter-clockwise about z.
    let arc = |arc_type: i32| Cmd::CircularArc {
        center: Vector3::ZERO,
        radius: 3.0,
        normal: z,
        start_direction: Vector3::new(1.0, 0.0, 0.0),
        sweep_angle: std::f64::consts::FRAC_PI_2,
        arc_type,
    };
    let scene = proxy_scene(vec![arc(0)]);
    assert!(on_circle(&scene, Vector3::ZERO, 3.0));
    assert!(reaches(&scene, 3.0, 0.0) && scene.strokes.iter().flat_map(|s| &s.points).all(|p| p.x >= -1e-9 && p.y >= -1e-9));
    // A sector has its two radii, a chord arc its chord.
    assert!(proxy_scene(vec![arc(1)]).strokes.iter().any(|s| s.points.iter().any(|p| p.length() < 1e-9)));
    let chord = proxy_scene(vec![arc(2)]);
    assert!(chord.strokes.iter().any(|s| s.curves.is_empty() && s.points.len() == 2 && (s.points[1] - s.points[0]).length() > 4.0));

    let scene = proxy_scene(vec![Cmd::CircularArc3 {
        points: [Vector3::new(2.0, 0.0, 0.0), Vector3::new(0.0, 2.0, 0.0), Vector3::new(-2.0, 0.0, 0.0)],
        arc_type: 0,
    }]);
    assert!(on_circle(&scene, Vector3::ZERO, 2.0));
    assert!(scene.strokes.iter().flat_map(|s| &s.points).all(|p| p.y >= -1e-9), "the arc runs through its middle point");
}

#[test]
fn proxy_polygon_follows_the_fill_trait() {
    let ring = vec![
        Vector3::new(0.0, 0.0, 0.0),
        Vector3::new(4.0, 0.0, 0.0),
        Vector3::new(4.0, 4.0, 0.0),
        Vector3::new(0.0, 4.0, 0.0),
    ];
    let outlined = proxy_scene(vec![Cmd::Polygon(ring.clone())]);
    assert!(outlined.fills.is_empty());
    assert!(reaches(&outlined, 4.0, 4.0), "the outline");
    let first = outlined.strokes[0].points[0];
    let last = *outlined.strokes[0].points.last().unwrap();
    assert!((first - last).length() < 1e-9, "a polygon is closed");

    let filled = proxy_scene(vec![Cmd::Fill(true), Cmd::Polygon(ring.clone()), Cmd::Fill(false), Cmd::Polygon(ring)]);
    assert_eq!(filled.fills.len(), 1);
    assert!((fill_area(&filled) - 16.0).abs() < 1e-9);
    assert_eq!(filled.strokes.len(), 1, "only the second polygon is an outline");
}

#[test]
fn proxy_traits_apply_to_what_follows_them() {
    let line = |y: f64| Cmd::Polyline(vec![Vector3::new(0.0, y, 0.0), Vector3::new(1.0, y, 0.0)]);
    let mut doc = doc();
    let mut layer = crate::tables::Layer::new("Pipes");
    layer.color = Color::from_rgb(0, 255, 0);
    doc.layers.add(layer).unwrap();
    let index = doc.layers.iter().position(|layer| layer.name == "Pipes").unwrap() as u32;
    doc.header.lineweight_display = true;
    let scene = proxy_scene_with(
        &mut doc,
        vec![
            line(0.0),
            Cmd::ColorIndex(1),
            line(1.0),
            Cmd::EncodedColor(0xC200_0000 | 0x0010_2030),
            Cmd::LineWeight(50),
            line(2.0),
            Cmd::ColorIndex(256),
            Cmd::LayerIndex(index),
            line(3.0),
        ],
    );
    let at = |y: f64| {
        scene
            .strokes
            .iter()
            .find(|stroke| (stroke.points[0].y - y).abs() < 1e-9)
            .unwrap_or_else(|| panic!("no line at {y}"))
    };
    assert_eq!(at(1.0).style.rgb, [255, 0, 0], "ACI 1");
    assert_eq!(at(2.0).style.rgb, [0x10, 0x20, 0x30], "a true colour");
    assert!((at(2.0).style.lineweight_mm - 0.5).abs() < 1e-9, "lineweight 0.50");
    assert_eq!(at(3.0).style.layer, "Pipes");
    assert_eq!(at(3.0).style.rgb, [0, 255, 0], "by layer, of the layer set");
    assert_ne!(at(0.0).style.rgb, [255, 0, 0], "a trait does not reach back");
}

#[test]
fn proxy_transform_stack_places_what_is_inside_it() {
    let line = || Cmd::Polyline(vec![Vector3::ZERO, Vector3::new(1.0, 0.0, 0.0)]);
    let mut shift = [0.0; 16];
    for diagonal in 0..4 {
        shift[diagonal * 5] = 1.0;
    }
    shift[3] = 100.0; // row-major: x translation
    let scene = proxy_scene(vec![
        Cmd::PushTransform(shift),
        Cmd::PushTransform(shift),
        line(),
        Cmd::PopTransform,
        line(),
        Cmd::PopTransform,
        line(),
    ]);
    let starts: Vec<f64> = scene.strokes.iter().map(|stroke| stroke.points[0].x).collect();
    assert_eq!(starts, vec![200.0, 100.0, 0.0]);
}

#[test]
fn proxy_meshes_shells_lines_and_texts_are_drawn() {
    let grid: Vec<Vector3> = (0..2)
        .flat_map(|row| (0..3).map(move |column| Vector3::new(f64::from(column), f64::from(row), 0.0)))
        .collect();
    let mesh = proxy_scene(vec![Cmd::Mesh { rows: 2, columns: 3, vertices: grid, traits: Vec::new() }]);
    assert!(reaches(&mesh, 2.0, 1.0) && reaches(&mesh, 1.0, 0.0), "the mesh edges");

    let shell = |fill: bool| {
        proxy_scene(vec![
            Cmd::Fill(fill),
            Cmd::Shell {
                vertices: vec![
                    Vector3::new(0.0, 0.0, 0.0),
                    Vector3::new(2.0, 0.0, 0.0),
                    Vector3::new(2.0, 2.0, 0.0),
                    Vector3::new(0.0, 2.0, 0.0),
                ],
                face_list: vec![4, 0, 1, 2, 3],
                traits: Vec::new(),
            },
        ])
    };
    assert!((fill_area(&shell(true)) - 4.0).abs() < 1e-9, "a filled shell face");
    let open = shell(false);
    assert!(open.fills.is_empty() && reaches(&open, 2.0, 2.0), "the edges of an unfilled shell");

    let lines = proxy_scene(vec![
        Cmd::XLine([Vector3::ZERO, Vector3::new(1.0, 0.0, 0.0)]),
        Cmd::Ray([Vector3::new(0.0, 5.0, 0.0), Vector3::new(0.0, 6.0, 0.0)]),
    ]);
    let reach = |stroke: &super::Stroke| (stroke.points[stroke.points.len() - 1] - stroke.points[0]).length();
    assert_eq!(lines.strokes.len(), 2);
    assert!(lines.strokes.iter().all(|stroke| reach(stroke) > 100.0), "infinite lines reach far");
    assert!(lines.strokes[1].points.iter().all(|p| p.y >= 5.0 - 1e-9), "a ray starts at its base");

    let text = |command: Cmd| {
        let scene = proxy_scene(vec![command]);
        scene.strokes.len() + scene.glyphs.len()
    };
    let styled = Cmd::StyledUnicodeText(Box::new(crate::entities::ProxyStyledUnicodeText {
        position: Vector3::new(1.0, 1.0, 0.0),
        normal: Vector3::new(0.0, 0.0, 1.0),
        direction: Vector3::new(1.0, 0.0, 0.0),
        text: "AB".to_string(),
        declared_length: 2,
        processing_mode: 0,
        height: 2.0,
        width_factor: 1.0,
        oblique_angle: 0.0,
        tracking: 1.0,
        text_flags: [false; 5],
        bold: false,
        italic: false,
        charset: 0,
        pitch_family: 0,
        family: String::new(),
        font_file: "txt".to_string(),
        big_font_file: String::new(),
    }));
    assert!(text(styled) > 0, "styled text draws nothing");
    let legacy = Cmd::LegacyText(Box::new(crate::entities::ProxyLegacyText {
        position: Vector3::new(1.0, 1.0, 0.0),
        normal: Vector3::new(0.0, 0.0, 1.0),
        direction: Vector3::new(1.0, 0.0, 0.0),
        text: b"AB".to_vec(),
        height: 2.0,
        width_factor: 1.0,
        oblique_angle: 0.0,
        styling: None,
    }));
    assert!(text(legacy) > 0, "legacy text draws nothing");
}

/// A record the decoder keeps as bytes (a clip boundary, an unknown type)
/// is not drawn: the entity is listed as approximated, once.
#[test]
fn proxy_records_that_are_not_drawn_are_reported_once() {
    let graphics = CheckedProxyGraphics {
        records: vec![
            CheckedProxyGraphicRecord::Unknown { record_type: 99, data: vec![0; 8] },
            CheckedProxyGraphicRecord::Unknown { record_type: 99, data: vec![0; 8] },
            CheckedProxyGraphicRecord::Command(Cmd::Polyline(vec![Vector3::ZERO, Vector3::new(1.0, 0.0, 0.0)])),
        ],
    };
    let mut unknown = UnknownEntity::new("CUSTOM");
    unknown.common.graphic_data = Some(graphics.encode_checked().unwrap());
    let mut doc = doc();
    doc.add_entity(EntityType::Unknown(Box::new(unknown))).unwrap();
    let scene = compile(&doc, &CompileOptions::default());
    assert_eq!(scene.strokes.len(), 1);
    assert_eq!(scene.fallbacks.len(), 1);
    assert!(scene.skipped.is_empty());
}

// ──────────────── 5. Images, wipeouts, OLE frames, underlays ────────────────

use crate::entities::{RasterImage, Wipeout};
use crate::objects::{ObjectType, RasterVariables};

/// A 2 x 2 BMP (red, green / blue, white) in a folder of its own.
#[cfg(feature = "render")]
fn image_dir(test: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("acadrust-fill-{test}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let mut bytes = vec![0u8; 54 + 16];
    bytes[0..2].copy_from_slice(b"BM");
    bytes[2..6].copy_from_slice(&70u32.to_le_bytes());
    bytes[10..14].copy_from_slice(&54u32.to_le_bytes());
    bytes[14..18].copy_from_slice(&40u32.to_le_bytes());
    bytes[18..22].copy_from_slice(&2u32.to_le_bytes());
    bytes[22..26].copy_from_slice(&2u32.to_le_bytes());
    bytes[26..28].copy_from_slice(&1u16.to_le_bytes());
    bytes[28..30].copy_from_slice(&24u16.to_le_bytes());
    // Bottom row first, BGR, rows padded to four bytes.
    bytes[54..60].copy_from_slice(&[255, 0, 0, 255, 255, 255]);
    bytes[62..68].copy_from_slice(&[0, 0, 255, 0, 255, 0]);
    std::fs::write(dir.join("swatch.bmp"), &bytes).unwrap();
    dir
}

fn with_images(dir: &std::path::Path) -> CompileOptions {
    let mut options = CompileOptions::default();
    options.resource_dirs.push(dir.to_path_buf());
    options
}

fn set_image_frame(doc: &mut CadDocument, mode: i16) {
    let mut settings = RasterVariables::new();
    settings.handle = doc.allocate_handle();
    settings.display_image_frame = mode;
    doc.objects.insert(settings.handle, ObjectType::RasterVariables(settings));
}

#[cfg(feature = "render")]
fn swatch() -> RasterImage {
    RasterImage::with_size("swatch.bmp", Vector3::ZERO, 2.0, 2.0, 8.0, 8.0)
}

/// Whether a closed stroke runs through all of `corners`.
fn has_frame(scene: &Scene, corners: &[(f64, f64)]) -> bool {
    scene.strokes.iter().any(|stroke| {
        corners
            .iter()
            .all(|(x, y)| stroke.points.iter().any(|p| (p.x - x).abs() < 1e-9 && (p.y - y).abs() < 1e-9))
    })
}

#[cfg(feature = "render")]
const SWATCH_CORNERS: [(f64, f64); 4] = [(0.0, 0.0), (8.0, 0.0), (8.0, 8.0), (0.0, 8.0)];

/// IMAGEFRAME: 0 hides the frame, 1 shows and plots it, 2 shows it on
/// screen only.
#[cfg(feature = "render")]
#[test]
fn image_frame_follows_imageframe_in_model_space_and_on_a_sheet() {
    let dir = image_dir("frame");
    for (mode, model, sheet) in [(0, false, false), (1, true, true), (2, true, false)] {
        let mut doc = doc();
        set_image_frame(&mut doc, mode);
        doc.add_entity(EntityType::RasterImage(Box::new(swatch()))).unwrap();
        doc.add_entity_to_layout(EntityType::RasterImage(Box::new(swatch())), "Layout1").unwrap();
        let scene = compile(&doc, &with_images(&dir));
        assert_eq!(scene.pictures.len(), 1, "IMAGEFRAME {mode}: the picture");
        assert_eq!(has_frame(&scene, &SWATCH_CORNERS), model, "IMAGEFRAME {mode} in model space");
        let mut options = with_images(&dir);
        options.space = DisplaySpace::Layout("Layout1".to_string());
        let scene = compile(&doc, &options);
        assert_eq!(has_frame(&scene, &SWATCH_CORNERS), sheet, "IMAGEFRAME {mode} on a sheet");
    }
    std::fs::remove_dir_all(dir).unwrap();
}

/// "Show image" off leaves the frame; clipping cuts the picture and the
/// frame follows the clip boundary; an inverted clip keeps the outside.
#[cfg(feature = "render")]
#[test]
fn image_display_flags_and_clipping() {
    use crate::entities::{ClipBoundary, ClipMode, ImageDisplayFlags};
    let dir = image_dir("flags");
    let compiled = |image: RasterImage| {
        let mut doc = doc();
        doc.add_entity(EntityType::RasterImage(Box::new(image))).unwrap();
        compile(&doc, &with_images(&dir))
    };
    let mut hidden = swatch();
    hidden.flags.remove(ImageDisplayFlags::SHOW_IMAGE);
    let scene = compiled(hidden);
    assert!(scene.pictures.is_empty(), "show image is off");
    assert!(has_frame(&scene, &SWATCH_CORNERS), "the frame of a hidden image stays");

    let picture_area = |scene: &Scene| triangle_area(&scene.pictures[0].triangles);
    assert!((picture_area(&compiled(swatch())) - 64.0).abs() < 1e-9);

    // A triangle over the lower left half, in pixels from the top left.
    let mut clipped = swatch();
    clipped.clipping_enabled = true;
    clipped.clip_boundary =
        ClipBoundary::polygonal(vec![Vector2::new(-0.5, -0.5), Vector2::new(1.5, 1.5), Vector2::new(-0.5, 1.5)]);
    let scene = compiled(clipped.clone());
    assert!((picture_area(&scene) - 32.0).abs() < 1e-9, "the clipped picture");
    assert!(has_frame(&scene, &[(0.0, 0.0), (8.0, 0.0), (0.0, 8.0)]), "the frame follows the clip");
    assert!(!has_frame(&scene, &[(8.0, 8.0)]), "the frame still runs round the whole image");

    let mut inverted = clipped.clone();
    inverted.clip_boundary.clip_mode = ClipMode::Inside;
    assert!((picture_area(&compiled(inverted)) - 32.0).abs() < 1e-9, "the inverted clip keeps the other half");

    // "Use clipping" off shows the whole image again.
    let mut unused = clipped;
    unused.flags.remove(ImageDisplayFlags::USE_CLIPPING_BOUNDARY);
    assert!((picture_area(&compiled(unused)) - 64.0).abs() < 1e-9);

    // Transparency: off, every pixel is opaque; fade lowers the opacity.
    let mut faded = swatch();
    faded.fade = 40;
    let scene = compiled(faded);
    assert!((scene.pictures[0].opacity - 0.6).abs() < 1e-6);
    assert!(scene.pictures[0].rgba.as_chunks::<4>().0.iter().all(|pixel| pixel[3] == 255));
    std::fs::remove_dir_all(dir).unwrap();
}

/// An image whose file is not found shows its frame and the file name in
/// it, in the Standard text style.
#[test]
fn missing_image_shows_its_frame_and_file_name() {
    let mut doc = doc();
    let image = RasterImage::with_size("C:\\photos\\site plan.png", Vector3::ZERO, 2.0, 2.0, 80.0, 40.0);
    doc.add_entity(EntityType::RasterImage(Box::new(image))).unwrap();
    let scene = compile(&doc, &CompileOptions::default());
    assert!(scene.pictures.is_empty());
    assert!(has_frame(&scene, &[(0.0, 0.0), (80.0, 0.0), (80.0, 40.0), (0.0, 40.0)]));
    let text: Vec<&super::Stroke> = scene
        .strokes
        .iter()
        .filter(|stroke| !stroke.points.iter().any(|p| p.x.abs() < 1e-9 || (p.x - 80.0).abs() < 1e-9))
        .collect();
    assert!(text.len() + scene.glyphs.len() > 0, "no file name is drawn");
    assert!(
        text.iter().flat_map(|stroke| &stroke.points).all(|p| p.x > 0.0 && p.x < 80.0 && p.y > 0.0 && p.y < 40.0),
        "the file name stays inside the frame"
    );
    assert!(scene.skipped.iter().any(|entry| entry.reason.contains("was not found")));
    // Hidden on a plotted sheet when the frame is not plotted.
    let mut plotted = doc;
    set_image_frame(&mut plotted, 2);
    let image = RasterImage::with_size("missing.png", Vector3::ZERO, 2.0, 2.0, 80.0, 40.0);
    plotted.add_entity_to_layout(EntityType::RasterImage(Box::new(image)), "Layout1").unwrap();
    let options = CompileOptions { space: DisplaySpace::Layout("Layout1".to_string()), ..CompileOptions::default() };
    assert!(compile(&plotted, &options).strokes.is_empty());
}

/// WIPEOUTFRAME: as IMAGEFRAME. The frame follows the wipeout's polygon.
#[test]
fn wipeout_frame_follows_wipeoutframe() {
    let triangle = [Vector2::new(0.0, 0.0), Vector2::new(10.0, 0.0), Vector2::new(0.0, 10.0)];
    let corners = [(0.0, 0.0), (10.0, 0.0), (0.0, 10.0)];
    for (mode, model, sheet) in [(0, false, false), (1, true, true), (2, true, false)] {
        let mut doc = doc();
        doc.set_wipeout_frame(mode);
        doc.add_entity(EntityType::Wipeout(Box::new(Wipeout::polygonal(&triangle, 0.0)))).unwrap();
        doc.add_entity_to_layout(EntityType::Wipeout(Box::new(Wipeout::polygonal(&triangle, 0.0))), "Layout1").unwrap();
        let scene = compile(&doc, &CompileOptions::default());
        assert_eq!(scene.fills.len(), 1, "the mask");
        assert!(scene.fills[0].background);
        assert!((fill_area(&scene) - 50.0).abs() < 1e-9);
        assert_eq!(has_frame(&scene, &corners), model, "WIPEOUTFRAME {mode} in model space");
        let options = CompileOptions { space: DisplaySpace::Layout("Layout1".to_string()), ..CompileOptions::default() };
        let scene = compile(&doc, &options);
        assert_eq!(has_frame(&scene, &corners), sheet, "WIPEOUTFRAME {mode} on a sheet");
        assert_eq!(scene.fills.len(), 1, "a hidden frame keeps the mask");
    }
    // Without the setting AutoCAD shows the frame.
    let mut doc = doc();
    doc.add_entity(EntityType::Wipeout(Box::new(Wipeout::rectangular(Vector3::ZERO, 4.0, 2.0)))).unwrap();
    assert!(has_frame(&compile(&doc, &CompileOptions::default()), &[(0.0, 0.0), (4.0, 0.0), (4.0, 2.0), (0.0, 2.0)]));
}

/// OLEFRAME: 0 no frame, 1 shown and plotted, 2 (the default) shown on
/// screen only.
#[test]
fn ole_frame_follows_oleframe() {
    let corners = [(0.0, 0.0), (6.0, 0.0), (6.0, 4.0), (0.0, 4.0)];
    let ole = || {
        let mut ole = crate::entities::Ole2Frame::new();
        ole.upper_left_corner = Vector3::new(0.0, 4.0, 0.0);
        ole.lower_right_corner = Vector3::new(6.0, 0.0, 0.0);
        EntityType::Ole2Frame(Box::new(ole))
    };
    for (mode, model, sheet) in [(Some("0"), false, false), (Some("1"), true, true), (Some("2"), true, false), (None, true, false)] {
        let mut doc = doc();
        if let Some(mode) = mode {
            assert!(doc.set_drawing_variable("OLEFRAME", mode));
        }
        doc.add_entity(ole()).unwrap();
        doc.add_entity_to_layout(ole(), "Layout1").unwrap();
        assert_eq!(has_frame(&compile(&doc, &CompileOptions::default()), &corners), model, "OLEFRAME {mode:?} in model space");
        let options = CompileOptions { space: DisplaySpace::Layout("Layout1".to_string()), ..CompileOptions::default() };
        assert_eq!(has_frame(&compile(&doc, &options), &corners), sheet, "OLEFRAME {mode:?} on a sheet");
    }
}

use crate::entities::{Underlay, UnderlayDefinition, UnderlayDisplayFlags};

/// A document with a PDF underlay of a one-page file, 200 by 100 points,
/// holding `content`; the folder to find it in is returned with it. The
/// underlay is scaled by 72, so that a point of the page is a drawing unit.
fn pdf_underlay(test: &str, content: &[u8], edit: impl FnOnce(&mut Underlay)) -> (CadDocument, CompileOptions, std::path::PathBuf) {
    let dir = std::env::temp_dir().join(format!("acadrust-fill-pdf-{test}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("sheet.pdf"), super::pdf_page::tests::one_page(content, "", |_| {})).unwrap();
    let mut doc = doc();
    let mut definition = UnderlayDefinition::pdf("sheet.pdf", "1");
    definition.handle = doc.allocate_handle();
    let handle = definition.handle;
    doc.objects.insert(handle, ObjectType::UnderlayDefinition(definition));
    let mut underlay = Underlay::pdf();
    underlay.definition_handle = handle;
    underlay.x_scale = 72.0;
    underlay.y_scale = 72.0;
    edit(&mut underlay);
    doc.add_entity(EntityType::Underlay(Box::new(underlay))).unwrap();
    let options = with_images(&dir);
    (doc, options, dir)
}

const PAGE: [(f64, f64); 4] = [(0.0, 0.0), (200.0, 0.0), (200.0, 100.0), (0.0, 100.0)];

/// Whether the page of a PDF underlay is drawn by the interpreter of the
/// `pdf-underlay` feature: it draws the text the built-in reader reports.
const PDF_TEXT_DRAWN: bool =
    cfg!(all(feature = "pdf-underlay", not(target_arch = "wasm32"), panic = "unwind"));

/// The colours and widths of the page reach the scene; text is not drawn
/// and makes the underlay an approximation, listed once. With the
/// `pdf-underlay` feature the text is drawn (in the fill colour, at the
/// size of one point a text without a font gets) and nothing is listed.
#[test]
fn pdf_underlay_keeps_page_colours_widths_and_reports_text() {
    let content = b"1 0 0 RG 2 w 10 10 m 40 10 l S 0 0 1 rg 50 50 20 10 re f BT (label) Tj ET";
    let (doc, options, dir) = pdf_underlay("colours", content, |_| {});
    let scene = compile(&doc, &options);
    let line = scene.strokes.iter().find(|stroke| stroke.points.len() == 2).expect("the page line");
    assert_eq!(line.style.rgb, [255, 0, 0]);
    assert!((line.style.lineweight_mm - 2.0 * 25.4 / 72.0).abs() < 1e-9);
    assert!(!line.style.cosmetic);
    assert_eq!(scene.fills[0].style.rgb, [0, 0, 255]);
    assert!((triangle_area(&scene.fills[0].triangles) - 200.0).abs() < 1e-9);
    if PDF_TEXT_DRAWN {
        assert_eq!(scene.fills.len(), 6, "the rectangle and the five letters");
        assert!(scene.fallbacks.is_empty(), "the text of the page is drawn");
    } else {
        assert_eq!(scene.fills.len(), 1);
        assert_eq!(scene.fallbacks.len(), 1, "the text of the page is not drawn");
    }
    assert!(scene.skipped.is_empty());
    assert!(has_frame(&scene, &PAGE), "PDFFRAME is 1 without a setting");
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn pdf_underlay_frame_follows_pdfframe_and_frame() {
    let cases = [(Some(("PDFFRAME", "0")), false, false), (Some(("PDFFRAME", "2")), true, false), (Some(("FRAME", "0")), false, false), (None, true, true)];
    for (index, (setting, model, sheet)) in cases.into_iter().enumerate() {
        let (mut doc, mut options, dir) = pdf_underlay(&format!("frame{index}"), b"10 10 m 40 10 l S", |_| {});
        if let Some((name, value)) = setting {
            assert!(doc.set_drawing_variable(name, value));
        }
        assert_eq!(has_frame(&compile(&doc, &options), &PAGE), model, "{setting:?} in model space");
        let handle = *doc.objects.iter().find(|(_, object)| matches!(object, ObjectType::UnderlayDefinition(_))).unwrap().0;
        let mut underlay = Underlay::pdf();
        underlay.definition_handle = handle;
        underlay.x_scale = 72.0;
        underlay.y_scale = 72.0;
        doc.add_entity_to_layout(EntityType::Underlay(Box::new(underlay)), "Layout1").unwrap();
        options.space = DisplaySpace::Layout("Layout1".to_string());
        assert_eq!(has_frame(&compile(&doc, &options), &PAGE), sheet, "{setting:?} on a sheet");
        std::fs::remove_dir_all(dir).unwrap();
    }
}

/// A clip keeps the inside, an inverted clip the outside; the frame runs
/// along the clip boundary.
#[test]
fn pdf_underlay_clip_and_inverted_clip() {
    let content = b"0 50 m 200 50 l S 0 0 200 100 re f";
    let clip = |inverted: bool| {
        move |underlay: &mut Underlay| {
            underlay.flags |= UnderlayDisplayFlags::CLIPPING;
            // The boundary is in the underlay's own units: inches of the page.
            underlay.clip_boundary_vertices = [(50.0, 25.0), (150.0, 25.0), (150.0, 75.0), (50.0, 75.0)]
                .map(|(x, y)| Vector2::new(x / 72.0, y / 72.0))
                .to_vec();
            underlay.clip_inverted = inverted;
        }
    };
    let boundary = [(50.0, 25.0), (150.0, 25.0), (150.0, 75.0), (50.0, 75.0)];
    let line_length = |scene: &Scene| -> f64 {
        scene
            .strokes
            .iter()
            .filter(|stroke| stroke.points.iter().all(|p| (p.y - 50.0).abs() < 1e-9))
            .map(|stroke| (stroke.points[stroke.points.len() - 1] - stroke.points[0]).length())
            .sum()
    };
    let (doc, options, dir) = pdf_underlay("clip", content, clip(false));
    let scene = compile(&doc, &options);
    assert!((fill_area(&scene) - 5000.0).abs() < 1e-6, "inside: {}", fill_area(&scene));
    assert!((line_length(&scene) - 100.0).abs() < 1e-6);
    assert!(has_frame(&scene, &boundary) && !has_frame(&scene, &PAGE), "the frame follows the clip");
    std::fs::remove_dir_all(dir).unwrap();

    let (doc, options, dir) = pdf_underlay("inverted", content, clip(true));
    let scene = compile(&doc, &options);
    assert!((fill_area(&scene) - 15000.0).abs() < 1e-6, "outside: {}", fill_area(&scene));
    assert!((line_length(&scene) - 100.0).abs() < 1e-6, "the two ends of the line");
    assert!(!scene_covers(&scene, 100.0, 50.0) && scene_covers(&scene, 10.0, 50.0));
    assert!(has_frame(&scene, &boundary) && has_frame(&scene, &PAGE), "an inverted clip shows both outlines");
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn pdf_underlay_contrast_fade_monochrome_and_background_colours() {
    let content = b"1 0 0 RG 10 10 m 40 10 l S 0 G 10 20 m 40 20 l S";
    let style_at = |scene: &Scene, y: f64| {
        std::sync::Arc::clone(&scene.strokes.iter().find(|s| s.points.len() == 2 && (s.points[0].y - y).abs() < 1e-9).unwrap().style)
    };
    let (doc, options, dir) = pdf_underlay("fade", content, |underlay| {
        underlay.fade = 25;
        underlay.contrast = 50;
    });
    let scene = compile(&doc, &options);
    assert!((style_at(&scene, 10.0).opacity - 0.75).abs() < 1e-6, "fade 25");
    assert_eq!(style_at(&scene, 10.0).rgb, [192, 64, 64], "contrast 50 halves the way from middle gray");
    std::fs::remove_dir_all(dir).unwrap();

    let (doc, options, dir) = pdf_underlay("mono", content, |underlay| {
        underlay.contrast = 100;
        underlay.fade = 0;
        underlay.flags |= UnderlayDisplayFlags::MONOCHROME | UnderlayDisplayFlags::ADJUST_FOR_BACKGROUND;
    });
    let scene = compile(&doc, &options);
    let red = style_at(&scene, 10.0);
    assert!(red.rgb[0] == red.rgb[1] && red.rgb[1] == red.rgb[2], "monochrome: {:?}", red.rgb);
    assert!(!red.aci7);
    assert!(style_at(&scene, 20.0).aci7, "black takes the colour that shows on the background");
    std::fs::remove_dir_all(dir).unwrap();
}

// ───────────────────────────── MESH ─────────────────────────────

/// A MESH is drawn as its surface at its smoothness level, not as its cage.
#[test]
fn mesh_is_drawn_smoothed_at_its_subdivision_level() {
    use crate::entities::{Mesh, MeshFace};
    let cube = |level: i32| {
        let mut mesh = Mesh::new();
        mesh.vertices = (0..8)
            .map(|i| {
                let side = |bit: usize| if i >> bit & 1 == 1 { 1.0 } else { -1.0 };
                Vector3::new(side(0), side(1), side(2))
            })
            .collect();
        mesh.faces = [[0, 2, 3, 1], [4, 5, 7, 6], [0, 1, 5, 4], [2, 6, 7, 3], [0, 4, 6, 2], [1, 3, 7, 5]]
            .iter()
            .map(|face| MeshFace::new(face.to_vec()))
            .collect();
        mesh.subdivision_level = level;
        compiled_entity(EntityType::Mesh(Box::new(mesh)))
    };
    let reach = |scene: &Scene| {
        scene
            .strokes
            .iter()
            .flat_map(|stroke| &stroke.points)
            .map(|p| p.x.abs().max(p.y.abs()).max(p.z.abs()))
            .fold(0.0_f64, f64::max)
    };
    let cage = cube(0);
    assert!((reach(&cage) - 1.0).abs() < 1e-9, "level 0 is the cage");
    let smooth = cube(2);
    assert!(reach(&smooth) < 0.9, "the smoothed cube reaches {}", reach(&smooth));
    assert!(smooth.strokes.len() > cage.strokes.len() * 4, "the surface has more edges than the cage");
    // A level beyond AutoCAD's four is capped.
    assert_eq!(cube(40).strokes.len(), cube(4).strokes.len());
}

/// An underlay at scale 1 shows an inch of its page, 72 points, as one
/// drawing unit, whatever the units of the drawing: the frame of a page 200
/// by 100 points is 200/72 by 100/72, and a line of the page lies in it at
/// the same ratio.
#[test]
fn pdf_underlay_at_scale_one_shows_an_inch_of_the_page_as_a_unit() {
    let (mut doc, options, dir) = pdf_underlay("inch", b"72 36 m 144 36 l S", |underlay| {
        underlay.x_scale = 1.0;
        underlay.y_scale = 1.0;
        underlay.insertion_point = Vector3::new(5.0, 6.0, 0.0);
    });
    for units in [0, 1, 4] {
        doc.header.insertion_units = units;
        let scene = compile(&doc, &options);
        let line = scene.strokes.iter().find(|stroke| stroke.points.len() == 2).expect("the page line");
        assert!((line.points[0].x - 6.0).abs() < 1e-9 && (line.points[0].y - 6.5).abs() < 1e-9, "INSUNITS {units}: {:?}", line.points);
        assert!((line.points[1].x - 7.0).abs() < 1e-9, "INSUNITS {units}");
        let corner = scene.strokes.iter().flat_map(|stroke| stroke.points.iter()).fold((0.0_f64, 0.0_f64), |far, p| (far.0.max(p.x), far.1.max(p.y)));
        assert!((corner.0 - (5.0 + 200.0 / 72.0)).abs() < 1e-9 && (corner.1 - (6.0 + 100.0 / 72.0)).abs() < 1e-9, "INSUNITS {units}: {corner:?}");
    }
    std::fs::remove_dir_all(dir).unwrap();
}
