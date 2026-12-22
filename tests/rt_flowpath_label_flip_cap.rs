//! The captured flip (the fpud20 capture's guarded userclicks8 stages,
//! `P2_fpud20_2.dwg` → `P3_fpud20_3.dwg`): opening P2 and flipping the
//! flow path label `0x2031` through
//! [`flip_flow_path_label`](acadrust::classes::civil::create::flowpath_label::flip_flow_path_label)
//! — the application's own edit, `Flipped: false → true` (the cap19
//! stage reads, `parity_lanes/cap19/out/CMP19.txt` sections P2 and P3:
//! the flip's own stage pair; the stages accumulate, so P3 carries the
//! earlier stages' drag and restyle too) — leaves the edited record
//! equal to the application's P3 record BIT FOR BIT: the flip is the
//! label's own override block's new first property `{id 6, set C0 0C,
//! byte 1}` with the block's RC grown 8 → 16, and no stream, text,
//! settings, node or run bit moves. The crate's re-read of its own file
//! carries the property and the decoded record equals P3's.
//!
//! The brief's from-stage P0 is proven UNCAPTURED here by refusal: P3's
//! flip lives on the label the earlier stages dragged and restyled, so
//! no stage shows the flip of an untouched flow path label, and the
//! writer refuses P0's record by name (nothing written) instead of
//! inventing its form. The stage files' md5s are verified against the
//! capture's `MANIFEST.md5` before anything is compared, so the test
//! fails against an empty folder. Skipped without `FPUD_CAP_DIR`.
use acadrust::classes::civil::create::flip_flow_path_label;
use acadrust::entities::{EntityType, ExtendedEntityData};
use acadrust::io::dwg::security::md5;
use acadrust::io::dwg::{DwgReader, DwgWriter};
use acadrust::types::Handle;
use acadrust::CadDocument;
use std::collections::BTreeSet;
use std::path::PathBuf;

/// The flipped label, the capture's own handle.
const LABEL: u64 = 0x2031;
const P0: &str = "P0_fpud20_0.dwg";
const P2: &str = "P2_fpud20_2.dwg";
const P3: &str = "P3_fpud20_3.dwg";

fn md5_hex(b: &[u8]) -> String {
    md5(b).iter().map(|x| format!("{x:02x}")).collect()
}

fn record_of(doc: &CadDocument, handle: u64) -> Option<Vec<u8>> {
    match doc.get_entity(Handle::new(handle)) {
        Some(EntityType::Extended(x)) => match &x.data {
            ExtendedEntityData::Arch(a) => a.raw_dwg_data.clone(),
            _ => None,
        },
        _ => None,
    }
}

/// The label's decoded record and reference stream.
fn decoded_of(doc: &CadDocument, handle: u64) -> (acadrust::classes::civil::LabelGroupRecord, Vec<(u64, u8)>) {
    match doc.get_entity(Handle::new(handle)) {
        Some(EntityType::Extended(x)) => match &x.data {
            ExtendedEntityData::Arch(a) => {
                let (record, _, _) = a.label_group_record_at().expect("the label decodes");
                (record, a.typed_handles())
            }
            _ => panic!("label {handle:X}: not an architecture record"),
        },
        _ => panic!("label {handle:X}: missing"),
    }
}

/// The whole-file AECC census lines ("CLASS HANDLE"), as the
/// application's census files carry them.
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

