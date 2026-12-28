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

use acadrust::entities::table::{CellType, CellValue, CellValueType, TableCellContentType};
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

fn add_block(doc: &mut CadDocument, name: &str) -> acadrust::types::Handle {
    let mut block = BlockRecord::new(name);
    block.handle = doc.allocate_handle();
    block.block_entity_handle = doc.allocate_handle();
    block.block_end_handle = doc.allocate_handle();
    let handle = block.handle;
    doc.block_records.add(block).unwrap();
    handle
}

/// The items that are not the empty value R2007 adds to a block cell.
fn real_items(doc: &CadDocument, column: usize) -> Vec<Item> {
    items(doc, column)
        .into_iter()
        .filter(|i| i.1.is_some() || !i.2.is_empty())
        .collect()
}

fn stand_in() -> Vec<Item> {
    vec![(
        TableCellContentType::Block,
        Some("*U90".into()),
        String::new(),
    )]
}

/// Two different symbols and a label come back in the record's order.
#[test]
fn distinct_items_keep_their_order() {
    each_version(|v| {
        let mut doc = with_content_record(v);
        let door = add_block(&mut doc, "door");
        let symbol = content_record(&mut doc).rows[0].cells[0].contents[0]
            .block_handle
            .unwrap();
        content_record(&mut doc).rows[0].cells[0].contents = vec![
            CellContent::block(door),
            CellContent::block(symbol),
            CellContent::text("FD60"),
        ];
        let want = vec![
            (
                TableCellContentType::Block,
                Some("door".into()),
                String::new(),
            ),
            (
                TableCellContentType::Block,
                Some("symbol".into()),
                String::new(),
            ),
            (TableCellContentType::Value, None, "FD60".into()),
        ];
        same(items(&through_dwg(&doc), 0), want)
    });
}

/// Control: a cell with one dynamic block also shows an anonymous block, but
/// its record lists one item, so it stays as the entity has it.
#[test]
fn a_cell_with_one_dynamic_block_stays_as_it_is() {
    each_version(|v| {
        let mut doc = with_content_record(v);
        let dynamic = add_block(&mut doc, "*U91");
        let handle = table(&doc).common.handle;
        if let Some(EntityType::Table(t)) = doc.get_entity_mut(handle) {
            t.rows[0].cells[3] = TableCell::block(dynamic);
        }
        same(
            real_items(&through_dwg(&doc), 3),
            vec![(
                TableCellContentType::Block,
                Some("*U91".into()),
                String::new(),
            )],
        )
    });
}

/// Control: with no content record the stand-in stays.
#[test]
fn a_missing_content_record_leaves_the_cells_alone() {
    each_version(|v| {
        let mut doc = with_content_record(v);
        let dictionary = table(&doc).common.xdictionary_handle.unwrap();
        if let Some(ObjectType::Dictionary(entries)) = doc.objects.get_mut(&dictionary) {
            entries.remove("ACAD_XREC_ROUNDTRIP");
        }
        let read = through_dwg(&doc);
        // The file that is read has no record either.
        let dictionary = table(&read).common.xdictionary_handle;
        let linked = dictionary.and_then(|d| match read.objects.get(&d) {
            Some(ObjectType::Dictionary(entries)) => entries.get("ACAD_XREC_ROUNDTRIP"),
            _ => None,
        });
        same(linked, None)?;
        same(real_items(&read, 0), stand_in())
    });
}

/// Row count, column count and the cell count of each row.
fn shape(t: &Table) -> (usize, usize, Vec<usize>) {
    (
        t.rows.len(),
        t.columns.len(),
        t.rows.iter().map(|r| r.cells.len()).collect(),
    )
}

/// Control: a record with another row count, column count or cell count in a
/// row is not used.
#[test]
fn a_content_record_of_another_size_leaves_the_cells_alone() {
    type Change = fn(&mut Table);
    let changes: [(&str, Change); 3] = [
        ("an extra row", |t| t.rows.push(t.rows[0].clone())),
        ("an extra column", |t| t.columns.push(t.columns[0].clone())),
        ("a short row", |t| {
            t.rows[0].cells.pop();
        }),
    ];
    each_version(|v| {
        for (name, change) in &changes {
            let mut doc = with_content_record(v);
            change(content_record(&mut doc));
            let want = shape(content_record(&mut doc));
            let mut read = through_dwg(&doc);
            // The file that is read has the changed record.
            same(shape(content_record(&mut read)), want)
                .and_then(|()| same(real_items(&read, 0), stand_in()))
                .map_err(|e| format!("{name}: {e}"))?;
        }
        Ok(())
    });
}

