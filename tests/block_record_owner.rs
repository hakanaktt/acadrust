//! `add_entity` lists an entity in the block record its owner names, whichever record the entity before it went to.

use acadrust::entities::{EntityType, Line};
use acadrust::tables::{BlockRecord, TableEntry};
use acadrust::types::Handle;
use acadrust::CadDocument;

fn add_block(doc: &mut CadDocument, name: &str) -> Handle {
    let mut record = BlockRecord::new(name);
    let handle = doc.allocate_handle();
    record.set_handle(handle);
    doc.block_records.add(record).unwrap();
    handle
}

fn add_line(doc: &mut CadDocument, owner: Handle) -> Handle {
    let mut line = Line::new();
    line.common.owner_handle = owner;
    doc.add_entity(EntityType::Line(line)).unwrap()
}

fn listed(doc: &CadDocument, name: &str) -> Vec<Handle> {
    doc.block_records.get(name).unwrap().entity_handles.clone()
}

#[test]
fn each_entity_is_listed_in_its_own_record() {
    let mut doc = CadDocument::new();
    let a = add_block(&mut doc, "A");
    let b = add_block(&mut doc, "B");

    let owners = [a, a, b, a, b, b];
    let lines: Vec<Handle> = owners.iter().map(|&o| add_line(&mut doc, o)).collect();

    assert_eq!(listed(&doc, "A"), [lines[0], lines[1], lines[3]]);
    assert_eq!(listed(&doc, "B"), [lines[2], lines[4], lines[5]]);
}

#[test]
fn removing_a_record_does_not_misplace_the_next_entity() {
    let mut doc = CadDocument::new();
    let a = add_block(&mut doc, "A");
    let b = add_block(&mut doc, "B");
    let c = add_block(&mut doc, "C");

    add_line(&mut doc, b);
    doc.block_records.remove("A");
    let in_b = add_line(&mut doc, b);
    let in_c = add_line(&mut doc, c);
    // The removed record's handle matches nothing now: model space.
    let orphan = add_line(&mut doc, a);

    assert_eq!(listed(&doc, "B").last(), Some(&in_b));
    assert_eq!(listed(&doc, "C"), [in_c]);
    assert!(listed(&doc, "*Model_Space").contains(&orphan));
}

#[test]
fn an_unknown_owner_goes_to_model_space() {
    let mut doc = CadDocument::new();
    let a = add_block(&mut doc, "A");

    let in_a = add_line(&mut doc, a);
    let orphan = add_line(&mut doc, Handle::new(0xFFFF));

    assert_eq!(listed(&doc, "A"), [in_a]);
    assert!(listed(&doc, "*Model_Space").contains(&orphan));
}
