//! The captured delete (the entdel capture's guarded d22 pair,
//! `ENTDEL_d22_1.dwg` → `ENTDEL_d22_2.dwg`, the application's own
//! deletion of the lot line `SL-2`, handle `3555`): the application's
//! after-file holds no `AECC_PARCEL_SEGMENT 3555` and nothing else left
//! the file but the two parcels of the faces the segment's start
//! vertex sits on — `3556` (the outside face `320`) and `3558` (face
//! `322`); the site's own record `3553` (face 1, the parcel without a
//! site link) stays, and so does every other entity (parcels 12→10,
//! segments 12→11); the object census stays. No surviving entity names a
//! deleted handle back; the only record that names the segment back is
//! its container, the `AECC_FEATURE_STYLE` object `3554`. The rebuilt
//! drawing matches that shape at the parsed level — census equal, no
//! entity naming any deleted handle back. The application's after-file
//! carries three differences the writer does not make, each pinned by
//! an assertion that turns red when someone completes it:
//! 1. the application rewrites the container `3554` (2067 → 1844
//!    bytes: the segment's member slot and the two parcels' slots
//!    spliced out, their face ids dropped, the segment's edge id
//!    dropped, the neighbour edge's faces renumbered and `next_face`
//!    moved) — an AECC *object* repair the crate's object writer has
//!    no reference-edit re-encode yet, so the rebuilt drawing keeps
//!    the before bytes and the container still names the deleted
//!    segment back;
//! 2. the application's rewrite of the site's own record `3553` is one
//!    byte at 431 (the parsed record agrees) — an app-only body patch
//!    the writer does not make, so the rebuilt drawing keeps the
//!    before bytes;
//! 3. the network part catalog def node `DFB`'s bytes change in place
//!    (57 bytes) without naming anything — another app-only rewrite,
//!    so the rebuilt drawing keeps the before bytes.
//!
//! Plus the writer's named refusals: the site's own record (not a
//! parcel segment), the removed segment again, and a record that no
//! longer re-encodes bit for bit. The stages are verified against the
//! capture's `MANIFEST.md5` before anything is compared, so the test
//! fails over an empty folder. Skipped without `ENTDEL_CAP_DIR`.
#![cfg(feature = "civil")]

use acadrust::classes::aec::civil::create::remove_parcel_segment;
use acadrust::entities::{EntityType, ExtendedEntityData};
use acadrust::error::DxfError;
use acadrust::io::dwg::security::md5;
use acadrust::io::dwg::{DwgReader, DwgWriter};
use acadrust::objects::ObjectType;
use acadrust::types::Handle;
use acadrust::CadDocument;
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

/// The deleted segment, the site's own record, the container and the
/// catalog def node whose rewrites the crate does not make: the
/// capture's own handles.
const TARGET: u64 = 0x3555;
const SITE: u64 = 0x3553;
const CONTAINER: u64 = 0x3554;
const CATALOG_NODE: u64 = 0xDFB;
const BEFORE: &str = "ENTDEL_d22_1.dwg";
const AFTER: &str = "ENTDEL_d22_2.dwg";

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

