//! The captured delete (the entdel capture's guarded d13sectioncorridor
//! pair, `ENTDEL_d13sectioncorridor_1.dwg` →
//! `ENTDEL_d13sectioncorridor_2.dwg`, the application's own deletion of
//! the corridor section `SLG-1 - SL-1 - Corridor - (1)(2)`, handle
//! `12F3`): the application's after-file holds no
//! `AECC_SECTION_CORRIDOR 12F3` and no
//! `AECC_SECTION_GRADEBREAK_LABEL_GROUP 14BD` — the labeling named the
//! section back (and the section view `14BC`), nobody named the
//! labeling back, and nothing else left the file: the model-space
//! census is the before-file's minus exactly those two lines, and the
//! object census (4240 `AECC` objects) stays. Two records named the
//! section back and are written again without it: the sample line
//! `12EF` drops the section's slot from its reference stream (twelve
//! slots to eleven) and the section view `14BC` drops the section's
//! whole per-section entry — its slot and the two null soft slots that
//! follow it (twenty-seven slots to twenty-four). Nobody names the
//! section back afterwards, no object ever did, and the network part
//! catalog def node `102A`'s bytes change without naming anything (an
//! app-only rewrite). The rebuilt drawing matches that shape at the
//! parsed level — census equal, both repaired records' reference
//! streams exactly the application's own, no entity naming the deleted
//! handles back. The application's after-file carries the same three
//! differences the writer does not make as the plain section's, each
//! pinned by an assertion that turns red when someone completes it:
//! 1. the application's rewrite of the sample line also decrements the
//!    bit-packed value at byte 401 (`11` → `0d`) that its sections
//!    list's count keeps; the crate's re-encode shifts the body without
//!    it, so the rebuilt record differs from the application's in that
//!    one byte;
//! 2. the application rewrites the section view's graph payload (947
//!    bytes move from byte 388 on, its per-section entries re-laid;
//!    1557 → 1551 bytes where the crate's repair lands at 1552); the
//!    crate's re-encode repairs the reference stream and carries the
//!    payload as it was;
//! 3. the catalog def node `102A` keeps the before bytes (the app-only
//!    rewrite is an AECC *object* repair: the crate's object writer has
//!    no reference-edit re-encode yet).
//!
//! Plus the writer's named refusals: a record of another class (the
//! grade-break labeling is not a corridor section), the removed
//! corridor section again, and a record that no longer re-encodes bit
//! for bit. The stages are verified against the capture's
//! `MANIFEST.md5` before anything is compared, so the test fails over an
//! empty folder. Skipped without `ENTDEL_CAP_DIR`.

use acadrust::classes::civil::create::remove_section_corridor;
use acadrust::entities::{EntityType, ExtendedEntityData};
use acadrust::error::DxfError;
use acadrust::io::dwg::security::md5;
use acadrust::io::dwg::{DwgReader, DwgWriter};
use acadrust::objects::ObjectType;
use acadrust::types::Handle;
use acadrust::CadDocument;
use std::collections::BTreeSet;
use std::path::PathBuf;

/// The deleted corridor section, its grade-break labeling, the sample
/// line and the section view that name it back, and the catalog def
/// node whose rewrite the crate does not make: the capture's own
/// handles.
const TARGET: u64 = 0x12F3;
const LABELING: u64 = 0x14BD;
const SAMPLE_LINE: u64 = 0x12EF;
const SECTION_VIEW: u64 = 0x14BC;
const CATALOG_NODE: u64 = 0x102A;
const BEFORE: &str = "ENTDEL_d13sectioncorridor_1.dwg";
const AFTER: &str = "ENTDEL_d13sectioncorridor_2.dwg";

fn md5_hex(b: &[u8]) -> String {
    md5(b).iter().map(|x| format!("{x:02x}")).collect()
}

/// The arch entity's whole stored record at `handle`.
fn record_of(doc: &CadDocument, handle: u64) -> Option<Vec<u8>> {
    match doc.get_entity(Handle::new(handle)) {
        Some(EntityType::Extended(x)) => match &x.data {
            ExtendedEntityData::Arch(a) => a.raw_dwg_data.clone(),
            _ => None,
        },
        _ => None,
    }
}

/// The arch object's whole stored record at `handle`.
fn object_record_of(doc: &CadDocument, handle: u64) -> Option<Vec<u8>> {
    match doc.objects.get(&Handle::new(handle)) {
        Some(ObjectType::Arch(a)) => a.raw_dwg_data.clone(),
        _ => None,
    }
}

