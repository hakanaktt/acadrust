//! Proof tests on the application's own stages: the profile label-group
//! rows (17, 18, 19, 21, 22) of the ptalign lane — the five creates of
//! the `proflabels` stages P0–P1, the restyle and erase of P1–P3, and
//! the `pfgroups` stages P0–P7 (the two deltas-only restyles, the
//! increment edit, the four single-group erases), the application's own
//! restyle with a change of the crest and sag groups (lane
//! `series5groups`'s `LN_proflabels_restyle_crest_2_stage` /
//! `_sag_2_stage`), replayed through this crate's own writers (`add_valignment_station_label_group`,
//! `add_valignment_curve_label_group`, `set_valignment_label_group`,
//! `set_valignment_minor_station_interval`, `remove_valignment_label_group`).
//!
//! The three-column equality every test asserts (the lane brief's §3):
//! for a transition T → A (the application's before- and after-stage)
//! and C (T with the crate's operation applied, the application's own
//! parameters),
//!   1. the operated records: the typed read (every field) and the
//!      reference list of C's record equal A's counterpart's — the same
//!      handle for an edit; for a create the counterpart by creation
//!      order (the crate allocates its own handles: a NAMED difference,
//!      never a failure); where a record's typed read differs, the
//!      application's own save-time label-key rewrite (the LA report's
//!      gap B) is the named exception: the SAME difference must stand
//!      in the application's own pair and C keeps the before-stage's
//!      record bytes, the edit itself proven by the references;
//!   2. every other record of the label-group classes and their labels
//!      in C equals A's byte for byte; where it does not, the SAME
//!      difference must stand in the application's own pair (A against
//!      T) — the application's save-time behavior, listed by handle;
//!   3. the AECC handle sets of C and A differ by the application's save
//!      churn only (objects the save prunes or recreates at new
//!      handles), each one verified in the application's own pair and
//!      listed by handle;
//!   4. the whole-file AECC census equals the after-stage's, the churn
//!      aside.
//!
//! The named differences of this file:
//!   * the crate's own handles for the created groups and styles (rule
//!     1's create clause): the application's P1 groups sit at `23CF`,
//!     `23D0`, `23D1`, `23D2`, `23D3`; the crate's are allocated at
//!     create time and paired by creation order. The same holds for the
//!     three label styles the restyle transition adds: the application's
//!     P2 holds them at `130`, `133`, `136`, the crate adds its own
//!     (`add_new_label_style`, the producer's kinds and names) and the
//!     style-ref slot pairs by creation order;
//!   * the pfgroups increment edit (P2 → P3, `23D0`,
//!     increment 5 → 10) is the minor station group's count-changing
//!     re-lay, written by `set_valignment_minor_station_interval` (the
//!     replay: `the_crate_relays_the_increment_like_the_application`) —
//!     the application's own pair reads labels 315 → 149, references
//!     636 → 304, stations 5.0–1655.0 → 10.0–1650.0;
//!     `ValignmentLabelGroupUpdate` still carries only the labels'
//!     overrides, the style and the anchor, and
//!     `set_valignment_label_group` refuses an update whose overrides
//!     count differs from the record's label count (the re-lay is its
//!     own writer, by name).
//!
//! The stage folders are gated by the environment variables `PLG_CAP_DIR`
//! (the `appcheck3` capture folder) and `PFG_CAP_DIR` (the `appcheck9`
//! folder): every test returns early when ITS variable is unset, and
//! every stage's md5 is verified against the folder's `MANIFEST.md5`
//! before anything reads it — with the variable naming an empty folder,
//! every test fails.
#![cfg(feature = "civil")]

use acadrust::classes::aec::civil::create::{
    add_new_label_style, add_valignment_curve_label_group, add_valignment_station_label_group,
    remove_valignment_label_group, set_valignment_label_group, set_valignment_minor_station_interval,
    ClassRun, CurveKind, CurveLabelGroup, NewLabelKind, StationLabelGroup, StationLabelGroupKind,
    ValignmentLabelGroupUpdate,
};
use acadrust::classes::aec::civil::LabelGroupRecord;
use acadrust::entities::{EntityType, ExtendedEntityData};
use acadrust::io::dwg::{DwgReader, DwgWriter};
use acadrust::types::Handle;
use acadrust::CadDocument;
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::PathBuf;

/// The label-group classes and their label classes (the records rule 2
/// byte-compares).
const FAMILY: [&str; 13] = [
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
];

