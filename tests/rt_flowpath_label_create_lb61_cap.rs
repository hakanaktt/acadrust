//! The captured create (the labelcap1 capture's guarded LB61_create
//! stages, `LB61_create_1.dwg` → `LB61_create_2.dwg`, the application's
//! Annotate add of a flow path label on the catchment `0x202F` over the
//! label style `0x1910`): opening stage 1 and adding the label through
//! [`add_flow_path_label`](acadrust::classes::aec::civil::create::add_flow_path_label)
//! with the recorded form's own [`NewFlowPathLabel::new`] writes the
//! label's MAPPED parity equal to the application's `0x2058` BIT FOR
//! BIT — the record the writer writes IS the app-saved one (the
//! decode's flowcmp proof: the application's record is bit for bit
//! [`NewFlowPathLabel::new`]), decoded field for field and re-encoded
//! bit for bit, with the application's own five-slot reference stream —
//! and the create moves nothing else in the model: every pre-existing
//! entity carries stage 1's record, and the census is stage 2's (the
//! one added `AECC_FLOWPATH_LABEL` over stage 1's own earlier label
//! `0x2031`, the Annotate command's first).
//!
//! THE RESIDUE, named: the application's created label carries zones
//! around its record that no reader of this crate maps and this writer
//! does not write — the app-saved raw is 512 bytes where the crate's
//! own is 173 (the record and its handle stream), and the app's raw
//! carries, before the record, per-label anchor doubles, GUID urns and
//! the class's UTF-16 text `AeccDbFlowSegmentLabel (AeccHydrology130)`
//! — the same unmapped zones the app-saved `0x2031` carries. The
//! parity this lane proves is the record the reader reads. Closing the
//! residue means mapping the label's anchor zone first. THE
//! NOISE FLOOR, named: between any two application saves of this
//! ladder exactly one record churns — the arch object `0xF90` (3224
//! bytes, the application's own save noise, not a model-space entity;
//! the stage pairs prove it) — so against stage 2 the written model
//! differs in that one object alone; the crate carries stage 1's bytes
//! for it, as any crate write must.
//!
//! PROOF-ONLY: this target needed no writer change — the create writer
//! was already aligned with the capture; the test pins the alignment.
//!
//! The stage files' md5s are verified against the capture's
//! `MANIFEST.md5` before anything is compared, so the test fails
//! against an empty folder. Skipped without `LB61_CAP_DIR`; with
//! `LB61_CAP_OUT` the crate file is staged write-once as
//! `LB61_create_crate.dwg` and re-read.
#![cfg(feature = "civil")]

use acadrust::classes::aec::civil::create::{add_flow_path_label, NewFlowPathLabel};
use acadrust::entities::{EntityType, ExtendedEntityData};
use acadrust::io::dwg::security::md5;
use acadrust::io::dwg::{DwgReader, DwgWriter};
use acadrust::types::Handle;
use acadrust::CadDocument;
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

/// The application's created label, the catchment and the style, the
/// capture's own handles, and the save-noise object.
const ADDED: u64 = 0x2058;
const CATCHMENT: u64 = 0x202F;
const STYLE: u64 = 0x1910;
const NOISE: u64 = 0xF90;
const STAGE1: &str = "LB61_create_1.dwg";
const STAGE2: &str = "LB61_create_2.dwg";

fn md5_hex(b: &[u8]) -> String {
    md5(b).iter().map(|x| format!("{x:02x}")).collect()
}

fn aec_raw(doc: &CadDocument, handle: u64) -> Option<Vec<u8>> {
    match doc.get_entity(Handle::new(handle)) {
        Some(EntityType::Extended(x)) => match &x.data {
            ExtendedEntityData::Civil(a) => a.raw_dwg_data.clone(),
            _ => None,
        },
        _ => None,
    }
}

fn aec_of(doc: &CadDocument, handle: u64) -> Option<String> {
    match doc.get_entity(Handle::new(handle)) {
        Some(EntityType::Extended(x)) => match &x.data {
            ExtendedEntityData::Civil(a) => Some(a.dxf_name.clone()),
            _ => None,
        },
        _ => None,
    }
}

fn aec_data(doc: &CadDocument, handle: u64) -> Option<acadrust::classes::ToolsetEntity> {
    match doc.get_entity(Handle::new(handle)) {
        Some(EntityType::Extended(x)) => match &x.data {
            ExtendedEntityData::Civil(a) => Some(a.clone()),
            _ => None,
        },
        _ => None,
    }
}

