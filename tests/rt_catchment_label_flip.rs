//! The captured flip (the appcheck8 capture's catchuseries stages,
//! `P3_catchu_3.dwg` → `P4_catchu_4.dwg`): opening P3 and flipping the
//! area label `0x2032` through
//! [`flip_catchment_area_label`](acadrust::classes::aec::civil::flip_catchment_area_label)
//! — the application's own edit, `Flipped: false → true`
//! (`catchu_P4_change.txt`) — leaves the edited record equal to the
//! application's P4 record BIT FOR BIT. A0's classification of the
//! transition (`out/a0/A0.md`, `catchu_summary.txt`: shifted 7, flag 1,
//! other 0) names no unwritten zone for this transition, so the target
//! is full bit-for-bit equality and any differing bit at all is an
//! unnamed difference. The other label `0x2038`'s record is
//! byte-identical to P4's (A0: the other label's record is
//! byte-identical in every transition), the whole-file AECC census
//! equals the application's (`catchu_P4_census_after.txt`,
//! `CATCHU_CENSUS_FILE`; the comparison is skipped without it), and
//! the crate's re-read of its own file carries the flag A0 names: the
//! flip block `{id 6, set C0 0C, byte 1}` the application walks as
//! `Flipped = true`. The stage files' md5s are verified against the
//! capture's `MANIFEST.md5` before anything is compared, so the test
//! fails against an empty folder. Skipped without `CATCHU_CAP_DIR`.
#![cfg(feature = "civil")]
use acadrust::classes::aec::civil::flip_catchment_area_label;
use acadrust::entities::{EntityType, ExtendedEntityData};
use acadrust::io::dwg::security::md5;
use acadrust::io::dwg::{DwgReader, DwgWriter};
use acadrust::types::Handle;
use acadrust::CadDocument;
use std::collections::BTreeSet;
use std::path::PathBuf;

/// The edit, as the application's walk carries it: the flipped label.
const LABEL: u64 = 0x2032;
/// The label the flip must not touch.
const OTHER: u64 = 0x2038;
const P3: &str = "P3_catchu_3.dwg";
const P4: &str = "P4_catchu_4.dwg";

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

