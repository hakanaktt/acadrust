//! The breaks of a table are in its own record in a DWG from R2010 on. A DXF has them in the table's
//! `ACAD_XREC_ROUNDTRIP` record, after `102 ACAD_ROUNDTRIP_2008_TABLE_ENTITY`: 70 is 1 for a broken table, then come
//! the options, the direction, the spacing, 2 and 0, the heights and positions put by hand, and the rows of each part.

use acadrust::entities::table::{BreakFlowDirection, BreakOptionFlags};
use acadrust::entities::{EntityType, Table, TableBreakData, TableBreakRange};
use acadrust::objects::{ObjectType, XRecordEntry};
use acadrust::types::{DxfVersion, Handle, Vector3};
use acadrust::{CadDocument, DwgReader, DwgWriter, DxfReader, DxfWriter};
use std::io::Cursor;

/// Ten rows: a part of six and one of four, 2 apart, the first 30 high.
fn broken() -> Table {
    let mut table = Table::new(Vector3::ZERO, 10, 2);
    table.break_options = BreakOptionFlags::ENABLE_BREAKS | BreakOptionFlags::REPEAT_TOP_LABELS;
    table.break_flow_direction = BreakFlowDirection::Left;
    table.break_spacing = 2.0;
    table.break_data = vec![TableBreakData {
        position: Vector3::ZERO,
        height: 30.0,
        flags: 2,
    }];
    table.break_ranges = vec![
        TableBreakRange {
            position: Vector3::ZERO,
            start_row: 0,
            end_row: 5,
        },
        TableBreakRange {
            position: Vector3::new(19.0, 0.0, 0.0),
            start_row: 6,
            end_row: 9,
        },
    ];
    table
}

fn drawing(table: Table) -> (CadDocument, Handle) {
    let mut document = CadDocument::with_version(DxfVersion::AC1032);
    let handle = document
        .add_entity(EntityType::Table(Box::new(table)))
        .unwrap();
    (document, handle)
}

fn through_dxf(document: &CadDocument) -> CadDocument {
    let bytes = DxfWriter::new(document).write_to_vec().unwrap();
    DxfReader::from_reader(Cursor::new(bytes))
        .unwrap()
        .read()
        .unwrap()
}

fn table(document: &CadDocument, handle: Handle) -> &Table {
    match document.get_entity(handle) {
        Some(EntityType::Table(table)) => table,
        other => panic!("the table is lost: {other:?}"),
    }
}

/// The record from the 70 on, without the handles.
fn values(document: &CadDocument, handle: Handle) -> Vec<XRecordEntry> {
    let record = document.xrecord(handle, "ACAD_XREC_ROUNDTRIP").unwrap();
    let from = record.entries.iter().position(|entry| entry.code == 70);
    record.entries[from.unwrap()..]
        .iter()
        .filter(|entry| entry.value.as_handle().is_none())
        .cloned()
        .collect()
}

#[test]
fn the_breaks_go_through_a_dxf() {
    let (document, handle) = drawing(broken());
    let back = through_dxf(&document);
    let (found, wanted) = (table(&back, handle), broken());
    assert_eq!(found.break_options, wanted.break_options);
    assert_eq!(found.break_flow_direction, wanted.break_flow_direction);
    assert_eq!(found.break_spacing, wanted.break_spacing);
    assert_eq!(found.break_data, wanted.break_data);
    assert_eq!(found.break_ranges, wanted.break_ranges);
    assert_eq!(found.rows.len(), 10);
}

#[test]
fn the_record_has_the_groups_of_autocads() {
    let (document, handle) = drawing(broken());
    let long = |value| XRecordEntry::int32(90, value);
    let point = |x| XRecordEntry::point3d(10, x, 0.0, 0.0);
    let wanted = vec![
        XRecordEntry::int16(70, 1),
        long(3),
        long(4),
        XRecordEntry::double(40, 2.0),
        long(2),
        long(0),
        long(1),
        point(0.0),
        XRecordEntry::double(40, 30.0),
        long(2),
        long(2),
        point(0.0),
        long(0),
        long(5),
        point(19.0),
        long(6),
        long(9),
        // The further tables the parts are drawn by: none.
        long(0),
    ];
    assert_eq!(values(&through_dxf(&document), handle), wanted);
}

