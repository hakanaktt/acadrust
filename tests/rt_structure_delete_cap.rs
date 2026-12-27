//! The captured delete (the entdel capture's guarded d9structure pair,
//! `ENTDEL_d9structure_1.dwg` → `ENTDEL_d9structure_2.dwg`, the
//! application's own deletion of the structure at handle `4773`): the
//! structure's record goes, its two connector records
//! (`AECC_NETWORK_PART_CONNECTOR` `4771`, `4772`) go with it, and the
//! `AECC_GRAPH_PROFILE_NETWORK_PART` record that names it hard (`484B`)
//! goes too. The capture's census — `AeccDbStructure` 3→2,
//! `AeccDbGraphProfileNetworkPart` 5→4, `AeccDbNetworkPartConnector`
//! 8→6, `AeccDbNetwork` 1→1, `AeccDbPipe` 2→2 — is a pure removal: the
//! application added nothing, and no surviving entity names a removed
//! record back. The survivors repair their naming references, each in
//! its own captured form: the network drops the structure from its
//! parts list, the paired connectors of the meeting ends (`477A`, the
//! pipe `4778`'s end, and `477C`, the pipe `477B`'s end) null their
//! pair slots in place — the slot and its kind stay, the handle goes to
//! zero — and the profile view `476F` loses the gone graph part. The
//! object census does not move at all: no part definition is
//! regenerated on this save (the pipe pair's save regenerates one).
//!
//! TWO differences of the application's save stay named on this pair,
//! pinned by assertions that turn red when someone completes them:
//! the network's two cached summary spans stay the before-file's bytes
//! where the application's save moves them (fields the reader does not
//! map), and the record's cached preview keeps the before-file's bytes
//! — the crown band the application re-caches onto the first surviving
//! structure's surface (the display cache; no model says which
//! structure each preview polyline draws, so the writer keeps the
//! before-file's box — a stale box until the application regenerates
//! it). The network's other data-stream fields are written the
//! application's way, and no part definition is regenerated on this
//! save.
//!
//! The stage files' md5s are verified against the capture's
//! `MANIFEST.md5` before anything is compared, so the test fails over
//! an empty folder. Skipped without `ENTDEL_CAP_DIR`.
#![cfg(feature = "civil")]
use acadrust::classes::aec::civil::create::remove_structure;
use acadrust::entities::{EntityType, ExtendedEntityData};
use acadrust::io::dwg::security::md5;
use acadrust::io::dwg::{DwgReader, DwgWriter};
use acadrust::objects::ObjectType;
use acadrust::types::Handle;
use acadrust::CadDocument;
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

