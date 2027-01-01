//! A polyline with width keeps its linetype: the band is cut into dashes and
//! the linetype's text is drawn in the gaps, where a thin polyline has it.
#![cfg(feature = "render")]

use acadrust::entities::{EntityType, LwPolyline, Polyline2D, Vertex2D};
use acadrust::render::{compile, CompileOptions, Scene};
use acadrust::tables::{LineType, LineTypeComplexContent, LineTypeComplexData, LineTypeElement};
use acadrust::types::{Vector2, Vector3};
use acadrust::CadDocument;

const POINTS: [(f64, f64); 3] = [(0.0, 0.0), (47.0, 0.0), (47.0, 33.0)];

fn document() -> CadDocument {
    let mut doc = CadDocument::new();
    // Each text is drawn as its box, so no font file is needed.
    doc.header.quick_text_mode = true;
    let mut gap = LineTypeElement::space(4.0);
    gap.complex = Some(LineTypeComplexData {
        content: LineTypeComplexContent::Text {
            text: "W".to_string(),
        },
        scale: 1.0,
        ..LineTypeComplexData::default()
    });
    let mut linetype = LineType::new("MAIN");
    linetype.elements = vec![LineTypeElement::dash(6.0), gap];
    linetype.pattern_length = 10.0;
    doc.line_types.add(linetype).unwrap();
    doc
}

/// A polyline on `MAIN`: `bulge` on its first segment, each vertex's widths
/// from `widths`, and `constant` for the whole of it.
fn lw(bulge: f64, constant: f64, widths: &[(f64, f64)]) -> EntityType {
    let mut poly = LwPolyline::new();
    for (index, &(x, y)) in POINTS.iter().enumerate() {
        poly.add_point(Vector2::new(x, y));
        if let Some(&(start, end)) = widths.get(index) {
            poly.vertices[index].start_width = start;
            poly.vertices[index].end_width = end;
        }
    }
    poly.vertices[0].bulge = bulge;
    poly.constant_width = constant;
    poly.common.linetype = "MAIN".to_string();
    EntityType::LwPolyline(poly)
}

fn heavy(bulge: f64, width: f64) -> EntityType {
    let mut poly = Polyline2D::new();
    for &(x, y) in &POINTS {
        poly.add_vertex(Vertex2D::new(Vector3::new(x, y, 0.0)));
    }
    poly.vertices[0].bulge = bulge;
    poly.start_width = width;
    poly.end_width = width;
    poly.common.linetype = "MAIN".to_string();
    EntityType::Polyline2D(Box::new(poly))
}

fn scene(entity: EntityType, fill_mode: bool) -> Scene {
    let mut doc = document();
    doc.header.fill_mode = fill_mode;
    doc.add_entity(entity).unwrap();
    compile(&doc, &CompileOptions::default())
}

/// The strokes of the linetype's text: its boxes, not the dashes.
fn marks(scene: &Scene) -> Vec<Vec<Vector3>> {
    scene
        .strokes
        .iter()
        // With FILLMODE off the band outlines are also closed polylines.
        // A one-letter quick-text box has width 0.6 and height 1.
        .filter(|stroke| {
            let [a, b, c, _, end] = stroke.points.as_slice() else {
                return false;
            };
            stroke.curves.is_empty()
                && a == end
                && ((*b - *a).length() - 0.6).abs() < 1e-9
                && ((*c - *b).length() - 1.0).abs() < 1e-9
        })
        .map(|stroke| stroke.points.clone())
        .collect()
}

fn assert_same_marks(wide: &Scene, thin: &Scene) {
    let (wide, thin) = (marks(wide), marks(thin));
    assert!(thin.len() >= 5, "the thin polyline has {} marks", thin.len());
    assert_eq!(wide.len(), thin.len(), "number of marks");
    for (wide, thin) in wide.iter().zip(&thin) {
        assert_eq!(wide.len(), thin.len());
        for (a, b) in wide.iter().zip(thin) {
            assert!((*a - *b).length() < 1e-9, "{a:?} is not {b:?}");
        }
    }
}

fn covered(scene: &Scene, point: Vector3) -> bool {
    let cross = |a: Vector3, b: Vector3| (b.x - a.x) * (point.y - a.y) - (b.y - a.y) * (point.x - a.x);
    scene.fills.iter().any(|fill| {
        fill.triangles.as_chunks::<3>().0.iter().any(|t| {
            let sides = [cross(t[0], t[1]), cross(t[1], t[2]), cross(t[2], t[0])];
            sides.iter().all(|&side| side >= -1e-9) || sides.iter().all(|&side| side <= 1e-9)
        })
    })
}

#[test]
fn a_constant_width_keeps_the_text() {
    assert_same_marks(
        &scene(lw(0.0, 0.8, &[]), true),
        &scene(lw(0.0, 0.0, &[]), true),
    );
}

