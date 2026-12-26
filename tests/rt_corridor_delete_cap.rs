//! The captured delete (the entdel capture's guarded d11corridor pair,
//! `ENTDEL_d11corridor_1.dwg` → `ENTDEL_d11corridor_2.dwg`, the
//! application's own deletion of the "Corridor - (1)" at handle `14DB`,
//! its class's only member): the application's after-file holds ZERO
//! `AECC_CORRIDOR` — the absence IS the comparison side — and no other
//! class moves (the capture's census: `AeccDbCorridor` 1→0); the object
//! census moves nothing; no surviving entity names the corridor back
//! and no surviving entity's record differs at all: the corridor's
//! baselines and regions are not separate records, they live inside the
//! corridor's own 1 233 858-byte record, which goes with it.
//!
//! TWO differences of the application's after-file are named and
//! skipped, each pinned by an assertion that turns red when someone
//! completes it (the crate carries them as the before-file does):
//!
//! 1. the root settings node `B8` drops the corridor from its
//!    object-side reference stream (9970 → 9948 bytes) — a repair the
//!    crate's writer cannot make yet;
//! 2. the catalog def node `1138` carries a same-length save-time stamp
//!    zone (3224 bytes, first difference at byte 260), the application
//!    re-stamps it on every save.
//!
//! The stage files' md5s are verified against the capture's
//! `MANIFEST.md5` before anything is compared, so the test fails over
//! an empty folder. Skipped without `ENTDEL_CAP_DIR`.
#![cfg(feature = "civil")]
use acadrust::classes::aec::civil::create::remove_corridor;
use acadrust::entities::{EntityType, ExtendedEntityData};
use acadrust::io::dwg::security::md5;
use acadrust::io::dwg::{DwgReader, DwgWriter};
use acadrust::objects::ObjectType;
use acadrust::types::Handle;
use acadrust::CadDocument;
use std::collections::BTreeSet;
use std::path::PathBuf;

/// The capture's own handles: the removed corridor and the two
/// object-side records (the root settings node, the catalog def node).
const TARGET: u64 = 0x14DB;
const ROOT_NODE: u64 = 0xB8;
const CATALOG_NODE: u64 = 0x1138;
const BEFORE: &str = "ENTDEL_d11corridor_1.dwg";
const AFTER: &str = "ENTDEL_d11corridor_2.dwg";

fn md5_hex(b: &[u8]) -> String {
    md5(b).iter().map(|x| format!("{x:02x}")).collect()
}

/// The arch entity's whole stored record at `handle`.
fn record_of(doc: &CadDocument, handle: u64) -> Option<Vec<u8>> {
    match doc.get_entity(Handle::new(handle)) {
        Some(EntityType::Extended(x)) => match &x.data {
            ExtendedEntityData::Civil(a) => a.raw_dwg_data.clone(),
            _ => None,
        },
        _ => None,
    }
}

/// The arch object's whole stored record at `handle`.
fn object_record_of(doc: &CadDocument, handle: u64) -> Option<Vec<u8>> {
    match doc.objects.get(&Handle::new(handle)) {
        Some(ObjectType::Civil(a)) => a.raw_dwg_data.clone(),
        _ => None,
    }
}

/// The whole-file AECC entity census lines ("CLASS HANDLE"), over every
/// entity, as the application's census files carry them.
fn census_lines(doc: &CadDocument) -> BTreeSet<String> {
    doc.entities()
        .filter_map(|e| match e {
            EntityType::Extended(x) => match &x.data {
                ExtendedEntityData::Civil(a) => {
                    Some(format!("{} {:X}", a.dxf_name, x.common.handle.value()))
                }
                _ => None,
            },
            _ => None,
        })
        .collect()
}

