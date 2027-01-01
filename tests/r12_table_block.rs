//! R12 has no tables. A table whose block is drawn is written as a reference
//! to that block, which holds what AutoCAD shows, merged cells and blocks in
//! cells included. Without such a block it is taken apart from its cells.

use acadrust::entities::{Circle, EntityType, Table};
use acadrust::tables::BlockRecord;
use acadrust::types::{DxfVersion, Vector3};
use acadrust::{CadDocument, DxfWriter};

/// A table at (10, 20) with the block `*T1`; `drawn`: the block has a circle.
fn document(drawn: bool) -> CadDocument {
    let mut doc = CadDocument::new();
    let mut record = BlockRecord::new("*T1");
    record.handle = doc.allocate_handle();
    record.block_entity_handle = doc.allocate_handle();
    record.block_end_handle = doc.allocate_handle();
    let block = record.handle;
    doc.block_records.add(record).unwrap();
    if drawn {
        let mut circle = Circle::new();
        circle.radius = 1.0;
        circle.common.owner_handle = block;
        doc.add_entity(EntityType::Circle(circle)).unwrap();
    }
    let mut table = Table::new(Vector3::new(10.0, 20.0, 0.0), 1, 1);
    table.set_cell_text(0, 0, "cell");
    table.block_name = "*T1".to_string();
    table.block_record_handle = Some(block);
    doc.add_entity(EntityType::Table(Box::new(table))).unwrap();
    doc
}

/// The records of a section of the R12 file: type name and its groups.
fn section(doc: &CadDocument, name: &str) -> Vec<(String, Vec<(String, String)>)> {
    let bytes = DxfWriter::new(doc)
        .with_version(DxfVersion::AC1009)
        .write_to_vec()
        .unwrap();
    let text = String::from_utf8(bytes).unwrap();
    let lines: Vec<&str> = text.lines().map(str::trim).collect();
    let mut inside = false;
    let mut records: Vec<(String, Vec<(String, String)>)> = Vec::new();
    for pair in lines.chunks(2) {
        let (code, value) = (pair[0], pair[1]);
        if (code, value) == ("0", "SECTION") {
            inside = false;
        } else if code == "2" && value == name && records.is_empty() {
            inside = true;
        } else if (code, value) == ("0", "ENDSEC") {
            inside = false;
        } else if inside && code == "0" {
            records.push((value.to_string(), Vec::new()));
        } else if inside {
            if let Some(record) = records.last_mut() {
                record.1.push((code.to_string(), value.to_string()));
            }
        }
    }
    records
}

fn group<'a>(record: &'a [(String, String)], code: &str) -> Option<&'a str> {
    record
        .iter()
        .find(|pair| pair.0 == code)
        .map(|pair| pair.1.as_str())
}

#[test]
fn a_drawn_table_is_a_reference_to_its_block() {
    let entities = section(&document(true), "ENTITIES");
    let types: Vec<&str> = entities.iter().map(|r| r.0.as_str()).collect();
    assert_eq!(types, ["INSERT"]);
    let insert = &entities[0].1;
    assert_eq!(group(insert, "2"), Some("*T1"));
    let number = |code| group(insert, code).and_then(|v| v.parse::<f64>().ok());
    assert_eq!((number("10"), number("20")), (Some(10.0), Some(20.0)));
    assert_eq!(number("50"), None);
}

#[test]
fn the_block_of_the_table_is_in_the_file() {
    let blocks = section(&document(true), "BLOCKS");
    let at = blocks
        .iter()
        .position(|r| r.0 == "BLOCK" && group(&r.1, "2") == Some("*T1"))
        .expect("the table's block");
    assert_eq!(blocks[at + 1].0, "CIRCLE");
}

#[test]
fn a_table_without_a_drawn_block_is_taken_apart() {
    let entities = section(&document(false), "ENTITIES");
    assert!(entities.iter().any(|r| r.0 == "LINE"));
    assert!(!entities.iter().any(|r| r.0 == "INSERT"));
}
