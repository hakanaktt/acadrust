//! The captured delete (the entdel capture's guarded d5 pair,
//! `ENTDEL_d5_1.dwg` → `ENTDEL_d5_2.dwg`, the application's own
//! deletion of the TIN surface `EG`, handle `BB7`): the application's
//! after-file holds ZERO `AECC_TIN_SURFACE` records naming the deleted
//! surface — the absence IS the comparison side — and its model-space
//! census is the before-file's minus exactly one line, the surface's
//! own (the capture's census: `AeccDbSurfaceTin` 2→1, NO other class
//! moves; the sibling surface `10C1` carries byte for bit). The
//! rebuilt drawing matches that shape: census equal, the survivor
//! byte-identical, no entity naming the deleted handle back. ONE pair
//! of fields of the application's after-file is named and skipped,
//! pinned by assertions that turn red when someone completes it: the
//! records that named the surface back are AECC *objects* — the
//! grading group `C85` drops its naming reference (118 → 115 bytes,
//! its handle stream 24 bits shorter) and the grading criteria `C8C`
//! keeps its first slot as a null (`BB7/04` → `0/04`, 136 → 134
//! bytes) — and the crate's object writer has no reference-edit
//! re-encode yet, so the rebuilt file's `C85` and `C8C` still name the
//! deleted surface, as the before-file carried them. Completing that
//! repair is an `src/io/` change, outside this lane's file set; when
//! it lands, these assertions turn red and the equality becomes
//! total. The stage files' md5s are verified against the capture's
//! `MANIFEST.md5` before anything is compared, so the test fails over
//! an empty folder. Skipped without `ENTDEL_CAP_DIR`.
#![cfg(feature = "civil")]
use acadrust::classes::aec::civil::create::remove_tin_surface;
use acadrust::entities::{EntityType, ExtendedEntityData};
use acadrust::io::dwg::security::md5;
use acadrust::io::dwg::{DwgReader, DwgWriter};
use acadrust::objects::ObjectType;
use acadrust::types::Handle;
use acadrust::CadDocument;
use std::collections::BTreeSet;
use std::path::PathBuf;

/// The deleted surface, its surviving sibling, and the two objects
/// that named it back: the capture's own handles.
const TARGET: u64 = 0xBB7;
const SURVIVING_SURFACE: u64 = 0x10C1;
const GRADING_GROUP: u64 = 0xC85;
const GRADING_CRITERIA: u64 = 0xC8C;
const BEFORE: &str = "ENTDEL_d5_1.dwg";
const AFTER: &str = "ENTDEL_d5_2.dwg";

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

/// The arch OBJECT's whole stored record at `handle`.
fn object_record_of(doc: &CadDocument, handle: u64) -> Option<Vec<u8>> {
    match doc.objects.get(&Handle::new(handle)) {
        Some(ObjectType::Civil(a)) => a.raw_dwg_data.clone(),
        _ => None,
    }
}

/// The model-space AECC census lines ("CLASS HANDLE"), as the
/// application's census files carry them.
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

