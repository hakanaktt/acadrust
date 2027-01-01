//! Proof tests on the application's own stages: the alignment label-group
//! rows 3, 4, 6, 7 and 8 of the alggroups lane — the erase and the restyle
//! the application recorded in the `LN_ln<row>_<n>` stage series and the
//! `almingeo` series of the same capture (Civil 3D 2027), replayed through
//! this crate's own writers (`remove_alignment_label_group`,
//! `set_alignment_label_group`).
//!
//! The three-column equality every test asserts (the harness of
//! `rt_alignment_label_groups_cap.rs`, this file's form): for a transition
//! T → A (the application's before- and after-stage) and C (T with the
//! crate's operation applied),
//!   1. the operated records: the typed read (every field) and the
//!      reference list of C's record equal A's counterpart's — the same
//!      handle for an edit, gone on both sides for an erase;
//!   2. every other record of the label-group classes and their labels
//!      in C equals A's byte for byte; where it does not, the SAME
//!      difference must stand in the application's own pair (A against
//!      T) — the application's save-time behavior — and C keeps T's
//!      bytes there;
//!   3. the AECC handle sets of C and A differ by the application's save
//!      churn only;
//!   4. the whole-file AECC census equals the after-stage's, the churn
//!      aside.
//!
//! The stage folder is gated by the environment variable `AOG_CAP_DIR`
//! (the `appcheck3` capture folder): every test returns early when the
//! variable is unset, and every entry of the folder's `MANIFEST.md5` is
//! verified before anything reads a stage — with the variable naming an
//! empty folder, every test fails.
#![cfg(feature = "civil")]

use acadrust::classes::aec::civil::create::{
    add_alignment_label_group, add_alignment_label_group_with_raw_run, add_alignment_label_group_with_record,
    remove_alignment_label_group, set_alignment_label_group, AlignmentGroupLabel, AlignmentLabelGroup,
    AlignmentLabelGroupKind, AlignmentLabelGroupUpdate, AlignmentUpdateLabel, LabelKeyValue,
};
use acadrust::classes::aec::civil::{KeyValue, LabelGroupLabel, LabelGroupRecord};
use acadrust::entities::{EntityType, ExtendedEntityData};
use acadrust::io::dwg::{DwgReader, DwgWriter};
use acadrust::types::Handle;
use acadrust::CadDocument;
use std::collections::{BTreeMap, HashMap};
use std::fmt::Write as _;
use std::path::PathBuf;

/// The label-group classes and their label classes (the records rule 2
/// byte-compares).
const FAMILY: [&str; 18] = [
    "AECC_ALIGNMENT_STATION_LABEL_GROUP",
    "AECC_ALIGNMENT_MINOR_STATION_LABEL_GROUP",
    "AECC_ALIGNMENT_GEOMPOINT_LABEL_GROUP",
    "AECC_VALIGNMENT_STATION_LABEL_GROUP",
    "AECC_VALIGNMENT_MINOR_STATION_LABEL_GROUP",
    "AECC_VALIGNMENT_HAGEOMPOINT_LABEL_GROUP",
    "AECC_VALIGNMENT_CRESTCURVE_LABEL_GROUP",
    "AECC_VALIGNMENT_SAGCURVE_LABEL_GROUP",
    "AECC_ALIGNMENT_SPIRAL_LABEL",
    "AECC_ALIGNMENT_PI_LABEL",
    "AECC_ALIGNMENT_INDEXED_PI_LABEL",
    "AECC_ALIGNMENT_TANGENT_LABEL",
    "AECC_ALIGNMENT_CURVE_LABEL",
    "AECC_ALIGNMENT_STAEQU_LABEL_GROUP",
    "AECC_ALIGNMENT_DESIGNSPEED_LABEL_GROUP",
    "AECC_ALIGNMENT_SUPERELEVATION_LABEL_GROUP",
    "AECC_ALIGNMENT_VAGEOMPOINT_LABELING",
    "AECC_ALIGNMENT_CANT_LABEL_GROUP",
];

// ---- the manifest gate ----
// ---- the manifest gate ----

/// MD5 (RFC 1321), inline: the crate carries no md5 dependency and this
/// file adds none. Verified against `md5sum`'s digests at first use.
fn md5(bytes: &[u8]) -> [u8; 16] {
    const S: [u32; 64] = [
        7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22, 5, 9, 14, 20, 5, 9, 14, 20, 5, 9, 14, 20, 5, 9,
        14, 20, 4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23, 6, 10, 15, 21, 6, 10, 15, 21, 6, 10, 15,
        21, 6, 10, 15, 21,
    ];
    const K: [u32; 64] = [
        0xd76a_a478, 0xe8c7_b756, 0x2420_70db, 0xc1bd_ceee, 0xf57c_0faf, 0x4787_c62a, 0xa830_4613, 0xfd46_9501,
        0x6980_98d8, 0x8b44_f7af, 0xffff_5bb1, 0x895c_d7be, 0x6b90_1122, 0xfd98_7193, 0xa679_438e, 0x49b4_0821,
        0xf61e_2562, 0xc040_b340, 0x265e_5a51, 0xe9b6_c7aa, 0xd62f_105d, 0x0244_1453, 0xd8a1_e681, 0xe7d3_fbc8,
        0x21e1_cde6, 0xc337_07d6, 0xf4d5_0d87, 0x455a_14ed, 0xa9e3_e905, 0xfcef_a3f8, 0x676f_02d9, 0x8d2a_4c8a,
        0xfffa_3942, 0x8771_f681, 0x6d9d_6122, 0xfde5_380c, 0xa4be_ea44, 0x4bde_cfa9, 0xf6bb_4b60, 0xbebf_bc70,
        0x289b_7ec6, 0xeaa1_27fa, 0xd4ef_3085, 0x0488_1d05, 0xd9d4_d039, 0xe6db_99e5, 0x1fa2_7cf8, 0xc4ac_5665,
        0xf429_2244, 0x432a_ff97, 0xab94_23a7, 0xfc93_a039, 0x655b_59c3, 0x8f0c_cc92, 0xffef_f47d, 0x8584_5dd1,
        0x6fa8_7e4f, 0xfe2c_e6e0, 0xa301_4314, 0x4e08_11a1, 0xf753_7e82, 0xbd3a_f235, 0x2ad7_d2bb, 0xeb86_d391,
    ];
    let bit_len = (bytes.len() as u64).wrapping_mul(8);
    let mut msg = Vec::with_capacity(bytes.len() + 72);
    msg.extend_from_slice(bytes);
    msg.push(0x80);
    while msg.len() % 64 != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bit_len.to_le_bytes());
    let (mut a0, mut b0, mut c0, mut d0) = (0x6745_2301u32, 0xefcd_ab89, 0x98ba_dcfe, 0x1032_5476);
    for chunk in msg.as_chunks::<64>().0 {
        let mut m = [0u32; 16];
        for (i, w) in m.iter_mut().enumerate() {
            *w = u32::from_le_bytes([chunk[4 * i], chunk[4 * i + 1], chunk[4 * i + 2], chunk[4 * i + 3]]);
        }
        let (mut a, mut b, mut c, mut d) = (a0, b0, c0, d0);
        for i in 0..64 {
            let (f, g): (u32, usize) = match i / 16 {
                0 => ((b & c) | (!b & d), i),
                1 => ((d & b) | (!d & c), (5 * i + 1) % 16),
                2 => (b ^ c ^ d, (3 * i + 5) % 16),
                _ => (c ^ (b | !d), (7 * i) % 16),
            };
            let f = f.wrapping_add(a).wrapping_add(K[i]).wrapping_add(m[g]);
            a = d;
            d = c;
            c = b;
            b = b.wrapping_add(f.rotate_left(S[i]));
        }
        a0 = a0.wrapping_add(a);
        b0 = b0.wrapping_add(b);
        c0 = c0.wrapping_add(c);
        d0 = d0.wrapping_add(d);
    }
    let mut out = [0u8; 16];
    out[0..4].copy_from_slice(&a0.to_le_bytes());
    out[4..8].copy_from_slice(&b0.to_le_bytes());
    out[8..12].copy_from_slice(&c0.to_le_bytes());
    out[12..16].copy_from_slice(&d0.to_le_bytes());
    out
}

/// The digest as the manifest spells it (lowercase hex).
fn md5_hex(bytes: &[u8]) -> String {
    md5(bytes).iter().map(|b| format!("{b:02x}")).collect()
}

/// The stage folder; `None` without `AOG_CAP_DIR` (the gate's early ok).
fn cap_dir() -> Option<PathBuf> {
    std::env::var_os("AOG_CAP_DIR").map(PathBuf::from)
}

/// The writable folder (`AOG_WORK_DIR` — a copy of the capture; the
/// guarded folder is read only); the system temporary folder without it.
fn work_dir() -> PathBuf {
    std::env::var_os("AOG_WORK_DIR").map(PathBuf::from).unwrap_or_else(std::env::temp_dir)
}

/// Verifies EVERY entry of the folder's `MANIFEST.md5` (the capture's
/// 136-line manifest) — before anything reads a stage. A missing
/// manifest or file, or a differing digest, is the failure (the folder's
/// capture is the oracle; a test that reads other bytes proves nothing).
fn check_manifest(dir: &std::path::Path) {
    let manifest_path = dir.join("MANIFEST.md5");
    let manifest = std::fs::read_to_string(&manifest_path)
        .unwrap_or_else(|e| panic!("{}: no MANIFEST.md5 to verify the stages against: {e}", manifest_path.display()));
    let mut checked = 0usize;
    for line in manifest.lines() {
        let mut it = line.split_whitespace();
        let (Some(digest), Some(file)) = (it.next(), it.next()) else { continue };
        let bytes = std::fs::read(dir.join(file)).unwrap_or_else(|e| panic!("{file}: unreadable: {e}"));
        assert_eq!(
            md5_hex(&bytes),
            digest,
            "{file}: the stage's md5 differs from the manifest's — the capture is the oracle"
        );
        checked += 1;
    }
    assert!(checked > 0, "{}: the manifest holds no entries", manifest_path.display());
}

/// Opens one manifest-verified stage.
fn open_stage(dir: &std::path::Path, name: &str) -> CadDocument {
    DwgReader::from_file(dir.join(name))
        .unwrap_or_else(|e| panic!("{name}: {e}"))
        .read()
        .unwrap_or_else(|e| panic!("{name}: parse: {e}"))
}

/// Saves C as a real DWG (the proof is the round trip through the file)
/// and re-opens it; every comparison below runs on the saved bytes.
fn save_and_reopen(doc: &CadDocument, tag: &str) -> CadDocument {
    let path = work_dir().join(format!("aog_c_{tag}_{}.dwg", std::process::id()));
    DwgWriter::write_to_file(&path, doc).unwrap_or_else(|e| panic!("{tag}: write failed: {e}"));
    DwgReader::from_file(&path)
        .unwrap_or_else(|e| panic!("{tag}: reopen: {e}"))
        .read()
        .unwrap_or_else(|e| panic!("{tag}: reopen parse: {e}"))
}

