//! The captured delete (the entdel capture's guarded d9pipe pair,
//! `ENTDEL_d9pipe_1.dwg` → `ENTDEL_d9pipe_2.dwg`, the application's own
//! deletion of the pipe at handle `4778`): the pipe's record goes, its
//! two connector records (`AECC_NETWORK_PART_CONNECTOR` `4779`, `477A`,
//! the slots its own layout lists) go with it, and the
//! `AECC_GRAPH_PROFILE_NETWORK_PART` record that names it hard (`484E`)
//! goes too. The capture's census — `AeccDbPipe` 2→1,
//! `AeccDbGraphProfileNetworkPart` 5→4, `AeccDbNetworkPartConnector`
//! 8→6, `AeccDbNetwork` 1→1 — is a pure removal: the application added
//! nothing, and no surviving entity names a removed record back. The
//! survivors repair their naming references, each in its own captured
//! form: the network drops the pipe from its parts list, the paired
//! connectors of the meeting ends (`4770`, `4771`) null their pair
//! slots in place — the slot and its kind stay, the handle goes to
//! zero — and the profile view `476F` loses the gone graph part.
//!
//! TWO differences of the application's save are named and skipped,
//! pinned by assertions that turn red when someone completes them.
//! The pipe-specific one: the application's save regenerates the part
//! definition object at a fresh, application-allocated handle (`4F35`
//! out, `523A` in — the record keeps its length but 51 bytes change
//! inside the class body no record model decodes), re-keys the
//! `AECC_NETWORK_PART_DEFS` dictionary entry from the old size key to
//! the regenerated one (`…SRS78.488` -> `…SRS66.24`), and re-points
//! the surviving structure `4773` (one hard-pointer reference in its
//! typed stream plus ~116 further bytes across its record this decode
//! does not model) — the rebuilt file keeps the before-file's
//! definition chain. The regeneration is the application's
//! parts-catalog logic, not a derivable byte map: the fresh handle is
//! its allocator state (the structure delete's save allocates
//! sequentially from the header seed, the pipe delete's skips nine
//! handles the file does not explain), the changed body bytes are
//! catalog state no record model decodes, the dictionary's new key is
//! a catalog-computed string, and the trigger is delete-kind-dependent
//! (the structure delete's save keeps `4F35` byte for byte). The other
//! difference is the network's two cached summary spans, which stay
//! the before-file's bytes where the application's save moves them
//! (fields the reader does not map). The network's data-stream fields
//! are written the application's way; the crate's writer keeps records
//! it does not edit, so both skips stay.
//!
//! The stage files' md5s are verified against the capture's
//! `MANIFEST.md5` before anything is compared, so the test fails over
//! an empty folder. Skipped without `ENTDEL_CAP_DIR`.
#![cfg(feature = "civil")]
use acadrust::classes::aec::civil::create::remove_pipe;
use acadrust::entities::{EntityType, ExtendedEntityData};
use acadrust::io::dwg::security::md5;
use acadrust::io::dwg::{DwgReader, DwgWriter};
use acadrust::objects::ObjectType;
use acadrust::types::Handle;
use acadrust::CadDocument;
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

/// The pipe, its connectors, its graph part, and the survivors whose
/// repairs the capture carries: the capture's own handles.
const PIPE: u64 = 0x4778;
const CONNECTORS: [u64; 2] = [0x4779, 0x477A];
const GRAPH_PART: u64 = 0x484E;
const NETWORK: u64 = 0x4774;
const PAIRED: [u64; 2] = [0x4770, 0x4771];
const VIEW: u64 = 0x476F;
/// Survivors that name no removed record: the drawing's other pipe, its
/// structures (one of them `PAIRED`'s owner), and the pipe's style
/// object — they carry byte for bit.
const SECOND_PIPE: u64 = 0x477B;
const OTHER_STRUCTURE: u64 = 0x4775;
const STYLE: u64 = 0x2C80;
/// The structure whose record the application's save re-points at the
/// regenerated part definition (the named skip's comparison side).
const STRUCTURE: u64 = 0x4773;
const PART_DEF: u64 = 0x4F35;
const PART_DEF_REGEN: u64 = 0x523A;
const BEFORE: &str = "ENTDEL_d9pipe_1.dwg";
const AFTER: &str = "ENTDEL_d9pipe_2.dwg";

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

