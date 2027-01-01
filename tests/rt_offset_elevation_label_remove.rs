//! The captured erase (the appcheck8-probe lane's oel series, stages
//! `P3_oel_3.dwg` → `P4_oel_4.dwg`): opening P3 and removing offset
//! elevation label `0x1F6C` through
//! [`remove_offset_elevation_label`](acadrust::classes::aec::civil::remove_offset_elevation_label)
//! leaves the same record set as the application's own erased file P4 —
//! the label's entity gone, the surviving eleven labels'
//! records byte-identical, the `*Model_Space` count 673, and the
//! whole-file AECC census equal but for the application save's own
//! churn: the save prunes its class-churn objects (one
//! `AECC_CLASS_NODE`, one `AECC_USER_DEFINED_ATTRIBUTE_CLASSIFICATION`,
//! two `XRecord`s: handles 284A, 284B, 2861, 2862 — which the rebuilt
//! drawing keeps) and recreates them at new handles (286C, 286D, 2882,
//! 2883, 2884 — which the rebuilt drawing does not carry). The stage
//! files' md5s are verified
//! against the capture's `MANIFEST.md5` before anything is compared,
//! the rebuilt drawing is round-tripped through `OEL_WORK_DIR`, and
//! the whole-file census is compared with `oel_P4_census_after.txt`
//! (`OEL_CENSUS_FILE`; the comparison is skipped without it).
//! Skipped without `OEL_CAP_DIR`.
#![cfg(feature = "civil")]
use acadrust::classes::aec::civil::remove_offset_elevation_label;
use acadrust::entities::{EntityType, ExtendedEntityData};
use acadrust::io::dwg::security::md5;
use acadrust::io::dwg::DwgReader;
use acadrust::objects::ObjectType;
use acadrust::types::Handle;
use acadrust::CadDocument;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

const LABEL: u64 = 0x1F6C;
const NEIGHBOUR: u64 = 0x1F6D;
/// The application save's rolling prune (REPORT_DIFF8 §5): the four
/// churn-object handles the P3 → P4 save removes besides the label.
const PRUNED: [u64; 4] = [0x284A, 0x284B, 0x2861, 0x2862];
/// The same save recreates the churn objects at new handles (verified
/// per object with the lane's `objs` dump: P3 does not carry these,
/// P4 does): one `AECC_CLASS_NODE`, one
/// `AECC_USER_DEFINED_ATTRIBUTE_CLASSIFICATION`, three `XRecord`s.
const RECREATED: [u64; 5] = [0x286C, 0x286D, 0x2882, 0x2883, 0x2884];
/// The census classes whose removal is the prune's doing.
const PRUNE_CLASSES: [&str; 2] = [
    "AECC_CLASS_NODE",
    "AECC_USER_DEFINED_ATTRIBUTE_CLASSIFICATION",
];

fn md5_hex(b: &[u8]) -> String {
    md5(b).iter().map(|x| format!("{x:02x}")).collect()
}

fn aec_of(doc: &CadDocument, handle: u64) -> Option<&ExtendedEntityData> {
    match doc.get_entity(Handle::new(handle)) {
        Some(EntityType::Extended(x)) => Some(&x.data),
        _ => None,
    }
}

/// The handle's raw record md5 and length (entities).
fn record_of(doc: &CadDocument, handle: u64) -> Option<(String, usize)> {
    match aec_of(doc, handle) {
        Some(ExtendedEntityData::Civil(a)) => Some((
            a.raw_dwg_data.as_ref().map(|r| md5_hex(r)).unwrap_or_default(),
            a.raw_dwg_data.as_ref().map(|r| r.len()).unwrap_or(0),
        )),
        _ => None,
    }
}

fn label_handles(doc: &CadDocument) -> BTreeSet<u64> {
    doc.entities()
        .filter_map(|e| match e {
            EntityType::Extended(x) => match &x.data {
                ExtendedEntityData::Civil(a) if a.dxf_name == "AECC_OFFSET_ELEVATION_LABEL" => {
                    Some(x.common.handle.value())
                }
                _ => None,
            },
            _ => None,
        })
        .collect()
}

