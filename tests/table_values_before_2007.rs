//! A TABLECONTENT value in DXF before AC1021 (R2000, R2004) is its type
//! (90) and the groups of that type, with no flags (93) before it and no
//! `304 ACVALUE_END` after it. Only the AC1021+ value form has the flags and
//! the end marker. The writer must leave the marker out before AC1021, and
//! the reader must end such a value at its last group instead of reading on
//! to the next `ACVALUE_END`.

use std::io::Cursor;

use acadrust::entities::{CellValue, Table, TableCustomData};
use acadrust::objects::ObjectType;
use acadrust::{CadDocument, DxfReader, DxfVersion, DxfWriter, Vector3};
use std::fmt::Write as _;

const TEXTS: [[&str; 2]; 2] = [["Name", "Size"], ["Door", "Window"]];
const DATA_KEY: &str = "CELL_TAG";
const DATA_VALUE: f64 = 42.5;
const OLDER: [DxfVersion; 2] = [DxfVersion::AC1015, DxfVersion::AC1018];
const NEWER: [DxfVersion; 2] = [DxfVersion::AC1021, DxfVersion::AC1032];

/// A document at `version` with one TABLECONTENT object: two rows of two
/// text cells, the first cell with one numeric custom data item.
fn document(version: DxfVersion) -> CadDocument {
    let mut doc = CadDocument::with_version(version);
    let mut table = Table::new(Vector3::ZERO, TEXTS.len(), TEXTS[0].len());
    for (r, row) in TEXTS.iter().enumerate() {
        for (c, text) in row.iter().enumerate() {
            assert!(table.set_cell_text(r, c, text));
        }
    }
    table.rows[0].cells[0]
        .custom_data_items
        .push(TableCustomData {
            name: DATA_KEY.to_string(),
            value: CellValue::number(DATA_VALUE),
        });
    table.common.handle = doc.allocate_handle();
    doc.objects
        .insert(table.common.handle, ObjectType::TableContent(Box::new(table)));
    doc
}

/// The group pairs of a DXF text file, codes and values trimmed.
fn pairs(dxf: &[u8]) -> Vec<(i32, String)> {
    let text = String::from_utf8_lossy(dxf);
    let lines: Vec<&str> = text.lines().collect();
    lines
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| {
            (
                pair[0].trim().parse().expect("group code"),
                pair[1].trim().to_string(),
            )
        })
        .collect()
}

/// The groups of the TABLECONTENT record.
fn table_content_groups(dxf: &[u8]) -> Vec<(i32, String)> {
    let pairs = pairs(dxf);
    let start = pairs
        .iter()
        .position(|(code, value)| *code == 0 && value == "TABLECONTENT")
        .expect("a TABLECONTENT record");
    pairs[start + 1..]
        .iter()
        .take_while(|(code, _)| *code != 0)
        .cloned()
        .collect()
}

fn end_markers(groups: &[(i32, String)]) -> usize {
    groups
        .iter()
        .filter(|(code, value)| *code == 304 && value == "ACVALUE_END")
        .count()
}

/// The DXF of `doc` with every `304 ACVALUE_END` pair taken out: the value
/// layout of an R2000/R2004 DXF.
fn without_end_markers(dxf: &[u8]) -> Vec<u8> {
    let mut text = String::new();
    for (code, value) in pairs(dxf) {
        if code == 304 && value == "ACVALUE_END" {
            continue;
        }
        writeln!(text, "{code}\n{value}").unwrap();
    }
    text.into_bytes()
}

fn write(doc: &CadDocument) -> Vec<u8> {
    DxfWriter::new(doc).write_to_vec().expect("DXF write")
}

fn read(dxf: Vec<u8>) -> CadDocument {
    DxfReader::from_reader(Cursor::new(dxf))
        .expect("DXF open")
        .read()
        .expect("DXF read")
}

/// Each row's cell texts, and each cell's custom data, of the document's
/// TABLECONTENT objects.
/// A cell's text and its custom data items (name, number).
type Cell = (String, Vec<(String, f64)>);

fn cells(doc: &CadDocument) -> Vec<Vec<Cell>> {
    doc.objects
        .values()
        .filter_map(|object| match object {
            ObjectType::TableContent(table) => Some(table),
            _ => None,
        })
        .flat_map(|table| &table.rows)
        .map(|row| {
            row.cells
                .iter()
                .map(|cell| {
                    let text = cell
                        .contents
                        .first()
                        .map(|content| content.value.text.clone())
                        .unwrap_or_default();
                    let data = cell
                        .custom_data_items
                        .iter()
                        .map(|item| (item.name.clone(), item.value.numeric_value))
                        .collect();
                    (text, data)
                })
                .collect()
        })
        .collect()
}

#[test]
fn table_values_have_no_end_marker_before_ac1021() {
    for version in OLDER {
        let groups = table_content_groups(&write(&document(version)));
        assert_eq!(end_markers(&groups), 0, "{version:?}: {groups:?}");
        assert!(
            groups.iter().any(|(_, value)| value == "Window"),
            "{version:?}: the cell values are still written"
        );
        assert!(
            groups.iter().any(|(_, value)| value == DATA_KEY),
            "{version:?}: the custom data is still written"
        );
    }
}

#[test]
fn table_values_keep_the_end_marker_from_ac1021() {
    for version in NEWER {
        let groups = table_content_groups(&write(&document(version)));
        // Four cell values and one custom data value.
        assert_eq!(end_markers(&groups), 5, "{version:?}: {groups:?}");
    }
}

#[test]
fn table_values_without_end_marker_are_read_whole() {
    for version in OLDER {
        let doc = document(version);
        let expected = cells(&doc);
        assert_eq!(expected.len(), TEXTS.len());
        let dxf = without_end_markers(&write(&doc));
        assert_eq!(end_markers(&table_content_groups(&dxf)), 0);
        assert_eq!(cells(&read(dxf)), expected, "{version:?}");
    }
}

#[test]
fn table_values_round_trip_in_every_dxf_version() {
    for version in OLDER.into_iter().chain(NEWER) {
        let doc = document(version);
        assert_eq!(cells(&read(write(&doc))), cells(&doc), "{version:?}");
    }
}
