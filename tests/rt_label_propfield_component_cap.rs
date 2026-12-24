//! The captured component add over a label style collector (lane crudcap,
//! RECORD_LABELCAP2.md; guard `probes/C-Temp-scratch/labelcap2/`, stage
//! pair `LB73_props_1.dwg` md5 `c1a7aff6a3a0e4bb9d1ae64797bfc90a` →
//! `LB73_props_2.dwg` md5 `56ae648983357d84bf0cd7e6f2fe4da8`, manifest
//! 8/8 OK): on the tutorial's alignment label drawing the application's
//! AddReferenceTextComponent over the collector style
//! `0x9D8` "Delta over Length & Radius" minted exactly one object,
//! `0x1011784` `AECC_LABEL_TEXT_PROPFIELDOBJECT_STYLE` (implementation
//! `AeccDbLabelStyleTextPropFieldObject`, owner `0x9D8`), appended it to
//! the collector's component list and to its hard-ownership, soft-pointer
//! and reference lists (typed handles `t3`, `t4`, `t5`), and touched no
//! entity (object census `AECC_LABEL_TEXT_PROPFIELDOBJECT_STYLE` 3 → 4).
//!
//! The reader accepts the kind since PR #1551 (`label_fields` reads the
//! kind's BASE + text-component fields and the kind's trailing block):
//! this proof pins the acceptance to the application's own record — the
//! component reads as a text component named "LB2 reftext" with contents
//! "Label Text", anchor point 29 and attachment 4 — and pins the
//! round-trip: the saved-and-reopened drawing reads the component with
//! the same facts.
//!
//! The writer side stays a documented boundary: adding a component
//! mutates the parent style's component set, and the crate's
//! `set_label_style` refuses component-set changes by design (an
//! all-or-nothing rule), while `add_label_style` copies records it does
//! not map verbatim. No per-kind add writer is attempted here.
//!
//! Skipped without `LB73_CAP_DIR`.
#![cfg(feature = "civil")]

use acadrust::classes::ToolsetObject;
use acadrust::io::dwg::security::md5;
use acadrust::io::dwg::{DwgReader, DwgWriter};
use acadrust::objects::ObjectType;
use acadrust::types::Handle;
use acadrust::CadDocument;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// The stages the proof consumes (the capture's own pair).
const STAGES: [&str; 2] = ["LB73_props_1.dwg", "LB73_props_2.dwg"];

/// The capture's handles: the collector style and the added component.
const COLLECTOR: u64 = 0x9D8;
const ADDED: u64 = 0x1011784;

fn cap_dir() -> Option<PathBuf> {
    std::env::var_os("LB73_CAP_DIR").map(PathBuf::from)
}

/// Verifies the consumed stages' md5s against the folder's
/// `MANIFEST.md5` before anything reads them.
fn check_manifest(dir: &Path) {
    let manifest_path = dir.join("MANIFEST.md5");
    let manifest = std::fs::read_to_string(&manifest_path)
        .unwrap_or_else(|e| panic!("{}: no MANIFEST.md5 to verify the stages against: {e}", manifest_path.display()));
    for name in STAGES {
        let mut recorded = None;
        for line in manifest.lines() {
            let mut it = line.split_whitespace();
            let (digest, file) = (it.next(), it.next());
            if file == Some(name) {
                recorded = Some(digest.expect("manifest entry without a digest").to_string());
                break;
            }
        }
        let recorded = recorded.unwrap_or_else(|| panic!("{}: the manifest holds no entry for {name}", manifest_path.display()));
        let bytes = std::fs::read(dir.join(name)).unwrap_or_else(|e| panic!("{name}: unreadable: {e}"));
        assert_eq!(
            hex(&md5(&bytes)),
            recorded,
            "{name}: the stage's md5 differs from the manifest's — the capture is the oracle"
        );
    }
}

fn hex(digest: &[u8]) -> String {
    digest.iter().map(|b| format!("{b:02x}")).collect()
}

fn open_stage(dir: &Path, name: &str) -> CadDocument {
    DwgReader::from_file(dir.join(name))
        .unwrap_or_else(|e| panic!("{name}: {e}"))
        .read()
        .unwrap_or_else(|e| panic!("{name}: parse: {e}"))
}

fn object<'a>(doc: &'a CadDocument, handle: u64) -> &'a ToolsetObject {
    match doc.objects.get(&Handle::new(handle)) {
        Some(ObjectType::Civil(a)) => a,
        _ => panic!("{handle:#X}: no arch object in the drawing"),
    }
}

/// The AECC object census of the whole drawing, by class.
fn census(doc: &CadDocument) -> BTreeMap<String, usize> {
    let mut c = BTreeMap::new();
    #[expect(clippy::iter_over_hash_type, reason = "the counts do not depend on order")]
    for (_h, o) in &doc.objects {
        if let ObjectType::Civil(a) = o {
            *c.entry(a.dxf_name.clone()).or_default() += 1;
        }
    }
    c
}