/// Every handle in the drawing (entities and non-graphical objects;
/// entities win a handle), as the census sees it.
fn all_handles(doc: &CadDocument) -> BTreeSet<u64> {
    let mut out: BTreeSet<u64> = doc
        .entities()
        .filter_map(|e| match e {
            EntityType::Extended(x) => Some(x.common.handle.value()),
            _ => None,
        })
        .collect();
    out.extend(doc.objects.keys().map(|h| h.value()));
    out
}

/// The class name of a handle's object or entity (the census's first
/// column; entities win a handle).
fn class_of(doc: &CadDocument, handle: u64) -> Option<String> {
    if let Some(ExtendedEntityData::Civil(a)) = aec_of(doc, handle) {
        return Some(a.dxf_name.clone());
    }
    match doc.objects.get(&Handle::new(handle)) {
        Some(ObjectType::Civil(a)) => Some(a.dxf_name.clone()),
        Some(ObjectType::XRecord(_)) => Some("XRecord".into()),
        _ => None,
    }
}

/// The whole-file AECC census lines ("CLASS HANDLE"), as the
/// application's census file carries them: the model-space entities'
/// classes and handles.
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

/// The census file's AECC lines and its `*Model_Space` entity count.
fn oracle(path: &Path) -> (BTreeSet<String>, usize) {
    let text = std::fs::read_to_string(path).expect("the census oracle reads");
    let mut lines = BTreeSet::new();
    let mut model_space = 0usize;
    for line in text.lines() {
        if line.starts_with("AECC_") {
            lines.insert(line.to_string());
        } else if let Some(rest) = line.strip_prefix("LAYOUT *Model_Space entities ") {
            model_space = rest.trim().parse().expect("the census's model space count parses");
        }
    }
    (lines, model_space)
}

