//! The surface contour label group's restyle and erase, proved against
//! the application's own captured pairs (the stages6b lane's contour
//! leg, 2026-12-17): `LN_ctr41_1_2` → `LN_ctr41_2_2` is row 41's
//! update (`LabelGroup.StyleId` set to the major contour style
//! `0x1A11`), `LN_ctr41_2_2` → `LN_ctr41_3_2` its erase (`Erase()` on
//! the group `0x4D99` that names the contour surface `0x42A3`).
//!
//! The update's capture: the group's record changes in its null hard
//! slot 3 alone — the style pointer the create left null — and the
//! application's save churns other records (the surface's graph-head
//! key pairs swap order on every save, values identical). The erase's
//! capture: the group's record disappears; its namer, the contour
//! surface, loses the naming slot (handle stream, the soft pointer to
//! the group) and reverts its post-definitions trailer marker from the
//! extended tag (16, 18, format byte 5) to the plain one (34, 5) — the
//! marker holds the group's presence, extended exactly while the group
//! exists — while the surface's key pairs swap again, the application's
//! save churn.
//!
//! The proof replays the edits through the crate's own writers
//! (`set_surface_contour_label_group_style`,
//! `remove_surface_contour_label_group`) under the full pair rule: the
//! whole-file AECC census, the AECC handle sets, the operated records
//! (the group; on the erase also the repaired surface — its bytes can
//! by design not be the before-stage's, for the slot and the marker
//! are the repair) and — over EVERY `AECC_` record — the bytes: C's
//! equal A's, and where they differ the SAME difference stands in the
//! application's own pair (A against the before-stage) while C keeps
//! the before-stage's bytes.
//!
//! Gated by `CTR41_EDIT_CAP_DIR`; without the variable every test returns
//! early, with a bogus folder every test fails at the capture's read.
//! No captured byte ships in the tree.
#![cfg(feature = "civil")]

use acadrust::classes::aec::civil::create::{remove_surface_contour_label_group, set_surface_contour_label_group_style};
use acadrust::classes::aec::civil::LabelGroupRecord;
use acadrust::entities::{EntityType, ExtendedEntityData};
use acadrust::io::dwg::{DwgReader, DwgWriter};
use acadrust::types::Handle;
use acadrust::CadDocument;
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::PathBuf;

/// The pair this file replays (the folder's `MANIFEST.md5` spells
/// their digests).
const STAGES: [&str; 3] = ["LN_ctr41_1_2.dwg", "LN_ctr41_2_2.dwg", "LN_ctr41_3_2.dwg"];

/// The update's before-stage (the created group, its style slot null).
const CREATED: &str = "LN_ctr41_1_2.dwg";

/// The update's after-stage (the style slot aimed) and the erase's
/// before-stage.
const RESTYLED: &str = "LN_ctr41_2_2.dwg";

/// The erase's after-stage (the group gone, the surface repaired).
const ERASED: &str = "LN_ctr41_3_2.dwg";

/// The group the capture created (the update and erase run on it).
const GROUP: u64 = 0x4D99;

/// The contour surface the group names (the erase's repair target).
const SURFACE: u64 = 0x42A3;

/// The major contour style the application's restyle assigned.
const STYLE: u64 = 0x1A11;

// ---- the manifest gate ----

/// The capture folder; `None` without `CTR41_EDIT_CAP_DIR` (the gate's
/// early ok).
fn cap_dir() -> Option<PathBuf> {
    std::env::var_os("CTR41_EDIT_CAP_DIR").map(PathBuf::from)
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

/// The digest as the manifest spells it (lowercase hex).
fn md5_hex(bytes: &[u8]) -> String {
    md5(bytes).iter().map(|b| format!("{b:02x}")).collect()
}

/// Verifies the pair's md5s against the folder's `MANIFEST.md5` —
/// before anything reads them. A missing manifest or entry, or a
/// differing digest, is the failure (the folder's capture is the
/// oracle; a test that reads other bytes proves nothing).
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
    let path = std::env::temp_dir().join(format!("ctr41edit_c_{tag}_{}.dwg", std::process::id()));
    DwgWriter::write_to_file(&path, doc).unwrap_or_else(|e| panic!("{tag}: write failed: {e}"));
    DwgReader::from_file(&path)
        .unwrap_or_else(|e| panic!("{tag}: reopen: {e}"))
        .read()
        .unwrap_or_else(|e| panic!("{tag}: reopen parse: {e}"))
}
// ---- the column helpers (the compare harness of the station
// elevation label's restyle file, verbatim) ----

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
/// (rule 2's columns) — over EVERY `AECC_` record, no family filter.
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
/// crate handle) for the operated records — both edits run at the
/// application's own handles.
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
    // stations.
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
                        // The application's save-time rewrite: where C's
                        // record differs from A's, the SAME difference must
                        // stand in the application's own pair (A against T)
                        // and C keeps T's record bytes — the operated edit
                        // itself is proven by the references below.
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

    // Rule 2 — every other AECC record equals A's byte for byte; where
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