/// The structure, its connectors, its graph part, and the survivors
/// whose repairs the capture carries: the capture's own handles.
const STRUCTURE: u64 = 0x4773;
const CONNECTORS: [u64; 2] = [0x4771, 0x4772];
const GRAPH_PART: u64 = 0x484B;
const NETWORK: u64 = 0x4774;
const PAIRED: [u64; 2] = [0x477A, 0x477C];
const VIEW: u64 = 0x476F;
/// Survivors that name no removed record: the drawing's two pipes and
/// the other structure — they carry byte for bit.
const PIPE: u64 = 0x4778;
const SECOND_PIPE: u64 = 0x477B;
const OTHER_STRUCTURE: u64 = 0x4775;
/// The structure's part definition and style objects — the definition
/// is the one the pipe pair's save regenerates; this save keeps it.
const PART_DEF: u64 = 0x4F35;
const STYLE: u64 = 0x2B39;
const BEFORE: &str = "ENTDEL_d9structure_1.dwg";
const AFTER: &str = "ENTDEL_d9structure_2.dwg";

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
    // removed records are in the before-file and gone from the
    // after-file, the census moves exactly as captured, no surviving
    // entity names a removed record back, and the object census does
    // not move.
    assert!(
        record_of(&before, STRUCTURE).is_some() && record_of(&after, STRUCTURE).is_none(),
        "the structure {STRUCTURE:X} is in the before-file and gone from the application's after-file"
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
    assert_eq!(
        (before_counts.get("AECC_STRUCTURE"), after_counts.get("AECC_STRUCTURE")),
        (Some(&3), Some(&2)),
        "the structures move three to two"
    );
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
    assert_eq!(
        (before_counts.get("AECC_PIPE"), after_counts.get("AECC_PIPE")),
        (Some(&2), Some(&2)),
        "the pipes' count does not move"
    );
    for h in [STRUCTURE, GRAPH_PART].into_iter().chain(CONNECTORS) {
        assert!(
            entities_naming(&after, h).is_empty(),
            "no entity of the application's after-file names the removed record {h:X} back"
        );
    }
    assert_eq!(
        object_census_lines(&before),
        object_census_lines(&after),
        "the application's save moves no object on this pair"
    );

    // The application's repairs, in their own captured forms: the
    // paired connectors null their pair slots in place (824 -> 822
    // bytes), the network drops the structure from its parts list
    // (1231 -> 1228, the same texts), the profile view loses the gone
    // graph part (1563 -> 1558, the same texts).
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

    // The application's own edit through the writer.
    let mut doc = DwgReader::from_file(cap.join(BEFORE)).unwrap().read().unwrap();
    remove_structure(&mut doc, Handle::new(STRUCTURE)).expect("the writer removes the structure");

    // THE SHAPE: the census equal to the application's, the removed
    // records gone, no record naming them back, the paired connectors
    // bit for bit the application's, the network and profile view
    // repairs in their named forms, the untouched survivors carrying,
    // and the object census equal to the application's (no definition
    // is regenerated on this save).
    assert_eq!(
        census_lines(&doc),
        census_lines(&after),
        "the rebuilt census equals the application's after-file census"
    );
    for h in [STRUCTURE, GRAPH_PART].into_iter().chain(CONNECTORS) {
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
    // Everywhere but the named gaps the record is the application's bit
    // for bit; in the gaps the before-file's bytes — the two cached
    // summary spans and the cached preview's crown band (the display
    // cache), pinned red-when-fixed in `rt_named_gap_pins.rs`.
    const CROWN_SPANS: [(usize, usize); 9] = [
        (252, 260),
        (276, 284),
        (336, 344),
        (408, 416),
        (432, 440),
        (468, 476),
        (492, 500),
        (648, 656),
        (672, 680),
    ];
    for index in 0..app_network.len() {
        if (740..744).contains(&index)
            || (766..775).contains(&index)
            || CROWN_SPANS.iter().any(|&(from, to)| (from..to).contains(&index))
        {
            continue;
        }
        assert_eq!(
            rebuilt_network[index], app_network[index],
            "the rebuilt network byte {index} is the application's (but for the named gaps)"
        );
    }
    for &(from, to) in &[(740usize, 744usize), (766usize, 775usize)] {
        assert_eq!(
            &rebuilt_network[from..to],
            &before_network[from..to],
            "the rebuilt network keeps the before-file's payload bytes {from}..{to} (the named gap)"
        );
    }
    for &(from, to) in &CROWN_SPANS {
        assert_eq!(
            &rebuilt_network[from..to],
            &before_network[from..to],
            "the rebuilt network keeps the before-file's crown-band bytes {from}..{to} (the named gap)"
        );
    }
    assert_eq!(rebuilt_network[252], 0x6f, "the rebuilt network record carries the before-file's payload byte at 252 (the preview stays the before-file's bytes)");
    assert_eq!(app_network[252], 0x8e, "the application's save moves the payload byte at 252");
    assert_eq!(before_network[252], 0x6f, "the before-file's payload byte at 252");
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
        record_of(&doc, PIPE),
        record_of(&after, PIPE),
        "the drawing's first pipe carries byte for bit"
    );
    assert_eq!(
        record_of(&doc, SECOND_PIPE),
        record_of(&after, SECOND_PIPE),
        "the drawing's second pipe carries byte for bit"
    );
    assert_eq!(
        record_of(&doc, OTHER_STRUCTURE),
        record_of(&after, OTHER_STRUCTURE),
        "a structure that names no removed record carries byte for bit"
    );
    assert_eq!(
        object_record_of(&doc, PART_DEF),
        object_record_of(&after, PART_DEF),
        "the part definition carries byte for bit through the writer (no regeneration on this save)"
    );
    assert_eq!(
        object_record_of(&doc, STYLE),
        object_record_of(&after, STYLE),
        "the structure's style object carries byte for bit through the writer too"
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
    let out_path = out_dir.join("ENTDEL9_structure_delete.dwg");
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
    for h in [STRUCTURE, GRAPH_PART].into_iter().chain(CONNECTORS) {
        assert!(record_of(&back, h).is_none(), "the crate file carries none of the removed records ({h:X})");
    }

    // The writer's named refusals: the removed structure again, a pipe
    // and the network (records of other classes), and a structure whose
    // stored record no longer re-encodes bit for bit.
    let gone = remove_structure(&mut doc, Handle::new(STRUCTURE));
    assert!(
        matches!(gone, Err(acadrust::error::DxfError::Parse(_))),
        "the removed structure is refused by name, got {gone:?}"
    );
    let pipe_again = remove_structure(&mut doc, Handle::new(PIPE));
    assert!(
        matches!(pipe_again, Err(acadrust::error::DxfError::Parse(_))),
        "a pipe is refused by name, got {pipe_again:?}"
    );
    let network_again = remove_structure(&mut doc, Handle::new(NETWORK));
    assert!(
        matches!(network_again, Err(acadrust::error::DxfError::Parse(_))),
        "the network is refused by name, got {network_again:?}"
    );
    let mut broken = DwgReader::from_file(cap.join(BEFORE)).unwrap().read().unwrap();
    match broken.get_entity_mut(Handle::new(OTHER_STRUCTURE)) {
        Some(EntityType::Extended(x)) => match &mut x.data {
            ExtendedEntityData::Civil(a) => {
                // The stored record truncated: the re-encode rebuilds the
                // record's tail (the handle stream), so the roundtrip is
                // no longer bit for bit and the qualification must refuse.
                let raw = a.raw_dwg_data.take().expect("the structure's stored record");
                a.raw_dwg_data = Some(raw[..raw.len() / 2].to_vec());
            }
            _ => panic!("the structure is not an arch record"),
        },
        _ => panic!("the structure is missing"),
    }
    let unencodable = remove_structure(&mut broken, Handle::new(OTHER_STRUCTURE));
    assert!(
        matches!(unencodable, Err(acadrust::error::DxfError::Parse(_))),
        "a record that does not re-encode is refused by name, got {unencodable:?}"
    );
}