// ---- the column helpers (the compare example's port) ----

fn arch(doc: &CadDocument, handle: u64) -> Option<acadrust::classes::ToolsetEntity> {
    doc.entities().find_map(|e| match e {
        EntityType::Extended(x) if x.common.handle.value() == handle => match &x.data {
            ExtendedEntityData::Civil(a) => Some(a.clone()),
            _ => None,
        },
        _ => None,
    })
}

fn record_at(doc: &CadDocument, handle: u64) -> Option<LabelGroupRecord> {
    match arch(doc, handle) {
        Some(a) => a.label_group_record_at().map(|(r, _, _)| r),
        None => None,
    }
}

fn layer_of(doc: &CadDocument, handle: u64) -> String {
    doc.entities()
        .find_map(|e| match e {
            EntityType::Extended(x) if x.common.handle.value() == handle => Some(x.common.layer.clone()),
            _ => None,
        })
        .unwrap_or_else(|| panic!("{handle:#x}: no entity for the layer"))
}

/// Every AECC entity's handle → class (rules 3 and 4's sets).
fn aecc_handles(doc: &CadDocument) -> BTreeMap<u64, String> {
    doc.entities()
        .filter_map(|e| match e {
            EntityType::Extended(x) => match &x.data {
                ExtendedEntityData::Civil(a) if a.dxf_name.starts_with("AECC_") => {
                    Some((x.common.handle.value(), a.dxf_name.clone()))
                }
                _ => None,
            },
            _ => None,
        })
        .collect()
}

/// The whole-file AECC census (rule 4).
fn census_of(doc: &CadDocument) -> BTreeMap<String, usize> {
    let mut census: BTreeMap<String, usize> = BTreeMap::new();
    for e in doc.entities() {
        if let EntityType::Extended(x) = e {
            if let ExtendedEntityData::Civil(a) = &x.data {
                if a.dxf_name.starts_with("AECC_") {
                    *census.entry(a.dxf_name.clone()).or_default() += 1;
                }
            }
        }
    }
    census
}

/// One family column: the class and the raw stream bytes, per handle
/// (rule 2's columns).
struct FamilyRec {
    dxf: String,
    raw: Vec<u8>,
}

fn family_map(doc: &CadDocument) -> BTreeMap<u64, FamilyRec> {
    let mut map = BTreeMap::new();
    for e in doc.entities() {
        let EntityType::Extended(x) = e else { continue };
        let ExtendedEntityData::Civil(a) = &x.data else { continue };
        if !FAMILY.contains(&a.dxf_name.as_str()) {
            continue;
        }
        let raw = a.raw_dwg_data.clone().unwrap_or_else(|| panic!("{:#x}: no raw stream", x.common.handle.value()));
        map.insert(x.common.handle.value(), FamilyRec { dxf: a.dxf_name.clone(), raw });
    }
    map
}

/// The first bit the two raw streams differ at (the panic's evidence).
fn first_diff_bit(x: &[u8], y: &[u8]) -> String {
    let n = x.len().min(y.len());
    for i in 0..n * 8 {
        let bx = (x[i / 8] >> (7 - i % 8)) & 1;
        let by = (y[i / 8] >> (7 - i % 8)) & 1;
        if bx != by {
            return format!("bit {i} (0x{:X}:{})", i / 8, 7 - i % 8);
        }
    }
    format!("length {} vs {}", x.len(), y.len())
}

/// The three-column rule, asserted. `pairs` are (application handle,
/// crate handle) for the operated records — creations paired by creation
/// order, edits at the same handle, erases absent on both sides;
/// `unpaired_added` names the application's own additions that have NO
/// crate counterpart (the named gaps, asserted present in A and absent
/// in C).
fn assert_stage_pair(
    c: &CadDocument,
    a: &CadDocument,
    t: &CadDocument,
    pairs: &[(u64, u64)],
    unpaired_added: &[u64],
    what: &str,
) {
    assert_stage_others(c, a, t, pairs, unpaired_added, what);
    assert_stage_operated(c, a, pairs, what);
}

/// The pair rules over every object BESIDE the operated records: rules
/// 2, 3 and 4, unchanged. The restyle test takes these alone — its
/// operated record carries the application's named key-order rewrite
/// (asserted in the test itself); every other test takes them through
/// [`assert_stage_pair`], which adds the operated records' rule 1.
fn assert_stage_others(
    c: &CadDocument,
    a: &CadDocument,
    t: &CadDocument,
    pairs: &[(u64, u64)],
    unpaired_added: &[u64],
    what: &str,
) {
    assert_stage_census_and_sets(c, a, t, pairs, unpaired_added, what);
    assert_stage_family(c, a, t, pairs, what);
}

/// Rules 4 and 3 — the whole-file AECC census and the AECC handle sets.
fn assert_stage_census_and_sets(
    c: &CadDocument,
    a: &CadDocument,
    t: &CadDocument,
    pairs: &[(u64, u64)],
    unpaired_added: &[u64],
    what: &str,
) {
    // Rule 4 — the whole-file AECC census equals the after-stage's,
    // the named gaps aside (each `unpaired_added` handle is one record
    // of its class the crate must not hold).
    let (cen_c, cen_a, ha) = (census_of(c), census_of(a), aecc_handles(a));
    let mut gap_classes: BTreeMap<String, usize> = BTreeMap::new();
    for &uh in unpaired_added {
        if let Some(dxf) = ha.get(&uh) {
            *gap_classes.entry(dxf.clone()).or_default() += 1;
        }
    }
    let mut diff = String::new();
    for k in cen_a.keys().chain(cen_c.keys()).collect::<std::collections::BTreeSet<_>>() {
        let expected_a = cen_a.get(k).map(|n| n - gap_classes.get(k).copied().unwrap_or(0));
        if expected_a != cen_c.get(k).copied() {
            #[expect(clippy::let_underscore_must_use, reason = "writing to a `String` cannot fail")]
            let _ = write!(diff, " {}={:?} vs {:?}", k.trim_start_matches("AECC_"), cen_c.get(k), expected_a);
        }
    }
    assert!(diff.is_empty(), "{what}: the AECC census differs (C vs A):{diff}");

    // Rule 3 — the AECC handle sets differ by the application's own save
    // churn only.
    let (ha, hc, ht) = (aecc_handles(a), aecc_handles(c), aecc_handles(t));
    let pruned_a: Vec<u64> = ht.keys().copied().filter(|h| !ha.contains_key(h)).collect();
    let pruned_c: Vec<u64> = ht.keys().copied().filter(|h| !hc.contains_key(h)).collect();
    assert_eq!(pruned_a, pruned_c, "{what}: the pruned handles differ (C vs A)");
    let added_a: Vec<u64> = ha.keys().copied().filter(|h| !ht.contains_key(h)).collect();
    let added_c: Vec<u64> = hc.keys().copied().filter(|h| !ht.contains_key(h)).collect();
    for &uh in unpaired_added {
        assert!(
            added_a.contains(&uh),
            "{what}: named gap handle {uh:#x} is not among the application's additions"
        );
        assert!(!added_c.contains(&uh) && !hc.contains_key(&uh), "{what}: {uh:#x} must have no crate counterpart");
    }
    let paired_added = added_a.len() - unpaired_added.len();
    assert_eq!(
        paired_added,
        added_c.len(),
        "{what}: the additions' counts differ (C has [{}], A has [{}])",
        added_c.iter().map(|h| format!("{h:#x}")).collect::<Vec<_>>().join(","),
        added_a.iter().map(|h| format!("{h:#x}")).collect::<Vec<_>>().join(",")
    );
    for &ah in &added_a {
        if unpaired_added.contains(&ah) {
            continue;
        }
        assert!(
            pairs.iter().any(|&(x, _)| x == ah),
            "{what}: the application's addition {ah:#x} ({}) has no crate counterpart in the pairs",
            ha.get(&ah).map(String::as_str).unwrap_or("?")
        );
    }
    for &ch in &added_c {
        assert!(
            pairs.iter().any(|&(_, x)| x == ch),
            "{what}: the crate's addition {ch:#x} ({}) is not in the pairs",
            hc.get(&ch).map(String::as_str).unwrap_or("?")
        );
    }

}

/// Rule 1 — the operated records: the typed read (every field), the
/// reference list (positions equal; a position may name the paired
/// counterpart of the application's own created object), the layer
/// and the stations.
fn assert_stage_operated(c: &CadDocument, a: &CadDocument, pairs: &[(u64, u64)], what: &str) {
    let sub: HashMap<u64, u64> = pairs.iter().copied().collect();
    for &(ah, ch) in pairs {
        let (ea, ec) = (arch(a, ah), arch(c, ch));
        match (ea, ec) {
            (None, None) => {} // the erase: the record is gone on both sides
            (Some(ea), Some(ec)) => {
                assert_eq!(ea.dxf_name, ec.dxf_name, "{what}: {ah:#x} <-> {ch:#x}: the class differs");
                let la = layer_of(a, ah);
                let lc = layer_of(c, ch);
                assert_eq!(la, lc, "{what}: {ah:#x} <-> {ch:#x}: the layer differs");
                let (ra, rc) = (
                    ea.label_group_record_at().map(|(r, _, _)| r),
                    ec.label_group_record_at().map(|(r, _, _)| r),
                );
                match (ra, rc) {
                    (Some(ra), Some(rc)) => assert_eq!(ra, rc, "{what}: {ah:#x} <-> {ch:#x}: the typed record differs"),
                    (None, None) => {}
                    (None, Some(_)) => panic!("{what}: {ah:#x} <-> {ch:#x}: only the crate's record decodes"),
                    (Some(_), None) => panic!("{what}: {ah:#x} <-> {ch:#x}: only the application's record decodes"),
                }
                assert_eq!(
                    ea.label_stations(),
                    ec.label_stations(),
                    "{what}: {ah:#x} <-> {ch:#x}: the stations differ"
                );
                let (va, vc) = (ea.typed_handles(), ec.typed_handles());
                assert_eq!(va.len(), vc.len(), "{what}: {ah:#x} <-> {ch:#x}: the reference lists' lengths differ");
                for (i, ((vah, tah), (vch, tch))) in va.iter().zip(vc.iter()).enumerate() {
                    let ok = tah == tch
                        && (vah == vch
                            || sub.get(vah).is_some_and(|&s| s == *vch)
                            || pairs.iter().any(|&(x, y)| x == *vch && y == *vah));
                    assert!(
                        ok,
                        "{what}: {ah:#x} <-> {ch:#x}: reference [{i}] differs: A names {vah:#x}/{tah}, C names {vch:#x}/{tch}"
                    );
                }
            }
            (None, Some(_)) => panic!("{what}: {ah:#x} <-> {ch:#x}: only the crate holds the group"),
            (Some(_), None) => panic!("{what}: {ah:#x} <-> {ch:#x}: only the application holds the group"),
        }
    }
}