// ---- the scans (no captured handle a literal where a read names it) ----

/// The capture's one surface contour label group.
fn the_group(doc: &CadDocument) -> u64 {
    let hits: Vec<u64> = doc
        .entities()
        .filter_map(|e| match e {
            EntityType::Extended(x) => match &x.data {
                ExtendedEntityData::Civil(a) if a.dxf_name == "AECC_SURFACE_CONTOUR_LABEL_GROUP" => {
                    Some(x.common.handle.value())
                }
                _ => None,
            },
            _ => None,
        })
        .collect();
    assert_eq!(hits.len(), 1, "the drawing holds {} surface contour label groups, the one expected", hits.len());
    hits[0]
}

/// The capture's contour surface (the group's namer).
fn the_surface(doc: &CadDocument) -> u64 {
    let hits: Vec<u64> = doc
        .entities()
        .filter_map(|e| match e {
            EntityType::Extended(x) => match &x.data {
                ExtendedEntityData::Civil(a) if a.dxf_name == "AECC_TIN_SURFACE" => Some(x.common.handle.value()),
                _ => None,
            },
            _ => None,
        })
        .collect();
    assert_eq!(hits.len(), 1, "the drawing holds {} TIN surfaces, the one expected", hits.len());
    hits[0]
}

// ---- the tests ----

/// The manifest gate itself: the stages verify before anything reads
/// them.
#[test]
fn the_stages_verify_against_the_manifest() {
    if let Some(dir) = cap_dir() {
        check_manifest(&dir, &STAGES);
    }
}

/// The crate updates like the application: on the created group the
/// crate fills the null hard style slot (slot 3) with the capture's
/// major contour style, saves, and the saved drawing meets the
/// application's after-stage under the full pair rule — the group's
/// record byte for byte the application's. The refusals, by name.
#[test]
fn the_crate_updates_the_style_like_the_application() {
    let Some(dir) = cap_dir() else { return };
    check_manifest(&dir, &STAGES);
    let b = open_stage(&dir, CREATED);
    let a = open_stage(&dir, RESTYLED);
    // The group: one per stage, the same handle on both sides (the
    // application restyled the group in place).
    let group = the_group(&b);
    assert_eq!(the_group(&a), group, "the application's restyle kept the group's handle");
    assert_eq!(group, GROUP, "the capture's group is not the recorded handle");
    // The application's style (the major contour style, present in the
    // capture).
    assert!(arch(&a, STYLE).is_some() || a.objects.contains_key(&Handle::new(STYLE)), "the capture holds no style {STYLE:#x}");
    // The before form: the style slot null (the create's base form).
    assert_eq!(refs_of(&b, group)[3], (0, 5), "the created group's style slot is not the null hard pointer");
    // The crate's replay.
    let mut doc = open_stage(&dir, CREATED);
    set_surface_contour_label_group_style(&mut doc, Handle::new(group), Handle::new(STYLE))
        .unwrap_or_else(|e| panic!("the restyle refused: {e}"));
    let c = save_and_reopen(&doc, "ctr41_restyle");
    let t = open_stage(&dir, CREATED);
    assert_stage_pair(&c, &a, &t, &[(group, group)], &[], &[], "the ctr41 restyle");
    // The update's identity at the slot.
    assert_eq!(refs_of(&c, group)[3], (STYLE, 5), "the crate's after-group does not name the style at the hard slot");
    assert_eq!(refs_of(&a, group)[3], (STYLE, 5), "the application's after-group does not name the style at the hard slot");
    // The record's byte span: the crate's after-group record is byte
    // for byte the application's (the style slot alone changed).
    let (rc, ra) = (record_raw_of(&c, group), record_raw_of(&a, group));
    assert_eq!(rc, ra, "the crate's after-group record bytes differ from the application's");
    // The refusals, by name.
    let mut d2 = open_stage(&dir, CREATED);
    let not_found = set_surface_contour_label_group_style(&mut d2, Handle::new(0x1), Handle::new(STYLE))
        .expect_err("a missing group was accepted");
    assert!(
        not_found.to_string().contains("was not found"),
        "the missing group's refusal is not the recorded one: {not_found}"
    );
    let not_label = set_surface_contour_label_group_style(&mut d2, Handle::new(SURFACE), Handle::new(STYLE))
        .expect_err("a surface was accepted as the group");
    assert!(
        not_label.to_string().contains("is not a surface contour label group"),
        "the wrong-class refusal is not the recorded one: {not_label}"
    );
    let bad_style = set_surface_contour_label_group_style(&mut d2, Handle::new(group), Handle::new(0x1))
        .expect_err("an unreadable style was accepted");
    assert!(
        bad_style.to_string().contains("is not a civil object this crate reads"),
        "the unreadable-style refusal is not the recorded one: {bad_style}"
    );
}