#[test]
fn the_reader_reads_the_added_reference_text_component() {
    let Some(dir) = cap_dir() else { return };
    check_manifest(&dir);
    let before = open_stage(&dir, "LB73_props_1.dwg");
    let after = open_stage(&dir, "LB73_props_2.dwg");

    // The capture's base facts: the collector style, its four text
    // components, none of the property-field kind yet.
    let collector = object(&before, COLLECTOR);
    assert_eq!(collector.dxf_name, "AECC_LABEL_COLLECTOR_STYLE");
    assert_eq!(collector.label_style_name().as_deref(), Some("Delta over Length & Radius"));
    let base_components = collector.label_style_components();
    assert_eq!(base_components, vec![0x9D9, 0x9DA, 0x9DB, 0x8359], "the collector's four text components");
    for c in &base_components {
        assert!(object(&before, *c).label_text_component().is_some(), "{c:#X}: the base component reads");
    }
    assert!(
        base_components.iter().all(|c| object(&before, *c).dxf_name == "AECC_LABEL_TEXT_STYLE"),
        "the base components are all plain text components"
    );

    // The application's pair: one object of the property-field kind
    // added, no entity change.
    let (cb, ca) = (census(&before), census(&after));
    let delta = |dxf: &str| *ca.get(dxf).unwrap_or(&0) as i64 - *cb.get(dxf).unwrap_or(&0) as i64;
    assert_eq!(delta("AECC_LABEL_TEXT_PROPFIELDOBJECT_STYLE"), 1, "the pair adds exactly one object of the kind");
    let moved: Vec<&String> = cb.keys().chain(ca.keys()).collect::<std::collections::BTreeSet<_>>().into_iter().filter(|d| delta(d) != 0).collect();
    assert_eq!(moved, vec!["AECC_LABEL_TEXT_PROPFIELDOBJECT_STYLE"], "no other class moves");

    // The added record, by handle, on the after stage.
    let added = object(&after, ADDED);
    assert_eq!(added.dxf_name, "AECC_LABEL_TEXT_PROPFIELDOBJECT_STYLE");
    assert_eq!(added.cpp_class_name, "AeccDbLabelStyleTextPropFieldObject");
    assert_eq!(added.owner.value(), COLLECTOR, "the component is owned by the collector");

    // The reader accepts the kind: the component reads, with the
    // application's fields.
    let text = added.label_text_component().unwrap_or_else(|| panic!("{ADDED:#X}: the kind must read as a text component"));
    assert_eq!(text.id, 2147488193, "the component's id");
    assert_eq!(text.name.as_deref(), Some("LB2 reftext"), "the component's name");
    assert_eq!(text.contents, "Label Text", "the component's contents");
    assert!(text.visible, "the component is visible");
    assert_eq!(text.anchor_point, 29, "the component's anchor point");
    assert_eq!(text.attachment, 4, "the component's attachment");
    assert_eq!(text.x_offset, 0.0);
    assert_eq!(text.y_offset, 0.0);
    assert!(!text.border.visible, "the border is invisible");

    // The collector now lists the component in its component list and in
    // its hard-ownership, soft-pointer and reference lists.
    let grown = object(&after, COLLECTOR);
    assert_eq!(grown.label_style_components(), vec![0x9D9, 0x9DA, 0x9DB, 0x8359, ADDED], "the collector's component list gains the component, last");
    let refs = grown.typed_handles();
    for kind in [3u8, 4, 5] {
        assert!(
            refs.contains(&(ADDED, kind)),
            "{ADDED:#X}: the collector's typed handles must carry the component as t{kind}"
        );
    }

    // The round trip: the saved-and-reopened drawing reads the component
    // with the same facts (the codec carries the application's record).
    let path = std::env::temp_dir().join(format!("lw1_p_{}.dwg", std::process::id()));
    DwgWriter::write_to_file(&path, &after).unwrap_or_else(|e| panic!("write failed: {e}"));
    let reopened = DwgReader::from_file(&path)
        .unwrap_or_else(|e| panic!("reopen: {e}"))
        .read()
        .unwrap_or_else(|e| panic!("reopen parse: {e}"));
    let round = object(&reopened, ADDED).label_text_component().unwrap_or_else(|| panic!("{ADDED:#X}: the reopened drawing must still read the component"));
    assert_eq!(round, text, "the round trip carries the component's facts");
    assert_eq!(object(&reopened, COLLECTOR).label_style_components(), grown.label_style_components(), "the reopened collector lists the same components");
}

#[test]
fn the_kind_is_absent_on_the_base_stage() {
    let Some(dir) = cap_dir() else { return };
    let before = open_stage(&dir, "LB73_props_1.dwg");
    assert!(
        !before.objects.contains_key(&Handle::new(ADDED)),
        "{ADDED:#X}: the base stage must not hold the component"
    );
}
