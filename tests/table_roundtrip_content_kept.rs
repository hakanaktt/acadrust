//! The newer content of a table (TABLECONTENT, in a record beside the ACAD_TABLE of a DXF) is not the table over
//! again. In AutoCAD 2025's files
//!
//! * a cell with a field names a copy of the field there, which the content owns. The table's own field belongs to
//!   the text of its block; when the content names that one, AutoCAD takes it from its owner, and its audit reports
//!   "Owner Id != Dictionary Id" and "Dictionary Reactor Missing" for each;
//! * a broken table has all its rows there, and the ACAD_TABLE only those of its first part (6 of 12 in the drawing
//!   looked at). Its record (70 = 1) says where each part goes and ends.

use acadrust::entities::{CellContent, EntityType, Table, TableCellContentType};
use acadrust::objects::{Field, ObjectType, XRecord, XRecordValue};
use acadrust::types::{DxfVersion, Vector3};
use acadrust::{CadDocument, DxfReader, DxfWriter, Handle};
use std::io::Cursor;

fn through_dxf(doc: &CadDocument) -> CadDocument {
    let bytes = DxfWriter::new(doc).write_to_vec().unwrap();
    DxfReader::from_reader(Cursor::new(bytes))
        .unwrap()
        .read()
        .unwrap()
}

/// A table of three rows as a DXF has it: with its record and content.
fn with_content() -> CadDocument {
    let mut doc = CadDocument::with_version(DxfVersion::AC1032);
    let mut table = Table::new(Vector3::ZERO, 3, 2);
    for (row, text) in ["one", "two", "three"].into_iter().enumerate() {
        table.set_cell_text(row, 0, text);
    }
    doc.add_entity(EntityType::Table(Box::new(table))).unwrap();
    through_dxf(&doc)
}

fn table_handle(doc: &CadDocument) -> Handle {
    doc.entities()
        .find(|e| matches!(e, EntityType::Table(_)))
        .expect("the table")
        .common()
        .handle
}

fn content(doc: &CadDocument) -> (Handle, &Table) {
    doc.objects
        .iter()
        .find_map(|(handle, object)| match object {
            ObjectType::TableContent(content) => Some((*handle, content.as_ref())),
            _ => None,
        })
        .expect("the content")
}

fn record_mut(doc: &mut CadDocument) -> &mut XRecord {
    doc.objects
        .values_mut()
        .find_map(|object| match object {
            ObjectType::XRecord(record)
                if record
                    .entries
                    .iter()
                    .any(|e| e.value.as_string() == Some("ACAD_ROUNDTRIP_2008_TABLE_ENTITY")) =>
            {
                Some(record)
            }
            _ => None,
        })
        .expect("the table's record")
}

fn numbers(doc: &mut CadDocument) -> Vec<i32> {
    record_mut(doc)
        .entries
        .iter()
        .filter(|e| e.code == 90)
        .filter_map(|e| match e.value {
            XRecordValue::Int32(value) => Some(value),
            _ => None,
        })
        .collect()
}

fn field(doc: &mut CadDocument, owner: Handle) -> Handle {
    let handle = doc.allocate_handle();
    let field = Field {
        handle,
        owner,
        evaluator_id: "AcExpr".into(),
        code: "\\AcExpr (1+1)".into(),
        ..Default::default()
    };
    doc.objects
        .insert(handle, ObjectType::Field(Box::new(field)));
    handle
}

/// The item of a cell with a field, as a DWG has it.
fn name_field(item: &mut CellContent, field: Handle) {
    item.content_type = TableCellContentType::Field;
    item.field_handle = Some(field);
}

/// A table with a formula, its field and the content's own copy of it.
fn with_field() -> (CadDocument, Handle, Handle) {
    let mut doc = with_content();
    let (table, (content_handle, _)) = (table_handle(&doc), content(&doc));
    let shown = field(&mut doc, table);
    let copy = field(&mut doc, content_handle);
    let Some(EntityType::Table(entity)) = doc.get_entity_mut(table) else {
        panic!("the table");
    };
    name_field(&mut entity.rows[1].cells[0].contents[0], shown);
    let Some(ObjectType::TableContent(inner)) = doc.objects.get_mut(&content_handle) else {
        panic!("the content");
    };
    name_field(&mut inner.rows[1].cells[0].contents[0], copy);
    inner.field_handles = vec![copy];
    (doc, shown, copy)
}

#[test]
fn a_cells_field_in_the_content_stays_the_contents_own() {
    let (doc, shown, copy) = with_field();
    let back = through_dxf(&doc);
    let named = content(&back).1.rows[1].cells[0].contents[0].field_handle;
    assert_eq!(named, Some(copy), "the table's own is {shown:?}");
}

/// Groups 92 and 360 of its section AcDbLinkedTableData.
#[test]
fn the_content_lists_the_fields_it_owns() {
    let (doc, _, copy) = with_field();
    let back = through_dxf(&doc);
    assert_eq!(content(&back).1.field_handles, [copy]);
}