/// Rule 2 — every other family record equals A's byte for byte; where
/// it does not, the SAME difference stands in the application's own
/// pair (A against T) and C keeps T's bytes there.
fn assert_stage_family(c: &CadDocument, a: &CadDocument, t: &CadDocument, pairs: &[(u64, u64)], what: &str) {
    let (fa, fc, ft) = (family_map(a), family_map(c), family_map(t));
    for (h, ra) in &fa {
        if pairs.iter().any(|&(x, y)| x == *h || y == *h) {
            continue; // the operated records: rule 1 above
        }
        let Some(rc) = fc.get(h) else { continue }; // pruned: rule 3 above
        assert_eq!(ra.dxf, rc.dxf, "{what}: {h:#x}: the class differs between C and A");
        if ra.raw == rc.raw {
            continue;
        }
        let Some(rt) = ft.get(h) else {
            panic!(
                "{what}: {h:#x}: C's bytes differ from A's ({}) and the record is new in the application's own pair — an unnamed difference",
                first_diff_bit(&rc.raw, &ra.raw)
            );
        };
        assert!(
            rt.raw != ra.raw,
            "{what}: {h:#x}: C's bytes differ from A's ({}) but the application's own pair holds them equal — an unnamed difference",
            first_diff_bit(&rc.raw, &ra.raw)
        );
        assert_eq!(
            rc.raw, rt.raw,
            "{what}: {h:#x}: C's bytes match neither A's nor T's ({}) — an unnamed difference",
            first_diff_bit(&rc.raw, &rt.raw)
        );
    }
}


// ---- the erase transitions (rows 3, 4, 6, 7, 8 D) ----

#[test]
fn the_stages_verify_against_the_manifest() {
    let Some(dir) = cap_dir() else { return };
    check_manifest(&dir);
}

/// One series' erase: from P2 the crate's erase gives P3 — the group
/// gone, every other object equal under the pair rules (the erased
/// handle gone on both sides, rule 1's erase clause).
fn erase_one(dir: &std::path::Path, tag: &str, handle: u64, p2_name: &str, p3_name: &str) {
    let p2 = open_stage(dir, p2_name);
    let p3 = open_stage(dir, p3_name);
    let mut doc = open_stage(dir, p2_name);
    remove_alignment_label_group(&mut doc, Handle::new(handle))
        .unwrap_or_else(|e| panic!("{tag}: the erase of {handle:#x} refused: {e}"));
    let c = save_and_reopen(&doc, &format!("aog_erase_{tag}"));
    assert_stage_pair(&c, &p3, &p2, &[(handle, handle)], &[], &format!("the {tag} erase of {handle:#x}"));
}

/// Row 3 — the station-equation group `5688` (P2 → P3).
#[test]
fn ln3_the_crate_erases_the_group_the_application_way() {
    let Some(dir) = cap_dir() else { return };
    check_manifest(&dir);
    erase_one(&dir, "ln3", 0x5688, "LN_ln3_2.dwg", "LN_ln3_3.dwg");
}

/// Row 4 — the design-speed group `5688` (P2 → P3).
#[test]
fn ln4_the_crate_erases_the_group_the_application_way() {
    let Some(dir) = cap_dir() else { return };
    check_manifest(&dir);
    erase_one(&dir, "ln4", 0x5688, "LN_ln4_2.dwg", "LN_ln4_3.dwg");
}

/// Row 6 — the vertical-geometry-point group `CF88` (P2 → P3): the
/// erased record is the dragged form (the drag override block and the
/// zeroed sub-entity pair of P2) and must qualify as it stands.
#[test]
fn ln6_the_crate_erases_the_group_the_application_way() {
    let Some(dir) = cap_dir() else { return };
    check_manifest(&dir);
    erase_one(&dir, "ln6", 0xCF88, "LN_ln6_2.dwg", "LN_ln6_3.dwg");
}

/// Row 7 — the superelevation group `59FD` (P2 → P3).
#[test]
fn ln7_the_crate_erases_the_group_the_application_way() {
    let Some(dir) = cap_dir() else { return };
    check_manifest(&dir);
    erase_one(&dir, "ln7", 0x59FD, "LN_ln7_2.dwg", "LN_ln7_3.dwg");
}

/// Row 8 — the cant group `202C332` (P2 → P3; the application's own
/// restyle threw at P2, so the erased record is the created form).
#[test]
fn ln8_the_crate_erases_the_group_the_application_way() {
    let Some(dir) = cap_dir() else { return };
    check_manifest(&dir);
    erase_one(&dir, "ln8", 0x202C332, "LN_ln8_2.dwg", "LN_ln8_3.dwg");
}

/// The non-graphical OBJECTS of one drawing: handle → (class, owner).
/// Arch objects give their dxf_name, unknown objects their type_name;
/// the recognized rest give their variant name and owner 0. The second
/// leg of the minor-station erases walks this store: it is where an
/// owned label child would live if the file held one.
fn obj_kind_owner(doc: &CadDocument) -> BTreeMap<u64, (String, u64)> {
    use acadrust::objects::ObjectType;
    doc.objects
        .iter()
        .map(|(h, o)| {
            let (kind, owner) = match o {
                ObjectType::Civil(a) => (a.dxf_name.clone(), a.owner.value()),
                ObjectType::Unknown { type_name, owner, .. } => (type_name.clone(), owner.value()),
                other => (
                    format!("{other:?}").split(['(', ' ', '{']).next().unwrap_or("?").to_string(),
                    0,
                ),
            };
            (h.value(), (kind, owner))
        })
        .collect()
}

/// The almingeo minor-station erases (row 2 D, the new stages): from
/// `P2_almingeo_2.dwg` the crate's `remove_alignment_label_group` of the
/// zero-label form `5E57` (P2 → `LN_almingeo_erase_minor57_1.dwg`) and
/// of the twelve-label form `5E56` (P2 → `LN_almingeo_erase_minor56_1.dwg`)
/// against the application's own stages under the pair rules — the
/// erased handle gone on both sides, rules 2–4 (the application's save
/// churns the five geometry-point groups' bytes and re-creates the
/// class node family in the objects store; C keeps T's bytes there —
/// rule 2's own shape, as in the ln3–ln8 erases).
///
/// The second leg, on the twelve-label erase: what the application's
/// stage lost BESIDE `5E56`. NAMED DIFFERENCE: the brief expected the
/// group's twelve label sub-entities, each owned by `5E56`, to go WITH
/// the group as separate objects the crate would have to erase too; the
/// file holds NO object owned by `5E56` — the twelve per-label
/// references (slots 4–15) all name the shared `55F1`, and the twelve
/// labels are the record's OWN bytes, which go with the erased record.
/// What the application's stage actually lost beside the group is the
/// per-save churn only (the class node `5E69`, its classification
/// `5E6A` and the XRecords `5E82`, `5E83` — none owned by `5E56`,
/// re-created as `5E91`, `5E92`, `5EA7`–`5EA9` in the stage), and the
/// crate's file loses exactly the same nothing: its entities and
/// objects equal T's beside the pair.
#[test]
fn alm_the_minor_station_erases_are_the_applications_way() {
    let Some(dir) = cap_dir() else { return };
    check_manifest(&dir);

    // The zero-label form.
    erase_one(&dir, "alm57", 0x5E57, "P2_almingeo_2.dwg", "LN_almingeo_erase_minor57_1.dwg");

    // The twelve-label form, under the pair rules ...
    let p2 = open_stage(&dir, "P2_almingeo_2.dwg");
    let a = open_stage(&dir, "LN_almingeo_erase_minor56_1.dwg");
    let mut doc = open_stage(&dir, "P2_almingeo_2.dwg");
    remove_alignment_label_group(&mut doc, Handle::new(0x5E56))
        .unwrap_or_else(|e| panic!("alm56: the erase of 0x5E56 refused: {e}"));
    let c = save_and_reopen(&doc, "aog_erase_alm56");
    assert_stage_pair(
        &c,
        &a,
        &p2,
        &[(0x5E56, 0x5E56)],
        &[],
        "the almingeo minor-station erase of 0x5E56",
    );

    // ... and the second leg: what the application's stage lost beside
    // the group, and the crate's file beside it.
    let (e_p2, e_a) = (aecc_handles(&p2), aecc_handles(&a));
    let lost_entities: Vec<u64> = e_p2.keys().copied().filter(|h| !e_a.contains_key(h)).collect();
    assert_eq!(
        lost_entities,
        vec![0x5E56],
        "the application's stage lost more than the group among the AECC entities"
    );
    let (o_p2, o_a) = (obj_kind_owner(&p2), obj_kind_owner(&a));
    let mut lost_objects: Vec<u64> = o_p2.keys().copied().filter(|h| !o_a.contains_key(h)).collect();
    lost_objects.sort_unstable();
    assert_eq!(
        lost_objects,
        vec![0x5E69, 0x5E6A, 0x5E82, 0x5E83],
        "NAMED DIFFERENCE: the application's stage lost objects beside the group that are not the per-save churn — \
         the twelve label sub-entities the brief names are NOT separate objects in the file"
    );
    for (h, class, owner) in
        [(0x5E69, "AECC_CLASS_NODE", 0xBD9), (0x5E6A, "AECC_USER_DEFINED_ATTRIBUTE_CLASSIFICATION", 0x5E69)]
    {
        assert_eq!(o_p2[&h].0, class, "{h:#x}: the churn object's class differs");
        assert_eq!(o_p2[&h].1, owner, "{h:#x}: the churn object's owner differs");
        assert_ne!(owner, 0x5E56, "{h:#x}: the churn object is owned by the erased group");
    }
    let mut added_objects: Vec<u64> = o_a.keys().copied().filter(|h| !o_p2.contains_key(h)).collect();
    added_objects.sort_unstable();
    assert_eq!(added_objects, vec![0x5E91, 0x5E92, 0x5EA7, 0x5EA8, 0x5EA9], "the stage's added objects differ");
    for h in &added_objects {
        assert_ne!(o_a[h].1, 0x5E56, "{h:#x}: the stage added an object owned by the erased group");
    }

    // The crate's file loses exactly the same nothing beside the pair:
    // its entities and objects equal T's beside the pair.
    let (e_c, o_c) = (aecc_handles(&c), obj_kind_owner(&c));
    let lost_c: Vec<u64> = e_p2.keys().copied().filter(|h| !e_c.contains_key(h)).collect();
    assert_eq!(lost_c, vec![0x5E56], "the crate's file lost more than the group among the AECC entities");
    let mut lost_co: Vec<u64> = o_p2.keys().copied().filter(|h| !o_c.contains_key(h)).collect();
    lost_co.sort_unstable();
    assert_eq!(lost_co, Vec::<u64>::new(), "the crate's file lost objects the application's stage kept");
    let mut added_co: Vec<u64> = o_c.keys().copied().filter(|h| !o_p2.contains_key(h)).collect();
    added_co.sort_unstable();
    assert_eq!(added_co, Vec::<u64>::new(), "the crate's file added objects the application's stage lacks");
}

