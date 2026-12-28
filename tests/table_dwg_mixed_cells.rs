//! A table cell that holds several items (two symbols and a label) keeps them,
//! in order, when the table is read from DWG.
//!
//! AutoCAD keeps a table's cells twice: in the ACAD_TABLE entity, where a cell
//! with several items shows only a stand-in, and in the TABLECONTENT record the
//! table's `ACAD_XREC_ROUNDTRIP` record points to, which lists every item. The
//! DXF reader completes the entity from that record (#416); the DWG reader reads
//! the record but leaves the entity as it was. ACadSharp's AutoCAD-made
//! `sample_AC1015.dwg` to `sample_AC1032.dwg`, table A35, row 2 column 5, read
//! as one anonymous block and no text, while the DXF files of the same drawing
//! read as `my_block`, `my_block`, "Cell with 2 blocks".

use std::io::Cursor;

use acadrust::entities::table::TableCellContentType;
use acadrust::entities::{CellContent, EntityType, Table, TableCell};
use acadrust::objects::ObjectType;
use acadrust::tables::BlockRecord;
use acadrust::types::{DxfVersion, Vector3};
use acadrust::{CadDocument, DwgReader, DwgWriter, DxfReader, DxfWriter};

const VERSIONS: [DxfVersion; 6] = [
    DxfVersion::AC1015,
    DxfVersion::AC1018,
    DxfVersion::AC1021,
    DxfVersion::AC1024,
    DxfVersion::AC1027,
    DxfVersion::AC1032,
];

type Item = (TableCellContentType, Option<String>, String);

/// One table: a cell with two symbols and a label, an ordinary text cell, an
/// empty cell and a cell with one symbol.
fn drawing() -> CadDocument {
    let mut doc = CadDocument::with_version(DxfVersion::AC1032);
    let mut block = BlockRecord::new("symbol");
    block.handle = doc.allocate_handle();
    block.block_entity_handle = doc.allocate_handle();
    block.block_end_handle = doc.allocate_handle();
    let symbol = block.handle;
    doc.block_records.add(block).unwrap();

    let mut table = Table::new(Vector3::ZERO, 1, 4);
    table.rows[0].cells[0] = TableCell::block(symbol);
    table.rows[0].cells[0]
        .contents
        .extend([CellContent::block(symbol), CellContent::text("FD60")]);
    table.rows[0].cells[1] = TableCell::text("Single leaf");
    table.rows[0].cells[3] = TableCell::block(symbol);
    doc.add_entity(EntityType::Table(Box::new(table))).unwrap();
    doc
}

/// The drawing as AutoCAD keeps it: read back from an R2018 DXF, it carries
/// the content record beside the entity, and the entity's mixed cell holds
/// only a stand-in anonymous block, as in AutoCAD's own DWG files. It is then
/// saved as `version`.
fn with_content_record(version: DxfVersion) -> CadDocument {
    let dxf = DxfWriter::new(&drawing()).write_to_vec().unwrap();
    let mut doc = DxfReader::from_reader(Cursor::new(dxf))
        .unwrap()
        .read()
        .unwrap();
    let mut stand_in = BlockRecord::new("*U90");
    stand_in.handle = doc.allocate_handle();
    stand_in.block_entity_handle = doc.allocate_handle();
    stand_in.block_end_handle = doc.allocate_handle();
    let stand_in_handle = stand_in.handle;
    doc.block_records.add(stand_in).unwrap();
    let handle = table(&doc).common.handle;
    if let Some(EntityType::Table(t)) = doc.get_entity_mut(handle) {
        t.rows[0].cells[0] = TableCell::block(stand_in_handle);
    }
    doc.version = version;
    doc
}

fn through_dwg(doc: &CadDocument) -> CadDocument {
    let bytes = DwgWriter::write_to_vec(doc).unwrap();
    DwgReader::from_stream(Cursor::new(bytes)).read().unwrap()
}

fn table(doc: &CadDocument) -> &Table {
    doc.entities()
        .find_map(|e| match e {
            EntityType::Table(t) => Some(t.as_ref()),
            _ => None,
        })
        .unwrap()
}

/// The table's content record, found as AutoCAD links it: the table's
/// extension dictionary, its `ACAD_XREC_ROUNDTRIP` record, and there the 360
/// handle after the `ACAD_ROUNDTRIP_2008_TABLE_ENTITY` marker.
fn content_record(doc: &mut CadDocument) -> &mut Table {
    let dictionary = table(doc)
        .common
        .xdictionary_handle
        .expect("an extension dictionary");
    let Some(ObjectType::Dictionary(entries)) = doc.objects.get(&dictionary) else {
        panic!("no dictionary at {dictionary:?}");
    };
    let record = entries
        .get("ACAD_XREC_ROUNDTRIP")
        .expect("an ACAD_XREC_ROUNDTRIP record");
    let Some(ObjectType::XRecord(xrecord)) = doc.objects.get(&record) else {
        panic!("no XRECORD at {record:?}");
    };
    // This table's section: from its marker to the next 102 group.
    let content = xrecord
        .entries
        .iter()
        .skip_while(|e| {
            e.code != 102 || e.value.as_string() != Some("ACAD_ROUNDTRIP_2008_TABLE_ENTITY")
        })
        .skip(1)
        .take_while(|e| e.code != 102)
        .find(|e| e.code == 360)
        .and_then(|e| e.value.as_handle())
        .expect("a 360 handle");
    match doc.objects.get_mut(&content) {
        Some(ObjectType::TableContent(t)) => t,
        _ => panic!("no TABLECONTENT at {content:?}"),
    }
}

