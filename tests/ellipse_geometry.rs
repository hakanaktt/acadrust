//! The box, flattened curve and computed DWG extents must describe the same
//! part of the ellipse in world coordinates.

use std::f64::consts::{FRAC_PI_2, FRAC_PI_3, TAU};
use std::io::Cursor;

use acadrust::entities::{Ellipse, Entity, EntityType};
use acadrust::types::{DxfVersion, Vector3};
use acadrust::{CadDocument, DwgReader, DwgWriter};

#[track_caller]
fn close(actual: Vector3, expected: Vector3) {
    assert!(
        actual.distance(&expected) < 1e-10,
        "got {actual:?}, expected {expected:?}"
    );
}

#[test]
fn tilted_ellipse_has_extrema_along_all_three_world_axes() {
    let center = Vector3::new(1.0, -2.0, 7.0);
    let mut ellipse = Ellipse::from_center_axes(center, Vector3::new(3.0, 2.0, 2.0), 0.5);
    ellipse.normal = Vector3::new(0.0, -1.0, 1.0);
    // The minor axis is (-4, 3, 3) / (2 sqrt(2)).
    let yz = (41.0_f64 / 8.0).sqrt();
    let extent = Vector3::new(11.0_f64.sqrt(), yz, yz);
    let bounds = ellipse.bounding_box();
    close(bounds.min, center - extent);
    close(bounds.max, center + extent);
}

#[test]
fn partial_ellipse_includes_interior_extrema_only_on_its_sweep() {
    let mut ellipse = Ellipse::from_center_axes(Vector3::ZERO, Vector3::new(3.0, 4.0, 0.0), 0.5);
    ellipse.normal = -Vector3::UNIT_Z;
    ellipse.end_parameter = FRAC_PI_2;
    // X = 3 cos(t) + 2 sin(t) peaks between the endpoints. Y decreases throughout.
    let bounds = ellipse.bounding_box();
    close(bounds.min, Vector3::new(2.0, -1.5, 0.0));
    close(bounds.max, Vector3::new(13.0_f64.sqrt(), 4.0, 0.0));
}

// From 300 to 60 degrees in the XZ plane, passing through (14, 20, 30).
fn vertical_arc() -> Ellipse {
    let mut arc = Ellipse::from_center_axes(
        Vector3::new(10.0, 20.0, 30.0),
        Vector3::new(4.0, 0.0, 0.0),
        0.5,
    );
    arc.normal = -Vector3::UNIT_Y;
    arc.start_parameter = TAU - FRAC_PI_3;
    arc.end_parameter = FRAC_PI_3;
    arc
}

fn check_vertical_extents(min: Vector3, max: Vector3) {
    close(min, Vector3::new(12.0, 20.0, 30.0 - 3.0_f64.sqrt()));
    close(max, Vector3::new(14.0, 20.0, 30.0 + 3.0_f64.sqrt()));
}

#[test]
fn wrapped_and_unwrapped_parameters_give_the_same_tight_box() {
    for (start_shift, end_shift) in [(0.0, 0.0), (0.0, TAU), (TAU, 0.0), (3.0 * TAU, 0.0)] {
        let mut arc = vertical_arc();
        arc.start_parameter += start_shift;
        arc.end_parameter += end_shift;
        let bounds = arc.bounding_box();
        check_vertical_extents(bounds.min, bounds.max);
    }
}

#[test]
fn exchanging_the_ends_includes_the_other_side_of_the_ellipse() {
    let mut arc = vertical_arc();
    std::mem::swap(&mut arc.start_parameter, &mut arc.end_parameter);
    let bounds = arc.bounding_box();
    close(bounds.min, Vector3::new(6.0, 20.0, 28.0));
    close(bounds.max, Vector3::new(12.0, 20.0, 32.0));
}

#[test]
fn flatten_follows_the_arc_across_parameter_zero() {
    check_vertical_spline(vertical_arc());
}

#[test]
fn shifting_the_start_by_a_turn_keeps_the_flattened_arc_open() {
    let mut arc = vertical_arc();
    arc.start_parameter += TAU;
    check_vertical_spline(arc);
}

fn check_vertical_spline(arc: Ellipse) {
    let parts = EntityType::Ellipse(Box::new(arc)).flatten();
    let [EntityType::Spline(spline)] = &parts[..] else {
        panic!("expected a single spline");
    };
    assert!(!spline.flags.closed);
    let points = &spline.control_points;
    close(points[0], Vector3::new(12.0, 20.0, 30.0 - 3.0_f64.sqrt()));
    close(
        *points.last().unwrap(),
        Vector3::new(12.0, 20.0, 30.0 + 3.0_f64.sqrt()),
    );
    close(points[points.len() / 2], Vector3::new(14.0, 20.0, 30.0));
}

