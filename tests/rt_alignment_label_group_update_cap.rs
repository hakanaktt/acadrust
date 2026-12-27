//! Proof tests on the application's own stages for the update (U)
//! writer of the alignment label groups — round 14, lane `algupd14`
//! (Civil 3D 2027): the rows the base file
//! `rt_alignment_other_groups_cap.rs` leaves to this lane. Row 5 first
//! (the geometry points' bag key order), then row 2 (the minor
//! stations), the inverse restyles of rows 3 and 4 (the
//! station-equation and design-speed groups), and the forward
//! restyle-with-change of rows 3 and 4 — lane `appcr14` part A2's
//! stages, whose second style pre-exists the edit's save, replayed the
//! way the profile curve groups' forward proof replays theirs.
//!
//! The three-column equality the base file's header states holds here
//! too: for a transition T → A (the application's before- and
//! after-stage) and C (T with the crate's operation applied), the
//! operated records are asserted in the test body — for this lane's
//! rows the record's COMPLETE raw data (the reader's bit range packed
//! into bytes) must equal the application's counterpart's — and every
//! other object runs under the pair rules 2–4
//! ([`assert_stage_others`]).
//!
//! The stage folder is gated by the environment variable `ALGU_CAP_DIR`
//! (this lane's verified copy of the capture): every test returns early
//! when the variable is unset, and every entry of the folder's
//! `MANIFEST.md5` is verified before anything reads a stage — with the
//! variable naming an empty folder, every test fails. The crate-made
//! files are written under `ALGU_WORK_DIR` as the report's fixed
//! `algupd14_u_*.dwg` names.
#![cfg(feature = "civil")]

use acadrust::classes::aec::civil::create::{
    set_alignment_label_group, AlignmentLabelGroupKind, AlignmentLabelGroupUpdate,
    AlignmentUpdateLabel, LabelKeyValue,
};
use acadrust::classes::aec::civil::{KeyValue, LabelGroupRecord};
use acadrust::entities::{EntityType, ExtendedEntityData};
use acadrust::io::dwg::{DwgReader, DwgWriter};
use acadrust::types::Handle;
use acadrust::CadDocument;
use std::collections::BTreeMap;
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

