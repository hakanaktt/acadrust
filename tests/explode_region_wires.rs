// EXPLODE of a REGION that carries its cached wires takes its curves from
// them. The type of a wire says what its points stand for: 1, the points
// joined by straight segments; 2, a circle through its three points; 3, an
// arc from the first point through the second to the third.

use acadrust::entities::solid3d::WireType;
use acadrust::entities::{EntityType, Region, Wire};
use acadrust::types::Vector3;
use std::f64::consts::FRAC_PI_2;

fn point(x: f64, y: f64, z: f64) -> Vector3 {
    Vector3::new(x, y, z)
}

/// The curves of a region with one wire of the type `kind`.
fn exploded(kind: u8, points: Vec<Vector3>) -> Vec<EntityType> {
    let mut wire = Wire::from_points(points);
    wire.wire_type = WireType::from(kind);
    let mut region = Region::new();
    region.wires.push(wire);
    EntityType::Region(Box::new(region)).explode()
}

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-9
}

#[test]
fn a_circle_wire_gives_a_circle() {
    let parts = exploded(2, vec![point(7.0, 2.0, 4.0), point(4.0, 5.0, 4.0), point(1.0, 2.0, 4.0)]);
    let [EntityType::Circle(circle)] = &parts[..] else {
        panic!("one circle expected: {parts:?}");
    };
    assert!(near(circle.radius, 3.0));
    assert!((circle.center_wcs() - point(4.0, 2.0, 4.0)).length() < 1e-9);
    assert!(near(circle.normal.z.abs(), 1.0));
}

#[test]
fn an_arc_wire_gives_the_arc_through_its_middle_point() {
    // a quarter of the circle, then the other three quarters
    for (middle, sweep) in [(point(4.0, 3.0, 0.0), FRAC_PI_2), (point(-4.0, -3.0, 0.0), 3.0 * FRAC_PI_2)] {
        let (first, last) = (point(5.0, 0.0, 0.0), point(0.0, 5.0, 0.0));
        let parts = exploded(3, vec![first, middle, last]);
        let [EntityType::Arc(arc)] = &parts[..] else {
            panic!("one arc expected: {parts:?}");
        };
        assert!(near(arc.radius, 5.0));
        assert!(near(arc.sweep_angle(), sweep), "sweep {}", arc.sweep_angle());
        let (start, end) = (arc.start_point_wcs(), arc.end_point_wcs());
        let same = |a: Vector3, b: Vector3| (a - b).length() < 1e-9;
        assert!(same(start, first) && same(end, last) || same(start, last) && same(end, first));
    }
}

#[test]
fn a_wire_out_of_the_world_plane_gives_a_circle_in_its_own() {
    let parts = exploded(2, vec![point(3.0, 1.0, 0.0), point(0.0, 1.0, 3.0), point(-3.0, 1.0, 0.0)]);
    let [EntityType::Circle(circle)] = &parts[..] else {
        panic!("one circle expected: {parts:?}");
    };
    assert!(near(circle.radius, 3.0));
    assert!((circle.center_wcs() - point(0.0, 1.0, 0.0)).length() < 1e-9);
    assert!(near(circle.normal.y.abs(), 1.0));
}

#[test]
fn a_new_wire_is_its_points_joined() {
    assert_eq!(Wire::new().wire_type as u8, 1);
    assert_eq!(Wire::from_points(vec![point(0.0, 0.0, 0.0), point(1.0, 0.0, 0.0), point(1.0, 1.0, 0.0)]).wire_type as u8, 1);
}

#[test]
fn a_polyline_wire_still_gives_lines() {
    let square = vec![point(0.0, 0.0, 0.0), point(2.0, 0.0, 0.0), point(2.0, 2.0, 0.0), point(0.0, 2.0, 0.0)];
    let parts = exploded(1, square);
    assert_eq!(parts.len(), 4);
    assert!(parts.iter().all(|part| matches!(part, EntityType::Line(_))));
}
