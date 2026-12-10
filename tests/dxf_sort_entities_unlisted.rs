//! A SORTENTSTABLE that lists only some entities of a block keeps the draw
//! order on write: the unlisted entities draw by their own handle, above a
//! listed one sent to the back.
use acadrust::entities::{EntityType, Line};
use acadrust::objects::{ObjectType, SortEntitiesTable};
use acadrust::types::{DxfVersion, Vector3};
use acadrust::{CadDocument, DxfReader, DxfWriter, Handle};
use std::io::Cursor;

#[test]
fn unlisted_entities_stay_above_a_listed_back_entity() {
    let mut doc = CadDocument::with_version(DxfVersion::AC1032);
    let mut line = |y: f64| {
        doc.add_entity(EntityType::Line(Line::from_points(
            Vector3::new(0.0, y, 0.0),
            Vector3::new(10.0, y, 0.0),
        )))
        .unwrap()
    };
    let (a, b, c) = (line(0.0), line(1.0), line(2.0));
    let model = doc.block_records.get("*Model_Space").unwrap().handle;
    let mut table = SortEntitiesTable::for_block(model);
    table.handle = doc.allocate_handle();
    table.owner_handle = doc.ensure_extension_dictionary(model);
    table.add_entry(a, Handle::new(1)); // A to the back
    doc.objects
        .insert(table.handle, ObjectType::SortEntitiesTable(table));
    let bytes = DxfWriter::new(&doc).write_to_vec().unwrap();
    let read = DxfReader::from_reader(Cursor::new(bytes))
        .unwrap()
        .read()
        .unwrap();
    let listed: Vec<(Handle, u64)> = read
        .objects
        .values()
        .find_map(|o| match o {
            ObjectType::SortEntitiesTable(t) => Some(t),
            _ => None,
        })
        .unwrap()
        .sorted_entries()
        .iter()
        .map(|e| (e.entity_handle, e.sort_handle.value()))
        .collect();
    // AutoCAD draws an entity by its sort handle, or by its own handle when the table does not list it
    let key = |h: Handle| listed.iter().find(|e| e.0 == h).map_or(h.value(), |e| e.1);
    let mut order = [a, b, c];
    order.sort_by_key(|&h| key(h));
    assert_eq!(order, [a, b, c], "A was sent to the back");
}
