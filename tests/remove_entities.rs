//! `CadDocument::remove_entities` leaves the drawing as removing the same
//! handles one at a time does.
#![cfg(feature = "arch")]

use acadrust::entities::{EntityType, ExtendedEntityData, Line};
use acadrust::objects::{AssocDependency, AssociativeData, AssociativeObject, ObjectType, XRecord};
use acadrust::types::{Handle, Vector3};
use acadrust::CadDocument;

fn line(x: f64) -> EntityType {
    EntityType::Line(Line::from_points(
        Vector3::new(x, 0.0, 0.0),
        Vector3::new(x, 1.0, 0.0),
    ))
}

fn add_xrecord(doc: &mut CadDocument, owner: Handle) -> Handle {
    let mut record = XRecord::new();
    record.handle = doc.allocate_handle();
    record.owner = owner;
    let handle = record.handle;
    doc.objects.insert(handle, ObjectType::XRecord(record));
    handle
}

/// The first entity of a constructed Arch drawing, added to `doc`.
fn add_arch(doc: &mut CadDocument, source: CadDocument) -> Handle {
    let mut entity = source
        .entities()
        .find(|entity| {
            matches!(entity, EntityType::Extended(e) if matches!(e.data, ExtendedEntityData::Arch(_)))
        })
        .expect("arch entity")
        .clone();
    let common = entity.common_mut();
    common.handle = Handle::NULL;
    common.owner_handle = Handle::NULL;
    common.extras_mut().xdictionary_handle = None;
    doc.add_entity(entity).expect("add arch entity")
}

/// A wall with a door anchored to it, lines with and without owned objects, and
/// an object no entity owns.
struct Drawing {
    doc: CadDocument,
    wall: Handle,
    door: Handle,
    lines: Vec<Handle>,
}

fn drawing() -> Drawing {
    let mut doc = CadDocument::new();
    let start = Vector3::new(0.0, 0.0, 0.0);
    let end = Vector3::new(8000.0, 0.0, 0.0);
    let wall = acadrust::classes::aec::arch::wall(start, end, 240.0, 3000.0, None).expect("wall");
    let wall = add_arch(&mut doc, wall);
    let door = acadrust::classes::aec::arch::door(900.0, 2100.0, None).expect("door");
    let door = add_arch(&mut doc, door);

    let mut anchor = AssociativeObject::new("ACDBASSOCDEPENDENCY", "AcDbAssocDependency");
    anchor.handle = doc.allocate_handle();
    anchor.owner = door;
    anchor.data = AssociativeData::Dependency(AssocDependency {
        dependent_on: wall,
        ..Default::default()
    });
    doc.objects
        .insert(anchor.handle, ObjectType::Associative(anchor));

    let lines: Vec<Handle> = (0..6)
        .map(|i| doc.add_entity(line(i as f64)).expect("line"))
        .collect();
    let first = add_xrecord(&mut doc, lines[1]);
    add_xrecord(&mut doc, first);
    add_xrecord(&mut doc, lines[4]);
    let dictionary = doc.header.named_objects_dict_handle;
    add_xrecord(&mut doc, dictionary);
    Drawing {
        doc,
        wall,
        door,
        lines,
    }
}

/// Entities in storage order, object handles, and every block record's listing.
fn contents(doc: &CadDocument) -> (Vec<Handle>, Vec<Handle>, Vec<Vec<Handle>>) {
    let entities = doc.entities().map(|e| e.common().handle).collect();
    let mut objects: Vec<Handle> = doc.objects.keys().copied().collect();
    objects.sort_unstable();
    let listings = doc
        .block_records
        .iter()
        .map(|record| record.entity_handles.clone())
        .collect();
    (entities, objects, listings)
}

#[test]
fn removing_together_matches_removing_one_at_a_time() {
    let Drawing {
        doc,
        wall,
        door,
        lines,
    } = drawing();
    let named = [lines[4], wall, lines[1], lines[0]];

    let mut single = doc.clone();
    let one_at_a_time: Vec<Handle> = named
        .iter()
        .filter_map(|handle| single.remove_entity(*handle))
        .map(|entity| entity.common().handle)
        .collect();

    let mut together = doc.clone();
    let removed: Vec<Handle> = together
        .remove_entities(named)
        .iter()
        .map(|entity| entity.common().handle)
        .collect();

    assert_eq!(removed, one_at_a_time);
    assert_eq!(removed, named);
    assert_eq!(contents(&together), contents(&single));
    // The anchored door went with its wall, and three records and the anchor
    // went with their owners.
    assert!(together.get_entity(door).is_none());
    assert_eq!(together.objects.len(), doc.objects.len() - 4);
}

#[test]
fn missing_and_repeated_handles_are_skipped() {
    let Drawing {
        mut doc,
        wall,
        door,
        lines,
    } = drawing();
    let unknown = doc.allocate_handle();

    let removed = doc.remove_entities([unknown, lines[2], lines[2], wall, door]);

    let removed: Vec<Handle> = removed.iter().map(|e| e.common().handle).collect();
    assert_eq!(removed, [lines[2], wall, door]);
    assert!(doc.remove_entities([lines[2]]).is_empty());
    assert!(doc.remove_entities([]).is_empty());
}
