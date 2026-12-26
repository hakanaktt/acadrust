//! The captured delete (the entdel capture's guarded d12sampleline
//! pair, `ENTDEL_d12sampleline_1.dwg` → `ENTDEL_d12sampleline_2.dwg`,
//! the application's own deletion of the sample line `SL-01`, handle
//! `12EF`): the application's after-file holds no `AECC_SAMPLE_LINE
//! 12EF` and nothing else left the file but the naming closure — the
//! three sections (`12F1`, `12F4`, `12F5`), the corridor section
//! `12F3` and the section view `14BC` that name the line back, and the
//! two labelings `1B71` and `14BD` that name the view and the corridor
//! section (sections 273→270, the view 53→52, corridor sections 91→90,
//! each labeling 53→52); the object census stays. Two records named a
//! deleted handle back and are written again without it: the sample
//! line group `12EC` drops the line's slot from its reference stream
//! (twelve slots to eleven) and the line's labeling `12EE` drops the
//! line's whole entry — its slot and the group slot after it (186 slots
//! to 184). Nobody names a deleted handle back afterwards. The rebuilt
//! drawing matches that shape at the parsed level — census equal, both
//! repaired records' reference streams exactly the application's own,
//! no entity naming any deleted handle back. The application's
//! after-file carries three differences the writer does not make, each
//! pinned by an assertion that turns red when someone completes it:
//! 1. the application's rewrite of the group splices the packed handle
//!    region in place (its counts patched, 1247 bytes staying 1247);
//!    the crate's re-encode re-packs the region, so the rebuilt record
//!    differs from the application's in 63 bytes from byte 24 through
//!    byte 401 (the parsed records agree);
//! 2. the application's rewrite of the labeling also rewrites its body
//!    payload with the line's entry (2660 → 2636 bytes where the
//!    crate's repair lands at 2654; the parsed records agree);
//! 3. the root settings node `B8` drops the line's entry (12408 →
//!    12365 bytes) — an AECC *object* repair the crate's object writer
//!    has no reference-edit re-encode yet, so the rebuilt drawing keeps
//!    the before bytes;
//! 4. the network part catalog def node `102A`'s bytes change in place
//!    (19 bytes) without naming anything — another app-only rewrite
//!    the crate does not make, so the rebuilt drawing keeps the before
//!    bytes.
//!
//! Plus the writer's named refusals: a record of another class (the
//! sample line group is not a sample line), the removed line again, and
//! a record that no longer re-encodes bit for bit. The stages are
//! verified against the capture's `MANIFEST.md5` before anything is
//! compared, so the test fails over an empty folder. Skipped without
//! `ENTDEL_CAP_DIR`.
#![cfg(feature = "civil")]

use acadrust::classes::aec::civil::create::remove_sample_line;
use acadrust::entities::{EntityType, ExtendedEntityData};
use acadrust::error::DxfError;
use acadrust::io::dwg::security::md5;
use acadrust::io::dwg::{DwgReader, DwgWriter};
use acadrust::objects::ObjectType;
use acadrust::types::Handle;
use acadrust::CadDocument;
use std::collections::BTreeSet;
use std::path::PathBuf;

/// The deleted line, the group and the labeling that survive it with
/// repairs, and the root settings node whose rewrite the crate does not
/// make: the capture's own handles.
const TARGET: u64 = 0x12EF;
const GROUP: u64 = 0x12EC;
const LABELING: u64 = 0x12EE;
const ROOT_NODE: u64 = 0xB8;
const CATALOG_NODE: u64 = 0x102A;
const BEFORE: &str = "ENTDEL_d12sampleline_1.dwg";
const AFTER: &str = "ENTDEL_d12sampleline_2.dwg";