/// The whole-file AECC object census lines ("CLASS HANDLE owner=.."),
/// as the capture's decode carries them.
fn object_census_lines(doc: &CadDocument) -> BTreeSet<String> {
    doc.objects
        .iter()
        .filter_map(|(h, o)| match o {
            ObjectType::Civil(a) if a.dxf_name.starts_with("AECC") => Some(format!(
                "{} {:X} owner={:X} reactors={:?} xdict={:?}",
                a.dxf_name,
                h.value(),
                a.owner.value(),
                a.reactors.iter().map(|r| format!("{:X}", r.value())).collect::<Vec<_>>(),
                a.xdictionary_handle.map(|d| format!("{:X}", d.value())),
            )),
            _ => None,
        })
        .collect()
}

/// The entities whose reference streams name `handle`.
fn entities_naming(doc: &CadDocument, handle: u64) -> BTreeSet<u64> {
    doc.entities()
        .filter_map(|e| match e {
            EntityType::Extended(x) => match &x.data {
                ExtendedEntityData::Civil(a)
                    if a.typed_handles().iter().any(|(h, _)| *h == handle) =>
                {
                    Some(x.common.handle.value())
                }
                _ => None,
            },
            _ => None,
        })
        .collect()
}

#[test]
fn the_captured_delete_leaves_the_application_s_shape() {
    let Some(cap) = std::env::var_os("ENTDEL_CAP_DIR").map(PathBuf::from) else {
        eprintln!("ENTDEL_CAP_DIR unset: the captured-delete proof is skipped");
        return;
    };

    // The capture's stages, verified against the manifest before
    // anything is compared (an empty folder fails here).
    let manifest = std::fs::read_to_string(cap.join("MANIFEST.md5")).expect("the capture's manifest reads");
    for name in [BEFORE, AFTER] {
        let got = md5_hex(&std::fs::read(cap.join(name)).expect("the stage reads"));
        assert!(
            manifest.lines().any(|l| l.ends_with(name) && l.starts_with(&got)),
            "{name}: md5 {got} is not the manifest's"
        );
    }

    let before = DwgReader::from_file(cap.join(BEFORE)).unwrap().read().unwrap();
    let after = DwgReader::from_file(cap.join(AFTER)).unwrap().read().unwrap();

    // THE COMPARISON SIDE, asserted on the application's own stage: the
    // corridor goes, its class moves 1→0, every other class holds its
    // handles, the object census moves nothing, no surviving entity's
    // record differs, and the object-side differences are the
    // application's own two.
    assert!(
        record_of(&before, TARGET).is_some() && record_of(&after, TARGET).is_none(),
        "the corridor {TARGET:X} is in the before-file and gone from the application's after-file"
    );
    assert!(
        census_lines(&after).iter().all(|l| !l.starts_with("AECC_CORRIDOR")),
        "the application's after-file holds zero corridors"
    );
    assert_eq!(
        census_lines(&before).iter().filter(|l| !l.ends_with(&format!(" {TARGET:X}"))).cloned().collect::<BTreeSet<_>>(),
        census_lines(&after),
        "no other class moves"
    );
    assert_eq!(
        object_census_lines(&before),
        object_census_lines(&after),
        "the application's object census moves nothing"
    );
    assert!(
        entities_naming(&after, TARGET).is_empty(),
        "no surviving record names the removed corridor back"
    );
    let root_before = object_record_of(&before, ROOT_NODE).expect("the root settings node");
    let root_after = object_record_of(&after, ROOT_NODE).expect("the root settings node survives");
    assert_eq!(
        (root_before.len(), root_after.len()),
        (9970, 9948),
        "named skip 1: the application's root settings node drops the corridor (9970 → 9948 bytes)"
    );
    assert_eq!(
        object_record_of(&after, CATALOG_NODE).as_deref().map(<[u8]>::len),
        object_record_of(&before, CATALOG_NODE).as_deref().map(<[u8]>::len),
        "named skip 2: the application's catalog def node is re-stamped at unchanged length"
    );

    // THE WRITER over the application's stage 1: the census moves are
    // the application's, every surviving entity's record is untouched,
    // and the two object-side differences stay as the before-file
    // carries them.
    let mut doc = DwgReader::from_file(cap.join(BEFORE)).unwrap().read().unwrap();
    remove_corridor(&mut doc, Handle::new(TARGET)).expect("the writer removes the corridor");
    assert!(
        record_of(&doc, TARGET).is_none(),
        "the removed corridor's record is gone"
    );
    assert_eq!(
        census_lines(&doc),
        census_lines(&after),
        "the rebuilt drawing's census lines equal the application's after-file census"
    );
    assert_eq!(
        object_census_lines(&doc),
        object_census_lines(&after),
        "the rebuilt drawing's object census equals the application's after-file's"
    );
    assert!(
        entities_naming(&doc, TARGET).is_empty(),
        "no surviving record names the removed corridor back"
    );
    // Named skip 1, pinned: the rebuilt root settings node keeps the
    // before-file's bytes (red when the crate repairs an object's
    // reference stream).
    assert_eq!(
        object_record_of(&doc, ROOT_NODE),
        Some(root_before.clone()),
        "named skip 1: the rebuilt root settings node keeps the before-file's record"
    );
    assert_ne!(
        object_record_of(&doc, ROOT_NODE),
        Some(root_after),
        "named skip 1: the application's root settings node differs"
    );
    // Named skip 2, pinned: the rebuilt catalog def node keeps the
    // before-file's bytes (red when someone reproduces the re-stamp).
    assert_eq!(
        object_record_of(&doc, CATALOG_NODE),
        object_record_of(&before, CATALOG_NODE),
        "named skip 2: the rebuilt catalog def node keeps the before-file's record"
    );

    // The crate file, written to the folder ENTDEL_CAP_OUT names (the
    // system temp folder without it), re-read: the same shape after the
    // save.
    let out_dir = std::env::var_os("ENTDEL_CAP_OUT").map(PathBuf::from).unwrap_or_else(std::env::temp_dir);
    std::fs::create_dir_all(&out_dir).expect("the output folder is created");
    let out_path = out_dir.join("ENTDEL11_corridor_delete.dwg");
    DwgWriter::write_to_file(&out_path, &doc).expect("the crate file writes");
    let back = DwgReader::from_file(&out_path).unwrap().read().unwrap();
    assert_eq!(
        census_lines(&back),
        census_lines(&after),
        "the crate file's census equals the application's after-file census (no corridor)"
    );
    assert_eq!(
        object_census_lines(&back),
        object_census_lines(&after),
        "the crate file's object census equals the application's after-file's"
    );
    assert_eq!(
        object_record_of(&back, ROOT_NODE),
        Some(root_before),
        "the crate file carries the before-file's root settings node record"
    );

    // The writer's named refusals: the removed corridor again, a record
    // of another class, and a record that no longer re-encodes bit for
    // bit.
    let gone = remove_corridor(&mut doc, Handle::new(TARGET));
    assert!(
        matches!(gone, Err(acadrust::error::DxfError::Parse(_))),
        "the removed corridor is refused by name, got {gone:?}"
    );
    let other_class = remove_corridor(&mut doc, Handle::new(ROOT_NODE));
    assert!(
        matches!(other_class, Err(acadrust::error::DxfError::Parse(_))),
        "a record of another class is refused by name, got {other_class:?}"
    );
    let mut broken = DwgReader::from_file(cap.join(BEFORE)).unwrap().read().unwrap();
    match broken.get_entity_mut(Handle::new(TARGET)) {
        Some(EntityType::Extended(x)) => match &mut x.data {
            ExtendedEntityData::Civil(a) => {
                // The stored record truncated: the re-encode rebuilds the
                // record's tail (the handle stream), so the roundtrip is
                // no longer bit for bit and the qualification must refuse.
                let raw = a.raw_dwg_data.take().expect("the corridor's stored record");
                a.raw_dwg_data = Some(raw[..raw.len() / 2].to_vec());
            }
            _ => panic!("the corridor is not an arch record"),
        },
        _ => panic!("the corridor is missing"),
    }
    let unencodable = remove_corridor(&mut broken, Handle::new(TARGET));
    assert!(
        matches!(unencodable, Err(acadrust::error::DxfError::Parse(_))),
        "a record that does not re-encode is refused by name, got {unencodable:?}"
    );
}
