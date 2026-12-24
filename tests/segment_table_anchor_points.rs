//! The parcel segment table's anchor-point reader tests (the parcelstyle4
//! move captures; capture-gated — no capture byte ships in the tree).
#![cfg(feature = "civil")]

use acadrust::entities::extended_entity::ExtendedEntityData;
use acadrust::entities::EntityType;
use acadrust::DwgReader;

fn table_at(path: &str, handle: u64) -> Option<[(f64, f64); 2]> {
    let doc = DwgReader::from_file(path).unwrap().read().unwrap();
    for e in doc.entities() {
        if let EntityType::Extended(x) = e {
            if let ExtendedEntityData::Civil(a) = &x.data {
                if x.common.handle.value() == handle {
                    return a.segment_table_anchor_points();
                }
            }
        }
    }
    None
}

/// The pristine pair-form anchors (Labels-5a's area table 0x5658 —
/// also the five corpus copies' and the appcheck8 stages' identical
/// values; the lbpack15 derivation: the Y slots are raw 64-bit LE
/// doubles at 256/1760 after the 66-bit X BDs at 190/1694).
const PRISTINE_PAIR: [(f64, f64); 2] = [
    (299564.9384258249, 54414.99214830525),
    (299564.83842582494, 54414.892148305255),
];

/// The pristine sibling's anchors (0x565B, the style-less table of the
/// same pair — unmoved by the area table's move).
const PRISTINE_SIBLING: [(f64, f64); 2] = [
    (299710.65271153924, 54434.30167211478),
    (299710.55271153926, 54434.20167211478),
];

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-9
}

fn same(a: &[(f64, f64); 2], b: &[(f64, f64); 2]) -> bool {
    a.iter().zip(b).all(|((x1, y1), (x2, y2))| close(*x1, *x2) && close(*y1, *y2))
}

/// The move captures (PARCELSTYLE4_CAP_DIR): the application's table
/// move displaces BOTH mapped anchor pairs by the exact move vector —
/// the member table (Survey-5b's 0x3B49, moved +10/+5) and the pair
/// form's area table (Labels-5a's 0x5658, moved +10/+5) — while the
/// unmoved sibling (0x565B) reads identical. The pristine pair form
/// (Labels-5a) reads its recorded anchors, and the moved record the
/// same anchors displaced. Skipped without the captures.
#[test]
fn the_table_anchors_read_and_move_like_the_application_s() {
    let Some(cap) = std::env::var_os("PARCELSTYLE4_CAP_DIR").map(std::path::PathBuf::from) else {
        println!("PARCELSTYLE4_CAP_DIR not set — nothing to replay");
        return;
    };
    let tm = table_at(cap.join("TM.dwg").to_str().unwrap(), 0x3B49).expect("member table reads");
    let base = table_at(
        "/mnt/c/Program Files/Autodesk/AutoCAD 2027/C3D/Help/Civil Tutorials/Drawings/Survey-5b.dwg",
        0x3B49,
    )
    .expect("pristine member table reads");
    assert!((tm[0].0 - base[0].0 - 10.0).abs() < 1e-9, "anchor 1 X moves by +10: {tm:?} vs {base:?}");
    assert!((tm[0].1 - base[0].1 - 5.0).abs() < 1e-9, "anchor 1 Y moves by +5");
    assert!((tm[1].0 - base[1].0 - 10.0).abs() < 1e-9, "anchor 2 X moves by +10");
    assert!((tm[1].1 - base[1].1 - 5.0).abs() < 1e-9, "anchor 2 Y moves by +5");

    // the pair form (the Labels-* "area table") reads its Y slots the
    // same way: the pristine record (Labels-5a, whose bytes the moved
    // TM2.bak capture carries too) reads the recorded anchors and the
    // moved record (TM2.dwg) the same anchors displaced by the exact
    // move vector — the Y slots are raw 64-bit LE doubles at 256/1760,
    // no form word of their own (the reader once read the X's exponent
    // bits as the Y's BD form word and refused every X whose exponent
    // bits 4–5 are not `00`; the derivation's move pair pins the slots)
    let pristine = table_at(
        "/mnt/c/Program Files/Autodesk/AutoCAD 2027/C3D/Help/Civil Tutorials/Drawings/Labels-5a.dwg",
        0x5658,
    )
    .expect("the pristine pair form reads");
    assert!(same(&pristine, &PRISTINE_PAIR), "the pristine pair anchors: {pristine:?}");
    let pristine_sibling = table_at(
        "/mnt/c/Program Files/Autodesk/AutoCAD 2027/C3D/Help/Civil Tutorials/Drawings/Labels-5a.dwg",
        0x565B,
    )
    .expect("the pristine sibling reads");
    assert!(same(&pristine_sibling, &PRISTINE_SIBLING), "the pristine sibling anchors: {pristine_sibling:?}");
    let moved = table_at(cap.join("TM2.dwg").to_str().unwrap(), 0x5658).expect("the moved pair form reads");
    assert!(
        same(&moved, &[(PRISTINE_PAIR[0].0 + 10.0, PRISTINE_PAIR[0].1 + 5.0), (PRISTINE_PAIR[1].0 + 10.0, PRISTINE_PAIR[1].1 + 5.0)]),
        "the moved pair anchors: {moved:?}"
    );
    // the unmoved sibling reads identical across the move (the capture's
    // before-stage TM2.bak and after-stage TM2.dwg alike)
    let sibling_before = table_at(cap.join("TM2.bak").to_str().unwrap(), 0x565B).expect("the sibling reads before");
    let sibling_after = table_at(cap.join("TM2.dwg").to_str().unwrap(), 0x565B).expect("the sibling reads after");
    assert!(same(&sibling_before, &sibling_after), "the unmoved sibling stands: {sibling_before:?} vs {sibling_after:?}");
    assert!(same(&sibling_after, &PRISTINE_SIBLING), "the sibling anchors: {sibling_after:?}");
}