/// The `proflabels` stages (`PLG_CAP_DIR`'s `MANIFEST.md5` spells their
/// digests).
const STAGES_PROF: [&str; 4] = [
    "P0_proflabels_0.dwg",
    "P1_proflabels_1.dwg",
    "P2_proflabels_2.dwg",
    "P3_proflabels_3.dwg",
];

/// The `pfgroups` stages (`PFG_CAP_DIR`'s `MANIFEST.md5`).
const STAGES_PFG: [&str; 8] = [
    "P0_pfgroups_0.dwg",
    "P1_pfgroups_1.dwg",
    "P2_pfgroups_2.dwg",
    "P3_pfgroups_3.dwg",
    "P4_pfgroups_4.dwg",
    "P5_pfgroups_5.dwg",
    "P6_pfgroups_6.dwg",
    "P7_pfgroups_7.dwg",
];

/// The curve groups' restyle-with-change stages (the same `PLG_CAP_DIR`
/// folder's `MANIFEST.md5` spells their digests): lane `series5groups`'s
/// application edits — from `P2_proflabels_2.dwg` the application added
/// the curve style "LN PCurve B 2" and restyled the crest `23D2` and the
/// sag `23D3` from their own `142` to it.
const STAGES_PROF_CURVE_UPDATE: [&str; 3] = [
    "P2_proflabels_2.dwg",
    "LN_proflabels_restyle_crest_2_stage.dwg",
    "LN_proflabels_restyle_sag_2_stage.dwg",
];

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

/// Verifies the given stages' md5s against the folder's `MANIFEST.md5` —
/// before anything reads them. A missing manifest or entry, or a
/// differing digest, is the failure (the folder's capture is the oracle;
/// a test that reads other bytes proves nothing).
fn check_manifest(dir: &std::path::Path, stages: &[&str]) {
    let manifest_path = dir.join("MANIFEST.md5");
    let manifest = std::fs::read_to_string(&manifest_path)
        .unwrap_or_else(|e| panic!("{}: no MANIFEST.md5 to verify the stages against: {e}", manifest_path.display()));
    for name in stages {
        let mut recorded = None;
        for line in manifest.lines() {
            let mut it = line.split_whitespace();
            let (digest, file) = (it.next(), it.next());
            if file == Some(*name) {
                recorded = Some(digest.expect("manifest entry without a digest").to_string());
                break;
            }
        }
        let recorded = recorded.unwrap_or_else(|| panic!("{}: the manifest holds no entry for {name}", manifest_path.display()));
        let bytes = std::fs::read(dir.join(name)).unwrap_or_else(|e| panic!("{name}: unreadable: {e}"));
        assert_eq!(
            md5_hex(&bytes),
            recorded,
            "{name}: the stage's md5 differs from the manifest's — the capture is the oracle"
        );
    }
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
    let path = std::env::temp_dir().join(format!("ptalign_c_{tag}_{}.dwg", std::process::id()));
    DwgWriter::write_to_file(&path, doc).unwrap_or_else(|e| panic!("{tag}: write failed: {e}"));
    DwgReader::from_file(&path)
        .unwrap_or_else(|e| panic!("{tag}: reopen: {e}"))
        .read()
        .unwrap_or_else(|e| panic!("{tag}: reopen parse: {e}"))
}

// ---- the column helpers (the compare harness of the alignment file) ----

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

