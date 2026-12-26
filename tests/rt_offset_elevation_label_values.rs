//! The captured values edit (the appcheck8-probe lane's oel series,
//! stages `P0_oel_0.dwg` → `P1_oel_1.dwg`): opening P0 and setting the
//! three labels' offset and elevation through
//! [`set_offset_elevation_label_values`](acadrust::classes::aec::civil::set_offset_elevation_label_values)
//! — label `0x1F61` to offset 2.0 / elevation 100.0, `0x1F67` to
//! 2.5 / 100.125 and `0x1F68` to -1.0 / 99.5, the application's own
//! walked numbers (`oel_P1_walk_after.txt`) — leaves each edited
//! record equal to the application's P1 record bit for bit BUT FOR the
//! zones the application's save rewrites besides the keys and the
//! writer does not write: the label's preview bitmap (record bits
//! 64..5632) and its residual run (bits 6552..6688), A1's
//! classification of the capture (the lane's
//! `out/u/A1_values_classes.txt`: the only bit-aligned copies of the
//! two values in a record are its two keys, the settings' doubles are
//! unchanged, the run and the preview are the application's own
//! rewrites). The test asserts every differing bit of the three
//! records lies in exactly those two zones — the keys carry bit for
//! bit — that the other nine of P0's twelve labels carry byte-identical
//! to P1's, and that the whole-file census equals the application's
//! (`oel_P1_census_after.txt`, `OEL_CENSUS_FILE`; the comparison is
//! skipped without it). The stage files' md5s are verified against the
//! capture's `MANIFEST.md5` before anything is compared, and the
//! rebuilt drawing is round-tripped through `OEL_WORK_DIR`. Skipped
//! without `OEL_CAP_DIR`.
#![cfg(feature = "civil")]
use acadrust::classes::aec::civil::set_offset_elevation_label_values;
use acadrust::entities::{EntityType, ExtendedEntityData};
use acadrust::io::dwg::security::md5;
use acadrust::io::dwg::DwgReader;
use acadrust::types::Handle;
use acadrust::CadDocument;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

/// The three edits, as the application's walk carries them after its
/// own edit (`oel_P1_walk_after.txt`): handle, offset, elevation.
const EDITS: [(u64, f64, f64); 3] = [(0x1F61, 2.0, 100.0), (0x1F67, 2.5, 100.125), (0x1F68, -1.0, 99.5)];

/// The zones of a label record the application's save rewrites
/// besides the two keys, and the writer does not write (A1's
/// classification): the preview bitmap's bits and the residual run's
/// bits of the 905-byte record.
const PREVIEW: (usize, usize) = (64, 5632);
const RUN: (usize, usize) = (6552, 6688);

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