#[test]
fn vertex_widths_keep_the_text() {
    let thin = scene(lw(0.0, 0.0, &[]), true);
    let even = [(0.8, 0.8); 3];
    assert_same_marks(&scene(lw(0.0, 0.0, &even), true), &thin);
    let tapered = [(0.8, 1.5), (1.5, 0.4), (0.4, 0.4)];
    assert_same_marks(&scene(lw(0.0, 0.0, &tapered), true), &thin);
}

#[test]
fn a_bulge_keeps_the_text() {
    assert_same_marks(
        &scene(lw(0.4, 0.8, &[]), true),
        &scene(lw(0.4, 0.0, &[]), true),
    );
}

#[test]
fn a_heavy_polyline_keeps_the_text() {
    for bulge in [0.0, 0.4] {
        assert_same_marks(
            &scene(heavy(bulge, 0.8), true),
            &scene(heavy(bulge, 0.0), true),
        );
    }
}

#[test]
fn fill_mode_off_draws_the_text_once() {
    let thin = scene(lw(0.0, 0.0, &[]), false);
    assert_same_marks(&scene(lw(0.0, 0.8, &[]), false), &thin);
    assert_same_marks(&scene(heavy(0.0, 0.8), false), &scene(heavy(0.0, 0.0), false));
}

#[test]
fn the_band_is_cut_where_the_thin_polyline_has_gaps() {
    for (wide, thin) in [
        (lw(0.0, 0.8, &[]), lw(0.0, 0.0, &[])),
        (heavy(0.0, 0.8), heavy(0.0, 0.0)),
    ] {
        let wide = scene(wide, true);
        let thin = scene(thin, true);
        let dashes: Vec<_> = thin
            .strokes
            .iter()
            .filter(|stroke| stroke.points.len() == 2)
            .map(|stroke| (stroke.points[0], stroke.points[1]))
            .collect();
        assert!(dashes.len() >= 5);
        for &(start, end) in &dashes {
            assert!(covered(&wide, (start + end) * 0.5), "a dash at {start:?}");
        }
        for pair in dashes.windows(2) {
            let (end, next) = (pair[0].1, pair[1].0);
            if (next - end).length() > 1.0 {
                assert!(!covered(&wide, (end + next) * 0.5), "a gap at {end:?}");
            }
        }
    }
}

/// The band and the text are one entity's: one rank, in which a consumer draws
/// its fills before its strokes, so the text is not under the band.
#[test]
fn the_text_is_not_ranked_before_the_band() {
    let wide = scene(lw(0.0, 0.8, &[]), true);
    let band = wide.fills.iter().map(|fill| fill.order).max().unwrap();
    assert!(!wide.strokes.is_empty());
    assert!(wide.strokes.iter().all(|stroke| stroke.order >= band));
}

/// An arrow drawn as a polyline: its first segment has no width.
#[test]
fn a_first_segment_without_width_does_not_lose_the_rest() {
    let arrow = [(0.0, 0.0), (2.0, 0.0), (0.0, 0.0)];
    let wide = scene(lw(0.0, 0.0, &arrow), true);
    // The open 33-unit segment centres three periods. The second dash
    // runs from 8.5 to 14.5, followed by a gap from 14.5 to 18.5.
    assert!(covered(&wide, Vector3::new(47.5, 12.0, 0.0)));
    assert!(!covered(&wide, Vector3::new(47.0, 16.0, 0.0)));
}

/// An arrow drawn from its head: each dash is as wide as the polyline is at
/// its own place, not as wide as at the start.
#[test]
fn a_dash_takes_the_width_at_its_place() {
    let arrow = [(2.0, 0.0), (0.0, 0.0), (0.0, 0.0)];
    let wide = scene(lw(0.0, 0.0, &arrow), true);
    assert!(covered(&wide, Vector3::new(1.0, 0.8, 0.0)), "the head");
    assert!(covered(&wide, Vector3::new(23.0, 0.3, 0.0)), "a later dash");
    assert!(!covered(&wide, Vector3::new(23.0, 0.8, 0.0)), "too wide");
    assert!(!covered(&wide, Vector3::new(47.5, 6.0, 0.0)), "no width");
    assert!(!covered(&wide, Vector3::new(8.0, 0.3, 0.0)), "a gap");
}

/// The width goes on tapering inside one dash.
#[test]
fn a_heavy_polyline_tapers_along_a_dash() {
    let mut poly = Polyline2D::new();
    for &(x, y) in &POINTS {
        poly.add_vertex(Vertex2D::new(Vector3::new(x, y, 0.0)));
    }
    poly.vertices[0].start_width = 1.0;
    poly.vertices[0].end_width = 5.7;
    poly.common.linetype = "MAIN".to_string();
    let wide = scene(EntityType::Polyline2D(Box::new(poly)), true);
    // Both on the dash from 40 to 46, 5.1 and 5.5 wide there.
    assert!(covered(&wide, Vector3::new(45.0, 2.65, 0.0)));
    assert!(!covered(&wide, Vector3::new(41.0, 2.65, 0.0)));
}