/// The entities whose reference streams name `handle`.
fn naming(doc: &CadDocument, handle: u64) -> BTreeSet<u64> {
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

/// Whether the arch OBJECT at `handle` names `named` back (its
/// reference stream).
fn object_names(doc: &CadDocument, handle: u64, named: u64) -> bool {
    match doc.objects.get(&Handle::new(handle)) {
        Some(ObjectType::Civil(a)) => a.typed_handles().iter().any(|(h, _)| *h == named),
        _ => false,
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

    // THE COMPARISON SIDE, asserted on the application's own stage:
    // the after-file's census is the before-file's minus exactly the
    // surface's line (the capture's census cascade, nothing else), no
    // entity of it names the deleted handle back, and its two naming
    // objects are repaired (the capture's forms: the group's
    // reference dropped, the criteria's first slot nulled).
    let before_census = census_lines(&before);
    let after_census = census_lines(&after);
    let gone_lines = BTreeSet::from([format!("AECC_TIN_SURFACE {TARGET:X}")]);
    let expected: BTreeSet<String> =
        before_census.iter().filter(|l| !gone_lines.contains(*l)).cloned().collect();
    assert!(
        record_of(&before, TARGET).is_some() && record_of(&after, TARGET).is_none(),
        "the surface {TARGET:X} is in the before-file and gone from the application's after-file"
    );
    assert_eq!(
        after_census, expected,
        "the application's census moves are exactly the surface's line"
    );
    assert!(
        naming(&after, TARGET).is_empty(),
        "no entity of the application's after-file names the deleted surface back"
    );
    assert_eq!(
        record_of(&before, SURVIVING_SURFACE),
        record_of(&after, SURVIVING_SURFACE),
        "the surviving surface's record carries byte for bit across the application's own pair"
    );
    assert!(
        !object_names(&after, GRADING_GROUP, TARGET),
        "the application's after-file grading group names no deleted surface back (the capture: its reference dropped)"
    );
    assert!(
        !object_names(&after, GRADING_CRITERIA, TARGET),
        "the application's after-file grading criteria names no deleted surface back (the capture: its slot nulled)"
    );

    // The application's own edit through the writer.
    let mut doc = DwgReader::from_file(cap.join(BEFORE)).unwrap().read().unwrap();
    remove_tin_surface(&mut doc, Handle::new(TARGET)).expect("the writer removes the TIN surface");

    // THE SHAPE: the census equal to the application's, the survivor
    // byte-identical, no entity naming the deleted handle back.
    assert_eq!(
        census_lines(&doc),
        after_census,
        "the rebuilt census equals the application's after-file census"
    );
    assert_eq!(
        record_of(&doc, SURVIVING_SURFACE),
        record_of(&after, SURVIVING_SURFACE),
        "the surviving surface's record carries byte for bit"
    );
    assert!(
        naming(&doc, TARGET).is_empty(),
        "no entity of the rebuilt drawing names the deleted surface back"
    );

    // THE NAMED GAP, pinned: the naming records are AECC objects; the
    // application's after-file repaired both (the group 118 → 115
    // bytes, the criteria 136 → 134 with its first slot nulled) while
    // the crate's object writer has no reference-edit re-encode yet —
    // the rebuilt file's records still name the deleted surface, as
    // the before-file carried them. When the io/ repair lands these
    // assertions turn red and the equality becomes total.
    assert!(
        object_names(&doc, GRADING_GROUP, TARGET) && object_names(&doc, GRADING_CRITERIA, TARGET),
        "the rebuilt objects still name the deleted surface (the named gap: the object reference repair is an io/ change)"
    );
    assert_eq!(
        object_record_of(&doc, GRADING_GROUP),
        object_record_of(&before, GRADING_GROUP),
        "the rebuilt grading group carries the before-file's record (the named gap)"
    );
    assert_eq!(
        object_record_of(&doc, GRADING_CRITERIA),
        object_record_of(&before, GRADING_CRITERIA),
        "the rebuilt grading criteria carries the before-file's record (the named gap)"
    );

    // The crate file, written to the folder ENTDEL_CAP_OUT names (the
    // system temp folder without it), re-read: the same shape after
    // the save, the named gap included (the save carries the objects'
    // records faithfully).
    let out_dir = std::env::var_os("ENTDEL_CAP_OUT").map(PathBuf::from).unwrap_or_else(std::env::temp_dir);
    std::fs::create_dir_all(&out_dir).expect("the output folder is created");
    let out_path = out_dir.join("ENTDEL35_tin_surface_delete.dwg");
    DwgWriter::write_to_file(&out_path, &doc).expect("the crate file writes");
    let back = DwgReader::from_file(&out_path).unwrap().read().unwrap();
    assert_eq!(
        census_lines(&back),
        after_census,
        "the crate file's census equals the application's after-file census"
    );
    assert!(
        object_names(&back, GRADING_GROUP, TARGET) && object_names(&back, GRADING_CRITERIA, TARGET),
        "the crate file's objects carry the named gap after the save too"
    );

    // The writer's named refusals: a record of another class (the
    // first non-surface civil entity model space holds), the removed
    // surface again, and a record that no longer re-encodes bit for
    // bit.
    let other = doc
        .model_space_entities()
        .find_map(|e| match e {
            EntityType::Extended(x) => match &x.data {
                ExtendedEntityData::Civil(a) if a.dxf_name != "AECC_TIN_SURFACE" => Some(x.common.handle),
                _ => None,
            },
            _ => None,
        })
        .expect("model space holds a civil entity of another class");
    let not_a_surface = remove_tin_surface(&mut doc, other);
    assert!(
        matches!(not_a_surface, Err(acadrust::error::DxfError::Parse(_))),
        "a record of another class is refused by name, got {not_a_surface:?}"
    );
    let gone = remove_tin_surface(&mut doc, Handle::new(TARGET));
    assert!(
        matches!(gone, Err(acadrust::error::DxfError::Parse(_))),
        "the removed surface is refused by name, got {gone:?}"
    );
    let mut broken = DwgReader::from_file(cap.join(BEFORE)).unwrap().read().unwrap();
    match broken.get_entity_mut(Handle::new(TARGET)) {
        Some(EntityType::Extended(x)) => match &mut x.data {
            ExtendedEntityData::Civil(a) => {
                // The stored record truncated: the re-encode rebuilds the
                // record's tail (the handle stream), so the roundtrip is
                // no longer bit for bit and the qualification must refuse.
                let raw = a.raw_dwg_data.take().expect("the surface's stored record");
                a.raw_dwg_data = Some(raw[..raw.len() / 2].to_vec());
            }
            _ => panic!("the surface is not an arch record"),
        },
        _ => panic!("the surface is missing"),
    }
    let unencodable = remove_tin_surface(&mut broken, Handle::new(TARGET));
    assert!(
        matches!(unencodable, Err(acadrust::error::DxfError::Parse(_))),
        "a record that does not re-encode is refused by name, got {unencodable:?}"
    );
}
