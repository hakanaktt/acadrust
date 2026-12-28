//! Removing a layout removes its entities and the objects they own. Who owns
//! what must not cost a search through every object of the drawing, once per
//! entity.

use std::time::{Duration, Instant};

use acadrust::entities::{EntityType, Line};
use acadrust::objects::{Dictionary, ObjectType, XRecord};
use acadrust::types::{Handle, Vector3};
use acadrust::CadDocument;

const ENTITIES: usize = 1_000;

fn add_xrecord(doc: &mut CadDocument, owner: Handle) -> Handle {
    let mut record = XRecord::new();
    record.handle = doc.allocate_handle();
    record.owner = owner;
    let handle = record.handle;
    doc.objects.insert(handle, ObjectType::XRecord(record));
    handle
}

/// A second paper space layout, `Sheet`, holding `entities` lines.
fn drawing(entities: usize) -> (CadDocument, Vec<Handle>) {
    let mut doc = CadDocument::new();
    doc.add_layout("Sheet").expect("layout");
    let lines = (0..entities)
        .map(|i| {
            let x = i as f64;
            let line = Line::from_points(Vector3::new(x, 0.0, 0.0), Vector3::new(x, 1.0, 0.0));
            doc.add_entity_to_layout(EntityType::Line(line), "Sheet")
                .expect("line")
        })
        .collect();
    (doc, lines)
}

fn time_to_remove(objects: usize) -> Duration {
    let (mut doc, _) = drawing(ENTITIES);
    let owner = doc.header.named_objects_dict_handle;
    for _ in 0..objects {
        add_xrecord(&mut doc, owner);
    }
    let start = Instant::now();
    // The lines, and the viewport every layout is made with.
    assert_eq!(doc.remove_layout("Sheet").expect("remove"), ENTITIES + 1);
    start.elapsed()
}

#[test]
fn unrelated_objects_do_not_slow_down_removing_a_layout() {
    let few = time_to_remove(0);
    let many = time_to_remove(20_000);
    let limit = few * 3 + Duration::from_millis(500);
    assert!(many < limit, "{many:?} against {few:?} without the objects");
}

#[test]
fn removing_a_layout_takes_what_its_entities_own() {
    let (mut doc, lines) = drawing(3);
    // An extension dictionary with a record in it, and a record that names its
    // entity as owner with no dictionary between them.
    let mut dictionary = Dictionary::new();
    dictionary.handle = doc.allocate_handle();
    dictionary.owner = lines[0];
    let dictionary_handle = dictionary.handle;
    doc.objects
        .insert(dictionary_handle, ObjectType::Dictionary(dictionary));
    doc.get_entity_mut(lines[0])
        .expect("line")
        .common_mut()
        .extras_mut().xdictionary_handle = Some(dictionary_handle);
    let in_dictionary = add_xrecord(&mut doc, dictionary_handle);
    let direct = add_xrecord(&mut doc, lines[1]);
    let owner = doc.header.named_objects_dict_handle;
    let unrelated = add_xrecord(&mut doc, owner);

    assert_eq!(doc.remove_layout("Sheet").expect("remove"), 3 + 1);

    for gone in [dictionary_handle, in_dictionary, direct] {
        assert!(!doc.objects.contains_key(&gone), "{gone:?} was left behind");
    }
    assert!(doc.objects.contains_key(&unrelated));
}
