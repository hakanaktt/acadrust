//! Linked feature-line corner ordering from a generated Civil 3D 2027 wall.
//! The fixture uses no external drawing. See acadrust#979.

use acadrust::{
    classes::civil::{
        create::{add_feature_line, add_site, add_tin_surface_with_crossing, SurfaceProperties},
        TinBreaklineType, TinCrossingElevation, TinDefinition, TinLines, TinOperation,
    },
    entities::{EntityType, ExtendedEntityData},
    types::Vector3,
    CadDocument,
};

const MAX_ELEVATION_DELTA: f64 = 1e-6;

fn build_sample(crest_first: bool, reverse_rails: bool, weeding_distance: f64) -> f64 {
    let mut drawing = CadDocument::new();
    let crest = |x| Vector3::new(x, 0.01, 10.0);
    let toe = |x| Vector3::new(x, 0.0, 9.5 - 0.2 * x);
    let mut stations = [-3.0, -0.05265, 0.0, 7.22, 12.0];
    if reverse_rails {
        stations.reverse();
    }

    let toe_site = add_site(&mut drawing, "Toe site", "").unwrap();
    let toe_id = add_feature_line(&mut drawing, toe_site, "Toe", &stations.map(toe), None).unwrap();
    let crest_site = add_site(&mut drawing, "Crest site", "").unwrap();
    let crest_id = add_feature_line(
        &mut drawing,
        crest_site,
        "Crest",
        &stations.map(crest),
        None,
    )
    .unwrap();
    let sources = if crest_first {
        vec![crest_id.value(), toe_id.value()]
    } else {
        vec![toe_id.value(), crest_id.value()]
    };
    let definition = TinDefinition {
        operation: TinOperation::Breaklines(
            TinBreaklineType::Standard,
            TinLines {
                objects: 2,
                polylines: Vec::new(),
                mid_ordinate: 0.1,
                maximum_distance: 5.0,
                weeding_distance,
                weeding_angle: 0.0,
            },
        ),
        id: [0; 16],
        texts: vec!["Generated linked wall rails".to_owned()],
        sources,
    };
    let handle = add_tin_surface_with_crossing(
        &mut drawing,
        &SurfaceProperties::default(),
        &[definition],
        false,
        TinCrossingElevation::UseNone,
    )
    .unwrap();
    let mesh = drawing
        .entities()
        .find_map(|entity| {
            let EntityType::Extended(entity) = entity else {
                return None;
            };
            let ExtendedEntityData::Arch(data) = &entity.data else {
                return None;
            };
            (entity.common.handle == handle)
                .then(|| data.tin_surface())
                .flatten()
        })
        .expect("generated TIN exists");

    let triangles: Vec<_> = mesh
        .triangles
        .iter()
        .filter(|face| face.is_visible())
        .map(|face| face.vertices.map(|i| mesh.vertices[i as usize].position))
        .collect();
    let has_station = |expected: Vector3| {
        triangles
            .iter()
            .flatten()
            .any(|point| (point.x - expected.x).abs() < 1e-7 && (point.y - expected.y).abs() < 1e-7)
    };
    assert_eq!(
        has_station(crest(0.0)),
        !(reverse_rails && weeding_distance > 0.0)
    );
    for expected in [crest(3.61), toe(0.0), toe(3.61)] {
        assert!(has_station(expected));
    }
    let query = Vector3::new(1.805, 0.005, 0.0);
    let cross = |a: Vector3, b: Vector3| a.x * b.y - a.y * b.x;
    triangles
        .into_iter()
        .find_map(|[a, b, c]| {
            let (u, v, q) = (b - a, c - a, query - a);
            let area = cross(u, v);
            if area == 0.0 {
                return None;
            }
            let (x, y) = (cross(q, v) / area, cross(u, q) / area);
            (x.min(y).min(1.0 - x - y) >= -1e-7).then_some(a.z + x * u.z + y * v.z)
        })
        .expect("query lies in the visible wall strip")
}

fn assert_elevation(actual: f64, native: f64) {
    assert!(
        (actual - native).abs() <= MAX_ELEVATION_DELTA,
        "expected Civil elevation {native:.9} ft, received {actual:.9} ft"
    );
}

#[test]
fn linked_wall_toe_first_matches_native_without_weeding() {
    assert_elevation(build_sample(false, false, 0.0), 9.75);
}

#[test]
fn linked_wall_toe_first_matches_native_with_weeding() {
    assert_elevation(build_sample(false, false, 5.0), 9.75);
}

#[test]
fn linked_wall_reversed_rails_match_native_without_weeding() {
    assert_elevation(build_sample(false, true, 0.0), 9.389);
}

#[test]
fn linked_wall_crest_first_preserves_native_order_controls() {
    assert_elevation(build_sample(true, false, 0.0), 9.75);
    assert_elevation(build_sample(true, true, 0.0), 9.389);
    assert_elevation(build_sample(true, false, 5.0), 9.75);
    assert_elevation(build_sample(true, true, 5.0), 9.75);
}
