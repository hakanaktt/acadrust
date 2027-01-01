//! The captured style edit (the appcheck8-probe lane's oel series,
//! stages `P1_oel_1.dwg` → `P2_oel_2.dwg`): opening P1 and setting the
//! label `0x1F69`'s style through
//! [`set_offset_elevation_label_style`](acadrust::classes::aec::civil::set_offset_elevation_label_style)
//! — from the walked current style `0x9E0` to the walked style `0x17F`
//! (`oel_P1_walk_after.txt`'s `StyleId=9E0` on the label and
//! `oel_P2_walk_after.txt`'s `StyleId=17F`, the only label the
//! application's style edit touches) — leaves the edited record equal
//! to the application's P2 record bit for bit BUT FOR the zone the
//! application's save rewrites besides the style and the writer does
//! not write: the label's preview bitmap (record bits 64..5632). The
//! style reference itself — the hard-pointer entry the walked record's
//! stream stores at bits 7147..7171 — carries bit for bit, as do the
//! record's keys, settings and residual run (the style edit changes
//! none of them), and the other eleven of P1's twelve labels carry
//! byte-identical to P2's. The whole-file census equals the
//! application's (`oel_P2_census_after.txt`, `OEL_CENSUS_FILE`; the
//! comparison is skipped without it). The stage files' md5s are
//! verified against the capture's `MANIFEST.md5` before anything is
//! compared, and the rebuilt drawing is round-tripped through
//! `OEL_WORK_DIR`. Skipped without `OEL_CAP_DIR`.
#![cfg(feature = "civil")]
use acadrust::classes::aec::civil::set_offset_elevation_label_style;
use acadrust::entities::{EntityType, ExtendedEntityData};
use acadrust::io::dwg::security::md5;
use acadrust::io::dwg::DwgReader;
use acadrust::types::Handle;
use acadrust::CadDocument;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

/// The edit, as the application's walks carry it: the label and its
/// walked style after the edit (`oel_P2_walk_after.txt`); the walked
/// current style (`oel_P1_walk_after.txt`'s `StyleId=9E0`) is the
/// value the record's fourth reference carries — the place the
/// writer rewrites — never a lookup key.
const LABEL: u64 = 0x1F69;
const STYLE: u64 = 0x17F;

/// The zone of the 905-byte record the application's save rewrites
/// besides the style, and the writer does not write: the preview
/// bitmap's bits.
const PREVIEW: (usize, usize) = (64, 5632);

/// The record's style reference: the hard-pointer entry the walked
/// record's handle stream stores at these bits (the walk of the
/// capture's own reader).
const ENTRY: (usize, usize) = (7147, 7171);

fn md5_hex(b: &[u8]) -> String {
    md5(b).iter().map(|x| format!("{x:02x}")).collect()
}

fn aec_of(doc: &CadDocument, handle: u64) -> Option<&ExtendedEntityData> {
    match doc.get_entity(Handle::new(handle)) {
        Some(EntityType::Extended(x)) => Some(&x.data),
        _ => None,
    }
}

