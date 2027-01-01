//! A dashed ellipse places its dashes by arc length. The arc length of an
//! elliptic piece must be measured from its own start parameter: the speed
//! along an ellipse changes with the parameter, so integrating from zero
//! instead gives the length of another piece of the same ellipse.
#![cfg(feature = "render")]

use acadrust::entities::{Ellipse, EntityType};
use acadrust::render::{compile, CompileOptions, Curve};
use acadrust::tables::{LineType, LineTypeElement};
use acadrust::types::Vector3;
use acadrust::CadDocument;

/// Dash 1, gap 1.
fn dashed_ellipse(start: f64, end: f64) -> CadDocument {
    let mut doc = CadDocument::new();
    let mut linetype = LineType::new("DASHED");
    linetype.elements = vec![LineTypeElement::dash(1.0), LineTypeElement::space(1.0)];
    linetype.pattern_length = 2.0;
    doc.line_types.add(linetype).unwrap();
    let mut ellipse = Ellipse::from_center_axes(Vector3::ZERO, Vector3::new(10.0, 0.0, 0.0), 0.3);
    ellipse.start_parameter = start;
    ellipse.end_parameter = end;
    ellipse.common.linetype = "DASHED".to_string();
    doc.add_entity(EntityType::Ellipse(Box::new(ellipse))).unwrap();
    doc
}

/// Arc length of `center + u cos t + v sin t` over `[start, start + sweep]`,
/// by Simpson's rule on many intervals.
fn arc_length(u: Vector3, v: Vector3, start: f64, sweep: f64) -> f64 {
    let speed = |t: f64| (u * -t.sin() + v * t.cos()).length();
    let steps = 20_000;
    let h = sweep / steps as f64;
    let mut acc = speed(start) + speed(start + sweep);
    for step in 1..steps {
        let weight = if step % 2 == 1 { 4.0 } else { 2.0 };
        acc += weight * speed(start + h * step as f64);
    }
    (acc * h / 3.0).abs()
}

fn dash_lengths(doc: &CadDocument) -> Vec<f64> {
    let scene = compile(doc, &CompileOptions::default());
    scene
        .strokes
        .iter()
        .filter(|stroke| !stroke.dot)
        .map(|stroke| {
            stroke
                .curves
                .iter()
                .map(|curve| match *curve {
                    Curve::Elliptic { u, v, start, sweep, .. } => arc_length(u, v, start, sweep),
                    ref other => panic!("dash left the ellipse: {other:?}"),
                })
                .sum()
        })
        .collect()
}

/// Every dash of a dashed ellipse arc from `start` to `end` has its length
/// measured on the ellipse itself. An open arc keeps the pattern's dash of 1
/// and starts and ends with a dash: half of one plus half of what the whole
/// repeats leave of the arc. The full ellipse has no ends: its dashes are
/// those of a whole number of repeats stretched to go round it.
fn assert_true_dashes(start: f64, end: f64) {
    let length = arc_length(
        Vector3::new(10.0, 0.0, 0.0),
        Vector3::new(0.0, 3.0, 0.0),
        start,
        end - start,
    );
    let expected = if end - start >= std::f64::consts::TAU - 1e-9 {
        let repeats = (length / 2.0).round();
        vec![length / repeats / 2.0; repeats as usize]
    } else {
        let repeats = (length / 2.0).floor();
        let mut dashes = vec![1.0; repeats as usize + 1];
        let end_dash = (length - repeats * 2.0) / 2.0 + 0.5;
        dashes[0] = end_dash;
        dashes[repeats as usize] = end_dash;
        dashes
    };
    let dashes = dash_lengths(&dashed_ellipse(start, end));
    assert_eq!(
        dashes.len(),
        expected.len(),
        "dashes on a curve {length} long"
    );
    for (index, (found, dash)) in dashes.iter().zip(&expected).enumerate() {
        assert!(
            (found - dash).abs() < 1e-4,
            "dash {index} is {found} long on the ellipse, expected {dash}"
        );
    }
}

#[test]
fn partial_ellipse_dashes_have_their_true_length() {
    assert_true_dashes(0.3, 2.0);
}

#[test]
fn partial_ellipse_across_the_major_axis_has_true_dashes() {
    assert_true_dashes(2.5, 4.4);
}

#[test]
fn full_ellipse_fits_its_dashes_on_its_true_perimeter() {
    assert_true_dashes(0.0, std::f64::consts::TAU);
}
