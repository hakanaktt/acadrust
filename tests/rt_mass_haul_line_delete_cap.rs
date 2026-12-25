//! The captured delete (the entdel capture's guarded d18masshaulline
//! pair, `ENTDEL_d18masshaulline_1.dwg` →
//! `ENTDEL_d18masshaulline_2.dwg`, the application's own deletion of
//! the mass haul line `Mass Haul Line Total Volume`, handle `5D28`):
//! the application's after-file holds no `AECC_MASSHAULLINE 5D28` and
//! nothing else left the file — the model-space census is the
//! before-file's minus exactly the line's record, and the object census
//! (4030 `AECC` objects) stays. Two records named the line back and are
//! written again in the application's own per-holder style: the sample
//! line group `530B` has its `5D28/4` slot spliced out of its
//! reference stream (18163 → 18159 bytes), and the mass haul view
//! `5D29` has its two `5D28` entries zeroed in place — its slots stay,
//! the handles become handle zero, and eleven slots stay eleven. Nobody
//! names the line back afterwards, the root settings node `B8` names it
//! back as an object and drops the entry from its own stream (13058 →
//! 13036 bytes), and the network part catalog def node `1138`'s bytes
//! change without naming anything (an app-only rewrite). The rebuilt
//! drawing matches that shape — census equal, both repaired records'
//! reference streams exactly the application's own, no entity naming
//! the deleted line back, and the view's repair byte for byte the
//! application's own. The application's after-file carries three
//! differences the writer does not make, each pinned by an assertion
//! that turns red when someone completes it:
//! 1. the application's splice of the sample line group also re-packs
//!    the body's packed count (byte 16553 `a4` → `a9`, one byte
//!    shorter), so its record lands at 18159 bytes where the crate's
//!    re-encode shifts the body without it and lands at 18160 — the
//!    parsed records agree (the slot gone, the reference stream the
//!    application's own), the bytes differ from byte 16553 on;
//! 2. the application's zeroing of the mass haul view also re-packs its
//!    body — but here the crate's re-encode lands byte for byte on the
//!    application's own 1510 (this pin guards the equality: it turns
//!    red if a change makes the view's repair differ again);
//! 3. the settings node `B8` and the catalog def node `1138` keep the
//!    before bytes (the app-only object rewrites are io/ changes: the
//!    crate's object writer has no reference-edit re-encode yet).
//!
//! Plus the writer's named refusals: a record of another class (the
//! sample line group is not a mass haul line), the removed line again,
//! and a record that no longer re-encodes bit for bit. The stages are
//! verified against the capture's `MANIFEST.md5` before anything is
//! compared, so the test fails over an empty folder. Skipped without
//! `ENTDEL_CAP_DIR`.
#![cfg(feature = "civil")]

use acadrust::classes::aec::civil::create::remove_mass_haul_line;
use acadrust::entities::{EntityType, ExtendedEntityData};
use acadrust::error::DxfError;
use acadrust::io::dwg::security::md5;
use acadrust::io::dwg::{DwgReader, DwgWriter};
use acadrust::objects::ObjectType;
use acadrust::types::Handle;
use acadrust::CadDocument;
use std::collections::BTreeSet;
use std::path::PathBuf;

/// The deleted mass haul line, the sample line group and the mass haul
/// view that name it back, and the two objects whose rewrites the crate
/// does not make: the capture's own handles.
const TARGET: u64 = 0x5D28;
const SAMPLE_LINE_GROUP: u64 = 0x530B;
const MASS_HAUL_VIEW: u64 = 0x5D29;
const SETTINGS_NODE: u64 = 0xB8;
const CATALOG_NODE: u64 = 0x1138;
const BEFORE: &str = "ENTDEL_d18masshaulline_1.dwg";
const AFTER: &str = "ENTDEL_d18masshaulline_2.dwg";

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

/// Whether the arch OBJECT at `handle` names `named` back.
fn object_names(doc: &CadDocument, handle: u64, named: u64) -> bool {
    match doc.objects.get(&Handle::new(handle)) {
        Some(ObjectType::Civil(a)) => a.typed_handles().iter().any(|(h, _)| *h == named),
        _ => false,
    }
}

/// The entity's reference stream at `handle` as handle/code pairs.
fn refs_of(doc: &CadDocument, handle: u64) -> Vec<(u64, u8)> {
    match doc.get_entity(Handle::new(handle)) {
        Some(EntityType::Extended(x)) => match &x.data {
            ExtendedEntityData::Civil(a) => a.typed_handles().iter().map(|(r, c)| (*r, *c)).collect(),
            _ => vec![],
        },
        _ => vec![],
    }
}

