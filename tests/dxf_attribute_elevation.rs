//! An attribute, or attribute definition, that is not justified has no second point (11) in a DXF. One of 0,0,0 is not
//! harmless: AutoCAD 2025 takes the elevation from it, and an ATTDEF at `10 1.0, 20 2.0, 30 5.0` came out at height 0.

use acadrust::entities::{
    AttributeDefinition, AttributeEntity, EntityType, HorizontalAlignment, Insert,
};
use acadrust::tables::BlockRecord;
use acadrust::types::{DxfVersion, Vector3};
use acadrust::{CadDocument, DxfReader, DxfWriter};
use std::io::Cursor;

fn pairs(bytes: &[u8]) -> Vec<(String, String)> {
    let text = String::from_utf8_lossy(bytes);
    let lines: Vec<&str> = text.lines().map(str::trim).collect();
    lines
        .as_chunks::<2>().0.iter()
        .map(|c| (c[0].to_string(), c[1].to_string()))
        .collect()
}

/// The groups of the first record of this kind.
fn record(bytes: &[u8], kind: &str) -> Vec<(String, String)> {
    let all = pairs(bytes);
    let start = all
        .iter()
        .position(|p| p.0 == "0" && p.1 == kind)
        .expect("the record is written");
    let rest = &all[start + 1..];
    let end = rest.iter().position(|p| p.0 == "0").unwrap_or(rest.len());
    rest[..end].to_vec()
}
fn values(record: &[(String, String)], code: &str) -> Vec<f64> {
    record
        .iter()
        .filter(|p| p.0 == code)
        .map(|p| p.1.parse().expect("a number"))
        .collect()
}

fn read(bytes: Vec<u8>) -> CadDocument {
    DxfReader::from_reader(Cursor::new(bytes))
        .unwrap()
        .read()
        .unwrap()
}

const PLACE: Vector3 = Vector3 {
    x: 1.0,
    y: 2.0,
    z: 5.0,
};

fn definition(alignment: HorizontalAlignment, second: Vector3) -> CadDocument {
    let mut doc = CadDocument::with_version(DxfVersion::AC1032);
    let mut attdef = AttributeDefinition::new("TAG".into(), "prompt".into(), "value".into());
    attdef.insertion_point = PLACE;
    attdef.horizontal_alignment = alignment;
    attdef.alignment_point = second;
    doc.add_entity(EntityType::AttributeDefinition(Box::new(attdef)))
        .unwrap();
    doc
}

#[test]
fn an_unjustified_definition_has_no_second_point() {
    let doc = definition(HorizontalAlignment::Left, Vector3::ZERO);
    let bytes = DxfWriter::new(&doc).write_to_vec().unwrap();
    let attdef = record(&bytes, "ATTDEF");
    assert_eq!(values(&attdef, "30"), [5.0]);
    let second = values(&attdef, "31");
    assert!(
        second.is_empty(),
        "group 31 {second:?} puts it at that height"
    );
}

#[test]
fn an_unjustified_attribute_has_no_second_point() {
    let mut doc = CadDocument::with_version(DxfVersion::AC1032);
    let mut block = BlockRecord::new("Nut");
    block.handle = doc.allocate_handle();
    doc.block_records.add(block).unwrap();
    let mut attribute = AttributeEntity::new("TAG".into(), "value".into());
    attribute.insertion_point = PLACE;
    let mut insert = Insert::new("Nut", PLACE);
    insert.attributes.push(attribute);
    doc.add_entity(EntityType::Insert(Box::new(insert))).unwrap();
    let bytes = DxfWriter::new(&doc).write_to_vec().unwrap();
    let attribute = record(&bytes, "ATTRIB");
    assert_eq!(values(&attribute, "30"), [5.0]);
    let second = values(&attribute, "31");
    assert!(
        second.is_empty(),
        "group 31 {second:?} puts it at that height"
    );
}

#[test]
fn a_justified_one_keeps_it() {
    let second = Vector3::new(9.0, 2.0, 5.0);
    let doc = definition(HorizontalAlignment::Right, second);
    let bytes = DxfWriter::new(&doc).write_to_vec().unwrap();
    assert_eq!(values(&record(&bytes, "ATTDEF"), "11"), [9.0]);
    let back = read(bytes);
    let attdef = back
        .entities()
        .find_map(|e| match e {
            EntityType::AttributeDefinition(a) => Some(a),
            _ => None,
        })
        .expect("the definition");
    assert_eq!(attdef.alignment_point, second);
}
