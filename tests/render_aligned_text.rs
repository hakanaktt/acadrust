//! Aligned and fit text runs from its insertion point to its alignment point.
//! It starts at the insertion point; the second point is its end.
#![cfg(feature = "render")]

use acadrust::entities::{
    AttributeEntity, EntityType, HorizontalAlignment, Insert, Text, TextHorizontalAlignment,
};
use acadrust::render::{compile, CompileOptions};
use acadrust::tables::BlockRecord;
use acadrust::types::Vector3;
use acadrust::CadDocument;

const START: Vector3 = Vector3 {
    x: 5.0,
    y: 3.0,
    z: 0.0,
};
const END: Vector3 = Vector3 {
    x: 25.0,
    y: 3.0,
    z: 0.0,
};

/// The smallest and largest x of the strokes of one entity.
fn reach(entity: EntityType) -> (f64, f64) {
    let mut doc = CadDocument::new();
    let mut holder = BlockRecord::new("HOLDER");
    holder.handle = doc.allocate_handle();
    doc.block_records.add(holder).unwrap();
    doc.add_entity(entity).unwrap();
    let scene = compile(&doc, &CompileOptions::default());
    scene
        .strokes
        .iter()
        .flat_map(|stroke| &stroke.points)
        .fold((f64::MAX, f64::MIN), |(low, high), p| {
            (low.min(p.x), high.max(p.x))
        })
}

fn assert_between_the_points(entity: EntityType) {
    let (low, high) = reach(entity);
    assert!((low - START.x).abs() < 1.5, "starts at {low}");
    assert!(high <= END.x + 1.5, "ends at {high}");
}

fn text(alignment: TextHorizontalAlignment) -> EntityType {
    let mut text = Text::with_value("HHHHHHHH", START).with_height(2.0);
    text.alignment_point = Some(END);
    text.horizontal_alignment = alignment;
    EntityType::Text(Box::new(text))
}

/// An attribute as it is drawn: carried by an insert.
fn attribute(alignment: HorizontalAlignment) -> EntityType {
    let mut attribute = AttributeEntity::new("TAG".into(), "HHHHHHHH".into());
    attribute.insertion_point = START;
    attribute.alignment_point = END;
    attribute.height = 2.0;
    attribute.horizontal_alignment = alignment;
    let mut insert = Insert::new("HOLDER", Vector3::ZERO);
    insert.attributes.push(attribute);
    EntityType::Insert(Box::new(insert))
}

#[test]
fn aligned_text_starts_at_its_insertion_point() {
    assert_between_the_points(text(TextHorizontalAlignment::Aligned));
}

#[test]
fn fit_text_starts_at_its_insertion_point() {
    assert_between_the_points(text(TextHorizontalAlignment::Fit));
}

#[test]
fn an_aligned_attribute_starts_at_its_insertion_point() {
    assert_between_the_points(attribute(HorizontalAlignment::Aligned));
}

#[test]
fn a_fit_attribute_starts_at_its_insertion_point() {
    assert_between_the_points(attribute(HorizontalAlignment::Fit));
}