/// The segtable stages (SEGTABLE_CAP_DIR, the folder's `MANIFEST.md5`
/// digests verified before anything reads): every stage's pair-form
/// area table and sibling read the pristine anchors — the application's
/// P-rounds stand the tables' anchor slots (their records' differing
/// bytes lie outside the anchor slots). The derivation's five corpus
/// copies carry the same values (Labels-5a asserted above). Skipped
/// without the stages.
#[test]
fn the_segtable_stages_read_the_pristine_anchors() {
    let Some(dir) = std::env::var_os("SEGTABLE_CAP_DIR").map(std::path::PathBuf::from) else {
        println!("SEGTABLE_CAP_DIR not set — nothing to replay");
        return;
    };
    // the stages' digests, before anything reads them
    let manifest = std::fs::read_to_string(dir.join("MANIFEST.md5"))
        .expect("the stage folder's MANIFEST.md5");
    let stages = ["P0_segtable_0.dwg", "P1_segtable_1.dwg", "P2_segtable_2.dwg", "P3_segtable_3.dwg"];
    for name in stages {
        let recorded = manifest
            .lines()
            .find_map(|line| {
                // the manifest line: `<digest>  <name>` (md5sum order)
                let mut it = line.split_whitespace();
                let digest = it.next();
                (it.next() == Some(name)).then_some(digest).flatten()
            })
            .unwrap_or_else(|| panic!("{name}: no manifest entry"));
        let bytes = std::fs::read(dir.join(name)).expect("the stage file reads");
        let digest: String = acadrust::io::dwg::security::md5(&bytes).iter().map(|b| format!("{b:02x}")).collect();
        assert_eq!(digest, recorded, "{name}: the stage's digest differs from the manifest");
    }
    for name in stages {
        let path = dir.join(name).to_str().unwrap().to_string();
        let pair = table_at(&path, 0x5658).unwrap_or_else(|| panic!("{name}: the area table reads"));
        assert!(same(&pair, &PRISTINE_PAIR), "{name}: the pair anchors: {pair:?}");
        // P3 erases the sibling (the stage's one table is the pair form)
        if let Some(sibling) = table_at(&path, 0x565B) {
            assert!(same(&sibling, &PRISTINE_SIBLING), "{name}: the sibling anchors: {sibling:?}");
        } else {
            assert_eq!(name, "P3_segtable_3.dwg", "{name}: the sibling reads or P3 erased it");
        }
    }
}
