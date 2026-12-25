//! The captured delete (the entdel capture's guarded d19 pair,
//! `ENTDEL_d19_1.dwg` → `ENTDEL_d19_2.dwg`, the application's own
//! deletion of the intersection `Intersection - (1)`, handle `C55B`):
//! the application's after-file holds zero `AECC_INTERSECTION` and zero
//! of the 68 `AECC_ASSOC_*` objects of the intersection's association
//! cascade (the model-space census is the before-file's minus exactly
//! the intersection's line; the object census, 4523 → 4455, loses the
//! eight association objects that name the intersection back — six
//! `AECC_ASSOC_DEPENDENCY`s, the
//! `AECC_ASSOC_PVILOCKING_MULTIALIGNINTER_ACTION_BODY`, the
//! `AECC_ASSOC_INTERSECTION_ACTION_BODY` — plus, transitively, the
//! objects they own and their owners: the six owning
//! `AECC_ASSOC_ACTION`s, four
//! `AECC_ASSOC_CURBRETURN_ALIGNMENT_ACTION_BODY`s, 24 further
//! dependencies and 28 dependency bodies; 6 + 4 + 28 + 28 + 1 + 1 =
//! 68, every one `AECC_ASSOC_*`, and the chain stops where it leaves
//! the arch objects — the actions' owner, the association container
//! `C55F` (no arch object), keeps its other twelve children and
//! stays). No entity of the after-file names any deleted handle back,
//! and the 22 records that did are written again: the four
//! curb-return alignments lose the intersection's reference entry and
//! a deleted dependency from their reactors, ten further alignments
//! and profiles lose deleted handles from their reactors, and eight
//! more are re-encoded whole (gap 1 below). The rebuilt drawing
//! matches that shape at the parsed level — census equal, the
//! repaired records' reference streams and reactors exactly the
//! application's own, no entity naming the deleted handles back. The
//! application's after-file carries four differences the writer does
//! not make, each pinned by an assertion that turns red when someone
//! completes it:
//! 1. eight alignment/profile records the application re-encoded once
//!    the intersection's locking left (four profiles grow by 62–743
//!    bytes — `C5EC`, `C5F7`, `C602`, `C60D` —, two change in place —
//!    `C5DA`, `C5E3` —, two grow by one byte — `C1C0`, `C1CF`), whose
//!    geometry the crate does not recompute;
//! 2. the root settings node `8C` drops the intersection's entry and
//!    the network part catalog def node `DFB`'s bytes change (it names
//!    no deleted handle — an app-only rewrite); both are AECC *object*
//!    repairs, and the crate's object writer has no reference-edit
//!    re-encode yet, so the rebuilt drawing keeps the before bytes
//!    (the node still names the intersection back);
//! 3. the 18 surviving `AECC_ASSOC_DEPENDENCY` objects whose streams
//!    named a deleted dependency have their chains spliced (each
//!    dropped entry rewritten to the nearest surviving dependency, or
//!    zero at the chain's end);
//! 4. six of the fourteen repairs are not byte for bit the
//!    application's rewrite: the four curb-return alignments'
//!    dropped reference entry is rewritten by the application to a
//!    null in place (the crate's re-encode drops the slot — its
//!    documented encoding choice), and the two profile records
//!    `C1C1`, `C1CE` the application rewrites with a reactor-diff
//!    entry one byte longer than the crate's (1626 vs 1625 bytes,
//!    first differing byte 394/486). The parsed records agree
//!    everywhere — reactors and live reference streams exactly the
//!    application's; the other eight repairs
//!    (`C55D`, `C56B`, `C575`, `C57F`, `C1BF`, `C1CD`, `C5C8`,
//!    `C5D1`) are the application's own bytes.
//!
//! Plus the writer's named refusals: a record of another class, the
//! removed intersection again, and a record that no longer re-encodes
//! bit for bit. The stages are verified against the capture's
//! `MANIFEST.md5` before anything is compared, so the test fails over
//! an empty folder. Skipped without `ENTDEL_CAP_DIR`.
#![cfg(feature = "civil")]

