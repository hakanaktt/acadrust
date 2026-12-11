//! A draw-order table read from DXF and then edited is written as edited,
//! not as it was read.

use acadrust::entities::{EntityType, Line};
use acadrust::objects::{ObjectType, SortEntitiesTable};
use acadrust::types::{DxfVersion, Vector3};
use acadrust::{CadDocument, DxfReader, DxfWriter, Handle};
use std::io::Cursor;

/// Two lines in model space, `first` created before `second`.
fn drawing(version: DxfVersion) -> (CadDocument, Handle, Handle) {
    let mut doc = CadDocument::with_version(version);
    let mut line = |y: f64| {
        doc.add_entity(EntityType::Line(Line::from_points(
            Vector3::new(0.0, y, 0.0),
            Vector3::new(10.0, y, 0.0),
        )))
        .unwrap()
    };
    let (first, second) = (line(0.0), line(1.0));
    (doc, first, second)
}

fn add_table(doc: &mut CadDocument, entries: &[(Handle, Handle)]) {
    let model = doc.block_records.get("*Model_Space").unwrap().handle;
    let mut table = SortEntitiesTable::for_block(model);
    table.handle = doc.allocate_handle();
    table.owner_handle = doc.ensure_extension_dictionary(model);
    for (entity, key) in entries {
        table.add_entry(*entity, *key);
    }
    doc.objects
        .insert(table.handle, ObjectType::SortEntitiesTable(table));
}

fn table(doc: &CadDocument) -> &SortEntitiesTable {
    doc.objects
        .values()
        .find_map(|object| match object {
            ObjectType::SortEntitiesTable(table) => Some(table),
            _ => None,
        })
        .expect("draw-order table")
}

fn table_mut(doc: &mut CadDocument) -> &mut SortEntitiesTable {
    doc.objects
        .values_mut()
        .find_map(|object| match object {
            ObjectType::SortEntitiesTable(table) => Some(table),
            _ => None,
        })
        .expect("draw-order table")
}

fn dxf_roundtrip(doc: &CadDocument) -> CadDocument {
    let dxf = DxfWriter::new(doc).write_to_vec().unwrap();
    DxfReader::from_reader(Cursor::new(dxf))
        .unwrap()
        .read()
        .unwrap()
}

/// Whether `under` is drawn before `over`.
fn drawn_under(doc: &CadDocument, under: Handle, over: Handle) -> bool {
    let table = table(doc);
    table.effective_sort_handle(under).value() < table.effective_sort_handle(over).value()
}

#[test]
fn a_key_changed_after_reading_is_written() {
    for version in [DxfVersion::AC1024, DxfVersion::AC1032] {
        let (mut doc, first, second) = drawing(version);
        add_table(&mut doc, &[(first, first), (second, second)]);
        let mut read = dxf_roundtrip(&doc);
        assert!(drawn_under(&read, first, second));

        // Swap the two keys: `second` goes under `first`.
        let table = table_mut(&mut read);
        table.add_entry(first, second);
        table.add_entry(second, first);
        let reread = dxf_roundtrip(&read);
        assert!(
            drawn_under(&reread, second, first),
            "{version:?}: the file still has the order it was read with"
        );
    }
}

#[test]
fn an_entry_removed_after_reading_is_not_written() {
    for version in [DxfVersion::AC1024, DxfVersion::AC1032] {
        let (mut doc, first, second) = drawing(version);
        // `first` brought to the front; `second` draws by its own handle.
        add_table(&mut doc, &[(first, Handle::new(0xFFFF))]);
        let mut read = dxf_roundtrip(&doc);
        assert!(drawn_under(&read, second, first));

        // Without its entry `first` draws by its own handle again, under
        // `second`. The writer lists every entity of the block, so the check
        // is the order, not the absence of the entry.
        table_mut(&mut read).remove_entry(first);
        let reread = dxf_roundtrip(&read);
        assert!(
            drawn_under(&reread, first, second),
            "{version:?}: the removed entry is back"
        );
    }
}