#[test]
fn coincident_parameters_and_whole_turns_keep_the_full_ellipse() {
    for (start, end) in [
        (-TAU, 0.0),
        (0.0, 0.0),
        (TAU, 0.0),
        (2.0 * TAU, 0.0),
        // The difference can be just short of a full turn after rounding.
        (11.0 * FRAC_PI_2, 7.0 * FRAC_PI_2),
    ] {
        let mut ellipse = vertical_arc();
        ellipse.start_parameter = start;
        ellipse.end_parameter = end;
        let bounds = ellipse.bounding_box();
        close(bounds.min, Vector3::new(6.0, 20.0, 28.0));
        close(bounds.max, Vector3::new(14.0, 20.0, 32.0));
        let parts = EntityType::Ellipse(Box::new(ellipse)).flatten();
        let [EntityType::Spline(spline)] = &parts[..] else {
            panic!("expected a single spline");
        };
        assert!(spline.flags.closed);
    }
}

fn rounded_dxf_ellipse() -> Ellipse {
    Ellipse {
        // Group 42 written to nine decimal places.
        end_parameter: "6.283185307".parse().unwrap(),
        ..Ellipse::new()
    }
}

#[test]
fn a_rounded_dxf_turn_closes_but_short_and_trimmed_arcs_stay_open() {
    let mut ellipse = rounded_dxf_ellipse();
    for (start, end, closed) in [
        (0.0, ellipse.end_parameter, true),
        (0.0, TAU - 2e-8, false),
        (0.0, 1e-9, false),
        (TAU - 1e-9, 0.0, false),
    ] {
        ellipse.start_parameter = start;
        ellipse.end_parameter = end;
        let parts = EntityType::Ellipse(Box::new(ellipse.clone())).flatten();
        let [EntityType::Spline(spline)] = &parts[..] else {
            panic!("expected a single spline");
        };
        assert_eq!(spline.flags.closed, closed, "from {start} to {end}");
    }
}

#[cfg(feature = "render-compile")]
fn scene_stroke(ellipse: Ellipse) -> acadrust::render::Stroke {
    use acadrust::render::{compile, CompileOptions};

    let mut doc = CadDocument::new();
    doc.add_entity(EntityType::Ellipse(Box::new(ellipse)))
        .unwrap();
    let mut scene = compile(&doc, &CompileOptions::default());
    assert_eq!(scene.strokes.len(), 1);
    scene.strokes.pop().unwrap()
}

#[cfg(feature = "render-compile")]
#[test]
fn a_rounded_dxf_turn_keeps_the_scene_curve_and_samples_closed() {
    use acadrust::render::Curve;

    let stroke = scene_stroke(rounded_dxf_ellipse());
    let [Curve::Elliptic { sweep, .. }] = &stroke.curves[..] else {
        panic!("expected a single ellipse");
    };
    assert_eq!(*sweep, TAU);
    assert_eq!(stroke.points.first(), stroke.points.last());
}

#[cfg(feature = "render-compile")]
#[test]
fn scene_curve_and_samples_follow_the_shifted_arc() {
    use acadrust::render::curve_bounds;

    let mut arc = vertical_arc();
    arc.start_parameter += TAU;
    let stroke = scene_stroke(arc);
    let [curve] = &stroke.curves[..] else {
        panic!("expected a single analytic curve");
    };
    let (min, max) = curve_bounds(curve);
    check_vertical_extents(min, max);
    close(stroke.points[0], min);
    close(
        *stroke.points.last().unwrap(),
        Vector3::new(min.x, min.y, max.z),
    );
    assert!(stroke.points.iter().all(|p| p.x >= 12.0 - 1e-10));
}

#[test]
fn new_dwg_takes_its_extents_from_the_vertical_arc() {
    for version in [DxfVersion::AC1015, DxfVersion::AC1032] {
        let mut doc = CadDocument::with_version(version);
        doc.add_entity(EntityType::Ellipse(Box::new(vertical_arc())))
            .unwrap();
        let bytes = DwgWriter::write_to_vec(&doc).unwrap();
        let back = DwgReader::from_stream(Cursor::new(bytes)).read().unwrap();
        check_vertical_extents(
            back.header.model_space_extents_min,
            back.header.model_space_extents_max,
        );
    }
}
