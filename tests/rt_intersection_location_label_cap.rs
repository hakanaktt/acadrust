//! The captured standalone create of an intersection's location label
//! (lane crudcap, RECORD_LABELCAP2.md; guard
//! `probes/C-Temp-scratch/labelcap2/`, stage pair `LB75_create_1.dwg`
//! md5 `615485dc746360fdc3d3f12a590ff513` → `LB75_create_2.dwg` md5
//! `a0863453b786701e752c26d65d388531`, manifest 8/8 OK): on a copy of
//! the tutorial's `Align-5.dwg` (intersection `0xC55B`, no location
//! labels) the application's `IntersectionLocationLabel.Create(ObjectId)`
//! minted exactly `0xCF6A` `AECC_INTERSECTION_LOCATION_LABEL` — layer 0,
//! style `0x4593` "Basic", references soft 0, soft 0, the intersection
//! (soft), the style and the intersection (hard), texts
//! "AeccImpIntersectionLocationLabel" and three empty ones — and no
//! other record of the drawing changed (no other entity or object
//! delta, census 0 → 1).
//!
//! The crate's `add_intersection_location_label` reuses the intersection
//! create's own location-label writer, so this proof checks the crate's
//! created record against the application's on the fields the writer
//! forms: class, implementation class, layer, owner, references and
//! texts, and the pair's whole delta shape (exactly one added entity,
//! every other class count equal). Named, pinned red until completed:
//! the application's record body (535 bytes) carries the enabler
//! protocol block (the UTF-16 `AeccDbIntersectionLocationLabel
//! (AeccRoadway130)` string) and a placement frame the crate's constant
//! template form does not write — the station-equation create's named
//! gap (LABEL_CRUD row 3), unchanged here.
//!
//! Skipped without `LB75_CAP_DIR`.
#![cfg(feature = "civil")]

use acadrust::classes::aec::civil::create::add_intersection_location_label;
use acadrust::entities::{EntityType, ExtendedEntityData};
use acadrust::io::dwg::security::md5;
use acadrust::io::dwg::{DwgReader, DwgWriter};
use acadrust::objects::ObjectType;
use acadrust::types::Handle;
use acadrust::CadDocument;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// The stages the proof consumes (the capture's own pair).
const STAGES: [&str; 2] = ["LB75_create_1.dwg", "LB75_create_2.dwg"];

/// The capture's handles: the intersection, the application's created
/// label and its style.
const INTERSECTION: u64 = 0xC55B;
const APP_LABEL: u64 = 0xCF6A;
const APP_STYLE: u64 = 0x4593;

