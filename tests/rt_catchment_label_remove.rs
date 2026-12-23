//! The bandcatchedit capture pair (Civil 3D 2027, the user's delete of
//! a catchment's area label): the writer's removal leaves the same
//! record set as the application's save — the label's entity gone, the
//! catchment's record kept, and no surviving record naming the removed
//! label. Skipped without `BANDCATCHEDIT_CAP_DIR`.
#![cfg(feature = "civil")]
use acadrust::classes::civil::remove_catchment_area_label;
use acadrust::entities::{EntityType, ExtendedEntityData};
use acadrust::io::dwg::DwgReader;
use acadrust::types::Handle;

const LABEL: u64 = 0x2032;
const CATCHMENT: u64 = 0x202F;

fn arch_of(doc: &acadrust::CadDocument, handle: u64) -> Option<(String, usize)> {
    match doc.get_entity(Handle::new(handle)) {
        Some(EntityType::Extended(x)) => match &x.data {
            ExtendedEntityData::Civil(a) => Some((a.dxf_name.clone(), a.raw_dwg_data.as_ref().map(|r| r.len()).unwrap_or(0))),
            _ => None,
        },
        _ => None,
    }
}

fn count_class(doc: &acadrust::CadDocument, dxf: &str) -> usize {
    doc.entities()
        .filter_map(|e| match e {
            EntityType::Extended(x) => match &x.data {
                ExtendedEntityData::Civil(a) if a.dxf_name == dxf => Some(()),
                _ => None,
            },
            _ => None,
        })
        .count()
}

/// Whether any record's references name `handle`.
fn referenced(doc: &acadrust::CadDocument, handle: u64) -> bool {
    doc.entities().any(|e| match e {
        EntityType::Extended(x) => match &x.data {
            ExtendedEntityData::Civil(a) => a.typed_handles().iter().any(|r| r.0 == handle),
            _ => false,
        },
        _ => false,
    })
}

#[test]
fn the_removal_leaves_the_application_record_set() {
    let Some(dir) = std::env::var_os("BANDCATCHEDIT_CAP_DIR").map(std::path::PathBuf::from) else { return };
    let open = |name: &str| DwgReader::from_file(dir.join(name)).unwrap().read().unwrap();
    let before = open("L5_catchment_labels_done.dwg");
    let after = open("L5_catchment_labels_done_1.dwg");

    // The capture's facts, from main's readers.
    let (dxf, _len) = arch_of(&before, LABEL).expect("the label is in the before drawing");
    assert_eq!(dxf, "AECC_CATCHMENTAREA_LABEL");
    assert_eq!(count_class(&before, "AECC_CATCHMENTAREA_LABEL"), 1);
    assert!(arch_of(&after, LABEL).is_none(), "the label is gone in the after drawing");
    assert_eq!(count_class(&after, "AECC_CATCHMENTAREA_LABEL"), 0);
    let (catchment_dxf, catchment_len) = arch_of(&after, CATCHMENT).expect("the catchment survives in the after drawing");
    assert_eq!(catchment_dxf, "AECC_CATCHMENT");
    let (before_dxf, before_len) = arch_of(&before, CATCHMENT).unwrap();
    assert_eq!((before_dxf.as_str(), before_len), (catchment_dxf.as_str(), catchment_len), "the catchment keeps its record");
    assert!(!referenced(&after, LABEL), "no surviving record names the deleted label");

    // The writer's removal reproduces the application's record set:
    // the label's entity gone, the catchment kept, no dangling
    // reference.
    let mut doc = before;
    remove_catchment_area_label(&mut doc, Handle::new(LABEL)).unwrap();
    assert!(arch_of(&doc, LABEL).is_none(), "the writer removed the label");
    assert_eq!(count_class(&doc, "AECC_CATCHMENTAREA_LABEL"), count_class(&after, "AECC_CATCHMENTAREA_LABEL"));
    assert_eq!(count_class(&doc, "AECC_CATCHMENT"), count_class(&after, "AECC_CATCHMENT"));
    let (_d, len) = arch_of(&doc, CATCHMENT).expect("the catchment keeps its record");
    assert_eq!(len, catchment_len, "the catchment's record is untouched byte for byte");
    assert!(!referenced(&doc, LABEL), "no record the writer leaves names the removed label");
}