/// The objects whose reference streams name `handle`.
fn object_names(doc: &CadDocument, handle: u64) -> BTreeSet<u64> {
    doc.objects
        .iter()
        .filter_map(|(h, o)| match o {
            ObjectType::Civil(a) if a.typed_handles().iter().any(|(r, _)| *r == handle) => Some(h.value()),
            _ => None,
        })
        .collect()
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

/// The parcel's site link (`AECC_PARCEL`'s own; the capture's face
/// parcels name the site, the site's own record carries none).
fn site_link(doc: &CadDocument, handle: u64) -> Option<u64> {
    match doc.get_entity(Handle::new(handle)) {
        Some(EntityType::Extended(x)) => match &x.data {
            ExtendedEntityData::Civil(a) => a.parcel_site(),
            _ => None,
        },
        _ => None,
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
    // stages: the census (the segment and its two face parcels gone),
    // the naming, the segment's references, the app-only rewrites.
    let mut after_census = census_lines(&before);
    after_census.remove(&format!("AECC_PARCEL_SEGMENT {TARGET:X}"));
    for handle in [0x3556, 0x3558] {
        after_census.remove(&format!("AECC_PARCEL {handle:X}"));
    }
    assert_eq!(census_lines(&after), after_census, "the application's after-file census is the before-file's minus the segment and its two face parcels");
    let counts = class_counts(&before);
    let after_counts = class_counts(&after);
    assert_eq!(counts.get("AECC_PARCEL_SEGMENT"), Some(&12), "the before-file's segment census");
    assert_eq!(after_counts.get("AECC_PARCEL_SEGMENT"), Some(&11), "the application's after-file segment census (the deleted segment gone)");
    assert_eq!(counts.get("AECC_PARCEL"), Some(&12), "the before-file's parcel census");
    assert_eq!(after_counts.get("AECC_PARCEL"), Some(&10), "the application's after-file parcel census (the two face parcels gone, the site's own record staying)");
    assert_eq!(object_census_lines(&before), object_census_lines(&after), "the application's object census stays");
    assert!(naming(&before, TARGET).is_empty(), "no entity names the segment back");
    assert!(naming(&after, TARGET).is_empty(), "the application's after-file names the segment back in no entity");
    assert_eq!(object_names(&before, TARGET), BTreeSet::from([CONTAINER]), "only the container names the segment back as an object");
    assert!(object_names(&after, TARGET).is_empty(), "the application's after-file's container names the segment back no more");
    assert_eq!(
        refs_of(&before, TARGET),
        vec![(0, 4), (CONTAINER, 5), (CONTAINER, 5), (0, 4), (0, 5)],
        "the capture's segment names its container twice (hard pointers) and nothing else"
    );
    for handle in [0x3556, 0x3558] {
        assert_eq!(site_link(&before, handle), Some(SITE), "the face parcel {handle:X} links to the site");
        assert!(naming(&after, handle).is_empty(), "the application's after-file names the deleted parcel {handle:X} back in no entity");
    }
    // The three app-only rewrites: the container, the site's own
    // record, the catalog def node.
    let site_was = record_of(&before, SITE).expect("the site's record reads");
    let site_app = record_of(&after, SITE).expect("the application's site record reads");
    assert_eq!(site_was.len(), site_app.len(), "the application's site record rewrite keeps the length");
    assert_eq!(differing_bytes(&site_was, &site_app), vec![431], "the application's site record rewrite is one byte at 431");
    assert!(naming(&before, TARGET).is_empty() || !naming(&before, TARGET).contains(&SITE), "the site's record names no deleted handle back");
    let container_was = object_record_of(&before, CONTAINER).expect("the container reads");
    let container_app = object_record_of(&after, CONTAINER).expect("the application's container reads");
    assert_eq!(container_was.len(), 2067, "the capture's container");
    assert_eq!(container_app.len(), 1844, "the application's container drops the segment's and the parcels' slots");
    assert_ne!(container_was, container_app, "the application's after-file rewrites the container's bytes");
    let catalog_was = object_record_of(&before, CATALOG_NODE).expect("the catalog def node reads");
    let catalog_app = object_record_of(&after, CATALOG_NODE).expect("the application's catalog def node reads");
    assert_eq!(catalog_was.len(), catalog_app.len(), "the application's catalog def node rewrite keeps the length");
    assert_ne!(catalog_was, catalog_app, "the application's after-file rewrites the catalog def node's bytes (it names no deleted handle, the change is app-only)");
    for e in after.entities() {
        let EntityType::Extended(x) = e else { continue };
        let ExtendedEntityData::Civil(_) = &x.data else { continue };
        let h = x.common.handle.value();
        if h == SITE {
            continue;
        }
        assert_eq!(
            record_of(&before, h).as_deref(),
            record_of(&after, h).as_deref(),
            "the application moves no entity record beyond the deletion and the site record's one-byte patch ({h:X})"
        );
    }

    // The application's own edit through the writer.
    let mut doc = DwgReader::from_file(cap.join(BEFORE)).unwrap().read().unwrap();
    remove_parcel_segment(&mut doc, Handle::new(TARGET)).expect("the writer removes the parcel segment");

    // THE SHAPE: the census equal to the application's, no entity
    // naming a deleted handle back, every surviving entity record the
    // application's own byte for byte except the named gaps, the
    // named-gap objects keeping the crate's shape.
    assert_eq!(census_lines(&doc), after_census, "the rebuilt census equals the application's after-file census");
    assert_eq!(object_census_lines(&doc), object_census_lines(&after), "the rebuilt object census equals the application's");
    for handle in [TARGET, 0x3556, 0x3558] {
        assert!(naming(&doc, handle).is_empty(), "no entity of the rebuilt drawing names the deleted {handle:X} back");
    }
    for e in after.entities() {
        let EntityType::Extended(x) = e else { continue };
        let ExtendedEntityData::Civil(_) = &x.data else { continue };
        let h = x.common.handle.value();
        if h == SITE {
            continue;
        }
        assert_eq!(
            record_of(&doc, h).as_deref(),
            record_of(&after, h).as_deref(),
            "the untouched record {h:X} carries"
        );
    }
    // Named gap 1, pinned: the container keeps the before bytes (and
    // so still names the deleted segment back, unlike the
    // application's).
    assert_eq!(
        object_record_of(&doc, CONTAINER).as_deref(),
        Some(container_was.as_slice()),
        "the rebuilt container keeps the before-file's bytes (the named gap: the app-only rewrite is an io/ change)"
    );
    assert!(object_names(&doc, TARGET).contains(&CONTAINER), "the rebuilt container still names the deleted segment back (the named gap)");
    // Named gap 2, pinned: the site's record keeps the before bytes.
    assert_eq!(
        record_of(&doc, SITE).as_deref(),
        Some(site_was.as_slice()),
        "the rebuilt site record keeps the before-file's bytes (the named gap: the app-only body patch is an io/ change)"
    );
    // Named gap 3, pinned: the catalog def node keeps the before bytes.
    assert_eq!(
        object_record_of(&doc, CATALOG_NODE).as_deref(),
        Some(catalog_was.as_slice()),
        "the rebuilt catalog def node keeps the before-file's bytes (the named gap: the app-only rewrite is an io/ change)"
    );

    // The crate file, written to the folder ENTDEL_CAP_OUT names (the
    // system temp folder without it), re-read: the same shape after the
    // save, the named gaps included.
    let out_dir = std::env::var_os("ENTDEL_CAP_OUT").map(PathBuf::from).unwrap_or_else(std::env::temp_dir);
    std::fs::create_dir_all(&out_dir).expect("the output folder is created");
    let out_path = out_dir.join("ENTDEL1222_parcel_segment_delete.dwg");
    DwgWriter::write_to_file(&out_path, &doc).expect("the crate file writes");
    let back = DwgReader::from_file(&out_path).unwrap().read().unwrap();
    assert_eq!(
        census_lines(&back),
        after_census,
        "the crate file's census equals the application's after-file census"
    );
    for handle in [TARGET, 0x3556, 0x3558] {
        assert!(
            naming(&back, handle).is_empty(),
            "the crate file names the deleted {handle:X} back in no entity"
        );
    }
    assert_eq!(
        object_record_of(&back, CONTAINER).as_deref(),
        Some(container_was.as_slice()),
        "the crate file's container keeps the before-file's bytes (the named gap)"
    );

    // The writer's named refusals: the site's own record (not a parcel
    // segment), the removed segment again, and a record that no longer
    // re-encodes bit for bit.
    let not_a_segment = remove_parcel_segment(&mut doc, Handle::new(SITE));
    assert!(
        matches!(not_a_segment, Err(DxfError::Parse(_))),
        "the site's own record is refused by name, got {not_a_segment:?}"
    );
    let gone = remove_parcel_segment(&mut doc, Handle::new(TARGET));
    assert!(
        matches!(gone, Err(DxfError::Parse(_))),
        "the removed parcel segment is refused by name, got {gone:?}"
    );
    let mut broken = DwgReader::from_file(cap.join(BEFORE)).unwrap().read().unwrap();
    match broken.get_entity_mut(Handle::new(TARGET)) {
        Some(EntityType::Extended(x)) => match &mut x.data {
            ExtendedEntityData::Civil(a) => {
                // The stored record truncated: the re-encode rebuilds the
                // record's tail (the handle stream), so the roundtrip is
                // no longer bit for bit and the qualification must refuse.
                let raw = a.raw_dwg_data.take().expect("the segment's stored record");
                a.raw_dwg_data = Some(raw[..raw.len() / 2].to_vec());
            }
            _ => panic!("the parcel segment is not an arch record"),
        },
        _ => panic!("the parcel segment is missing"),
    }
    let unencodable = remove_parcel_segment(&mut broken, Handle::new(TARGET));
    assert!(
        matches!(unencodable, Err(DxfError::Parse(_))),
        "a record that does not re-encode is refused by name, got {unencodable:?}"
    );
}
