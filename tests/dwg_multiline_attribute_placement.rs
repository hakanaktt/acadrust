use std::io::Cursor;

use acadrust::entities::{
    AttributeDefinition, AttributeEntity, EntityType, HorizontalAlignment, Insert, MText,
    VerticalAlignment,
};
use acadrust::tables::BlockRecord;
use acadrust::{CadDocument, DwgReader, DwgWriter, DxfVersion, Vector3};

const OUTER: Vector3 = Vector3::new(101.0, 202.0, 0.0);
const INNER: Vector3 = Vector3::new(110.0, 210.0, 0.0);

fn roundtrip(doc: &CadDocument) -> CadDocument {
    let bytes = DwgWriter::write_to_vec(doc).unwrap();
    DwgReader::from_stream(Cursor::new(bytes)).read().unwrap()
}

#[test]
fn r2018_insert_attribute_keeps_its_own_placement_beside_embedded_mtext() {
    let mut doc = CadDocument::with_version(DxfVersion::AC1032);
    let mut record = BlockRecord::new("Door");
    record.handle = doc.allocate_handle();
    record.block_entity_handle = doc.allocate_handle();
    record.block_end_handle = doc.allocate_handle();
    doc.block_records.add(record).unwrap();

    let mut attr = AttributeEntity::simple("CODE", "D-101");
    attr.insertion_point = OUTER;
    attr.is_multiline = true;
    attr.embedded_mtext = Some(Box::new(MText::with_value("Room\\PSecond line", INNER)));
    let mut insert = Insert::new("Door", Vector3::new(100.0, 200.0, 0.0));
    insert.attributes.push(attr);
    let handle = doc.add_entity(EntityType::Insert(Box::new(insert))).unwrap();

    let loaded = roundtrip(&doc);
    let EntityType::Insert(insert) = loaded.get_entity(handle).unwrap() else {
        panic!("missing INSERT");
    };
    let attr = &insert.attributes[0];
    assert_eq!(attr.embedded_mtext.as_ref().unwrap().insertion_point, INNER);
    assert_eq!(attr.insertion_point, OUTER);
    assert_eq!(attr.horizontal_alignment, HorizontalAlignment::Left);
    assert_eq!(attr.vertical_alignment, VerticalAlignment::Baseline);
    assert_eq!(attr.alignment_point, Vector3::ZERO);
}

#[test]
fn r2018_attribute_definition_keeps_its_own_placement_beside_embedded_mtext() {
    let mut doc = CadDocument::with_version(DxfVersion::AC1032);
    let mut def = AttributeDefinition::simple("CODE");
    def.insertion_point = OUTER;
    def.is_multiline = true;
    def.embedded_mtext = Some(Box::new(MText::with_value("Room\\PSecond line", INNER)));
    let handle = doc
        .add_entity(EntityType::AttributeDefinition(Box::new(def)))
        .unwrap();

    let loaded = roundtrip(&doc);
    let EntityType::AttributeDefinition(def) = loaded.get_entity(handle).unwrap() else {
        panic!("missing ATTDEF");
    };
    assert_eq!(def.embedded_mtext.as_ref().unwrap().insertion_point, INNER);
    assert_eq!(def.insertion_point, OUTER);
    assert_eq!(def.horizontal_alignment, HorizontalAlignment::Left);
    assert_eq!(def.vertical_alignment, VerticalAlignment::Baseline);
    assert_eq!(def.alignment_point, Vector3::ZERO);
}