fn refs_of(doc: &CadDocument, handle: u64) -> Vec<(u64, u8)> {
    arch(doc, handle).map(|a| a.typed_handles()).unwrap_or_default()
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
        map.insert(
            x.common.handle.value(),
            FamilyRec {
                dxf: a.dxf_name.clone(),
                raw,
            },
        );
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
/// crate handle) for the operated records — creations paired by
/// creation order, edits at the same handle, erases absent on both
/// sides. `created_styles` are the label-style pairs the transition's
/// style adds produced (the application's handle vs the crate's, by
/// creation order): they pair in the handle sets and in the operated
/// records' reference slots, and are compared by class and layer —
/// their own bodies are the create-order form, a named difference.
/// `unpaired_added` names the application's own additions that have NO
/// crate counterpart (the named gaps, asserted present in A and absent
/// in C).
fn assert_stage_pair(
    c: &CadDocument,
    a: &CadDocument,
    t: &CadDocument,
    pairs: &[(u64, u64)],
    created_styles: &[(u64, u64)],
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
    let (hc, ht) = (aecc_handles(c), aecc_handles(t));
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
            pairs.iter().any(|&(x, _)| x == ah) || created_styles.iter().any(|&(x, _)| x == ah),
            "{what}: the application's addition {ah:#x} ({}) has no crate counterpart in the pairs",
            ha.get(&ah).map(String::as_str).unwrap_or("?")
        );
    }
    for &ch in &added_c {
        assert!(
            pairs.iter().any(|&(_, x)| x == ch) || created_styles.iter().any(|&(_, x)| x == ch),
            "{what}: the crate's addition {ch:#x} ({}) is not in the pairs",
            hc.get(&ch).map(String::as_str).unwrap_or("?")
        );
    }

    // The pairing map for the reference slots: every created object's
    // application handle names its crate counterpart.
    let mut sub: std::collections::HashMap<u64, u64> = pairs.iter().copied().collect();
    for &(x, y) in created_styles {
        sub.insert(x, y);
    }

    // Rule 1 — the operated records: the typed read (every field), the
    // reference list (positions equal; a position may name the paired
    // counterpart of an application-created object), the layer and the
    // stations. The created styles: presence only — they are dictionary
    // objects, not entities, their pairing is by creation order (named),
    // and their identity is proven where they are used (the restyled
    // group's hard style slot, in the reference check below).
    for &(x, y) in created_styles {
        assert!(
            arch(a, x).is_some() || a.objects.contains_key(&Handle::new(x)),
            "{what}: the application's style {x:#x} is missing in A"
        );
        assert!(
            arch(c, y).is_some() || c.objects.contains_key(&Handle::new(y)),
            "{what}: the crate's style {y:#x} is missing in C"
        );
    }
    for &(ah, ch) in pairs {
        let (ea, ec) = (arch(a, ah), arch(c, ch));
        match (ea, ec) {
            (None, None) => {} // the erase: the record is gone on both sides
            (Some(ea), Some(ec)) => {
                assert_eq!(ea.dxf_name, ec.dxf_name, "{what}: {ah:#x} <-> {ch:#x}: the class differs");
                assert_eq!(layer_of(a, ah), layer_of(c, ch), "{what}: {ah:#x} <-> {ch:#x}: the layer differs");
                let (ra, rc) = (
                    ea.label_group_record_at().map(|(r, _, _)| r),
                    ec.label_group_record_at().map(|(r, _, _)| r),
                );
                match (ra, rc) {
                    (Some(ra), Some(rc)) if ra == rc => {}
                    (Some(ra), Some(rc)) => {
                        // The application's save-time rewrite (the LA
                        // report's gap B): where C's record differs from
                        // A's, the SAME difference must stand in the
                        // application's own pair (A against T) and C
                        // keeps T's record bytes (the edit's bit-for-bit
                        // carry) — the operated edit itself is proven by
                        // the references and stations below.
                        let Some(rt) = record_at(t, ah) else {
                            panic!("{what}: {ah:#x}: C's record differs from A's and T holds none — an unnamed difference");
                        };
                        assert_ne!(
                            rt, ra,
                            "{what}: {ah:#x}: C's record differs from A's but the application's own pair holds them equal — an unnamed difference"
                        );
                        assert_eq!(
                            rc, rt,
                            "{what}: {ah:#x}: C's record matches neither A's nor T's — an unnamed difference"
                        );
                    }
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
                            || pairs.iter().any(|&(x, y)| x == *vch && y == *vah)
                            || created_styles.iter().any(|&(x, y)| x == *vch && y == *vah));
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
        if pairs.iter().any(|&(x, _y)| x == *h) || created_styles.iter().any(|&(x, _y)| x == *h) {
            continue; // the operated records: rule 1 above; the styles: their own clause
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

// ---- the gates ----

fn plg_dir() -> Option<PathBuf> {
    std::env::var_os("PLG_CAP_DIR").map(PathBuf::from)
}

fn pfg_dir() -> Option<PathBuf> {
    std::env::var_os("PFG_CAP_DIR").map(PathBuf::from)
}

// ---- the tests ----

/// The manifest gate itself: every stage of both folders verifies before
/// anything reads them.
#[test]
fn the_stages_verify_against_the_manifest() {
    if let Some(dir) = plg_dir() {
        check_manifest(&dir, &STAGES_PROF);
    }
    if let Some(dir) = pfg_dir() {
        check_manifest(&dir, &STAGES_PFG);
    }
}

/// The crate creates the five groups the application's way: from P0,
/// the major-station `23CF` (68 labels, style `6DD`), the minor-station
/// `23D0` (315 labels, style `6E2`, created THROUGH the pre-existing
/// major group `1043` — its record carries the major's own profile
/// `0xD32`), the horizontal-geometry-point `23D1` (8 labels, style
/// `6E7`), and the crest/sag pair `23D2`/`23D3` (the zero-label curve
/// shape, style `142`) — the parameters exactly as the producer example
/// builds them from the application's own records (the class run
/// carried verbatim out of the residual); rule (1)–(4) against P1.
#[test]
fn the_crate_creates_the_five_groups_the_application_way() {
    let Some(dir) = plg_dir() else { return };
    check_manifest(&dir, &STAGES_PROF);
    let p1 = open_stage(&dir, "P1_proflabels_1.dwg");
    let mut doc = open_stage(&dir, "P0_proflabels_0.dwg");
    let want_styles: [(&str, u64, u64); 5] = [
        ("AECC_VALIGNMENT_STATION_LABEL_GROUP", 0x23CF, 0x6DD),
        ("AECC_VALIGNMENT_MINOR_STATION_LABEL_GROUP", 0x23D0, 0x6E2),
        ("AECC_VALIGNMENT_HAGEOMPOINT_LABEL_GROUP", 0x23D1, 0x6E7),
        ("AECC_VALIGNMENT_CRESTCURVE_LABEL_GROUP", 0x23D2, 0x142),
        ("AECC_VALIGNMENT_SAGCURVE_LABEL_GROUP", 0x23D3, 0x142),
    ];
    let mut created: Vec<(u64, u64)> = Vec::new();
    for (dxf, app, want_style) in want_styles {
        let r = record_at(&p1, app).unwrap_or_else(|| panic!("{app:#x}: no record in P1"));
        let rf = refs_of(&p1, app);
        let (profile, style, view) = (Handle::new(rf[2].0), Handle::new(rf[3].0), Handle::new(rf[4].0));
        if dxf == "AECC_VALIGNMENT_MINOR_STATION_LABEL_GROUP" {
            // The app created the minor group THROUGH the pre-existing
            // major group, so its record carries the major group's OWN
            // profile — 1043's refs[2], not the script's 0xD13.
            let maj = refs_of(&p1, 0x1043);
            assert_eq!(profile.value(), maj[2].0, "{app:#x}: the minor's profile against its parent major 1043");
        } else {
            assert_eq!(profile.value(), 0xD13, "{app:#x}: the profile against the application's script");
        }
        assert_eq!(view.value(), 0xD18, "{app:#x}: the view against the application's script");
        assert_eq!(style.value(), want_style, "{app:#x}: the style against the capture");
        let layer = layer_of(&p1, app);
        let h = if dxf != "AECC_VALIGNMENT_CRESTCURVE_LABEL_GROUP" && dxf != "AECC_VALIGNMENT_SAGCURVE_LABEL_GROUP" {
            let kind = match dxf {
                "AECC_VALIGNMENT_STATION_LABEL_GROUP" => StationLabelGroupKind::Station,
                "AECC_VALIGNMENT_MINOR_STATION_LABEL_GROUP" => StationLabelGroupKind::MinorStation,
                _ => StationLabelGroupKind::HAGeomPoint,
            };
            let group = StationLabelGroup {
                kind,
                tag: r.tag,
                tag_bits: r.tag_bits,
                guid: r.guid,
                word: r.word,
                bits: r.bits,
                class_word: r.class_word,
                labels: r.labels.clone(),
                keys: r.settings.keys.clone(),
                words: r.settings.words,
                doubles: r.settings.doubles,
                stagger: r.settings.stagger,
                class_run: ClassRun { bytes: r.residual.clone(), bits: r.residual_bits },
            };
            add_valignment_station_label_group(&mut doc, profile, style, view, Some(&layer), &group)
                .unwrap_or_else(|e| panic!("{app:#x}: {dxf} create refused: {e}"))
                .value()
        } else {
            assert!(r.labels.is_empty(), "{app:#x}: the app's curve record carries labels — a named difference");
            let kind = if dxf.starts_with("AECC_VALIGNMENT_CREST") { CurveKind::Crest } else { CurveKind::Sag };
            let group = CurveLabelGroup {
                kind,
                keys: r.settings.keys.clone(),
                words: r.settings.words,
                doubles: r.settings.doubles,
                stagger: r.settings.stagger,
                class_run: ClassRun { bytes: r.residual.clone(), bits: r.residual_bits },
            };
            add_valignment_curve_label_group(&mut doc, profile, style, view, Some(&layer), &group)
                .unwrap_or_else(|e| panic!("{app:#x}: {dxf} create refused: {e}"))
                .value()
        };
        created.push((app, h));
    }
    let c = save_and_reopen(&doc, "plg_creates");
    let p0 = open_stage(&dir, "P0_proflabels_0.dwg");
    assert_stage_pair(&c, &p1, &p0, &created, &[], &[], "the proflabels creates");
}

/// The crate restyles and erases the application's way: the `proflabels`
/// restyle (P1 → P2, LA-2) — three label styles added
/// (`add_new_label_style`, the producer's kinds and names, the
/// application's `130`/`133`/`136` paired by creation order), the three
/// groups restyled to them (`23CF`→major, `23D0`→minor, `23D1`→geo
/// point) and the crest/sag pair restyled to its own `142` (the
/// zero-change set) through `set_valignment_label_group` with the
/// deltas-only update — and the erase (P2 → P3) of `23CF` through
/// `remove_valignment_label_group`; rule (1)–(4) each.
#[test]
fn the_crate_restyles_and_erases_like_the_application() {
    let Some(dir) = plg_dir() else { return };
    check_manifest(&dir, &STAGES_PROF);
    // The restyle over P1.
    let mut doc = open_stage(&dir, "P1_proflabels_1.dwg");
    let mut targets: Vec<u64> = Vec::new();
    for (kind, name) in [
        (NewLabelKind::ProfileMajorStation, "MCPT P Major B"),
        (NewLabelKind::ProfileMinorStation, "MCPT P Minor B"),
        (NewLabelKind::ProfileHorizontalGeometryPoint, "MCPT P GeoPoint B"),
    ] {
        let sty = add_new_label_style(&mut doc, kind, name, |_| {})
            .unwrap_or_else(|e| panic!("the style add '{name}' refused: {e}"));
        targets.push(sty.value());
    }
    let plan: [(u64, usize, u64); 5] = [
        (0x23CF, 0, 0x6DD),
        (0x23D0, 1, 0x6E2),
        (0x23D1, 2, 0x6E7),
        (0x23D2, usize::MAX, 0x142),
        (0x23D3, usize::MAX, 0x142),
    ];
    for (app, sty_idx, old_style) in plan {
        let target = if sty_idx == usize::MAX { Handle::new(old_style) } else { Handle::new(targets[sty_idx]) };
        let n = record_at(&doc, app).unwrap_or_else(|| panic!("{app:#x}: no record")).labels.len();
        let update = ValignmentLabelGroupUpdate { overrides: vec![Vec::new(); n], style: Some(target), anchor: None };
        set_valignment_label_group(&mut doc, Handle::new(app), &update)
            .unwrap_or_else(|e| panic!("{app:#x}: the restyle to {:#x} refused: {e}", target.value()));
    }
    let c = save_and_reopen(&doc, "plg_restyle");
    let p2 = open_stage(&dir, "P2_proflabels_2.dwg");
    let p1t = open_stage(&dir, "P1_proflabels_1.dwg");
    let styles: Vec<(u64, u64)> = [0x130, 0x133, 0x136].iter().copied().zip(targets).collect();
    assert_stage_pair(
        &c,
        &p2,
        &p1t,
        &plan.iter().map(|&(app, _i, _s)| (app, app)).collect::<Vec<_>>(),
        &styles,
        &[],
        "the proflabels restyle",
    );
    // The erase over P2.
    let mut doc = open_stage(&dir, "P2_proflabels_2.dwg");
    remove_valignment_label_group(&mut doc, Handle::new(0x23CF))
        .unwrap_or_else(|e| panic!("the erase of 23CF refused: {e}"));
    let c = save_and_reopen(&doc, "plg_erase");
    let p3 = open_stage(&dir, "P3_proflabels_3.dwg");
    let p2t = open_stage(&dir, "P2_proflabels_2.dwg");
    assert_stage_pair(&c, &p3, &p2t, &[(0x23CF, 0x23CF)], &[], &[], "the proflabels erase of 23CF");
}

/// The crate restyles like the application on the `pfgroups` stages:
/// P0 → P1 (`23D0`, style `133` → the file's own `6E2`) and P1 → P2
/// (`23D1`, `136` → `6E7`), each through `set_valignment_label_group`
/// with the deltas-only update (the labels' overrides carried empty,
/// the anchor untouched); rule (1)–(4) each.
#[test]
fn the_crate_restyles_like_the_application() {
    let Some(dir) = pfg_dir() else { return };
    check_manifest(&dir, &STAGES_PFG);
    for (t_name, a_name, app, target) in [
        ("P0_pfgroups_0.dwg", "P1_pfgroups_1.dwg", 0x23D0_u64, 0x6E2_u64),
        ("P1_pfgroups_1.dwg", "P2_pfgroups_2.dwg", 0x23D1, 0x6E7),
    ] {
        let mut doc = open_stage(&dir, t_name);
        let n = record_at(&doc, app).unwrap_or_else(|| panic!("{app:#x}: no record in {t_name}")).labels.len();
        let update = ValignmentLabelGroupUpdate {
            overrides: vec![Vec::new(); n],
            style: Some(Handle::new(target)),
            anchor: None,
        };
        set_valignment_label_group(&mut doc, Handle::new(app), &update)
            .unwrap_or_else(|e| panic!("{t_name}: the restyle of {app:#x} to {target:#x} refused: {e}"));
        let c = save_and_reopen(&doc, &format!("pfg_restyle_{app:x}"));
        let a = open_stage(&dir, a_name);
        let t = open_stage(&dir, t_name);
        assert_stage_pair(&c, &a, &t, &[(app, app)], &[], &[], &format!("the pfgroups restyle of {app:#x} ({t_name} -> {a_name})"));
    }
}

/// The pfgroups increment edit (P2 → P3, `23D0`, the station interval
/// 5 → 10) is the profile minor-station label group's count-changing
/// re-lay, written by `set_valignment_minor_station_interval` — its
/// replay against the application's own after-stage is
/// `the_crate_relays_the_increment_like_the_application`. This test
/// asserts the pair's recorded facts and what still holds of the
/// update writer's contract:
///   * the application's own pair decodes as recorded — labels 315 →
///     149, references 636 → 304, stations 5.0–1655.0 → 10.0–1650.0,
///     the raw streams differ;
///   * `ValignmentLabelGroupUpdate` still carries only the labels'
///     overrides, the style and the anchor — the re-lay is its own
///     writer (the struct's own definition is the proof);
///   * an update whose overrides count differs from the record's label
///     count (149, the application's after-count) is REFUSED, by name;
///   * a valid update (the record's own count, the style and anchor
///     carried) succeeds and changes nothing — the saved record still
///     holds 315 labels, 636 references and the 5.0–1655.0 stations.
#[test]
fn the_crate_changes_the_increment_like_the_application() {
    let Some(dir) = pfg_dir() else { return };
    check_manifest(&dir, &STAGES_PFG);
    let p2 = open_stage(&dir, "P2_pfgroups_2.dwg");
    let p3 = open_stage(&dir, "P3_pfgroups_3.dwg");
    // The application's own pair, decoded: the re-lay's named facts.
    let r2 = record_at(&p2, 0x23D0).unwrap_or_else(|| panic!("23D0: no record in P2"));
    let r3 = record_at(&p3, 0x23D0).unwrap_or_else(|| panic!("23D0: no record in P3"));
    assert_eq!(r2.labels.len(), 315, "P2 23D0: the label count before the interval edit");
    assert_eq!(r3.labels.len(), 149, "P3 23D0: the label count after the interval edit");
    assert_eq!(refs_of(&p2, 0x23D0).len(), 636, "P2 23D0: the reference count before");
    assert_eq!(refs_of(&p3, 0x23D0).len(), 304, "P3 23D0: the reference count after");
    let (st2, st3) = (stations_of(0x23D0, &p2), stations_of(0x23D0, &p3));
    assert_eq!((st2.first(), st2.last()), (Some(&5.0), Some(&1655.0)), "P2 23D0: the 5.0–1655.0 span");
    assert_eq!((st3.first(), st3.last()), (Some(&10.0), Some(&1650.0)), "P3 23D0: the 10.0–1650.0 span");
    let raw2 = arch(&p2, 0x23D0).unwrap().raw_dwg_data.unwrap();
    let raw3 = arch(&p3, 0x23D0).unwrap().raw_dwg_data.unwrap();
    assert_ne!(raw2, raw3, "P2 vs P3 23D0: the raw streams must differ");
    // The refusal: the update cannot carry the after-count.
    let mut doc = open_stage(&dir, "P2_pfgroups_2.dwg");
    let update149 = ValignmentLabelGroupUpdate { overrides: vec![Vec::new(); 149], style: None, anchor: None };
    let refused = set_valignment_label_group(&mut doc, Handle::new(0x23D0), &update149);
    let err = refused
        .err()
        .unwrap_or_else(|| panic!("the count-changing update was ACCEPTED — the named gap's refusal is gone"));
    assert!(
        err.to_string().contains("the update does not match the record's label count"),
        "the refusal is not the recorded one: {err}"
    );
    // A valid update changes nothing: the crate's own after-record keeps
    // the count, the references and the span.
    let ok = ValignmentLabelGroupUpdate { overrides: vec![Vec::new(); 315], style: None, anchor: None };
    set_valignment_label_group(&mut doc, Handle::new(0x23D0), &ok)
        .unwrap_or_else(|e| panic!("the carried update refused: {e}"));
    let c = save_and_reopen(&doc, "pfg_increment_noop");
    let rc = record_at(&c, 0x23D0).unwrap_or_else(|| panic!("23D0: no record after the carried update"));
    assert_eq!(rc.labels.len(), 315, "the carried update changed the label count");
    assert_eq!(refs_of(&c, 0x23D0).len(), 636, "the carried update changed the reference count");
    assert_eq!(
        (stations_of(0x23D0, &c).first(), stations_of(0x23D0, &c).last()),
        (Some(&5.0), Some(&1655.0)),
        "the carried update changed the station span"
    );
}

/// The crate re-lays the increment edit like the application: P2's
/// minor station group `23D0` through `set_valignment_minor_station_interval`
/// at the application's own target interval 10, saved and compared with
/// P3 under the full pair rule — the census, the handle sets, the
/// operated record (the typed read, the references, the stations) and
/// every other record's bytes. Refused, by name: a non-positive or
/// non-finite interval; a finer interval that would add stations; the
/// major station class (its own interval edit is not this writer's).
#[test]
fn the_crate_relays_the_increment_like_the_application() {
    let Some(dir) = pfg_dir() else { return };
    check_manifest(&dir, &STAGES_PFG);
    let mut doc = open_stage(&dir, "P2_pfgroups_2.dwg");
    set_valignment_minor_station_interval(&mut doc, Handle::new(0x23D0), 10.0)
        .unwrap_or_else(|e| panic!("the increment re-lay of 23D0 refused: {e}"));
    let c = save_and_reopen(&doc, "pfg_increment_relay");
    let a = open_stage(&dir, "P3_pfgroups_3.dwg");
    let t = open_stage(&dir, "P2_pfgroups_2.dwg");
    assert_stage_pair(
        &c,
        &a,
        &t,
        &[(0x23D0, 0x23D0)],
        &[],
        &[],
        "the pfgroups increment re-lay (P2 -> P3)",
    );
    // A non-positive or non-finite interval is refused by name.
    let mut doc = open_stage(&dir, "P2_pfgroups_2.dwg");
    assert!(set_valignment_minor_station_interval(&mut doc, Handle::new(0x23D0), 0.0).is_err());
    assert!(set_valignment_minor_station_interval(&mut doc, Handle::new(0x23D0), -10.0).is_err());
    // A finer interval would ADD stations the record does not hold —
    // the application's stagger order for an added station is not
    // derivable from the capture.
    let mut doc = open_stage(&dir, "P3_pfgroups_3.dwg");
    assert!(set_valignment_minor_station_interval(&mut doc, Handle::new(0x23D0), 5.0).is_err());
    // The major station class is not this writer's record.
    let mut doc = open_stage(&dir, "P2_pfgroups_2.dwg");
    assert!(set_valignment_minor_station_interval(&mut doc, Handle::new(0x1043), 5.0).is_err());
}

/// The crate erases each group alone on the `pfgroups` stages: P3 → P4
/// (`23D0`), P4 → P5 (`23D1`), P5 → P6 (`23D2`), P6 → P7 (`23D3`),
/// each through `remove_valignment_label_group` — each erase removes
/// exactly one handle, no cascade (the major group `1043` and the other
/// groups stay on both sides); rule (1)–(4) each.
#[test]
fn the_crate_erases_each_group_alone() {
    let Some(dir) = pfg_dir() else { return };
    check_manifest(&dir, &STAGES_PFG);
    const GROUPS: [u64; 4] = [0x23D0, 0x23D1, 0x23D2, 0x23D3];
    for i in 3..7 {
        let (t_name, a_name, app) = (
            format!("P{i}_pfgroups_{i}.dwg"),
            format!("P{}_pfgroups_{}.dwg", i + 1, i + 1),
            GROUPS[i - 3],
        );
        let mut doc = open_stage(&dir, &t_name);
        remove_valignment_label_group(&mut doc, Handle::new(app))
            .unwrap_or_else(|e| panic!("{t_name}: the erase of {app:#x} refused: {e}"));
        let c = save_and_reopen(&doc, &format!("pfg_erase_{app:x}"));
        let a = open_stage(&dir, &a_name);
        let t = open_stage(&dir, &t_name);
        assert_stage_pair(&c, &a, &t, &[(app, app)], &[], &[], &format!("the pfgroups erase of {app:#x} ({t_name} -> {a_name})"));
        // No cascade: the major group and every group erased LATER by
        // the stage sequence stay, on both sides (the groups erased
        // earlier are already gone in T and A alike).
        assert!(arch(&c, 0x1043).is_some() && arch(&a, 0x1043).is_some(), "{t_name}: the major group 1043 must stay");
        for (j, &other) in GROUPS.iter().enumerate() {
            if j <= i - 3 {
                continue;
            }
            assert!(
                arch(&c, other).is_some() && arch(&a, other).is_some(),
                "{t_name}: the erase of {app:#x} cascaded — {other:#x} must stay"
            );
        }
    }
}

/// The crate restyles the curve groups the way the application's own
/// second try did (the `proflabels` stages of lane `series5groups`):
/// from a fresh copy of `P2_proflabels_2.dwg` the application added the
/// curve style "LN PCurve B 2" (`ProfileCurve`, the same free handle in
/// both stages — each leg starts from a fresh copy) and restyled the
/// crest `23D2` and the sag `23D3` from their own `142` to it (the
/// first try, through the collection's second style, was the recorded
/// no-op `142` → `142` — the zero-change set is the P1 → P2 stage's own
/// form, proven by `the_crate_restyles_and_erases_like_the_application`).
/// Through `set_valignment_label_group` with the deltas-only update —
/// the zero-label curve records carry no overrides, the anchor
/// untouched — the added style paired with the application's by
/// creation order; rule (1)–(4) each.
#[test]
fn the_crate_restyles_the_curve_groups_like_the_application() {
    let Some(dir) = plg_dir() else { return };
    check_manifest(&dir, &STAGES_PROF_CURVE_UPDATE);
    for (a_name, app, tag) in [
        ("LN_proflabels_restyle_crest_2_stage.dwg", 0x23D2_u64, "plg_curve_restyle_crest"),
        ("LN_proflabels_restyle_sag_2_stage.dwg", 0x23D3, "plg_curve_restyle_sag"),
    ] {
        let a = open_stage(&dir, a_name);
        // The application's own form, read from the stage: the group's
        // hard style slot (3) left the group's own `142` for the added
        // curve style.
        let app_refs = refs_of(&a, app);
        assert_eq!(app_refs[3].1, 5, "{a_name}: {app:#x}: slot 3 is not the hard style reference");
        let app_style = app_refs[3].0;
        assert_ne!(app_style, 0x142, "{a_name}: {app:#x}: the stage holds no style change — not the recorded restyle");
        let mut doc = open_stage(&dir, "P2_proflabels_2.dwg");
        assert_eq!(refs_of(&doc, app)[3].0, 0x142, "{app:#x}: P2's style is not the group's own 142");
        let sty = add_new_label_style(&mut doc, NewLabelKind::ProfileCurve, "LN PCurve B 2", |_| {})
            .unwrap_or_else(|e| panic!("the curve style add refused: {e}"));
        let n = record_at(&doc, app).unwrap_or_else(|| panic!("{app:#x}: no record in P2")).labels.len();
        let update = ValignmentLabelGroupUpdate { overrides: vec![Vec::new(); n], style: Some(sty), anchor: None };
        set_valignment_label_group(&mut doc, Handle::new(app), &update)
            .unwrap_or_else(|e| panic!("{app:#x}: the restyle to the added curve style refused: {e}"));
        let c = save_and_reopen(&doc, tag);
        let t = open_stage(&dir, "P2_proflabels_2.dwg");
        assert_stage_pair(
            &c,
            &a,
            &t,
            &[(app, app)],
            &[(app_style, sty.value())],
            &[],
            &format!("the curve restyle of {app:#x} (P2_proflabels_2.dwg -> {a_name})"),
        );
    }
}

/// The stations of one group (the reader's `label_stations`).
fn stations_of(handle: u64, doc: &CadDocument) -> Vec<f64> {
    arch(doc, handle).map(|a| a.label_stations()).unwrap_or_default()
}