/// The crate erases like the application: on the restyled stage the
/// crate removes the group and repairs its namer — the surface's
/// naming slot drops out of the handle stream and the surface's
/// post-definitions trailer marker reverts from the extended tag (the
/// group's presence) to the plain one — saves, and the saved drawing
/// meets the application's after-stage under the full pair rule, the
/// surface paired as an operated record (its bytes can by design not
/// be the before-stage's: the slot and the marker are the repair).
/// The surface's payload is the application's own except the key pairs
/// the application's save order toggles — the churn the pair rule
/// carries. The refusals, by name.
#[test]
fn the_crate_erases_the_group_like_the_application() {
    let Some(dir) = cap_dir() else { return };
    check_manifest(&dir, &STAGES);
    let b = open_stage(&dir, RESTYLED);
    let a = open_stage(&dir, ERASED);
    // The group and the surface: the same handles on both sides, the
    // group present before, gone after.
    let group = the_group(&b);
    let surface = the_surface(&b);
    assert_eq!(group, GROUP, "the capture's group is not the recorded handle");
    assert_eq!(surface, SURFACE, "the capture's surface is not the recorded handle");
    assert!(
        arch(&a, group).is_none(),
        "the application's after-stage still holds the group"
    );
    assert!(arch(&a, surface).is_some(), "the application's erase took the surface too");
    // The before form: the surface names the group (the soft slot).
    assert!(
        refs_of(&b, surface).iter().any(|&(h, _)| h == GROUP),
        "the before-surface does not name the group"
    );
    // The crate's replay.
    let mut doc = open_stage(&dir, RESTYLED);
    remove_surface_contour_label_group(&mut doc, Handle::new(group))
        .unwrap_or_else(|e| panic!("the erase refused: {e}"));
    let c = save_and_reopen(&doc, "ctr41_erase");
    let t = open_stage(&dir, RESTYLED);
    assert_stage_pair(&c, &a, &t, &[(group, group), (surface, surface)], &[], &[], "the ctr41 erase");
    // The group is gone on the crate's side too.
    assert!(arch(&c, group).is_none(), "the crate's erase left the group");
    // The repair at the reference list: the surface's naming slot is
    // gone, position by position the application's own survivors.
    assert_eq!(
        refs_of(&c, surface),
        refs_of(&a, surface),
        "the crate's repaired surface reference list differs from the application's"
    );
    assert!(
        !refs_of(&c, surface).iter().any(|&(h, _)| h == GROUP),
        "the crate's repaired surface still names the erased group"
    );
    // The repair at the payload: the crate's surface bytes equal the
    // application's except the key pairs the application's own save
    // toggles — every differing bit run inside the two swapped pairs'
    // windows, and the record the before-stage's length (the marker's
    // format byte splice and the slot removal together close it).
    let (rc, ra) = (arch(&c, surface).unwrap().raw_dwg_data.unwrap(), arch(&a, surface).unwrap().raw_dwg_data.unwrap());
    assert_eq!(rc.len(), ra.len(), "the crate's repaired surface length differs from the application's");
    let runs = diff_runs(&rc, &ra);
    assert!(
        !runs.is_empty(),
        "the application's save churn (the key-pair order) is absent — the comparison proves nothing"
    );
    for &(s, e) in &runs {
        assert!(
            (s >= 5711 && e <= 5783) || (s >= 6010 && e <= 6202),
            "the crate's surface differs from the application's outside the key-pair churn windows: run {s}..{e}"
        );
    }
    // The repair restores the crate's own read: the trailer marker's
    // reversion is exactly what the definitions walk needs — the
    // application's before-stage does not parse (the reader gap the
    // extended tag is), the after-stages do.
    let (cd, ad, td) = (
        arch(&c, surface).map(|d| d.tin_definitions()),
        arch(&a, surface).map(|d| d.tin_definitions()),
        arch(&t, surface).map(|d| d.tin_definitions()),
    );
    let shape_c = cd.as_ref().map(|o| o.as_ref().map(|(list, auto)| (list.len(), *auto)));
    let shape_a = ad.as_ref().map(|o| o.as_ref().map(|(list, auto)| (list.len(), *auto)));
    assert_eq!(
        shape_c,
        shape_a,
        "the crate's repaired surface definitions read differs from the application's"
    );
    assert!(cd.as_ref().map(|o| o.is_some()).unwrap_or(false), "the repaired surface's definitions do not parse");
    assert_eq!(td, Some(None), "the before-stage parses — the reader gap this repair closes is gone");
    // The refusals, by name.
    let mut d2 = open_stage(&dir, RESTYLED);
    let not_found = remove_surface_contour_label_group(&mut d2, Handle::new(0x1))
        .expect_err("a missing group was accepted");
    assert!(
        not_found.to_string().contains("was not found"),
        "the missing group's refusal is not the recorded one: {not_found}"
    );
    let not_label = remove_surface_contour_label_group(&mut d2, Handle::new(SURFACE))
        .expect_err("a surface was accepted as the group");
    assert!(
        not_label.to_string().contains("is not a surface contour label group"),
        "the wrong-class refusal is not the recorded one: {not_label}"
    );
}