#[test]
fn the_captured_flip_rebuilds_the_application_s_record() {
    let Some(cap) = std::env::var_os("FPUD_CAP_DIR").map(PathBuf::from) else {
        eprintln!("FPUD_CAP_DIR unset: the captured-flip proof is skipped");
        return;
    };
    let stage = |name: &str| cap.join(name);

    // The capture's stages, verified against the manifest before
    // anything is compared (an empty folder fails here).
    let manifest = std::fs::read_to_string(cap.join("MANIFEST.md5")).expect("the capture's manifest reads");
    for name in [P0, P2, P3] {
        let got = md5_hex(&std::fs::read(stage(name)).expect("the stage reads"));
        assert!(
            manifest.lines().any(|l| l.ends_with(name) && l.starts_with(&got)),
            "{name}: md5 {got} is not the manifest's"
        );
    }

    let p2 = DwgReader::from_file(stage(P2)).unwrap().read().unwrap();
    let p3 = DwgReader::from_file(stage(P3)).unwrap().read().unwrap();

    // The capture's own shape: the label on both sides.
    for (doc, name) in [(&p2, P2), (&p3, P3)] {
        assert!(record_of(doc, LABEL).is_some(), "{name} carries label {LABEL:X}");
    }

    // The application's own edit through the writer.
    let mut doc = p2;
    flip_flow_path_label(&mut doc, Handle::new(LABEL), true).expect("the writer flips the label");

    // THE TARGET: the record equals the application's P3 record bit for
    // bit — the flip's own transition names no unwritten zone.
    let mine = record_of(&doc, LABEL).expect("the rebuilt label's record");
    let theirs = record_of(&p3, LABEL).expect("P3's label record");
    assert_eq!(mine.len(), theirs.len(), "the record keeps the application's length");
    let differing = differing_bits(&mine, &theirs);
    assert_eq!(
        differing,
        Vec::<usize>::new(),
        "label {LABEL:X}: the record must equal P3's bit for bit; differing bits: {differing:?} — an unnamed difference"
    );

    // The rest of the drawing: byte-identical, and the census equal —
    // the flip moves nothing but the label's record.
    assert_eq!(census_lines(&doc), census_lines(&p3), "the model-space census carries");
    for line in census_lines(&doc) {
        let handle = u64::from_str_radix(line.split(' ').next_back().unwrap(), 16).unwrap();
        if handle == LABEL {
            continue;
        }
        assert_eq!(
            record_of(&doc, handle),
            record_of(&p3, handle),
            "entity {handle:X}: the untouched record carries byte for bit"
        );
    }

    // The crate file, written to the folder FPUD_CAP_OUT names (the
    // system temp folder without it), re-read: the flip property the
    // application walks as Flipped, the RC 16 form, and the record and
    // stream equal to the application's P3.
    let out_dir = std::env::var_os("FPUD_CAP_OUT").map(PathBuf::from).unwrap_or_else(std::env::temp_dir);
    std::fs::create_dir_all(&out_dir).expect("the output folder is created");
    let out_path = out_dir.join("FPUD_flip.dwg");
    DwgWriter::write_to_file(&out_path, &doc).expect("the crate file writes");
    let back = DwgReader::from_file(&out_path).unwrap().read().unwrap();
    let (back_record, back_refs) = decoded_of(&back, LABEL);
    let (theirs_record, theirs_refs) = decoded_of(&p3, LABEL);
    assert_eq!(back_record, theirs_record, "the crate file's decoded record equals P3's");
    assert_eq!(back_refs, theirs_refs, "the crate file's reference stream equals P3's");
    assert_eq!(record_of(&back, LABEL), Some(theirs), "the crate file's record equals P3's bit for bit after the save");
    let block = &back_record.labels[0].overrides[0].blocks[0];
    assert_eq!(block.rc, 16, "the block carries the grammar's RC 8 x property count for two properties");
    assert_eq!(
        block.properties.first().map(|p| (p.id, p.set, &p.value)),
        Some((6, 0x0CC0, &acadrust::classes::civil::LabelValue::Byte(1))),
        "the flip property is the block's first, {{id 6, set C0 0C, byte 1}}"
    );
}

/// THE BRIEF'S FROM-STAGE, PROVEN UNCAPTURED: opening P0 (the untouched
/// label — no override block) and flipping `0x2031` is refused by name,
/// nothing written; the captured flip form is the flip of the dragged
/// label's one block, and P3's record cannot be rebuilt from P0 (it
/// carries the earlier stages' drag and restyle — the cap19 reads'
/// sections P1 and P2). The writer invents no bit for a form no stage
/// shows.
#[test]
fn the_flip_of_the_untouched_label_is_refused_not_invented() {
    let Some(cap) = std::env::var_os("FPUD_CAP_DIR").map(PathBuf::from) else {
        eprintln!("FPUD_CAP_DIR unset: the captured-flip proof is skipped");
        return;
    };
    let manifest = std::fs::read_to_string(cap.join("MANIFEST.md5")).expect("the capture's manifest reads");
    let got = md5_hex(&std::fs::read(cap.join(P0)).expect("the stage reads"));
    assert!(
        manifest.lines().any(|l| l.ends_with(P0) && l.starts_with(&got)),
        "{P0}: md5 {got} is not the manifest's"
    );

    let mut doc = DwgReader::from_file(cap.join(P0)).unwrap().read().unwrap();
    let before = record_of(&doc, LABEL).expect("P0 carries the label");

    let refused = flip_flow_path_label(&mut doc, Handle::new(LABEL), true);
    assert!(
        matches!(refused, Err(acadrust::error::DxfError::Parse(_))),
        "the flip of an untouched flow path label is refused by name (no stage shows its form), got {refused:?}"
    );
    assert_eq!(record_of(&doc, LABEL), Some(before), "nothing was written");

    // clearing a flip and a second flip are refused too (the writer's
    // named refusals, over records the reader reads).
    let refused = flip_flow_path_label(&mut doc, Handle::new(LABEL), false);
    assert!(
        matches!(refused, Err(acadrust::error::DxfError::Parse(_))),
        "clearing the flip is refused by name, got {refused:?}"
    );
    let not_a_label = flip_flow_path_label(&mut doc, Handle::new(0x202F), true);
    assert!(
        matches!(not_a_label, Err(acadrust::error::DxfError::Parse(_))),
        "a record of another class is refused by name, got {not_a_label:?}"
    );
}

/// The record's differing bit offsets (equal lengths assumed; the
/// caller asserts the lengths first).
fn differing_bits(a: &[u8], b: &[u8]) -> Vec<usize> {
    let mut bits = Vec::new();
    for (i, (x, y)) in a.iter().zip(b.iter()).enumerate() {
        if x != y {
            let d = x ^ y;
            for j in 0..8 {
                if (d >> (7 - j)) & 1 == 1 {
                    bits.push(i * 8 + j);
                }
            }
        }
    }
    bits
}
