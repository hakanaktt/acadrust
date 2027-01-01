//! The captured drag (the appcheck8 capture's catchuseries stages,
//! `P2_catchu_2.dwg` → `P3_catchu_3.dwg`): opening P2 and dragging the
//! area label `0x2038` to the application's own walked location
//! (5175.394181323085, 3043.0895888411533, 0; `catchu_P3_walk_after.txt`)
//! through
//! [`drag_catchment_area_label`](acadrust::classes::aec::civil::drag_catchment_area_label)
//! leaves the edited record equal to the application's P3 record BIT
//! FOR BIT, except at the zones the application's save alone rewrites —
//! A0's classification of the transition
//! (`out/a0/A0.md`, `catchu_table.txt`: 14 merged groups, the label's
//! preview image and render state, which the writer does not render,
//! plus the shifted tail of the block insertion it does write). The
//! test asserts every differing bit lies in those named zones. The
//! other label `0x2032`'s record is byte-identical to P3's (A0: the
//! other label's record is byte-identical in every transition), the
//! whole-file AECC census equals the application's
//! (`catchu_P3_census_after.txt`, `CATCHU_CENSUS_FILE`; the comparison
//! is skipped without it), and the crate's re-read of its own file
//! equals the application's walk: the stored block reads
//! `{id 2, set C0 0C, offset (10, 0, 0)}` — the walk's `DraggedOffset`,
//! the block's presence the walk's `Dragged` — and the walked
//! `LabelLocation` (the stored base plus the offset) equals the walk's
//! 5175.394181323085, 3043.0895888411533, 0. The stage files' md5s are
//! verified against the capture's `MANIFEST.md5` before anything is
//! compared, so the test fails against an empty folder. Skipped
//! without `CATCHU_CAP_DIR`.
#![cfg(feature = "civil")]
use acadrust::classes::aec::civil::{drag_catchment_area_label, LabelValue};
use acadrust::entities::{EntityType, ExtendedEntityData};
use acadrust::io::dwg::security::md5;
use acadrust::io::dwg::{DwgReader, DwgWriter};
use acadrust::types::Handle;
use acadrust::CadDocument;
use std::collections::BTreeSet;
use std::path::PathBuf;

/// The edit, as the application's walk carries it: the dragged label.
const LABEL: u64 = 0x2038;
/// The label the drag must not touch.
const OTHER: u64 = 0x2032;
const P2: &str = "P2_catchu_2.dwg";
const P3: &str = "P3_catchu_3.dwg";
/// The walked location the application's drag carries
/// (`catchu_P3_walk_after.txt`, `LabelLocation`).
const LOCATION: [f64; 3] = [5175.394181323085, 3043.0895888411533, 0.0];
/// The stored base the record keeps (the class run's doubles;
/// `out/a0/A0.md`).
const BASE: [f64; 3] = [5165.394181323085, 3043.0895888411533, 0.0];

