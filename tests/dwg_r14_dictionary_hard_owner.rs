//! The R14 DWG dictionary byte that the reader takes as the hard-owner flag
//! (`read_dictionary`, `DxfVersion::AC1014`) must be written back: an R14 DWG
//! round trip must keep `Dictionary::hard_owner`, as R2000+ round trips do.

use acadrust::objects::ObjectType;
use acadrust::{CadDocument, DwgReader, DwgWriter, DxfVersion, Handle};
use std::io::Cursor;

fn dwg_roundtrip(doc: &CadDocument, version: DxfVersion) -> CadDocument {
    let mut copy = doc.clone();
    copy.version = version;
    let bytes = DwgWriter::write_to_vec(&copy).expect("write dwg");
    DwgReader::from_stream(Cursor::new(bytes))
        .read()
        .expect("parse dwg")
}

/// A fresh document whose dictionaries all have the hard-owner flag set.
fn document_with_hard_owner_dictionaries() -> (CadDocument, Vec<Handle>) {
    let mut doc = CadDocument::new();
    let mut handles = Vec::new();
    #[expect(clippy::iter_over_hash_type, reason = "each value is changed on its own")]
    for (handle, object) in doc.objects.iter_mut() {
        if let ObjectType::Dictionary(dict) = object {
            dict.hard_owner = true;
            handles.push(*handle);
        }
    }
    assert!(!handles.is_empty(), "a new document has dictionaries");
    (doc, handles)
}

fn hard_owner_count(doc: &CadDocument) -> (usize, usize) {
    let dicts: Vec<bool> = doc
        .objects
        .values()
        .filter_map(|o| match o {
            ObjectType::Dictionary(d) => Some(d.hard_owner),
            _ => None,
        })
        .collect();
    (dicts.iter().filter(|h| **h).count(), dicts.len())
}

#[test]
fn r14_dwg_round_trip_keeps_the_dictionary_hard_owner_flag() {
    let (doc, _) = document_with_hard_owner_dictionaries();
    let back = dwg_roundtrip(&doc, DxfVersion::AC1014);
    let (hard, total) = hard_owner_count(&back);
    assert!(total > 0);
    assert_eq!(
        hard, total,
        "R14: {hard} of {total} dictionaries kept hard_owner"
    );
}

#[test]
fn r14_dwg_round_trip_keeps_the_root_dictionary_flag() {
    let (doc, _) = document_with_hard_owner_dictionaries();
    let back = dwg_roundtrip(&doc, DxfVersion::AC1014);
    match back.objects.get(&back.header.named_objects_dict_handle) {
        Some(ObjectType::Dictionary(root)) => {
            assert!(root.hard_owner, "R14 root dictionary lost hard_owner")
        }
        _ => panic!("root dictionary missing"),
    }
}

#[test]
fn r2000_dwg_round_trip_keeps_the_dictionary_hard_owner_flag() {
    // Control: the R2000+ layout (cloning flag + hard-owner byte) already round-trips.
    let (doc, _) = document_with_hard_owner_dictionaries();
    let back = dwg_roundtrip(&doc, DxfVersion::AC1015);
    let (hard, total) = hard_owner_count(&back);
    assert_eq!(
        hard, total,
        "R2000: {hard} of {total} dictionaries kept hard_owner"
    );
}

#[test]
fn r14_dwg_round_trip_keeps_a_cleared_flag_cleared() {
    let mut doc = CadDocument::new();
    #[expect(clippy::iter_over_hash_type, reason = "each value is changed on its own")]
    for o in doc.objects.values_mut() {
        if let ObjectType::Dictionary(d) = o {
            d.hard_owner = false;
        }
    }
    let back = dwg_roundtrip(&doc, DxfVersion::AC1014);
    assert_eq!(hard_owner_count(&back).0, 0);
}
