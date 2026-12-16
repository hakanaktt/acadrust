//! The captured text override and the captured chain (the appcheck8
//! capture's catchuseries stages).
//!
//! The override (`P1_catchu_1.dwg` → `P2_catchu_2.dwg`): opening P1 and
//! overriding the area label `0x2032`'s text with `AREA-X` — the
//! application's own edit (`catchu_P2_walk_after.txt`) — through
//! [`set_catchment_area_label_text_override`](acadrust::classes::civil::set_catchment_area_label_text_override)
//! leaves the edited record equal to the application's P2 record BIT
//! FOR BIT, except at the zones the application's save alone rewrites —
//! A0's classification of the transition (`out/a0/A0.md`,
//! `catchu_table.txt`: 16 merged groups, the label's preview image and
//! render state, which the writer does not render, plus the shifted
//! tail of the block insertion it does write). The test asserts every
//! differing bit lies in those named zones. The other label `0x2038`'s
//! record is byte-identical to P2's, the whole-file AECC census equals
//! the application's (`catchu_P2_census_after.txt`,
//! `CATCHU_CENSUS_FILE`; the comparison is skipped without it), and the
//! crate's re-read of its own file carries `AREA-X` — the stored text
//! with the NUL terminator the application stores.
//!
//! THE CHAIN (a second test): from `P1_catchu_1.dwg`, the application's
//! three edits in the application's order through the three writers —
//! the override on `0x2032` (`AREA-X`), the drag of `0x2038` to the
//! walked location, the flip of `0x2032` — leaves both labels' records
//! equal to the application's P4 records BIT FOR BIT, except at the
//! named zones of the transitions each label's edits span (the
//! override's zones for `0x2032`, the drag's for `0x2038`; the flip's
//! transition names none), with the census equal
//! (`catchu_P4_census_after.txt`).
//!
//! The stage files' md5s are verified against the capture's
//! `MANIFEST.md5` before anything is compared, so the tests fail
//! against an empty folder. Skipped without `CATCHU_CAP_DIR`.
use acadrust::classes::civil::{
    drag_catchment_area_label, flip_catchment_area_label, set_catchment_area_label_text_override, LabelValue,
};
use acadrust::entities::{EntityType, ExtendedEntityData};
use acadrust::io::dwg::security::md5;
use acadrust::io::dwg::{DwgReader, DwgWriter};
use acadrust::types::Handle;
use acadrust::CadDocument;
use std::collections::BTreeSet;
use std::path::PathBuf;

/// The edited label and the label the edits must not touch.
const LABEL: u64 = 0x2032;
const OTHER: u64 = 0x2038;
const P1: &str = "P1_catchu_1.dwg";
const P2: &str = "P2_catchu_2.dwg";
const P3: &str = "P3_catchu_3.dwg";
const P4: &str = "P4_catchu_4.dwg";
/// The application's overrides (`catchu_P2_walk_after.txt`).
const TEXT: &str = "AREA-X";
/// The walked location the application's drag carries
/// (`catchu_P3_walk_after.txt`, `LabelLocation`).
const LOCATION: [f64; 3] = [5175.394181323085, 3043.0895888411533, 0.0];
/// The stored base the dragged record keeps (`out/a0/A0.md`).
const BASE: [f64; 3] = [5165.394181323085, 3043.0895888411533, 0.0];

/// The zones A0's classification names for P1 → P2, the override
/// (`catchu_table.txt`, the 16 merged groups over the common bits).
const OVERRIDE_ZONES: [(usize, usize); 16] = [
    (192, 239),
    (257, 301),
    (1760, 1807),
    (1824, 1869),
    (1952, 1999),
    (2016, 2061),
    (2144, 2191),
    (2210, 2256),
    (2336, 2383),
    (2402, 2448),
    (2528, 2575),
    (2592, 2637),
    (3174, 3438),
    (3447, 3881),
    (3890, 3953),
    (3963, 4072),
];

/// The zones A0's classification names for P2 → P3, the drag
/// (`catchu_table.txt`, the 14 merged groups).
const DRAG_ZONES: [(usize, usize); 14] = [
    (195, 222),
    (234, 239),
    (1764, 1790),
    (1799, 1807),
    (1952, 1983),
    (1994, 2000),
    (2144, 2175),
    (2186, 2192),
    (2340, 2366),
    (2375, 2383),
    (2532, 2558),
    (2567, 2575),
    (3174, 3205),
    (3214, 4072),
];

fn md5_hex(b: &[u8]) -> String {
    md5(b).iter().map(|x| format!("{x:02x}")).collect()
}

