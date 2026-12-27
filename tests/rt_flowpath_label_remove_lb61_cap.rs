//! The captured delete (the labelcap1 capture's guarded LB61_delete
//! stages, `LB61_delete_1.dwg` → `LB61_delete_2.dwg`, the application's
//! select-and-Delete of the flow path label `0x2031`): the
//! application's stage 2 holds ZERO `AECC_FLOWPATH_LABEL` records — the
//! absence IS the comparison side — and its census equals stage 1's
//! minus the label's own line (the decode: the label is removed
//! outright, nothing else moves). Opening stage 1 and removing the
//! label `0x2031` through
//! [`remove_flow_path_label`](acadrust::classes::aec::civil::create::remove_flow_path_label)
//! leaves the same shape: zero flow path labels, the census equal to
//! stage 2's, every other arch record byte-identical to stage 1's, and
//! no entity naming the deleted label back — on either side. THE NOISE
//! FLOOR, named: between any two application saves of this ladder
//! exactly one record churns — the arch object `0xF90` (3224 bytes,
//! the application's own save noise, not a model-space entity; the
//! stage pairs prove it) — so against stage 2 the written model
//! differs in that one object alone; the crate carries stage 1's bytes
//! for it, as any crate write must.
//!
//! PROOF-ONLY: this target needed no writer change — the crate's
//! remove (a plain entity removal over the qualified label) matches the
//! application's outright removal; the test pins the match.
//!
//! The stage files' md5s are verified against the capture's
//! `MANIFEST.md5` before anything is compared, so the test fails
//! against an empty folder. Skipped without `LB61_CAP_DIR`; with
//! `LB61_CAP_OUT` the crate file is staged write-once as
//! `LB61_delete_crate.dwg` and re-read.
#![cfg(feature = "civil")]

use acadrust::classes::aec::civil::create::remove_flow_path_label;
use acadrust::entities::{EntityType, ExtendedEntityData};
use acadrust::io::dwg::security::md5;
use acadrust::io::dwg::{DwgReader, DwgWriter};
use acadrust::types::Handle;
use acadrust::CadDocument;
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

/// The deleted label and the save-noise object, the capture's own
/// handles.
const LABEL: u64 = 0x2031;
const NOISE: u64 = 0xF90;
const STAGE1: &str = "LB61_delete_1.dwg";
const STAGE2: &str = "LB61_delete_2.dwg";

fn md5_hex(b: &[u8]) -> String {
    md5(b).iter().map(|x| format!("{x:02x}")).collect()
}

fn present(doc: &CadDocument, handle: u64) -> bool {
    doc.get_entity(Handle::new(handle)).is_some()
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

/// Every arch record of the model, entities and objects, by handle.
fn aec_raws(doc: &CadDocument) -> BTreeMap<u64, Option<Vec<u8>>> {
    let mut m: BTreeMap<u64, Option<Vec<u8>>> = doc
        .entities()
        .filter_map(|e| match e {
            EntityType::Extended(x) => match &x.data {
                ExtendedEntityData::Civil(a) => Some((x.common.handle.value(), a.raw_dwg_data.clone())),
                _ => None,
            },
            _ => None,
        })
        .collect();
    for (h, o) in {
        let mut entries: Vec<_> = doc.objects.iter().collect();
        entries.sort_by_key(|(h, _)| h.value());
        entries
    } {
        if let acadrust::objects::ObjectType::Civil(a) = o {
            m.insert(h.value(), a.raw_dwg_data.clone());
        }
    }
    m
}

#[test]
fn the_captured_delete_leaves_the_application_s_absence() {
    let Some(cap) = std::env::var_os("LB61_CAP_DIR").map(PathBuf::from) else {
        eprintln!("LB61_CAP_DIR unset: the captured delete proof is skipped");
        return;
    };

    // The capture's stages, verified against the manifest before
    // anything is compared (an empty folder fails here).
    let manifest = std::fs::read_to_string(cap.join("MANIFEST.md5")).expect("the capture's manifest reads");
    for name in [STAGE1, STAGE2] {
        let got = md5_hex(&std::fs::read(cap.join(name)).expect("the stage reads"));
        assert!(
            manifest.lines().any(|l| l.ends_with(name) && l.starts_with(&got)),
            "{name}: md5 {got} is not the manifest's"
        );
    }

    let stage1 = DwgReader::from_file(cap.join(STAGE1)).unwrap().read().unwrap();
    let stage2 = DwgReader::from_file(cap.join(STAGE2)).unwrap().read().unwrap();

    // Stage 1 carries exactly the label's own line; stage 2 holds zero
    // flow path labels — the absence IS the comparison side.
    assert!(present(&stage1, LABEL), "stage 1 carries the label 0x{LABEL:X}");
    assert_eq!(
        census_lines(&stage1).iter().filter(|l| l.starts_with("AECC_FLOWPATH_LABEL ")).count(),
        1,
        "stage 1's census carries the label's own line alone"
    );
    assert!(
        census_lines(&stage2).iter().all(|l| !l.starts_with("AECC_FLOWPATH_LABEL ")),
        "stage 2 holds zero flow path labels"
    );
    assert!(!present(&stage2, LABEL), "stage 2 does not carry the label");

    // The application's own edit through the writer.
    let mut doc = stage1.clone();
    remove_flow_path_label(&mut doc, Handle::new(LABEL)).expect("the writer removes the label");

    // THE TARGET: the same absence — zero flow path labels, the census
    // stage 2's, the label gone on both sides.
    assert!(!present(&doc, LABEL), "the crate's model does not carry the label");
    assert_eq!(census_lines(&doc), census_lines(&stage2), "the census is stage 2's");

    // The remove moved nothing else: every other arch record carries
    // stage 1's bytes (crate-vs-crate).
    let before_raws = aec_raws(&stage1);
    for (h, v) in aec_raws(&doc) {
        if h == LABEL {
            continue;
        }
        assert_eq!(Some(v.as_ref()), before_raws.get(&h).map(|b| b.as_ref()), "record {h:X}: the remove moved it");
    }

    // THE NOISE FLOOR: against stage 2 the written model differs in
    // exactly the application's one save-noise object beyond the
    // removed label — nothing else.
    let mine_raws = aec_raws(&doc);
    let theirs_raws = aec_raws(&stage2);
    let mut differing = mine_raws
        .iter()
        .filter(|(h, v)| **h != LABEL && theirs_raws.get(h) != Some(*v))
        .map(|(h, _)| *h)
        .collect::<BTreeSet<u64>>();
    differing.extend(
        theirs_raws
            .iter()
            .filter(|(h, _)| **h != LABEL && !mine_raws.contains_key(h))
            .map(|(h, _)| *h),
    );
    assert_eq!(
        differing.into_iter().collect::<Vec<_>>(),
        vec![NOISE],
        "the only record the application's own save churns is 0x{NOISE:X}"
    );

    // The staged output: the crate file, write-once, re-read.
    if let Some(out) = std::env::var_os("LB61_CAP_OUT").map(PathBuf::from) {
        std::fs::create_dir_all(&out).expect("the staging folder is made");
        let path = out.join("LB61_delete_crate.dwg");
        assert!(!path.exists(), "the staged output exists — the staging is write-once");
        DwgWriter::write_to_file(&path, &doc).expect("the crate file is written");
        let back = DwgReader::from_file(&path).unwrap().read().unwrap();
        assert!(!present(&back, LABEL), "the staged file does not carry the label");
        assert_eq!(census_lines(&back), census_lines(&stage2), "the staged file's census is stage 2's");
    }
}