/// The offsets where the two records' shared prefix differs.
fn differing_bytes(x: &[u8], y: &[u8]) -> Vec<usize> {
    x.iter()
        .zip(y.iter())
        .enumerate()
        .filter_map(|(i, (a, b))| (a != b).then_some(i))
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

    // THE COMPARISON SIDE, asserted against the application's own
    // stages: the census, the naming, the survivors, the app-only
    // objects.
    let mut after_census = census_lines(&before);
    after_census.remove(&format!("AECC_MASSHAULLINE {TARGET:X}"));
    assert_eq!(census_lines(&after), after_census, "the application's after-file census is the before-file's minus the mass haul line's record");
    assert_eq!(object_census_lines(&before), object_census_lines(&after), "the application's object census stays");
    assert_eq!(
        naming(&before, TARGET),
        BTreeSet::from([SAMPLE_LINE_GROUP, MASS_HAUL_VIEW]),
        "exactly the sample line group and the mass haul view name the line back"
    );
    assert!(naming(&after, TARGET).is_empty(), "the application's after-file names the line back nowhere");
    assert!(object_names(&before, SETTINGS_NODE, TARGET), "the root settings node names the deleted line back as an object");
    assert!(!object_names(&before, CATALOG_NODE, TARGET), "the catalog def node names no deleted mass haul line");
    let mut repaired = [SAMPLE_LINE_GROUP, MASS_HAUL_VIEW];
    repaired.sort_unstable();
    for e in after.entities() {
        let EntityType::Extended(x) = e else { continue };
        let ExtendedEntityData::Civil(_) = &x.data else { continue };
        let h = x.common.handle.value();
        if repaired.contains(&h) {
            assert_ne!(
                record_of(&before, h).as_deref(),
                record_of(&after, h).as_deref(),
                "the application's after-file re-writes the record {:X}", h
            );
        } else {
            assert_eq!(
                record_of(&before, h).as_deref(),
                record_of(&after, h).as_deref(),
                "the application moves no entity record beyond the two named repairs"
            );
        }
    }
    let settings_was = object_record_of(&before, SETTINGS_NODE).expect("the settings node reads");
    let settings_app = object_record_of(&after, SETTINGS_NODE).expect("the application's settings node reads");
    assert_eq!(settings_was.len(), 13058, "the capture's settings node");
    assert_eq!(settings_app.len(), 13036, "the application's settings node drops the line's entry (22 bytes)");
    let catalog_was = object_record_of(&before, CATALOG_NODE).expect("the catalog def node reads");
    let catalog_app = object_record_of(&after, CATALOG_NODE).expect("the application's catalog def node reads");
    assert_eq!(catalog_was.len(), catalog_app.len(), "the application's catalog def node rewrite keeps the length");
    assert_ne!(catalog_was, catalog_app, "the application's after-file rewrites the catalog def node's bytes (it names no deleted handle, the change is app-only)");

    // The application's own edit through the writer.
    let mut doc = DwgReader::from_file(cap.join(BEFORE)).unwrap().read().unwrap();
    remove_mass_haul_line(&mut doc, Handle::new(TARGET)).expect("the writer removes the mass haul line");

    // THE SHAPE: the census equal to the application's, both repairs'
    // reference streams exactly its own, the view's repair byte for
    // byte its own, every other entity record the application's own
    // byte for byte, no entity naming the deleted line back, the
    // named-gap objects keeping the crate's shape.
    assert_eq!(
        census_lines(&doc),
        after_census,
        "the rebuilt census equals the application's after-file census"
    );
    assert_eq!(
        object_census_lines(&doc),
        object_census_lines(&after),
        "the rebuilt object census equals the application's"
    );
    // The sample line group's repair: the slot gone at the parsed level
    // (the reference stream the application's own), the packed count as
    // the named gap 1.
    assert_eq!(
        refs_of(&doc, SAMPLE_LINE_GROUP),
        refs_of(&after, SAMPLE_LINE_GROUP),
        "the rebuilt sample line group's reference stream is the application's own (the line's slot gone)"
    );
    let was = record_of(&before, SAMPLE_LINE_GROUP).expect("the before sample line group reads");
    let mine = record_of(&doc, SAMPLE_LINE_GROUP).expect("the rebuilt sample line group reads");
    let app = record_of(&after, SAMPLE_LINE_GROUP).expect("the application's sample line group reads");
    assert_ne!(mine, was, "the rebuilt sample line group is written again");
    assert_eq!(mine.len(), 18160, "named gap 1: the crate's splice lands one byte above the application's rewrite");
    assert_eq!(app.len(), 18159, "named gap 1: the application's splice of the sample line group");
    let gap1 = differing_bytes(&mine, &app);
    assert_eq!(
        gap1.first(),
        Some(&16553),
        "named gap 1: the rebuilt sample line group differs from the application's re-pack from byte 16553 on"
    );
    assert_eq!(mine[16553], was[16553], "named gap 1: the crate's re-encode leaves the packed count byte");
    assert_eq!(app[16553], 0xa9, "named gap 1: the application re-packs the packed count byte");
    assert_eq!(mine[16553], 0xa4, "named gap 1: the packed count byte as the before-file's");
    // The mass haul view's repair: the entries zeroed in place, byte
    // for byte the application's own.
    assert_eq!(
        refs_of(&doc, MASS_HAUL_VIEW),
        refs_of(&after, MASS_HAUL_VIEW),
        "the rebuilt mass haul view's reference stream is the application's own (eleven slots, the handles zeroed)"
    );
    assert_ne!(
        record_of(&doc, MASS_HAUL_VIEW).as_deref(),
        record_of(&before, MASS_HAUL_VIEW).as_deref(),
        "the rebuilt mass haul view is written again"
    );
    assert_eq!(
        record_of(&doc, MASS_HAUL_VIEW).as_deref(),
        record_of(&after, MASS_HAUL_VIEW).as_deref(),
        "the rebuilt mass haul view is byte for byte the application's own zeroing"
    );
    // Every other entity record: the application's own bytes.
    for e in after.entities() {
        let EntityType::Extended(x) = e else { continue };
        let ExtendedEntityData::Civil(_) = &x.data else { continue };
        let h = x.common.handle.value();
        if repaired.contains(&h) {
            continue;
        }
        let was = record_of(&before, h);
        let app = record_of(&after, h);
        assert_eq!(was.as_deref(), app.as_deref(), "the application moves no entity record beyond the two named repairs");
        assert_eq!(record_of(&doc, h).as_deref(), app.as_deref(), "the untouched record {h:X} carries");
    }
    assert!(
        naming(&doc, TARGET).is_empty(),
        "no entity of the rebuilt drawing names the deleted mass haul line back"
    );
    // Named gap 3, pinned: the two objects keep the before bytes.
    assert_eq!(
        object_record_of(&doc, SETTINGS_NODE),
        object_record_of(&before, SETTINGS_NODE),
        "the rebuilt settings node keeps the before-file's bytes (the named gap: the app's entry drop is an object re-encode the crate's object writer lacks)"
    );
    assert_eq!(
        object_record_of(&doc, CATALOG_NODE),
        object_record_of(&before, CATALOG_NODE),
        "the rebuilt catalog def node keeps the before-file's bytes (the named gap: the app-only rewrite is an io/ change)"
    );

    // The crate file, written to the folder ENTDEL_CAP_OUT names (the
    // system temp folder without it), re-read: the same shape after the
    // save, the named gaps included.
    let out_dir = std::env::var_os("ENTDEL_CAP_OUT").map(PathBuf::from).unwrap_or_else(std::env::temp_dir);
    std::fs::create_dir_all(&out_dir).expect("the output folder is created");
    let out_path = out_dir.join("ENTDEL131819_mass_haul_line_delete.dwg");
    DwgWriter::write_to_file(&out_path, &doc).expect("the crate file writes");
    let back = DwgReader::from_file(&out_path).unwrap().read().unwrap();
    assert_eq!(
        census_lines(&back),
        after_census,
        "the crate file's census equals the application's after-file census"
    );
    for h in [SAMPLE_LINE_GROUP, MASS_HAUL_VIEW] {
        assert_eq!(
            record_of(&back, h).as_deref(),
            record_of(&doc, h).as_deref(),
            "the rebuilt repair of {h:X} carries through the save"
        );
    }
    assert!(
        naming(&back, TARGET).is_empty(),
        "the crate file names the deleted mass haul line back nowhere"
    );

    // The writer's named refusals: a record of another class (the
    // sample line group is not a mass haul line), the removed line
    // again, and a record that no longer re-encodes bit for bit.
    let not_a_line = remove_mass_haul_line(&mut doc, Handle::new(SAMPLE_LINE_GROUP));
    assert!(
        matches!(not_a_line, Err(DxfError::Parse(_))),
        "a record of another class is refused by name, got {not_a_line:?}"
    );
    let gone = remove_mass_haul_line(&mut doc, Handle::new(TARGET));
    assert!(
        matches!(gone, Err(DxfError::Parse(_))),
        "the removed mass haul line is refused by name, got {gone:?}"
    );
    let mut broken = DwgReader::from_file(cap.join(BEFORE)).unwrap().read().unwrap();
    match broken.get_entity_mut(Handle::new(TARGET)) {
        Some(EntityType::Extended(x)) => match &mut x.data {
            ExtendedEntityData::Civil(a) => {
                // The stored record truncated: the re-encode rebuilds the
                // record's tail (the handle stream), so the roundtrip is
                // no longer bit for bit and the qualification must refuse.
                let raw = a.raw_dwg_data.take().expect("the line's stored record");
                a.raw_dwg_data = Some(raw[..raw.len() / 2].to_vec());
            }
            _ => panic!("the mass haul line is not an arch record"),
        },
        _ => panic!("the mass haul line is missing"),
    }
    let unencodable = remove_mass_haul_line(&mut broken, Handle::new(TARGET));
    assert!(
        matches!(unencodable, Err(DxfError::Parse(_))),
        "a record that does not re-encode is refused by name, got {unencodable:?}"
    );
}