use acadrust::classes::aec::civil::create::remove_intersection;
use acadrust::entities::{EntityType, ExtendedEntityData};
use acadrust::error::DxfError;
use acadrust::io::dwg::security::md5;
use acadrust::io::dwg::{DwgReader, DwgWriter};
use acadrust::objects::ObjectType;
use acadrust::types::Handle;
use acadrust::CadDocument;
use std::collections::BTreeSet;
use std::path::PathBuf;

/// The deleted intersection, the association container that survives,
/// the repaired curb-return alignments, the two profile repairs the
/// application rewrites a byte longer, the eight reactor-only repairs
/// the crate reproduces bit for bit, the application's recomputed
/// records and the two object-side nodes: the capture's own handles.
const TARGET: u64 = 0xC55B;
const ACTION_OWNER: u64 = 0xC55F;
const CURB_RETURNS: [u64; 4] = [0xC589, 0xC595, 0xC5A1, 0xC5AD];
const PROFILE_PAIR: [u64; 2] = [0xC1C1, 0xC1CE];
const BYTE_IDENTICAL: [u64; 8] = [0xC55D, 0xC56B, 0xC575, 0xC57F, 0xC1BF, 0xC1CD, 0xC5C8, 0xC5D1];
const RECOMPUTED: [u64; 8] = [0xC1C0, 0xC1CF, 0xC5DA, 0xC5E3, 0xC5EC, 0xC5F7, 0xC602, 0xC60D];
const SETTINGS_NODE: u64 = 0x8C;
const CATALOG_NODE: u64 = 0xDFB;
const BEFORE: &str = "ENTDEL_d19_1.dwg";
const AFTER: &str = "ENTDEL_d19_2.dwg";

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

/// The whole-file AECC entity census lines ("CLASS HANDLE"), as the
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

/// The whole-file AECC object census lines ("CLASS HANDLE owner=...").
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

/// Whether the arch OBJECT at `handle` names `named` back (its
/// reference stream).
fn object_names(doc: &CadDocument, handle: u64, named: u64) -> bool {
    match doc.objects.get(&Handle::new(handle)) {
        Some(ObjectType::Civil(a)) => a.typed_handles().iter().any(|(h, _)| *h == named),
        _ => false,
    }
}

/// The entity's reactors at `handle`.
fn reactors_of(doc: &CadDocument, handle: u64) -> Vec<u64> {
    match doc.get_entity(Handle::new(handle)) {
        Some(EntityType::Extended(x)) => x.common.reactors.iter().map(|r| r.value()).collect(),
        _ => vec![],
    }
}

