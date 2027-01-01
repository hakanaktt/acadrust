//! A table cell of several contents is shown by a block of its own
//! (`TableCell::geometry_handle`). AutoCAD's DXF names it twice: the cell of the
//! content record (TABLECONTENT) has `330` <block record>, and the cell of
//! ACAD_TABLE is a block cell of it.

use std::io::Cursor;

use acadrust::entities::{CellContent, EntityType, Table, TableCell};
use acadrust::tables::BlockRecord;
use acadrust::types::{DxfVersion, Vector3};
use acadrust::{CadDocument, DxfReader, DxfWriter, Handle};

const VERSIONS: [DxfVersion; 3] = [DxfVersion::AC1021, DxfVersion::AC1027, DxfVersion::AC1032];

fn block(doc: &mut CadDocument, name: &str) -> Handle {
    let mut block = BlockRecord::new(name);
    block.handle = doc.allocate_handle();
    block.block_entity_handle = doc.allocate_handle();
    block.block_end_handle = doc.allocate_handle();
    let handle = block.handle;
    doc.block_records.add(block).unwrap();
    handle
}

/// One cell: two blocks and a text, shown by `*U1`. Returns the two handles.
fn document(version: DxfVersion) -> (CadDocument, Handle, Handle) {
    let mut doc = CadDocument::with_version(version);
    let symbol = block(&mut doc, "symbol");
    let shown = block(&mut doc, "*U1");
    let mut table = Table::new(Vector3::ZERO, 1, 1);
    let mut cell = TableCell::block(symbol);
    cell.contents
        .extend([CellContent::block(symbol), CellContent::text("label")]);
    cell.geometry_handle = Some(shown);
    table.rows[0].cells[0] = cell;
    doc.add_entity(EntityType::Table(Box::new(table))).unwrap();
    (doc, symbol, shown)
}

fn pairs(doc: &CadDocument) -> Vec<(String, String)> {
    let text = String::from_utf8(DxfWriter::new(doc).write_to_vec().unwrap()).unwrap();
    let lines: Vec<&str> = text.lines().map(str::trim).collect();
    lines
        .chunks(2)
        .map(|pair| (pair[0].to_string(), pair.get(1).unwrap_or(&"").to_string()))
        .collect()
}

fn is(pair: &(String, String), code: &str, value: &str) -> bool {
    pair.0 == code && pair.1 == value
}

/// The groups of the first cell of the content record, after `TABLECELL_BEGIN`.
fn content_cell(doc: &CadDocument) -> Vec<(String, String)> {
    let pairs = pairs(doc);
    let from = pairs
        .iter()
        .position(|p| is(p, "1", "TABLECELL_BEGIN"))
        .expect("the cell of the content record");
    pairs[from + 1..]
        .iter()
        .take_while(|p| !is(p, "309", "TABLECELL_END"))
        .cloned()
        .collect()
}

/// The groups of the ACAD_TABLE record from its first cell on.
fn table_cells(doc: &CadDocument) -> Vec<(String, String)> {
    let pairs = pairs(doc);
    let from = pairs
        .iter()
        .position(|p| is(p, "0", "ACAD_TABLE"))
        .expect("the table");
    pairs[from + 1..]
        .iter()
        .take_while(|p| p.0 != "0")
        .skip_while(|p| p.0 != "171")
        .cloned()
        .collect()
}

fn hex(handle: Handle) -> String {
    format!("{:X}", handle.value())
}

#[test]
fn the_content_record_names_the_block_of_a_cell_of_several_contents() {
    for version in VERSIONS {
        let (doc, _, shown) = document(version);
        let cell = content_cell(&doc);
        assert!(
            cell.iter().any(|p| is(p, "330", &hex(shown))),
            "{version:?}: {cell:?}"
        );
    }
}

#[test]
fn the_table_record_writes_such_a_cell_as_a_cell_of_that_block() {
    for version in VERSIONS {
        let (doc, _, shown) = document(version);
        let cell = table_cells(&doc);
        assert_eq!(cell.first().map(|p| p.1.as_str()), Some("2"), "{version:?}");
        assert!(
            cell.iter().any(|p| is(p, "340", &hex(shown))),
            "{version:?}: {cell:?}"
        );
    }
}

#[test]
fn a_dxf_read_back_keeps_the_block_and_the_contents() {
    for version in VERSIONS {
        let (doc, symbol, shown) = document(version);
        for binary in [false, true] {
            let mut writer = DxfWriter::new(&doc);
            writer.set_binary(binary);
            let back = DxfReader::from_reader(Cursor::new(writer.write_to_vec().unwrap()))
                .unwrap()
                .read()
                .unwrap();
            let table = back
                .entities()
                .find_map(|e| match e {
                    EntityType::Table(t) => Some(t),
                    _ => None,
                })
                .unwrap();
            let cell = &table.rows[0].cells[0];
            assert_eq!(cell.geometry_handle, Some(shown), "{version:?} {binary}");
            assert_eq!(cell.contents.len(), 3, "{version:?} {binary}");
            assert_eq!(cell.contents[0].block_handle, Some(symbol));
            assert_eq!(cell.contents[2].value.text, "label");
        }
    }
}

/// A cell of one block names no second block.
#[test]
fn a_cell_of_one_content_names_its_own_block_only() {
    for version in VERSIONS {
        let (mut doc, symbol, shown) = document(version);
        let table = doc
            .entities()
            .find_map(|e| match e {
                EntityType::Table(t) => Some(t.common.handle),
                _ => None,
            })
            .unwrap();
        let Some(EntityType::Table(table)) = doc.get_entity_mut(table) else {
            panic!("the table");
        };
        table.rows[0].cells[0].contents.truncate(1);
        assert!(!content_cell(&doc).iter().any(|p| p.0 == "330"));
        let cell = table_cells(&doc);
        assert!(cell.iter().any(|p| is(p, "340", &hex(symbol))), "{version:?}");
        assert!(!cell.iter().any(|p| is(p, "340", &hex(shown))), "{version:?}");
    }
}
