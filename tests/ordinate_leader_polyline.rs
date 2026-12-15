//! The leader an ordinate dimension draws from its feature to its leader end.
//!
//! The leader leaves the feature along the axis it reads across. When the end
//! is off that line it jogs once, two doglegs before the end, and comes back to
//! the same axis for the last dogleg, so the text stands on a straight leg.
//! When the end is on that line the leader is straight.

use acadrust::entities::DimensionOrdinate;
use acadrust::types::Vector3;

const DOGLEG: f64 = 5.0;
const EXTENSION_OFFSET: f64 = 0.625;

fn leader(feature: (f64, f64), end: (f64, f64), is_x: bool, ucs_degrees: f64) -> [Vector3; 4] {
    let mut dimension = DimensionOrdinate::new(
        Vector3::new(feature.0, feature.1, 0.0),
        Vector3::new(end.0, end.1, 0.0),
        is_x,
    );
    dimension.base.horizontal_direction = -ucs_degrees.to_radians();
    dimension.leader_polyline(DOGLEG, EXTENSION_OFFSET, None)
}

fn assert_points(actual: [Vector3; 4], expected: [(f64, f64); 4], what: &str) {
    let close = actual
        .iter()
        .zip(expected)
        .all(|(point, (x, y))| (point.x - x).abs() < 1.0e-9 && (point.y - y).abs() < 1.0e-9);
    let shown: Vec<_> = actual
        .iter()
        .map(|point| format!("({:.3}, {:.3})", point.x, point.y))
        .collect();
    assert!(
        close,
        "{what}: leader {}, expected {expected:?}",
        shown.join(" ")
    );
}

#[test]
fn x_ordinate_in_line_with_its_feature_is_straight() {
    assert_points(
        leader((10.0, 10.0), (10.0, -20.0), true, 0.0),
        [(10.0, 9.375), (10.0, -10.0), (10.0, -15.0), (10.0, -20.0)],
        "X ordinate in line",
    );
}

#[test]
fn y_ordinate_in_line_with_its_feature_is_straight() {
    assert_points(
        leader((70.0, 40.0), (100.0, 40.0), false, 0.0),
        [(70.625, 40.0), (90.0, 40.0), (95.0, 40.0), (100.0, 40.0)],
        "Y ordinate in line",
    );
}

#[test]
fn offset_x_ordinate_ends_on_a_leg_along_its_axis() {
    assert_points(
        leader((30.0, 10.0), (40.0, -20.0), true, 0.0),
        [(30.0, 9.375), (30.0, -10.0), (40.0, -15.0), (40.0, -20.0)],
        "X ordinate offset to the right",
    );
    assert_points(
        leader((50.0, 10.0), (48.0, -20.0), true, 0.0),
        [(50.0, 9.375), (50.0, -10.0), (48.0, -15.0), (48.0, -20.0)],
        "X ordinate offset to the left",
    );
}

#[test]
fn offset_y_ordinate_ends_on_a_leg_along_its_axis() {
    assert_points(
        leader((10.0, 30.0), (-20.0, 40.0), false, 0.0),
        [(9.375, 30.0), (-10.0, 30.0), (-15.0, 40.0), (-20.0, 40.0)],
        "Y ordinate offset upwards",
    );
}

#[test]
fn offset_ordinate_in_a_turned_ucs_ends_along_that_ucs() {
    // The same X ordinate as above, drawn in a UCS turned 30 degrees.
    let (sin, cos) = 30.0_f64.to_radians().sin_cos();
    let world = |x: f64, y: f64| (x * cos - y * sin, x * sin + y * cos);
    assert_points(
        leader(world(30.0, 10.0), world(40.0, -20.0), true, 30.0),
        [
            world(30.0, 9.375),
            world(30.0, -10.0),
            world(40.0, -15.0),
            world(40.0, -20.0),
        ],
        "X ordinate in UCS 30",
    );
}

#[test]
fn without_a_dogleg_the_leader_turns_square_at_the_end() {
    // Exploding an ordinate asks for no dogleg: one leg along the axis, then
    // one square across to the end, as before.
    let mut dimension = DimensionOrdinate::new(
        Vector3::new(30.0, 10.0, 0.0),
        Vector3::new(40.0, -20.0, 0.0),
        true,
    );
    dimension.base.horizontal_direction = 0.0;
    assert_points(
        dimension.leader_polyline(0.0, 0.0, None),
        [(30.0, 10.0), (30.0, -20.0), (40.0, -20.0), (40.0, -20.0)],
        "X ordinate without a dogleg",
    );
}
