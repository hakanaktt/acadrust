//! The captured stored-label create (the labelcap1 capture's guarded
//! LB34c3 stages, `LB34c3_create_1.dwg` → `LB34c3_create_2.dwg`, the
//! application's add of a section view grade label group whose record
//! stores the app-saved stages' five stored labels — the write the
//! create writer refused before this capture): opening stage 1 and
//! adding the group through
//! [`add_section_grade_break_label_group`](acadrust::classes::aec::civil::create::add_section_grade_break_label_group)
//! — the model's pre-existing stored-label group `0x268C`'s fields over
//! `0x268C`'s own section, style and view — writes the group's mapped
//! record equal to the application's added group `0x26B6` BIT FOR BIT
//! (the header, the five keyed labels — the byte key's value stored
//! first —, the settings, the 61-bit class run, the close) and its
//! fifteen-slot reference stream likewise, and the create moves nothing
//! else in the model. The written group reads back by its fields.
//!
//! THE RESIDUE, named: the application's stored-label group carries
//! zones around its record that no reader of this crate maps and this
//! writer does not write — before the record, per stored label, an
//! unmapped text block (per-label GUID urns, doubles and the class's
//! UTF-16 text `AeccDbSectionGradeBreakLabeling (AeccLand130)`; the
//! stage's raw is 687 bytes with the record's range at bits
//! 2853..4604). The corpus's label-less groups carry none of it: their
//! class bodies equal the record alone, which is why the label-less
//! rebuilds compare byte for byte over the whole body. The written
//! group's raw is therefore shorter than the application's; the parity
//! this lane proves is the record the reader reads. Closing the
//! residue means mapping the per-label Urn zone first.
//!
//! The stage files' md5s are verified against the capture's
//! `MANIFEST.md5` before anything is compared, so the test fails
//! against an empty folder. Skipped without `LB34_CAP_DIR`; with
//! `LB34_CAP_OUT` the crate file is staged write-once as
//! `LB34c3_crate_create.dwg` and re-read.
#![cfg(feature = "civil")]

use acadrust::classes::ToolsetEntity;
use acadrust::classes::aec::civil::create::add_section_grade_break_label_group;
use acadrust::entities::{EntityType, ExtendedEntityData};
use acadrust::io::dwg::security::md5;
use acadrust::io::dwg::{DwgReader, DwgWriter};
use acadrust::types::Handle;
use acadrust::CadDocument;
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

/// The model's pre-existing stored-label group and the application's
/// added one, the capture's own handles.
const MODEL: u64 = 0x268C;
const ADDED: u64 = 0x26B6;
const STAGE1: &str = "LB34c3_create_1.dwg";
const STAGE2: &str = "LB34c3_create_2.dwg";

fn md5_hex(b: &[u8]) -> String {
    md5(b).iter().map(|x| format!("{x:02x}")).collect()
}

fn aec_of(doc: &CadDocument, handle: u64) -> Option<ToolsetEntity> {
    match doc.get_entity(Handle::new(handle)) {
        Some(EntityType::Extended(x)) => match &x.data {
            ExtendedEntityData::Civil(a) => Some(a.clone()),
            _ => None,
        },
        _ => None,
    }
}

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

fn class_census(doc: &CadDocument) -> BTreeMap<String, usize> {
    let mut c = BTreeMap::new();
    for line in census_lines(doc) {
        let dxf = line.split(' ').next().unwrap().to_string();
        *c.entry(dxf).or_default() += 1;
    }
    c
}

