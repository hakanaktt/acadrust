//! The captured delete (the entdel capture's guarded d9network pair,
//! `ENTDEL_d9network_1.dwg` → `ENTDEL_d9network_2.dwg`, the
//! application's own deletion of the pipe network at handle `4C68`,
//! "Storm Sewer Network"): the network's record goes and its whole
//! family goes with it — every pipe (7), every structure (8), every
//! connector (28) and every graph part — the forty-four records the
//! network names and they name each other. The capture's census —
//! `AeccDbNetwork` 1→0, `AeccDbNetworkPartConnector` 28→0,
//! `AeccDbPipe` 7→0, `AeccDbStructure` 8→0 — is a pure removal: the
//! application added nothing, no surviving ENTITY names any removed
//! record back, and the object census does not move.
//!
//! ONE difference of the application's save is named and skipped,
//! pinned by an assertion that turns red when someone completes it:
//! the root settings node `8C` (`AECC_ROOT_SETTINGS_NODE`) names every
//! removed record in its reference stream, and the application's save
//! drops those references (10924 → 10576 bytes, the same naming
//! records); this crate's writer cannot repair an object's reference
//! stream yet, so the rebuilt file carries the node as the before-file
//! carries it — the entdel35 §3 pattern.
//!
//! The stage files' md5s are verified against the capture's
//! `MANIFEST.md5` before anything is compared, so the test fails over
//! an empty folder. Skipped without `ENTDEL_CAP_DIR`.
#![cfg(feature = "civil")]
use acadrust::classes::aec::civil::create::remove_network;
use acadrust::entities::{EntityType, ExtendedEntityData};
use acadrust::io::dwg::security::md5;
use acadrust::io::dwg::{DwgReader, DwgWriter};
use acadrust::objects::ObjectType;
use acadrust::types::Handle;
use acadrust::CadDocument;
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

/// The network and its whole family: the capture's own handles.
const NETWORK: u64 = 0x4C68;
const CONNECTORS: [u64; 28] = [
    0x4C77, 0x4C78, 0x4C83, 0x4C84, 0x4C8F, 0x4C90, 0x4C92, 0x4C93, 0x4C9E, 0x4C9F, 0x4CA1, 0x4CA2,
    0x4CAD, 0x4CAE, 0x4CB0, 0x4CB1, 0x4CBC, 0x4CBD, 0x4CBF, 0x4CC0, 0x4CCB, 0x4CCC, 0x4CCE, 0x4CCF,
    0x4CDA, 0x4CDB, 0x4CDD, 0x4CDE,
];
const PIPES: [u64; 7] = [0x4C76, 0x4C8E, 0x4C9D, 0x4CAC, 0x4CBB, 0x4CCA, 0x4CD9];
const STRUCTURES: [u64; 8] = [0x4C73, 0x4C82, 0x4C91, 0x4CA0, 0x4CAF, 0x4CBE, 0x4CCD, 0x4CDC];
/// The root settings node whose reference stream names every removed
/// record (the named skip).
const ROOT_NODE: u64 = 0x8C;
const BEFORE: &str = "ENTDEL_d9network_1.dwg";
const AFTER: &str = "ENTDEL_d9network_2.dwg";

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

/// The whole-file model-space AECC census lines ("CLASS HANDLE"), as
/// the application's census files carry them.
fn census_lines(doc: &CadDocument) -> BTreeSet<String> {
    doc.model_space_entities()
        .filter_map(|e| match e {
            EntityType::Extended(x) => match &x.data {
                ExtendedEntityData::Civil(a) => Some(format!("{} {:X}", a.dxf_name, x.common.handle.value())),
                _ => None,
            },
            _ => None,
        })
        .collect()
}

