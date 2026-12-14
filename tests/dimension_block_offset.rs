//! Group 12 of a dimension offsets its drawn (anonymous) block. It is zero for a dimension drawn in
//! place, and turning or scaling such a dimension must not give it an offset.

use std::f64::consts::FRAC_PI_2;

use acadrust::entities::{Dimension, DimensionLinear, Entity, EntityType};
use acadrust::types::Vector3;

fn dimension() -> EntityType {
    let mut dimension = DimensionLinear::new(
        Vector3::new(1000.0, 0.0, 0.0),
        Vector3::new(1010.0, 0.0, 0.0),
    );
    dimension.definition_point = Vector3::new(1010.0, 2.0, 0.0);
    EntityType::Dimension(Box::new(Dimension::Linear(dimension)))
}

fn offset(entity: &EntityType) -> Vector3 {
    let EntityType::Dimension(dimension) = entity else {
        panic!("dimension")
    };
    dimension.base().insertion_point
}

#[test]
fn turning_a_dimension_leaves_its_block_offset_zero() {
    let mut entity = dimension();
    entity
        .as_entity_mut()
        .rotate(Vector3::new(500.0, 500.0, 0.0), FRAC_PI_2);
    assert!(offset(&entity).length() < 1e-9, "{:?}", offset(&entity));
}

#[test]
fn turning_about_its_own_point_leaves_the_offset_zero() {
    let mut entity = dimension();
    entity
        .as_entity_mut()
        .rotate(Vector3::new(1000.0, 0.0, 0.0), 0.3);
    assert!(offset(&entity).length() < 1e-9, "{:?}", offset(&entity));
}

#[test]
fn turning_a_dimension_leaves_its_block_unrotated() {
    // Group 54 turns the drawn block about its origin: for a block drawn in place that moves it away.
    let mut entity = dimension();
    entity
        .as_entity_mut()
        .rotate(Vector3::new(1000.0, 0.0, 0.0), 0.3);
    let EntityType::Dimension(dimension) = &entity else {
        panic!("dimension")
    };
    let rotation = dimension.base().insertion_rotation;
    assert!(rotation.abs() < 1e-9, "block rotation {rotation}");
}
