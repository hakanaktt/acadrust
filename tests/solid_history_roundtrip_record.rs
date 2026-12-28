//! Before R2007 a 3DSOLID (REGION, BODY, SURFACE) names its history object
//! (an `AcDbShHistory` owned by the solid) from an `ACAD_XREC_ROUNDTRIP`
//! XRECORD in its extension dictionary: `102 ACAD_SOLID_HIST`, then the
//! history as a hard owner (`360`). From R2007 the solid names its history
//! itself, through its history handle. A DWG write for R2007 or later must
//! move the history from the record into the handle; otherwise the history
//! object names an owner that does not point back to it.

use std::io::Cursor;

use acadrust::entities::{solid3d::Solid3D, EntityType};
use acadrust::objects::{
    ObjectType, SolidHistoryBox, SolidHistoryNodeBase, SolidHistoryOperation, XRecord,
};
use acadrust::types::{DxfVersion, Handle};
use acadrust::{CadDocument, DwgReader, DwgWriter};

const ROUNDTRIP: &str = "ACAD_XREC_ROUNDTRIP";
const SOLID_HISTORY: &str = "ACAD_SOLID_HIST";

/// A solid at `version` whose history is named only from a round-trip
/// record holding the keys `keys`, each followed by the history handle.
/// Returns the document, the solid, its history object and the record.
fn document(version: DxfVersion, keys: &[&str]) -> (CadDocument, Handle, Handle, Handle) {
    let mut doc = CadDocument::with_version(version);
    let solid = doc.add_entity(EntityType::Solid3D(Box::new(Solid3D::new()))).unwrap();
    let history = doc
        .create_solid_history(
            solid,
            SolidHistoryOperation::Box(Box::new(SolidHistoryBox {
                base: SolidHistoryNodeBase::new(1),
                length: 2.0,
                width: 3.0,
                height: 4.0,
                ..SolidHistoryBox::default()
            })),
        )
        .unwrap()
        .root;
    // The layout before R2007: no history handle on the solid.
    match doc.get_entity_mut(solid) {
        Some(EntityType::Solid3D(value)) => value.history_handle = None,
        other => panic!("no solid: {other:?}"),
    }
    let dictionary = doc.ensure_extension_dictionary(solid);
    let mut record = XRecord::new();
    record.handle = doc.allocate_handle();
    record.owner = dictionary;
    for key in keys {
        record.add_string(102, *key);
        record.add_handle(360, history);
    }
    let record_handle = record.handle;
    doc.objects
        .insert(record_handle, ObjectType::XRecord(record));
    match doc.objects.get_mut(&dictionary) {
        Some(ObjectType::Dictionary(value)) => value.add_entry(ROUNDTRIP, record_handle),
        other => panic!("no extension dictionary: {other:?}"),
    }
    (doc, solid, history, record_handle)
}

fn dwg_roundtrip(doc: &CadDocument) -> CadDocument {
    let bytes = DwgWriter::write_to_vec(doc).expect("DWG write");
    DwgReader::from_stream(Cursor::new(bytes))
        .read()
        .expect("DWG read")
}

fn history_handle(doc: &CadDocument, solid: Handle) -> Option<Handle> {
    match doc.get_entity(solid) {
        Some(EntityType::Solid3D(value)) => value.history_handle,
        other => panic!("no solid: {other:?}"),
    }
}

fn history_owner(doc: &CadDocument, history: Handle) -> Handle {
    match doc.objects.get(&history) {
        Some(ObjectType::DynamicBlock(value)) => value.owner,
        other => panic!("no history object: {other:?}"),
    }
}

#[test]
fn a_dwg_from_r2007_names_the_history_from_the_solid() {
    for version in [DxfVersion::AC1021, DxfVersion::AC1024, DxfVersion::AC1032] {
        let (doc, solid, history, record) = document(version, &[SOLID_HISTORY]);
        let read = dwg_roundtrip(&doc);
        assert_eq!(history_handle(&read, solid), Some(history), "{version:?}");
        assert_eq!(history_owner(&read, history), solid, "{version:?}");
        assert!(
            !read.objects.contains_key(&record),
            "{version:?}: the round-trip record is still written"
        );
    }
}

#[test]
fn a_dwg_before_r2007_keeps_the_round_trip_record() {
    let (doc, _, _, record) = document(DxfVersion::AC1018, &[SOLID_HISTORY]);
    let read = dwg_roundtrip(&doc);
    assert!(read.objects.contains_key(&record));
}

#[test]
fn a_round_trip_record_with_other_keys_is_kept() {
    let (doc, solid, _, record) = document(DxfVersion::AC1032, &[SOLID_HISTORY, "OTHER_DATA"]);
    let read = dwg_roundtrip(&doc);
    assert!(read.objects.contains_key(&record));
    assert_eq!(history_handle(&read, solid), None);
}
