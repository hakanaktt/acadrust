//! A viewport that is removed is no longer listed by its layout, in memory and
//! in a file saved afterwards.

use acadrust::entities::Viewport;
use acadrust::objects::ObjectType;
use acadrust::{CadDocument, DwgReader, DwgWriter, EntityType, Handle};
use std::io::Cursor;

fn viewport(id: i16) -> EntityType {
    let mut viewport = Viewport::new();
    viewport.id = id;
    EntityType::Viewport(Box::new(viewport))
}

fn listed(document: &CadDocument) -> (Vec<Handle>, Handle) {
    let layout = document.objects.values().find_map(|object| match object {
        ObjectType::Layout(layout) if layout.name == "Layout1" => Some(layout),
        _ => None,
    });
    let layout = layout.expect("the layout");
    (layout.viewports.clone(), layout.viewport)
}

#[test]
fn a_removed_viewport_leaves_the_list_of_its_layout() {
    let mut document = CadDocument::new();
    let mut add = |id| document.add_entity_to_layout(viewport(id), "Layout1").unwrap();
    let (sheet, kept, first, second) = (add(1), add(2), add(3), add(4));
    let sheet_layout = document.objects.values_mut().find_map(|object| match object {
        ObjectType::Layout(layout) if layout.name == "Layout1" => Some(layout),
        _ => None,
    });
    sheet_layout.expect("the layout").viewport = second;
    let before = listed(&document).0;
    assert!([sheet, kept, first, second].iter().all(|handle| before.contains(handle)));

    assert!(document.remove_entity(first).is_some());
    assert_eq!(document.remove_entities([second]).len(), 1);
    let (left, active) = listed(&document);
    let expected: Vec<Handle> =
        before.into_iter().filter(|handle| ![first, second].contains(handle)).collect();
    assert_eq!(left, expected);
    assert_eq!(active, expected[0], "the one entered last is gone");

    let bytes = DwgWriter::write_to_vec(&document).unwrap();
    let back = DwgReader::from_stream(Cursor::new(bytes)).read().unwrap();
    let (left, _) = listed(&back);
    assert!(left.contains(&kept) && left.iter().all(|handle| back.get_entity(*handle).is_some()));
}
