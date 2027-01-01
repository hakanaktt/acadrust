//! Proof tests on the application's own stages: the alignment label-group
//! rows (2, 5) of the ptalign lane — the creates and the erase the
//! application recorded in the `almingeo` stages P0–P3 (Civil 3D 2027),
//! replayed through this crate's own writers
//! (`add_alignment_label_group`, `remove_alignment_label_group`).
//!
//! The three-column equality every test asserts (the lane brief's §3):
//! for a transition T → A (the application's before- and after-stage)
//! and C (T with the crate's operation applied, the application's own
//! parameters),
//!   1. the operated records: the typed read (every field) and the
//!      reference list of C's record equal A's counterpart's — the same
//!      handle for an edit; for a create the counterpart by creation
//!      order (the crate allocates its own handles: a NAMED difference,
//!      never a failure); for a create every created label record equals
//!      its counterpart field for field too;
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
//!   * the crate's own handles for the created groups (rule 1's create
//!     clause): the application's P1 groups sit at `5E56`, `5E57`, `5E58`,
//!     `5E59`; the crate's are allocated at create time and paired by
//!     creation order;
//!   * the zero-label minor-station form: the application's `5E57` (a
//!     minor-station group of increment 20.0) holds ZERO labels — the
//!     crate accepts the empty list for the minor-station kind alone
//!     and creates the fourth counterpart; the refusal ("alignment
//!     label group out of the recorded form") stays for every other
//!     kind and is asserted by name;
//!   * the application's save-time rewrite of the pre-existing groups'
//!     label-key order (the LA report's gap B): where a byte difference
//!     stands, it stands in the application's own pair too, and C keeps
//!     T's bytes there (asserted, by handle).
//!
//! The stage folder is gated by the environment variable `ALG_CAP_DIR`
//! (the `appcheck3` capture folder): every test returns early when the
//! variable is unset, and every stage's md5 is verified against the
//! folder's `MANIFEST.md5` before anything reads it — with the variable
//! naming an empty folder, every test fails.
#![cfg(feature = "civil")]