/// The entity's decoded texts.
fn strings_of(doc: &CadDocument, handle: u64) -> Option<Vec<String>> {
    match doc.get_entity(Handle::new(handle)) {
        Some(EntityType::Extended(x)) => match &x.data {
            ExtendedEntityData::Civil(a) => Some(a.decode().strings.clone()),
            _ => None,
        },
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

/// The census without the object at `handle` (the regenerated
/// definition's line, for the named-skip comparison).
fn census_without(set: &BTreeSet<String>, handle: u64) -> BTreeSet<String> {
    let line = format!(" {:X} owner=", handle);
    set.iter().filter(|l| !l.contains(&line)).cloned().collect()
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

/// The entity's decoded reference handles.
fn refs_of(doc: &CadDocument, handle: u64) -> Option<Vec<(u64, u8)>> {
    match doc.get_entity(Handle::new(handle)) {
        Some(EntityType::Extended(x)) => match &x.data {
            ExtendedEntityData::Civil(a) => Some(a.typed_handles()),
            _ => None,
        },
        _ => None,
    }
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
    // removed records are in the before-file and gone from the
    // after-file, the census moves exactly as captured, and no
    // surviving entity names a removed record back.
    assert!(
        record_of(&before, PIPE).is_some() && record_of(&after, PIPE).is_none(),
        "the pipe {PIPE:X} is in the before-file and gone from the application's after-file"
    );
    for h in CONNECTORS {
        assert!(
            record_of(&before, h).is_some() && record_of(&after, h).is_none(),
            "the connector {h:X} is in the before-file and gone from the application's after-file"
        );
    }
    assert!(
        record_of(&before, GRAPH_PART).is_some() && record_of(&after, GRAPH_PART).is_none(),
        "the graph part {GRAPH_PART:X} is in the before-file and gone from the application's after-file"
    );
    let (before_counts, after_counts) = (class_counts(&before), class_counts(&after));
    assert_eq!(before_counts.get("AECC_PIPE"), Some(&2), "the before-file holds two pipes");
    assert_eq!(after_counts.get("AECC_PIPE"), Some(&1), "the application's after-file holds one pipe");
    assert_eq!(
        (before_counts.get("AECC_GRAPH_PROFILE_NETWORK_PART"), after_counts.get("AECC_GRAPH_PROFILE_NETWORK_PART")),
        (Some(&5), Some(&4)),
        "the graph parts move five to four"
    );
    assert_eq!(
        (before_counts.get("AECC_NETWORK_PART_CONNECTOR"), after_counts.get("AECC_NETWORK_PART_CONNECTOR")),
        (Some(&8), Some(&6)),
        "the connectors move eight to six"
    );
    assert_eq!(
        (before_counts.get("AECC_NETWORK"), after_counts.get("AECC_NETWORK")),
        (Some(&1), Some(&1)),
        "the network's own count does not move"
    );
    for h in [PIPE, GRAPH_PART].into_iter().chain(CONNECTORS) {
        assert!(
            entities_naming(&after, h).is_empty(),
            "no entity of the application's after-file names the removed record {h:X} back"
        );
    }

    // The application's repairs, in their own captured forms: the
    // paired connectors null their pair slots in place (824 -> 822
    // bytes), the network drops the pipe from its parts list (1231 ->
    // 1228, the same texts), the profile view loses the gone graph
    // part (1563 -> 1558, the same texts).
    for h in PAIRED {
        assert_eq!(
            record_of(&before, h).map(|r| r.len()),
            Some(824),
            "the paired connector {h:X} carries 824 bytes before"
        );
        assert_eq!(
            record_of(&after, h).map(|r| r.len()),
            Some(822),
            "the application's paired connector {h:X} is the null-slot repair (822 bytes)"
        );
        assert_eq!(
            strings_of(&before, h),
            strings_of(&after, h),
            "the paired connector {h:X}'s texts carry"
        );
    }
    assert_eq!(
        record_of(&after, NETWORK).map(|r| r.len()),
        Some(1228),
        "the application's network record is the ref-drop repair (1228 bytes)"
    );
    assert_eq!(strings_of(&before, NETWORK), strings_of(&after, NETWORK), "the network's texts carry");
    assert_eq!(
        record_of(&after, VIEW).map(|r| r.len()),
        Some(1558),
        "the application's profile view record is its own graph-part repair (1558 bytes)"
    );
    assert_eq!(strings_of(&before, VIEW), strings_of(&after, VIEW), "the profile view's texts carry");

    // The save-time regeneration (the named skip's comparison side):
    // the definition object leaves at `4F35` and re-enters at `523A`
    // with the same length, and the surviving structure re-points.
    assert!(
        before.objects.contains_key(&Handle::new(PART_DEF)) && !after.objects.contains_key(&Handle::new(PART_DEF)),
        "the part definition {PART_DEF:X} is in the before-file and gone from the application's after-file"
    );
    assert!(
        !before.objects.contains_key(&Handle::new(PART_DEF_REGEN)) && after.objects.contains_key(&Handle::new(PART_DEF_REGEN)),
        "the regenerated definition {PART_DEF_REGEN:X} is new in the application's after-file"
    );
    assert_eq!(
        object_record_of(&before, PART_DEF).map(|r| r.len()),
        object_record_of(&after, PART_DEF_REGEN).map(|r| r.len()),
        "the regenerated definition carries the same length as the one it replaces"
    );
    assert_eq!(
        strings_of(&before, STRUCTURE),
        strings_of(&after, STRUCTURE),
        "the surviving structure's texts carry through the regeneration"
    );
    assert!(
        refs_of(&before, STRUCTURE).into_iter().flatten().any(|(h, _)| h == PART_DEF),
        "the surviving structure names the before-file's definition"
    );
    assert!(
        !refs_of(&after, STRUCTURE).into_iter().flatten().any(|(h, _)| h == PART_DEF)
            && refs_of(&after, STRUCTURE).into_iter().flatten().any(|(h, _)| h == PART_DEF_REGEN),
        "the application's after-file re-points the surviving structure at the regenerated definition"
    );
    assert_eq!(
        object_record_of(&before, STYLE),
        object_record_of(&after, STYLE),
        "the pipe's style object carries byte for bit through the application's save"
    );

    // The application's own edit through the writer.
    let mut doc = DwgReader::from_file(cap.join(BEFORE)).unwrap().read().unwrap();
    remove_pipe(&mut doc, Handle::new(PIPE)).expect("the writer removes the pipe");

    // THE SHAPE: the census equal to the application's, the removed
    // records gone, no record naming them back, the paired connectors
    // bit for bit the application's, the network and profile view
    // repairs in their named forms, the untouched survivors carrying,
    // and the before-file's definition chain kept.
    assert_eq!(
        census_lines(&doc),
        census_lines(&after),
        "the rebuilt census equals the application's after-file census"
    );
    for h in [PIPE, GRAPH_PART].into_iter().chain(CONNECTORS) {
        assert!(
            record_of(&doc, h).is_none(),
            "the rebuilt drawing holds none of the removed records ({h:X} gone)"
        );
        assert!(
            entities_naming(&doc, h).is_empty(),
            "no entity of the rebuilt drawing names the removed record {h:X} back"
        );
    }
    for h in PAIRED {
        assert_eq!(
            record_of(&doc, h),
            record_of(&after, h),
            "the rebuilt paired connector {h:X} is the application's record bit for bit"
        );
    }
    let rebuilt_network = record_of(&doc, NETWORK).expect("the network's rebuilt record");
    let app_network = record_of(&after, NETWORK).expect("the application's network record");
    let before_network = record_of(&before, NETWORK).expect("the before-file's network record");
    assert_eq!(rebuilt_network.len(), app_network.len(), "the rebuilt network record is the application's length");
    // Everywhere but the two cached summary spans the record is the
    // application's bit for bit; in the spans the before-file's bytes —
    // the named gap (`rt_named_gap_pins.rs` pins it red-when-fixed).
    for index in 0..app_network.len() {
        if (740..743).contains(&index) || (767..775).contains(&index) {
            continue;
        }
        assert_eq!(
            rebuilt_network[index], app_network[index],
            "the rebuilt network byte {index} is the application's (but for the two named-gap summary spans)"
        );
    }
    for &(from, to) in &[(740usize, 743usize), (767usize, 775usize)] {
        assert_eq!(
            &rebuilt_network[from..to],
            &before_network[from..to],
            "the rebuilt network keeps the before-file's payload bytes {from}..{to} (the named gap)"
        );
    }
    let rebuilt_view = record_of(&doc, VIEW).expect("the profile view's rebuilt record");
    let app_view = record_of(&after, VIEW).expect("the application's profile view record");
    assert_eq!(rebuilt_view.len(), 1558, "the rebuilt profile view is the application's length");
    assert_eq!(rebuilt_view, app_view, "the rebuilt profile view is the application's record bit for bit");
    assert_eq!(
        strings_of(&doc, VIEW),
        strings_of(&after, VIEW),
        "the rebuilt profile view's texts are the application's"
    );
    assert_eq!(
        record_of(&doc, SECOND_PIPE),
        record_of(&after, SECOND_PIPE),
        "the drawing's other pipe carries byte for bit"
    );
    assert_eq!(
        record_of(&doc, OTHER_STRUCTURE),
        record_of(&after, OTHER_STRUCTURE),
        "a structure that names no removed record carries byte for bit"
    );
    assert_eq!(
        record_of(&doc, STRUCTURE),
        record_of(&before, STRUCTURE),
        "named skip: the surviving structure keeps the before-file's record (the before-file's definition ref)"
    );
    assert_eq!(
        object_record_of(&doc, PART_DEF),
        object_record_of(&before, PART_DEF),
        "named skip: the rebuilt definition object keeps the before-file's bytes"
    );
    assert!(
        !doc.objects.contains_key(&Handle::new(PART_DEF_REGEN)),
        "the rebuilt drawing holds no regenerated definition"
    );
    assert_eq!(
        object_record_of(&doc, STYLE),
        object_record_of(&after, STYLE),
        "the pipe's style object carries byte for bit through the writer too"
    );
    assert_eq!(
        census_without(&object_census_lines(&doc), PART_DEF),
        census_without(&object_census_lines(&after), PART_DEF_REGEN),
        "the rebuilt object census equals the application's, but for the regenerated definition (the named skip)"
    );

    // The crate file, written to the folder ENTDEL_CAP_OUT names (the
    // system temp folder without it), re-read: the same shape after the
    // save.
    let out_dir = std::env::var_os("ENTDEL_CAP_OUT").map(PathBuf::from).unwrap_or_else(std::env::temp_dir);
    std::fs::create_dir_all(&out_dir).expect("the output folder is created");
    let out_path = out_dir.join("ENTDEL9_pipe_delete.dwg");
    DwgWriter::write_to_file(&out_path, &doc).expect("the crate file writes");
    let back = DwgReader::from_file(&out_path).unwrap().read().unwrap();
    assert_eq!(
        census_lines(&back),
        census_lines(&after),
        "the crate file's census equals the application's after-file census"
    );
    for h in PAIRED {
        assert_eq!(
            record_of(&back, h),
            record_of(&after, h),
            "the crate file's paired connector {h:X} is the application's record bit for bit after the save"
        );
    }
    for h in [PIPE, GRAPH_PART].into_iter().chain(CONNECTORS) {
        assert!(record_of(&back, h).is_none(), "the crate file carries none of the removed records ({h:X})");
    }

    // The writer's named refusals: the removed pipe again, a structure
    // and the network (records of other classes), and a pipe whose
    // stored record no longer re-encodes bit for bit.
    let gone = remove_pipe(&mut doc, Handle::new(PIPE));
    assert!(
        matches!(gone, Err(acadrust::error::DxfError::Parse(_))),
        "the removed pipe is refused by name, got {gone:?}"
    );
    let structure_again = remove_pipe(&mut doc, Handle::new(STRUCTURE));
    assert!(
        matches!(structure_again, Err(acadrust::error::DxfError::Parse(_))),
        "a structure is refused by name, got {structure_again:?}"
    );
    let network_again = remove_pipe(&mut doc, Handle::new(NETWORK));
    assert!(
        matches!(network_again, Err(acadrust::error::DxfError::Parse(_))),
        "the network is refused by name, got {network_again:?}"
    );
    let mut broken = DwgReader::from_file(cap.join(BEFORE)).unwrap().read().unwrap();
    match broken.get_entity_mut(Handle::new(SECOND_PIPE)) {
        Some(EntityType::Extended(x)) => match &mut x.data {
            ExtendedEntityData::Civil(a) => {
                // The stored record truncated: the re-encode rebuilds the
                // record's tail (the handle stream), so the roundtrip is
                // no longer bit for bit and the qualification must refuse.
                let raw = a.raw_dwg_data.take().expect("the pipe's stored record");
                a.raw_dwg_data = Some(raw[..raw.len() / 2].to_vec());
            }
            _ => panic!("the pipe is not an arch record"),
        },
        _ => panic!("the pipe is missing"),
    }
    let unencodable = remove_pipe(&mut broken, Handle::new(SECOND_PIPE));
    assert!(
        matches!(unencodable, Err(acadrust::error::DxfError::Parse(_))),
        "a record that does not re-encode is refused by name, got {unencodable:?}"
    );
}