// ---- the restyle (rows 2 and 5 U; the almingeo pair) ----

struct RunBits<'a> {
    data: &'a [u8],
    pos: usize,
    end: usize,
}

impl<'a> RunBits<'a> {
    fn new(data: &'a [u8], end_bits: usize) -> Self {
        Self { data, pos: 0, end: end_bits.min(data.len() * 8) }
    }
    fn bits(&mut self, n: usize) -> Option<u32> {
        if self.end - self.pos < n {
            return None;
        }
        let mut v = 0u32;
        for _ in 0..n {
            let bit = (self.data[self.pos / 8] >> (7 - self.pos % 8)) & 1;
            v = (v << 1) | bit as u32;
            self.pos += 1;
        }
        Some(v)
    }
    fn byte(&mut self) -> Option<u8> {
        self.bits(8).map(|v| v as u8)
    }
    fn raw_long(&mut self) -> Option<i32> {
        let mut b = [0u8; 4];
        for out in &mut b {
            *out = self.byte()?;
        }
        Some(i32::from_le_bytes(b))
    }
    fn bit_double(&mut self) -> Option<f64> {
        match self.bits(2)? {
            0 => {
                let mut b = [0u8; 8];
                for out in &mut b {
                    *out = self.byte()?;
                }
                Some(f64::from_le_bytes(b))
            }
            1 => Some(1.0),
            2 => Some(0.0),
            _ => None,
        }
    }
    fn bit_long(&mut self) -> Option<i32> {
        match self.bits(2)? {
            0 => {
                let mut b = [0u8; 4];
                for out in &mut b {
                    *out = self.byte()?;
                }
                Some(i32::from_le_bytes(b))
            }
            1 => self.byte().map(i32::from),
            2 => Some(0),
            _ => None,
        }
    }
}

/// The geometry-point group's class run out of the application's own
/// record residual: 3 flag bits, BD start, BD end, then BL count +
/// count × (2 mode bits + raw 32-bit kind). Nothing may remain after it
/// (`record_full`, labels.rs, reserves the close out of the residual, so
/// the residual is the class run alone).
fn parse_run(residual: &[u8], residual_bits: usize, app: u64) -> ((u32, f64, f64), Option<f64>, Vec<u32>) {
    let mut p = RunBits::new(residual, residual_bits);
    let flags = p.bits(3).unwrap_or_else(|| panic!("{app:#x}: run flags past the residual"));
    let start = p.bit_double().unwrap_or_else(|| panic!("{app:#x}: run start past the residual"));
    let end = p.bit_double().unwrap_or_else(|| panic!("{app:#x}: run end past the residual"));
    let mut kinds = Vec::new();
    let n = p.bit_long().unwrap_or_else(|| panic!("{app:#x}: run kind count past the residual"));
    for _ in 0..n {
        if p.bits(2) != Some(0) {
            panic!("{app:#x}: a point kind is not in the raw-32 form the writer serves");
        }
        kinds.push(p.raw_long().unwrap_or_else(|| panic!("{app:#x}: a point kind past the residual")) as u32);
    }
    assert_eq!(residual_bits, p.pos, "{app:#x}: the residual holds bits after the run");
    ((flags, start, end), None, kinds)
}

/// The record's labels as the update takes them: keys typed, ids
/// carried, no overrides (the P1 geometry-point labels' form — anything
/// else is named, not folded away).
fn update_labels(record: &LabelGroupRecord, app: u64) -> Vec<AlignmentUpdateLabel> {
    record
        .labels
        .iter()
        .map(|l| {
            assert!(l.overrides.is_empty(), "{app:#x}: the label carries overrides — not the P1 form");
            AlignmentUpdateLabel {
                keys: l
                    .node
                    .keys
                    .iter()
                    .map(|(k, v)| {
                        (
                            *k,
                            match v {
                                KeyValue::Double(v) => LabelKeyValue::Double(*v),
                                KeyValue::Long(v) => LabelKeyValue::Long(*v as u32),
                                KeyValue::Byte(v) => LabelKeyValue::Byte(*v),
                                other => panic!("{app:#x}: key not in the typed form: {other:?}"),
                            },
                        )
                    })
                    .collect(),
                ids: l.node.ids.clone(),
                overrides: Vec::new(),
            }
        })
        .collect()
}

/// One label's (key, typed value) pairs as an order-free multiset (the
/// named difference compares them without their order).
fn keys_order_free(l: &LabelGroupLabel) -> Vec<(u32, String)> {
    let mut pairs: Vec<(u32, String)> = l.node.keys.iter().map(|(k, v)| (*k, format!("{v:?}"))).collect();
    pairs.sort();
    pairs
}

/// The restyled record through the reader, every field equal to the
/// application's P2 record's except the labels' key order — each
/// label's (key, value) pairs asserted the same multiset, order-free.
/// The named difference this form carries (D040, STATE `ag_judged`):
/// NAMED DIFFERENCE: on a restyle the application's save rewrites the
/// key order of the labels' bags; the crate's update keeps the labels
/// it was given.
fn assert_restyle_record(ra: &LabelGroupRecord, rc: &LabelGroupRecord, app: u64) {
    assert_eq!(rc.tag, ra.tag, "{app:#x}: the class tag differs");
    assert_eq!(rc.tag_bits, ra.tag_bits, "{app:#x}: the tag's extra bits differ");
    assert_eq!(rc.guid, ra.guid, "{app:#x}: the record's 16 carried bytes differ");
    assert_eq!(rc.word, ra.word, "{app:#x}: the header's word differs");
    assert_eq!(rc.bits, ra.bits, "{app:#x}: the header's trailing bits differ");
    assert_eq!(rc.form_byte, ra.form_byte, "{app:#x}: the form byte differs");
    assert_eq!(rc.class_word, ra.class_word, "{app:#x}: the header's class word differs");
    assert_eq!(rc.settings.keys, ra.settings.keys, "{app:#x}: the settings' keys differ");
    assert_eq!(rc.settings.words, ra.settings.words, "{app:#x}: the settings' words differ");
    assert_eq!(rc.settings.doubles, ra.settings.doubles, "{app:#x}: the settings' doubles differ");
    assert_eq!(rc.settings.stagger, ra.settings.stagger, "{app:#x}: the settings' stagger differs");
    assert_eq!(rc.residual, ra.residual, "{app:#x}: the class run differs");
    assert_eq!(rc.residual_bits, ra.residual_bits, "{app:#x}: the class run's bit count differs");
    assert_eq!(rc.labels.len(), ra.labels.len(), "{app:#x}: the labels' count differs");
    for (i, (la, lc)) in ra.labels.iter().zip(rc.labels.iter()).enumerate() {
        assert_eq!(lc.node.head, la.node.head, "{app:#x}: label {i}: the node head differs");
        assert_eq!(lc.node.ids, la.node.ids, "{app:#x}: label {i}: the node's key ids differ");
        assert_eq!(lc.node.nested, la.node.nested, "{app:#x}: label {i}: the node's nested labels differ");
        assert_eq!(lc.overrides, la.overrides, "{app:#x}: label {i}: the overrides differ");
        assert_eq!(
            keys_order_free(lc),
            keys_order_free(la),
            "{app:#x}: label {i}: NAMED DIFFERENCE: on a restyle the application's save rewrites the key \
             order of the labels' bags; the crate's update keeps the labels it was given — the label's \
             (key, value) pairs differ beyond their order"
        );
    }
}

/// The geometry-point group's update as the record's own decoded
/// fields, with the given style slot.
fn geompoint_update(record: &LabelGroupRecord, app: u64, style: Option<Handle>) -> AlignmentLabelGroupUpdate {
    let ((flags, rs, re), increment, kinds) = parse_run(&record.residual, record.residual_bits, app);
    assert!(increment.is_none(), "{app:#x}: a geometry-point group carries no increment");
    AlignmentLabelGroupUpdate {
        kind: AlignmentLabelGroupKind::GeomPoint,
        labels: update_labels(record, app),
        words: record.settings.words,
        doubles: [
            record.settings.doubles[0],
            record.settings.doubles[1],
            0.0,
            record.settings.doubles[2],
            record.settings.doubles[3],
        ],
        range: (flags, rs, re),
        increment: None,
        point_kinds: kinds,
        style,
        raw_run: None,
    }
}

/// The crate restyles the application's way: the `almingeo` P1→P2 pair,
/// for every group whose target style exists in the before-file (B0's
/// answer) — the geometry-point groups `5E58` and `5E59` to style
/// `47D7`, named by the application's P2 at the reference position and
/// with the reference type P2 names it (reference 3, a hard pointer).
/// The minor-station pair of this series (`5E56`/`5E57`, target `5E80`)
/// gets NO test: the application creates `5E80` inside its own restyle
/// edit, so the pair does not isolate the restyle (DECODE.md's answer
/// (a)); its groups keep T's bytes — rule 2 asserts exactly that.
///
/// NAMED DIFFERENCE: on a restyle the application's save rewrites the
/// key order of the labels' bags; the crate's update keeps the labels
/// it was given. The operated record is therefore asserted through the
/// reader field for field ([`assert_restyle_record`]: the class header,
/// the settings, the class run, each label's head, ids, nested labels
/// and overrides, the labels' keys order-free) — the interim form the
/// brief gives this pair, the first brief's "equal through the reader
/// and by bytes" being unreachable across the application's own save.
/// Every other object runs under the pair rules 2–4 unchanged
/// ([`assert_stage_others`]); [`assert_stage_pair`] keeps all its rules
/// for every other test.
///
/// The refusal: a style handle that names no style object is refused by
/// name, the record's raw bytes unchanged.
#[test]
fn the_crate_restyles_the_geompoint_groups_the_application_way() {
    let Some(dir) = cap_dir() else { return };
    check_manifest(&dir);
    let p1 = open_stage(&dir, "P1_almingeo_1.dwg");
    let p2 = open_stage(&dir, "P2_almingeo_2.dwg");

    // The refusal: a style handle that names no style object, the
    // record's raw bytes unchanged.
    let mut refused = open_stage(&dir, "P1_almingeo_1.dwg");
    let record = record_at(&p1, 0x5E58).unwrap_or_else(|| panic!("0x5E58: no record"));
    let raw_before = arch(&p1, 0x5E58)
        .unwrap_or_else(|| panic!("0x5E58: no entity in P1"))
        .raw_dwg_data
        .clone()
        .unwrap_or_default();
    let bad = geompoint_update(&record, 0x5E58, Some(Handle::new(0xDEAD)));
    let err = set_alignment_label_group(&mut refused, Handle::new(0x5E58), &bad).unwrap_err();
    assert!(
        format!("{err}").contains("names no label style object"),
        "0x5E58: the refusal does not name the style handle: {err}"
    );
    assert_eq!(
        arch(&refused, 0x5E58)
            .unwrap_or_else(|| panic!("0x5E58: no entity after the refusal"))
            .raw_dwg_data
            .clone()
            .unwrap_or_default(),
        raw_before,
        "0x5E58: the refused update changed the record's bytes"
    );

    // The restyle of both geometry-point groups, from P1.
    let mut doc = open_stage(&dir, "P1_almingeo_1.dwg");
    for app in [0x5E58_u64, 0x5E59] {
        let record = record_at(&p1, app).unwrap_or_else(|| panic!("{app:#x}: no record"));
        let update = geompoint_update(&record, app, Some(Handle::new(0x47D7)));
        set_alignment_label_group(&mut doc, Handle::new(app), &update)
            .unwrap_or_else(|e| panic!("{app:#x}: the restyle refused: {e}"));
    }
    let c = save_and_reopen(&doc, "aog_restyle");

    // The operated records: the style slot (the reference lists, whose
    // reference 3 is the style) and the reader's fields with the labels'
    // key order compared order-free.
    for app in [0x5E58_u64, 0x5E59] {
        let (ea, ec) = (
            arch(&p2, app).unwrap_or_else(|| panic!("{app:#x}: absent from P2")),
            arch(&c, app).unwrap_or_else(|| panic!("{app:#x}: absent from the crate's file")),
        );
        assert_eq!(
            ec.typed_handles(),
            ea.typed_handles(),
            "{app:#x}: the reference lists differ (the style slot is reference 3, a hard pointer)"
        );
        let (ra, rc) = (
            record_at(&p2, app).unwrap_or_else(|| panic!("{app:#x}: P2's record does not decode")),
            record_at(&c, app).unwrap_or_else(|| panic!("{app:#x}: the crate's restyled record does not decode")),
        );
        assert_restyle_record(&ra, &rc, app);
    }

    // Rules 2–4 for every other object (the operated records' rule 1 is
    // the reader form above, with the named key-order difference).
    assert_stage_others(
        &c,
        &p2,
        &p1,
        &[(0x5E58, 0x5E58), (0x5E59, 0x5E59)],
        &[],
        "the almingeo restyle of the geometry-point groups",
    );
}


