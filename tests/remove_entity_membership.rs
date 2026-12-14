//! `CadDocument::remove_entity` erases an entity from its block record's
//! `entity_handles` as well as from the entity store.

use std::io::Cursor;

use acadrust::entities::{EntityType, Line};
use acadrust::io::dwg::{DwgReader, DwgWriter};
use acadrust::tables::BlockRecord;
use acadrust::types::{DxfVersion, Handle, Vector3};
use acadrust::{CadDocument, DxfReader, DxfWriter};

fn line(length: f64) -> EntityType {
    EntityType::Line(Line::from_points(
        Vector3::ZERO,
        Vector3::new(length, 0.0, 0.0),
    ))
}

/// The name of each block record listing `handle`, once per listing.
fn listings(document: &CadDocument, handle: Handle) -> Vec<String> {
    document
        .block_records
        .iter()
        .flat_map(|record| {
            record
                .entity_handles
                .iter()
                .filter(move |member| **member == handle)
                .map(|_| record.name.clone())
        })
        .collect()
}

fn line_count(document: &CadDocument) -> usize {
    document
        .entities()
        .filter(|entity| matches!(entity, EntityType::Line(_)))
        .count()
}

fn assert_clean(document: &CadDocument) {
    let issues = document.audit().issues;
    assert!(issues.is_empty(), "{issues:?}");
}

fn through_dxf(document: &CadDocument) -> CadDocument {
    let bytes = DxfWriter::new(document).write_to_vec().expect("write DXF");
    DxfReader::from_reader(Cursor::new(bytes))
        .expect("DXF header")
        .read()
        .expect("read DXF")
}

fn add_block(document: &mut CadDocument, name: &str) -> Handle {
    let mut record = BlockRecord::new(name);
    record.handle = document.allocate_handle();
    record.block_entity_handle = document.allocate_handle();
    record.block_end_handle = document.allocate_handle();
    let handle = record.handle;
    document.block_records.add(record).expect("block record");
    handle
}

#[test]
fn a_line_erased_from_model_space_is_no_longer_a_member() {
    let mut document = CadDocument::new();
    let handle = document.add_entity(line(1.0)).unwrap();

    document.remove_entity(handle).expect("erase");

    assert_eq!(listings(&document, handle), Vec::<String>::new());
    assert_clean(&document);
}

#[test]
fn a_line_erased_from_paper_space_is_no_longer_a_member() {
    let mut document = CadDocument::new();
    let handle = document.add_paper_space_entity(line(1.0)).unwrap();

    document.remove_entity(handle).expect("erase");

    assert_eq!(listings(&document, handle), Vec::<String>::new());
    assert_clean(&document);
}

#[test]
fn a_line_erased_from_a_block_definition_is_no_longer_a_member() {
    let mut document = CadDocument::new();
    let block = add_block(&mut document, "PART");
    let mut entity = line(1.0);
    entity.common_mut().owner_handle = block;
    let handle = document.add_entity(entity).unwrap();
    assert_eq!(listings(&document, handle), ["PART"]);

    document.remove_entity(handle).expect("erase");

    assert_eq!(listings(&document, handle), Vec::<String>::new());
    assert_clean(&document);
}

#[test]
fn an_erased_line_added_back_is_listed_and_saved_once() {
    let mut document = CadDocument::new();
    let handle = document.add_entity(line(1.0)).unwrap();

    let entity = document.remove_entity(handle).expect("erase");
    document.add_entity(entity).unwrap();

    assert_eq!(listings(&document, handle), ["*Model_Space"]);
    assert_clean(&document);
    let saved = through_dxf(&document);
    assert_eq!(line_count(&saved), 1);
    assert_clean(&saved);
}

#[test]
fn a_line_moved_to_paper_space_is_saved_there_only() {
    let mut document = CadDocument::new();
    let handle = document.add_entity(line(1.0)).unwrap();

    let mut entity = document.remove_entity(handle).expect("erase");
    entity.common_mut().owner_handle = Handle::NULL;
    document.add_paper_space_entity(entity).unwrap();

    assert_eq!(listings(&document, handle), ["*Paper_Space"]);
    assert_clean(&document);
    let saved = through_dxf(&document);
    assert_eq!(line_count(&saved), 1);
    assert_eq!(listings(&saved, handle), ["*Paper_Space"]);
    assert_clean(&saved);
}

fn r12_with_two_lines() -> Vec<u8> {
    let mut document = CadDocument::new();
    document.version = DxfVersion::AC1009;
    document.add_entity(line(1.0)).unwrap();
    document.add_entity(line(2.0)).unwrap();
    DwgWriter::write_to_vec(&document).expect("write R12")
}

#[test]
fn an_r12_visitor_that_keeps_every_entity_lists_each_once() {
    let document = DwgReader::from_stream(Cursor::new(r12_with_two_lines()))
        .read_visiting(|_, entity| Some(entity))
        .expect("read R12");

    assert_eq!(line_count(&document), 2);
    for entity in document.entities() {
        let handle = entity.common().handle;
        assert_eq!(listings(&document, handle), ["*Model_Space"]);
    }
    assert_clean(&document);
}

#[test]
fn an_r12_visitor_that_drops_an_entity_leaves_no_listing_for_it() {
    let mut dropped = Handle::NULL;
    let document = DwgReader::from_stream(Cursor::new(r12_with_two_lines()))
        .read_visiting(|_, entity| {
            if dropped.is_null() && matches!(entity, EntityType::Line(_)) {
                dropped = entity.common().handle;
                None
            } else {
                Some(entity)
            }
        })
        .expect("read R12");

    assert_eq!(line_count(&document), 1);
    assert_eq!(listings(&document, dropped), Vec::<String>::new());
    assert_clean(&document);
}