/// AECC class -> member count, over ALL entities.
fn class_counts(doc: &CadDocument) -> BTreeMap<String, usize> {
    let mut map: BTreeMap<String, usize> = BTreeMap::new();
    for e in doc.entities() {
        if let EntityType::Extended(x) = e {
            if let ExtendedEntityData::Civil(a) = &x.data {
                *map.entry(a.dxf_name.clone()).or_insert(0) += 1;
            }
        }
    }
    map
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
                ExtendedEntityData::Civil(a) if a.typed_handles().iter().any(|(h, _)| *h == handle) => {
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
    // network and its whole family are in the before-file and gone from
    // the after-file, the census moves exactly as captured, no
    // surviving entity names a removed record back, the object census
    // does not move, and the root settings node's save repair is there
    // to be skipped.
    assert!(
        record_of(&before, NETWORK).is_some() && record_of(&after, NETWORK).is_none(),
        "the network {NETWORK:X} is in the before-file and gone from the application's after-file"
    );
    let removed: Vec<u64> = [NETWORK].into_iter().chain(PIPES).chain(STRUCTURES).chain(CONNECTORS).collect();
    assert_eq!(removed.len(), 44, "the network's family is the capture's forty-four records");
    for h in &removed {
        assert!(
            record_of(&before, *h).is_some() && record_of(&after, *h).is_none(),
            "the family record {h:X} is in the before-file and gone from the application's after-file"
        );
    }
    let (before_counts, after_counts) = (class_counts(&before), class_counts(&after));
    let count = |map: &BTreeMap<String, usize>, name: &str| map.get(name).copied().unwrap_or(0);
    assert_eq!(
        (count(&before_counts, "AECC_NETWORK"), count(&after_counts, "AECC_NETWORK")),
        (1, 0),
        "the networks move one to zero"
    );
    assert_eq!(
        (count(&before_counts, "AECC_PIPE"), count(&after_counts, "AECC_PIPE")),
        (7, 0),
        "the pipes move seven to zero"
    );
    assert_eq!(
        (count(&before_counts, "AECC_STRUCTURE"), count(&after_counts, "AECC_STRUCTURE")),
        (8, 0),
        "the structures move eight to zero"
    );
    assert_eq!(
        (
            count(&before_counts, "AECC_NETWORK_PART_CONNECTOR"),
            count(&after_counts, "AECC_NETWORK_PART_CONNECTOR")
        ),
        (28, 0),
        "the connectors move twenty-eight to zero"
    );
    for h in &removed {
        assert!(
            entities_naming(&after, *h).is_empty(),
            "no entity of the application's after-file names the removed record {h:X} back"
        );
    }
    assert_eq!(
        object_census_lines(&before),
        object_census_lines(&after),
        "the application's save moves no object in or out"
    );
    assert_eq!(
        object_record_of(&before, ROOT_NODE).map(|r| r.len()),
        Some(10924),
        "the root settings node carries 10924 bytes before"
    );
    assert_eq!(
        object_record_of(&after, ROOT_NODE).map(|r| r.len()),
        Some(10576),
        "the application's save repairs the root settings node's reference stream (10576 bytes)"
    );
    assert_ne!(
        object_record_of(&before, ROOT_NODE),
        object_record_of(&after, ROOT_NODE),
        "the application's save drops the root node's naming references (the named skip's comparison side)"
    );

    // The application's own edit through the writer.
    let mut doc = DwgReader::from_file(cap.join(BEFORE)).unwrap().read().unwrap();
    remove_network(&mut doc, Handle::new(NETWORK)).expect("the writer removes the network");

    // THE SHAPE: the census equal to the application's, the whole
    // family gone, no record naming any of them back, the object census
    // equal to the application's, and the root settings node carrying
    // the before-file's bytes (the named skip, pinned).
    assert_eq!(
        census_lines(&doc),
        census_lines(&after),
        "the rebuilt census equals the application's after-file census"
    );
    for h in &removed {
        assert!(
            record_of(&doc, *h).is_none(),
            "the rebuilt drawing holds none of the removed records ({h:X} gone)"
        );
        assert!(
            entities_naming(&doc, *h).is_empty(),
            "no entity of the rebuilt drawing names the removed record {h:X} back"
        );
    }
    assert_eq!(
        object_record_of(&doc, ROOT_NODE),
        object_record_of(&before, ROOT_NODE),
        "named skip: the rebuilt root settings node keeps the before-file's bytes"
    );
    assert_eq!(
        object_census_lines(&doc),
        object_census_lines(&after),
        "the rebuilt object census equals the application's after-file's"
    );

    // The crate file, written to the folder ENTDEL_CAP_OUT names (the
    // system temp folder without it), re-read: the same shape after the
    // save.
    let out_dir = std::env::var_os("ENTDEL_CAP_OUT").map(PathBuf::from).unwrap_or_else(std::env::temp_dir);
    std::fs::create_dir_all(&out_dir).expect("the output folder is created");
    let out_path = out_dir.join("ENTDEL9_network_delete.dwg");
    DwgWriter::write_to_file(&out_path, &doc).expect("the crate file writes");
    let back = DwgReader::from_file(&out_path).unwrap().read().unwrap();
    assert_eq!(
        census_lines(&back),
        census_lines(&after),
        "the crate file's census equals the application's after-file census"
    );
    for h in &removed {
        assert!(record_of(&back, *h).is_none(), "the crate file carries none of the removed records ({h:X})");
    }
    assert_eq!(
        object_record_of(&back, ROOT_NODE),
        object_record_of(&before, ROOT_NODE),
        "the crate file carries the root settings node's before-file bytes after the save"
    );

    // The writer's named refusals: the removed network again, a record
    // of another class, and a network whose stored record no longer
    // re-encodes bit for bit.
    let gone = remove_network(&mut doc, Handle::new(NETWORK));
    assert!(
        matches!(gone, Err(acadrust::error::DxfError::Parse(_))),
        "the removed network is refused by name, got {gone:?}"
    );
    let other = doc
        .entities()
        .find_map(|e| match e {
            EntityType::Extended(x) => match &x.data {
                ExtendedEntityData::Civil(a) if a.dxf_name != "AECC_NETWORK" => Some(x.common.handle),
                _ => None,
            },
            _ => None,
        })
        .expect("the drawing holds another civil record");
    let wrong_class = remove_network(&mut doc, other);
    assert!(
        matches!(wrong_class, Err(acadrust::error::DxfError::Parse(_))),
        "a record of another class is refused by name, got {wrong_class:?}"
    );
    let mut broken = DwgReader::from_file(cap.join(BEFORE)).unwrap().read().unwrap();
    match broken.get_entity_mut(Handle::new(NETWORK)) {
        Some(EntityType::Extended(x)) => match &mut x.data {
            ExtendedEntityData::Civil(a) => {
                // The stored record truncated: the re-encode rebuilds the
                // record's tail (the handle stream), so the roundtrip is
                // no longer bit for bit and the qualification must refuse.
                let raw = a.raw_dwg_data.take().expect("the network's stored record");
                a.raw_dwg_data = Some(raw[..raw.len() / 2].to_vec());
            }
            _ => panic!("the network is not an arch record"),
        },
        _ => panic!("the network is missing"),
    }
    let unencodable = remove_network(&mut broken, Handle::new(NETWORK));
    assert!(
        matches!(unencodable, Err(acadrust::error::DxfError::Parse(_))),
        "a record that does not re-encode is refused by name, got {unencodable:?}"
    );
}
