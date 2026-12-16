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

use acadrust::classes::civil::create::remove_alignment_label_group;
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

fn arch(doc: &CadDocument, handle: u64) -> Option<acadrust::classes::arch::ArchEntityData> {
    doc.entities().find_map(|e| match e {
        EntityType::Extended(x) if x.common.handle.value() == handle => match &x.data {
            ExtendedEntityData::Arch(a) => Some(a.clone()),
            _ => None,
        },
        _ => None,
    })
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
                ExtendedEntityData::Arch(a) if a.dxf_name.starts_with("AECC_") => {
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
            if let ExtendedEntityData::Arch(a) = &x.data {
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
        let ExtendedEntityData::Arch(a) = &x.data else { continue };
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

    // Rule 1 — the operated records: the typed read (every field), the
    // reference list (positions equal; a position may name the paired
    // counterpart of the application's own created object), the layer
    // and the stations.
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

    // Rule 2 — every other family record equals A's byte for byte; where
    // it does not, the SAME difference stands in the application's own
    // pair (A against T) and C keeps T's bytes there.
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