// ---- the creates (rows 3-8; one commit per class) ----

/// The crate creates the station-equation label group the application's
/// way: from `LN_ln3_0.dwg` the create of the application's `5688`
/// (alignment `4B7E`, style `2BEA`, layer 0) in the application's own
/// recorded form — no labels, the one bare label-set key `0x0F00B404`,
/// words `(69, 1)`, the four settings doubles `0/0/0.025/0.05` (stagger
/// 0), the class run the 7 raw bits `0xF4` (no mapped range: the run is
/// given raw, the recorded form the walk holds) and strings[0]
/// `AeccImpAlignmentStaEquLabeling` with three empty strings. Rule 1
/// through the reader (the typed record every field, the layer, the
/// stations, the references [soft 0, soft 0, the alignment, the style]),
/// rules 2–4 for every other object (the application's own save churns
/// fourteen AECC streams of the stage, same lengths — C keeps T's bytes
/// there). The raw bytes: the label-group record range is bit-identical,
/// and the writer now reproduces the application's graphic-image section
/// itself (the enabler block: the head ints, the twelve head doubles,
/// the DB class word `AeccDbAlignmentStaEquLabeling (AeccLand130)`, the
/// ints 132/6/5, the fifteen tail doubles and 8/21 — the recorded
/// per-kind form the oracle carries), so the created record is asserted
/// equal to the application's own from the block's first byte to the
/// end of the raw data, each at its own block offset; where the bytes
/// before the block are equal too, the complete raw data is asserted.
/// The mapped create refuses the kind by name: its class run is not
/// served mapped.
#[test]
fn ln3_the_crate_creates_the_group_the_application_way() {
    let Some(dir) = cap_dir() else { return };
    check_manifest(&dir);
    let p0 = open_stage(&dir, "LN_ln3_0.dwg");
    let p1 = open_stage(&dir, "LN_ln3_1.dwg");
    let group = AlignmentLabelGroup {
        kind: AlignmentLabelGroupKind::StaEqu,
        labels: Vec::new(),
        words: (69, 1),
        doubles: [0.0, 0.0, 0.0, 0.025, 0.05],
        range: (0, 0.0, 0.0),
        increment: None,
        point_kinds: Vec::new(),
        guid: [0; 16],
    };

    // The refusal: the mapped create does not serve the station-equation
    // kind — its class run is not mapped, by name.
    let mut refused = open_stage(&dir, "LN_ln3_0.dwg");
    let err = add_alignment_label_group(&mut refused, Handle::new(0x4B7E), Handle::new(0x2BEA), Some("0"), &group)
        .err()
        .unwrap_or_else(|| panic!("ln3: the mapped create ACCEPTED the station-equation kind"));
    assert!(
        format!("{err}").contains("class run is not mapped"),
        "ln3: the refusal is not the named one: {err}"
    );

    // The create, the class run given raw.
    let mut doc = open_stage(&dir, "LN_ln3_0.dwg");
    let h = add_alignment_label_group_with_raw_run(
        &mut doc,
        Handle::new(0x4B7E),
        Handle::new(0x2BEA),
        Some("0"),
        &group,
        &[244],
        7,
    )
    .unwrap_or_else(|e| panic!("ln3: the station-equation create refused: {e}"));
    let c = save_and_reopen(&doc, "aog_ln3_create");

    // Rule 1 and the pair rules (the created counterpart paired).
    assert_stage_pair(&c, &p1, &p0, &[(0x5688, h.value())], &[], "the ln3 station-equation create");

    // The raw bytes: equal, or the difference named at its offset.
    let (ea, ec) = (
        arch(&p1, 0x5688).unwrap_or_else(|| panic!("0x5688: absent from P1")),
        arch(&c, h.value()).unwrap_or_else(|| panic!("{:x}: absent from the crate's file", h.value())),
    );
    assert_eq!(
        ec.decode().strings,
        ea.decode().strings,
        "ln3: the created record's class text strings differ"
    );
    assert_eq!(
        ec.decode().strings.first().map(String::as_str),
        Some("AeccImpAlignmentStaEquLabeling"),
        "ln3: the class text is not the implementation class's name"
    );
    // The raw bytes: the label-group record range bit-identical; the
    // writer now reproduces the application's graphic-image section
    // (the enabler block, the recorded per-kind form), so the created
    // record is asserted equal to the application's own from the
    // block's first byte to the end of the raw data, each at its own
    // block offset — and where the bytes before the block are equal
    // too, on the complete raw data.
    let (ra, rc) = (
        ea.raw_dwg_data.clone().unwrap_or_default(),
        ec.raw_dwg_data.clone().unwrap_or_default(),
    );
    let (rec_a, sa, ea_end) =
        ea.label_group_record_at().unwrap_or_else(|| panic!("ln3: the application's record does not decode"));
    let (rec_c, sc, ec_end) =
        ec.label_group_record_at().unwrap_or_else(|| panic!("ln3: the crate's record does not decode"));
    assert_eq!(rec_a, rec_c, "ln3: the record range's typed form differs");
    assert_eq!(
        bits_in(&ra, sa, ea_end),
        bits_in(&rc, sc, ec_end),
        "ln3: the label-group record range is not bit-identical (app bits {sa}..{ea_end}, crate bits {sc}..{ec_end})"
    );
    let (s, c) = (
        block_start(&ra, ea.dwg_handle_bits),
        block_start(&rc, ec.dwg_handle_bits),
    );
    if s == c && ra[..s / 8] == rc[..c / 8] {
        assert_eq!(
            rc,
            ra,
            "ln3: the created record is not the application's (crate {} B, app {} B)",
            rc.len(),
            ra.len()
        );
    } else {
        assert_eq!(
            bits_in(&ra, s, ra.len() * 8),
            bits_in(&rc, c, rc.len() * 8),
            "ln3: the created record differs from the application's from the block's first byte (app {} B at bit {}, crate {} B at bit {}, first diff {})",
            ra.len(),
            s,
            rc.len(),
            c,
            first_diff_bit(&rc, &ra)
        );
    }
    assert_eq!(ra.len(), 493, "ln3: the application's created record's length");
}

/// The record range's bits, one `u8` 0/1 per bit (offsets as
/// [`ToolsetEntity::label_group_record_at`] gives them).
fn bits_in(raw: &[u8], start: usize, end: usize) -> Vec<u8> {
    (start..end).map(|i| (raw[i / 8] >> (7 - i % 8)) & 1).collect()
}

/// The graphic-image section's payload start, in bits, in an entity's
/// raw record: the common data walked to the B flag, the BLL size read,
/// the position after it (the reader's own walk — the offset the
/// created record's block sits at).
fn block_start(raw: &[u8], handle_bits: i64) -> usize {
    use acadrust::io::dwg::dwg_stream_readers::object_reader::{DwgObjectReader, ObjectCommonData};
    let objects = DwgObjectReader::new(
        Vec::new(),
        acadrust::types::DxfVersion::AC1032,
        Default::default(),
    )
    .expect("the object reader");
    let (type_code, mut reader) = objects
        .read_raw_record(raw, handle_bits)
        .expect("the raw record");
    let _: ObjectCommonData = objects.read_common_data(&mut reader, type_code);
    assert!(
        reader.read_bit(),
        "the record carries no graphic-image section"
    );
    let _size = reader.read_bit_long_long();
    let start = reader.position_in_bits() as usize;
    assert_eq!(start % 8, 0, "the graphic payload is not byte-aligned");
    start
}