/// The items of a cell of the table, as (kind, block name, text).
fn items(doc: &CadDocument, column: usize) -> Vec<Item> {
    items_of(doc, &table(doc).rows[0].cells[column])
}

fn items_of(doc: &CadDocument, cell: &TableCell) -> Vec<Item> {
    cell.contents
        .iter()
        .map(|c| {
            let block = c.block_handle.and_then(|h| {
                doc.block_records
                    .iter()
                    .find(|b| b.handle == h)
                    .map(|b| b.name.clone())
            });
            (c.content_type, block, c.value.text.clone())
        })
        .collect()
}

fn expected() -> Vec<Item> {
    vec![
        (
            TableCellContentType::Block,
            Some("symbol".into()),
            String::new(),
        ),
        (
            TableCellContentType::Block,
            Some("symbol".into()),
            String::new(),
        ),
        (TableCellContentType::Value, None, "FD60".into()),
    ]
}

/// Runs `check` for every version and fails once, naming each version that failed.
fn each_version(check: impl Fn(DxfVersion) -> Result<(), String>) {
    let failed: Vec<String> = VERSIONS
        .into_iter()
        .filter_map(|v| check(v).err().map(|e| format!("{v:?}: {e}")))
        .collect();
    assert!(failed.is_empty(), "\n{}", failed.join("\n"));
}

fn same<T: PartialEq + std::fmt::Debug>(got: T, want: T) -> Result<(), String> {
    if got == want {
        Ok(())
    } else {
        Err(format!("got {got:?}, expected {want:?}"))
    }
}

/// Control: the drawing's DXF read lists the three items, and after a DWG save
/// and read the content record still lists them.
#[test]
fn the_content_record_lists_every_item_of_a_mixed_cell() {
    let dxf = DxfWriter::new(&drawing()).write_to_vec().unwrap();
    let read = DxfReader::from_reader(Cursor::new(dxf))
        .unwrap()
        .read()
        .unwrap();
    assert_eq!(items(&read, 0), expected());
    each_version(|v| {
        let mut read = through_dwg(&with_content_record(v));
        let cell = content_record(&mut read).rows[0].cells[0].clone();
        same(items_of(&read, &cell), expected())
    });
}

#[test]
fn a_mixed_cell_read_from_dwg_keeps_its_items_in_order() {
    each_version(|v| same(items(&through_dwg(&with_content_record(v)), 0), expected()));
}

/// Saved again and reopened, the mixed cell still holds its items. R2010 and
/// later only: below R2010 acadrust's writer puts the cell's first item, a
/// named block, where AutoCAD puts its stand-in, so a reader cannot tell the
/// re-saved cell from a cell with one block (a writer question, not this one).
#[test]
fn a_mixed_cell_survives_a_second_dwg_save() {
    each_version(|v| {
        if v < DxfVersion::AC1024 {
            return Ok(());
        }
        same(
            items(&through_dwg(&through_dwg(&with_content_record(v))), 0),
            expected(),
        )
    });
}

/// Control: cells with one item stay as the entity has them, also when the
/// content record says otherwise, and so does the table's layout.
#[test]
fn ordinary_cells_and_layout_follow_the_table_entity() {
    each_version(|v| {
        let mut doc = with_content_record(v);
        let record = content_record(&mut doc);
        record.columns[1].width += 10.0;
        record.rows[0].height += 10.0;
        let cells = &mut record.rows[0].cells;
        cells[1] = TableCell::text("stale record");
        cells[3].contents.push(CellContent::text("stale record"));
        let (width, height) = {
            let t = table(&doc);
            (t.columns[1].width, t.rows[0].height)
        };
        let mut read = through_dwg(&doc);
        // The disagreement is in the file that is read.
        let record = content_record(&mut read);
        same(record.columns[1].width, width + 10.0)?;
        same(record.rows[0].height, height + 10.0)?;
        same(
            record.rows[0].cells[1].contents[0].value.text.as_str(),
            "stale record",
        )?;
        same(record.rows[0].cells[3].contents.len(), 2)?;
        let texts: Vec<String> = items(&read, 1).into_iter().map(|i| i.2).collect();
        same(texts, vec!["Single leaf".to_string()])?;
        same(
            items(&read, 2)
                .iter()
                .all(|i| i.1.is_none() && i.2.is_empty()),
            true,
        )?;
        // R2007 adds an empty value to a block cell; only real items count.
        let real = |column| {
            items(&read, column)
                .into_iter()
                .filter(|i| i.1.is_some() || !i.2.is_empty())
                .collect::<Vec<_>>()
        };
        same(
            real(3),
            vec![(
                TableCellContentType::Block,
                Some("symbol".into()),
                String::new(),
            )],
        )?;
        let t = table(&read);
        same((t.columns[1].width, t.rows[0].height), (width, height))
    });
}