#[test]
fn the_captured_erase_rebuilds_the_application_s_file_set() {
    let Some(cap) = std::env::var_os("OEL_CAP_DIR").map(PathBuf::from) else { return };
    let work = std::env::var_os("OEL_WORK_DIR").map(PathBuf::from).unwrap_or_else(std::env::temp_dir);
    let p3_path = cap.join("P3_oel_3.dwg");
    let p4_path = cap.join("P4_oel_4.dwg");

    // The capture's stages, verified against the manifest before
    // anything is compared.
    let manifest = std::fs::read_to_string(cap.join("MANIFEST.md5")).expect("the capture's manifest reads");
    for (name, path) in [("P3_oel_3.dwg", &p3_path), ("P4_oel_4.dwg", &p4_path)] {
        let want = format!("  {name}");
        let got = md5_hex(&std::fs::read(path).expect("the stage reads"));
        assert!(
            manifest.lines().any(|l| l.ends_with(&want) && l.starts_with(&got)),
            "{name}: md5 {got} is not the manifest's"
        );
    }

    let p3 = DwgReader::from_file(&p3_path).unwrap().read().unwrap();
    let p4 = DwgReader::from_file(&p4_path).unwrap().read().unwrap();

    // The capture's own shape: twelve labels before, eleven after,
    // the erased label present only in P3.
    assert_eq!(label_handles(&p3).len(), 12, "P3 carries twelve offset elevation labels");
    assert_eq!(label_handles(&p4).len(), 11, "P4 carries eleven offset elevation labels");
    assert!(label_handles(&p3).contains(&LABEL), "P3 carries the erased label");
    assert!(!label_handles(&p4).contains(&LABEL), "P4 does not carry the erased label");
    let p3_neighbour = record_of(&p3, NEIGHBOUR).expect("P3 carries the neighbour label");

    // The writer's removal.
    let mut doc = p3;
    remove_offset_elevation_label(&mut doc, Handle::new(LABEL)).expect("the writer removes the label");

    // The census falls twelve to eleven and the surviving eleven
    // records carry byte for bit.
    let mine = label_handles(&doc);
    let theirs = label_handles(&p4);
    assert_eq!(mine.len(), 11, "the rebuilt drawing carries eleven labels");
    assert_eq!(mine, theirs, "the rebuilt label set is P4's");
    for h in &theirs {
        let (a, b) = (record_of(&doc, *h), record_of(&p4, *h));
        assert_eq!(a, b, "label {h:X}: the surviving record carries byte for bit");
    }
    // The neighbour the capture names: byte-identical to P3's and P4's.
    assert_eq!(
        record_of(&doc, NEIGHBOUR),
        Some(p3_neighbour),
        "the neighbour label 1F6D carries byte-identical"
    );
    assert_eq!(record_of(&doc, NEIGHBOUR), record_of(&p4, NEIGHBOUR), "the neighbour label is P4's");

    // The handle sets: the only differences are the application
    // save's own churn — the rebuilt drawing keeps the churn objects
    // the save pruned (named, four handles), and the save's file
    // carries the churn objects it recreated at new handles (named,
    // five handles). Nothing else differs either way.
    let (extra, missing) = {
        let a = all_handles(&doc);
        let b = all_handles(&p4);
        (a.difference(&b).copied().collect::<Vec<_>>(), b.difference(&a).copied().collect::<Vec<_>>())
    };
    assert_eq!(extra, PRUNED, "the rebuilt drawing keeps exactly the save's pruned churn objects");
    assert_eq!(missing, RECREATED, "the application's file carries exactly its recreated churn objects");
    for h in &extra {
        let class = class_of(&doc, *h).unwrap_or_default();
        assert!(
            PRUNE_CLASSES.contains(&class.as_str()) || class == "XRecord",
            "pruned handle {h:X} is a {class}, outside the known prune"
        );
    }
    for h in &missing {
        let class = class_of(&p4, *h).unwrap_or_default();
        assert!(
            PRUNE_CLASSES.contains(&class.as_str()) || class == "XRecord",
            "recreated handle {h:X} is a {class}, outside the known churn"
        );
    }

    // The model space count falls 674 to 673 and carries.
    assert_eq!(doc.model_space_entities().count(), 673, "the rebuilt model space carries 673 entities");
    assert_eq!(p4.model_space_entities().count(), 673, "P4's model space carries 673 entities");

    // The round trip: the rebuilt drawing written to the work dir and
    // read back keeps the removal.
    let rt_path = work.join(format!("oel28_erase_rt_{}.dwg", std::process::id()));
    acadrust::io::dwg::DwgWriter::write_to_file(&rt_path, &doc).expect("the round trip writes");
    let back = DwgReader::from_file(&rt_path).unwrap().read().unwrap();
    std::fs::remove_file(&rt_path).unwrap();
    assert_eq!(label_handles(&back), theirs, "the round trip keeps the rebuilt label set");
    assert_eq!(record_of(&back, NEIGHBOUR), record_of(&p4, NEIGHBOUR), "the round trip keeps the neighbour's record");
    assert_eq!(back.model_space_entities().count(), 673, "the round trip keeps the model space count");

    // The whole-file AECC census against the application's own census
    // file (`oel_P4_census_after.txt`, mounted at `OEL_CENSUS_FILE`):
    // equal but for the prune's census-visible classes. The census
    // file carries the model-space entities' classes and handles; the
    // prune's four objects are not entities, so in practice the lines
    // are equal exactly.
    let Some(census_path) = std::env::var_os("OEL_CENSUS_FILE").map(PathBuf::from) else {
        eprintln!("OEL_CENSUS_FILE unset: the census-file comparison is skipped");
        return;
    };
    let (oracle_lines, oracle_ms) = oracle(&census_path);
    assert_eq!(oracle_ms, 673, "the census oracle's model space count");
    let mine_lines = census_lines(&back);
    let unexpected: Vec<_> = oracle_lines.difference(&mine_lines).collect();
    assert_eq!(unexpected, Vec::<&String>::new(), "the census oracle names lines the rebuilt file lacks");
    let extra_lines: Vec<_> = mine_lines.difference(&oracle_lines).collect();
    for line in &extra_lines {
        let class = line.split(' ').next().unwrap_or_default();
        assert!(
            PRUNE_CLASSES.contains(&class),
            "census line {line} is outside the known prune's classes"
        );
    }
}
