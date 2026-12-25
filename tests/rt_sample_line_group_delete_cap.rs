//! The captured delete (the entdel capture's guarded d12samplelinegroup
//! pair, `ENTDEL_d12samplelinegroup_1.dwg` →
//! `ENTDEL_d12samplelinegroup_2.dwg`, the application's own deletion of
//! the sample line group `SLG-1`, handle `1389`): the application's
//! after-file holds no `AECC_SAMPLE_LINE_GROUP 1389` and nothing else
//! left the file but the naming closure — the group's 32 sample lines
//! and the lines' labeling that name it back, and the 64 sections and
//! 32 corridor sections the lines' naming pulls in (lines 164→132,
//! sections 460→396, corridor sections 164→132, labelings 2→1; the
//! section views stay, the drawing's belong to the other group's
//! lines); the object census stays. No surviving record names a deleted
//! handle back — the other group and the other labeling keep their own
//! family's entries — so no entity record moves beyond the cascade, and
//! the rebuilt drawing matches that shape: census equal, every
//! surviving entity record the application's own byte for byte. The
//! application's after-file carries four differences the writer does
//! not make, each pinned by an assertion that turns red when someone
//! completes it:
//! 1. the root settings node `B8` drops the group's entry (13015 →
//!    12297 bytes) — an AECC *object* repair the crate's object writer
//!    has no reference-edit re-encode yet, so the rebuilt drawing keeps
//!    the before bytes;
//! 2. the network part catalog def node `1138`'s bytes change in place
//!    (15 bytes) without naming anything — another app-only object
//!    rewrite, so the rebuilt drawing keeps the before bytes;
//! 3. the alignment station labeling `103E` grows (1347 → 1389 bytes)
//!    without naming anything — an app-only *entity* rewrite the
//!    writer does not make, so the rebuilt drawing keeps the before
//!    bytes;
//! 4. the alignment geompoint labeling `1040`'s bytes change (82 bytes
//!    in place) without naming anything — likewise, the rebuilt
//!    drawing keeps the before bytes.
//!
//! Plus the writer's named refusals: a record of another class (a
//! sample line is not a sample line group), the removed group again,
//! and a record that no longer re-encodes bit for bit. The stages are
//! verified against the capture's `MANIFEST.md5` before anything is
//! compared, so the test fails over an empty folder. Skipped without
//! `ENTDEL_CAP_DIR`.
#![cfg(feature = "civil")]

use acadrust::classes::aec::civil::create::remove_sample_line_group;
use acadrust::entities::{EntityType, ExtendedEntityData};
use acadrust::error::DxfError;
use acadrust::io::dwg::security::md5;
use acadrust::io::dwg::{DwgReader, DwgWriter};
use acadrust::objects::ObjectType;
use acadrust::types::Handle;
use acadrust::CadDocument;
use std::collections::BTreeSet;
use std::path::PathBuf;

/// The deleted group, its labeling, its first deleted line, and the
/// root settings node whose rewrite the crate does not make: the
/// capture's own handles.
const TARGET: u64 = 0x1389;
const LABELING: u64 = 0x138B;
const FIRST_LINE: u64 = 0x138C;
const ROOT_NODE: u64 = 0xB8;
const CATALOG_NODE: u64 = 0x1138;
const STATION_LABELING: u64 = 0x103E;
const GEOMPOINT_LABELING: u64 = 0x1040;
const BEFORE: &str = "ENTDEL_d12samplelinegroup_1.dwg";
const AFTER: &str = "ENTDEL_d12samplelinegroup_2.dwg";

/// The census the cascade moves, class by class (before → after).
const CENSUS_MOVES: [(&str, usize, usize); 5] = [
    ("AECC_SAMPLE_LINE_GROUP", 2, 1),
    ("AECC_SAMPLE_LINE", 164, 132),
    ("AECC_SAMPLELINE_LABELING", 2, 1),
    ("AECC_SECTION", 460, 396),
    ("AECC_SECTION_CORRIDOR", 164, 132),
];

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

/// The model-space AECC entity census lines ("CLASS HANDLE").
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

/// The whole-file AECC object census lines ("CLASS HANDLE").
fn object_census_lines(doc: &CadDocument) -> BTreeSet<String> {
    doc.objects
        .iter()
        .filter_map(|(h, o)| match o {
            ObjectType::Civil(a) if a.dxf_name.starts_with("AECC") => {
                Some(format!("{} {:X}", a.dxf_name, h.value()))
            }
            _ => None,
        })
        .collect()
}

/// The per-class model-space census counts ("CLASS COUNT").
fn class_counts(doc: &CadDocument) -> BTreeMap<String, usize> {
    let mut counts = BTreeMap::new();
    for line in census_lines(doc) {
        let class = line.split(' ').next().expect("a census line's class").to_string();
        *counts.entry(class).or_default() += 1;
    }
    counts
}