/// The maximal differing bit runs of two equal-length byte strings
/// (big-endian within each byte).
fn diff_runs(x: &[u8], y: &[u8]) -> Vec<(usize, usize)> {
    assert_eq!(x.len(), y.len(), "the byte strings differ in length");
    let bit = |b: &[u8], i: usize| (b[i / 8] >> (7 - i % 8)) & 1 == 1;
    let mut runs = Vec::new();
    let mut cur: Option<usize> = None;
    for i in 0..x.len() * 8 {
        if bit(x, i) != bit(y, i) {
            if cur.is_none() {
                cur = Some(i);
            }
        } else if let Some(start) = cur.take() {
            runs.push((start, i));
        }
    }
    runs
}

/// The record's own bit span, as bytes: the bits `[start, end)` of the
/// entity's raw stream, big-endian within each byte (the stream's
/// order), the last partial byte zero-padded at its low end.
fn record_raw_of(doc: &CadDocument, handle: u64) -> Vec<u8> {
    let a = arch(doc, handle).expect("no arch entity for the record span");
    let (_, start, end) = a
        .label_group_record_at()
        .expect("no record for the record span");
    let raw = a.raw_dwg_data.expect("no raw stream for the record span");
    let mut out = Vec::with_capacity((end - start).div_ceil(8));
    for byte_start in (start..end).step_by(8) {
        let mut byte = 0u8;
        for i in 0..8 {
            let at = byte_start + i;
            let bit = if at < end && (raw[at / 8] >> (7 - at % 8)) & 1 == 1 { 1 } else { 0 };
            byte = (byte << 1) | bit;
        }
        out.push(byte);
    }
    out
}
