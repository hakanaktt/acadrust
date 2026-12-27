//! The captured delete (the entdel capture's guarded d3 pair,
//! `ENTDEL_d3_1.dwg` → `ENTDEL_d3_2.dwg`, the application's own
//! deletion of the profile view `First Street1`, handle `493D`): the
//! application's after-file holds ZERO `AECC_PROFILE_VIEW` and zero
//! `AECC_PROFILEDATABAND_LABELGROUP` records naming the deleted view —
//! the absence IS the comparison side — and its model-space census is
//! the before-file's minus exactly two lines, the view's own and the
//! band labeling `493E` that named it back (the capture's census
//! cascade: `AeccDbGraphProfile` 2→1 AND
//! `AeccDbProfileDataBandLabeling` 2→1; the sibling view `4949` and its
//! labeling `494A` carry byte for bit). The rebuilt drawing matches
//! that shape: census equal, survivors byte-identical, no entity
//! naming the deleted handles back, the parent alignment's hard
//! pointer to the view dropped from its record. TWO fields of the
//! application's after-file are named and skipped, each pinned by an
//! assertion that turns red when someone completes it:
//! 1. the alignment's main-stream field at payload byte 672
//!    (`90 19` → `A9`, record 947 → 943 bytes): the application's
//!    re-encode of its view bookkeeping. The crate's alignment reader
//!    does not map that field — `alignment_superelevation()` returns
//!    `None` for this record (the `superelevation_curves` reader's
//!    documented floor: `src/classes/civil/alignment.rs`, "below this
//!    floor ... stays unread") — so the typed rewrite refuses and a
//!    guessed bit splice is not made. The rebuilt alignment carries
//!    the reference-stream repair only (944 bytes: the view's handle
//!    entry and its pad dropped), which is what the naming scan reads.
//! 2. the root settings node `8C`, an AECC *object*: the application
//!    dropped its three hard-pointer references to the view (10304 →
//!    10283 bytes) and the crate's object writer has no reference-edit
//!    re-encode yet, so the rebuilt file's node still names the view
//!    as the before-file carried it. Completing either is a reader/
//!    `src/io/` change, outside this lane's file set.
//!
//! The stage files' md5s are verified against the capture's
//! `MANIFEST.md5` before anything is compared, so the test fails over
//! an empty folder. Skipped without `ENTDEL_CAP_DIR`.
#![cfg(feature = "civil")]
use acadrust::classes::aec::civil::create::remove_profile_view;
use acadrust::entities::{EntityType, ExtendedEntityData};
use acadrust::io::dwg::security::md5;
use acadrust::io::dwg::{DwgReader, DwgWriter};
use acadrust::objects::ObjectType;
use acadrust::types::Handle;
use acadrust::CadDocument;
use std::collections::BTreeSet;
use std::path::PathBuf;

/// The deleted view, the band labeling that goes with it, the
/// survivors and the repaired alignment: the capture's own handles.
const VIEW: u64 = 0x493D;
const LABELING: u64 = 0x493E;
const SURVIVING_VIEW: u64 = 0x4949;
const SURVIVING_LABELING: u64 = 0x494A;
const ALIGNMENT: u64 = 0x4926;
const SETTINGS_NODE: u64 = 0x8C;
const BEFORE: &str = "ENTDEL_d3_1.dwg";
const AFTER: &str = "ENTDEL_d3_2.dwg";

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

