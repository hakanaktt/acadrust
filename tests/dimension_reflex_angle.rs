//! The value of a three-point angular dimension on each side of its rays: the
//! arc location tells whether the angle or the rest of the turn is measured.

use acadrust::entities::{Dimension, DimensionAngular3Pt};
use acadrust::types::Vector3;

fn at(degrees: f64, radius: f64) -> Vector3 {
    let (sin, cos) = degrees.to_radians().sin_cos();
    Vector3::new(4.0 + radius * cos, -2.0 + radius * sin, 0.0)
}

fn measured(first: f64, second: f64, arc: f64) -> f64 {
    let mut dim = DimensionAngular3Pt::new(at(0.0, 0.0), at(first, 10.0), at(second, 7.0));
    dim.definition_point = at(arc, 12.0);
    let dim = Dimension::Angular3Pt(dim);
    assert!((dim.stored_measurement().to_degrees() - dim.measurement()).abs() < 1e-9);
    dim.measurement()
}

#[test]
fn the_arc_location_picks_the_angle_or_the_rest_of_the_turn() {
    for (first, second, arc, wanted) in [
        (20.0, 131.743, 70.0, 111.743),
        (20.0, 131.743, 250.0, 248.257),
        // Picked the other way round, the sides stay what they are.
        (131.743, 20.0, 70.0, 111.743),
        (131.743, 20.0, 250.0, 248.257),
        // Behind the vertex, between the lines the rays would go on as.
        (20.0, 131.743, 160.0, 248.257),
        (0.0, 180.0, 90.0, 180.0),
        (0.0, 180.0, 270.0, 180.0),
        (350.0, 10.0, 0.0, 20.0),
        (350.0, 10.0, 180.0, 340.0),
    ] {
        let value = measured(first, second, arc);
        assert!((value - wanted).abs() < 1e-9, "{first} to {second} at {arc}: {value}, not {wanted}");
    }
}

/// On a plane seen from below the turn runs the other way, the value stays.
#[test]
fn a_reflex_angle_with_a_normal_pointing_down() {
    let mut dim = DimensionAngular3Pt::new(at(0.0, 0.0), at(20.0, 10.0), at(131.743, 7.0));
    dim.base.normal = Vector3::new(0.0, 0.0, -1.0);
    dim.definition_point = at(250.0, 12.0);
    assert!((dim.measurement_degrees() - 248.257).abs() < 1e-9);
}

#[test]
fn oblique_collinear_rays_do_not_wrap_to_a_full_turn() {
    for deg in [37.0, 123.4, 217.3, 311.7] {
        for delta in [0.0, -1e-13, 1e-13] {
            let mut dim = DimensionAngular3Pt::new(
                at(0.0, 0.0),
                at(deg, 10.0),
                at(deg + delta, 25.0),
            );
            dim.definition_point = at(deg + 180.0, 40.0);
            let got = dim.measurement_radians();
            assert!(
                got < 1e-6,
                "collinear at {deg}+{delta}: expected ~0, got {} deg",
                got.to_degrees()
            );
        }
    }
}

#[test]
fn arc_point_on_first_ray_does_not_flip_to_reflex() {
    for (first, second) in [(37.0, 38.0), (37.0, 127.0), (217.3, 247.3)] {
        let expected = second - first;
        for delta in [0.0, -1e-13, 1e-13] {
            let value = measured(first, second, first + delta);
            assert!(
                (value - expected).abs() < 1e-9,
                "{first}/{second} arc at {first}+{delta}: {value}, not {expected}"
            );
        }
    }
}

#[test]
fn arc_point_on_second_ray_does_not_flip_to_reflex() {
    for (first, second) in [(37.0, 38.0), (37.0, 127.0), (217.3, 247.3)] {
        let expected = second - first;
        for delta in [0.0, -1e-13, 1e-13] {
            let value = measured(first, second, second + delta);
            assert!(
                (value - expected).abs() < 1e-9,
                "{first}/{second} arc at {second}+{delta}: {value}, not {expected}"
            );
        }
    }
}