use acadrust::classes::aec::civil::create::{
    add_alignment_label_group, remove_alignment_label_group, AlignmentGroupLabel, AlignmentLabelGroup,
    AlignmentLabelGroupKind, LabelKeyValue,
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

/// The `almingeo` stages (the folder's `MANIFEST.md5` spells their
/// digests; the manifest itself holds 106 entries and is verified entry
/// by entry).
const STAGES: [&str; 4] = [
    "P0_almingeo_0.dwg",
    "P1_almingeo_1.dwg",
    "P2_almingeo_2.dwg",
    "P3_almingeo_3.dwg",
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

/// The stage folder; `None` without `ALG_CAP_DIR` (the gate's early ok).
fn cap_dir() -> Option<PathBuf> {
    std::env::var_os("ALG_CAP_DIR").map(PathBuf::from)
}

/// Verifies the `almingeo` stages' md5s against the folder's
/// `MANIFEST.md5` — before anything reads them. A missing manifest or
/// entry, or a differing digest, is the failure (the folder's capture is
/// the oracle; a test that reads other bytes proves nothing).
fn check_manifest(dir: &std::path::Path) {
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

// ---- the create parameters (the producer example's port) ----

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
    fn raw_double(&mut self) -> Option<f64> {
        let mut b = [0u8; 8];
        for out in &mut b {
            *out = self.byte()?;
        }
        Some(f64::from_le_bytes(b))
    }
    fn bit_double(&mut self) -> Option<f64> {
        match self.bits(2)? {
            0 => self.raw_double(),
            1 => Some(1.0),
            2 => Some(0.0),
            _ => None,
        }
    }
    fn bit_long(&mut self) -> Option<i32> {
        match self.bits(2)? {
            0 => self.raw_long(),
            1 => self.byte().map(i32::from),
            2 => Some(0),
            _ => None,
        }
    }
}

/// The alignment label group's class run out of the application's own
/// record residual: 3 flag bits, BD start, BD end, then BD increment
/// (station families) or BL count + count × (2 mode bits + raw 32-bit
/// kind) (geometry point). Nothing may remain after it — `record_full`
/// (labels.rs) reserves the close out of the residual, so the residual
/// is the class run alone.
fn parse_run(residual: &[u8], residual_bits: usize, geompoint: bool, app: u64) -> ((u32, f64, f64), Option<f64>, Vec<u32>) {
    let mut p = RunBits::new(residual, residual_bits);
    let flags = p.bits(3).unwrap_or_else(|| panic!("{app:#x}: run flags past the residual"));
    let start = p.bit_double().unwrap_or_else(|| panic!("{app:#x}: run start past the residual"));
    let end = p.bit_double().unwrap_or_else(|| panic!("{app:#x}: run end past the residual"));
    let mut inc = None;
    let mut kinds = Vec::new();
    if geompoint {
        let n = p.bit_long().unwrap_or_else(|| panic!("{app:#x}: run kind count past the residual"));
        for _ in 0..n {
            if p.bits(2) != Some(0) {
                panic!("{app:#x}: a point kind is not in the raw-32 form the create writer serves");
            }
            kinds.push(p.raw_long().unwrap_or_else(|| panic!("{app:#x}: a point kind past the residual")) as u32);
        }
    } else {
        inc = Some(p.bit_double().unwrap_or_else(|| panic!("{app:#x}: run increment past the residual")));
    }
    let leftover = residual_bits - p.pos;
    // `record_full` (labels.rs) reserves the 19-bit close (B + BS
    // 0x04BE) OUT of the residual: the residual is the class run alone,
    // so nothing may remain after it.
    if leftover != 0 {
        panic!("{app:#x}: the residual holds {leftover} bits after the run — a form the create writer does not serve");
    }
    ((flags, start, end), inc, kinds)
}

/// A decoded label as the create writer takes it: keys typed, ids
/// carried, no overrides and no nested labels (the created records'
/// form; anything else is named, not folded away).
fn map_label(l: &LabelGroupLabel, app: u64) -> AlignmentGroupLabel {
    assert!(l.node.nested.is_empty(), "{app:#x}: the app label carries nested labels — not the create form");
    assert!(l.overrides.is_empty(), "{app:#x}: the app label carries overrides — not the create form");
    let keys = l
        .node
        .keys
        .iter()
        .map(|(k, v)| {
            let tv = match v {
                KeyValue::Double(d) => LabelKeyValue::Double(*d),
                KeyValue::Long(n) => LabelKeyValue::Long(*n as u32),
                KeyValue::Byte(b) => LabelKeyValue::Byte(*b),
                _ => panic!(
                    "{app:#x}: key {k:#x} holds a value the create writer's LabelKeyValue does not serve (only Double, Long, Byte do)"
                ),
            };
            (*k, tv)
        })
        .collect();
    AlignmentGroupLabel { keys, ids: l.node.ids.clone(), overrides: Vec::new() }
}

/// The five settings doubles out of the decoded settings (the writer's
/// BD doubles[2] and the reader's BL stagger consume the same 2 mode
/// bits — the recorded form is 0 in both).
fn map_doubles(s: &acadrust::classes::aec::civil::LabelGroupSettings, app: u64) -> [f64; 5] {
    assert_eq!(s.stagger, 0, "{app:#x}: the app settings' stagger reads {} — the create writer serves 0 only", s.stagger);
    assert!(
        s.keys.len() == 1 && matches!(s.keys[0].1, KeyValue::None),
        "{app:#x}: the app settings carry {} keys, not the one bare label-set key the create writer serves",
        s.keys.len()
    );
    [s.doubles[0], s.doubles[1], 0.0, s.doubles[2], s.doubles[3]]
}

// ---- the tests ----

/// The manifest gate itself: every stage's digest verifies before
/// anything reads the folder.
#[test]
fn the_stages_verify_against_the_manifest() {
    let Some(dir) = cap_dir() else { return };
    check_manifest(&dir);
}

/// The application's own P1 created groups — `5E56`, `5E57`, `5E58`,
/// `5E59` — read through the typed reader, every field, and re-encode
/// bit for bit (`5E57` reads ZERO labels: the zero-label minor-station
/// form, the fifth reference the sibling, no per-label pointers).
#[test]
fn the_applications_own_created_groups_read_field_for_field() {
    let Some(dir) = cap_dir() else { return };
    check_manifest(&dir);
    let p1 = open_stage(&dir, "P1_almingeo_1.dwg");
    for (app, want_labels, want_refs) in
        [(0x5E56_u64, 12usize, 17usize), (0x5E57, 0, 5), (0x5E58, 11, 15), (0x5E59, 11, 15)]
    {
        let a = arch(&p1, app).unwrap_or_else(|| panic!("{app:#x} missing from P1"));
        let (rec, start, end) = a
            .label_group_record_at()
            .unwrap_or_else(|| panic!("{app:#x}: the record does not decode"));
        assert_eq!(rec.labels.len(), want_labels, "{app:#x}: the label count");
        assert_eq!(a.typed_handles().len(), want_refs, "{app:#x}: the reference count");
        let raw = a.raw_dwg_data.clone().unwrap_or_else(|| panic!("{app:#x}: no raw stream"));
        let enc = rec.encoded();
        assert!(
            end - start <= enc.len() * 8 && end <= raw.len() * 8,
            "{app:#x}: the record's bit range does not fit its streams"
        );
        for i in 0..(end - start) {
            let rb = (raw[(start + i) / 8] >> (7 - (start + i) % 8)) & 1;
            let eb = (enc[i / 8] >> (7 - i % 8)) & 1;
            assert_eq!(rb, eb, "{app:#x}: the re-encode differs from the captured bytes at bit {i}");
        }
    }
    // The zero-label form's own read: its references are
    // exactly [0, 0, alignment 55F1, style 2B56, sibling 55F2].
    let r57 = refs_of(&p1, 0x5E57);
    assert_eq!(
        r57.iter().map(|(v, _)| *v).collect::<Vec<_>>(),
        [0, 0, 0x55F1, 0x2B56, 0x55F2],
        "5E57: the zero-label reference form"
    );
}

/// The crate creates the groups the application's way: from P0, the
/// minor-station group of `5E56` (increment 10.0, 12 labels), the
/// zero-label minor-station form of `5E57` (increment 20.0 — accepted
/// for the minor-station kind alone, the refusal stays for every other
/// kind and is asserted by name), and the two geometry-point groups of
/// `5E58`/`5E59` (11 labels each, style `47DB`, the point kinds
/// verbatim), the parameters exactly as the producer example builds
/// them from the application's own records — rule (1)–(4) against the
/// application's P1, all four counterparts paired by creation order.
#[test]
fn the_crate_creates_the_groups_the_application_way() {
    let Some(dir) = cap_dir() else { return };
    check_manifest(&dir);
    let p1 = open_stage(&dir, "P1_almingeo_1.dwg");
    let mut doc = open_stage(&dir, "P0_almingeo_0.dwg");
    let alignment = Handle::new(refs_of(&doc, 0x55F2)[2].0);

    // The minor-station create (the application's 5E56: increment 10.0).
    let r = record_at(&p1, 0x5E56).unwrap_or_else(|| panic!("5E56: no record"));
    let ((flags, rs, re), inc, kinds) = parse_run(&r.residual, r.residual_bits, false, 0x5E56);
    assert_eq!(inc, Some(10.0), "5E56: the parsed increment against the brief's 10.0");
    let group = AlignmentLabelGroup {
        kind: AlignmentLabelGroupKind::MinorStation,
        labels: r.labels.iter().map(|l| map_label(l, 0x5E56)).collect(),
        words: r.settings.words,
        doubles: map_doubles(&r.settings, 0x5E56),
        range: (flags, rs, re),
        increment: inc,
        point_kinds: kinds,
        guid: r.guid,
    };
    let style = Handle::new(refs_of(&p1, 0x5E56)[3].0);
    assert_eq!(style.value(), 0x2B56, "5E56: the minor-station style against the brief's 2B56");
    let layer = layer_of(&p1, 0x5E56);
    let h56 = add_alignment_label_group(&mut doc, alignment, style, Some(&layer), &group)
        .unwrap_or_else(|e| panic!("5E56: minor-station create refused: {e}"));

    // The zero-label minor-station form (the application's 5E57):
    // accepted for the minor-station kind alone. The create carries the
    // application's own parameters (the (0, 0) range, increment 20.0),
    // the sibling search finds the alignment's own station group
    // `55F2`, and the counterpart pairs by creation order. The refusal
    // stays for every other kind, by name — the empty station group
    // below.
    let r57 = record_at(&p1, 0x5E57).unwrap_or_else(|| panic!("5E57: no record"));
    assert!(r57.labels.is_empty(), "5E57: the record is expected to hold zero labels");
    let ((flags57, rs57, re57), inc57, _) = parse_run(&r57.residual, r57.residual_bits, false, 0x5E57);
    assert_eq!(inc57, Some(20.0), "5E57: the parsed increment against the brief's 20.0");
    let group57 = AlignmentLabelGroup {
        kind: AlignmentLabelGroupKind::MinorStation,
        labels: Vec::new(),
        words: r57.settings.words,
        doubles: map_doubles(&r57.settings, 0x5E57),
        range: (flags57, rs57, re57),
        increment: inc57,
        point_kinds: Vec::new(),
        guid: r57.guid,
    };
    let h57 = add_alignment_label_group(
        &mut doc,
        alignment,
        Handle::new(refs_of(&p1, 0x5E57)[3].0),
        Some(&layer),
        &group57,
    )
    .unwrap_or_else(|e| panic!("5E57: the zero-label minor form refused: {e}"));
    // The refusal stays for every other kind: an empty STATION group is
    // out of the recorded form, by name.
    let empty_station = AlignmentLabelGroup {
        kind: AlignmentLabelGroupKind::Station,
        labels: Vec::new(),
        words: r57.settings.words,
        doubles: map_doubles(&r57.settings, 0x5E57),
        range: (flags57, rs57, re57),
        increment: inc57,
        point_kinds: Vec::new(),
        guid: r57.guid,
    };
    let refused = add_alignment_label_group(
        &mut doc,
        alignment,
        Handle::new(refs_of(&p1, 0x5E56)[3].0),
        Some(&layer),
        &empty_station,
    );
    let err = refused.err().unwrap_or_else(|| {
        panic!("the empty station group was ACCEPTED — the refusal must stay for every kind but the minor's")
    });
    assert!(
        err.to_string().contains("alignment label group out of the recorded form"),
        "the refusal is not the recorded one: {err}"
    );

    // The geometry-point creates (the application's 5E58 / 5E59).
    let mut created: Vec<(u64, u64)> = vec![(0x5E56, h56.value()), (0x5E57, h57.value())];
    for app in [0x5E58_u64, 0x5E59] {
        let r = record_at(&p1, app).unwrap_or_else(|| panic!("{app:#x}: no record"));
        let ((flags, rs, re), inc, kinds) = parse_run(&r.residual, r.residual_bits, true, app);
        assert!(inc.is_none(), "{app:#x}: a geometry-point group carries no increment");
        assert_eq!(
            kinds.len(),
            14,
            "{app:#x}: the run's point kinds — the record carries 14 beside its 11 labels, and the create takes them verbatim"
        );
        let group = AlignmentLabelGroup {
            kind: AlignmentLabelGroupKind::GeomPoint,
            labels: r.labels.iter().map(|l| map_label(l, app)).collect(),
            words: r.settings.words,
            doubles: map_doubles(&r.settings, app),
            range: (flags, rs, re),
            increment: None,
            point_kinds: kinds,
            guid: r.guid,
        };
        let style = Handle::new(refs_of(&p1, app)[3].0);
        assert_eq!(style.value(), 0x47DB, "{app:#x}: the geometry-point style against the brief's 47DB");
        let layer = layer_of(&p1, app);
        let h = add_alignment_label_group(&mut doc, alignment, style, Some(&layer), &group)
            .unwrap_or_else(|e| panic!("{app:#x}: geometry-point create refused: {e}"));
        created.push((app, h.value()));
    }

    let c = save_and_reopen(&doc, "alg_creates");
    let p0 = open_stage(&dir, "P0_almingeo_0.dwg");
    assert_stage_pair(&c, &p1, &p0, &created, &[], "the almingeo creates");
}

/// The crate erases the group the application's way: the `almingeo`
/// erase transition (P2 → P3, geometry-point group `5E58`,
/// BRIEF_LA_ALIGN §3's LA-1) through `remove_alignment_label_group`;
/// rule (1)–(4).
#[test]
fn the_crate_erases_the_group_the_application_way() {
    let Some(dir) = cap_dir() else { return };
    check_manifest(&dir);
    let p2 = open_stage(&dir, "P2_almingeo_2.dwg");
    let p3 = open_stage(&dir, "P3_almingeo_3.dwg");
    let mut doc = open_stage(&dir, "P2_almingeo_2.dwg");
    remove_alignment_label_group(&mut doc, Handle::new(0x5E58))
        .unwrap_or_else(|e| panic!("the erase of 5E58 refused: {e}"));
    let c = save_and_reopen(&doc, "alg_erase");
    assert_stage_pair(&c, &p3, &p2, &[(0x5E58, 0x5E58)], &[], "the almingeo erase of 5E58");
}