/// The whole-file AECC census lines ("CLASS HANDLE"), as the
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
    // view's line and the band labeling's line (the capture's census
    // cascade, nothing else), and no entity of it names the deleted
    // handles back.
    let before_census = census_lines(&before);
    let after_census = census_lines(&after);
    let gone_lines = BTreeSet::from([
        format!("AECC_PROFILE_VIEW {VIEW:X}"),
        format!("AECC_PROFILEDATABAND_LABELGROUP {LABELING:X}"),
    ]);
    let expected: BTreeSet<String> =
        before_census.iter().filter(|l| !gone_lines.contains(*l)).cloned().collect();
    assert!(
        record_of(&before, VIEW).is_some() && record_of(&after, VIEW).is_none(),
        "the view {VIEW:X} is in the before-file and gone from the application's after-file"
    );
    assert_eq!(
        after_census, expected,
        "the application's census moves are exactly the view's and its band labeling's lines"
    );
    assert!(
        naming(&after, VIEW).is_empty() && naming(&after, LABELING).is_empty(),
        "no entity of the application's after-file names the deleted view or labeling back"
    );
    // The application's own repair of the alignment and of the
    // settings node (the object side of the named gap).
    assert_ne!(
        record_of(&before, ALIGNMENT),
        record_of(&after, ALIGNMENT),
        "the application's after-file carries the repaired alignment (its naming reference dropped)"
    );
    assert!(
        !object_names(&after, SETTINGS_NODE, VIEW),
        "the application's after-file settings node names no deleted view back (the capture: three dropped entries)"
    );

    // The application's own edit through the writer.
    let mut doc = DwgReader::from_file(cap.join(BEFORE)).unwrap().read().unwrap();
    remove_profile_view(&mut doc, Handle::new(VIEW)).expect("the writer removes the profile view");

    // THE SHAPE: the census equal to the application's, the surviving
    // members byte-identical, the alignment's reference stream
    // repaired, no entity naming the deleted handles back.
    assert_eq!(
        census_lines(&doc),
        after_census,
        "the rebuilt census equals the application's after-file census"
    );
    assert_eq!(
        record_of(&doc, SURVIVING_VIEW),
        record_of(&after, SURVIVING_VIEW),
        "the surviving view's record carries byte for bit"
    );
    assert_eq!(
        record_of(&doc, SURVIVING_LABELING),
        record_of(&after, SURVIVING_LABELING),
        "the surviving band labeling's record carries byte for bit"
    );
    // The rebuilt alignment: the reference-stream repair is in (the
    // record changed and lost the view's handle entry), and the
    // application's main-stream re-encode (named gap 1 in this file's
    // head) is pinned — when a lane maps that field and the writer
    // takes it over, these two assertions turn red and the record
    // becomes the application's bit for bit.
    let mine = record_of(&doc, ALIGNMENT).expect("the alignment survives the delete");
    let app_alignment = record_of(&after, ALIGNMENT).expect("the application's alignment reads");
    assert_ne!(
        Some(&mine),
        record_of(&before, ALIGNMENT).as_ref(),
        "the rebuilt alignment's record was repaired (the view's reference entry dropped)"
    );
    assert_eq!(mine.len(), 944, "the rebuilt alignment drops exactly the view's handle entry and its pad");
    assert_ne!(
        mine, app_alignment,
        "named gap 1: the rebuilt alignment keeps the before-file's main-stream bytes (byte 672 `90 19`), which the application re-encoded (`A9`, 947→943)"
    );
    assert!(
        naming(&doc, VIEW).is_empty() && naming(&doc, LABELING).is_empty(),
        "no entity of the rebuilt drawing names the deleted view or labeling back"
    );

    // THE NAMED GAP, pinned: the settings node is an AECC object; the
    // application's after-file repaired it (three hard pointers to the
    // view dropped, the capture's 10304 → 10283 bytes) while the
    // crate's object writer has no reference-edit re-encode yet — the
    // rebuilt file's node still names the deleted view, as the
    // before-file carried it. When the io/ repair lands this
    // assertion turns red and the equality becomes total.
    assert!(
        object_names(&doc, SETTINGS_NODE, VIEW),
        "the rebuilt settings node still names the deleted view (the named gap: the object reference repair is an io/ change)"
    );

    // The crate file, written to the folder ENTDEL_CAP_OUT names (the
    // system temp folder without it), re-read: the same shape after
    // the save, the named gap included (the save carries the object's
    // record faithfully).
    let out_dir = std::env::var_os("ENTDEL_CAP_OUT").map(PathBuf::from).unwrap_or_else(std::env::temp_dir);
    std::fs::create_dir_all(&out_dir).expect("the output folder is created");
    let out_path = out_dir.join("ENTDEL35_profile_view_delete.dwg");
    DwgWriter::write_to_file(&out_path, &doc).expect("the crate file writes");
    let back = DwgReader::from_file(&out_path).unwrap().read().unwrap();
    assert_eq!(
        census_lines(&back),
        after_census,
        "the crate file's census equals the application's after-file census"
    );
    assert!(
        object_names(&back, SETTINGS_NODE, VIEW),
        "the crate file's settings node carries the named gap after the save too"
    );

    // The writer's named refusals: a record of another class (the
    // surviving band labeling is not a profile view), the removed view
    // again, and a record that no longer re-encodes bit for bit.
    let not_a_view = remove_profile_view(&mut doc, Handle::new(SURVIVING_LABELING));
    assert!(
        matches!(not_a_view, Err(acadrust::error::DxfError::Parse(_))),
        "a record of another class is refused by name, got {not_a_view:?}"
    );
    let gone = remove_profile_view(&mut doc, Handle::new(VIEW));
    assert!(
        matches!(gone, Err(acadrust::error::DxfError::Parse(_))),
        "the removed view is refused by name, got {gone:?}"
    );
    let mut broken = DwgReader::from_file(cap.join(BEFORE)).unwrap().read().unwrap();
    match broken.get_entity_mut(Handle::new(VIEW)) {
        Some(EntityType::Extended(x)) => match &mut x.data {
            ExtendedEntityData::Civil(a) => {
                // The stored record truncated: the re-encode rebuilds the
                // record's tail (the handle stream), so the roundtrip is
                // no longer bit for bit and the qualification must refuse.
                let raw = a.raw_dwg_data.take().expect("the view's stored record");
                a.raw_dwg_data = Some(raw[..raw.len() / 2].to_vec());
            }
            _ => panic!("the view is not an arch record"),
        },
        _ => panic!("the view is missing"),
    }
    let unencodable = remove_profile_view(&mut broken, Handle::new(VIEW));
    assert!(
        matches!(unencodable, Err(acadrust::error::DxfError::Parse(_))),
        "a record that does not re-encode is refused by name, got {unencodable:?}"
    );
}