/// The crate creates the design-speed label group the application's
/// way: from `LN_ln4_0.dwg` the create of the application's `5688`
/// (alignment `4B7E`, style `2C4B`, layer 0) in the application's own
/// recorded form — no labels, the one bare label-set key `0x0F00B405`,
/// words `(69, 1)`, the four settings doubles `0/0/0.025/0.05` (stagger
/// 0), the class run the 7 raw bits `0xF4` and strings[0]
/// `AeccImpAlignmentDesignSpeedLabeling` with three empty strings —
/// the ln3 station-equation create's own shape, one class over. The
/// raw bytes: the label-group record range bit-identical, and the
/// writer now reproduces the application's graphic-image section
/// itself (the enabler block, the DB class word
/// `AeccDbAlignmentDesignSpeedLabeling (AeccLand130)` at its head, the
/// recorded per-kind form the oracle carries), so the created record
/// is asserted equal to the application's own from the block's first
/// byte to the end of the raw data, each at its own block offset;
/// where the bytes before the block are equal too, the complete raw
/// data is asserted. The mapped create refuses
/// the kind by name; the kind refuses labels.
#[test]
fn ln4_the_crate_creates_the_group_the_application_way() {
    let Some(dir) = cap_dir() else { return };
    check_manifest(&dir);
    let p0 = open_stage(&dir, "LN_ln4_0.dwg");
    let p1 = open_stage(&dir, "LN_ln4_1.dwg");
    let group = AlignmentLabelGroup {
        kind: AlignmentLabelGroupKind::DesignSpeed,
        labels: Vec::new(),
        words: (69, 1),
        doubles: [0.0, 0.0, 0.0, 0.025, 0.05],
        range: (0, 0.0, 0.0),
        increment: None,
        point_kinds: Vec::new(),
        guid: [0; 16],
    };

    // The refusal: the mapped create does not serve the design-speed
    // kind — its class run is not mapped, by name.
    let mut refused = open_stage(&dir, "LN_ln4_0.dwg");
    let err = add_alignment_label_group(&mut refused, Handle::new(0x4B7E), Handle::new(0x2C4B), Some("0"), &group)
        .err()
        .unwrap_or_else(|| panic!("ln4: the mapped create ACCEPTED the design-speed kind"));
    assert!(
        format!("{err}").contains("class run is not mapped"),
        "ln4: the refusal is not the named one: {err}"
    );

    // The create, the class run given raw.
    let mut doc = open_stage(&dir, "LN_ln4_0.dwg");
    let h = add_alignment_label_group_with_raw_run(
        &mut doc,
        Handle::new(0x4B7E),
        Handle::new(0x2C4B),
        Some("0"),
        &group,
        &[244],
        7,
    )
    .unwrap_or_else(|e| panic!("ln4: the design-speed create refused: {e}"));
    let c = save_and_reopen(&doc, "aog_ln4_create");

    // Rule 1 and the pair rules (the created counterpart paired).
    assert_stage_pair(&c, &p1, &p0, &[(0x5688, h.value())], &[], "the ln4 design-speed create");

    // The raw bytes: the record range bit-identical; the created
    // record equal to the application's own (see the test's doc).
    let (ea, ec) = (
        arch(&p1, 0x5688).unwrap_or_else(|| panic!("0x5688: absent from P1")),
        arch(&c, h.value()).unwrap_or_else(|| panic!("{:x}: absent from the crate's file", h.value())),
    );
    assert_eq!(
        ec.decode().strings.first().map(String::as_str),
        Some("AeccImpAlignmentDesignSpeedLabeling"),
        "ln4: the class text is not the implementation class's name"
    );
    let (ra, rc) = (
        ea.raw_dwg_data.clone().unwrap_or_default(),
        ec.raw_dwg_data.clone().unwrap_or_default(),
    );
    let (rec_a, sa, ea_end) =
        ea.label_group_record_at().unwrap_or_else(|| panic!("ln4: the application's record does not decode"));
    let (rec_c, sc, ec_end) =
        ec.label_group_record_at().unwrap_or_else(|| panic!("ln4: the crate's record does not decode"));
    assert_eq!(rec_a, rec_c, "ln4: the record range's typed form differs");
    assert_eq!(
        bits_in(&ra, sa, ea_end),
        bits_in(&rc, sc, ec_end),
        "ln4: the label-group record range is not bit-identical"
    );
    let (s, c) = (
        block_start(&ra, ea.dwg_handle_bits),
        block_start(&rc, ec.dwg_handle_bits),
    );
    if s == c && ra[..s / 8] == rc[..c / 8] {
        assert_eq!(
            rc,
            ra,
            "ln4: the created record is not the application's (crate {} B, app {} B)",
            rc.len(),
            ra.len()
        );
    } else {
        assert_eq!(
            bits_in(&ra, s, ra.len() * 8),
            bits_in(&rc, c, rc.len() * 8),
            "ln4: the created record differs from the application's from the block's first byte (app {} B at bit {}, crate {} B at bit {}, first diff {})",
            ra.len(),
            s,
            rc.len(),
            c,
            first_diff_bit(&rc, &ra)
        );
    }
    assert_eq!(ra.len(), 515, "ln4: the application's created record's length");
}

/// The crate creates the superelevation label group the application's
/// way: from `LN_ln7_0.dwg` the create of the application's `59FD`
/// (alignment `50F5`, style `4183`, layer 0) in the application's own
/// recorded form — no labels, the one bare label-set key `0x0F00B40B`,
/// words `(69, 1)`, the four settings doubles `0/0/0.025/0.05` (stagger
/// 0), the class run the record's own 527 raw bits (the critical-point
/// table, taken verbatim from the application's record) and strings[0]
/// `AeccImpAlignmentSuperelevationLabeling`. The raw bytes: the
/// label-group record range bit-identical, and the writer now reproduces
/// the application's graphic-image section itself (the enabler block,
/// the DB class word `AeccDbAlignmentSuperelevationLabeling
/// (AeccLand130)` at its head, the recorded per-kind form the oracle
/// carries), so the created record is asserted equal to the
/// application's own from the block's first byte to the end of the raw
/// data, each at its own block offset; where the bytes before the block
/// are equal too, the complete raw data is asserted.
#[test]
fn ln7_the_crate_creates_the_group_the_application_way() {
    let Some(dir) = cap_dir() else { return };
    check_manifest(&dir);
    let p0 = open_stage(&dir, "LN_ln7_0.dwg");
    let p1 = open_stage(&dir, "LN_ln7_1.dwg");
    // The class run as the application's own record holds it: the 527
    // raw bits carried verbatim.
    let rec = arch(&p1, 0x59FD)
        .unwrap_or_else(|| panic!("0x59FD: absent from P1"))
        .label_group_record_at()
        .unwrap_or_else(|| panic!("0x59FD: the application's record does not decode"))
        .0;
    assert_eq!(rec.residual_bits, 527, "ln7: the application's class run's bit count");
    assert_eq!(rec.labels.len(), 0, "ln7: the created group holds labels");
    let group = AlignmentLabelGroup {
        kind: AlignmentLabelGroupKind::SuperElevation,
        labels: Vec::new(),
        words: (69, 1),
        doubles: [0.0, 0.0, 0.0, 0.025, 0.05],
        range: (0, 0.0, 0.0),
        increment: None,
        point_kinds: Vec::new(),
        guid: [0; 16],
    };

    // The create, the class run given raw (the mapped create refuses
    // the kind — asserted by name in the ln3 test's shape; the refusal
    // arm is the kind-wide one).
    let mut doc = open_stage(&dir, "LN_ln7_0.dwg");
    let h = add_alignment_label_group_with_raw_run(
        &mut doc,
        Handle::new(0x50F5),
        Handle::new(0x4183),
        Some("0"),
        &group,
        &rec.residual,
        rec.residual_bits,
    )
    .unwrap_or_else(|e| panic!("ln7: the superelevation create refused: {e}"));
    let c = save_and_reopen(&doc, "aog_ln7_create");

    // Rule 1 and the pair rules (the created counterpart paired).
    assert_stage_pair(&c, &p1, &p0, &[(0x59FD, h.value())], &[], "the ln7 superelevation create");

    // The raw bytes: the record range bit-identical, the envelope
    // difference named (see the test's doc).
    let (ea, ec) = (
        arch(&p1, 0x59FD).unwrap_or_else(|| panic!("0x59FD: absent from P1")),
        arch(&c, h.value()).unwrap_or_else(|| panic!("{:x}: absent from the crate's file", h.value())),
    );
    assert_eq!(
        ec.decode().strings.first().map(String::as_str),
        Some("AeccImpAlignmentSuperelevationLabeling"),
        "ln7: the class text is not the implementation class's name"
    );
    let (ra, rc) = (
        ea.raw_dwg_data.clone().unwrap_or_default(),
        ec.raw_dwg_data.clone().unwrap_or_default(),
    );
    let (rec_a, sa, ea_end) =
        ea.label_group_record_at().unwrap_or_else(|| panic!("ln7: the application's record does not decode"));
    let (rec_c, sc, ec_end) =
        ec.label_group_record_at().unwrap_or_else(|| panic!("ln7: the crate's record does not decode"));
    assert_eq!(rec_a, rec_c, "ln7: the record range's typed form differs");
    assert_eq!(
        bits_in(&ra, sa, ea_end),
        bits_in(&rc, sc, ec_end),
        "ln7: the label-group record range is not bit-identical"
    );
    let (s, c) = (
        block_start(&ra, ea.dwg_handle_bits),
        block_start(&rc, ec.dwg_handle_bits),
    );
    if s == c && ra[..s / 8] == rc[..c / 8] {
        assert_eq!(
            rc,
            ra,
            "ln7: the created record is not the application's (crate {} B, app {} B)",
            rc.len(),
            ra.len()
        );
    } else {
        assert_eq!(
            bits_in(&ra, s, ra.len() * 8),
            bits_in(&rc, c, rc.len() * 8),
            "ln7: the created record differs from the application's from the block's first byte (app {} B at bit {}, crate {} B at bit {}, first diff {})",
            ra.len(),
            s,
            rc.len(),
            c,
            first_diff_bit(&rc, &ra)
        );
    }
    assert_eq!(ra.len(), 590, "ln7: the application's created record's length");
}

/// The crate restyles the superelevation group the application's way:
/// the ln7 pair is THE isolated restyle (the target style `4134`
/// pre-exists in P1 — group `5118` already carries it — and the body
/// difference is the style word alone, bytes 588..590). From
/// `LN_ln7_1.dwg` the update carries the record's own settings, its
/// own (empty) labels and its own 527-bit class run raw, the style
/// slot set to `4134`; the crate's file gives P2 under the FULL rules
/// — the operated record equal through the reader AND byte for byte
/// (all 590), the pair rules for every other object (the application's
/// save churns two AECC streams, same lengths — C keeps T's bytes
/// there).
#[test]
fn ln7_the_crate_restyles_the_group_the_application_way() {
    let Some(dir) = cap_dir() else { return };
    check_manifest(&dir);
    let p1 = open_stage(&dir, "LN_ln7_1.dwg");
    let p2 = open_stage(&dir, "LN_ln7_2.dwg");
    // The style target pre-exists in P1 and the before-style differs.
    assert_eq!(
        arch(&p1, 0x59FD).unwrap_or_else(|| panic!("0x59FD: absent from P1")).typed_handles()[3].0,
        0x4183,
        "ln7: P1's style slot is not the create's 4183"
    );
    let record = record_at(&p1, 0x59FD).unwrap_or_else(|| panic!("0x59FD: no record"));
    let update = AlignmentLabelGroupUpdate {
        kind: AlignmentLabelGroupKind::SuperElevation,
        labels: Vec::new(),
        words: record.settings.words,
        doubles: [
            record.settings.doubles[0],
            record.settings.doubles[1],
            0.0,
            record.settings.doubles[2],
            record.settings.doubles[3],
        ],
        range: (0, 0.0, 0.0),
        increment: None,
        point_kinds: Vec::new(),
        style: Some(Handle::new(0x4134)),
        raw_run: Some((record.residual.clone(), record.residual_bits)),
    };
    let mut doc = open_stage(&dir, "LN_ln7_1.dwg");
    set_alignment_label_group(&mut doc, Handle::new(0x59FD), &update)
        .unwrap_or_else(|e| panic!("0x59FD: the restyle refused: {e}"));
    let c = save_and_reopen(&doc, "aog_ln7_restyle");

    // The FULL rules.
    assert_stage_pair(&c, &p2, &p1, &[(0x59FD, 0x59FD)], &[], "the ln7 superelevation restyle");
    assert_eq!(
        arch(&c, 0x59FD).unwrap_or_else(|| panic!("0x59FD: absent from the crate's file")).typed_handles()[3].0,
        0x4134,
        "ln7: the crate's style slot is not 4134"
    );
    // And byte for byte: the operated record's whole body.
    assert_eq!(
        arch(&c, 0x59FD).unwrap_or_else(|| panic!("0x59FD: absent from the crate's file")).raw_dwg_data,
        arch(&p2, 0x59FD).unwrap_or_else(|| panic!("0x59FD: absent from P2")).raw_dwg_data,
        "ln7: the operated record's bytes differ from P2's"
    );
}