/// The zones A0's classification names for P2 → P3 (`catchu_table.txt`,
/// the 14 merged groups over the common bits): the preview image and
/// render state the application's save rewrites and the shifted tail of
/// the block insertion. A differing bit outside these is an unnamed
/// difference.
const ZONES: [(usize, usize); 14] = [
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

#[test]
fn the_captured_drag_rebuilds_the_application_s_record() {
    let Some(cap) = std::env::var_os("CATCHU_CAP_DIR").map(PathBuf::from) else {
        eprintln!("CATCHU_CAP_DIR unset: the captured-drag proof is skipped");
        return;
    };
    let p2_path = cap.join(P2);
    let p3_path = cap.join(P3);

    // The capture's stages, verified against the manifest before
    // anything is compared (an empty folder fails here).
    let manifest = std::fs::read_to_string(cap.join("MANIFEST.md5")).expect("the capture's manifest reads");
    for (name, path) in [(P2, &p2_path), (P3, &p3_path)] {
        let want = format!("  {name}");
        let got = md5_hex(&std::fs::read(path).expect("the stage reads"));
        assert!(
            manifest.lines().any(|l| l.ends_with(&want) && l.starts_with(&got)),
            "{name}: md5 {got} is not the manifest's"
        );
    }

    let p2 = DwgReader::from_file(&p2_path).unwrap().read().unwrap();
    let p3 = DwgReader::from_file(&p3_path).unwrap().read().unwrap();

    // The capture's own shape: both labels on both sides.
    for (doc, stage) in [(&p2, P2), (&p3, P3)] {
        for h in [LABEL, OTHER] {
            assert!(record_of(doc, h).is_some(), "{stage} carries label {h:X}");
        }
    }

    // The application's own edit through the writer.
    let mut doc = p2;
    drag_catchment_area_label(&mut doc, Handle::new(LABEL), LOCATION).expect("the writer drags the label");

    // THE TARGET: the record equals the application's P3 record bit
    // for bit, except at A0's named zones.
    let mine = record_of(&doc, LABEL).expect("the rebuilt label's record");
    let theirs = record_of(&p3, LABEL).expect("P3's label record");
    assert_eq!(mine.len(), theirs.len(), "the record keeps the application's length");
    let differing = differing_bits(&mine, &theirs);
    let unnamed: Vec<usize> = differing
        .into_iter()
        .filter(|b| !ZONES.iter().any(|(lo, hi)| b >= lo && b < hi))
        .collect();
    assert_eq!(
        unnamed,
        Vec::<usize>::new(),
        "label {LABEL:X}: the record must equal P3's but for A0's named zones; bits outside the zones: {unnamed:?}"
    );

    // The other label's record: byte-identical to P3's (A0).
    assert_eq!(
        record_of(&doc, OTHER),
        record_of(&p3, OTHER),
        "label {OTHER:X}: the untouched record carries byte for bit"
    );

    // The crate file, written to the folder CATCHU_CAP_OUT names (the
    // system temp folder without it), re-read: the save carries the
    // rebuilt record, and the typed read equals the application's walk.
    let out_dir = std::env::var_os("CATCHU_CAP_OUT").map(PathBuf::from).unwrap_or_else(std::env::temp_dir);
    std::fs::create_dir_all(&out_dir).expect("the output folder is created");
    let out_path = out_dir.join("CATCHU_drag.dwg");
    DwgWriter::write_to_file(&out_path, &doc).expect("the crate file writes");
    let back = DwgReader::from_file(&out_path).unwrap().read().unwrap();
    assert_eq!(
        record_of(&back, LABEL),
        record_of(&doc, LABEL),
        "the crate file's record is the rebuilt record, carried through the save"
    );
    let back_typed = typed_of(&back, LABEL);
    let block = back_typed
        .overrides
        .iter()
        .flat_map(|o| &o.blocks)
        .find(|b| b.properties.iter().any(|p| p.id == 2))
        .expect("the drag block is present");
    assert_eq!(
        block.properties.iter().find(|p| p.id == 2).map(|p| &p.value),
        Some(&LabelValue::Offset([10.0, 0.0, 0.0])),
        "the block reads the walk's DraggedOffset (10, 0, 0)"
    );
    assert_eq!(
        back_typed.overrides,
        typed_of(&p3, LABEL).overrides,
        "the crate file's overrides equal the application's"
    );
    // The walked state: LabelLocation = the stored base + the offset
    // the block stores, and the block's presence is the walk's Dragged.
    let Some(LabelValue::Offset(offset)) = block.properties.iter().find(|p| p.id == 2).map(|p| &p.value) else {
        panic!("the drag block's offset");
    };
    let walked = [BASE[0] + offset[0], BASE[1] + offset[1], BASE[2] + offset[2]];
    assert_eq!(
        walked.map(f64::to_bits),
        LOCATION.map(f64::to_bits),
        "the walked location equals the walk's LabelLocation"
    );
    assert_eq!(
        record_of(&back, OTHER),
        record_of(&p3, OTHER),
        "the crate file keeps the other label byte for bit"
    );

    // The whole-file AECC census against the application's own census
    // file (`catchu_P3_census_after.txt`, mounted at
    // `CATCHU_CENSUS_FILE`): equal exactly — the drag adds, renames and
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