fn cap_dir() -> Option<PathBuf> {
    std::env::var_os("LB75_CAP_DIR").map(PathBuf::from)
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

/// Saves the document as a real DWG and re-opens it; the comparisons run
/// on the saved bytes (the proof is the round trip through the file).
fn save_and_reopen(doc: &CadDocument, tag: &str) -> CadDocument {
    let path = std::env::temp_dir().join(format!("lw1_c_{tag}_{}.dwg", std::process::id()));
    DwgWriter::write_to_file(&path, doc).unwrap_or_else(|e| panic!("{tag}: write failed: {e}"));
    DwgReader::from_file(&path)
        .unwrap_or_else(|e| panic!("{tag}: reopen: {e}"))
        .read()
        .unwrap_or_else(|e| panic!("{tag}: reopen parse: {e}"))
}

/// An arch entity's typed facts, by handle.
struct Ent {
    dxf: String,
    cpp: String,
    layer: String,
    owner: u64,
    refs: Vec<(u64, u8)>,
    strings: Vec<String>,
    raw: Option<Vec<u8>>,
}

fn ents(doc: &CadDocument) -> BTreeMap<u64, Ent> {
    doc.entities()
        .filter_map(|e| match e {
            EntityType::Extended(x) => match &x.data {
                ExtendedEntityData::Civil(a) => Some((
                    x.common.handle.value(),
                    Ent {
                        dxf: a.dxf_name.clone(),
                        cpp: a.cpp_class_name.clone(),
                        layer: x.common.layer.clone(),
                        owner: x.common.owner_handle.value(),
                        refs: a.typed_handles(),
                        strings: a.decode().strings,
                        raw: a.raw_dwg_data.clone(),
                    },
                )),
                _ => None,
            },
            _ => None,
        })
        .collect()
}

/// The whole-file AECC census, entities and objects separately (the
/// pair's delta shape).
fn census(doc: &CadDocument) -> (BTreeMap<String, usize>, BTreeMap<String, usize>) {
    let mut e = BTreeMap::new();
    for ent in ents(doc).values() {
        *e.entry(ent.dxf.clone()).or_default() += 1;
    }
    let mut o = BTreeMap::new();
    #[expect(clippy::iter_over_hash_type, reason = "the counts do not depend on order")]
    for obj in doc.objects.values() {
        if let ObjectType::Civil(a) = obj {
            *o.entry(a.dxf_name.clone()).or_default() += 1;
        }
    }
    (e, o)
}

/// The entity-census delta `after` minus `before`, named.
fn census_delta(before: &CadDocument, after: &CadDocument, what: &str) -> BTreeMap<String, i64> {
    let (eb, ob) = census(before);
    let (ea, oa) = census(after);
    let mut delta = BTreeMap::new();
    for dxf in eb.keys().chain(ea.keys()).collect::<std::collections::BTreeSet<_>>() {
        let d = *ea.get(dxf).unwrap_or(&0) as i64 - *eb.get(dxf).unwrap_or(&0) as i64;
        if d != 0 {
            delta.insert(dxf.clone(), d);
        }
    }
    assert!(
        delta.iter().all(|(_, d)| *d >= 0),
        "{what}: the application's pair must never lose a class, got {delta:?}"
    );
    for dxf in ob.keys().chain(oa.keys()).collect::<std::collections::BTreeSet<_>>() {
        let d = *oa.get(dxf).unwrap_or(&0) as i64 - *ob.get(dxf).unwrap_or(&0) as i64;
        assert_eq!(d, 0, "{what}: the object census must not change, {dxf} moved by {d}");
    }
    delta
}

#[test]
fn the_crate_creates_the_location_label_the_application_way() {
    let Some(dir) = cap_dir() else { return };
    check_manifest(&dir);
    let before = open_stage(&dir, "LB75_create_1.dwg");
    let after = open_stage(&dir, "LB75_create_2.dwg");

    // The capture's base facts: the intersection is there, no location
    // label exists yet, and the application's pair mints exactly one
    // entity of exactly this class (Q1's "no other class delta").
    let base = ents(&before);
    let inter = base.get(&INTERSECTION).unwrap_or_else(|| panic!("{INTERSECTION:#x}: the base holds no intersection"));
    assert_eq!(inter.dxf, "AECC_INTERSECTION", "{INTERSECTION:#x}: the capture's intersection, by handle");
    assert!(
        base.values().all(|e| e.dxf != "AECC_INTERSECTION_LOCATION_LABEL"),
        "the base is expected to hold no location label"
    );
    let app_delta = census_delta(&before, &after, "the application's pair");
    assert_eq!(
        app_delta,
        BTreeMap::from([("AECC_INTERSECTION_LOCATION_LABEL".to_string(), 1)]),
        "the application's create must mint exactly one location label and nothing else"
    );

    // The application's created record — the oracle's fields.
    let app_ents = ents(&after);
    let app = app_ents.get(&APP_LABEL).unwrap_or_else(|| panic!("{APP_LABEL:#x}: the after-stage holds no label"));
    assert_eq!(app.dxf, "AECC_INTERSECTION_LOCATION_LABEL");
    assert_eq!(app.cpp, "AeccDbIntersectionLocationLabel");
    assert_eq!(app.layer, "0", "the application's label sits on layer 0");
    assert_eq!(app.refs, vec![(0, 4), (0, 4), (INTERSECTION, 4), (APP_STYLE, 5), (INTERSECTION, 5)]);
    assert_eq!(app.strings, vec!["AeccImpIntersectionLocationLabel", "", "", ""]);

    // The crate's create over the same base.
    let mut doc = open_stage(&dir, "LB75_create_1.dwg");
    let made = add_intersection_location_label(&mut doc, Handle::new(INTERSECTION), None)
        .unwrap_or_else(|e| panic!("the create refused: {e}"));
    let c = save_and_reopen(&doc, "lb75c");

    // The crate's pair must show the application's own delta shape.
    let fresh = open_stage(&dir, "LB75_create_1.dwg");
    let crate_delta = census_delta(&fresh, &c, "the crate's pair");
    assert_eq!(
        crate_delta,
        BTreeMap::from([("AECC_INTERSECTION_LOCATION_LABEL".to_string(), 1)]),
        "the crate's create must mint exactly one location label and nothing else"
    );

    // The crate's record against the application's, field for field on
    // the forms the writer carries.
    let mine_ents = ents(&c);
    let mine = mine_ents.get(&made.value()).unwrap_or_else(|| panic!("{:X}: the saved file holds no label", made.value()));
    assert_eq!(mine.dxf, app.dxf, "the class");
    assert_eq!(mine.cpp, app.cpp, "the implementation class");
    assert_eq!(mine.layer, app.layer, "the layer");
    assert_eq!(mine.owner, app.owner, "the owner (model space)");
    assert_eq!(mine.refs, app.refs, "the references (soft 0, soft 0, the intersection, the style, the intersection)");
    assert_eq!(mine.strings, app.strings, "the texts");
    assert_eq!(mine.refs[3].0, APP_STYLE, "the style is the drawing's default, the application's 0x4593");

    // Named, pinned red until completed: the application's record body
    // carries the enabler protocol block and a placement frame the
    // crate's constant template does not write (the station-equation
    // create's named gap; LABEL_CRUD row 3's precedent). This assert
    // turns red when someone completes the body — update the doc then.
    assert_ne!(
        mine.raw, app.raw,
        "the crate's record now equals the application's bytes byte for byte — the enabler-protocol named gap is closed, name it so"
    );
}