/// A field taken out of the table goes from the list.
#[test]
fn a_field_the_table_no_longer_has_is_not_listed() {
    let (mut doc, _, _) = with_field();
    let handle = table_handle(&doc);
    let Some(EntityType::Table(table)) = doc.get_entity_mut(handle) else {
        panic!("the table");
    };
    table.set_cell_text(1, 0, "plain");
    let back = through_dxf(&doc);
    let inner = content(&back).1;
    assert_eq!(inner.rows[1].cells[0].contents[0].field_handle, None);
    assert!(inner.field_handles.is_empty());
}

/// The table of a DWG has no content record: the one a DXF gets has a copy of
/// the field, with a copy of the field in it, as AutoCAD's.
#[test]
fn a_new_content_gets_its_own_copy_of_a_field() {
    let mut doc = CadDocument::with_version(DxfVersion::AC1032);
    let mut table = Table::new(Vector3::ZERO, 3, 2);
    table.set_cell_text(1, 0, "2");
    let handle = doc.add_entity(EntityType::Table(Box::new(table))).unwrap();
    let shown = field(&mut doc, handle);
    let inside = field(&mut doc, shown);
    if let Some(ObjectType::Field(outer)) = doc.objects.get_mut(&shown) {
        outer.evaluator_id = "_text".into();
        outer.code = "%<\\_FldIdx 0>%".into();
        outer.child_fields = vec![inside];
    }
    let Some(EntityType::Table(entity)) = doc.get_entity_mut(handle) else {
        panic!("the table");
    };
    name_field(&mut entity.rows[1].cells[0].contents[0], shown);

    let back = through_dxf(&doc);
    let (content_handle, inner) = content(&back);
    let copy = inner.rows[1].cells[0].contents[0]
        .field_handle
        .expect("the content's cell has a field");
    assert_ne!(copy, shown, "it is the table's own");
    assert_eq!(inner.field_handles, [copy]);
    let get = |handle: Handle| match back.objects.get(&handle) {
        Some(ObjectType::Field(field)) => field,
        other => panic!("no field, but {other:?}"),
    };
    assert_eq!(get(copy).owner, content_handle);
    assert_eq!(get(copy).code, "%<\\_FldIdx 0>%");
    let [child] = get(copy).child_fields[..] else {
        panic!("the copy has no field in it");
    };
    assert_ne!(child, inside);
    assert_eq!(get(child).owner, copy);
    assert_eq!(get(child).evaluator_id, "AcExpr");
    assert_eq!(get(shown).owner, handle, "the table's stays its own");
}

/// The first part of a broken table: the table has 3 rows, its content 5.
fn broken() -> CadDocument {
    let mut doc = with_content();
    let handle = content(&doc).0;
    let Some(ObjectType::TableContent(inner)) = doc.objects.get_mut(&handle) else {
        panic!("the content");
    };
    for text in ["four", "five"] {
        let mut row = inner.rows[2].clone();
        row.cells[0].set_text(text);
        inner.rows.push(row);
    }
    let geometry = record_mut(&mut doc)
        .entries
        .iter()
        .find(|e| e.code == 361)
        .cloned()
        .expect("the geometry");
    let record = record_mut(&mut doc);
    record.entries.truncate(2); // the marker and the content
    record.add_int16(70, 1);
    for (code, value) in [(90, 3), (90, 1), (90, 7), (90, 0), (90, 1)] {
        record.add_int32(code, value);
    }
    record.entries.push(geometry);
    doc
}

#[test]
fn a_broken_table_keeps_the_rows_of_its_other_parts() {
    let back = through_dxf(&broken());
    let rows = &content(&back).1.rows;
    let words: Vec<&str> = rows.iter().map(|r| r.cells[0].text_value()).collect();
    assert_eq!(words, ["one", "two", "three", "four", "five"]);
}

#[test]
fn a_broken_tables_record_is_left_as_it_is() {
    let mut back = through_dxf(&broken());
    assert_eq!(numbers(&mut back), [3, 1, 7, 0, 1]);
}

/// An edit of the table is in the content too.
#[test]
fn an_edit_of_the_first_part_reaches_the_content() {
    let mut doc = broken();
    let handle = table_handle(&doc);
    let Some(EntityType::Table(table)) = doc.get_entity_mut(handle) else {
        panic!("the table");
    };
    table.set_cell_text(1, 0, "changed");
    let back = through_dxf(&doc);
    assert_eq!(content(&back).1.rows[1].cells[0].text_value(), "changed");
}

/// The usual record (70 = 2) still ends with the last row.
#[test]
fn a_row_added_to_a_whole_table_moves_its_last_row() {
    let mut doc = with_content();
    let handle = table_handle(&doc);
    let Some(EntityType::Table(table)) = doc.get_entity_mut(handle) else {
        panic!("the table");
    };
    table.add_row();
    let mut back = through_dxf(&doc);
    assert_eq!(numbers(&mut back), [1, 0, 3]);
    assert_eq!(content(&back).1.rows.len(), 4);
}
