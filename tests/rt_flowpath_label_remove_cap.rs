//! The captured delete (the fpud20 capture's guarded userclicks8
//! stages, `P3_fpud20_3.dwg` → `P4_fpud20_4.dwg`, the owner's
//! select-and-Delete of the flow path label): the application's P4
//! holds ZERO `AECC_FLOWPATH_LABEL` records — the absence IS the
//! comparison side — and its model-space census equals the pre-delete
//! census minus the label's own line. Opening P0 (whose census the
//! decode proved equal to P4's minus the label: the stages' edits
//! moved only the label's own record, and the restyle's style object
//! is no model-space entity) and removing the label `0x2031` through
//! [`remove_flow_path_label`](acadrust::classes::aec::civil::create::remove_flow_path_label)
//! leaves the same file shape: zero flow path labels, the census equal
//! to P4's, the catchment `0x202F`'s record byte-identical to P0's, and
//! no entity naming the deleted label back — on either side. The crate
//! file, re-read, carries the same. The stage files' md5s are verified
//! against the capture's `MANIFEST.md5` before anything is compared, so
//! the test fails against an empty folder. Skipped without
//! `FPUD_CAP_DIR`.
#![cfg(feature = "civil")]
use acadrust::classes::aec::civil::create::remove_flow_path_label;
use acadrust::entities::{EntityType, ExtendedEntityData};
use acadrust::io::dwg::security::md5;
use acadrust::io::dwg::{DwgReader, DwgWriter};
use acadrust::types::Handle;
use acadrust::CadDocument;
use std::collections::BTreeSet;
use std::path::PathBuf;

/// The deleted label and the catchment that must carry, the capture's
/// own handles.
const LABEL: u64 = 0x2031;
const CATCHMENT: u64 = 0x202F;
const P0: &str = "P0_fpud20_0.dwg";
const P4: &str = "P4_fpud20_4.dwg";

fn md5_hex(b: &[u8]) -> String {
    md5(b).iter().map(|x| format!("{x:02x}")).collect()
}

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

/// The model-space entities whose reference streams name `handle`.
fn naming(doc: &CadDocument, handle: u64) -> BTreeSet<u64> {
    doc.model_space_entities()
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

#[test]
fn the_captured_delete_leaves_the_application_s_shape() {
    let Some(cap) = std::env::var_os("FPUD_CAP_DIR").map(PathBuf::from) else {
        eprintln!("FPUD_CAP_DIR unset: the captured-delete proof is skipped");
        return;
    };

    // The capture's stages, verified against the manifest before
    // anything is compared (an empty folder fails here).
    let manifest = std::fs::read_to_string(cap.join("MANIFEST.md5")).expect("the capture's manifest reads");
    for name in [P0, P4] {
        let got = md5_hex(&std::fs::read(cap.join(name)).expect("the stage reads"));
        assert!(
            manifest.lines().any(|l| l.ends_with(name) && l.starts_with(&got)),
            "{name}: md5 {got} is not the manifest's"
        );
    }

    let p0 = DwgReader::from_file(cap.join(P0)).unwrap().read().unwrap();
    let p4 = DwgReader::from_file(cap.join(P4)).unwrap().read().unwrap();

    // THE COMPARISON SIDE, asserted on the application's own stage:
    // P4 holds ZERO flow path labels, and its census is P0's minus the
    // label's line, nothing else.
    let p0_census = census_lines(&p0);
    let p4_census = census_lines(&p4);
    let without = |c: &BTreeSet<String>, handle: u64| {
        c.iter()
            .filter(|l| !l.split(' ').next_back().unwrap().eq_ignore_ascii_case(&format!("{handle:X}")))
            .cloned()
            .collect::<BTreeSet<String>>()
    };
    assert!(
        p4_census.iter().all(|l| !l.starts_with("AECC_FLOWPATH_LABEL")),
        "P4 holds zero AECC_FLOWPATH_LABEL records (the owner's word: delete)"
    );
    assert_eq!(p4_census, without(&p0_census, LABEL), "P4's census is P0's minus the label's line");

    // The application's own edit through the writer.
    let mut doc = p0;
    assert!(record_of(&doc, LABEL).is_some(), "{P0} carries label {LABEL:X}");
    remove_flow_path_label(&mut doc, Handle::new(LABEL)).expect("the writer removes the label");

    // THE SHAPE: zero flow path labels, the census equal to P4's, the
    // catchment's record byte-identical to P0's, nothing naming the
    // label back.
    let mine_census = census_lines(&doc);
    assert!(
        mine_census.iter().all(|l| !l.starts_with("AECC_FLOWPATH_LABEL")),
        "the rebuilt drawing holds zero AECC_FLOWPATH_LABEL records"
    );
    assert_eq!(mine_census, p4_census, "the rebuilt census equals the application's P4 census");
    assert_eq!(
        record_of(&doc, CATCHMENT),
        record_of(&DwgReader::from_file(cap.join(P0)).unwrap().read().unwrap(), CATCHMENT),
        "the catchment's record carries byte for bit"
    );
    assert!(naming(&doc, LABEL).is_empty(), "no entity of the rebuilt drawing names the deleted label");
    assert_eq!(naming(&p4, LABEL), naming(&doc, LABEL), "the application's P4 names the label back exactly as the rebuilt drawing does (nothing)");

    // The crate file, written to the folder FPUD_CAP_OUT names (the
    // system temp folder without it), re-read: the same shape after the
    // save.
    let out_dir = std::env::var_os("FPUD_CAP_OUT").map(PathBuf::from).unwrap_or_else(std::env::temp_dir);
    std::fs::create_dir_all(&out_dir).expect("the output folder is created");
    let out_path = out_dir.join("FPUD_remove.dwg");
    DwgWriter::write_to_file(&out_path, &doc).expect("the crate file writes");
    let back = DwgReader::from_file(&out_path).unwrap().read().unwrap();
    let back_census = census_lines(&back);
    assert!(
        back_census.iter().all(|l| !l.starts_with("AECC_FLOWPATH_LABEL")),
        "the crate file holds zero AECC_FLOWPATH_LABEL records after the save"
    );
    assert_eq!(back_census, p4_census, "the crate file's census equals the application's P4 census");

    // The writer's named refusals: a record of another class, and the
    // removed label again.
    let not_a_label = remove_flow_path_label(&mut doc, Handle::new(CATCHMENT));
    assert!(
        matches!(not_a_label, Err(acadrust::error::DxfError::Parse(_))),
        "a record of another class is refused by name, got {not_a_label:?}"
    );
    let gone = remove_flow_path_label(&mut doc, Handle::new(LABEL));
    assert!(
        matches!(gone, Err(acadrust::error::DxfError::Parse(_))),
        "the removed label is refused by name, got {gone:?}"
    );
}