fn typed_of(doc: &CadDocument, handle: u64) -> acadrust::classes::aec::civil::CatchmentAreaLabel {
    match doc.get_entity(Handle::new(handle)) {
        Some(EntityType::Extended(x)) => match &x.data {
            ExtendedEntityData::Civil(a) => a.catchment_area_label().expect("the label decodes"),
            _ => panic!("label {handle:X}: not an architecture record"),
        },
        _ => panic!("label {handle:X}: missing"),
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

#[test]
fn the_captured_flip_rebuilds_the_application_s_record() {
    let Some(cap) = std::env::var_os("CATCHU_CAP_DIR").map(PathBuf::from) else {
        eprintln!("CATCHU_CAP_DIR unset: the captured-flip proof is skipped");
        return;
    };
    let p3_path = cap.join(P3);
    let p4_path = cap.join(P4);

    // The capture's stages, verified against the manifest before
    // anything is compared (an empty folder fails here).
    let manifest = std::fs::read_to_string(cap.join("MANIFEST.md5")).expect("the capture's manifest reads");
    for (name, path) in [(P3, &p3_path), (P4, &p4_path)] {
        let want = format!("  {name}");
        let got = md5_hex(&std::fs::read(path).expect("the stage reads"));
        assert!(
            manifest.lines().any(|l| l.ends_with(&want) && l.starts_with(&got)),
            "{name}: md5 {got} is not the manifest's"
        );
    }

    let p3 = DwgReader::from_file(&p3_path).unwrap().read().unwrap();
    let p4 = DwgReader::from_file(&p4_path).unwrap().read().unwrap();

    // The capture's own shape: both labels on both sides.
    for (doc, stage) in [(&p3, P3), (&p4, P4)] {
        for h in [LABEL, OTHER] {
            assert!(record_of(doc, h).is_some(), "{stage} carries label {h:X}");
        }
    }

    // The application's own edit through the writer.
    let mut doc = p3;
    flip_catchment_area_label(&mut doc, Handle::new(LABEL), true).expect("the writer flips the label");

    // THE TARGET: the record equals the application's P4 record bit
    // for bit (A0 names no unwritten zone for this transition).
    let mine = record_of(&doc, LABEL).expect("the rebuilt label's record");
    let theirs = record_of(&p4, LABEL).expect("P4's label record");
    assert_eq!(mine.len(), theirs.len(), "the record keeps the application's length");
    let differing: Vec<usize> = differing_bits(&mine, &theirs);
    assert_eq!(
        differing,
        Vec::<usize>::new(),
        "label {LABEL:X}: the record must equal P4's bit for bit; differing bits: {differing:?} — an unnamed difference"
    );

    // The other label's record: byte-identical to P4's (A0).
    assert_eq!(
        record_of(&doc, OTHER),
        record_of(&p4, OTHER),
        "label {OTHER:X}: the untouched record carries byte for bit"
    );

    // The crate file, written to the folder CATCHU_CAP_OUT names (the
    // system temp folder without it), re-read: the flip block A0 names
    // — the flag the application walks as Flipped — and the typed read
    // equal to the application's.
    let out_dir = std::env::var_os("CATCHU_CAP_OUT").map(PathBuf::from).unwrap_or_else(std::env::temp_dir);
    std::fs::create_dir_all(&out_dir).expect("the output folder is created");
    let out_path = out_dir.join("CATCHU_flip.dwg");
    DwgWriter::write_to_file(&out_path, &doc).expect("the crate file writes");
    let back = DwgReader::from_file(&out_path).unwrap().read().unwrap();
    let back_typed = typed_of(&back, LABEL);
    let flip_block = back_typed
        .overrides
        .iter()
        .flat_map(|o| &o.blocks)
        .find(|b| b.properties.iter().any(|p| p.id == 6))
        .expect("the flip block is present");
    assert_eq!(
        flip_block.properties.iter().find(|p| p.id == 6).map(|p| &p.value),
        Some(&acadrust::classes::aec::civil::LabelValue::Byte(1)),
        "the flip block carries byte 1"
    );
    assert_eq!(
        typed_of(&back, LABEL).overrides,
        typed_of(&p4, LABEL).overrides,
        "the crate file's overrides equal the application's"
    );
    assert_eq!(
        record_of(&back, LABEL),
        record_of(&p4, LABEL),
        "the crate file's record equals P4's bit for bit after the save"
    );
    assert_eq!(
        record_of(&back, OTHER),
        record_of(&p4, OTHER),
        "the crate file keeps the other label byte for bit"
    );

    // The whole-file AECC census against the application's own census
    // file (`catchu_P4_census_after.txt`, mounted at
    // `CATCHU_CENSUS_FILE`): equal exactly — the flip adds, renames and
    // removes nothing.
    let Some(census_path) = std::env::var_os("CATCHU_CENSUS_FILE").map(PathBuf::from) else {
        eprintln!("CATCHU_CENSUS_FILE unset: the census-file comparison is skipped");
        return;
    };
    let oracle_text = std::fs::read_to_string(&census_path).expect("the census oracle reads");
    let mut oracle_lines = BTreeSet::new();
    let mut model_space = 0usize;
    for line in oracle_text.lines() {
        if line.starts_with("AECC_") {
            oracle_lines.insert(line.to_string());
        } else if let Some(rest) = line.strip_prefix("LAYOUT *Model_Space entities ") {
            model_space = rest.trim().parse().expect("the census's model space count parses");
        }
    }
    assert_eq!(model_space, 22, "the census oracle's model space count");
    let mine_lines = census_lines(&back);
    let missing: Vec<_> = oracle_lines.difference(&mine_lines).collect();
    assert_eq!(missing, Vec::<&String>::new(), "the census oracle names lines the rebuilt file lacks");
    let extra: Vec<_> = mine_lines.difference(&oracle_lines).collect();
    assert_eq!(extra, Vec::<&String>::new(), "the rebuilt file carries census lines the application's does not");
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