#[test]
fn the_captured_stored_label_create_rebuilds_the_application_s_group() {
    let Some(cap) = std::env::var_os("LB34_CAP_DIR").map(PathBuf::from) else {
        eprintln!("LB34_CAP_DIR unset: the captured stored-label create proof is skipped");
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
    let stage1_raw = stage1.clone();

    // The model's pre-existing stored-label group: the create's source
    // fields, section, style and view.
    let model = aec_of(&stage1, MODEL).expect("stage 1 carries the model's stored-label group");
    assert_eq!(model.dxf_name, "AECC_SECTION_GRADEBREAK_LABEL_GROUP");
    let group = model.section_grade_break_group().expect("the stored-label group decodes");
    assert_eq!(group.labels.len(), 5, "the app-saved form stores five labels");
    let model_refs: Vec<(u64, u8)> = model.typed_handles().iter().map(|r| (r.0, r.1)).collect();
    assert_eq!(model_refs.len(), 15, "the stored-label form's fifteen reference slots");
    let section = Handle::new(model_refs[2].0);
    let style = Handle::new(model_refs[3].0);
    let view = Handle::new(model_refs[4].0);

    // The application's added group, the comparison side.
    let added = aec_of(&stage2, ADDED).expect("stage 2 carries the application's added group");
    assert_eq!(added.dxf_name, "AECC_SECTION_GRADEBREAK_LABEL_GROUP");

    // The application's own edit through the writer.
    let mut doc = stage1;
    let h = add_section_grade_break_label_group(&mut doc, view, section, style, None, &group)
        .expect("the writer adds the stored-label group");

    // THE TARGET: the written group's mapped record — the range the
    // reader reads — equals the application's bit for bit, and the
    // reference stream is its fifteen slots.
    let mine = aec_of(&doc, h.value()).expect("the written group is in the model");
    let (my_rec, my_start, my_end) = mine.label_group_record_at().expect("the written group's record decodes");
    let (app_rec, app_start, app_end) = added.label_group_record_at().expect("the added group's record decodes");
    assert_eq!((app_start, app_end), (2853, 4604), "the application record's pinned range");
    assert_eq!(app_rec.encoded().len(), (app_end - app_start).div_ceil(8), "the record's bytes are its bits padded");
    assert_eq!(my_rec, app_rec, "the written record must equal the application's 0x{ADDED:X} field for field");
    // Both records re-encode bit for bit over their own class bodies
    // (so the model equality is a bit equality).
    for (rec, raw, start, end) in
        [(my_rec.clone(), mine.raw_dwg_data.clone().unwrap(), my_start, my_end), (app_rec.clone(), added.raw_dwg_data.clone().unwrap(), app_start, app_end)]
    {
        let out = rec.encoded();
        assert!((0..end - start).all(|i| (out[i / 8] >> (7 - i % 8)) & 1 == (raw[(start + i) / 8] >> (7 - (start + i) % 8)) & 1));
    }
    let mine_refs: Vec<(u64, u8)> = mine.typed_handles().iter().map(|r| (r.0, r.1)).collect();
    let added_refs: Vec<(u64, u8)> = added.typed_handles().iter().map(|r| (r.0, r.1)).collect();
    assert_eq!(mine_refs, added_refs, "the written group's reference stream");

    // THE RESIDUE, named: the application's raw is the longer one, its
    // record sits inside unmapped zones, and the zone before the record
    // carries the class's UTF-16 text. The written raw does not carry
    // them (the crate writes the record and its handle stream).
    let my_len = mine.raw_dwg_data.as_ref().map(|r| r.len()).unwrap_or(0);
    let app_len = added.raw_dwg_data.as_ref().map(|r| r.len()).unwrap_or(0);
    assert_eq!((app_len, app_start), (687, 2853), "the application's raw carries the unmapped zone");
    assert!(my_len < app_len, "the written raw ({my_len}) is shorter than the application's ({app_len})");
    let text: Vec<u8> = "AeccDbSectionGradeBreakLabeling"
        .encode_utf16()
        .flat_map(|u| [u as u8, (u >> 8) as u8])
        .collect();
    let app_raw = added.raw_dwg_data.as_deref().unwrap();
    assert!(
        app_raw.windows(text.len()).any(|w| w == text),
        "the application's unmapped zone carries the class's UTF-16 text"
    );
    assert!(
        !mine.raw_dwg_data.as_deref().unwrap().windows(text.len()).any(|w| w == text),
        "the written raw carries no unmapped text zone"
    );

    // The create moved nothing else: every pre-existing entity carries
    // stage 1's record, and the class census is stage 2's.
    for e in doc.entities() {
        if let EntityType::Extended(x) = e {
            if x.common.handle.value() == h.value() {
                continue;
            }
            let before = aec_of(&stage1_raw, x.common.handle.value())
                .unwrap_or_else(|| panic!("entity {:X} vanished", x.common.handle.value()));
            let mine_raw = match &x.data {
                ExtendedEntityData::Civil(a) => a.raw_dwg_data.clone(),
                _ => panic!("entity {:X}: not an architecture record", x.common.handle.value()),
            };
            assert_eq!(
                mine_raw,
                before.raw_dwg_data,
                "entity {:X}: the create moved a pre-existing record",
                x.common.handle.value()
            );
        }
    }
    assert_eq!(class_census(&doc), class_census(&stage2), "the class census is stage 2's");

    // The written group reads back by its fields.
    assert_eq!(mine.section_grade_break_group(), Some(group), "the written group's fields");

    // The staged output: the crate file, write-once, re-read.
    if let Some(out) = std::env::var_os("LB34_CAP_OUT").map(PathBuf::from) {
        std::fs::create_dir_all(&out).expect("the staging folder is made");
        let path = out.join("LB34c3_crate_create.dwg");
        assert!(!path.exists(), "the staged output exists — the staging is write-once");
        DwgWriter::write_to_file(&path, &doc).expect("the crate file is written");
        let back = DwgReader::from_file(&path).unwrap().read().unwrap();
        let written = aec_of(&back, h.value()).expect("the staged file carries the written group");
        let (staged_rec, _, _) = written.label_group_record_at().expect("the staged record decodes");
        assert_eq!(staged_rec, app_rec, "the staged file's record equals the application's field for field");
    }
}
