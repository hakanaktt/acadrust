//! The station elevation label's restyle, proved against the
//! application's own captured pair (lane pv24restyle14).
//!
//! The capture is the row-24 restyle pair (`pv24stage14`): the parent
//! stage `R14B_pv24a_before.dwg` holds one `AECC_STATION_ELEVATION_LABEL`
//! (`0x568A`, styled "Station and Elevation" `0x30FB`); the application
//! then ran `Add(name)` on the `StationElevationLabelStyles` collection
//! and assigned the label the added member, saving
//! `R14B_pv24a_after.dwg` — the added member `0x56AD` "LN R14 pv24
//! restyle target" (a styles object, the AECC entity census 50 = 50),
//! the label's record byte for byte the parent's and the style slot
//! alone re-aimed, fourteen other AECC records toggled at one bit each
//! (the application's own save churn).
//!
//! The proof replays the edit through the crate's own writer:
//! `add_new_label_style` (the collection's `Add`) makes the crate's
//! second member under the same collection owner, named the
//! application's added name (the pairing key), and
//! `set_station_elevation_label` re-aims the label's style slot; the
//! save is asserted against the application's after-stage under the
//! full pair rule: the whole-file AECC census, the AECC handle sets,
//! the operated record (class, layer, the typed record every field,
//! the reference lists position by position — the style slot naming
//! the paired added member), and — over EVERY `AECC_` record, no
//! family filter — the bytes: C's equal A's, and where they differ the
//! SAME difference stands in the application's own pair (A against the
//! parent) while C keeps the parent's bytes.
//!
//! Gated by `PV24_CAP_DIR`; without the variable every test returns
//! early, with a bogus folder every test fails at the capture's read.
//! No captured byte ships in the tree.
#![cfg(feature = "civil")]

use acadrust::classes::aec::civil::create::{add_new_label_style, set_station_elevation_label, NewLabelKind};
use acadrust::classes::aec::civil::LabelGroupRecord;
use acadrust::entities::{EntityType, ExtendedEntityData};
use acadrust::io::dwg::{DwgReader, DwgWriter};
use acadrust::objects::ObjectType;
use acadrust::types::Handle;
use acadrust::CadDocument;
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::PathBuf;

/// The restyle pair this file replays (the folder's `MANIFEST.md5`
/// spells their digests).
const STAGES: [&str; 2] = ["R14B_pv24a_before.dwg", "R14B_pv24a_after.dwg"];

/// The parent stage (the label styled "Station and Elevation").
const BEFORE: &str = "R14B_pv24a_before.dwg";

/// The application's own after-stage (the added member, the restyled
/// label).
const AFTER: &str = "R14B_pv24a_after.dwg";

/// The application's added member's name — the pairing key (the
/// crate's own added handle differs; the names pair the styles).
const ADDED_NAME: &str = "LN R14 pv24 restyle target";

/// The parent stage's one member (the refusal test's valid style).
const PARENT_STYLE_NAME: &str = "Station and Elevation";

// ---- the manifest gate ----

