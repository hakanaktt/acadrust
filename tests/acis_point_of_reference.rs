//! ACIS bodies can be stored in absolute coordinates while the entity's
//! `point_of_reference` places them in the drawing. The render compiler must
//! put the body's bounding-box centre on that point, for faces and edges alike.
#![cfg(feature = "render")]

use acadrust::entities::acis::primitives;
use acadrust::entities::{AcisData, Body, EntityType, Solid3D};
use acadrust::render::{compile, CompileOptions, Scene, StandardVisualStyle, VisualStyleRequest};
use acadrust::types::Vector3;
use acadrust::CadDocument;

const ABSOLUTE: [f64; 3] = [716_000.0, 734_000.0, 0.0];

fn centre(points: impl Iterator<Item = Vector3>) -> [f64; 3] {
    let mut min = [f64::INFINITY; 3];
    let mut max = [f64::NEG_INFINITY; 3];
    for p in points {
        for (i, c) in [p.x, p.y, p.z].into_iter().enumerate() {
            min[i] = min[i].min(c);
            max[i] = max[i].max(c);
        }
    }
    std::array::from_fn(|i| (min[i] + max[i]) / 2.0)
}

fn acis(point_present: bool) -> AcisData {
    // A unit box centred on the absolute coordinates.
    let sat = primitives::build_box(ABSOLUTE, 1.0, 1.0, 1.0);
    let mut data = AcisData::from_sat_document(&sat);
    data.wireframe_point_present = point_present;
    data
}

fn compiled(entity: EntityType, style: StandardVisualStyle) -> Scene {
    let mut doc = CadDocument::new();
    doc.add_entity(entity).unwrap();
    compile(
        &doc,
        &CompileOptions {
            visual_style: VisualStyleRequest::Standard(style),
            ..CompileOptions::default()
        },
    )
}

fn solid(point_present: bool, por: Vector3) -> EntityType {
    let mut s = Solid3D::new();
    s.acis_data = acis(point_present);
    s.point_of_reference = por;
    EntityType::Solid3D(s)
}

fn assert_close(got: [f64; 3], want: [f64; 3]) {
    for i in 0..3 {
        assert!((got[i] - want[i]).abs() < 1e-6, "axis {i}: {got:?} vs {want:?}");
    }
}

#[test]
fn faces_are_centred_on_the_point_of_reference() {
    let scene = compiled(
        solid(true, Vector3::new(1.0, 2.0, 3.0)),
        StandardVisualStyle::GouraudShaded,
    );
    let points = scene.fills.iter().flat_map(|f| f.triangles.iter().copied());
    assert_close(centre(points), [1.0, 2.0, 3.0]);
}

#[test]
fn edges_follow_the_faces() {
    let scene = compiled(
        solid(true, Vector3::new(1.0, 2.0, 3.0)),
        StandardVisualStyle::Wireframe3D,
    );
    assert!(!scene.strokes.is_empty());
    let points = scene.strokes.iter().flat_map(|s| {
        s.points.iter().copied().chain(s.curves.iter().flat_map(|c| match c {
            acadrust::render::Curve::Line { start, end } => vec![*start, *end],
            _ => Vec::new(),
        }))
    });
    assert_close(centre(points), [1.0, 2.0, 3.0]);
}

#[test]
fn body_entities_are_placed_too() {
    let mut b = Body::new();
    b.acis_data = acis(true);
    b.point_of_reference = Vector3::new(1.0, 2.0, 3.0);
    let scene = compiled(EntityType::Body(b), StandardVisualStyle::GouraudShaded);
    let points = scene.fills.iter().flat_map(|f| f.triangles.iter().copied());
    assert_close(centre(points), [1.0, 2.0, 3.0]);
}

// When the file stored no reference point, the library derives one from the
// modeler data itself, so it says nothing about the drawing frame.
#[test]
fn a_derived_reference_point_leaves_the_body_alone() {
    let scene = compiled(
        solid(false, Vector3::new(1.0, 2.0, 3.0)),
        StandardVisualStyle::GouraudShaded,
    );
    let points = scene.fills.iter().flat_map(|f| f.triangles.iter().copied());
    assert_close(centre(points), ABSOLUTE);
}
