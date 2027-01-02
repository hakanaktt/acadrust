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

/// Whether a table read by [`through_dwg`] keeps the bytes it was read from:
/// a session save and load keeps no read bytes.
const READ_BYTES_KEPT: bool = cfg!(not(feature = "serde"));

/// `doc` saved as DWG and read back; with serde, also through a session save
/// and load, so every test shows the reader's notes survive one.
fn through_dwg(doc: &CadDocument) -> CadDocument {
    let bytes = DwgWriter::write_to_vec(doc).unwrap();
    let read = DwgReader::from_stream(Cursor::new(bytes)).read().unwrap();
    #[cfg(feature = "serde")]
    let read = serde_json::from_str(&serde_json::to_string(&read).unwrap()).unwrap();
    read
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

/// Saved again and reopened, the mixed cell still holds its items.
#[test]
fn a_mixed_cell_survives_a_second_dwg_save() {
    each_version(|v| {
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
/// cell in its content record, R2007 included.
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

/// Saved as R2007, which keeps the block and the number, the cell does not
/// take the record's other items; R2004 and R2000, which keep only the block,
/// are refused.
#[test]
fn a_number_beside_an_anonymous_block_stays_in_an_older_version() {
    each_version(|v| {
        if v < DxfVersion::AC1024 {
            return Ok(());
        }
        let mut doc = with_content_record(v);
        let handle = table(&doc).common.handle;
        if let Some(EntityType::Table(t)) = doc.get_entity_mut(handle) {
            let mut number = CellContent::text("");
            number.value = CellValue::number(5.0);
            number.value.formatted_value.clear();
            t.rows[0].cells[0].contents.push(number);
        }
        let opened = through_dwg(&doc);
        let mut failed = Vec::new();
        for to in [DxfVersion::AC1015, DxfVersion::AC1018] {
            if let Err(e) = refused(&opened, to) {
                failed.push(format!("to {to:?}: {e}"));
            }
        }
        let reopened = saved_as(&opened, DxfVersion::AC1021);
        let numbers: Vec<f64> = table(&reopened).rows[0].cells[0]
            .contents
            .iter()
            .filter(|c| c.value.value_type == CellValueType::Double)
            .map(|c| c.value.numeric_value)
            .collect();
        if let Err(e) =
            same(real_items(&reopened, 0), stand_in()).and_then(|_| same(numbers, vec![5.0]))
        {
            failed.push(format!("to AC1021: {e}"));
        }
        if failed.is_empty() {
            Ok(())
        } else {
            Err(failed.join("; "))
        }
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

/// A DWG opened, saved in its own version and opened again shows every item,
/// distinct symbols and the label in order, and its content record lists them.
#[test]
fn a_plain_save_in_the_same_version_keeps_every_item() {
    each_version(|v| {
        let mut source = with_content_record(v);
        let door = add_block(&mut source, "door");
        let symbol = content_record(&mut source).rows[0].cells[0].contents[0]
            .block_handle
            .unwrap();
        content_record(&mut source).rows[0].cells[0].contents = vec![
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
        let opened = through_dwg(&source);
        let mut reopened = through_dwg(&opened);
        let shown = same(items(&reopened, 0), want.clone());
        let cell = content_record(&mut reopened).rows[0].cells[0].clone();
        let stored = same(items_of(&reopened, &cell), want);
        match (shown, stored) {
            (Ok(()), Ok(())) => Ok(()),
            (shown, stored) => Err(format!("shown {shown:?}; stored {stored:?}")),
        }
    });
}

/// Read from DWG, a table keeps the bytes it was read from, whether cells were
/// filled in from its content record or there was nothing to fill in; an edit
/// drops them, and the saved edit is what the next read shows.
#[test]
fn an_unedited_table_keeps_its_read_bytes_and_an_edit_drops_them() {
    each_version(|v| {
        let filled = through_dwg(&with_content_record(v));
        same(items(&filled, 0), expected())?;
        same(table(&filled).common.raw_record.is_some(), READ_BYTES_KEPT)?;

        let mut plain = with_content_record(v);
        let handle = table(&plain).common.handle;
        if let Some(EntityType::Table(t)) = plain.get_entity_mut(handle) {
            t.rows[0].cells[0] = TableCell::text("Double leaf");
        }
        let plain = through_dwg(&plain);
        same(items(&plain, 0)[0].2.clone(), "Double leaf".to_string())?;
        same(table(&plain).common.raw_record.is_some(), READ_BYTES_KEPT)?;

        let mut edited = filled;
        if let Some(EntityType::Table(t)) = edited.get_entity_mut(handle) {
            t.rows[0].cells[0] = TableCell::text("Edited");
        }
        same(table(&edited).common.raw_record.is_some(), false)?;
        same(
            items(&through_dwg(&edited), 0)[0].2.clone(),
            "Edited".to_string(),
        )
    });
}

/// An item with its formatting: kind, block, text, then height, colour,
/// scale, rotation, alignment and the override and property flags.
type Formatted = (Item, String);

fn formatted(doc: &CadDocument, cell: &TableCell) -> Vec<Formatted> {
    items_of(doc, cell)
        .into_iter()
        .zip(&cell.contents)
        .map(|(item, c)| {
            let format = format!(
                "{} {:?} {} {} {} {} {}",
                c.text_height,
                c.color,
                c.scale,
                c.rotation,
                c.alignment,
                c.format_override_flags,
                c.format_property_flags
            );
            (item, format)
        })
        .collect()
}

/// The mixed cell's items as shown and as stored, with their formatting.
fn shown_and_stored(doc: &mut CadDocument) -> (Vec<Formatted>, Vec<Formatted>) {
    let shown = formatted(doc, &table(doc).rows[0].cells[0].clone());
    let cell = content_record(doc).rows[0].cells[0].clone();
    (shown, formatted(doc, &cell))
}

fn block_named(doc: &CadDocument, name: &str) -> acadrust::types::Handle {
    doc.block_records.get(name).unwrap().handle
}

/// The drawing saved as `version` with door, symbol and a formatted label in
/// the mixed cell's content record.
fn distinct_items(version: DxfVersion) -> CadDocument {
    let mut doc = with_content_record(version);
    let door = add_block(&mut doc, "door");
    let symbol = block_named(&doc, "symbol");
    let mut label = CellContent::text("FD60");
    label.text_height = 3.5;
    label.color = acadrust::types::Color::from_index(1);
    content_record(&mut doc).rows[0].cells[0].contents =
        vec![CellContent::block(door), CellContent::block(symbol), label];
    doc
}

fn names(items: &[Formatted]) -> Vec<String> {
    items
        .iter()
        .map(|(item, _)| item.1.clone().unwrap_or_else(|| item.2.clone()))
        .collect()
}

fn check(doc: &mut CadDocument, want: &[&str]) -> Result<(), String> {
    let (shown, stored) = shown_and_stored(doc);
    let want: Vec<String> = want.iter().map(|s| s.to_string()).collect();
    if names(&shown) != want || names(&stored) != want {
        return Err(format!(
            "shown {:?}; stored {:?}",
            names(&shown),
            names(&stored)
        ));
    }
    Ok(())
}

/// Saved again in its own version, every item keeps its formatting, as
/// shown and as stored.
#[test]
fn a_plain_save_keeps_the_items_formatting() {
    each_version(|v| {
        let mut opened = through_dwg(&distinct_items(v));
        let mut reopened = through_dwg(&opened);
        check(&mut reopened, &["door", "symbol", "FD60"])?;
        same(
            shown_and_stored(&mut reopened),
            shown_and_stored(&mut opened),
        )
    });
}

/// Items changed in the mixed cell are what the saved file shows and
/// stores, also when the cell is cut down to one label; the old items do
/// not come back. Older than R2010, which cannot show the edited items, the
/// save is refused.
#[test]
fn an_edited_mixed_cell_is_saved_as_edited() {
    each_version(|v| {
        let mut opened = through_dwg(&distinct_items(v));
        let handle = table(&opened).common.handle;
        let (door, symbol) = (block_named(&opened, "door"), block_named(&opened, "symbol"));
        if let Some(EntityType::Table(t)) = opened.get_entity_mut(handle) {
            t.rows[0].cells[0].contents = vec![
                CellContent::block(symbol),
                CellContent::block(door),
                CellContent::text("FD90"),
            ];
        }
        saved_or_refused(&opened, v, &["symbol", "door", "FD90"], DxfVersion::AC1024)
            .map_err(|e| format!("reordered: {e}"))?;

        // From a file as AutoCAD writes it, edited to one label.
        let mut fresh = through_dwg(&distinct_items(v));
        edit_cell(&mut fresh, |cell| {
            cell.contents = vec![CellContent::text("Edited")]
        });
        let mut again = through_dwg(&fresh);
        check(&mut again, &["Edited"]).map_err(|e| format!("one label: {e}"))
    });
}

/// Saved as another version, older or newer, the mixed cell keeps its items
/// in order, as shown and as stored.
#[test]
fn a_mixed_cell_survives_a_save_as_another_version() {
    each_version(|from| {
        let opened = through_dwg(&distinct_items(from));
        let failed: Vec<String> = VERSIONS
            .into_iter()
            .filter(|to| *to != from)
            .filter_map(|to| {
                let mut converted = opened.clone();
                converted.version = to;
                let mut reopened = through_dwg(&converted);
                check(&mut reopened, &["door", "symbol", "FD60"])
                    .err()
                    .map(|e| format!("to {to:?}: {e}"))
            })
            .collect();
        if failed.is_empty() {
            Ok(())
        } else {
            Err(failed.join("; "))
        }
    });
}

/// Control: saved again, in its own version and as AC1015, cells the reader
/// leaves alone stay as they were: a single dynamic block, a table without
/// its content record and one whose record has another size.
#[test]
fn cells_left_alone_stay_so_after_a_save() {
    each_version(|v| {
        let mut dynamic = with_content_record(v);
        let stand_in = table(&dynamic).rows[0].cells[0].contents[0]
            .block_handle
            .unwrap();
        let handle = table(&dynamic).common.handle;
        if let Some(EntityType::Table(t)) = dynamic.get_entity_mut(handle) {
            t.rows[0].cells[3] = TableCell::block(stand_in);
        }
        let mut missing = with_content_record(v);
        let dictionary = table(&missing).common.xdictionary_handle.unwrap();
        if let Some(ObjectType::Dictionary(entries)) = missing.objects.get_mut(&dictionary) {
            entries.remove("ACAD_XREC_ROUNDTRIP");
        }
        let mut resized = with_content_record(v);
        content_record(&mut resized).rows[0].cells.pop();
        for (name, doc, first) in [
            // The dynamic case keeps its mixed cell 0, which the reader fills in.
            ("dynamic", dynamic, 1),
            ("missing", missing, 0),
            ("resized", resized, 0),
        ] {
            let opened = through_dwg(&doc);
            for to in [v, DxfVersion::AC1015] {
                let mut converted = opened.clone();
                converted.version = to;
                let reopened = through_dwg(&converted);
                let before: Vec<_> = (first..4).map(|c| real_items(&opened, c)).collect();
                let after: Vec<_> = (first..4).map(|c| real_items(&reopened, c)).collect();
                same(after, before).map_err(|e| format!("{name} to {to:?}: {e}"))?;
            }
        }
        Ok(())
    });
}

/// A mixed cell replaced by one dynamic block (an anonymous block of its
/// own) is saved as that block: the record follows it, so the next read does
/// not bring the old items back.
#[test]
fn a_mixed_cell_edited_to_one_anonymous_block_stays_so() {
    each_version(|v| {
        let mut opened = through_dwg(&distinct_items(v));
        let dynamic = add_block(&mut opened, "*U91");
        let handle = table(&opened).common.handle;
        if let Some(EntityType::Table(t)) = opened.get_entity_mut(handle) {
            t.rows[0].cells[0] = TableCell::block(dynamic);
        }
        let mut reopened = through_dwg(&opened);
        let (shown, stored) = shown_and_stored(&mut reopened);
        let real = |items: Vec<Formatted>| {
            names(&items)
                .into_iter()
                .filter(|name| !name.is_empty())
                .collect::<Vec<_>>()
        };
        same(
            (real(shown), real(stored)),
            (vec!["*U91".to_string()], vec!["*U91".to_string()]),
        )
    });
}

/// Read from DWG and saved as DXF, of any version, the mixed cell keeps its
/// items in order, and none of them is taken for a FIELD.
#[test]
fn a_mixed_cell_read_from_dwg_survives_a_dxf_save() {
    each_version(|from| {
        let opened = through_dwg(&distinct_items(from));
        let failed: Vec<String> = VERSIONS
            .into_iter()
            .filter_map(|to| {
                let mut saved = opened.clone();
                saved.version = to;
                let dxf = DxfWriter::new(&saved).write_to_vec().unwrap();
                let read = DxfReader::from_reader(Cursor::new(dxf))
                    .unwrap()
                    .read()
                    .unwrap();
                let cell = &table(&read).rows[0].cells[0];
                let fields = cell
                    .contents
                    .iter()
                    .filter(|c| c.field_handle.is_some())
                    .count();
                let shown: Vec<String> = items(&read, 0)
                    .into_iter()
                    .map(|item| item.1.unwrap_or(item.2))
                    .collect();
                (shown != ["door", "symbol", "FD60"] || fields != 0)
                    .then(|| format!("to {to:?}: items {shown:?}, fields {fields}"))
            })
            .collect();
        if failed.is_empty() {
            Ok(())
        } else {
            Err(failed.join("; "))
        }
    });
}

fn edit_cell(doc: &mut CadDocument, edit: impl FnOnce(&mut TableCell)) {
    let handle = table(doc).common.handle;
    if let Some(EntityType::Table(t)) = doc.get_entity_mut(handle) {
        edit(&mut t.rows[0].cells[0]);
    }
}

fn saved_as(doc: &CadDocument, version: DxfVersion) -> CadDocument {
    let mut copy = doc.clone();
    copy.version = version;
    through_dwg(&copy)
}

/// Edited in place to items that start with a dynamic block of their own,
/// the cell is saved as edited as each R2010+ version, and the old items do
/// not come back; each older version, which cannot show them, is refused.
#[test]
fn an_edited_mixed_cell_is_saved_as_edited_in_older_versions() {
    each_version(|v| {
        let mut opened = through_dwg(&distinct_items(v));
        let door = block_named(&opened, "door");
        let dynamic = add_block(&mut opened, "*U91");
        edit_cell(&mut opened, |cell| {
            cell.contents = vec![
                CellContent::block(dynamic),
                CellContent::block(door),
                CellContent::text("FD90"),
            ]
        });
        let failed: Vec<String> = VERSIONS
            .into_iter()
            .filter(|to| *to <= v)
            .filter_map(|to| {
                saved_or_refused(&opened, to, &["*U91", "door", "FD90"], DxfVersion::AC1024)
                    .err()
                    .map(|e| format!("to {to:?}: {e}"))
            })
            .collect();
        if failed.is_empty() {
            Ok(())
        } else {
            Err(failed.join("; "))
        }
    });
}

/// A record whose items include a dynamic block of their own: the cell keeps
/// them, saved in its own version and as each other one.
#[test]
fn a_mixed_cell_with_a_dynamic_block_of_its_own_keeps_its_items() {
    each_version(|from| {
        let mut source = with_content_record(from);
        let door = add_block(&mut source, "door");
        let dynamic = add_block(&mut source, "*U91");
        content_record(&mut source).rows[0].cells[0].contents = vec![
            CellContent::block(door),
            CellContent::block(dynamic),
            CellContent::text("FD60"),
        ];
        let opened = through_dwg(&source);
        let failed: Vec<String> = VERSIONS
            .into_iter()
            .filter_map(|to| {
                check(&mut saved_as(&opened, to), &["door", "*U91", "FD60"])
                    .err()
                    .map(|e| format!("to {to:?}: {e}"))
            })
            .collect();
        if failed.is_empty() {
            Ok(())
        } else {
            Err(failed.join("; "))
        }
    });
}

/// A restored cell replaced by a new cell of several items keeps them, and
/// the old items do not come back, in each version that can show them; an
/// older one is refused.
#[test]
fn a_replaced_mixed_cell_does_not_bring_the_old_items_back() {
    each_version(|v| {
        let mut opened = through_dwg(&distinct_items(v));
        let door = block_named(&opened, "door");
        edit_cell(&mut opened, |cell| {
            *cell = TableCell::block(door);
            cell.contents.push(CellContent::text("FD90"));
        });
        // One block and one label: R2007 holds them.
        if v < DxfVersion::AC1021 {
            refused(&opened, v)?;
        } else {
            let mut reopened = through_dwg(&opened);
            let (shown, _) = shown_and_stored(&mut reopened);
            let shown: Vec<String> = names(&shown)
                .into_iter()
                .filter(|n| !n.is_empty())
                .collect();
            same(shown, vec!["door".to_string(), "FD90".to_string()])?;
        }
        // A new cell that starts with an anonymous block of its own keeps all
        // its items, also saved as each older version.
        let mut failed = Vec::new();
        for (name, second) in [("block", "symbol"), ("label", "FD90")] {
            let mut doc = opened.clone();
            let dynamic = add_block(&mut doc, "*U91");
            let symbol = block_named(&doc, "symbol");
            edit_cell(&mut doc, |cell| {
                *cell = TableCell::block(dynamic);
                cell.contents.push(if second == "symbol" {
                    CellContent::block(symbol)
                } else {
                    CellContent::text("FD90")
                });
            });
            let oldest = if second == "symbol" {
                DxfVersion::AC1024
            } else {
                DxfVersion::AC1021
            };
            for to in VERSIONS.into_iter().filter(|to| *to <= v) {
                if let Err(e) = saved_or_refused(&doc, to, &["*U91", second], oldest) {
                    failed.push(format!("{name} to {to:?}: {e}"));
                }
            }
        }
        if failed.is_empty() {
            Ok(())
        } else {
            Err(failed.join("; "))
        }
    });
}

/// Control: a table left alone keeps its read bytes and its record, also
/// when a cell of several items already differs from its record on disk.
#[test]
fn an_unedited_cell_that_differs_from_its_record_is_left_alone() {
    each_version(|v| {
        if v < DxfVersion::AC1024 {
            return Ok(());
        }
        let mut source = distinct_items(v);
        let door = block_named(&source, "door");
        let handle = table(&source).common.handle;
        if let Some(EntityType::Table(t)) = source.get_entity_mut(handle) {
            t.rows[0].cells[0].contents = vec![CellContent::block(door), CellContent::text("X")];
        }
        let mut opened = through_dwg(&source);
        same(table(&opened).common.raw_record.is_some(), READ_BYTES_KEPT)?;
        let stored = names(&shown_and_stored(&mut opened).1);
        let mut reopened = through_dwg(&opened);
        same(names(&shown_and_stored(&mut reopened).1), stored.clone())?;
        same(
            table(&reopened).common.raw_record.is_some(),
            READ_BYTES_KEPT,
        )?;
        // Also when the table is edited elsewhere, or its read bytes are let go.
        let mut row_edited = opened.clone();
        if let Some(EntityType::Table(t)) = row_edited.get_entity_mut(handle) {
            t.rows[0].height += 1.0;
        }
        let mut let_go = opened.clone();
        let_go.entities_mut().for_each(drop);
        for (name, doc) in [("row edited", row_edited), ("bytes let go", let_go)] {
            let mut reopened = through_dwg(&doc);
            same(names(&shown_and_stored(&mut reopened).1), stored.clone())
                .map_err(|e| format!("{name}: {e}"))?;
        }
        Ok(())
    });
}

/// Control: an edit elsewhere in the table leaves an ordinary cell's record
/// as it is, also when that record lists more than the cell.
#[test]
fn an_unrelated_edit_leaves_an_ordinary_cells_record_alone() {
    each_version(|v| {
        let mut doc = with_content_record(v);
        content_record(&mut doc).rows[0].cells[3]
            .contents
            .push(CellContent::text("stale record"));
        let mut opened = through_dwg(&doc);
        let handle = table(&opened).common.handle;
        if let Some(EntityType::Table(t)) = opened.get_entity_mut(handle) {
            t.rows[0].height += 1.0;
        }
        let mut reopened = through_dwg(&opened);
        let stored = content_record(&mut reopened).rows[0].cells[3].clone();
        same(
            items_of(&reopened, &stored),
            vec![
                (
                    TableCellContentType::Block,
                    Some("symbol".into()),
                    String::new(),
                ),
                (TableCellContentType::Value, None, "stale record".into()),
            ],
        )
    });
}

/// Labels only: the restored cell keeps both labels, saved in its own version
/// and as each other one, and saved twice.
#[test]
fn a_cell_of_labels_only_keeps_its_labels_after_a_save() {
    each_version(|from| {
        let mut doc = with_content_record(from);
        content_record(&mut doc).rows[0].cells[0].contents =
            vec![CellContent::text("FD60"), CellContent::text("FD90")];
        let opened = through_dwg(&doc);
        for to in VERSIONS {
            let once = saved_as(&opened, to);
            check(&mut through_dwg(&once), &["FD60", "FD90"])
                .map_err(|e| format!("to {to:?}: {e}"))?;
        }
        Ok(())
    });
}

/// Text typed into a restored cell, with `set_text` or as a new text cell,
/// is what the saved file shows and stores, in its own version and each
/// older one.
#[test]
fn text_typed_into_a_mixed_cell_is_saved_as_typed() {
    each_version(|v| {
        let opened = through_dwg(&distinct_items(v));
        let mut typed = opened.clone();
        edit_cell(&mut typed, |cell| cell.set_text("Typed"));
        let mut replaced = opened;
        edit_cell(&mut replaced, |cell| *cell = TableCell::text("Typed"));
        for (name, doc) in [("set_text", typed), ("replaced", replaced)] {
            for to in VERSIONS.into_iter().filter(|to| *to <= v) {
                check(&mut saved_as(&doc, to), &["Typed"])
                    .map_err(|e| format!("{name} to {to:?}: {e}"))?;
            }
        }
        Ok(())
    });
}

/// Saved without its record, or with a row added so the record no longer
/// fits, a restored cell of two labels, which R2007 and older show only the
/// first of, is refused there; a cell typed over keeps its text and no block
/// handle is taken for its FIELD. A mixed cell is refused there as well.
#[test]
fn text_cells_saved_without_a_fitting_record_keep_their_text() {
    each_version(|v| {
        let mut doc = with_content_record(v);
        content_record(&mut doc).rows[0].cells[0].contents =
            vec![CellContent::text("FD60"), CellContent::text("FD90")];
        let labels = through_dwg(&doc);
        let mut typed = through_dwg(&distinct_items(v));
        edit_cell(&mut typed, |cell| cell.set_text("Typed"));
        for (name, opened, text) in [("labels", labels, "FD60"), ("set_text", typed, "Typed")] {
            let mut missing = opened.clone();
            let dictionary = table(&missing).common.xdictionary_handle.unwrap();
            if let Some(ObjectType::Dictionary(entries)) = missing.objects.get_mut(&dictionary) {
                entries.remove("ACAD_XREC_ROUNDTRIP");
            }
            let mut grown = opened.clone();
            let handle = table(&grown).common.handle;
            if let Some(EntityType::Table(t)) = grown.get_entity_mut(handle) {
                t.rows.push(t.rows[0].clone());
                t.rows[1]
                    .cells
                    .iter_mut()
                    .for_each(|cell| *cell = TableCell::text(""));
            }
            for (case, doc) in [("without record", missing), ("with a new row", grown)] {
                for to in [DxfVersion::AC1015, DxfVersion::AC1021] {
                    if name == "labels" {
                        refused(&doc, to).map_err(|e| format!("{name} {case} to {to:?}: {e}"))?;
                        continue;
                    }
                    let read = saved_as(&doc, to);
                    let cell = &table(&read).rows[0].cells[0];
                    let first = items(&read, 0).first().map(|i| i.2.clone());
                    same((first, cell.value_handle), (Some(text.to_string()), None))
                        .map_err(|e| format!("{name} {case} to {to:?}: {e}"))?;
                }
            }
        }
        let mut mixed = through_dwg(&distinct_items(v));
        let dictionary = table(&mixed).common.xdictionary_handle.unwrap();
        if let Some(ObjectType::Dictionary(entries)) = mixed.objects.get_mut(&dictionary) {
            entries.remove("ACAD_XREC_ROUNDTRIP");
        }
        for to in OLDER {
            let message =
                refused(&mixed, to).map_err(|e| format!("mixed without record to {to:?}: {e}"))?;
            names_the_cell(&mixed, &message)?;
        }
        Ok(())
    });
}

/// Saved as R2010 or later and then as an older version, with no edit or
/// with one in between, the mixed cell keeps its items.
#[test]
fn a_mixed_cell_survives_a_save_up_and_down() {
    each_version(|from| {
        let opened = through_dwg(&distinct_items(from));
        let mut failed = Vec::new();
        for up in [DxfVersion::AC1024, DxfVersion::AC1032] {
            let mut middle = saved_as(&opened, up);
            for down in [DxfVersion::AC1015, DxfVersion::AC1018, DxfVersion::AC1021] {
                if let Err(e) = check(&mut saved_as(&middle, down), &["door", "symbol", "FD60"]) {
                    failed.push(format!("{up:?} then {down:?}: {e}"));
                }
            }
            edit_cell(&mut middle, |cell| {
                cell.contents = vec![CellContent::text("Edited")]
            });
            for to in [up, DxfVersion::AC1015] {
                if let Err(e) = check(&mut saved_as(&middle, to), &["Edited"]) {
                    failed.push(format!("{up:?}, edited, then {to:?}: {e}"));
                }
            }
        }
        if failed.is_empty() {
            Ok(())
        } else {
            Err(failed.join("; "))
        }
    });
}

/// A restored cell edited in a copy of the table that is put back whole is
/// saved as edited.
#[test]
fn a_table_replaced_with_an_edited_copy_is_saved_as_edited() {
    each_version(|v| {
        let mut opened = through_dwg(&distinct_items(v));
        let mut copy = table(&opened).clone();
        copy.rows[0].cells[0].contents = vec![CellContent::text("Shared")];
        let handle = copy.common.handle;
        opened.replace_entity_arc(
            handle,
            std::sync::Arc::new(EntityType::Table(Box::new(copy))),
        );
        check(&mut through_dwg(&opened), &["Shared"])
    });
}

/// A restored cell emptied in place is saved as an empty text cell.
#[test]
fn an_emptied_mixed_cell_is_saved_empty() {
    each_version(|v| {
        let mut opened = through_dwg(&distinct_items(v));
        edit_cell(&mut opened, |cell| cell.contents.clear());
        let read = through_dwg(&opened);
        let cell = &table(&read).rows[0].cells[0];
        same(
            (real_items(&read, 0), cell.cell_type),
            (Vec::new(), CellType::Text),
        )
    });
}

/// The mixed cell's label set to `text`, keeping its formatting.
fn relabel(doc: &mut CadDocument, text: &str) {
    edit_cell(doc, |cell| cell.contents[2].value = CellValue::text(text));
}

/// The label of the mixed cell keeps its height and colour, as shown and as
/// stored.
fn label_kept(doc: &mut CadDocument) -> Result<(), String> {
    let format = |items: &[Formatted]| items.get(2).map(|(_, format)| format.clone());
    let (shown, stored) = shown_and_stored(doc);
    let want = format(&shown_and_stored(&mut through_dwg(&distinct_items(doc.version))).1);
    same((format(&shown), format(&stored)), (want.clone(), want))
}

/// Edited, saved as R2010 or later, opened and edited again, the cell keeps
/// the latest edit, as shown and as stored, and the other cells stay as they
/// are.
#[test]
fn a_second_edit_after_an_r2010_save_is_saved_too() {
    each_version(|from| {
        let mut opened = through_dwg(&distinct_items(from));
        let others: Vec<_> = (1..4).map(|c| real_items(&opened, c)).collect();
        relabel(&mut opened, "FD90");
        let mut failed = Vec::new();
        for up in [DxfVersion::AC1024, DxfVersion::AC1032] {
            let mut middle = saved_as(&opened, up);
            relabel(&mut middle, "FD120");
            let mut end = through_dwg(&middle);
            let result = check(&mut end, &["door", "symbol", "FD120"])
                .and_then(|_| label_kept(&mut end))
                .and_then(|_| {
                    same(
                        (1..4).map(|c| real_items(&end, c)).collect(),
                        others.clone(),
                    )
                });
            if let Err(e) = result {
                failed.push(format!("{up:?}: {e}"));
            }
        }
        if failed.is_empty() {
            Ok(())
        } else {
            Err(failed.join("; "))
        }
    });
}

/// A restored cell whose record is cut to one item is saved with its items,
/// not as the stand-in it was read with.
#[test]
fn a_record_cut_to_one_item_does_not_bring_back_the_stand_in() {
    each_version(|v| {
        let mut opened = through_dwg(&distinct_items(v));
        content_record(&mut opened).rows[0].cells[0]
            .contents
            .truncate(1);
        check(&mut through_dwg(&opened), &["door", "symbol", "FD60"])
    });
}

const OLDER: [DxfVersion; 5] = [
    DxfVersion::AC1012,
    DxfVersion::AC1014,
    DxfVersion::AC1015,
    DxfVersion::AC1018,
    DxfVersion::AC1021,
];

/// The error of a DWG save of `doc` as `version`, which must be refused.
fn refused(doc: &CadDocument, version: DxfVersion) -> Result<String, String> {
    let mut copy = doc.clone();
    copy.version = version;
    match DwgWriter::write_to_vec(&copy) {
        Ok(_) => Err(format!("saved as {version:?}")),
        Err(e) => Ok(e.to_string()),
    }
}

/// Saved as `to`, the cell shows and stores `want`; older than `oldest`,
/// which is the first version that can show them all, the save is refused.
fn saved_or_refused(
    doc: &CadDocument,
    to: DxfVersion,
    want: &[&str],
    oldest: DxfVersion,
) -> Result<(), String> {
    if to < oldest {
        refused(doc, to).map(|_| ())
    } else {
        check(&mut saved_as(doc, to), want)
    }
}

/// The refusal names the table, the cell and the reason.
fn names_the_cell(doc: &CadDocument, message: &str) -> Result<(), String> {
    let table = format!("{}", table(doc).common.handle);
    if message.contains(&table) && message.contains("row 0, column 0") && message.contains("R2010")
    {
        Ok(())
    } else {
        Err(format!(
            "message {message:?} does not name table {table}, row 0, column 0"
        ))
    }
}

/// An edited mixed cell would show its old drawing, or only its first block,
/// in a DWG older than R2010: the save is refused, naming the table and the
/// cell. Saved as R2010 or later it keeps its items.
#[test]
fn an_older_save_of_an_edited_mixed_cell_is_refused() {
    each_version(|from| {
        let mut opened = through_dwg(&distinct_items(from));
        relabel(&mut opened, "FD90");
        for to in OLDER {
            let message = refused(&opened, to).map_err(|e| format!("to {to:?}: {e}"))?;
            names_the_cell(&opened, &message).map_err(|e| format!("to {to:?}: {e}"))?;
        }
        for to in [DxfVersion::AC1024, DxfVersion::AC1032] {
            check(&mut saved_as(&opened, to), &["door", "symbol", "FD90"])
                .map_err(|e| format!("to {to:?}: {e}"))?;
        }
        Ok(())
    });
}

/// Edited, saved as R2010 or later and opened, the cell holds its items, as
/// shown and as stored; saved from there as an older version, which would
/// show only its first block, the save is refused.
#[test]
fn an_edit_saved_as_r2010_is_refused_a_later_older_save() {
    each_version(|from| {
        let mut opened = through_dwg(&distinct_items(from));
        relabel(&mut opened, "FD90");
        for up in [DxfVersion::AC1024, DxfVersion::AC1032] {
            let mut middle = saved_as(&opened, up);
            check(&mut middle, &["door", "symbol", "FD90"])
                .and_then(|_| label_kept(&mut middle))
                .map_err(|e| format!("{up:?}: {e}"))?;
            for down in OLDER {
                let message =
                    refused(&middle, down).map_err(|e| format!("{up:?} then {down:?}: {e}"))?;
                names_the_cell(&middle, &message)?;
            }
        }
        Ok(())
    });
}

/// A refused save writes nothing: a file there keeps its bytes, no file is
/// made where there was none, and a stream gets no byte, on every write path.
#[test]
fn a_refused_save_writes_nothing() {
    let mut doc = through_dwg(&distinct_items(DxfVersion::AC1021));
    relabel(&mut doc, "FD90");
    let failed = nothing_written(&doc, &OLDER, "edited");
    assert!(failed.is_empty(), "{}", failed.join("; "));
}

/// Each save of `doc` as one of `versions` is refused and writes nothing: a
/// file there keeps its bytes, no file is made where there was none, and a
/// stream gets no byte, on every write path. Returns the failures.
fn nothing_written(doc: &CadDocument, versions: &[DxfVersion], tag: &str) -> Vec<String> {
    let dir = std::env::temp_dir().join(format!("acadrust-refused-{tag}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let mut failed = Vec::new();
    for &to in versions {
        let mut copy = doc.clone();
        copy.version = to;
        type ToFile = fn(&std::path::Path, &CadDocument) -> acadrust::Result<()>;
        type ToStream = fn(&mut Cursor<Vec<u8>>, &CadDocument) -> acadrust::Result<()>;
        let mut files: Vec<(&str, ToFile)> = vec![("file", |p, d| DwgWriter::write_to_file(p, d))];
        let mut streams: Vec<(&str, ToStream)> =
            vec![("stream", |w, d| DwgWriter::write_to_writer(w, d))];
        if to == DxfVersion::AC1021 {
            files.push(("file no LZ77", |p, d| {
                DwgWriter::write_to_file_no_lz77(p, d)
            }));
            streams.push(("stream no LZ77", |w, d| {
                DwgWriter::write_to_writer_no_lz77(w, d)
            }));
        }
        for (name, write) in files {
            let existing = dir.join(format!("existing-{to:?}.dwg"));
            std::fs::write(&existing, b"bytes already there").unwrap();
            let absent = dir.join(format!("absent-{to:?}.dwg"));
            _ = std::fs::remove_file(&absent);
            if write(&existing, &copy).is_ok() || write(&absent, &copy).is_ok() {
                failed.push(format!("{name} {to:?}: saved"));
            }
            if std::fs::read(&existing).unwrap() != b"bytes already there" {
                failed.push(format!("{name} {to:?}: existing file changed"));
            }
            if absent.exists() {
                failed.push(format!("{name} {to:?}: file made"));
            }
        }
        for (name, write) in streams {
            let mut stream = Cursor::new(Vec::new());
            if write(&mut stream, &copy).is_ok() || !stream.get_ref().is_empty() {
                failed.push(format!(
                    "{name} {to:?}: {} bytes written",
                    stream.get_ref().len()
                ));
            }
        }
    }
    _ = std::fs::remove_dir_all(&dir);
    failed
}

/// An ordinary cell given a label beside its block would show only the block
/// in R2004 or R2000: the save is refused, naming that cell. R2007, which
/// keeps a block and a value, and R2010 or later keep both; a one-item edit
/// still saves to each older version.
#[test]
fn an_ordinary_cell_given_more_items_is_refused_an_older_save() {
    each_version(|from| {
        let mut opened = through_dwg(&distinct_items(from));
        let handle = table(&opened).common.handle;
        let symbol = block_named(&opened, "symbol");
        if let Some(EntityType::Table(t)) = opened.get_entity_mut(handle) {
            t.rows[0].cells[3].contents = vec![CellContent::block(symbol), CellContent::text("D2")];
        }
        for to in [DxfVersion::AC1015, DxfVersion::AC1018] {
            let message = refused(&opened, to).map_err(|e| format!("to {to:?}: {e}"))?;
            if !message.contains("row 0, column 3") {
                return Err(format!("to {to:?}: {message:?} does not name column 3"));
            }
        }
        for to in [DxfVersion::AC1021, DxfVersion::AC1024, DxfVersion::AC1032] {
            let saved = saved_as(&opened, to);
            let kinds: Vec<_> = real_items(&saved, 3).into_iter().map(|i| i.0).collect();
            same(
                kinds,
                vec![TableCellContentType::Block, TableCellContentType::Value],
            )
            .map_err(|e| format!("to {to:?}: {e}"))?;
        }
        // A label added after the empty value R2007 puts beside a block: the
        // R2007 writer keeps the first value, so the label would be lost.
        if from == DxfVersion::AC1021 {
            let mut pushed = through_dwg(&distinct_items(from));
            if let Some(EntityType::Table(t)) = pushed.get_entity_mut(handle) {
                t.rows[0].cells[3].contents.push(CellContent::text("D2"));
            }
            refused(&pushed, DxfVersion::AC1021).map_err(|e| format!("pushed label: {e}"))?;
        }
        if let Some(EntityType::Table(t)) = opened.get_entity_mut(handle) {
            t.rows[0].cells[3] = TableCell::block(symbol);
        }
        for to in OLDER {
            let saved = saved_as(&opened, to);
            same(real_items(&saved, 3).len(), 1).map_err(|e| format!("to {to:?}: {e}"))?;
        }
        Ok(())
    });
}

/// A text cell whose first item is an empty value, its label after it: the
/// older writer writes the first item, so the save is refused there.
#[test]
fn a_label_after_an_empty_value_is_refused_an_older_save() {
    each_version(|from| {
        let mut opened = through_dwg(&distinct_items(from));
        let handle = table(&opened).common.handle;
        let mut empty = CellContent::text("");
        empty.value.value_type = CellValueType::Unknown;
        if let Some(EntityType::Table(t)) = opened.get_entity_mut(handle) {
            t.rows[0].cells[1].contents = vec![empty, CellContent::text("Single leaf")];
        }
        for to in OLDER {
            let message = refused(&opened, to).map_err(|e| format!("to {to:?}: {e}"))?;
            if !message.contains("row 0, column 1") {
                return Err(format!("to {to:?}: {message:?} does not name column 1"));
            }
        }
        Ok(())
    });
}

/// The stand-in a mixed cell was read with, its block since removed, draws
/// nothing: an older save is refused, and a newer one writes the items.
#[test]
fn a_removed_stand_in_block_is_not_shown_again() {
    each_version(|from| {
        let mut opened = through_dwg(&distinct_items(from));
        if opened.block_records.remove("*U90").is_none() {
            return Err("no *U90 to remove".into());
        }
        for to in OLDER {
            let message = refused(&opened, to).map_err(|e| format!("to {to:?}: {e}"))?;
            names_the_cell(&opened, &message)?;
        }
        for to in [DxfVersion::AC1024, DxfVersion::AC1032] {
            check(&mut saved_as(&opened, to), &["door", "symbol", "FD60"])
                .map_err(|e| format!("to {to:?}: {e}"))?;
        }
        Ok(())
    });
}

/// A mixed cell whose label is given another FIELD is edited: an older save,
/// which would show the stand-in drawn for the old one, is refused.
#[test]
fn a_field_only_edit_is_refused_an_older_save() {
    each_version(|from| {
        let mut opened = through_dwg(&distinct_items(from));
        let other = table(&opened).common.handle;
        edit_cell(&mut opened, |cell| {
            cell.contents[2].field_handle = Some(other)
        });
        for to in OLDER {
            refused(&opened, to).map_err(|e| format!("to {to:?}: {e}"))?;
        }
        Ok(())
    });
}

/// A mixed cell whose record was removed, saved as R2010 or later and opened
/// again, holds its items inline: an older save from there is refused.
#[test]
fn a_mixed_cell_saved_without_its_record_is_refused_a_later_older_save() {
    each_version(|from| {
        let mut opened = through_dwg(&distinct_items(from));
        let dictionary = table(&opened).common.xdictionary_handle.unwrap();
        if let Some(ObjectType::Dictionary(entries)) = opened.objects.get_mut(&dictionary) {
            entries.remove("ACAD_XREC_ROUNDTRIP");
        }
        for up in [DxfVersion::AC1024, DxfVersion::AC1032] {
            let middle = saved_as(&opened, up);
            let shown = real_items(&middle, 0).len();
            same(shown, 3).map_err(|e| format!("{up:?}: {e}"))?;
            for down in OLDER {
                let message =
                    refused(&middle, down).map_err(|e| format!("{up:?} then {down:?}: {e}"))?;
                names_the_cell(&middle, &message)?;
            }
        }
        Ok(())
    });
}

/// From R2007 a text cell is written as its first value: a label that is not
/// one, before an empty value, would be lost there, so the save is refused.
#[test]
fn an_r2007_text_cell_whose_value_is_empty_is_refused() {
    each_version(|from| {
        let mut opened = through_dwg(&distinct_items(from));
        let handle = table(&opened).common.handle;
        let mut label = CellContent::text("Keep me");
        label.content_type = TableCellContentType::Field;
        let mut empty = CellContent::text("");
        empty.value.value_type = CellValueType::Unknown;
        if let Some(EntityType::Table(t)) = opened.get_entity_mut(handle) {
            t.rows[0].cells[1].contents = vec![label, empty];
        }
        let message =
            refused(&opened, DxfVersion::AC1021).map_err(|e| format!("to AC1021: {e}"))?;
        if !message.contains("row 0, column 1") {
            return Err(format!("{message:?} does not name column 1"));
        }
        Ok(())
    });
}

/// A block and a label, the block's definition since removed: R2007 would
/// show only the label, so the save is refused there.
#[test]
fn a_cell_whose_block_was_removed_is_refused_an_older_save() {
    each_version(|from| {
        let mut opened = through_dwg(&distinct_items(from));
        let handle = table(&opened).common.handle;
        let door = block_named(&opened, "door");
        if let Some(EntityType::Table(t)) = opened.get_entity_mut(handle) {
            t.rows[0].cells[3].contents = vec![CellContent::block(door), CellContent::text("D2")];
        }
        opened.block_records.remove("door");
        let message =
            refused(&opened, DxfVersion::AC1021).map_err(|e| format!("to AC1021: {e}"))?;
        if !message.contains("row 0, column 3") {
            return Err(format!("{message:?} does not name column 3"));
        }
        Ok(())
    });
}

/// Before R2007 a text cell is written as its first item's text: a number
/// with no text, before an empty value, would be lost, so the save is refused.
#[test]
fn an_unformatted_number_first_is_refused_before_r2007() {
    each_version(|from| {
        let mut opened = through_dwg(&distinct_items(from));
        let handle = table(&opened).common.handle;
        let mut number = CellContent::text("");
        number.value = CellValue::number(5.0);
        number.value.formatted_value.clear();
        let mut empty = CellContent::text("");
        empty.value.value_type = CellValueType::Unknown;
        if let Some(EntityType::Table(t)) = opened.get_entity_mut(handle) {
            t.rows[0].cells[1].contents = vec![number, empty];
        }
        for to in [
            DxfVersion::AC1012,
            DxfVersion::AC1014,
            DxfVersion::AC1015,
            DxfVersion::AC1018,
        ] {
            refused(&opened, to).map_err(|e| format!("to {to:?}: {e}"))?;
        }
        Ok(())
    });
}

/// A FIELD object of the drawing, owned by `owner`.
fn add_field(doc: &mut CadDocument, owner: acadrust::types::Handle) -> acadrust::types::Handle {
    let handle = doc.allocate_handle();
    let field = acadrust::objects::Field {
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

/// Control: a text cell of an empty value and a FIELD is written with its
/// FIELD, which R2004 and R2007 keep: the save is not refused. Older versions
/// have no FIELD: refused there. (A FIELD made here is owned by nothing, so
/// no version writes it; whether it reads back is not checked.)
#[test]
fn a_field_beside_an_empty_value_saves_to_older_versions() {
    each_version(|from| {
        let mut opened = through_dwg(&distinct_items(from));
        let handle = table(&opened).common.handle;
        let mut empty = CellContent::text("");
        empty.value.value_type = CellValueType::Unknown;
        let mut field = CellContent::text("2");
        field.content_type = TableCellContentType::Field;
        field.field_handle = Some(add_field(&mut opened, handle));
        if let Some(EntityType::Table(t)) = opened.get_entity_mut(handle) {
            t.rows[0].cells[1].contents = vec![empty, field];
        }
        for to in [DxfVersion::AC1012, DxfVersion::AC1014, DxfVersion::AC1015] {
            refused(&opened, to).map_err(|e| format!("to {to:?}: {e}"))?;
        }
        for to in [DxfVersion::AC1018, DxfVersion::AC1021] {
            let mut copy = opened.clone();
            copy.version = to;
            DwgWriter::write_to_vec(&copy).map_err(|e| format!("to {to:?}: {e}"))?;
        }
        Ok(())
    });
}

/// A FIELD before a block: an older version keeps the block, and R2007 only
/// the FIELD's own value beside it, which is empty: the save is refused.
#[test]
fn a_field_before_a_block_is_refused_an_older_save() {
    each_version(|from| {
        let mut opened = through_dwg(&distinct_items(from));
        let handle = table(&opened).common.handle;
        let door = block_named(&opened, "door");
        let mut field = CellContent::new();
        field.content_type = TableCellContentType::Field;
        field.field_handle = Some(add_field(&mut opened, handle));
        if let Some(EntityType::Table(t)) = opened.get_entity_mut(handle) {
            t.rows[0].cells[3].contents = vec![field, CellContent::block(door)];
        }
        for to in OLDER {
            let message = refused(&opened, to).map_err(|e| format!("to {to:?}: {e}"))?;
            if !message.contains("row 0, column 3") {
                return Err(format!("to {to:?}: {message:?} does not name column 3"));
            }
        }
        Ok(())
    });
}

/// A text cell that names a FIELD of its own (as an older DWG reads one),
/// given a label and an empty value: the older writer writes the FIELD, not
/// the label, so the save is refused.
#[test]
fn a_label_beside_a_cells_own_field_is_refused_an_older_save() {
    each_version(|from| {
        let mut opened = through_dwg(&distinct_items(from));
        let handle = table(&opened).common.handle;
        let field = add_field(&mut opened, handle);
        let mut empty = CellContent::text("");
        empty.value.value_type = CellValueType::Unknown;
        if let Some(EntityType::Table(t)) = opened.get_entity_mut(handle) {
            let cell = &mut t.rows[0].cells[1];
            cell.value_handle = Some(field);
            cell.contents = vec![CellContent::text("FD90"), empty];
        }
        for to in OLDER {
            let message = refused(&opened, to).map_err(|e| format!("to {to:?}: {e}"))?;
            if !message.contains("row 0, column 1") {
                return Err(format!("to {to:?}: {message:?} does not name column 1"));
            }
        }
        Ok(())
    });
}

/// An anonymous block beside an untyped empty item or an empty General
/// value, saved older, is written as that block alone: the record takes the
/// cell along, so neither the next read nor the stored record brings the
/// old items back.
#[test]
fn an_anonymous_block_with_untyped_padding_does_not_bring_old_items_back() {
    each_version(|v| {
        if v < DxfVersion::AC1024 {
            return Ok(());
        }
        let mut general = CellContent::text("");
        general.value.value_type = CellValueType::General;
        for padding in [CellContent::new(), general] {
            let mut source = distinct_items(v);
            let stand_in = block_named(&source, "*U90");
            let handle = table(&source).common.handle;
            if let Some(EntityType::Table(t)) = source.get_entity_mut(handle) {
                t.rows[0].cells[0].contents = vec![CellContent::block(stand_in), padding.clone()];
            }
            let opened = through_dwg(&source);
            for to in OLDER {
                let mut reopened = saved_as(&opened, to);
                let shown: Vec<_> = real_items(&reopened, 0)
                    .into_iter()
                    .map(|i| i.1.unwrap_or(i.2))
                    .collect();
                let record = content_record(&mut reopened).rows[0].cells[0].clone();
                let stored: Vec<_> = items_of(&reopened, &record)
                    .into_iter()
                    .filter(|i| i.1.is_some() || !i.2.is_empty())
                    .map(|i| i.1.unwrap_or(i.2))
                    .collect();
                let want = vec!["*U90".to_string()];
                same((shown, stored), (want.clone(), want))
                    .map_err(|e| format!("{:?} to {to:?}: {e}", padding.value.value_type))?;
            }
        }
        Ok(())
    });
}

/// Control: cells of untyped items, as `CellContent::new()` makes them, or
/// beside an empty General value, are written as the older writer takes
/// them: one with a text and an empty item, or a single text or empty item,
/// save as R2007 and older, and the text reads back.
#[test]
fn untyped_items_save_to_older_versions() {
    let untyped = |text: &str| {
        let mut item = CellContent::new();
        item.value = CellValue::text(text);
        item.content_type = TableCellContentType::Unknown;
        item
    };
    let mut general = CellContent::text("");
    general.value.value_type = CellValueType::General;
    for contents in [
        vec![untyped("abc"), CellContent::new()],
        vec![CellContent::text("abc"), general],
        vec![untyped("abc")],
        vec![CellContent::new()],
    ] {
        let mut doc = CadDocument::with_version(DxfVersion::AC1032);
        let mut entity = Table::new(Vector3::ZERO, 1, 1);
        entity.rows[0].cells[0].contents = contents.clone();
        doc.add_entity(EntityType::Table(Box::new(entity))).unwrap();
        let text = contents[0].value.display().to_string();
        for to in OLDER {
            doc.version = to;
            let bytes = match DwgWriter::write_to_vec(&doc) {
                Ok(bytes) => bytes,
                Err(e) => panic!("{contents:?} to {to:?}: {e}"),
            };
            let read = DwgReader::from_stream(Cursor::new(bytes)).read().unwrap();
            assert_eq!(
                table(&read).rows[0].cells[0].text_value(),
                text,
                "to {to:?}"
            );
        }
    }
}

/// Saved straight from DXF as an older DWG, an anonymous block beside an
/// untyped empty item is written as that block alone: the record takes the
/// cell along, so the next read does not bring the record's old items back.
#[test]
fn untyped_padding_saved_straight_from_dxf_does_not_bring_old_items_back() {
    each_version(|v| {
        let mut source = distinct_items(v);
        let stand_in = block_named(&source, "*U90");
        let handle = table(&source).common.handle;
        if let Some(EntityType::Table(t)) = source.get_entity_mut(handle) {
            t.rows[0].cells[0].contents = vec![CellContent::block(stand_in), CellContent::new()];
        }
        for to in OLDER {
            let mut copy = source.clone();
            copy.version = to;
            let read = through_dwg(&copy);
            let names: Vec<_> = real_items(&read, 0)
                .into_iter()
                .map(|i| i.1.unwrap_or(i.2))
                .collect();
            same(names, vec!["*U90".to_string()]).map_err(|e| format!("to {to:?}: {e}"))?;
        }
        Ok(())
    });
}

/// A block cell that names a block of its own (as an older DWG reads one),
/// given a label beside an empty block item: the older writer would draw
/// that old block, so the save is refused.
#[test]
fn a_cells_own_old_block_is_refused_an_older_save() {
    each_version(|from| {
        let mut opened = through_dwg(&distinct_items(from));
        let handle = table(&opened).common.handle;
        let symbol = block_named(&opened, "symbol");
        let mut empty_block = CellContent::new();
        empty_block.content_type = TableCellContentType::Block;
        if let Some(EntityType::Table(t)) = opened.get_entity_mut(handle) {
            let cell = &mut t.rows[0].cells[3];
            cell.cell_type = CellType::Block;
            cell.value_handle = Some(symbol);
            cell.contents = vec![CellContent::text("FD90"), empty_block];
        }
        for to in OLDER {
            let message = refused(&opened, to).map_err(|e| format!("to {to:?}: {e}"))?;
            if !message.contains("row 0, column 3") {
                return Err(format!("to {to:?}: {message:?} does not name column 3"));
            }
        }
        Ok(())
    });
}

/// A FIELD taken off an item of a restored cell, as no handle or as a null
/// one: the record follows, so the next read does not bring the FIELD back.
#[test]
fn a_field_taken_off_an_item_does_not_come_back() {
    each_version(|v| {
        for removed in [None, Some(acadrust::types::Handle::NULL)] {
            field_taken_off(v, removed)?;
        }
        Ok(())
    });
}

fn field_taken_off(v: DxfVersion, removed: Option<acadrust::types::Handle>) -> Result<(), String> {
    {
        let mut source = with_content_record(v);
        let stand_in = add_block(&mut source, "*U91");
        let handle = table(&source).common.handle;
        let mut field = CellContent::new();
        field.content_type = TableCellContentType::Field;
        field.field_handle = Some(handle);
        content_record(&mut source).rows[0].cells[0].contents =
            vec![CellContent::block(stand_in), field];
        let mut opened = through_dwg(&source);
        edit_cell(&mut opened, |cell| {
            cell.contents
                .iter_mut()
                .filter(|item| item.field_handle.is_some())
                .for_each(|item| item.field_handle = removed)
        });
        for to in OLDER {
            let read = saved_as(&opened, to);
            let fields = table(&read).rows[0].cells[0]
                .contents
                .iter()
                .filter(|item| item.field_handle.is_some())
                .count();
            same(fields, 0).map_err(|e| format!("{removed:?} to {to:?}: {e}"))?;
        }
        Ok(())
    }
}

/// R2007 writes no body for a value flagged so: a label beside a block whose
/// value is flagged would be lost, so the save is refused.
#[test]
fn a_flagged_value_beside_a_block_is_refused_at_r2007() {
    each_version(|from| {
        let mut opened = through_dwg(&distinct_items(from));
        let handle = table(&opened).common.handle;
        let door = block_named(&opened, "door");
        let mut label = CellContent::text("FD90");
        label.value.formatted_value.clear();
        label.value.flags = 1;
        if let Some(EntityType::Table(t)) = opened.get_entity_mut(handle) {
            t.rows[0].cells[3].contents = vec![CellContent::block(door), label];
        }
        let message =
            refused(&opened, DxfVersion::AC1021).map_err(|e| format!("to AC1021: {e}"))?;
        if !message.contains("row 0, column 3") {
            return Err(format!("{message:?} does not name column 3"));
        }
        Ok(())
    });
}

/// A block cell whose items are all blank but which still names an old block
/// of its own: the older writer would draw that block, so the save is
/// refused.
#[test]
fn a_cells_own_old_block_beside_blank_items_is_refused_an_older_save() {
    each_version(|from| {
        let mut opened = through_dwg(&distinct_items(from));
        let handle = table(&opened).common.handle;
        let symbol = block_named(&opened, "symbol");
        let mut empty_block = CellContent::new();
        empty_block.content_type = TableCellContentType::Block;
        if let Some(EntityType::Table(t)) = opened.get_entity_mut(handle) {
            let cell = &mut t.rows[0].cells[3];
            cell.cell_type = CellType::Block;
            cell.value_handle = Some(symbol);
            cell.contents = vec![empty_block, CellContent::text("")];
        }
        for to in OLDER {
            let message = refused(&opened, to).map_err(|e| format!("to {to:?}: {e}"))?;
            if !message.contains("row 0, column 3") {
                return Err(format!("to {to:?}: {message:?} does not name column 3"));
            }
        }
        Ok(())
    });
}

/// R2007 writes a value's formatted text even when its body is flagged off:
/// a block beside such a label saves as R2007 and the label reads back.
#[test]
fn a_flagged_label_with_formatted_text_saves_at_r2007() {
    each_version(|from| {
        let mut opened = through_dwg(&distinct_items(from));
        let handle = table(&opened).common.handle;
        let door = block_named(&opened, "door");
        let mut label = CellContent::text("");
        label.value.formatted_value = "FD90".into();
        label.value.flags = 1;
        if let Some(EntityType::Table(t)) = opened.get_entity_mut(handle) {
            t.rows[0].cells[3].contents = vec![CellContent::block(door), label];
        }
        let read = saved_as(&opened, DxfVersion::AC1021);
        let shown = table(&read).rows[0].cells[3]
            .contents
            .iter()
            .any(|item| item.value.display() == "FD90");
        same(shown, true)
    });
}

/// R2007 writes no formatted text for unit code 12: a block beside a label
/// held only as formatted text would lose it, so the save is refused.
#[test]
fn a_label_held_only_as_formatted_text_of_unit_12_is_refused_at_r2007() {
    each_version(|from| {
        let mut opened = through_dwg(&distinct_items(from));
        let handle = table(&opened).common.handle;
        let door = block_named(&opened, "door");
        let mut label = CellContent::text("");
        label.value.formatted_value = "FD90".into();
        label.value.raw_unit_type_code = 12;
        if let Some(EntityType::Table(t)) = opened.get_entity_mut(handle) {
            t.rows[0].cells[3].contents = vec![CellContent::block(door), label];
        }
        let message = refused(&opened, DxfVersion::AC1021)?;
        if !message.contains("row 0, column 3") {
            return Err(format!("{message:?} does not name column 3"));
        }
        Ok(())
    });
}

/// A text cell whose items are all blank but which still names a FIELD of
/// its own: the older writer would write that FIELD, so the save is refused.
#[test]
fn a_cells_own_field_beside_blank_items_is_refused_an_older_save() {
    each_version(|from| {
        let mut opened = through_dwg(&distinct_items(from));
        let handle = table(&opened).common.handle;
        let field = add_field(&mut opened, handle);
        if let Some(EntityType::Table(t)) = opened.get_entity_mut(handle) {
            let cell = &mut t.rows[0].cells[1];
            cell.cell_type = CellType::Text;
            cell.value_handle = Some(field);
            cell.contents = vec![CellContent::text(""), CellContent::text("")];
        }
        for to in OLDER {
            let message = refused(&opened, to).map_err(|e| format!("to {to:?}: {e}"))?;
            if !message.contains("row 0, column 1") {
                return Err(format!("to {to:?}: {message:?} does not name column 1"));
            }
        }
        Ok(())
    });
}

/// R2007 writes the text of a String or General value only: a block beside a
/// label typed Unknown, Buffer or ResultBuffer, or a Date or Handle without
/// a payload, would lose it, so the save is refused.
#[test]
fn a_label_of_a_type_without_text_is_refused_at_r2007() {
    each_version(|from| {
        for value_type in [
            CellValueType::Unknown,
            CellValueType::Buffer,
            CellValueType::ResultBuffer,
            // Without a payload of their own.
            CellValueType::Date,
            CellValueType::Handle,
        ] {
            let mut opened = through_dwg(&distinct_items(from));
            let handle = table(&opened).common.handle;
            let door = block_named(&opened, "door");
            let mut label = CellContent::text("FD90");
            label.value.value_type = value_type;
            label.value.raw_type_code = value_type as i32;
            label.value.formatted_value.clear();
            // Or its formatted text only, which R2007 drops for unit code 12.
            let mut formatted = label.clone();
            formatted.value.text.clear();
            formatted.value.formatted_value = "FD90".into();
            formatted.value.raw_unit_type_code = 12;
            // A null handle, as the reader makes of a 0, is no payload.
            let mut null = formatted.clone();
            null.value.handle_value = Some(acadrust::types::Handle::NULL);
            for label in [label, formatted, null] {
                if let Some(EntityType::Table(t)) = opened.get_entity_mut(handle) {
                    t.rows[0].cells[3].contents = vec![CellContent::block(door), label];
                }
                let message = refused(&opened, DxfVersion::AC1021)
                    .map_err(|e| format!("{value_type:?}: {e}"))?;
                if !message.contains("row 0, column 3") {
                    return Err(format!(
                        "{value_type:?}: {message:?} does not name column 3"
                    ));
                }
            }
        }
        Ok(())
    });
}

/// Control: a null cell-level handle is written as no handle at all, so a
/// text cell keeping one beside its label saves to older versions and the
/// label reads back.
#[test]
fn a_null_cell_handle_beside_a_label_saves_to_older_versions() {
    each_version(|from| {
        let mut opened = through_dwg(&distinct_items(from));
        let handle = table(&opened).common.handle;
        if let Some(EntityType::Table(t)) = opened.get_entity_mut(handle) {
            let cell = &mut t.rows[0].cells[1];
            cell.cell_type = CellType::Text;
            cell.value_handle = Some(acadrust::types::Handle::NULL);
            cell.contents = vec![CellContent::text("FD90"), CellContent::text("")];
        }
        for to in OLDER {
            let read = saved_as(&opened, to);
            same(table(&read).rows[0].cells[1].text_value(), "FD90")
                .map_err(|e| format!("to {to:?}: {e}"))?;
        }
        Ok(())
    });
}

/// Control: an empty item whose FIELD handle is null holds no FIELD, so a
/// label beside it saves to older versions and reads back.
#[test]
fn a_label_beside_an_item_with_a_null_field_saves_to_older_versions() {
    each_version(|from| {
        let mut opened = through_dwg(&distinct_items(from));
        let handle = table(&opened).common.handle;
        let mut empty = CellContent::text("");
        empty.field_handle = Some(acadrust::types::Handle::NULL);
        if let Some(EntityType::Table(t)) = opened.get_entity_mut(handle) {
            let cell = &mut t.rows[0].cells[1];
            cell.cell_type = CellType::Text;
            cell.contents = vec![CellContent::text("FD90"), empty];
        }
        for to in OLDER {
            let read = saved_as(&opened, to);
            same(table(&read).rows[0].cells[1].text_value(), "FD90")
                .map_err(|e| format!("to {to:?}: {e}"))?;
        }
        Ok(())
    });
}

/// A block item whose handle is null, as a DXF group 340 of 0 reads, holds no
/// block: beside a block it is no item, and the save goes through.
#[test]
fn a_null_block_beside_a_block_saves_to_older_versions() {
    each_version(|from| {
        let mut opened = through_dwg(&distinct_items(from));
        let handle = table(&opened).common.handle;
        let door = block_named(&opened, "door");
        let mut null = CellContent::block(door);
        null.block_handle = Some(acadrust::types::Handle::NULL);
        if let Some(EntityType::Table(t)) = opened.get_entity_mut(handle) {
            t.rows[0].cells[3].contents = vec![CellContent::block(door), null];
        }
        for to in OLDER {
            let read = saved_as(&opened, to);
            let names: Vec<_> = real_items(&read, 3)
                .into_iter()
                .map(|i| i.1.unwrap_or(i.2))
                .collect();
            same(names, vec!["door".to_string()]).map_err(|e| format!("to {to:?}: {e}"))?;
        }
        Ok(())
    });
}

/// An anonymous block beside a null block item, saved straight from DXF as
/// an older DWG, is that block alone: the record follows, so the next read
/// does not bring the record's old items back.
#[test]
fn null_block_padding_does_not_bring_old_items_back() {
    each_version(|v| {
        let mut source = distinct_items(v);
        let stand_in = block_named(&source, "*U90");
        let mut null = CellContent::block(stand_in);
        null.block_handle = Some(acadrust::types::Handle::NULL);
        let handle = table(&source).common.handle;
        if let Some(EntityType::Table(t)) = source.get_entity_mut(handle) {
            t.rows[0].cells[0].contents = vec![CellContent::block(stand_in), null];
        }
        for to in OLDER {
            let read = saved_as(&source, to);
            let names: Vec<_> = real_items(&read, 0)
                .into_iter()
                .map(|i| i.1.unwrap_or(i.2))
                .collect();
            same(names, vec!["*U90".to_string()]).map_err(|e| format!("to {to:?}: {e}"))?;
        }
        Ok(())
    });
}

/// A null FIELD handle given to an item of a restored cell changes nothing
/// drawn: the stand-in still shows the items, and older saves keep them.
#[test]
fn a_null_field_on_a_restored_item_keeps_the_stand_in() {
    each_version(|from| {
        let mut opened = through_dwg(&distinct_items(from));
        edit_cell(&mut opened, |cell| {
            cell.contents[2].field_handle = Some(acadrust::types::Handle::NULL)
        });
        for to in OLDER {
            check(&mut saved_as(&opened, to), &["door", "symbol", "FD60"])
                .map_err(|e| format!("to {to:?}: {e}"))?;
        }
        Ok(())
    });
}

/// An empty text beside the stand-in whose block or FIELD handle is null is
/// still padding: the stand-in stays AutoCAD's, and the record keeps the
/// items.
#[test]
fn null_handles_on_padding_beside_the_stand_in_keep_the_items() {
    each_version(|v| {
        if v < DxfVersion::AC1021 {
            return Ok(());
        }
        for null_block in [true, false] {
            let mut doc = with_content_record(v);
            let mut padding = CellContent::text("");
            if null_block {
                padding.block_handle = Some(acadrust::types::Handle::NULL);
            } else {
                padding.field_handle = Some(acadrust::types::Handle::NULL);
            }
            let handle = table(&doc).common.handle;
            if let Some(EntityType::Table(t)) = doc.get_entity_mut(handle) {
                t.rows[0].cells[0].contents.push(padding);
            }
            same(items(&through_dwg(&doc), 0), expected())
                .map_err(|e| format!("null block {null_block}: {e}"))?;
        }
        Ok(())
    });
}

/// Control: R2007 writes the first item's value when no item is a value, and
/// a Block item whose handle is null draws nothing, so its label saves and
/// reads back.
#[test]
fn a_label_on_a_null_block_item_saves_at_r2007() {
    each_version(|from| {
        let mut opened = through_dwg(&distinct_items(from));
        let handle = table(&opened).common.handle;
        let door = block_named(&opened, "door");
        let mut item = CellContent::block(door);
        item.block_handle = Some(acadrust::types::Handle::NULL);
        item.value = CellValue::text("FD90");
        if let Some(EntityType::Table(t)) = opened.get_entity_mut(handle) {
            t.rows[0].cells[3].contents = vec![item, CellContent::new()];
        }
        let read = saved_as(&opened, DxfVersion::AC1021);
        let shown = table(&read).rows[0].cells[3]
            .contents
            .iter()
            .any(|item| item.value.display() == "FD90");
        same(shown, true)
    });
}

/// Control: an anonymous block beside untyped padding is written with its
/// items in R2010 and later, so a save there leaves a record that lists other
/// items as it is; only an older save, which writes the block alone, takes
/// the record along (`an_anonymous_block_with_untyped_padding_...`).
#[test]
fn an_r2010_save_of_untyped_padding_keeps_the_record() {
    each_version(|v| {
        if v < DxfVersion::AC1024 {
            return Ok(());
        }
        let mut source = distinct_items(v);
        let stand_in = block_named(&source, "*U90");
        let handle = table(&source).common.handle;
        if let Some(EntityType::Table(t)) = source.get_entity_mut(handle) {
            t.rows[0].cells[0].contents = vec![CellContent::block(stand_in), CellContent::new()];
        }
        let mut read = through_dwg(&through_dwg(&source));
        let record = content_record(&mut read).rows[0].cells[0].clone();
        let names: Vec<_> = items_of(&read, &record)
            .into_iter()
            .map(|i| i.1.unwrap_or(i.2))
            .collect();
        same(
            names,
            vec!["door".into(), "symbol".into(), "FD60".to_string()],
        )
    });
}

/// `doc` with a copy of its table under a new handle, keeping the table's
/// extension dictionary and so its content record, its mixed cell set to
/// `contents`. Returns the original's and the copy's handles.
fn with_copy_sharing_the_record(
    doc: &mut CadDocument,
    contents: Vec<CellContent>,
) -> (acadrust::types::Handle, acadrust::types::Handle) {
    let mut copy = table(doc).clone();
    copy.common.handle = acadrust::types::Handle::NULL;
    copy.rows[0].cells[0].contents = contents;
    let original = table(doc).common.handle;
    (
        original,
        doc.add_entity(EntityType::Table(Box::new(copy))).unwrap(),
    )
}

/// The named items of cell 0, 0 of the table `handle`.
fn names_in(doc: &CadDocument, handle: acadrust::types::Handle) -> Vec<String> {
    let Some(EntityType::Table(t)) = doc.get_entity(handle) else {
        return vec!["no table".into()];
    };
    items_of(doc, &t.rows[0].cells[0])
        .into_iter()
        .filter(|i| i.1.is_some() || !i.2.is_empty())
        .map(|i| i.1.unwrap_or(i.2))
        .collect()
}

const EVERY: [DxfVersion; 7] = [
    DxfVersion::AC1012,
    DxfVersion::AC1014,
    DxfVersion::AC1015,
    DxfVersion::AC1018,
    DxfVersion::AC1021,
    DxfVersion::AC1024,
    DxfVersion::AC1032,
];

/// A copy of a restored table that keeps its extension dictionary shares its
/// content record, which lists the mixed cell's items: whatever either table
/// then holds, which items each has cannot be kept apart, so every DWG save is
/// refused, naming a table and the sharing, and writes nothing. That covers an
/// edit to the original made while the record is shared, which a later save
/// would otherwise lose.
#[test]
fn a_copy_sharing_the_record_is_refused_in_every_version() {
    each_version(|v| {
        let opened = through_dwg(&distinct_items(v));
        let stand_in = block_named(&opened, "*U90");
        let restored = table(&opened).rows[0].cells[0].contents.clone();
        let mut failed = Vec::new();
        let cases: [(&str, Vec<CellContent>, bool); 4] = [
            ("stand-in", vec![CellContent::block(stand_in)], false),
            (
                "stand-in and padding",
                vec![CellContent::block(stand_in), CellContent::new()],
                false,
            ),
            ("unedited", restored, false),
            ("original edited", vec![CellContent::block(stand_in)], true),
        ];
        for (case, contents, edit_original) in cases {
            let mut doc = opened.clone();
            let (original, copy) = with_copy_sharing_the_record(&mut doc, contents);
            if edit_original {
                let other = add_block(&mut doc, "*U91");
                if let Some(EntityType::Table(t)) = doc.get_entity_mut(original) {
                    t.rows[0].cells[0].contents = vec![CellContent::block(other)];
                }
            }
            for to in EVERY {
                match refused(&doc, to) {
                    Ok(message) => {
                        let names = [original, copy]
                            .iter()
                            .any(|h| message.contains(&format!("Table {h}")));
                        if !names || !message.contains("shared") {
                            failed.push(format!("{case} {to:?}: {message:?}"));
                        }
                    }
                    Err(e) => failed.push(format!("{case} {to:?}: {e}")),
                }
            }
            failed.extend(nothing_written(&doc, &EVERY, "shared"));
        }
        if failed.is_empty() {
            Ok(())
        } else {
            Err(failed.join("; "))
        }
    });
}

/// Control: a copy made and deleted again before any save never shared the
/// record in a file, so the original saves in every version with its items.
#[test]
fn a_copy_deleted_before_a_save_leaves_the_original_saving() {
    each_version(|v| {
        let mut doc = through_dwg(&distinct_items(v));
        let restored = table(&doc).rows[0].cells[0].contents.clone();
        let (original, copy) = with_copy_sharing_the_record(&mut doc, restored);
        let items = names_in(&doc, original);
        doc.remove_entity(copy);
        for to in EVERY {
            let mut c = doc.clone();
            c.version = to;
            let bytes = DwgWriter::write_to_vec(&c).map_err(|e| format!("{to:?}: {e}"))?;
            let read = DwgReader::from_stream(Cursor::new(bytes)).read().unwrap();
            same(names_in(&read, original), items.clone()).map_err(|e| format!("{to:?}: {e}"))?;
        }
        Ok(())
    });
}

/// Control: a copy sharing a content record that lists no cell of several
/// items hides nothing, so it saves in every version, both tables as they
/// are.
#[test]
fn a_copy_sharing_a_record_of_single_items_saves() {
    each_version(|v| {
        let mut opened = through_dwg(&distinct_items(v));
        edit_cell(&mut opened, |cell| {
            cell.contents = vec![CellContent::text("One")]
        });
        let mut doc = through_dwg(&opened);
        let (original, copy) =
            with_copy_sharing_the_record(&mut doc, vec![CellContent::text("Two")]);
        for to in EVERY {
            let mut c = doc.clone();
            c.version = to;
            let bytes = DwgWriter::write_to_vec(&c).map_err(|e| format!("{to:?}: {e}"))?;
            let read = DwgReader::from_stream(Cursor::new(bytes)).read().unwrap();
            same(
                (names_in(&read, original), names_in(&read, copy)),
                (vec!["One".to_string()], vec!["Two".to_string()]),
            )
            .map_err(|e| format!("{to:?}: {e}"))?;
        }
        Ok(())
    });
}