/// The entity's live reference stream at `handle`: the parsed
/// reference handles without the zero entries (the application
/// rewrites a dropped entry to zero in place) and without `gone`
/// (the deleted handles).
fn live_refs(doc: &CadDocument, handle: u64, gone: &BTreeSet<u64>) -> Vec<u64> {
    match doc.get_entity(Handle::new(handle)) {
        Some(EntityType::Extended(x)) => match &x.data {
            ExtendedEntityData::Civil(a) => a
                .typed_handles()
                .iter()
                .map(|(r, _)| *r)
                .filter(|r| *r != 0 && !gone.contains(r))
                .collect(),
            _ => vec![],
        },
        _ => vec![],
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
    // the entity census moves exactly the intersection's line, the
    // object census loses exactly the 68 association objects (the
    // per-class counts of the capture), the association container
    // stays, and no entity names any deleted handle back.
    let before_census = census_lines(&before);
    let after_census = census_lines(&after);
    let gone_line = format!("AECC_INTERSECTION {TARGET:X}");
    let expected: BTreeSet<String> =
        before_census.iter().filter(|l| l.as_str() != gone_line).cloned().collect();
    assert!(
        record_of(&before, TARGET).is_some() && record_of(&after, TARGET).is_none(),
        "the intersection {TARGET:X} is in the before-file and gone from the application's after-file"
    );
    assert_eq!(
        after_census, expected,
        "the application's entity census moves exactly the intersection's line"
    );
    let removed_objects: Vec<String> = object_census_lines(&before)
        .difference(&object_census_lines(&after))
        .cloned()
        .collect();
    assert_eq!(removed_objects.len(), 68, "the association cascade is the capture's 68 objects");
    assert!(
        removed_objects.iter().all(|l| l.starts_with("AECC_ASSOC_")),
        "every cascade member is an association object"
    );
    let count = |p: &str| removed_objects.iter().filter(|l| l.starts_with(p)).count();
    assert_eq!(count("AECC_ASSOC_ACTION "), 6, "the capture's six actions");
    assert_eq!(count("AECC_ASSOC_CURBRETURN_ALIGNMENT_ACTION_BODY "), 4, "the capture's four curb-return bodies");
    assert_eq!(count("AECC_ASSOC_DEPENDENCY_BODY "), 28, "the capture's 28 dependency bodies");
    assert_eq!(count("AECC_ASSOC_DEPENDENCY "), 28, "the capture's 28 dependencies");
    assert_eq!(count("AECC_ASSOC_INTERSECTION_ACTION_BODY "), 1, "the capture's intersection body");
    assert_eq!(count("AECC_ASSOC_PVILOCKING_MULTIALIGNINTER_ACTION_BODY "), 1, "the capture's PVI locking body");
    let deleted: Vec<u64> = removed_objects
        .iter()
        .filter_map(|l| u64::from_str_radix(l.split(' ').nth(1)?, 16).ok())
        .collect();
    let gone_set: BTreeSet<u64> = deleted.iter().copied().collect();
    assert!(
        after.objects.contains_key(&Handle::new(ACTION_OWNER)),
        "the association container {ACTION_OWNER:X} stays"
    );
    assert!(
        deleted.iter().chain(std::iter::once(&TARGET)).all(|h| naming(&after, *h).is_empty()),
        "no entity of the application's after-file names a deleted handle back"
    );
    assert!(
        !object_names(&after, SETTINGS_NODE, TARGET),
        "the application's after-file settings node names no deleted intersection back (the capture: the entry dropped)"
    );
    assert!(
        object_record_of(&before, CATALOG_NODE) != object_record_of(&after, CATALOG_NODE),
        "the application's after-file rewrites the catalog def node's bytes (the capture: it names no deleted handle, the change is app-only)"
    );
    // The application's own repairs: the 14 naming records written
    // again, the eight recomputed records re-encoded.
    for h in CURB_RETURNS
        .iter()
        .chain(PROFILE_PAIR.iter())
        .chain(BYTE_IDENTICAL.iter())
        .chain(RECOMPUTED.iter())
    {
        assert_ne!(
            record_of(&before, *h),
            record_of(&after, *h),
            "the application's after-file re-writes the record {:X}", h
        );
    }

    // The application's own edit through the writer.
    let mut doc = DwgReader::from_file(cap.join(BEFORE)).unwrap().read().unwrap();
    remove_intersection(&mut doc, Handle::new(TARGET)).expect("the writer removes the intersection");

    // THE SHAPE: the census equal to the application's, every entity
    // record the application's own at the parsed level (the fourteen
    // repairs' reactors and live reference streams exactly its, the
    // eight named-gap recomputations keeping the before bytes), every
    // object record the application's own except the named-gap nodes
    // and the 18 spliced dependencies (which keep the before bytes),
    // no entity naming a deleted handle back.
    assert_eq!(
        census_lines(&doc),
        after_census,
        "the rebuilt census equals the application's after-file census"
    );
    for e in after.entities() {
        let EntityType::Extended(x) = e else { continue };
        let ExtendedEntityData::Civil(_) = &x.data else { continue };
        let h = x.common.handle.value();
        let app = record_of(&after, h).expect("the application's record reads");
        let was = record_of(&before, h);
        let mine = record_of(&doc, h);
        if CURB_RETURNS.contains(&h) || PROFILE_PAIR.contains(&h) {
            // The DWG-level repair is the application's own: the
            // reactors are exactly its, the live reference stream is
            // exactly its, and the record moved off the before bytes.
            assert_ne!(
                mine.as_deref(),
                was.as_deref(),
                "the rebuilt repair of {h:X} is written again"
            );
            assert_eq!(
                reactors_of(&doc, h).as_slice(),
                reactors_of(&after, h).as_slice(),
                "the rebuilt reactors of {h:X} are the application's own"
            );
            assert_eq!(
                live_refs(&doc, h, &gone_set),
                live_refs(&after, h, &gone_set),
                "the rebuilt live reference stream of {h:X} is the application's own"
            );
            assert_ne!(
                mine.as_deref(),
                Some(app.as_slice()),
                "named gap 4: the rebuilt record {h:X} differs from the application's rewrite — it zeroes the curb return's dropped reference entry in place, and its profile reactor-diff rewrite is one byte longer, where the crate drops the slot and writes the shorter diff"
            );
        } else if BYTE_IDENTICAL.contains(&h) {
            // The reactor-only repair reproduces the application's
            // rewrite bit for bit (the dropped reactors' entries, their
            // count and the following diffs all come out of the
            // re-encode's common-data write).
            assert_ne!(
                mine.as_deref(),
                was.as_deref(),
                "the rebuilt repair of {h:X} is written again"
            );
            assert_eq!(
                mine.as_deref(),
                Some(app.as_slice()),
                "the rebuilt repair of {h:X} is the application's own bytes"
            );
        } else if RECOMPUTED.contains(&h) {
            assert_eq!(mine.as_deref(), was.as_deref(), "named gap 1: the rebuilt record {h:X} keeps the before-file's bytes, which the application re-encoded once the intersection's locking left");
        } else {
            assert_eq!(was.as_deref(), Some(app.as_slice()), "the application moves no entity record beyond the named repairs");
            assert_eq!(mine.as_deref(), Some(app.as_slice()), "the untouched record {h:X} carries");
        }
    }
    let mut app_changed_objects = 0usize;
    let mut object_handles: Vec<u64> = after.objects.keys().map(|h| h.value()).collect();
    object_handles.sort();
    for h in object_handles {
        let Some(ObjectType::Civil(a)) = after.objects.get(&Handle::new(h)) else { continue };
        let app = object_record_of(&after, h).expect("the application's object record reads");
        let was = object_record_of(&before, h);
        let mine = object_record_of(&doc, h);
        if was.as_deref() != Some(app.as_slice()) {
            app_changed_objects += 1;
            assert!(
                a.dxf_name == "AECC_ASSOC_DEPENDENCY" || h == SETTINGS_NODE || h == CATALOG_NODE,
                "the application's object-side changes are the two nodes and the spliced dependencies, not {:X} ({})",
                h, a.dxf_name
            );
            assert_eq!(mine.as_deref(), was.as_deref(), "named gap 2/3: the rebuilt object {h:X} keeps the before-file's bytes, which the application repaired (the settings node's dropped entry, the spliced dependency chains, or the catalog def node's app-only rewrite)");
        } else {
            assert_eq!(mine.as_deref(), Some(app.as_slice()), "the untouched object record {h:X} carries");
        }
    }
    assert_eq!(
        app_changed_objects, 20,
        "the application's object-side changes are exactly the two nodes and the 18 spliced dependencies"
    );
    assert!(
        deleted.iter().chain(std::iter::once(&TARGET)).all(|h| naming(&doc, *h).is_empty()),
        "no entity of the rebuilt drawing names a deleted handle back"
    );

    // THE NAMED GAP, pinned: the settings node is an AECC object; the
    // application's after-file dropped the intersection's entry from it
    // while the crate's object writer has no reference-edit re-encode
    // yet — the rebuilt file's node still names the deleted
    // intersection back, as the before-file carried it (and the
    // catalog def node keeps the before bytes, whose app-only rewrite
    // the crate does not make). When the io/ repair lands these
    // assertions turn red and the equality becomes total.
    assert!(
        object_names(&doc, SETTINGS_NODE, TARGET),
        "the rebuilt settings node still names the deleted intersection (the named gap: the object reference repair is an io/ change)"
    );
    assert!(
        object_record_of(&doc, CATALOG_NODE) == object_record_of(&before, CATALOG_NODE),
        "the rebuilt catalog def node keeps the before-file's bytes (the named gap: the app-only rewrite is an io/ change)"
    );

    // The crate file, written to the folder ENTDEL_CAP_OUT names (the
    // system temp folder without it), re-read: the same shape after the
    // save, the named gap included (the save carries the object's
    // record faithfully).
    let out_dir = std::env::var_os("ENTDEL_CAP_OUT").map(PathBuf::from).unwrap_or_else(std::env::temp_dir);
    std::fs::create_dir_all(&out_dir).expect("the output folder is created");
    let out_path = out_dir.join("ENTDEL131819_intersection_delete.dwg");
    DwgWriter::write_to_file(&out_path, &doc).expect("the crate file writes");
    let back = DwgReader::from_file(&out_path).unwrap().read().unwrap();
    assert_eq!(
        census_lines(&back),
        after_census,
        "the crate file's census equals the application's after-file census"
    );
    for h in CURB_RETURNS.iter().chain(PROFILE_PAIR.iter()).chain(BYTE_IDENTICAL.iter()) {
        assert_eq!(
            record_of(&back, *h).as_deref(),
            record_of(&doc, *h).as_deref(),
            "the rebuilt repair of {h:X} carries through the save"
        );
    }
    assert!(
        object_names(&back, SETTINGS_NODE, TARGET),
        "the crate file's settings node carries the named gap after the save too"
    );

    // The writer's named refusals: a record of another class (a
    // recomputed profile is not an intersection), the removed
    // intersection again, and a record that no longer re-encodes bit
    // for bit.
    let not_an_intersection = remove_intersection(&mut doc, Handle::new(RECOMPUTED[0]));
    assert!(
        matches!(not_an_intersection, Err(DxfError::Parse(_))),
        "a record of another class is refused by name, got {not_an_intersection:?}"
    );
    let gone = remove_intersection(&mut doc, Handle::new(TARGET));
    assert!(
        matches!(gone, Err(DxfError::Parse(_))),
        "the removed intersection is refused by name, got {gone:?}"
    );
    let mut broken = DwgReader::from_file(cap.join(BEFORE)).unwrap().read().unwrap();
    match broken.get_entity_mut(Handle::new(TARGET)) {
        Some(EntityType::Extended(x)) => match &mut x.data {
            ExtendedEntityData::Civil(a) => {
                // The stored record truncated: the re-encode rebuilds the
                // record's tail (the handle stream), so the roundtrip is
                // no longer bit for bit and the qualification must refuse.
                let raw = a.raw_dwg_data.take().expect("the intersection's stored record");
                a.raw_dwg_data = Some(raw[..raw.len() / 2].to_vec());
            }
            _ => panic!("the intersection is not an arch record"),
        },
        _ => panic!("the intersection is missing"),
    }
    let unencodable = remove_intersection(&mut broken, Handle::new(TARGET));
    assert!(
        matches!(unencodable, Err(DxfError::Parse(_))),
        "a record that does not re-encode is refused by name, got {unencodable:?}"
    );
}