/// The capture's stages, verified against the manifest before anything
/// is compared (an empty folder fails here).
fn check_manifest(cap: &PathBuf, names: &[&str]) {
    let manifest = std::fs::read_to_string(cap.join("MANIFEST.md5")).expect("the capture's manifest reads");
    for name in names {
        let got = md5_hex(&std::fs::read(cap.join(name)).expect("the stage reads"));
        let want = format!("  {name}");
        assert!(
            manifest.lines().any(|l| l.ends_with(&want) && l.starts_with(&got)),
            "{name}: md5 {got} is not the manifest's"
        );
    }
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

fn typed_of(doc: &CadDocument, handle: u64) -> acadrust::classes::civil::CatchmentAreaLabel {
    match doc.get_entity(Handle::new(handle)) {
        Some(EntityType::Extended(x)) => match &x.data {
            ExtendedEntityData::Arch(a) => a.catchment_area_label().expect("the label decodes"),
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
                ExtendedEntityData::Arch(a) => Some(format!("{} {:X}", a.dxf_name, x.common.handle.value())),
                _ => None,
            },
            _ => None,
        })
        .collect()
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

/// The differing bit offsets of `a` against `b` that lie outside
/// `zones` (equal lengths assumed).
fn unnamed_bits(a: &[u8], b: &[u8], zones: &[(usize, usize)]) -> Vec<usize> {
    differing_bits(a, b)
        .into_iter()
        .filter(|bit| !zones.iter().any(|(lo, hi)| bit >= lo && bit < hi))
        .collect()
}

/// The whole-file AECC census against the application's own census file
/// (`CATCHU_CENSUS_FILE`): equal exactly. Skipped without the variable.
fn check_census(doc: &CadDocument) {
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
    let mine_lines = census_lines(doc);
    let missing: Vec<_> = oracle_lines.difference(&mine_lines).collect();
    assert_eq!(missing, Vec::<&String>::new(), "the census oracle names lines the rebuilt file lacks");
    let extra: Vec<_> = mine_lines.difference(&oracle_lines).collect();
    assert_eq!(extra, Vec::<&String>::new(), "the rebuilt file carries census lines the application's does not");
}

/// Writes the crate file named `file` to the folder `CATCHU_CAP_OUT`
/// names (the system temp folder without it) and re-reads it.
fn write_and_reread(doc: &CadDocument, file: &str) -> CadDocument {
    let out_dir = std::env::var_os("CATCHU_CAP_OUT").map(PathBuf::from).unwrap_or_else(std::env::temp_dir);
    std::fs::create_dir_all(&out_dir).expect("the output folder is created");
    let out_path = out_dir.join(file);
    DwgWriter::write_to_file(&out_path, doc).expect("the crate file writes");
    DwgReader::from_file(&out_path).unwrap().read().unwrap()
}

#[test]
fn the_captured_text_override_rebuilds_the_application_s_record() {
    let Some(cap) = std::env::var_os("CATCHU_CAP_DIR").map(PathBuf::from) else {
        eprintln!("CATCHU_CAP_DIR unset: the captured-text-override proof is skipped");
        return;
    };
    check_manifest(&cap, &[P1, P2]);
    let p1 = DwgReader::from_file(cap.join(P1)).unwrap().read().unwrap();
    let p2 = DwgReader::from_file(cap.join(P2)).unwrap().read().unwrap();

    // The capture's own shape: both labels on both sides.
    for (doc, stage) in [(&p1, P1), (&p2, P2)] {
        for h in [LABEL, OTHER] {
            assert!(record_of(doc, h).is_some(), "{stage} carries label {h:X}");
        }
    }

    // The application's own edit through the writer.
    let mut doc = p1;
    set_catchment_area_label_text_override(&mut doc, Handle::new(LABEL), TEXT).expect("the writer overrides the text");

    // THE TARGET: the record equals the application's P2 record bit
    // for bit, except at A0's named zones.
    let mine = record_of(&doc, LABEL).expect("the rebuilt label's record");
    let theirs = record_of(&p2, LABEL).expect("P2's label record");
    assert_eq!(mine.len(), theirs.len(), "the record keeps the application's length (the +33 the override takes)");
    let unnamed = unnamed_bits(&mine, &theirs, &OVERRIDE_ZONES);
    assert_eq!(
        unnamed,
        Vec::<usize>::new(),
        "label {LABEL:X}: the record must equal P2's but for A0's named zones; bits outside the zones: {unnamed:?}"
    );

    // The other label's record: byte-identical to P2's (A0).
    assert_eq!(
        record_of(&doc, OTHER),
        record_of(&p2, OTHER),
        "label {OTHER:X}: the untouched record carries byte for bit"
    );

    // The crate file, re-read: the save carries the rebuilt record and
    // the typed read carries AREA-X — the stored text with its NUL.
    let back = write_and_reread(&doc, "CATCHU_text.dwg");
    assert_eq!(
        record_of(&back, LABEL),
        record_of(&doc, LABEL),
        "the crate file's record is the rebuilt record, carried through the save"
    );
    let back_typed = typed_of(&back, LABEL);
    let text = back_typed
        .overrides
        .iter()
        .flat_map(|o| &o.blocks)
        .flat_map(|b| &b.properties)
        .find_map(|p| match &p.value {
            LabelValue::Text(t) => Some(t.clone()),
            _ => None,
        })
        .expect("the override's text");
    assert_eq!(text, format!("{TEXT}\0"), "the stored text carries the NUL terminator the application stores");
    assert_eq!(
        back_typed.overrides,
        typed_of(&p2, LABEL).overrides,
        "the crate file's overrides equal the application's"
    );
    assert_eq!(
        record_of(&back, OTHER),
        record_of(&p2, OTHER),
        "the crate file keeps the other label byte for bit"
    );
    check_census(&back);
}

/// THE CHAIN: the application's three edits in the application's order
/// through the three writers leave both labels' records equal to the
/// application's P4 records but for the named zones.
#[test]
fn the_captured_chain_rebuilds_the_application_s_records() {
    let Some(cap) = std::env::var_os("CATCHU_CAP_DIR").map(PathBuf::from) else {
        eprintln!("CATCHU_CAP_DIR unset: the captured-chain proof is skipped");
        return;
    };
    check_manifest(&cap, &[P1, P2, P3, P4]);
    let p1 = DwgReader::from_file(cap.join(P1)).unwrap().read().unwrap();
    let p4 = DwgReader::from_file(cap.join(P4)).unwrap().read().unwrap();
    for (doc, stage) in [(&p1, P1), (&p4, P4)] {
        for h in [LABEL, OTHER] {
            assert!(record_of(doc, h).is_some(), "{stage} carries label {h:X}");
        }
    }

    // The application's edits, in the application's order.
    let mut doc = p1;
    set_catchment_area_label_text_override(&mut doc, Handle::new(LABEL), TEXT).expect("the override writes");
    drag_catchment_area_label(&mut doc, Handle::new(OTHER), LOCATION).expect("the drag writes");
    flip_catchment_area_label(&mut doc, Handle::new(LABEL), true).expect("the flip writes");

    // THE TARGET: both records equal the application's P4 records bit
    // for bit, except at the named zones of the transitions each
    // label's edits span.
    let mine = record_of(&doc, LABEL).expect("the rebuilt label's record");
    let theirs = record_of(&p4, LABEL).expect("P4's label record");
    assert_eq!(mine.len(), theirs.len(), "label {LABEL:X}: the record keeps the application's length");
    let unnamed = unnamed_bits(&mine, &theirs, &OVERRIDE_ZONES);
    assert_eq!(
        unnamed,
        Vec::<usize>::new(),
        "label {LABEL:X}: the chained record must equal P4's but for the named zones; bits outside the zones: {unnamed:?}"
    );
    let mine = record_of(&doc, OTHER).expect("the rebuilt label's record");
    let theirs = record_of(&p4, OTHER).expect("P4's label record");
    assert_eq!(mine.len(), theirs.len(), "label {OTHER:X}: the record keeps the application's length");
    let unnamed = unnamed_bits(&mine, &theirs, &DRAG_ZONES);
    assert_eq!(
        unnamed,
        Vec::<usize>::new(),
        "label {OTHER:X}: the chained record must equal P4's but for the named zones; bits outside the zones: {unnamed:?}"
    );

    // The crate file, re-read: the saves carry both records and the
    // typed reads equal the application's.
    let back = write_and_reread(&doc, "CATCHU_chain.dwg");
    assert_eq!(record_of(&back, LABEL), record_of(&doc, LABEL), "the flipped label carries through the save");
    assert_eq!(record_of(&back, OTHER), record_of(&doc, OTHER), "the dragged label carries through the save");
    assert_eq!(
        typed_of(&back, LABEL).overrides,
        typed_of(&p4, LABEL).overrides,
        "the crate file's overrides equal the application's"
    );
    assert_eq!(
        typed_of(&back, OTHER).overrides,
        typed_of(&p4, OTHER).overrides,
        "the crate file's overrides equal the application's"
    );
    check_census(&back);
}