/// MD5 (RFC 1321), inline: the crate carries no md5 dependency and this
/// file adds none. Verified against `md5sum`'s digests at first use.
fn md5(bytes: &[u8]) -> [u8; 16] {
    const S: [u32; 64] = [
        7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22, 5, 9, 14, 20, 5, 9, 14, 20, 5,
        9, 14, 20, 5, 9, 14, 20, 4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23, 6, 10,
        15, 21, 6, 10, 15, 21, 6, 10, 15, 21, 6, 10, 15, 21,
    ];
    const K: [u32; 64] = [
        0xd76a_a478,
        0xe8c7_b756,
        0x2420_70db,
        0xc1bd_ceee,
        0xf57c_0faf,
        0x4787_c62a,
        0xa830_4613,
        0xfd46_9501,
        0x6980_98d8,
        0x8b44_f7af,
        0xffff_5bb1,
        0x895c_d7be,
        0x6b90_1122,
        0xfd98_7193,
        0xa679_438e,
        0x49b4_0821,
        0xf61e_2562,
        0xc040_b340,
        0x265e_5a51,
        0xe9b6_c7aa,
        0xd62f_105d,
        0x0244_1453,
        0xd8a1_e681,
        0xe7d3_fbc8,
        0x21e1_cde6,
        0xc337_07d6,
        0xf4d5_0d87,
        0x455a_14ed,
        0xa9e3_e905,
        0xfcef_a3f8,
        0x676f_02d9,
        0x8d2a_4c8a,
        0xfffa_3942,
        0x8771_f681,
        0x6d9d_6122,
        0xfde5_380c,
        0xa4be_ea44,
        0x4bde_cfa9,
        0xf6bb_4b60,
        0xbebf_bc70,
        0x289b_7ec6,
        0xeaa1_27fa,
        0xd4ef_3085,
        0x0488_1d05,
        0xd9d4_d039,
        0xe6db_99e5,
        0x1fa2_7cf8,
        0xc4ac_5665,
        0xf429_2244,
        0x432a_ff97,
        0xab94_23a7,
        0xfc93_a039,
        0x655b_59c3,
        0x8f0c_cc92,
        0xffef_f47d,
        0x8584_5dd1,
        0x6fa8_7e4f,
        0xfe2c_e6e0,
        0xa301_4314,
        0x4e08_11a1,
        0xf753_7e82,
        0xbd3a_f235,
        0x2ad7_d2bb,
        0xeb86_d391,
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
            *w = u32::from_le_bytes([
                chunk[4 * i],
                chunk[4 * i + 1],
                chunk[4 * i + 2],
                chunk[4 * i + 3],
            ]);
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

/// The stage folder; `None` without `ALGU_CAP_DIR` (the gate's early ok).
fn cap_dir() -> Option<PathBuf> {
    std::env::var_os("ALGU_CAP_DIR").map(PathBuf::from)
}

/// The writable folder (`ALGU_WORK_DIR` — the crate-made files the
/// report lists); the system temporary folder without it.
fn work_dir() -> PathBuf {
    std::env::var_os("ALGU_WORK_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir)
}

/// Verifies EVERY entry of the folder's `MANIFEST.md5` before anything
/// reads a stage. A missing manifest or file, or a differing digest, is
/// the failure (the folder's capture is the oracle; a test that reads
/// other bytes proves nothing).
fn check_manifest(dir: &std::path::Path) {
    let manifest_path = dir.join("MANIFEST.md5");
    let manifest = std::fs::read_to_string(&manifest_path).unwrap_or_else(|e| {
        panic!(
            "{}: no MANIFEST.md5 to verify the stages against: {e}",
            manifest_path.display()
        )
    });
    let mut checked = 0usize;
    for line in manifest.lines() {
        let mut it = line.split_whitespace();
        let (Some(digest), Some(file)) = (it.next(), it.next()) else {
            continue;
        };
        let bytes =
            std::fs::read(dir.join(file)).unwrap_or_else(|e| panic!("{file}: unreadable: {e}"));
        assert_eq!(
            md5_hex(&bytes),
            digest,
            "{file}: the stage's md5 differs from the manifest's — the capture is the oracle"
        );
        checked += 1;
    }
    assert!(
        checked > 0,
        "{}: the manifest holds no entries",
        manifest_path.display()
    );
}

/// Opens one manifest-verified stage.
fn open_stage(dir: &std::path::Path, name: &str) -> CadDocument {
    DwgReader::from_file(dir.join(name))
        .unwrap_or_else(|e| panic!("{name}: {e}"))
        .read()
        .unwrap_or_else(|e| panic!("{name}: parse: {e}"))
}

/// Saves C as a real DWG under the gate's work folder (the proof is the
/// round trip through the file) and re-opens it; every comparison below
/// runs on the saved bytes. The name is the report's fixed crate-made
/// file name (`algupd14_u_*.dwg`).
fn save_and_reopen(doc: &CadDocument, name: &str) -> CadDocument {
    let path = work_dir().join(name);
    DwgWriter::write_to_file(&path, doc).unwrap_or_else(|e| panic!("{name}: write failed: {e}"));
    DwgReader::from_file(&path)
        .unwrap_or_else(|e| panic!("{name}: reopen: {e}"))
        .read()
        .unwrap_or_else(|e| panic!("{name}: reopen parse: {e}"))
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
        let ExtendedEntityData::Civil(a) = &x.data else {
            continue;
        };
        if !FAMILY.contains(&a.dxf_name.as_str()) {
            continue;
        }
        let raw = a
            .raw_dwg_data
            .clone()
            .unwrap_or_else(|| panic!("{:#x}: no raw stream", x.common.handle.value()));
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

/// The record's COMPLETE raw data: the reader's bit range (tag through
/// class run) packed MSB-first into bytes, position-free — the crate's
/// record sits at its own block offset, the application's at its own.
fn record_raw(doc: &CadDocument, app: u64) -> (Vec<u8>, usize) {
    let a = arch(doc, app).unwrap_or_else(|| panic!("{app:#x}: no entity"));
    let raw = a
        .raw_dwg_data
        .clone()
        .unwrap_or_else(|| panic!("{app:#x}: no raw stream"));
    let (_, start, end) = a
        .label_group_record_at()
        .unwrap_or_else(|| panic!("{app:#x}: the record does not decode"));
    let nbits = end - start;
    let mut out = vec![0u8; nbits.div_ceil(8)];
    for i in 0..nbits {
        let bit = (raw[(start + i) / 8] >> (7 - (start + i) % 8)) & 1;
        out[i / 8] |= bit << (7 - i % 8);
    }
    (out, nbits)
}

/// The pair rules over every object BESIDE the operated records: rules
/// 2, 3 and 4 (the base file's form, unchanged).
fn assert_stage_others(
    c: &CadDocument,
    a: &CadDocument,
    t: &CadDocument,
    pairs: &[(u64, u64)],
    unpaired_added: &[u64],
    what: &str,
) {
    // Rule 4 — the whole-file AECC census equals the after-stage's, the
    // named gaps aside (each `unpaired_added` handle is one record of
    // its class the crate must not hold).
    let (cen_c, cen_a, ha) = (census_of(c), census_of(a), aecc_handles(a));
    let mut gap_classes: BTreeMap<String, usize> = BTreeMap::new();
    for &uh in unpaired_added {
        if let Some(dxf) = ha.get(&uh) {
            *gap_classes.entry(dxf.clone()).or_default() += 1;
        }
    }
    let mut diff = String::new();
    for k in cen_a
        .keys()
        .chain(cen_c.keys())
        .collect::<std::collections::BTreeSet<_>>()
    {
        let expected_a = cen_a
            .get(k)
            .map(|n| n - gap_classes.get(k).copied().unwrap_or(0));
        if expected_a != cen_c.get(k).copied() {
            #[expect(
                clippy::let_underscore_must_use,
                reason = "writing to a `String` cannot fail"
            )]
            let _ = write!(
                diff,
                " {}={:?} vs {:?}",
                k.trim_start_matches("AECC_"),
                cen_c.get(k),
                expected_a
            );
        }
    }
    assert!(
        diff.is_empty(),
        "{what}: the AECC census differs (C vs A):{diff}"
    );

    // Rule 3 — the AECC handle sets differ by the application's own save
    // churn only.
    let (ha, hc, ht) = (aecc_handles(a), aecc_handles(c), aecc_handles(t));
    let pruned_a: Vec<u64> = ht.keys().copied().filter(|h| !ha.contains_key(h)).collect();
    let pruned_c: Vec<u64> = ht.keys().copied().filter(|h| !hc.contains_key(h)).collect();
    assert_eq!(
        pruned_a, pruned_c,
        "{what}: the pruned handles differ (C vs A)"
    );
    let added_a: Vec<u64> = ha.keys().copied().filter(|h| !ht.contains_key(h)).collect();
    let added_c: Vec<u64> = hc.keys().copied().filter(|h| !ht.contains_key(h)).collect();
    for &uh in unpaired_added {
        assert!(
            added_a.contains(&uh),
            "{what}: named gap handle {uh:#x} is not among the application's additions"
        );
        assert!(
            !added_c.contains(&uh) && !hc.contains_key(&uh),
            "{what}: {uh:#x} must have no crate counterpart"
        );
    }
    let paired_added = added_a.len() - unpaired_added.len();
    assert_eq!(
        paired_added,
        added_c.len(),
        "{what}: the additions' counts differ (C has [{}], A has [{}])",
        added_c
            .iter()
            .map(|h| format!("{h:#x}"))
            .collect::<Vec<_>>()
            .join(","),
        added_a
            .iter()
            .map(|h| format!("{h:#x}"))
            .collect::<Vec<_>>()
            .join(",")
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

    // Rule 2 — every other family record equals A's byte for byte; where
    // it does not, the SAME difference stands in the application's own
    // pair (A against T) and C keeps T's bytes there.
    let (fa, fc, ft) = (family_map(a), family_map(c), family_map(t));
    for (h, ra) in &fa {
        if pairs.iter().any(|&(x, y)| x == *h || y == *h) {
            continue; // the operated records: the test body's own asserts
        }
        let Some(rc) = fc.get(h) else { continue }; // pruned: rule 3 above
        assert_eq!(
            ra.dxf, rc.dxf,
            "{what}: {h:#x}: the class differs between C and A"
        );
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
            rc.raw,
            rt.raw,
            "{what}: {h:#x}: C's bytes match neither A's nor T's ({}) — an unnamed difference",
            first_diff_bit(&rc.raw, &rt.raw)
        );
    }
}

// ---- the geometry-point update (the base file's form) ----

struct RunBits<'a> {
    data: &'a [u8],
    pos: usize,
    end: usize,
}

impl<'a> RunBits<'a> {
    fn new(data: &'a [u8], end_bits: usize) -> Self {
        Self {
            data,
            pos: 0,
            end: end_bits.min(data.len() * 8),
        }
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
/// count × (2 mode bits + raw 32-bit kind). Nothing may remain after it.
fn parse_run(
    residual: &[u8],
    residual_bits: usize,
    app: u64,
) -> ((u32, f64, f64), Option<f64>, Vec<u32>) {
    let mut p = RunBits::new(residual, residual_bits);
    let flags = p
        .bits(3)
        .unwrap_or_else(|| panic!("{app:#x}: run flags past the residual"));
    let start = p
        .bit_double()
        .unwrap_or_else(|| panic!("{app:#x}: run start past the residual"));
    let end = p
        .bit_double()
        .unwrap_or_else(|| panic!("{app:#x}: run end past the residual"));
    let mut kinds = Vec::new();
    let n = p
        .bit_long()
        .unwrap_or_else(|| panic!("{app:#x}: run kind count past the residual"));
    for _ in 0..n {
        if p.bits(2) != Some(0) {
            panic!("{app:#x}: a point kind is not in the raw-32 form the writer serves");
        }
        kinds.push(
            p.raw_long()
                .unwrap_or_else(|| panic!("{app:#x}: a point kind past the residual"))
                as u32,
        );
    }
    assert_eq!(
        residual_bits, p.pos,
        "{app:#x}: the residual holds bits after the run"
    );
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
            assert!(
                l.overrides.is_empty(),
                "{app:#x}: the label carries overrides — not the P1 form"
            );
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

/// The geometry-point group's update as the record's own decoded
/// fields, with the given style slot.
fn geompoint_update(
    record: &LabelGroupRecord,
    app: u64,
    style: Option<Handle>,
) -> AlignmentLabelGroupUpdate {
    let ((flags, rs, re), increment, kinds) =
        parse_run(&record.residual, record.residual_bits, app);
    assert!(
        increment.is_none(),
        "{app:#x}: a geometry-point group carries no increment"
    );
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

// ---- the tests ----

#[test]
fn the_stages_verify_against_the_manifest() {
    let Some(dir) = cap_dir() else { return };
    check_manifest(&dir);
}

/// Row 5, the key-order rewrite closed (the named difference D040). From
/// P1 the crate restyles the geometry-point groups `5E58`/`5E59` to the
/// style the application's P2 carries (`47D7`, which pre-exists in P1 —
/// an isolated pair), the way the base file's restyle test drives the
/// update. What this test proves NOW beyond the base's order-free form:
/// the crate's two records' COMPLETE raw data equal the application's P2
/// records' (`assert_eq!` on the raw bytes; the message names both
/// lengths and the first differing bit) — the application's save
/// rewrites each label bag from its first double key on, the order the
/// observation record derives (from the first double key: the double
/// keys lead in read order, the remaining keys follow reversed; keys
/// before the first double stay; verified on all 34 bags of the pair),
/// and
/// `labels_in` writes it, so the restyled record is byte for byte the
/// application's. The reference lists equal position by position (the
/// style slot is reference 3, a hard pointer). No object outside the
/// two records differs ([`assert_stage_others`]).
#[test]
fn the_crate_restyles_the_geompoint_groups_in_the_key_order_the_application_saves() {
    let Some(dir) = cap_dir() else { return };
    check_manifest(&dir);
    let p1 = open_stage(&dir, "P1_almingeo_1.dwg");
    let p2 = open_stage(&dir, "P2_almingeo_2.dwg");

    // The restyle of both geometry-point groups, from P1.
    let mut doc = open_stage(&dir, "P1_almingeo_1.dwg");
    for app in [0x5E58_u64, 0x5E59] {
        let record = record_at(&p1, app).unwrap_or_else(|| panic!("{app:#x}: no record"));
        let update = geompoint_update(&record, app, Some(Handle::new(0x47D7)));
        set_alignment_label_group(&mut doc, Handle::new(app), &update)
            .unwrap_or_else(|e| panic!("{app:#x}: the restyle refused: {e}"));
    }
    let c = save_and_reopen(&doc, "algupd14_u_geompoint.dwg");

    // The operated records: the reference lists (the style slot is
    // reference 3, a hard pointer) and the records' COMPLETE raw data
    // equal to P2's.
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
        let ((raw_a, bits_a), (raw_c, bits_c)) = (record_raw(&p2, app), record_raw(&c, app));
        assert_eq!(
            bits_c, bits_a,
            "{app:#x}: the record's bit count differs: the crate's {bits_c} vs P2's {bits_a}"
        );
        assert_eq!(
            raw_c, raw_a,
            "{app:#x}: the crate's record's complete raw data differs from P2's ({} B vs {} B; first differing bit {})",
            raw_c.len(),
            raw_a.len(),
            first_diff_bit(&raw_c, &raw_a)
        );
    }

    // No object outside the two records differs.
    assert_stage_others(
        &c,
        &p2,
        &p1,
        &[(0x5E58, 0x5E58), (0x5E59, 0x5E59)],
        &[],
        "the almingeo geometry-point restyle in the application's saved key order",
    );
}

/// The station/minor-station group's class run out of the record
/// residual: 3 flag bits, BD start, BD end, BD increment. Nothing may
/// remain after it.
fn parse_station_run(residual: &[u8], residual_bits: usize, app: u64) -> (u32, f64, f64, f64) {
    let mut p = RunBits::new(residual, residual_bits);
    let flags = p
        .bits(3)
        .unwrap_or_else(|| panic!("{app:#x}: run flags past the residual"));
    let start = p
        .bit_double()
        .unwrap_or_else(|| panic!("{app:#x}: run start past the residual"));
    let end = p
        .bit_double()
        .unwrap_or_else(|| panic!("{app:#x}: run end past the residual"));
    let increment = p
        .bit_double()
        .unwrap_or_else(|| panic!("{app:#x}: run increment past the residual"));
    assert_eq!(
        residual_bits, p.pos,
        "{app:#x}: the residual holds bits after the run"
    );
    (flags, start, end, increment)
}

/// The minor-station group's update as the record's own decoded fields,
/// with the given style slot (the mapped form — the labels carried).
fn minorstation_update(
    record: &LabelGroupRecord,
    app: u64,
    style: Option<Handle>,
) -> AlignmentLabelGroupUpdate {
    let (flags, rs, re, increment) = parse_station_run(&record.residual, record.residual_bits, app);
    AlignmentLabelGroupUpdate {
        kind: AlignmentLabelGroupKind::MinorStation,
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
        increment: Some(increment),
        point_kinds: Vec::new(),
        style,
        raw_run: None,
    }
}

/// The minor-station group's update in the raw-run form: the labels
/// stay the record's own (the group holds none) and the class run is
/// carried verbatim — the style slot alone changes.
fn minorstation_raw_update(
    record: &LabelGroupRecord,
    style: Option<Handle>,
) -> AlignmentLabelGroupUpdate {
    AlignmentLabelGroupUpdate {
        kind: AlignmentLabelGroupKind::MinorStation,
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
        style,
        raw_run: Some((record.residual.clone(), record.residual_bits)),
    }
}

/// Row 2, the minor stations. From P1 the crate restyles `5E56` (12
/// labels, the mapped form) and `5E57` (no labels — the raw-run form,
/// the record's own class run carried verbatim) to the style the
/// application's P2 carries (`5E80`). The application creates `5E80`
/// inside its own restyle edit (the base file's answer (a): the pair
/// does not isolate the style's creation), so the crate's file carries
/// the style object copied from P2 under its own handle, and the proof
/// isolates the group records' bytes: the crate's two records' COMPLETE
/// raw data equal the application's P2 records' (`assert_eq!` on the
/// raw bytes; the message names both lengths and the first differing
/// bit), the reference lists equal position by position, and no object
/// outside the two records differs. The bags are all-double — the
/// application's saved key order leaves them unchanged (the
/// observation's rule, the step-2 `labels_in` order's no-op).
#[test]
fn the_crate_restyles_the_minor_station_groups_in_the_key_order_the_application_saves() {
    let Some(dir) = cap_dir() else { return };
    check_manifest(&dir);
    let p1 = open_stage(&dir, "P1_almingeo_1.dwg");
    let p2 = open_stage(&dir, "P2_almingeo_2.dwg");

    // The restyle of both minor-station groups, from P1; the target
    // style object is the application's own (created inside its edit).
    let mut doc = open_stage(&dir, "P1_almingeo_1.dwg");
    let style_obj = p2
        .objects
        .get(&Handle::new(0x5E80))
        .cloned()
        .unwrap_or_else(|| panic!("0x5E80: the application's P2 holds no style object"));
    doc.objects.insert(Handle::new(0x5E80), style_obj);
    for app in [0x5E56_u64, 0x5E57] {
        let record = record_at(&p1, app).unwrap_or_else(|| panic!("{app:#x}: no record"));
        let update = if record.labels.is_empty() {
            minorstation_raw_update(&record, Some(Handle::new(0x5E80)))
        } else {
            minorstation_update(&record, app, Some(Handle::new(0x5E80)))
        };
        set_alignment_label_group(&mut doc, Handle::new(app), &update)
            .unwrap_or_else(|e| panic!("{app:#x}: the restyle refused: {e}"));
    }
    let c = save_and_reopen(&doc, "algupd14_u_minorstation.dwg");

    // The operated records: the reference lists (the style slot is
    // reference 3, a hard pointer) and the records' COMPLETE raw data
    // equal to P2's.
    for app in [0x5E56_u64, 0x5E57] {
        let (ea, ec) = (
            arch(&p2, app).unwrap_or_else(|| panic!("{app:#x}: absent from P2")),
            arch(&c, app).unwrap_or_else(|| panic!("{app:#x}: absent from the crate's file")),
        );
        assert_eq!(
            ec.typed_handles(),
            ea.typed_handles(),
            "{app:#x}: the reference lists differ (the style slot is reference 3, a hard pointer)"
        );
        let ((raw_a, bits_a), (raw_c, bits_c)) = (record_raw(&p2, app), record_raw(&c, app));
        assert_eq!(
            bits_c, bits_a,
            "{app:#x}: the record's bit count differs: the crate's {bits_c} vs P2's {bits_a}"
        );
        assert_eq!(
            raw_c, raw_a,
            "{app:#x}: the crate's record's complete raw data differs from P2's ({} B vs {} B; first differing bit {})",
            raw_c.len(),
            raw_a.len(),
            first_diff_bit(&raw_c, &raw_a)
        );
    }

    // No object outside the two records differs.
    assert_stage_others(
        &c,
        &p2,
        &p1,
        &[(0x5E56, 0x5E56), (0x5E57, 0x5E57)],
        &[],
        "the almingeo minor-station restyle in the application's saved key order",
    );
}

/// Row 3, the station equations. The oracle is the application's own
/// INVERSE restyle: the capture records the forward transition
/// `LN_ln3_1` → `LN_ln3_2` (the group `5688`'s style slot
/// `2BEA` → `56AA`), and the forward is NOT replayed — its target style
/// `56AA` is absent in `_1` (the application creates it inside its own
/// edit), while both styles exist in `_2`. So this test replays the
/// inverse: from `LN_ln3_2` the crate restyles `5688` back to the `_1`
/// style `2BEA` through the raw-run form (the group is EMPTY — the
/// labels and the class run stay the record's own verbatim, the style
/// slot alone changes), and the crate's record's COMPLETE raw data must
/// equal the application's `_1` record's (`assert_eq!` on the raw
/// bytes; the message names both lengths and the first differing bit).
/// The reference lists equal position by position, the whole entity's
/// raw stream equals `_1`'s byte for byte (the pair's only difference is
/// the style word, inside the rewritten slots), and no entity outside
/// the record differs ([`assert_stage_others`]).
#[test]
fn the_crate_restyles_the_station_equation_group_the_inverse_way_the_application_records() {
    let Some(dir) = cap_dir() else { return };
    check_manifest(&dir);
    let t = open_stage(&dir, "LN_ln3_2.dwg");
    let a = open_stage(&dir, "LN_ln3_1.dwg");

    // The inverse restyle of the group, from `_2` back to `_1`'s style.
    let mut doc = open_stage(&dir, "LN_ln3_2.dwg");
    let record =
        record_at(&t, 0x5688).unwrap_or_else(|| panic!("0x5688: no record in the `_2` stage"));
    let update = AlignmentLabelGroupUpdate {
        kind: AlignmentLabelGroupKind::StaEqu,
        labels: Vec::new(),
        words: record.settings.words,
        doubles: [0.0; 5],
        range: (0, 0.0, 0.0),
        increment: None,
        point_kinds: Vec::new(),
        style: Some(Handle::new(0x2BEA)),
        raw_run: Some((record.residual.clone(), record.residual_bits)),
    };
    set_alignment_label_group(&mut doc, Handle::new(0x5688), &update)
        .unwrap_or_else(|e| panic!("0x5688: the inverse restyle refused: {e}"));
    let c = save_and_reopen(&doc, "algupd14_u_staequ.dwg");

    // The operated record: the reference lists (the style slot is
    // reference 3, a hard pointer) and the record's COMPLETE raw data
    // equal to the application's `_1` record's.
    let (ea, ec) = (
        arch(&a, 0x5688).unwrap_or_else(|| panic!("0x5688: absent from `_1`")),
        arch(&c, 0x5688).unwrap_or_else(|| panic!("0x5688: absent from the crate's file")),
    );
    assert_eq!(
        ec.typed_handles(),
        ea.typed_handles(),
        "0x5688: the reference lists differ (the style slot is reference 3, a hard pointer)"
    );
    let ((raw_a, bits_a), (raw_c, bits_c)) = (record_raw(&a, 0x5688), record_raw(&c, 0x5688));
    assert_eq!(
        bits_c, bits_a,
        "0x5688: the record's bit count differs: the crate's {bits_c} vs the application's `_1` {bits_a}"
    );
    assert_eq!(
        raw_c, raw_a,
        "0x5688: the crate's record's complete raw data differs from the application's `_1` record's ({} B vs {} B; first differing bit {})",
        raw_c.len(),
        raw_a.len(),
        first_diff_bit(&raw_c, &raw_a)
    );
    // The whole entity's raw stream: the pair's only difference is the
    // style word (the observation record, section 2), and both the
    // record and the style slot are rewritten — the rest of the entity
    // (header, graphic, handles) must carry byte for byte.
    assert_eq!(
        ec.raw_dwg_data.clone().unwrap_or_default(),
        ea.raw_dwg_data.clone().unwrap_or_default(),
        "0x5688: the crate's entity's raw stream differs from `_1`'s beyond the rewritten slots"
    );

    // No entity outside the record differs.
    assert_stage_others(
        &c,
        &a,
        &t,
        &[(0x5688, 0x5688)],
        &[],
        "the ln3 station-equation inverse restyle",
    );
}

/// Row 4, the design speeds. The oracle is the application's own
/// INVERSE restyle, the station equation's form: the capture records the
/// forward transition `LN_ln4_1` → `LN_ln4_2` (the group `5688`'s style
/// slot `2C4B` → `56AA`) and the forward is NOT replayed — its target
/// style `56AA` is absent in `_1`, while both styles exist in `_2`. So
/// from `LN_ln4_2` the crate restyles `5688` back to the `_1` style
/// `2C4B` through the raw-run form (the group is EMPTY — the labels and
/// the class run stay the record's own verbatim, the style slot alone
/// changes), and the crate's record's COMPLETE raw data must equal the
/// application's `_1` record's (`assert_eq!` on the raw bytes; the
/// message names both lengths and the first differing bit). The
/// reference lists equal position by position, the whole entity's raw
/// stream equals `_1`'s byte for byte (the pair's only difference is the
/// style word, inside the rewritten slots), and no entity outside the
/// record differs ([`assert_stage_others`]).
#[test]
fn the_crate_restyles_the_design_speed_group_the_inverse_way_the_application_records() {
    let Some(dir) = cap_dir() else { return };
    check_manifest(&dir);
    let t = open_stage(&dir, "LN_ln4_2.dwg");
    let a = open_stage(&dir, "LN_ln4_1.dwg");

    // The inverse restyle of the group, from `_2` back to `_1`'s style.
    let mut doc = open_stage(&dir, "LN_ln4_2.dwg");
    let record =
        record_at(&t, 0x5688).unwrap_or_else(|| panic!("0x5688: no record in the `_2` stage"));
    let update = AlignmentLabelGroupUpdate {
        kind: AlignmentLabelGroupKind::DesignSpeed,
        labels: Vec::new(),
        words: record.settings.words,
        doubles: [0.0; 5],
        range: (0, 0.0, 0.0),
        increment: None,
        point_kinds: Vec::new(),
        style: Some(Handle::new(0x2C4B)),
        raw_run: Some((record.residual.clone(), record.residual_bits)),
    };
    set_alignment_label_group(&mut doc, Handle::new(0x5688), &update)
        .unwrap_or_else(|e| panic!("0x5688: the inverse restyle refused: {e}"));
    let c = save_and_reopen(&doc, "algupd14_u_designspeed.dwg");

    // The operated record: the reference lists (the style slot is
    // reference 3, a hard pointer) and the record's COMPLETE raw data
    // equal to the application's `_1` record's.
    let (ea, ec) = (
        arch(&a, 0x5688).unwrap_or_else(|| panic!("0x5688: absent from `_1`")),
        arch(&c, 0x5688).unwrap_or_else(|| panic!("0x5688: absent from the crate's file")),
    );
    assert_eq!(
        ec.typed_handles(),
        ea.typed_handles(),
        "0x5688: the reference lists differ (the style slot is reference 3, a hard pointer)"
    );
    let ((raw_a, bits_a), (raw_c, bits_c)) = (record_raw(&a, 0x5688), record_raw(&c, 0x5688));
    assert_eq!(
        bits_c, bits_a,
        "0x5688: the record's bit count differs: the crate's {bits_c} vs the application's `_1` {bits_a}"
    );
    assert_eq!(
        raw_c, raw_a,
        "0x5688: the crate's record's complete raw data differs from the application's `_1` record's ({} B vs {} B; first differing bit {})",
        raw_c.len(),
        raw_a.len(),
        first_diff_bit(&raw_c, &raw_a)
    );
    // The whole entity's raw stream: the pair's only difference is the
    // style word (the observation record, section 2), and both the
    // record and the style slot are rewritten — the rest of the entity
    // (header, graphic, handles) must carry byte for byte.
    assert_eq!(
        ec.raw_dwg_data.clone().unwrap_or_default(),
        ea.raw_dwg_data.clone().unwrap_or_default(),
        "0x5688: the crate's entity's raw stream differs from `_1`'s beyond the rewritten slots"
    );

    // No entity outside the record differs.
    assert_stage_others(
        &c,
        &a,
        &t,
        &[(0x5688, 0x5688)],
        &[],
        "the ln4 design-speed inverse restyle",
    );
}

// ---- rows 3 and 4, the FORWARD restyle with a change (part A2) ----

/// Row 3, the station equations — the FORWARD restyle with a change
/// proven the application's way. The inverse test above replays the
/// `ln3` series' own restyle backwards, because its target style was
/// created inside the application's edit; lane `appcr14` part A2's
/// stages split that form so the second style PRE-EXISTS the edit's
/// save: from the guarded `LN_ln3_1` the application added the
/// station-equation label style "R14B staequ B" (the collection's
/// `Add` form) and restyled the group `5688` from its own `2BEA` to
/// it, saving once to `R14B_f_staequ_after.dwg` (the group is EMPTY —
/// subs 0 on both sides, the four class-run groups byte-identical).
/// The crate replays the restyle from a fresh copy of `_1`. The added
/// style is not replayed through the style create: the application's
/// `Add` landed on `56AB`, a handle above the replay's reach (the
/// crate's allocator, from the same before bytes, lands at `568B` —
/// the application's counter sits over this drawing lineage, the
/// minor-station leg of this file names the same), so the crate's
/// file carries the application's own style object copied from the
/// after-stage under its handle — the minor-station leg's form — and
/// `set_alignment_label_group`'s raw-run form does the restyle (the
/// labels and the class run stay the record's own verbatim, the
/// style slot alone changes). The crate's record's COMPLETE raw data
/// must equal the application's after-stage record's (`assert_eq!`
/// on the raw bytes; the message names both lengths and the first
/// differing bit), the reference lists equal position by position,
/// the whole entity's raw stream equal, and no entity outside the
/// record differs ([`assert_stage_others`]).
#[test]
fn the_crate_restyles_the_station_equation_group_the_forward_way_the_application_saves() {
    let Some(dir) = cap_dir() else { return };
    check_manifest(&dir);
    let t = open_stage(&dir, "LN_ln3_1.dwg");
    let a = open_stage(&dir, "R14B_f_staequ_after.dwg");

    // The application's after-stage: the group's hard style slot (3)
    // left the group's own `2BEA` for the added style.
    let app_refs = arch(&a, 0x5688)
        .unwrap_or_else(|| panic!("0x5688: absent from the application's after-stage"))
        .typed_handles();
    assert_eq!(
        app_refs[3].1, 5,
        "0x5688: slot 3 is not the hard style reference"
    );
    let app_style = app_refs[3].0;
    assert_ne!(
        app_style, 0x2BEA,
        "0x5688: the after-stage holds no style change — not the recorded restyle"
    );
    assert_eq!(
        arch(&t, 0x5688)
            .unwrap_or_else(|| panic!("0x5688: absent from `_1`"))
            .typed_handles()[3],
        (0x2BEA, 5),
        "0x5688: `_1`'s style slot is not the group's own 2BEA"
    );

    // The replay: the application's own added style object, copied
    // from the after-stage under its handle (see the header), then
    // the raw-run restyle of the group to it.
    let mut doc = open_stage(&dir, "LN_ln3_1.dwg");
    let style_obj = a
        .objects
        .get(&Handle::new(app_style))
        .cloned()
        .unwrap_or_else(|| panic!("{app_style:#x}: the after-stage holds no style object"));
    doc.objects.insert(Handle::new(app_style), style_obj);
    let record = record_at(&doc, 0x5688).unwrap_or_else(|| panic!("0x5688: no record in `_1`"));
    let update = AlignmentLabelGroupUpdate {
        kind: AlignmentLabelGroupKind::StaEqu,
        labels: Vec::new(),
        words: record.settings.words,
        doubles: [0.0; 5],
        range: (0, 0.0, 0.0),
        increment: None,
        point_kinds: Vec::new(),
        style: Some(Handle::new(app_style)),
        raw_run: Some((record.residual.clone(), record.residual_bits)),
    };
    set_alignment_label_group(&mut doc, Handle::new(0x5688), &update)
        .unwrap_or_else(|e| panic!("0x5688: the forward restyle refused: {e}"));
    let c = save_and_reopen(&doc, "algupd14_f_staequ.dwg");

    // The operated record: the reference lists (the style slot is
    // reference 3, a hard pointer, naming the added style) and the
    // record's COMPLETE raw data equal to the application's
    // after-stage record's.
    let (ea, ec) = (
        arch(&a, 0x5688).unwrap_or_else(|| panic!("0x5688: absent from the after-stage")),
        arch(&c, 0x5688).unwrap_or_else(|| panic!("0x5688: absent from the crate's file")),
    );
    assert_eq!(
        ec.typed_handles(),
        ea.typed_handles(),
        "0x5688: the reference lists differ (the style slot is reference 3, a hard pointer)"
    );
    let ((raw_a, bits_a), (raw_c, bits_c)) = (record_raw(&a, 0x5688), record_raw(&c, 0x5688));
    assert_eq!(
        bits_c, bits_a,
        "0x5688: the record's bit count differs: the crate's {bits_c} vs the application's {bits_a}"
    );
    assert_eq!(
        raw_c, raw_a,
        "0x5688: the crate's record's complete raw data differs from the application's after-stage record's ({} B vs {} B; first differing bit {})",
        raw_c.len(),
        raw_a.len(),
        first_diff_bit(&raw_c, &raw_a)
    );
    assert_eq!(
        ec.raw_dwg_data.clone().unwrap_or_default(),
        ea.raw_dwg_data.clone().unwrap_or_default(),
        "0x5688: the crate's entity's raw stream differs from the after-stage's beyond the rewritten slots"
    );

    // No entity outside the record differs.
    assert_stage_others(
        &c,
        &a,
        &t,
        &[(0x5688, 0x5688)],
        &[],
        "the ln3 station-equation forward restyle",
    );
}

/// Row 4, the design speeds — the FORWARD restyle with a change, the
/// station equation's part A2 form: from the guarded `LN_ln4_1` the
/// application added the design-speed label style "R14B dspeed B" (the
/// collection's `Add` form, landing on `56AB` — the same
/// above-the-reach handle as the station equation's add) and restyled
/// the group `5688` from its own `2C4B` to it, saving once to
/// `R14B_f_designspeed_after.dwg` (only `5688`'s style slot moves).
/// The crate replays the restyle from a fresh copy of `_1` — the
/// application's own style object copied from the after-stage under
/// its handle, the restyle through `set_alignment_label_group`'s
/// raw-run form — under the same rules as the station equation's
/// forward test.
#[test]
fn the_crate_restyles_the_design_speed_group_the_forward_way_the_application_saves() {
    let Some(dir) = cap_dir() else { return };
    check_manifest(&dir);
    let t = open_stage(&dir, "LN_ln4_1.dwg");
    let a = open_stage(&dir, "R14B_f_designspeed_after.dwg");

    let app_refs = arch(&a, 0x5688)
        .unwrap_or_else(|| panic!("0x5688: absent from the application's after-stage"))
        .typed_handles();
    assert_eq!(
        app_refs[3].1, 5,
        "0x5688: slot 3 is not the hard style reference"
    );
    let app_style = app_refs[3].0;
    assert_ne!(
        app_style, 0x2C4B,
        "0x5688: the after-stage holds no style change — not the recorded restyle"
    );
    assert_eq!(
        arch(&t, 0x5688)
            .unwrap_or_else(|| panic!("0x5688: absent from `_1`"))
            .typed_handles()[3],
        (0x2C4B, 5),
        "0x5688: `_1`'s style slot is not the group's own 2C4B"
    );

    let mut doc = open_stage(&dir, "LN_ln4_1.dwg");
    let style_obj = a
        .objects
        .get(&Handle::new(app_style))
        .cloned()
        .unwrap_or_else(|| panic!("{app_style:#x}: the after-stage holds no style object"));
    doc.objects.insert(Handle::new(app_style), style_obj);
    let record = record_at(&doc, 0x5688).unwrap_or_else(|| panic!("0x5688: no record in `_1`"));
    let update = AlignmentLabelGroupUpdate {
        kind: AlignmentLabelGroupKind::DesignSpeed,
        labels: Vec::new(),
        words: record.settings.words,
        doubles: [0.0; 5],
        range: (0, 0.0, 0.0),
        increment: None,
        point_kinds: Vec::new(),
        style: Some(Handle::new(app_style)),
        raw_run: Some((record.residual.clone(), record.residual_bits)),
    };
    set_alignment_label_group(&mut doc, Handle::new(0x5688), &update)
        .unwrap_or_else(|e| panic!("0x5688: the forward restyle refused: {e}"));
    let c = save_and_reopen(&doc, "algupd14_f_designspeed.dwg");

    let (ea, ec) = (
        arch(&a, 0x5688).unwrap_or_else(|| panic!("0x5688: absent from the after-stage")),
        arch(&c, 0x5688).unwrap_or_else(|| panic!("0x5688: absent from the crate's file")),
    );
    assert_eq!(
        ec.typed_handles(),
        ea.typed_handles(),
        "0x5688: the reference lists differ (the style slot is reference 3, a hard pointer)"
    );
    let ((raw_a, bits_a), (raw_c, bits_c)) = (record_raw(&a, 0x5688), record_raw(&c, 0x5688));
    assert_eq!(
        bits_c, bits_a,
        "0x5688: the record's bit count differs: the crate's {bits_c} vs the application's {bits_a}"
    );
    assert_eq!(
        raw_c, raw_a,
        "0x5688: the crate's record's complete raw data differs from the application's after-stage record's ({} B vs {} B; first differing bit {})",
        raw_c.len(),
        raw_a.len(),
        first_diff_bit(&raw_c, &raw_a)
    );
    assert_eq!(
        ec.raw_dwg_data.clone().unwrap_or_default(),
        ea.raw_dwg_data.clone().unwrap_or_default(),
        "0x5688: the crate's entity's raw stream differs from the after-stage's beyond the rewritten slots"
    );

    assert_stage_others(
        &c,
        &a,
        &t,
        &[(0x5688, 0x5688)],
        &[],
        "the ln4 design-speed forward restyle",
    );
}