/// The crate creates the vertical-geometry-point label group the
/// application's way: from `LN_ln6_0.dwg` the create of the
/// application's `CF88` (alignment `C1BF`, style `41F7`, layer 0) in
/// the application's own recorded form — 139 labels, each its own
/// per-label head and its own two-reference pair (profile `C1C0`,
/// alignment `C1BF`), the one profile tail pointer after them, the one bare label-set key `0x0F00B600`, words
/// `(69, 1)`, the four settings doubles `0/0/0.025/0.05` (stagger 0),
/// the class run the record's own 479 raw bits, strings[0]
/// `AeccImpAlignmentVAGeomPointLabeling` with FOUR empty strings (five
/// class texts — one more than the other kinds' four). None of that is
/// the create grammar's mapped form, so the record is given verbatim
/// (`add_alignment_label_group_with_record`: the decoded record, its
/// 282 references, its class texts). The raw bytes: the label-group
/// record range bit-identical; the envelope difference NAMED with
/// offset and class — the application's created record carries the
/// enabler protocol block (the UTF-16 string
/// `AeccDbAlignmentVAGeomPointLabeling (AeccLand130)` at bytes
/// 120..204) that the crate's writer does not reproduce (class
/// AECC_ALIGNMENT_VAGEOMPOINT_LABELING).
#[test]
fn ln6_the_crate_creates_the_group_the_application_way() {
    let Some(dir) = cap_dir() else { return };
    check_manifest(&dir);
    let p0 = open_stage(&dir, "LN_ln6_0.dwg");
    let p1 = open_stage(&dir, "LN_ln6_1.dwg");
    // The application's own record, verbatim: typed record, references,
    // class texts — all from P1's CF88.
    let record = record_at(&p1, 0xCF88).unwrap_or_else(|| panic!("0xCF88: the application's record does not decode"));
    assert_eq!(record.labels.len(), 139, "ln6: the created group's label count");
    assert_eq!(record.residual_bits, 479, "ln6: the created group's class run's bit count");
    let refs = arch(&p1, 0xCF88).unwrap_or_else(|| panic!("0xCF88: absent from P1")).typed_handles();
    assert_eq!(refs.len(), 283, "ln6: the created group's reference count (the header four, 139 labels' own pairs, the one profile tail pointer)");
    assert_eq!(refs[282], (0xC1C0, 4), "ln6: the profile tail pointer");
    assert_eq!(refs[2], (0xC1BF, 4), "ln6: the alignment slot");
    assert_eq!(refs[3], (0x41F7, 5), "ln6: the style slot");
    let strings = arch(&p1, 0xCF88).unwrap_or_else(|| panic!("0xCF88: absent from P1")).decode().strings;
    assert_eq!(
        strings.first().map(String::as_str),
        Some("AeccImpAlignmentVAGeomPointLabeling"),
        "ln6: the class text is not the implementation class's name"
    );
    assert_eq!(strings.len(), 5, "ln6: the class text stream's string count");

    // The refusals: neither mapped create serves the kind, by name.
    let mut refused = open_stage(&dir, "LN_ln6_0.dwg");
    let group = AlignmentLabelGroup {
        kind: AlignmentLabelGroupKind::VerticalGeomPoint,
        labels: Vec::new(),
        words: (69, 1),
        doubles: [0.0; 5],
        range: (0, 0.0, 0.0),
        increment: None,
        point_kinds: Vec::new(),
        guid: [0; 16],
    };
    let err = add_alignment_label_group(&mut refused, Handle::new(0xC1BF), Handle::new(0x41F7), Some("0"), &group)
        .err()
        .unwrap_or_else(|| panic!("ln6: the mapped create ACCEPTED the vertical-geometry-point kind"));
    assert!(
        format!("{err}").contains("give the record verbatim"),
        "ln6: the refusal is not the named one: {err}"
    );
    let err = add_alignment_label_group_with_raw_run(&mut refused, Handle::new(0xC1BF), Handle::new(0x41F7), Some("0"), &group, &record.residual, record.residual_bits)
        .err()
        .unwrap_or_else(|| panic!("ln6: the raw-run create ACCEPTED the vertical-geometry-point kind"));
    assert!(
        format!("{err}").contains("give the record verbatim"),
        "ln6: the raw-run refusal is not the named one: {err}"
    );

    // The create, the record verbatim.
    let mut doc = open_stage(&dir, "LN_ln6_0.dwg");
    let h = add_alignment_label_group_with_record(
        &mut doc,
        Handle::new(0xC1BF),
        Handle::new(0x41F7),
        Some("0"),
        AlignmentLabelGroupKind::VerticalGeomPoint,
        &record,
        &refs,
        strings,
    )
    .unwrap_or_else(|e| panic!("ln6: the vertical-geometry-point create refused: {e}"));
    let c = save_and_reopen(&doc, "aog_ln6_create");

    // Rule 1 and the pair rules (the created counterpart paired).
    assert_stage_pair(&c, &p1, &p0, &[(0xCF88, h.value())], &[], "the ln6 vertical-geometry-point create");

    // The raw bytes: the record range bit-identical, the envelope
    // difference named (see the test's doc).
    let (ea, ec) = (
        arch(&p1, 0xCF88).unwrap_or_else(|| panic!("0xCF88: absent from P1")),
        arch(&c, h.value()).unwrap_or_else(|| panic!("{:x}: absent from the crate's file", h.value())),
    );
    let (ra, rc) = (
        ea.raw_dwg_data.clone().unwrap_or_default(),
        ec.raw_dwg_data.clone().unwrap_or_default(),
    );
    let (_, sa, ea_end) =
        ea.label_group_record_at().unwrap_or_else(|| panic!("ln6: the application's record does not decode"));
    let (_, sc, ec_end) =
        ec.label_group_record_at().unwrap_or_else(|| panic!("ln6: the crate's record does not decode"));
    assert_eq!(
        bits_in(&ra, sa, ea_end),
        bits_in(&rc, sc, ec_end),
        "ln6: the label-group record range is not bit-identical"
    );
    let needle: Vec<u8> = "AeccDbAlignmentVAGeomPointLabeling (AeccLand130)"
        .encode_utf16()
        .flat_map(|u| u.to_le_bytes())
        .collect();
    let at = ra.windows(needle.len()).position(|w| w == needle);
    assert_eq!(at, Some(120), "ln6: the application's enabler string is not at byte 120");
    assert!(
        !rc.windows(needle.len()).any(|w| w == needle),
        "ln6: the crate's envelope unexpectedly carries the enabler string"
    );
    assert_eq!(ra.len(), 7923, "ln6: the application's created record's length");
}