/// The model-space AECC entity census lines ("CLASS HANDLE").
fn census_lines(doc: &CadDocument) -> BTreeSet<String> {
    doc.model_space_entities()
        .filter_map(|e| match e {
            EntityType::Extended(x) => match &x.data {
                ExtendedEntityData::Arch(a) => Some(format!("{} {:X}", a.dxf_name, x.common.handle.value())),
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
            ObjectType::Arch(a) if a.dxf_name.starts_with("AECC") => {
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
                ExtendedEntityData::Arch(a)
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
        Some(ObjectType::Arch(a)) => a.typed_handles().iter().any(|(h, _)| *h == named),
        _ => false,
    }
}

/// The entity's reference stream at `handle` as handle/code pairs.
fn refs_of(doc: &CadDocument, handle: u64) -> Vec<(u64, u8)> {
    match doc.get_entity(Handle::new(handle)) {
        Some(EntityType::Extended(x)) => match &x.data {
            ExtendedEntityData::Arch(a) => a.typed_handles().iter().map(|(r, c)| (*r, *c)).collect(),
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
    // stages: the census, the naming, the labeling, the survivors, the
    // app-only object.
    let mut after_census = census_lines(&before);
    after_census.remove(&format!("AECC_SECTION_CORRIDOR {TARGET:X}"));
    after_census.remove(&format!("AECC_SECTION_GRADEBREAK_LABEL_GROUP {LABELING:X}"));
    assert_eq!(census_lines(&after), after_census, "the application's after-file census is the before-file's minus the corridor section's and its labeling's lines");
    assert_eq!(object_census_lines(&before), object_census_lines(&after), "the application's object census stays");
    assert_eq!(
        naming(&before, TARGET),
        BTreeSet::from([SAMPLE_LINE, SECTION_VIEW, LABELING]),
        "the sample line, the section view and the grade-break labeling name the corridor section back"
    );
    assert!(naming(&before, LABELING).is_empty(), "nobody names the grade-break labeling back");
    assert!(naming(&after, TARGET).is_empty(), "the application's after-file names the corridor section back nowhere");
    assert!(!object_names(&before, CATALOG_NODE, TARGET), "the catalog def node names no deleted corridor section");
    for e in after.entities() {
        let EntityType::Extended(x) = e else { continue };
        let ExtendedEntityData::Arch(_) = &x.data else { continue };
        let h = x.common.handle.value();
        if h == SAMPLE_LINE || h == SECTION_VIEW {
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
    assert_ne!(
        object_record_of(&before, CATALOG_NODE),
        object_record_of(&after, CATALOG_NODE),
        "the application's after-file rewrites the catalog def node's bytes (the capture: it names no deleted handle, the change is app-only)"
    );

    // The application's own edit through the writer.
    let mut doc = DwgReader::from_file(cap.join(BEFORE)).unwrap().read().unwrap();
    remove_section_corridor(&mut doc, Handle::new(TARGET)).expect("the writer removes the corridor section");

    // THE SHAPE: the census equal to the application's, both repairs'
    // reference streams exactly its own, every other entity record the
    // application's own byte for byte, no entity naming the deleted
    // handles back, the named-gap records keeping the crate's shape.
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
    // The sample line's repair: eleven slots, the section's gone, and
    // the one packed-count byte as the named gap 1.
    assert_eq!(
        refs_of(&doc, SAMPLE_LINE),
        refs_of(&after, SAMPLE_LINE),
        "the rebuilt sample line's reference stream is the application's own (the section's slot gone)"
    );
    assert_ne!(
        record_of(&doc, SAMPLE_LINE).as_deref(),
        record_of(&before, SAMPLE_LINE).as_deref(),
        "the rebuilt sample line is written again"
    );
    let mine = record_of(&doc, SAMPLE_LINE).expect("the rebuilt sample line reads");
    let app = record_of(&after, SAMPLE_LINE).expect("the application's sample line reads");
    let gap1 = differing_bytes(&mine, &app);
    assert_eq!(gap1, vec![401], "named gap 1: the rebuilt sample line differs from the application's rewrite in the one packed sections-count byte alone");
    assert_eq!(mine[401], 0x11, "named gap 1: the crate's re-encode leaves the shifted body's count byte");
    assert_eq!(app[401], 0x0d, "named gap 1: the application decrements the packed sections-count byte");
    // The section view's repair: twenty-four slots (the whole
    // per-section entry gone) and the graph payload as the named gap 2.
    assert_eq!(
        refs_of(&doc, SECTION_VIEW),
        refs_of(&after, SECTION_VIEW),
        "the rebuilt section view's reference stream is the application's own (the per-section entry gone)"
    );
    assert_ne!(
        record_of(&doc, SECTION_VIEW).as_deref(),
        record_of(&before, SECTION_VIEW).as_deref(),
        "the rebuilt section view is written again"
    );
    let mine = record_of(&doc, SECTION_VIEW).expect("the rebuilt section view reads");
    let app = record_of(&after, SECTION_VIEW).expect("the application's section view reads");
    assert_eq!(mine.len(), 1552, "named gap 2: the crate's repair lands one byte above the application's rewrite");
    assert_eq!(app.len(), 1551, "named gap 2: the application's rewrite of the section view");
    assert_eq!(
        differing_bytes(&mine, &app).first(),
        Some(&388),
        "named gap 2: the rebuilt section view's graph payload differs from the application's re-pack from byte 388 on"
    );
    assert_ne!(
        record_of(&doc, SECTION_VIEW).as_deref(),
        Some(app.as_slice()),
        "named gap 2: the rebuilt section view keeps the graph payload the application re-laid (an io/ change)"
    );
    // Every other entity record: the application's own bytes.
    for e in after.entities() {
        let EntityType::Extended(x) = e else { continue };
        let ExtendedEntityData::Arch(_) = &x.data else { continue };
        let h = x.common.handle.value();
        if h == SAMPLE_LINE || h == SECTION_VIEW {
            continue;
        }
        let was = record_of(&before, h);
        let app = record_of(&after, h);
        assert_eq!(was.as_deref(), app.as_deref(), "the application moves no entity record beyond the two named repairs");
        assert_eq!(record_of(&doc, h).as_deref(), app.as_deref(), "the untouched record {h:X} carries");
    }
    assert!(
        naming(&doc, TARGET).is_empty() && naming(&doc, LABELING).is_empty(),
        "no entity of the rebuilt drawing names a deleted handle back"
    );
    // Named gap 3, pinned: the catalog def node keeps the before bytes.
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
    let out_path = out_dir.join("ENTDEL131819_section_corridor_delete.dwg");
    DwgWriter::write_to_file(&out_path, &doc).expect("the crate file writes");
    let back = DwgReader::from_file(&out_path).unwrap().read().unwrap();
    assert_eq!(
        census_lines(&back),
        after_census,
        "the crate file's census equals the application's after-file census"
    );
    for h in [SAMPLE_LINE, SECTION_VIEW] {
        assert_eq!(
            record_of(&back, h).as_deref(),
            record_of(&doc, h).as_deref(),
            "the rebuilt repair of {h:X} carries through the save"
        );
    }
    assert!(
        naming(&back, TARGET).is_empty() && naming(&back, LABELING).is_empty(),
        "the crate file names a deleted handle back nowhere"
    );

    // The writer's named refusals: a record of another class (the
    // grade-break labeling is not a corridor section), the removed
    // corridor section again, and a record that no longer re-encodes
    // bit for bit.
    let not_a_corridor_section = remove_section_corridor(&mut doc, Handle::new(SAMPLE_LINE));
    assert!(
        matches!(not_a_corridor_section, Err(DxfError::Parse(_))),
        "a record of another class is refused by name, got {not_a_corridor_section:?}"
    );
    let gone = remove_section_corridor(&mut doc, Handle::new(TARGET));
    assert!(
        matches!(gone, Err(DxfError::Parse(_))),
        "the removed corridor section is refused by name, got {gone:?}"
    );
    let mut broken = DwgReader::from_file(cap.join(BEFORE)).unwrap().read().unwrap();
    match broken.get_entity_mut(Handle::new(TARGET)) {
        Some(EntityType::Extended(x)) => match &mut x.data {
            ExtendedEntityData::Arch(a) => {
                // The stored record truncated: the re-encode rebuilds the
                // record's tail (the handle stream), so the roundtrip is
                // no longer bit for bit and the qualification must refuse.
                let raw = a.raw_dwg_data.take().expect("the corridor section's stored record");
                a.raw_dwg_data = Some(raw[..raw.len() / 2].to_vec());
            }
            _ => panic!("the corridor section is not an arch record"),
        },
        _ => panic!("the corridor section is missing"),
    }
    let unencodable = remove_section_corridor(&mut broken, Handle::new(TARGET));
    assert!(
        matches!(unencodable, Err(DxfError::Parse(_))),
        "a record that does not re-encode is refused by name, got {unencodable:?}"
    );
}