/// The capture folder; `None` without `PV24_CAP_DIR` (the gate's early
/// ok).
fn cap_dir() -> Option<PathBuf> {
    std::env::var_os("PV24_CAP_DIR").map(PathBuf::from)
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
    let path = std::env::temp_dir().join(format!("pv24restyle14_c_{tag}_{}.dwg", std::process::id()));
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
/// crate handle) for the operated records — the restyle runs at the
/// same handle. `created_styles` are the label-style pairs the
/// transition's style add produced (the application's handle vs the
/// crate's, by NAME): they pair in the handle sets and in the operated
/// record's reference slots, and are compared by presence — their own
/// bodies are the add form, a named difference. `unpaired_added` names
/// the application's own additions that have NO crate counterpart
/// (none here — the pair's census is 50 = 50 on both sides).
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
    // objects, not entities, their pairing is by name (named), and
    // their identity is proven where they are used (the restyled
    // label's hard style slot, in the reference check below).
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

/// The drawing's one station elevation label (there is exactly one in
/// each stage of the pair).
fn the_label(doc: &CadDocument) -> u64 {
    let hits: Vec<u64> = doc
        .entities()
        .filter_map(|e| match e {
            EntityType::Extended(x) => match &x.data {
                ExtendedEntityData::Civil(a) if a.dxf_name == "AECC_STATION_ELEVATION_LABEL" => {
                    Some(x.common.handle.value())
                }
                _ => None,
            },
            _ => None,
        })
        .collect();
    assert_eq!(hits.len(), 1, "the drawing holds {} station elevation labels, the one expected", hits.len());
    hits[0]
}

/// A non-label arch entity (the refusal test's wrong-class target).
fn a_non_label(doc: &CadDocument) -> u64 {
    doc.entities()
        .find_map(|e| match e {
            EntityType::Extended(x) => match &x.data {
                ExtendedEntityData::Civil(a) if a.dxf_name != "AECC_STATION_ELEVATION_LABEL" => {
                    Some(x.common.handle.value())
                }
                _ => None,
            },
            _ => None,
        })
        .expect("no other arch entity to refuse")
}

/// The collection member named `name` (the added member's pairing key;
/// there is exactly one).
fn the_style(doc: &CadDocument, name: &str) -> u64 {
    let hits: Vec<u64> = doc
        .objects
        .iter()
        .filter_map(|(h, o)| match o {
            ObjectType::Civil(a)
                if a.dxf_name == "AECC_LABEL_COLLECTOR_STYLE" && a.label_style_name().as_deref() == Some(name) =>
            {
                Some(h.value())
            }
            _ => None,
        })
        .collect();
    assert_eq!(hits.len(), 1, "'{name}': the member is not unique");
    hits[0]
}

// ---- the tests ----

/// The manifest gate itself: the pair verifies before anything reads
/// them.
#[test]
fn the_pair_verifies_against_the_manifest() {
    if let Some(dir) = cap_dir() {
        check_manifest(&dir, &STAGES);
    }
}

/// The crate restyles like the application: on the parent stage the
/// crate adds its own second collection member through
/// `add_new_label_style` (named the application's added name — the
/// pairing key), calls `set_station_elevation_label` with it, saves,
/// and the saved drawing meets the application's after-stage under the
/// full pair rule. The carried form (`style = None`) keeps the
/// record's own style slot. The refusals, by name.
#[test]
fn the_crate_restyles_like_the_application() {
    let Some(dir) = cap_dir() else { return };
    check_manifest(&dir, &STAGES);
    let b = open_stage(&dir, BEFORE);
    let a = open_stage(&dir, AFTER);
    // The label: one per stage, the same handle on both sides (the
    // application restyled the label in place).
    let label = the_label(&b);
    assert_eq!(the_label(&a), label, "the application's restyle kept the label's handle");
    // The application's added member, and the parent's own member (the
    // refusal test's valid style).
    let app_added = the_style(&a, ADDED_NAME);
    let parent_style = the_style(&b, PARENT_STYLE_NAME);
    // The crate's replay: the collection's own second member, then the
    // carried form (the record's own slot stays), then the restyle.
    let mut doc = open_stage(&dir, BEFORE);
    set_station_elevation_label(&mut doc, Handle::new(label), None)
        .unwrap_or_else(|e| panic!("the carried update refused: {e}"));
    assert_eq!(
        refs_of(&doc, label)[3],
        refs_of(&b, label)[3],
        "the carried update moved the style slot"
    );
    let added = add_new_label_style(
        &mut doc,
        NewLabelKind::ProfileViewStationElevation,
        ADDED_NAME,
        |_| {},
    )
    .unwrap_or_else(|e| panic!("the style add refused: {e}"));
    set_station_elevation_label(&mut doc, Handle::new(label), Some(added))
        .unwrap_or_else(|e| panic!("the restyle refused: {e}"));
    let c = save_and_reopen(&doc, "pv24_restyle");
    let t = open_stage(&dir, BEFORE);
    assert_stage_pair(
        &c,
        &a,
        &t,
        &[(label, label)],
        &[(app_added, added.value())],
        &[],
        "the pv24 restyle",
    );
    // The restyle's identity at the slot: the crate's after-label names
    // the crate's added member, the application's names its own — the
    // pairing the reference check above proved position by position.
    assert_eq!(
        refs_of(&c, label)[3],
        (added.value(), 5),
        "the crate's after-label does not name its added member at the hard style slot"
    );
    assert_eq!(
        refs_of(&a, label)[3],
        (app_added, 5),
        "the application's after-label does not name its added member at the hard style slot"
    );
    // The record's byte span carried: the crate's after-label record is
    // byte for byte the parent's, and the application's pair agrees
    // (the restyle touched the reference slot alone).
    let (rb, rc, ra) = (record_raw_of(&t, label), record_raw_of(&c, label), record_raw_of(&a, label));
    assert_eq!(rc, rb, "the crate's after-label record bytes differ from the parent's");
    assert_eq!(ra, rb, "the application's restyle rewrote the record's bytes");
    // The refusals, by name.
    let mut d2 = open_stage(&dir, BEFORE);
    let not_found = set_station_elevation_label(&mut d2, Handle::new(0x1), Some(Handle::new(parent_style)))
        .expect_err("a missing label was accepted");
    assert!(
        not_found.to_string().contains("was not found"),
        "the missing label's refusal is not the recorded one: {not_found}"
    );
    let other = a_non_label(&d2);
    let not_label = set_station_elevation_label(&mut d2, Handle::new(other), Some(Handle::new(parent_style)))
        .expect_err("a non-label record was accepted");
    assert!(
        not_label.to_string().contains("not a station elevation label"),
        "the wrong-class refusal is not the recorded one: {not_label}"
    );
    let bad_style = set_station_elevation_label(&mut d2, Handle::new(label), Some(Handle::new(0x1)))
        .expect_err("an unreadable style was accepted");
    assert!(
        bad_style.to_string().contains("not a civil object this crate reads"),
        "the unreadable-style refusal is not the recorded one: {bad_style}"
    );
}