/// The crate restyles the vertical-geometry-point group the
/// application's way: the ln6 pair, the target style `41FB` (P2's own
/// style slot). From `LN_ln6_1.dwg` the update carries the record's own
/// labels (empty — the raw-run form keeps them), its own settings and
/// its own 479-bit class run raw, the style slot set to `41FB`. The
/// application's stage carries MORE than the restyle — the drag of the
/// group's sub-entity 0, which the typed update does not serve and the
/// test NAMES: P2's record grows 72 bits (53095 → 53167) and zeroes the
/// dragged sub-entity's own reference pair (references 6 and 7, the
/// profile/alignment pair `C1C0`/`C1BF` → `0`/`0`), while its style
/// slot `41FB` is the restyle's only mapped change. The crate's file
/// gives P2 beside the operated record: the pair rules over every other
/// object, and the operated record asserted — the style slot `41FB`
/// (P2's own), the record through the reader P1's own (the drag not
/// served, the reference pair carried, the length P1's own 7923
/// against P2's 7934).
#[test]
fn ln6_the_crate_restyles_the_group_the_application_way() {
    let Some(dir) = cap_dir() else { return };
    check_manifest(&dir);
    let p1 = open_stage(&dir, "LN_ln6_1.dwg");
    let p2 = open_stage(&dir, "LN_ln6_2.dwg");
    // The named stage facts: P2's style slot, and P2's drag of
    // sub-entity 0 (the grown record, the zeroed sub-entity pair).
    assert_eq!(
        arch(&p1, 0xCF88).unwrap_or_else(|| panic!("0xCF88: absent from P1")).typed_handles()[3].0,
        0x41F7,
        "ln6: P1's style slot is not the create's 41F7"
    );
    assert_eq!(
        arch(&p2, 0xCF88).unwrap_or_else(|| panic!("0xCF88: absent from P2")).typed_handles()[3].0,
        0x41FB,
        "ln6: P2's style slot is not the restyle's 41FB"
    );
    assert_eq!(
        arch(&p2, 0xCF88).unwrap_or_else(|| panic!("0xCF88: absent from P2")).typed_handles()[6],
        (0, 4),
        "ln6: P2's dragged sub-entity's profile reference is not zeroed"
    );
    assert_eq!(
        arch(&p2, 0xCF88).unwrap_or_else(|| panic!("0xCF88: absent from P2")).typed_handles()[7],
        (0, 5),
        "ln6: P2's dragged sub-entity's alignment reference is not zeroed"
    );
    let (_, _, p1_end) = arch(&p1, 0xCF88).unwrap_or_else(|| panic!("0xCF88: absent from P1")).label_group_record_at().unwrap_or_else(|| panic!("0xCF88: P1's record does not decode"));
    let (_, _, p2_end) = arch(&p2, 0xCF88).unwrap_or_else(|| panic!("0xCF88: absent from P2")).label_group_record_at().unwrap_or_else(|| panic!("0xCF88: P2's record does not decode"));
    assert_eq!(p1_end, 56012, "ln6: P1's record range's end bit");
    assert_eq!(p2_end, 56084, "ln6: P2's record range's end bit (the drag's 72 bits)");

    let record = record_at(&p1, 0xCF88).unwrap_or_else(|| panic!("0xCF88: no record"));
    let update = AlignmentLabelGroupUpdate {
        kind: AlignmentLabelGroupKind::VerticalGeomPoint,
        labels: Vec::new(),
        words: record.settings.words,
        doubles: [
            record.settings.doubles[0],
            record.settings.doubles[1],
            0.0,
            record.settings.doubles[2],
            record.settings.doubles[3],
        ],
        range: (0, 0.0, 0.0),
        increment: None,
        point_kinds: Vec::new(),
        style: Some(Handle::new(0x41FB)),
        raw_run: Some((record.residual.clone(), record.residual_bits)),
    };
    let mut doc = open_stage(&dir, "LN_ln6_1.dwg");
    set_alignment_label_group(&mut doc, Handle::new(0xCF88), &update)
        .unwrap_or_else(|e| panic!("0xCF88: the restyle refused: {e}"));
    let c = save_and_reopen(&doc, "aog_ln6_restyle");

    // The pair rules over every object beside the operated record; the
    // operated record's own asserts follow (the drag named above).
    assert_stage_others(&c, &p2, &p1, &[(0xCF88, 0xCF88)], &[], "the ln6 vertical-geometry-point restyle");
    let (ra1, rc, ra2) = (
        arch(&p1, 0xCF88).unwrap_or_else(|| panic!("0xCF88: absent from P1")),
        arch(&c, 0xCF88).unwrap_or_else(|| panic!("0xCF88: absent from the crate's file")),
        arch(&p2, 0xCF88).unwrap_or_else(|| panic!("0xCF88: absent from P2")),
    );
    assert_eq!(
        rc.typed_handles()[3].0,
        ra2.typed_handles()[3].0,
        "ln6: the crate's style slot is not P2's 41FB"
    );
    // The record through the reader: P1's own — the restyle serves the
    // style slot alone; the drag is the application's, named above.
    let (rec_c, sc, _ec_end) = rc
        .label_group_record_at()
        .unwrap_or_else(|| panic!("0xCF88: the crate's record does not decode"));
    let (rec_1, _s1, _) = ra1
        .label_group_record_at()
        .unwrap_or_else(|| panic!("0xCF88: P1's record does not decode"));
    let (_, s2, _) = ra2
        .label_group_record_at()
        .unwrap_or_else(|| panic!("0xCF88: P2's record does not decode"));
    assert_eq!(rec_c, rec_1, "ln6: the crate's record is not P1's own (the drag must not be served)");
    let (raw_c, _raw_1, raw_2) = (
        rc.raw_dwg_data.clone().unwrap_or_default(),
        ra1.raw_dwg_data.clone().unwrap_or_default(),
        ra2.raw_dwg_data.clone().unwrap_or_default(),
    );
    assert_eq!(raw_c.len(), 7923, "ln6: the crate's operated record's length (P1's own)");
    assert_eq!(raw_2.len(), 7934, "ln6: P2's operated record's length (the drag's own growth)");
    assert_eq!(s2, 2917, "ln6: P2's record range's start bit");
    assert_eq!(sc, 2917, "ln6: the crate's record range's start bit");
    // And the rest of P2's own edit, named: the drag's anchor pair
    // appended after the record's own references (the crate's record
    // keeps P1's 283, the style word alone is the restyle's change).
    assert_eq!(ra2.typed_handles().len(), 285, "ln6: P2's reference count (the anchor pair appended)");
    assert_eq!(ra2.typed_handles()[283], (0xC1BF, 5), "ln6: P2's anchor pair's alignment pointer");
    assert_eq!(ra2.typed_handles()[284], (0xC1C0, 4), "ln6: P2's anchor pair's profile pointer");
    assert_eq!(rc.typed_handles().len(), 283, "ln6: the crate's reference count (P1's own)");
}

/// The crate creates the cant label group the application's way: from
/// `LN_ln8_0.dwg` the create of the application's `202C332` (alignment
/// `2029C80`, style `202B688`, layer 0) in the application's own
/// recorded form — no labels, the one bare label-set key `0x0F00B602`,
/// words `(69, 1)`, the four settings doubles `0/0/0.025/0.05` (stagger
/// 0), the class run the record's own 255 raw bits and strings[0]
/// `AeccImpAlignmentCantLabeling` with three empty strings — the ln3
/// station-equation create's own shape, one class over. The raw bytes:
/// the label-group record range bit-identical, and the writer now
/// reproduces the application's graphic-image section itself (the
/// enabler block, the DB class word `AeccDbAlignmentCantLabeling
/// (AeccLand130)` at its head — two bytes on from the other kinds',
/// the cant record's handle costing four bytes — the recorded per-kind
/// form the oracle carries), so the created record is asserted equal
/// to the application's own from the block's first byte to the end of
/// the raw data, each at its own block offset; where the bytes before
/// the block are equal too, the complete raw data is asserted. The
/// mapped create refuses the kind
/// by name; the kind refuses labels; and no update is recorded for the
/// kind — the ln8 application stage's restyle threw — so
/// `set_alignment_label_group` refuses it by name (asserted here on
/// the record given raw).
#[test]
fn ln8_the_crate_creates_the_group_the_application_way() {
    let Some(dir) = cap_dir() else { return };
    check_manifest(&dir);
    let p0 = open_stage(&dir, "LN_ln8_0.dwg");
    let p1 = open_stage(&dir, "LN_ln8_1.dwg");
    let record = record_at(&p1, 0x202C332).unwrap_or_else(|| panic!("0x202C332: the application's record does not decode"));
    assert_eq!(record.residual_bits, 255, "ln8: the application's class run's bit count");
    assert_eq!(record.labels.len(), 0, "ln8: the created group holds labels");
    let group = AlignmentLabelGroup {
        kind: AlignmentLabelGroupKind::Cant,
        labels: Vec::new(),
        words: (69, 1),
        doubles: [0.0, 0.0, 0.0, 0.025, 0.05],
        range: (0, 0.0, 0.0),
        increment: None,
        point_kinds: Vec::new(),
        guid: [0; 16],
    };

    // The refusals: the mapped create does not serve the cant kind —
    // its class run is not mapped, by name; the kind refuses labels;
    // and it takes no update.
    let mut refused = open_stage(&dir, "LN_ln8_0.dwg");
    let err = add_alignment_label_group(&mut refused, Handle::new(0x2029C80), Handle::new(0x202B688), Some("0"), &group)
        .err()
        .unwrap_or_else(|| panic!("ln8: the mapped create ACCEPTED the cant kind"));
    assert!(
        format!("{err}").contains("class run is not mapped"),
        "ln8: the refusal is not the named one: {err}"
    );
    let err = add_alignment_label_group_with_raw_run(
        &mut refused,
        Handle::new(0x2029C80),
        Handle::new(0x202B688),
        Some("0"),
        &AlignmentLabelGroup { labels: vec![AlignmentGroupLabel::default()], ..group.clone() },
        &record.residual,
        record.residual_bits,
    )
    .err()
    .unwrap_or_else(|| panic!("ln8: the raw-run create ACCEPTED labels for the cant kind"));
    assert!(
        format!("{err}").contains("no recorded label form"),
        "ln8: the labels refusal is not the named one: {err}"
    );
    let mut refused2 = open_stage(&dir, "LN_ln8_1.dwg");
    let err = set_alignment_label_group(
        &mut refused2,
        Handle::new(0x202C332),
        &AlignmentLabelGroupUpdate {
            kind: AlignmentLabelGroupKind::Cant,
            labels: Vec::new(),
            words: (69, 1),
            doubles: [0.0; 5],
            range: (0, 0.0, 0.0),
            increment: None,
            point_kinds: Vec::new(),
            style: Some(Handle::new(0x202B688)),
            raw_run: Some((record.residual.clone(), record.residual_bits)),
        },
    )
    .err()
    .unwrap_or_else(|| panic!("ln8: the update ACCEPTED the cant kind"));
    assert!(
        format!("{err}").contains("takes no update"),
        "ln8: the update refusal is not the named one: {err}"
    );

    // The create, the class run given raw, on the application's own
    // layer (the app record's layer, a named one — not 0).
    let layer = layer_of(&p1, 0x202C332);
    let mut doc = open_stage(&dir, "LN_ln8_0.dwg");
    let h = add_alignment_label_group_with_raw_run(
        &mut doc,
        Handle::new(0x2029C80),
        Handle::new(0x202B688),
        Some(layer.as_str()),
        &group,
        &record.residual,
        record.residual_bits,
    )
    .unwrap_or_else(|e| panic!("ln8: the cant create refused: {e}"));
    let c = save_and_reopen(&doc, "aog_ln8_create");

    // Rule 1 and the pair rules (the created counterpart paired).
    assert_stage_pair(&c, &p1, &p0, &[(0x202C332, h.value())], &[], "the ln8 cant create");

    // The raw bytes: the record range bit-identical, the envelope
    // difference named (see the test's doc).
    let (ea, ec) = (
        arch(&p1, 0x202C332).unwrap_or_else(|| panic!("0x202C332: absent from P1")),
        arch(&c, h.value()).unwrap_or_else(|| panic!("{:x}: absent from the crate's file", h.value())),
    );
    assert_eq!(
        ec.decode().strings.first().map(String::as_str),
        Some("AeccImpAlignmentCantLabeling"),
        "ln8: the class text is not the implementation class's name"
    );
    let (ra, rc) = (
        ea.raw_dwg_data.clone().unwrap_or_default(),
        ec.raw_dwg_data.clone().unwrap_or_default(),
    );
    let (rec_a, sa, ea_end) =
        ea.label_group_record_at().unwrap_or_else(|| panic!("ln8: the application's record does not decode"));
    let (rec_c, sc, ec_end) =
        ec.label_group_record_at().unwrap_or_else(|| panic!("ln8: the crate's record does not decode"));
    assert_eq!(rec_a, rec_c, "ln8: the record range's typed form differs");
    assert_eq!(
        bits_in(&ra, sa, ea_end),
        bits_in(&rc, sc, ec_end),
        "ln8: the label-group record range is not bit-identical"
    );
    let (s, c) = (
        block_start(&ra, ea.dwg_handle_bits),
        block_start(&rc, ec.dwg_handle_bits),
    );
    if s == c && ra[..s / 8] == rc[..c / 8] {
        assert_eq!(
            rc,
            ra,
            "ln8: the created record is not the application's (crate {} B, app {} B)",
            rc.len(),
            ra.len()
        );
    } else {
        assert_eq!(
            bits_in(&ra, s, ra.len() * 8),
            bits_in(&rc, c, rc.len() * 8),
            "ln8: the created record differs from the application's from the block's first byte (app {} B at bit {}, crate {} B at bit {}, first diff {})",
            ra.len(),
            s,
            rc.len(),
            c,
            first_diff_bit(&rc, &ra)
        );
    }
    assert_eq!(ra.len(), 525, "ln8: the application's created record's length");
}