/// The entities whose reference streams or reactors name `handle`.
fn naming(doc: &CadDocument, handle: u64) -> BTreeSet<u64> {
    doc.entities()
        .filter_map(|e| match e {
            EntityType::Extended(x) => match &x.data {
                ExtendedEntityData::Civil(a)
                    if a.typed_handles().iter().any(|(h, _)| *h == handle)
                        || x.common.reactors.iter().any(|r| r.value() == handle) =>
                {
                    Some(x.common.handle.value())
                }
                _ => None,
            },
            _ => None,
        })
        .collect()
}

use std::collections::BTreeMap;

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

    // THE COMPARISON SIDE, asserted against the application's own
    // stages: the census moves, the naming, the untouched survivors,
    // the app-only object.
    let after_census = census_lines(&after);
    assert!(!after_census.contains(&format!("AECC_SAMPLE_LINE_GROUP {TARGET:X}")), "the application's after-file holds no deleted group");
    assert!(!after_census.contains(&format!("AECC_SAMPLELINE_LABELING {LABELING:X}")), "the application's after-file holds no deleted labeling");
    assert!(!after_census.contains(&format!("AECC_SAMPLE_LINE {FIRST_LINE:X}")), "the application's after-file holds no deleted line");
    let counts = class_counts(&before);
    let after_counts = class_counts(&after);
    for (class, was, now) in CENSUS_MOVES {
        assert_eq!(counts.get(class), Some(&was), "the before-file's {class} census");
        assert_eq!(after_counts.get(class), Some(&now), "the application's after-file {class} census (the cascade)");
    }
    for (class, count) in &counts {
        if CENSUS_MOVES.iter().any(|(c, _, _)| c == class) {
            continue;
        }
        assert_eq!(after_counts.get(class), Some(count), "the application's after-file moves no {class} census");
    }
    assert_eq!(object_census_lines(&before), object_census_lines(&after), "the application's object census stays");
    assert_eq!(naming(&before, TARGET).len(), 33, "exactly the labeling and the group's 32 lines name the group back");
    assert!(naming(&after, TARGET).is_empty(), "the application's after-file names the group back in no entity");
    // The two app-only entity rewrites: they name no deleted handle.
    assert!(!naming(&before, TARGET).contains(&STATION_LABELING), "the station labeling names no deleted group back");
    assert!(!naming(&before, TARGET).contains(&GEOMPOINT_LABELING), "the geompoint labeling names no deleted group back");
    assert_ne!(
        record_of(&before, STATION_LABELING).as_deref(),
        record_of(&after, STATION_LABELING).as_deref(),
        "the application's after-file rewrites the station labeling's bytes"
    );
    assert_ne!(
        record_of(&before, GEOMPOINT_LABELING).as_deref(),
        record_of(&after, GEOMPOINT_LABELING).as_deref(),
        "the application's after-file rewrites the geompoint labeling's bytes"
    );
    let station_was = record_of(&before, STATION_LABELING).expect("the station labeling reads");
    let station_app = record_of(&after, STATION_LABELING).expect("the application's station labeling reads");
    assert_eq!(station_was.len(), 1347, "the capture's station labeling");
    assert_eq!(station_app.len(), 1389, "the application's station labeling rewrite grows the record");
    let geompoint_was = record_of(&before, GEOMPOINT_LABELING).expect("the geompoint labeling reads");
    assert_eq!(geompoint_was.len(), record_of(&after, GEOMPOINT_LABELING).expect("the application's geompoint labeling reads").len(), "the application's geompoint labeling rewrite keeps the length");
    for e in after.entities() {
        let EntityType::Extended(x) = e else { continue };
        let ExtendedEntityData::Civil(_) = &x.data else { continue };
        let h = x.common.handle.value();
        if h == STATION_LABELING || h == GEOMPOINT_LABELING {
            continue;
        }
        assert_eq!(
            record_of(&before, h).as_deref(),
            record_of(&after, h).as_deref(),
            "the application moves no entity record beyond the cascade and the two app-only rewrites ({h:X})"
        );
    }
    assert_ne!(
        object_record_of(&before, ROOT_NODE),
        object_record_of(&after, ROOT_NODE),
        "the application's after-file rewrites the root settings node's bytes (the capture: the change is app-only)"
    );
    let catalog_was = object_record_of(&before, CATALOG_NODE).expect("the catalog def node reads");
    let catalog_app = object_record_of(&after, CATALOG_NODE).expect("the application's catalog def node reads");
    assert_eq!(catalog_was.len(), catalog_app.len(), "the application's catalog def node rewrite keeps the length");
    assert_ne!(catalog_was, catalog_app, "the application's after-file rewrites the catalog def node's bytes (it names no deleted handle, the change is app-only)");

    // The application's own edit through the writer.
    let mut doc = DwgReader::from_file(cap.join(BEFORE)).unwrap().read().unwrap();
    remove_sample_line_group(&mut doc, Handle::new(TARGET)).expect("the writer removes the sample line group");

    // THE SHAPE: the census equal to the application's, every surviving
    // entity record its own byte for byte, no entity naming a deleted
    // handle back, the named-gap record keeping the crate's shape.
    assert_eq!(census_lines(&doc), after_census, "the rebuilt census equals the application's after-file census");
    assert_eq!(object_census_lines(&doc), object_census_lines(&after), "the rebuilt object census equals the application's");
    for e in after.entities() {
        let EntityType::Extended(x) = e else { continue };
        let ExtendedEntityData::Civil(_) = &x.data else { continue };
        let h = x.common.handle.value();
        if h == STATION_LABELING || h == GEOMPOINT_LABELING {
            continue;
        }
        assert_eq!(
            record_of(&doc, h).as_deref(),
            record_of(&after, h).as_deref(),
            "the untouched record {h:X} carries"
        );
    }
    assert!(naming(&doc, TARGET).is_empty(), "no entity of the rebuilt drawing names the deleted group back");
    assert!(naming(&doc, LABELING).is_empty(), "no entity of the rebuilt drawing names the deleted labeling back");
    assert!(naming(&doc, FIRST_LINE).is_empty(), "no entity of the rebuilt drawing names a deleted line back");
    // Named gap 1, pinned: the root settings node keeps the before bytes.
    assert_eq!(
        object_record_of(&doc, ROOT_NODE),
        object_record_of(&before, ROOT_NODE),
        "the rebuilt root settings node keeps the before-file's bytes (the named gap: the app-only rewrite is an io/ change)"
    );
    // Named gap 2, pinned: the catalog def node keeps the before bytes.
    assert_eq!(
        object_record_of(&doc, CATALOG_NODE).as_deref(),
        Some(catalog_was.as_slice()),
        "the rebuilt catalog def node keeps the before-file's bytes (the named gap: the app-only rewrite is an io/ change)"
    );
    // Named gaps 3 and 4, pinned: the two app-only labelings keep the
    // before bytes.
    assert_eq!(
        record_of(&doc, STATION_LABELING).as_deref(),
        Some(station_was.as_slice()),
        "the rebuilt station labeling keeps the before-file's bytes (the named gap: the app-only rewrite is an io/ change)"
    );
    assert_eq!(
        record_of(&doc, GEOMPOINT_LABELING).as_deref(),
        Some(geompoint_was.as_slice()),
        "the rebuilt geompoint labeling keeps the before-file's bytes (the named gap: the app-only rewrite is an io/ change)"
    );

    // The crate file, written to the folder ENTDEL_CAP_OUT names (the
    // system temp folder without it), re-read: the same shape after the
    // save, the named gap included.
    let out_dir = std::env::var_os("ENTDEL_CAP_OUT").map(PathBuf::from).unwrap_or_else(std::env::temp_dir);
    std::fs::create_dir_all(&out_dir).expect("the output folder is created");
    let out_path = out_dir.join("ENTDEL1222_sample_line_group_delete.dwg");
    DwgWriter::write_to_file(&out_path, &doc).expect("the crate file writes");
    let back = DwgReader::from_file(&out_path).unwrap().read().unwrap();
    assert_eq!(
        census_lines(&back),
        after_census,
        "the crate file's census equals the application's after-file census"
    );
    assert!(
        naming(&back, TARGET).is_empty(),
        "the crate file names the deleted group back in no entity"
    );

    // The writer's named refusals: a record of another class (a
    // surviving sample line is not a sample line group), the removed
    // group again, and a record that no longer re-encodes bit for bit.
    let other_line = census_lines(&doc)
        .iter()
        .find_map(|l| l.strip_prefix("AECC_SAMPLE_LINE ").map(|h| u64::from_str_radix(h, 16).expect("a census handle")))
        .expect("a surviving sample line");
    let not_a_group = remove_sample_line_group(&mut doc, Handle::new(other_line));
    assert!(
        matches!(not_a_group, Err(DxfError::Parse(_))),
        "a record of another class is refused by name, got {not_a_group:?}"
    );
    let gone = remove_sample_line_group(&mut doc, Handle::new(TARGET));
    assert!(
        matches!(gone, Err(DxfError::Parse(_))),
        "the removed sample line group is refused by name, got {gone:?}"
    );
    let mut broken = DwgReader::from_file(cap.join(BEFORE)).unwrap().read().unwrap();
    match broken.get_entity_mut(Handle::new(TARGET)) {
        Some(EntityType::Extended(x)) => match &mut x.data {
            ExtendedEntityData::Civil(a) => {
                // The stored record truncated: the re-encode rebuilds the
                // record's tail (the handle stream), so the roundtrip is
                // no longer bit for bit and the qualification must refuse.
                let raw = a.raw_dwg_data.take().expect("the group's stored record");
                a.raw_dwg_data = Some(raw[..raw.len() / 2].to_vec());
            }
            _ => panic!("the sample line group is not an arch record"),
        },
        _ => panic!("the sample line group is missing"),
    }
    let unencodable = remove_sample_line_group(&mut broken, Handle::new(TARGET));
    assert!(
        matches!(unencodable, Err(DxfError::Parse(_))),
        "a record that does not re-encode is refused by name, got {unencodable:?}"
    );
}
