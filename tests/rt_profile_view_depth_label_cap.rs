//! The profile view depth label's create and erase, proved against the
//! application's own stages (`tests/rt_profile_view_depth_label_cap.rs`).
//!
//! The capture is the row-25 `pv25` series (Civil 3D 2027, the
//! profile-view label lane, stages6b): the Intersection-Create-2.dwg
//! profile-view drawing where one typed
//! `ProfileViewDepthLabel.Create(view 0x4D5A, labelStyle 0x312B, …)` is
//! made and saved (P0 → P1 adds the single
//! `AECC_PROFILE_VIEW_DEPTH_LABEL` record `0x5688`), then restyled
//! (`0x312B` → `0x3135`) with a text override on component 0 (`0x3136`,
//! "LN OVER") and a +1,+1 drag (P2), then erased (`Erase()` on `0x5688`,
//! P3). The class is absent from the parent stage's table — the
//! application registers it at create time (cpp
//! `AeccDbProfileViewDepthLabel`, proxy `0x37d`, an entity, DWG 25).
//!
//! The proof replays the create and the erase through the crate's own
//! writers (`add_profile_view_depth_label`,
//! `remove_profile_view_depth_label`) and asserts the application's
//! stages under the four-column rule (the port of
//! `tests/rt_station_elevation_label_cap.rs`): the whole-file AECC
//! census, the AECC handle sets (the operated record the only
//! difference), the operated record (class, layer, the typed label
//! record every field, the reference lists position by position), and —
//! over EVERY `AECC_` record, no family filter — the bytes: C's equal
//! A's, and where they differ the SAME difference stands in the
//! application's own pair (A against the parent) while C keeps the
//! parent's bytes — the save's churn form.
//!
//! The created record's residual is the captured create's carried run
//! (the created position data; no create computes it — the create's
//! named gap, the record's keys carry the caller's four depth values
//! regardless), asserted equal to the application's; the range reader's
//! denormal doubles carry with it (no range semantics attested for this
//! class).
//!
//! Gated by `VSL_CAP_DIR` (the stage folder) and `VSL_WORK_DIR` (where
//! the crate's saves land); without the variables every test returns
//! early, with an empty folder (or a stage that fails its
//! `MANIFEST.md5` digest) every test fails. No captured byte ships in
//! the tree.
#![cfg(feature = "civil")]

use acadrust::classes::aec::civil::create::{add_profile_view_depth_label, remove_profile_view_depth_label, set_profile_view_depth_label};
use acadrust::classes::aec::civil::KeyValue;
use acadrust::entities::{EntityType, ExtendedEntityData};
use acadrust::io::dwg::{DwgReader, DwgWriter};
use acadrust::types::Handle;
use acadrust::CadDocument;
use std::collections::{BTreeMap, HashMap};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

/// The stages this file replays (the folder's `MANIFEST.md5` spells
/// their digests).
const STAGES: [&str; 4] = ["LN_pv25_0.dwg", "LN_pv25_1.dwg", "LN_pv25_2.dwg", "LN_pv25_3.dwg"];

// ---- the manifest gate ----

/// The stage folder; `None` without `VSL_CAP_DIR` (the gate's early
/// ok).
fn cap_dir() -> Option<PathBuf> {
    std::env::var_os("VSL_CAP_DIR").map(PathBuf::from)
}

/// The work folder for the crate's own saves (the runner's `VSL_WORK_DIR`).
fn work_dir() -> PathBuf {
    PathBuf::from(std::env::var_os("VSL_WORK_DIR").expect("VSL_WORK_DIR is set wherever VSL_CAP_DIR is"))
}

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

fn md5_hex(bytes: &[u8]) -> String {
    md5(bytes).iter().map(|b| format!("{b:02x}")).collect()
}