/// Control: the restored cell takes its items from the record, and keeps the
/// entity's own cell settings where the record disagrees. From R2010 the
/// entity cell has settings of its own, so it gets values that are not the
/// defaults there.
#[test]
fn a_restored_cell_keeps_the_entity_cell_settings() {
    each_version(|v| {
        let mut doc = with_content_record(v);
        let handle = table(&doc).common.handle;
        if v >= DxfVersion::AC1024 {
            if let Some(EntityType::Table(t)) = doc.get_entity_mut(handle) {
                let cell = &mut t.rows[0].cells[0];
                // Any values that round-trip will do; 2 need not name a real cell style.
                (cell.tooltip, cell.custom_data, cell.style_id) = ("own tip".into(), 11, 2);
            }
        }
        let settings = |cell: &TableCell| (cell.tooltip.clone(), cell.custom_data, cell.style_id);
        let own = settings(&table(&doc).rows[0].cells[0]);
        let stale = ("stale record".to_string(), own.1 + 7, own.2 + 3);
        let record = &mut content_record(&mut doc).rows[0].cells[0];
        (record.tooltip, record.custom_data, record.style_id) = stale.clone();
        let mut read = through_dwg(&doc);
        // The disagreement is in the file that is read.
        same(settings(&content_record(&mut read).rows[0].cells[0]), stale)?;
        same(items(&read, 0), expected())?;
        same(settings(&table(&read).rows[0].cells[0]), own)
    });
}

/// Control: saved again and reopened, the file still holds every item of the
/// cell in its content record, R2007 included. Below R2010 the entity then
/// holds what acadrust's writer puts there (see the second-save test above).
#[test]
fn a_second_save_keeps_the_items_in_the_file() {
    each_version(|v| {
        let mut read = through_dwg(&through_dwg(&with_content_record(v)));
        let cell = content_record(&mut read).rows[0].cells[0].clone();
        same(items_of(&read, &cell), expected())
    });
}

/// A record that starts with the label keeps that order, and the cell stays a
/// block cell, as the DWG reader types a cell with a block in it.
#[test]
fn a_label_first_cell_keeps_its_order_and_type() {
    each_version(|v| {
        let mut doc = with_content_record(v);
        content_record(&mut doc).rows[0].cells[0]
            .contents
            .rotate_left(2);
        let read = through_dwg(&doc);
        let mut want = expected();
        want.rotate_left(2);
        same(items(&read, 0), want)?;
        same(table(&read).rows[0].cells[0].cell_type, CellType::Block)
    });
}

/// Control: a number beside the anonymous block is an item of the cell, not
/// the empty value R2007 adds, so the cell stays as the entity has it. R2007
/// and later: before R2007 a block cell has no value slot, so the number is
/// not in the file.
#[test]
fn a_number_beside_an_anonymous_block_stays() {
    each_version(|v| {
        if v < DxfVersion::AC1021 {
            return Ok(());
        }
        let mut doc = with_content_record(v);
        let handle = table(&doc).common.handle;
        if let Some(EntityType::Table(t)) = doc.get_entity_mut(handle) {
            let mut number = CellContent::text("");
            number.value = CellValue::number(5.0);
            // Unformatted: no text to show, only the number.
            number.value.formatted_value.clear();
            t.rows[0].cells[0].contents.push(number);
        }
        let read = through_dwg(&doc);
        let numbers: Vec<f64> = table(&read).rows[0].cells[0]
            .contents
            .iter()
            .filter(|c| c.value.value_type == CellValueType::Double)
            .map(|c| c.value.numeric_value)
            .collect();
        same(numbers, vec![5.0])?;
        same(real_items(&read, 0), stand_in())
    });
}

/// AutoCAD's R2007 files put an empty text value beside the stand-in (acadrust's
/// writer an untyped one); that is not an item of the cell either. R2007 and
/// later, where a block cell has a value slot.
#[test]
fn an_empty_text_beside_the_stand_in_is_not_an_item() {
    each_version(|v| {
        if v < DxfVersion::AC1021 {
            return Ok(());
        }
        let mut doc = with_content_record(v);
        let handle = table(&doc).common.handle;
        if let Some(EntityType::Table(t)) = doc.get_entity_mut(handle) {
            t.rows[0].cells[0].contents.push(CellContent::text(""));
        }
        same(items(&through_dwg(&doc), 0), expected())
    });
}

/// A record that lists only labels makes the restored cell a text cell.
#[test]
fn a_cell_of_labels_only_becomes_a_text_cell() {
    each_version(|v| {
        let mut doc = with_content_record(v);
        content_record(&mut doc).rows[0].cells[0].contents =
            vec![CellContent::text("FD60"), CellContent::text("FD90")];
        let read = through_dwg(&doc);
        let texts: Vec<String> = items(&read, 0).into_iter().map(|i| i.2).collect();
        same(texts, vec!["FD60".to_string(), "FD90".to_string()])?;
        same(table(&read).rows[0].cells[0].cell_type, CellType::Text)
    });
}
