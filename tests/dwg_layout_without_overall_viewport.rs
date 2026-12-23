//! A paper-space layout that has viewports but no overall one (as a DXF
//! written by another library can hold, #1644) gets an overall viewport the
//! size of its paper when it is written as DWG, so the authored viewport
//! keeps its view instead of being read back as the overall one.

use acadrust::entities::{EntityType, Viewport};
use acadrust::objects::ObjectType;
use acadrust::types::{Handle, Vector3};
use acadrust::{CadDocument, DwgReader, DwgWriter};
use std::io::Cursor;

fn layout_block(doc: &CadDocument, name: &str) -> Handle {
    doc.objects
        .values()
        .find_map(|object| match object {
            ObjectType::Layout(layout) if layout.name == name => Some(layout.block_record),
            _ => None,
        })
        .expect("layout")
}

fn viewports(doc: &CadDocument, block: Handle) -> Vec<Viewport> {
    let block = doc.block_records.iter().find(|b| b.handle == block).expect("block");
    block
        .entity_handles
        .iter()
        .filter_map(|handle| match doc.get_entity(*handle) {
            Some(EntityType::Viewport(viewport)) => Some((**viewport).clone()),
            _ => None,
        })
        .collect()
}

#[test]
fn an_authored_viewport_alone_is_not_written_as_the_overall_one() {
    let mut doc = CadDocument::new();
    doc.add_layout("Sheet").unwrap();
    let block = layout_block(&doc, "Sheet");
    for viewport in viewports(&doc, block) {
        doc.remove_entity(viewport.common.handle);
    }
    let sheet = doc.objects.values_mut().find_map(|object| match object {
        ObjectType::Layout(layout) if layout.name == "Sheet" => Some(layout),
        _ => None,
    });
    let layout = sheet.expect("the Sheet layout");
    layout.viewports.clear();
    layout.viewport = Handle::NULL;
    layout.min_limits = (0.0, 0.0);
    layout.max_limits = (420.0, 297.0);
    let mut authored = Viewport::new();
    authored.id = 3;
    authored.center = Vector3::new(100.0, 100.0, 0.0);
    authored.width = 150.0;
    authored.height = 100.0;
    doc.add_entity_to_layout(EntityType::Viewport(Box::new(authored)), "Sheet")
        .unwrap();

    let bytes = DwgWriter::write_to_vec(&doc).unwrap();
    let read = DwgReader::from_stream(Cursor::new(bytes)).read().unwrap();
    let block = layout_block(&read, "Sheet");
    let mut found: Vec<(i16, f64, f64)> = viewports(&read, block)
        .iter()
        .map(|viewport| (viewport.id, viewport.width, viewport.height))
        .collect();
    found.sort_by_key(|(id, ..)| *id);
    assert_eq!(found, vec![(1, 420.0, 297.0), (2, 150.0, 100.0)]);
}