/// Edited after reading: the record follows the table.
#[test]
fn changed_and_removed_breaks_reach_the_record() {
    let (document, handle) = drawing(broken());
    let mut read = through_dxf(&document);
    let Some(EntityType::Table(edited)) = read.get_entity_mut(handle) else {
        panic!("the table is lost");
    };
    edited.break_spacing = 5.0;
    let mut read = through_dxf(&read);
    assert_eq!(table(&read, handle).break_spacing, 5.0);

    let Some(EntityType::Table(edited)) = read.get_entity_mut(handle) else {
        panic!("the table is lost");
    };
    edited.break_options = BreakOptionFlags::NONE;
    edited.break_spacing = 0.0;
    edited.break_data.clear();
    edited.break_ranges.clear();
    let read = through_dxf(&read);
    assert!(table(&read, handle).break_options.is_empty());
    assert!(table(&read, handle).break_ranges.is_empty());
    assert_eq!(values(&read, handle)[0], XRecordEntry::int16(70, 2));
}

/// A row taken out of the table does not come back from the content object.
#[test]
fn a_row_deleted_from_a_broken_table_stays_away() {
    let (document, handle) = drawing(broken());
    let mut read = through_dxf(&document);
    let Some(EntityType::Table(edited)) = read.get_entity_mut(handle) else {
        panic!("the table is lost");
    };
    edited.rows.pop();
    edited.break_ranges[1].end_row = 8;
    let back = through_dxf(&read);
    assert_eq!(table(&back, handle).rows.len(), 9);
    let rows = back.objects.values().find_map(|object| match object {
        ObjectType::TableContent(content) => Some(content.rows.len()),
        _ => None,
    });
    assert_eq!(rows, Some(9));
}

#[test]
fn a_whole_table_has_no_breaks() {
    // As one read from a DWG: a spacing, and one part with all the rows.
    let mut whole = Table::new(Vector3::ZERO, 3, 2);
    whole.break_spacing = 2.0;
    whole.break_ranges = vec![TableBreakRange {
        position: Vector3::ZERO,
        start_row: 0,
        end_row: 2,
    }];
    let (document, handle) = drawing(whole);
    let back = through_dxf(&document);
    assert!(table(&back, handle).break_options.is_empty());
    assert_eq!(values(&back, handle)[0], XRecordEntry::int16(70, 2));
}

/// As in AutoCAD's files: the table holds the first part's six rows, and a further table that the record lists
/// draws the other four.
fn in_two_tables() -> (CadDocument, Handle) {
    let (document, handle) = drawing(broken());
    let mut document = through_dxf(&document);
    let further = Table::new(Vector3::new(19.0, 0.0, 0.0), 4, 2);
    let part = document
        .add_entity(EntityType::Table(Box::new(further)))
        .unwrap();
    list_part(&mut document, handle, Some(part));
    (document, handle)
}

/// Leaves six rows in the table and lists the further table, or none, at the end of its record.
fn list_part(document: &mut CadDocument, handle: Handle, part: Option<Handle>) {
    let record = document
        .xrecord(handle, "ACAD_XREC_ROUNDTRIP")
        .unwrap()
        .handle;
    let Some(ObjectType::XRecord(record)) = document.objects.get_mut(&record) else {
        panic!("the record is lost");
    };
    if let Some(part) = part {
        let count = record.entries.iter().rposition(|entry| entry.code == 90);
        let listed = [XRecordEntry::int32(90, 1), XRecordEntry::handle(330, part)];
        record
            .entries
            .splice(count.unwrap()..=count.unwrap(), listed);
    }
    let Some(EntityType::Table(table)) = document.get_entity_mut(handle) else {
        panic!("the table is lost");
    };
    table.rows.truncate(6);
}

/// No break of the table names a row that it does not have.
fn assert_consistent(document: &CadDocument, handle: Handle) {
    let table = table(document, handle);
    assert_eq!(table.rows.len(), 6);
    assert!(table.break_options.is_empty());
    assert!(table.break_data.is_empty());
    let last = table.break_ranges.iter().map(|range| range.end_row).max();
    assert!(last.unwrap_or(0) < 6, "{:?}", table.break_ranges);
}

#[test]
fn a_part_drawn_by_a_further_table_gives_no_breaks_to_the_first() {
    let (document, handle) = in_two_tables();
    let record = values(&document, handle);
    let read = through_dxf(&document);
    assert_consistent(&read, handle);
    assert_eq!(values(&read, handle), record);
    let again = through_dxf(&read);
    assert_consistent(&again, handle);
    assert_eq!(values(&again, handle), record);

    let bytes = DwgWriter::write_to_vec(&read).unwrap();
    let dwg = DwgReader::from_stream(Cursor::new(bytes)).read().unwrap();
    assert_consistent(&dwg, handle);
}

#[test]
fn a_range_past_the_last_row_gives_no_breaks() {
    let (document, handle) = drawing(broken());
    let mut document = through_dxf(&document);
    list_part(&mut document, handle, None);
    let record = values(&document, handle);
    let read = through_dxf(&document);
    assert_consistent(&read, handle);
    assert_eq!(values(&read, handle), record);
}