/// The label's decoded record and reference stream.
fn decoded_of(a: &acadrust::classes::ToolsetEntity) -> (acadrust::classes::aec::civil::LabelGroupRecord, Vec<(u64, u8)>) {
    let (record, _, _) = a.label_group_record_at().expect("the label decodes");
    (record, a.typed_handles())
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
fn the_captured_create_rebuilds_the_application_s_label() {
    let Some(cap) = std::env::var_os("LB61_CAP_DIR").map(PathBuf::from) else {
        eprintln!("LB61_CAP_DIR unset: the captured create proof is skipped");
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

    // The inputs: the catchment is the class's own, and the style is a
    // civil record of the model.
    assert_eq!(
        aec_of(&stage1, CATCHMENT).as_deref(),
        Some("AECC_CATCHMENT"),
        "0x{CATCHMENT:X} is the capture's catchment"
    );
    assert!(
        aec_of(&stage1, STYLE).is_some() || stage1.objects.contains_key(&Handle::new(STYLE)),
        "0x{STYLE:X} is the capture's label style"
    );
    assert!(!census_lines(&stage2).is_empty(), "stage 2 carries the model");
    assert!(
        census_lines(&stage1).iter().all(|l| !l.starts_with("AECC_FLOWPATH_LABEL ") || l.ends_with(" 2031")),
        "stage 1 carries only the Annotate command's earlier label 0x2031"
    );

    // The application's own edit through the writer.
    let mut doc = stage1.clone();
    let h = add_flow_path_label(&mut doc, Handle::new(CATCHMENT), Handle::new(STYLE), None, &NewFlowPathLabel::new())
        .expect("the writer adds the flow path label");

    // THE TARGET: the written label's mapped parity equals the
    // application's bit for bit, at the application's own handle — the
    // decoded record, its bit-exact re-encode over each raw's own
    // record range, and the reference stream.
    assert_eq!(h.value(), ADDED, "the written label takes the application's handle");
    let mine = aec_data(&doc, ADDED).expect("the written label is in the model");
    let app = aec_data(&stage2, ADDED).expect("the application's label is in stage 2");
    let (mine_record, mine_refs) = decoded_of(&mine);
    let (app_record, app_refs) = decoded_of(&app);
    assert_eq!(mine_record, app_record, "the written record must equal the application's 0x{ADDED:X} field for field");
    assert_eq!(mine_refs, app_refs, "the written reference stream must equal the application's");
    for a in [&mine, &app] {
        let (rec, start, end) = a.label_group_record_at().expect("the record decodes");
        let out = rec.encoded();
        let raw = a.raw_dwg_data.as_deref().unwrap();
        assert!((0..end - start).all(|i| (out[i / 8] >> (7 - i % 8)) & 1 == (raw[(start + i) / 8] >> (7 - (start + i) % 8)) & 1));
    }

    // THE RESIDUE, named: the app-saved raw is the longer one and
    // carries the unmapped zones — the record sits inside them, and
    // the class's UTF-16 text rides the app-saved raw alone.
    assert_eq!(app.raw_dwg_data.as_ref().map(|r| r.len()), Some(512), "the app-saved raw's length");
    assert_eq!(mine.raw_dwg_data.as_ref().map(|r| r.len()), Some(173), "the crate's raw is the record and its stream");
    let text: Vec<u8> = "AeccDbFlowSegmentLabel"
        .encode_utf16()
        .flat_map(|u| [u as u8, (u >> 8) as u8])
        .collect();
    let app_raw = app.raw_dwg_data.as_deref().unwrap();
    assert!(app_raw.windows(text.len()).any(|w| w == text), "the app-saved raw carries the class's UTF-16 text");
    assert!(
        !mine.raw_dwg_data.as_deref().unwrap().windows(text.len()).any(|w| w == text),
        "the crate's raw carries no unmapped text zone"
    );

    // The create moved nothing else: every pre-existing arch record
    // carries stage 1's bytes (crate-vs-crate).
    let before_raws = aec_raws(&stage1);
    for (h, v) in aec_raws(&doc) {
        if h == ADDED {
            continue;
        }
        assert_eq!(Some(v.as_ref()), before_raws.get(&h).map(|b| b.as_ref()), "record {h:X}: the create moved it");
    }

    // The census is stage 2's: the one added label and nothing else.
    let mut want_census = census_lines(&stage1);
    want_census.insert(format!("AECC_FLOWPATH_LABEL {ADDED:X}"));
    assert_eq!(census_lines(&doc), want_census, "the crate's census");
    assert_eq!(want_census, census_lines(&stage2), "the census is stage 2's");

    // THE NOISE FLOOR: against stage 2 the written model differs in
    // exactly the application's one save-noise object beyond the added
    // label — nothing else.
    let mine_raws = aec_raws(&doc);
    let theirs_raws = aec_raws(&stage2);
    let mut differing = mine_raws
        .iter()
        .filter(|(h, v)| **h != ADDED && theirs_raws.get(h) != Some(*v))
        .map(|(h, _)| *h)
        .collect::<BTreeSet<u64>>();
    differing.extend(
        theirs_raws
            .iter()
            .filter(|(h, _)| **h != ADDED && !mine_raws.contains_key(h))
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
        let path = out.join("LB61_create_crate.dwg");
        assert!(!path.exists(), "the staged output exists — the staging is write-once");
        DwgWriter::write_to_file(&path, &doc).expect("the crate file is written");
        let back = DwgReader::from_file(&path).unwrap().read().unwrap();
        let staged = aec_data(&back, ADDED).expect("the staged file carries the label");
        let (staged_record, _) = decoded_of(&staged);
        assert_eq!(staged_record, app_record, "the staged file's record equals the application's field for field");
    }
}
