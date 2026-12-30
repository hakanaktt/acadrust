//! Regression: TABLES records whose `0 TABLE / 2 <name>` head is missing.
//!
//! Damaged or hand-written DXF files sometimes emit the rows of a symbol table
//! (here BLOCK_RECORD) directly after the previous `ENDTAB`. ezdxf's recover
//! mode and AutoCAD's RECOVER still read those rows. Skipping them used to
//! re-create every block record with fresh handles, re-bind the layouts to the
//! wrong block records and drop the entities of the active paper space, so a
//! paper-space sheet rendered empty (ezdxf `integration_tests/data/recover02.dxf`).

use acadrust::entities::Line;
use acadrust::objects::ObjectType;
use acadrust::types::Vector3;
use acadrust::types::{DxfVersion, Handle};
use acadrust::{CadDocument, DxfReader, DxfReaderConfiguration, DxfWriter, EntityType};
use std::collections::BTreeMap;
use std::io::Cursor;

fn sample_bytes() -> Vec<u8> {
    let mut doc = CadDocument::new();
    doc.version = DxfVersion::AC1032;
    doc.add_layout("Sheet").expect("add layout");
    doc.add_entity(EntityType::Line(Line::from_points(
        Vector3::ZERO,
        Vector3::new(5.0, 0.0, 0.0),
    )))
    .expect("model line");
    doc.add_entity_to_layout(
        EntityType::Line(Line::from_points(
            Vector3::ZERO,
            Vector3::new(0.0, 3.0, 0.0),
        )),
        "Sheet",
    )
    .expect("sheet line");
    DxfWriter::new(&doc)
        .with_version(DxfVersion::AC1032)
        .write_to_vec()
        .expect("write dxf")
}

/// Remove the `0 TABLE / 2 BLOCK_RECORD` head and the table header pairs up to
/// the first `0 BLOCK_RECORD` row, keeping the rows and the closing ENDTAB.
fn strip_block_record_table_head(bytes: &[u8]) -> Vec<u8> {
    let text = String::from_utf8(bytes.to_vec()).expect("ascii dxf");
    let lines: Vec<&str> = text.split('\n').collect();
    let mut out: Vec<&str> = Vec::with_capacity(lines.len());
    let mut i = 0;
    let mut stripped = false;
    while i < lines.len() {
        let is_head = !stripped
            && i + 3 < lines.len()
            && lines[i].trim() == "0"
            && lines[i + 1].trim() == "TABLE"
            && lines[i + 2].trim() == "2"
            && lines[i + 3].trim() == "BLOCK_RECORD";
        if is_head {
            let mut j = i + 4;
            while j + 1 < lines.len()
                && !(lines[j].trim() == "0" && lines[j + 1].trim() == "BLOCK_RECORD")
            {
                j += 2;
            }
            i = j;
            stripped = true;
            continue;
        }
        out.push(lines[i]);
        i += 1;
    }
    assert!(stripped, "writer emitted no BLOCK_RECORD table head");
    out.join("\n").into_bytes()
}

fn read(bytes: Vec<u8>) -> CadDocument {
    DxfReader::from_reader(Cursor::new(bytes))
        .expect("open dxf")
        .with_configuration(DxfReaderConfiguration {
            failsafe: true,
            ..Default::default()
        })
        .read()
        .expect("parse dxf")
}

fn block_records(doc: &CadDocument) -> BTreeMap<String, Handle> {
    doc.block_records
        .iter()
        .map(|br| (br.name.clone(), br.handle))
        .collect()
}

fn layouts(doc: &CadDocument) -> BTreeMap<String, Handle> {
    doc.objects
        .values()
        .filter_map(|o| match o {
            ObjectType::Layout(l) => Some((l.name.clone(), l.block_record)),
            _ => None,
        })
        .collect()
}

fn owner_counts(doc: &CadDocument) -> BTreeMap<Handle, usize> {
    let mut out = BTreeMap::new();
    for e in doc.entities() {
        *out.entry(e.common().owner_handle).or_insert(0) += 1;
    }
    out
}

#[test]
fn headless_block_record_rows_keep_handles_layouts_and_paper_entities() {
    let bytes = sample_bytes();
    let intact = read(bytes.clone());
    let headless = read(strip_block_record_table_head(&bytes));

    assert_eq!(block_records(&headless), block_records(&intact));
    assert_eq!(layouts(&headless), layouts(&intact));
    assert_eq!(owner_counts(&headless), owner_counts(&intact));
    assert_eq!(
        headless.header.model_space_block_handle,
        intact.header.model_space_block_handle
    );
    assert_eq!(
        headless.header.paper_space_block_handle,
        intact.header.paper_space_block_handle
    );

    let sheet_br = layouts(&headless)["Sheet"];
    let sheet_lines = headless
        .entities()
        .filter(|e| e.common().owner_handle == sheet_br && matches!(e, EntityType::Line(_)))
        .count();
    assert_eq!(
        sheet_lines, 1,
        "the paper-space line must stay on its sheet"
    );
}
