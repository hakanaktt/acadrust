//! The break a rebuilt dimension leaves in its line for text that sits on it:
//! where the line passes through the box of the text's ink, DIMGAP off it.
#![cfg(feature = "render")]

use acadrust::entities::{Dimension, DimensionAligned, EntityType};
use acadrust::render::{compile, CompileOptions};
use acadrust::tables::DimStyle;
use acadrust::types::Vector3;
use acadrust::CadDocument;

const GAP: f64 = 2.0;
const HALF_LINE: f64 = 200.0;

/// An aligned dimension whose line runs through the origin at `degrees`, text
/// 10 high at the origin. Gives the length of the break in the line, and the
/// width and height of the text's ink.
fn measure(degrees: f64, text: &str, edit: impl FnOnce(&mut DimStyle)) -> (f64, f64, f64) {
    let mut doc = CadDocument::new();
    let mut style = DimStyle::new("T");
    style.dimtxt = 10.0;
    style.dimgap = GAP;
    style.dimtad = 0;
    style.dimtih = true;
    style.dimasz = 4.0;
    style.dimse1 = true;
    style.dimse2 = true;
    edit(&mut style);
    doc.dim_styles.add(style).unwrap();
    let (sin, cos) = degrees.to_radians().sin_cos();
    let along = Vector3::new(cos, sin, 0.0);
    let across = Vector3::new(-sin, cos, 0.0);
    let mut d = DimensionAligned::new(
        along * -HALF_LINE - across * 100.0,
        along * HALF_LINE - across * 100.0,
    );
    d.definition_point = along * HALF_LINE;
    d.base.definition_point = d.definition_point;
    d.base.style_name = "T".into();
    d.base.set_text_override(Some(text.into()));
    doc.add_entity(EntityType::Dimension(Box::new(Dimension::Aligned(d))))
        .unwrap();
    let scene = compile(&doc, &CompileOptions::default());

    // Strokes lying along the line, out to its ends, are the line; the rest
    // are letters.
    let mut ends: Vec<f64> = Vec::new();
    let mut ink = [f64::MAX, f64::MAX, f64::MIN, f64::MIN];
    for stroke in &scene.strokes {
        let points: Vec<(f64, f64)> = stroke.points.iter().map(|p| (p.x, p.y)).collect();
        let on_line = points.iter().all(|(x, y)| (y * cos - x * sin).abs() < 1e-3)
            && points.iter().any(|(x, y)| (x * cos + y * sin).abs() > HALF_LINE - 4.1);
        if on_line {
            ends.extend(points.iter().map(|(x, y)| x * cos + y * sin));
        } else {
            for (x, y) in points {
                ink = [ink[0].min(x), ink[1].min(y), ink[2].max(x), ink[3].max(y)];
            }
        }
    }
    let before = ends.iter().copied().filter(|t| *t <= 1e-6).fold(f64::MIN, f64::max);
    let after = ends.iter().copied().filter(|t| *t >= -1e-6).fold(f64::MAX, f64::min);
    (after - before, ink[2] - ink[0], ink[3] - ink[1])
}

fn close(got: f64, want: f64) {
    assert!((got - want).abs() < 0.2, "break {got}, expected {want}");
}

#[test]
fn horizontal_text_on_a_horizontal_line() {
    let (gap, width, _) = measure(0.0, "120.00", |_| {});
    close(gap, width + 2.0 * GAP);
}

#[test]
fn a_narrower_text_breaks_less() {
    let (gap, width, _) = measure(0.0, "11", |_| {});
    close(gap, width + 2.0 * GAP);
}

#[test]
fn text_turned_with_its_line() {
    let (_, width, _) = measure(0.0, "120.00", |_| {});
    let (gap, _, _) = measure(30.0, "120.00", |s| s.dimtih = false);
    close(gap, width + 2.0 * GAP);
}

#[test]
fn a_steep_line_leaves_by_the_top_and_bottom_of_the_text() {
    for degrees in [45.0_f64, 60.0, 90.0] {
        let (gap, _, height) = measure(degrees, "120.00", |_| {});
        close(gap, (height + 2.0 * GAP) / degrees.to_radians().sin());
    }
}

#[test]
fn a_shallow_line_leaves_by_the_sides_of_the_text() {
    let (gap, width, _) = measure(10.0, "120.00", |_| {});
    close(gap, (width + 2.0 * GAP) / 10.0_f64.to_radians().cos());
}

#[test]
fn text_above_the_line_does_not_break_it() {
    let (gap, _, _) = measure(0.0, "120.00", |s| s.dimtad = 1);
    close(gap, 0.0);
}

#[test]
fn horizontal_text_that_dimtad_cannot_lift_breaks_the_line() {
    let (gap, _, height) = measure(60.0, "120.00", |s| s.dimtad = 1);
    close(gap, (height + 2.0 * GAP) / 60.0_f64.to_radians().sin());
}

#[test]
fn split_text_beside_the_line_does_not_break_it() {
    let (gap, _, _) = measure(0.0, "120.00\\X34", |s| s.dimtad = 1);
    close(gap, 0.0);
}

#[test]
fn split_text_centred_on_the_line_breaks_it_for_its_width() {
    let (gap, width, _) = measure(0.0, "120.00\\X34", |_| {});
    close(gap, width + 2.0 * GAP);
}