/// Whether `bit` lies in a zone the writer does not write (the
/// preview's or the run's).
fn in_unwritten_zones(bit: usize) -> bool {
    (bit >= PREVIEW.0 && bit < PREVIEW.1) || (bit >= RUN.0 && bit < RUN.1)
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

/// The edited records against the application's: equal lengths, every
/// differing bit in the named unwritten zones (the keys bit for bit),
/// the differences the application's own rewrites.
fn check_record(mine: &[u8], theirs: &[u8], handle: u64) {
    assert_eq!(mine.len(), theirs.len(), "label {handle:X}: the record keeps its length");
    let bits = differing_bits(mine, theirs);
    assert!(!bits.is_empty(), "label {handle:X}: the application's save rewrites the preview and the run, the zones must differ");
    let outside: Vec<usize> = bits.iter().copied().filter(|b| !in_unwritten_zones(*b)).collect();
    assert_eq!(
        outside,
        Vec::<usize>::new(),
        "label {handle:X}: differing bits outside the preview ({:?}) and run ({:?}) zones: {outside:?} — an unnamed difference",
        (PREVIEW.0, PREVIEW.1),
        (RUN.0, RUN.1)
    );
}

#[test]
fn the_captured_values_edit_rebuilds_the_application_s_records() {
    let Some(cap) = std::env::var_os("OEL_CAP_DIR").map(PathBuf::from) else { return };
    let work = std::env::var_os("OEL_WORK_DIR").map(PathBuf::from).unwrap_or_else(std::env::temp_dir);
    let p0_path = cap.join("P0_oel_0.dwg");
    let p1_path = cap.join("P1_oel_1.dwg");

    // The capture's stages, verified against the manifest before
    // anything is compared.
    let manifest = std::fs::read_to_string(cap.join("MANIFEST.md5")).expect("the capture's manifest reads");
    for (name, path) in [("P0_oel_0.dwg", &p0_path), ("P1_oel_1.dwg", &p1_path)] {
        let want = format!("  {name}");
        let got = md5_hex(&std::fs::read(path).expect("the stage reads"));
        assert!(
            manifest.lines().any(|l| l.ends_with(&want) && l.starts_with(&got)),
            "{name}: md5 {got} is not the manifest's"
        );
    }

    let p0 = DwgReader::from_file(&p0_path).unwrap().read().unwrap();
    let p1 = DwgReader::from_file(&p1_path).unwrap().read().unwrap();

    // The capture's own shape: twelve labels on both sides, the three
    // edited ones present.
    assert_eq!(label_handles(&p0).len(), 12, "P0 carries twelve offset elevation labels");
    assert_eq!(label_handles(&p1).len(), 12, "P1 carries twelve offset elevation labels");
    for (h, _, _) in EDITS {
        assert!(label_handles(&p0).contains(&h), "P0 carries the edited label {h:X}");
        assert!(label_handles(&p1).contains(&h), "P1 carries the edited label {h:X}");
    }

    // The writer's three edits.
    let mut doc = p0;
    for (h, offset, elevation) in EDITS {
        set_offset_elevation_label_values(&mut doc, Handle::new(h), offset, elevation)
            .expect("the writer sets the values");
    }

    // The typed reads carry the walked numbers.
    for (h, offset, elevation) in EDITS {
        match aec_of(&doc, h) {
            Some(ExtendedEntityData::Civil(a)) => {
                let typed = a.offset_elevation_label().expect("the edited record decodes");
                assert_eq!(typed.offset, offset, "label {h:X}: the offset is the walked number");
                assert_eq!(typed.elevation, elevation, "label {h:X}: the elevation is the walked number");
            }
            _ => panic!("label {h:X}: the edited entity is a civil record"),
        }
    }

    // The edited records against the application's: differing only in
    // the preview and run zones — the keys carry bit for bit.
    for (h, _, _) in EDITS {
        let mine = record_of(&doc, h).expect("the rebuilt label's record");
        let theirs = record_of(&p1, h).expect("P1's label record");
        check_record(&mine, &theirs, h);
    }

    // The other nine labels carry byte-identical to P1's.
    let mine = label_handles(&doc);
    let theirs = label_handles(&p1);
    assert_eq!(mine, theirs, "the rebuilt label set is P1's");
    for h in &theirs {
        if EDITS.iter().any(|(e, _, _)| e == h) {
            continue;
        }
        assert_eq!(
            record_of(&doc, *h),
            record_of(&p1, *h),
            "label {h:X}: the untouched record carries byte for bit"
        );
    }

    // The model space count carries (674 on both sides; the values
    // edit adds and removes nothing).
    assert_eq!(doc.model_space_entities().count(), 674, "the rebuilt model space carries 674 entities");
    assert_eq!(p1.model_space_entities().count(), 674, "P1's model space carries 674 entities");

    // The round trip: the rebuilt drawing written to the work dir and
    // read back keeps the edits and the zones.
    let rt_path = work.join(format!("oel28_values_rt_{}.dwg", std::process::id()));
    acadrust::io::dwg::DwgWriter::write_to_file(&rt_path, &doc).expect("the round trip writes");
    let back = DwgReader::from_file(&rt_path).unwrap().read().unwrap();
    std::fs::remove_file(&rt_path).unwrap();
    assert_eq!(label_handles(&back), theirs, "the round trip keeps the label set");
    for (h, offset, elevation) in EDITS {
        match aec_of(&back, h) {
            Some(ExtendedEntityData::Civil(a)) => {
                let typed = a.offset_elevation_label().expect("the round-tripped record decodes");
                assert_eq!(typed.offset, offset, "label {h:X}: the offset survives the save");
                assert_eq!(typed.elevation, elevation, "label {h:X}: the elevation survives the save");
            }
            _ => panic!("label {h:X}: the round-tripped entity is a civil record"),
        }
        let mine = record_of(&back, h).expect("the round-tripped label's record");
        let theirs = record_of(&p1, h).expect("P1's label record");
        check_record(&mine, &theirs, h);
    }
    for h in &theirs {
        if EDITS.iter().any(|(e, _, _)| e == h) {
            continue;
        }
        assert_eq!(
            record_of(&back, *h),
            record_of(&p1, *h),
            "label {h:X}: the untouched record survives the save byte for bit"
        );
    }

    // The whole-file AECC census against the application's own census
    // file (`oel_P1_census_after.txt`, mounted at `OEL_CENSUS_FILE`):
    // equal exactly — the values edit renames, adds and removes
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