/// The handle's raw record bytes (entities).
fn record_of(doc: &CadDocument, handle: u64) -> Option<Vec<u8>> {
    match aec_of(doc, handle) {
        Some(ExtendedEntityData::Civil(a)) => a.raw_dwg_data.clone(),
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

/// The record's differing bit offsets (equal lengths assumed; the
/// callers assert the lengths first).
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

/// The edited record against the application's: equal lengths, every
/// differing bit in the named preview zone (the style entry, the keys,
/// the settings and the run carry bit for bit), the differences the
/// application's own rewrite.
fn check_record(mine: &[u8], theirs: &[u8], handle: u64) {
    assert_eq!(mine.len(), theirs.len(), "label {handle:X}: the record keeps its length");
    let bits = differing_bits(mine, theirs);
    assert!(!bits.is_empty(), "label {handle:X}: the application's save rewrites the preview, the zone must differ");
    let outside: Vec<usize> = bits
        .iter()
        .copied()
        .filter(|b| !(*b >= PREVIEW.0 && *b < PREVIEW.1))
        .collect();
    assert_eq!(
        outside,
        Vec::<usize>::new(),
        "label {handle:X}: differing bits outside the preview ({:?}) zone: {outside:?} — an unnamed difference",
        (PREVIEW.0, PREVIEW.1)
    );
    let entry_equal = ENTRY.1 <= mine.len() * 8
        && (0..ENTRY.1 - ENTRY.0).all(|i| {
            let at = ENTRY.0 + i;
            (mine[at / 8] >> (7 - at % 8)) & 1 == (theirs[at / 8] >> (7 - at % 8)) & 1
        });
    assert!(
        entry_equal,
        "label {handle:X}: the style reference (record bits {ENTRY:?}) does not carry bit for bit"
    );
}

#[test]
fn the_captured_style_edit_rebuilds_the_application_s_record() {
    let Some(cap) = std::env::var_os("OEL_CAP_DIR").map(PathBuf::from) else { return };
    let work = std::env::var_os("OEL_WORK_DIR").map(PathBuf::from).unwrap_or_else(std::env::temp_dir);
    let p1_path = cap.join("P1_oel_1.dwg");
    let p2_path = cap.join("P2_oel_2.dwg");

    // The capture's stages, verified against the manifest before
    // anything is compared.
    let manifest = std::fs::read_to_string(cap.join("MANIFEST.md5")).expect("the capture's manifest reads");
    for (name, path) in [("P1_oel_1.dwg", &p1_path), ("P2_oel_2.dwg", &p2_path)] {
        let want = format!("  {name}");
        let got = md5_hex(&std::fs::read(path).expect("the stage reads"));
        assert!(
            manifest.lines().any(|l| l.ends_with(&want) && l.starts_with(&got)),
            "{name}: md5 {got} is not the manifest's"
        );
    }

    let p1 = DwgReader::from_file(&p1_path).unwrap().read().unwrap();
    let p2 = DwgReader::from_file(&p2_path).unwrap().read().unwrap();

    // The capture's own shape: twelve labels on both sides, the edited
    // one present.
    assert_eq!(label_handles(&p1).len(), 12, "P1 carries twelve offset elevation labels");
    assert_eq!(label_handles(&p2).len(), 12, "P2 carries twelve offset elevation labels");
    assert!(label_handles(&p1).contains(&LABEL), "P1 carries the edited label {LABEL:X}");
    assert!(label_handles(&p2).contains(&LABEL), "P2 carries the edited label {LABEL:X}");

    // The writer's edit: the walked current style to the walked style.
    let mut doc = p1;
    set_offset_elevation_label_style(&mut doc, Handle::new(LABEL), Handle::new(STYLE))
        .expect("the writer sets the style");

    // The edited record against the application's: differing only in
    // the preview zone — the style entry carries bit for bit.
    let mine = record_of(&doc, LABEL).expect("the rebuilt label's record");
    let theirs = record_of(&p2, LABEL).expect("P2's label record");
    check_record(&mine, &theirs, LABEL);

    // The other eleven labels carry byte-identical to P2's.
    let rebuilt = label_handles(&doc);
    let edited = label_handles(&p2);
    assert_eq!(rebuilt, edited, "the rebuilt label set is P2's");
    for h in &edited {
        if *h == LABEL {
            continue;
        }
        assert_eq!(
            record_of(&doc, *h),
            record_of(&p2, *h),
            "label {h:X}: the untouched record carries byte for bit"
        );
    }

    // The model space count carries (674 on both sides; the style edit
    // adds and removes nothing).
    assert_eq!(doc.model_space_entities().count(), 674, "the rebuilt model space carries 674 entities");
    assert_eq!(p2.model_space_entities().count(), 674, "P2's model space carries 674 entities");

    // The round trip: the rebuilt drawing written to the work dir and
    // read back keeps the edit and the zones.
    let rt_path = work.join(format!("oel28_style_rt_{}.dwg", std::process::id()));
    acadrust::io::dwg::DwgWriter::write_to_file(&rt_path, &doc).expect("the round trip writes");
    let back = DwgReader::from_file(&rt_path).unwrap().read().unwrap();
    std::fs::remove_file(&rt_path).unwrap();
    assert_eq!(label_handles(&back), edited, "the round trip keeps the label set");
    let mine = record_of(&back, LABEL).expect("the round-tripped label's record");
    let theirs = record_of(&p2, LABEL).expect("P2's label record");
    check_record(&mine, &theirs, LABEL);
    for h in &edited {
        if *h == LABEL {
            continue;
        }
        assert_eq!(
            record_of(&back, *h),
            record_of(&p2, *h),
            "label {h:X}: the untouched record survives the save byte for bit"
        );
    }

    // The whole-file AECC census against the application's own census
    // file (`oel_P2_census_after.txt`, mounted at `OEL_CENSUS_FILE`):
    // equal exactly — the style edit renames, adds and removes
    // nothing.
    let Some(census_path) = std::env::var_os("OEL_CENSUS_FILE").map(PathBuf::from) else {
        eprintln!("OEL_CENSUS_FILE unset: the census-file comparison is skipped");
        return;
    };
    let (oracle_lines, oracle_ms) = oracle(&census_path);
    assert_eq!(oracle_ms, 674, "the census oracle's model space count");
    let mine_lines = census_lines(&back);
    let missing: Vec<_> = oracle_lines.difference(&mine_lines).collect();
    assert_eq!(missing, Vec::<&String>::new(), "the census oracle names lines the rebuilt file lacks");
    let extra: Vec<_> = mine_lines.difference(&oracle_lines).collect();
    assert_eq!(extra, Vec::<&String>::new(), "the rebuilt file carries census lines the application's does not");
}