/// Verifies the stages' md5s against the folder's `MANIFEST.md5` —
/// before anything reads them. A missing manifest or entry, or a
/// differing digest, is the failure (the folder's capture is the
/// oracle; a test that reads other bytes proves nothing).
fn check_manifest(dir: &Path) {
    let manifest_path = dir.join("MANIFEST.md5");
    let manifest = std::fs::read_to_string(&manifest_path)
        .unwrap_or_else(|e| panic!("{}: no MANIFEST.md5 to verify the stages against: {e}", manifest_path.display()));
    for name in STAGES {
        let mut recorded = None;
        for line in manifest.lines() {
            let mut it = line.split_whitespace();
            let (digest, file) = (it.next(), it.next());
            if file == Some(name) {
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
fn open_stage(dir: &Path, name: &str) -> CadDocument {
    DwgReader::from_file(dir.join(name))
        .unwrap_or_else(|e| panic!("{name}: {e}"))
        .read()
        .unwrap_or_else(|e| panic!("{name}: parse: {e}"))
}

/// Saves C as a real DWG (the proof is the round trip through the file)
/// and re-opens it; every comparison below runs on the saved bytes.
fn save_and_reopen(doc: &CadDocument, tag: &str) -> CadDocument {
    let path = work_dir().join(format!("pvdvl_c_{tag}_{}.dwg", std::process::id()));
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
/// (rule 2's columns). No class filter: EVERY `AECC_` record is
/// compared.
struct FamilyRec {
    dxf: String,
    raw: Vec<u8>,
}

fn family_map(doc: &CadDocument) -> BTreeMap<u64, FamilyRec> {
    let mut map = BTreeMap::new();
    for e in doc.entities() {
        let EntityType::Extended(x) = e else { continue };
        let ExtendedEntityData::Civil(a) = &x.data else { continue };
        if !a.dxf_name.starts_with("AECC_") {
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
/// crate handle) for the operated records — creations paired by the
/// pair rule (the application numbered its own record at a handle the
/// parent stage cannot carry), edits at the same handle, erases absent
/// on both sides.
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

    // Rule 1 — the operated records: the class, the layer, the typed
    // label record (every field) and the reference lists, position by
    // position (a position may name the paired counterpart of the
    // application's own created object).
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
            (None, Some(_)) => panic!("{what}: {ah:#x} <-> {ch:#x}: only the crate holds the record"),
            (Some(_), None) => panic!("{what}: {ah:#x} <-> {ch:#x}: only the application holds the record"),
        }
    }

    // Rule 2 — every other AECC record equals A's byte for byte; where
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

// ---- the tests ----

/// The manifest gate itself: the stages are the ones the digest list
/// names, byte for byte (the runner's empty-folder rule fails here).
#[test]
fn the_manifest_gates_the_series() {
    let Some(dir) = cap_dir() else { return };
    check_manifest(&dir);
}

/// P0 → P1: the crate writes the profile view depth label the
/// application's way — the record pairs with `0x5688` every field
/// (class, layer, the typed record, the reference lists), the created
/// residual is the captured create's carried run (the create's named
/// gap), and the saved drawing equals the application's stage (the
/// save's churn excepted, the same difference in the application's own
/// pair).
#[test]
fn the_crate_creates_the_profile_view_depth_label_the_application_way() {
    let Some(dir) = cap_dir() else { return };
    check_manifest(&dir);
    let mut base = open_stage(&dir, "LN_pv25_0.dwg");
    let parent = open_stage(&dir, "LN_pv25_0.dwg");
    let p1 = open_stage(&dir, "LN_pv25_1.dwg");
    let values = [-6747.86172362332, -394.6844380281207, -394.1844380281207, -6747.86172362332];
    let created = add_profile_view_depth_label(&mut base, Handle::new(0x4D5A), Handle::new(0x312B), values, None)
        .expect("the create of the profile view depth label");
    let c = save_and_reopen(&base, "p0p1");
    assert_stage_pair(&c, &p1, &parent, &[(0x5688, created.value())], &[], "the profile view depth label's create");
    let mine = arch(&c, created.value()).unwrap_or_else(|| panic!("{created:#x}: the created label is gone from C"));
    let (record, _, _) = mine
        .label_group_record_at()
        .unwrap_or_else(|| panic!("{created:#x}: the created record does not decode"));
    let apps = arch(&p1, 0x5688).unwrap_or_else(|| panic!("0x5688 missing from P1"));
    let (apps_record, _, _) = apps
        .label_group_record_at()
        .unwrap_or_else(|| panic!("0x5688: the record does not decode"));
    assert_eq!(record.residual, apps_record.residual, "the created label carries the captured create's run");
    assert_eq!(
        record.settings.doubles, apps_record.settings.doubles,
        "the settings' doubles carry"
    );
    assert_eq!(mine.label_anchor(), apps.label_anchor(), "the anchor reader's gap carries (None on both sides)");
    assert_eq!(
        mine.label_group_range(),
        apps.label_group_range(),
        "the range reader's unproven doubles carry — no range semantics attested for this class"
    );
    let keys: Vec<(u32, f64)> = record
        .labels
        .iter()
        .flat_map(|l| l.node.keys.iter().map(|(k, v)| match v {
            KeyValue::Double(d) => (*k, *d),
            _ => (*k, f64::NAN),
        }))
        .collect();
    for (id, value) in
        [(0x0201_8011, values[0]), (0x0201_8010, values[1]), (0x0201_8012, values[2]), (0x0201_800F, values[3])]
    {
        assert!(
            keys.contains(&(id, value)),
            "the created record's keys carry the caller's depth value {value} at {id:#x} ({keys:?})"
        );
    }
    let class = c.classes.get_by_name("AECC_PROFILE_VIEW_DEPTH_LABEL").expect("the created class is registered");
    assert_eq!(class.cpp_class_name, "AeccDbProfileViewDepthLabel", "the class's cpp name carries");
    assert_eq!(class.dwg_version, 25, "the class's DWG schema version carries");
}

/// P2 → P3: the crate erases the application's own created label the
/// application's way — `Erase()` on `0x5688` in the P2 stage, the
/// record gone on both sides, no other AECC record changed beyond the
/// save's churn (the same difference in the application's own pair).
#[test]
fn the_crate_erases_the_profile_view_depth_label_the_application_way() {
    let Some(dir) = cap_dir() else { return };
    check_manifest(&dir);
    let mut base = open_stage(&dir, "LN_pv25_2.dwg");
    let parent = open_stage(&dir, "LN_pv25_2.dwg");
    let p3 = open_stage(&dir, "LN_pv25_3.dwg");
    remove_profile_view_depth_label(&mut base, Handle::new(0x5688))
        .expect("the erase of the profile view depth label");
    let c = save_and_reopen(&base, "p2p3");
    assert_stage_pair(&c, &p3, &parent, &[(0x5688, 0x5688)], &[], "the profile view depth label's erase");
}

/// P1 → P2: the crate restyles the application's own created label the
/// application's way — the one-save restyle form (`set_profile_view_depth_label`,
/// style `0x3135`, text style `0x3136`, "LN OVER", the +1,+1 drag), the
/// operated record at the same handle `0x5688` every field: the style
/// slot and the text style slot, the override blocks (the drag property
/// joined to the base block, the text override the second block, the
/// text the application's trailing-NUL form), the four depth keys and
/// the settings carried, and the saved drawing equals the application's
/// stage (the save's churn excepted, the same difference in the
/// application's own pair).
#[test]
fn the_crate_restyles_the_profile_view_depth_label_the_application_way() {
    let Some(dir) = cap_dir() else { return };
    check_manifest(&dir);
    let mut base = open_stage(&dir, "LN_pv25_1.dwg");
    let parent = open_stage(&dir, "LN_pv25_1.dwg");
    let p2 = open_stage(&dir, "LN_pv25_2.dwg");
    set_profile_view_depth_label(
        &mut base,
        Handle::new(0x5688),
        Handle::new(0x3135),
        Handle::new(0x3136),
        "LN OVER",
        [1.0, 1.0, 0.0],
    )
    .expect("the restyle of the profile view depth label");
    let c = save_and_reopen(&base, "p1p2");
    assert_stage_pair(&c, &p2, &parent, &[(0x5688, 0x5688)], &[], "the profile view depth label's restyle");
    let (mine, apps) = (
        arch(&c, 0x5688).unwrap_or_else(|| panic!("0x5688 missing from C")),
        arch(&p2, 0x5688).unwrap_or_else(|| panic!("0x5688 missing from P2")),
    );
    let (rc, ra) = (
        mine.label_group_record_at().map(|(r, _, _)| r).unwrap_or_else(|| panic!("C: no record")),
        apps.label_group_record_at().map(|(r, _, _)| r).unwrap_or_else(|| panic!("P2: no record")),
    );
    // The style slot and the text style slot (the reference lists,
    // position by position, were asserted under the pair rules; the
    // slots' values named here at their offsets).
    assert_eq!(mine.typed_handles(), apps.typed_handles(), "the reference lists differ");
    // The override blocks: the drag property joined to the base block,
    // the text override the second block, the text the trailing-NUL form.
    assert_eq!(rc.labels[0].overrides, ra.labels[0].overrides, "the override blocks differ");
    assert_eq!(rc.labels[0].overrides[0].blocks.len(), 2, "the base block plus the text block");
    assert_eq!(rc.labels[0].overrides[0].blocks[0].rc, 24, "three properties after the drag joins");
    assert_eq!(rc.labels[0].overrides[0].blocks[1].rc, 16, "the text block's two properties");
    // The carried fields: the four depth keys, the settings, the class run.
    assert_eq!(rc.labels[0].node.keys, ra.labels[0].node.keys, "the depth keys carry");
    assert_eq!(rc.settings, ra.settings, "the settings carry");
    assert_eq!(rc.residual, ra.residual, "the class run carries");
    assert_eq!(
        mine.label_group_range(),
        apps.label_group_range(),
        "the range the shared reader reads from the carried run carries"
    );
}
