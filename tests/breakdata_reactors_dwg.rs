//! The BREAKDATA object writer rewrites the object's handle stream after the
//! common write, and that rewrite emits the reactor list as it finds it — the
//! model list, else the reader's side channel — while the reactor count in
//! the main stream comes from the filtered list (5592115a). A BREAKDATA
//! whose reactors include a handle absent from the written file gets the
//! dangling handle in the file and the live ones shifted out of the count:
//! readers report "Object handle not found" / "Object was erased".

use std::io::Cursor;

use acadrust::entities::{EntityType, Line};
use acadrust::objects::{BreakData, BreakPointReference, DataObject, DataObjectData, ObjectType};
use acadrust::types::{Handle, Vector3};
use acadrust::{CadDocument, DwgReader, DwgWriter};

fn fixture() -> (CadDocument, Handle, Handle) {
    let mut document = CadDocument::new();
    let dimension = document
        .add_entity(EntityType::Line(Line::from_points(
            Vector3::new(0.0, 0.0, 0.0),
            Vector3::new(10.0, 0.0, 0.0),
        )))
        .unwrap();
    let doomed = document
        .add_entity(EntityType::Line(Line::from_points(
            Vector3::new(0.0, 1.0, 0.0),
            Vector3::new(10.0, 1.0, 0.0),
        )))
        .unwrap();

    let mut object = DataObject::new(DataObjectData::BreakData(BreakData {
        version: 1,
        dimension_reference: dimension,
        point_references: vec![BreakPointReference {
            reference_type: 0,
            flags: 0,
            identifier: -1,
            first_point: Vector3::new(1.0, 2.0, 0.0),
            second_point: Vector3::new(3.0, 4.0, 0.0),
            ..BreakPointReference::default()
        }],
        ..BreakData::default()
    }));
    object.handle = document.allocate_handle();
    let object_handle = object.handle;
    document
        .objects
        .insert(object.handle, ObjectType::DataObject(object));
    document.remove_entity(doomed).unwrap();
    (document, object_handle, doomed)
}

fn set_reactors(document: &mut CadDocument, object_handle: Handle, reactors: Vec<Handle>) {
    match document.objects.get_mut(&object_handle) {
        Some(ObjectType::DataObject(data)) => data.reactors = reactors,
        other => panic!("the BREAKDATA in the document: {other:?}"),
    }
}

fn roundtrip_reactors(document: &CadDocument, object_handle: Handle) -> Vec<Handle> {
    let bytes = DwgWriter::write_to_vec(document).unwrap();
    let back = DwgReader::from_stream(Cursor::new(bytes)).read().unwrap();
    match back.objects.get(&object_handle) {
        Some(ObjectType::DataObject(data)) => data.reactors.clone(),
        other => panic!("the BREAKDATA survives the roundtrip: {other:?}"),
    }
}

#[test]
fn breakdata_reactors_to_missing_handles_are_dropped() {
    let (mut document, object_handle, doomed) = fixture();
    let kept = document
        .add_entity(EntityType::Line(Line::from_points(
            Vector3::new(0.0, 2.0, 0.0),
            Vector3::new(10.0, 2.0, 0.0),
        )))
        .unwrap();
    set_reactors(&mut document, object_handle, vec![doomed, kept]);
    assert_eq!(
        roundtrip_reactors(&document, object_handle),
        vec![kept],
        "the dangling reactor must not take the live one's slot"
    );
}

#[test]
fn breakdata_live_reactors_survive() {
    // Control: a list that only holds live handles goes through as it is.
    let (mut document, object_handle, _doomed) = fixture();
    let kept = document
        .add_entity(EntityType::Line(Line::from_points(
            Vector3::new(0.0, 2.0, 0.0),
            Vector3::new(10.0, 2.0, 0.0),
        )))
        .unwrap();
    set_reactors(&mut document, object_handle, vec![kept]);
    assert_eq!(roundtrip_reactors(&document, object_handle), vec![kept]);
}