/// The naming closure the application takes with the line: the three
/// sections, the corridor section, the section view and the two
/// labelings.
const CASCADE: [(&str, u64); 7] = [
    ("AECC_SECTION", 0x12F1),
    ("AECC_SECTION", 0x12F4),
    ("AECC_SECTION", 0x12F5),
    ("AECC_SECTION_CORRIDOR", 0x12F3),
    ("AECC_GRAPH_SECTION_VIEW", 0x14BC),
    ("AECC_SECTIONDATABAND_LABELGROUP", 0x1B71),
    ("AECC_SECTION_GRADEBREAK_LABEL_GROUP", 0x14BD),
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
    // stages: the census (the line and its closure gone), the naming,
    // the two repairs, the app-only object.
    let mut after_census = census_lines(&before);
    after_census.remove(&format!("AECC_SAMPLE_LINE {TARGET:X}"));
    for (class, handle) in CASCADE {
        after_census.remove(&format!("{class} {handle:X}"));
    }
    assert_eq!(census_lines(&after), after_census, "the application's after-file census is the before-file's minus the line's closure");
    assert_eq!(object_census_lines(&before), object_census_lines(&after), "the application's object census stays");
    let mut namers = BTreeSet::from([GROUP, LABELING]);
    namers.extend([0x12F1, 0x12F3, 0x12F4, 0x12F5, 0x14BC]);
    assert_eq!(naming(&before, TARGET), namers, "exactly the group, the labeling, the three sections, the corridor section and the view name the line back");
    assert!(naming(&after, TARGET).is_empty(), "the application's after-file names the line back nowhere");
    for handle in [GROUP, LABELING] {
        assert_ne!(
            record_of(&before, handle).as_deref(),
            record_of(&after, handle).as_deref(),
            "the application's after-file re-writes the record {handle:X}"
        );
    }
    for e in after.entities() {
        let EntityType::Extended(x) = e else { continue };
        let ExtendedEntityData::Civil(_) = &x.data else { continue };
        let h = x.common.handle.value();
        if h == GROUP || h == LABELING {
            continue;
        }
        assert_eq!(
            record_of(&before, h).as_deref(),
            record_of(&after, h).as_deref(),
            "the application moves no entity record beyond the two named repairs ({h:X})"
        );
    }
    assert_ne!(
        object_record_of(&before, ROOT_NODE),
        object_record_of(&after, ROOT_NODE),
        "the application's after-file rewrites the root settings node's bytes (the capture: the change is app-only)"
    );
    assert!(
        object_names(&before, TARGET).contains(&ROOT_NODE),
        "the root settings node names the deleted line back as an object"
    );
    let catalog_was = object_record_of(&before, CATALOG_NODE).expect("the catalog def node reads");
    let catalog_app = object_record_of(&after, CATALOG_NODE).expect("the application's catalog def node reads");
    assert_eq!(catalog_was.len(), catalog_app.len(), "the application's catalog def node rewrite keeps the length");
    assert_ne!(catalog_was, catalog_app, "the application's after-file rewrites the catalog def node's bytes (it names no deleted handle, the change is app-only)");
    assert!(
        !object_names(&before, TARGET).contains(&CATALOG_NODE),
        "the catalog def node names no deleted handle back"
    );

    // The application's own edit through the writer.
    let mut doc = DwgReader::from_file(cap.join(BEFORE)).unwrap().read().unwrap();
    remove_sample_line(&mut doc, Handle::new(TARGET)).expect("the writer removes the sample line");

    // THE SHAPE: the census equal to the application's, both repairs'
    // reference streams exactly its own, every other entity record the
    // application's own byte for byte, no entity naming a deleted
    // handle back, the named-gap records keeping the crate's shape.
    assert_eq!(census_lines(&doc), after_census, "the rebuilt census equals the application's after-file census");
    assert_eq!(object_census_lines(&doc), object_census_lines(&after), "the rebuilt object census equals the application's");
    // The group's repair: eleven slots, the line's slot gone, and the
    // packed region's re-pack as the named gap 1.
    assert_eq!(
        refs_of(&doc, GROUP),
        refs_of(&after, GROUP),
        "the rebuilt group's reference stream is the application's own (the line's slot gone)"
    );
    assert_ne!(
        record_of(&doc, GROUP).as_deref(),
        record_of(&before, GROUP).as_deref(),
        "the rebuilt group is written again"
    );
    let mine = record_of(&doc, GROUP).expect("the rebuilt group reads");
    let app = record_of(&after, GROUP).expect("the application's group reads");
    assert_eq!(mine.len(), 1247, "named gap 1: the crate's splice keeps the application's length");
    assert_eq!(app.len(), 1247, "named gap 1: the application's splice keeps the record's length");
    let gap1 = differing_bytes(&mine, &app);
    assert_eq!(gap1.len(), 63, "named gap 1: the rebuilt group differs from the application's in-place splice in 63 bytes");
    assert_eq!(gap1.first(), Some(&24), "named gap 1: the re-pack starts at the packed handle region's counts");
    assert_eq!(gap1.last(), Some(&401), "named gap 1: the re-pack ends inside the packed handle region");
    // The labeling's repair: 184 slots, the line's whole entry gone,
    // and the body payload as the named gap 2.
    assert_eq!(
        refs_of(&doc, LABELING),
        refs_of(&after, LABELING),
        "the rebuilt labeling's reference stream is the application's own (the line's entry gone)"
    );
    assert_ne!(
        record_of(&doc, LABELING).as_deref(),
        record_of(&before, LABELING).as_deref(),
        "the rebuilt labeling is written again"
    );
    let mine = record_of(&doc, LABELING).expect("the rebuilt labeling reads");
    let app = record_of(&after, LABELING).expect("the application's labeling reads");
    assert_eq!(mine.len(), 2654, "named gap 2: the crate's re-encode carries the body payload");
    assert_eq!(app.len(), 2636, "named gap 2: the application's rewrite removes the entry's body bytes too");
    assert_eq!(differing_bytes(&mine, &app).first(), Some(&24), "named gap 2: the rebuilt labeling differs from the application's rewrite from the packed region on");
    // Every other entity record: the application's own bytes.
    for e in after.entities() {
        let EntityType::Extended(x) = e else { continue };
        let ExtendedEntityData::Civil(_) = &x.data else { continue };
        let h = x.common.handle.value();
        if h == GROUP || h == LABELING {
            continue;
        }
        let was = record_of(&before, h);
        let app = record_of(&after, h);
        assert_eq!(was.as_deref(), app.as_deref(), "the application moves no entity record beyond the two named repairs");
        assert_eq!(record_of(&doc, h).as_deref(), app.as_deref(), "the untouched record {h:X} carries");
    }
    assert!(
        naming(&doc, TARGET).is_empty(),
        "no entity of the rebuilt drawing names the deleted line back"
    );
    for (_, handle) in CASCADE {
        assert!(
            naming(&doc, handle).is_empty(),
            "no entity of the rebuilt drawing names the deleted closure member {handle:X} back"
        );
    }
    // Named gap 3, pinned: the root settings node keeps the before bytes.
    assert_eq!(
        object_record_of(&doc, ROOT_NODE),
        object_record_of(&before, ROOT_NODE),
        "the rebuilt root settings node keeps the before-file's bytes (the named gap: the app-only rewrite is an io/ change)"
    );
    // Named gap 4, pinned: the catalog def node keeps the before bytes.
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
    let out_path = out_dir.join("ENTDEL1222_sample_line_delete.dwg");
    DwgWriter::write_to_file(&out_path, &doc).expect("the crate file writes");
    let back = DwgReader::from_file(&out_path).unwrap().read().unwrap();
    assert_eq!(
        census_lines(&back),
        after_census,
        "the crate file's census equals the application's after-file census"
    );
    for h in [GROUP, LABELING] {
        assert_eq!(
            record_of(&back, h).as_deref(),
            record_of(&doc, h).as_deref(),
            "the rebuilt repair of {h:X} carries through the save"
        );
    }
    assert!(
        naming(&back, TARGET).is_empty(),
        "the crate file names the deleted line back in no entity"
    );

    // The writer's named refusals: a record of another class (the group
    // is not a sample line), the removed line again, and a record that
    // no longer re-encodes bit for bit.
    let not_a_line = remove_sample_line(&mut doc, Handle::new(GROUP));
    assert!(
        matches!(not_a_line, Err(DxfError::Parse(_))),
        "a record of another class is refused by name, got {not_a_line:?}"
    );
    let gone = remove_sample_line(&mut doc, Handle::new(TARGET));
    assert!(
        matches!(gone, Err(DxfError::Parse(_))),
        "the removed sample line is refused by name, got {gone:?}"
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
            _ => panic!("the sample line is not an arch record"),
        },
        _ => panic!("the sample line is missing"),
    }
    let unencodable = remove_sample_line(&mut broken, Handle::new(TARGET));
    assert!(
        matches!(unencodable, Err(DxfError::Parse(_))),
        "a record that does not re-encode is refused by name, got {unencodable:?}"
    );
}
