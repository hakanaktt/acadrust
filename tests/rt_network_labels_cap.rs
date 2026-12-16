//! The application's own created network label records — the five
//! classes' entities the reference application wrote into the
//! `appcheck3` pipelabels stages (`NETLABEL_CAP_DIR`) — decode through
//! the public reader by their typed fields and re-encode bit for bit.
//!
//! Oracle: the stage folder's capture (the netlabelcrud lane's brief;
//! Civil 3D 2027). `P0_pipelabels_0.dwg` carries the corpus's
//! pre-existing records (11 pipe, 12 structure, 2 pipe profile, 1
//! spanning pipe); `P1_pipelabels_1.dwg` adds one application-created
//! label of each of the five classes — pipe `1B74`, structure `1B75`,
//! pipe profile `1B76`, structure profile `1B77`, spanning pipe
//! `1B78`; `P2_pipelabels_2.dwg` restyles them (the style slots
//! swapped, the records unchanged); `P3_pipelabels_3.dwg` erases the
//! pipe label. The stages' file bytes are verified against the
//! folder's `MANIFEST.md5` before anything reads them. Runs when
//! `NETLABEL_CAP_DIR` is set.

use acadrust::classes::civil::{NetworkLabelKind, NetworkPartLabel};
use acadrust::entities::{EntityType, ExtendedEntityData};
use acadrust::io::dwg::DwgReader;
use acadrust::types::Handle;

/// MD5 of a file's bytes (RFC 1321); the manifest gate's digest.
fn md5(bytes: &[u8]) -> [u8; 16] {
    const S: [u32; 64] = [
        7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22, 5, 9, 14, 20, 5, 9, 14, 20, 5, 9, 14, 20, 5, 9,
        14, 20, 4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23, 6, 10, 15, 21, 6, 10, 15, 21, 6, 10, 15,
        21, 6, 10, 15, 21,
    ];
    const K: [u32; 64] = [
        0xd76aa478, 0xe8c7b756, 0x242070db, 0xc1bdceee, 0xf57c0faf, 0x4787c62a, 0xa8304613, 0xfd469501, 0x698098d8,
        0x8b44f7af, 0xffff5bb1, 0x895cd7be, 0x6b901122, 0xfd987193, 0xa679438e, 0x49b40821, 0xf61e2562, 0xc040b340,
        0x265e5a51, 0xe9b6c7aa, 0xd62f105d, 0x02441453, 0xd8a1e681, 0xe7d3fbc8, 0x21e1cde6, 0xc33707d6, 0xf4d50d87,
        0x455a14ed, 0xa9e3e905, 0xfcefa3f8, 0x676f02d9, 0x8d2a4c8a, 0xfffa3942, 0x8771f681, 0x6d9d6122, 0xfde5380c,
        0xa4beea44, 0x4bdecfa9, 0xf6bb4b60, 0xbebfbc70, 0x289b7ec6, 0xeaa127fa, 0xd4ef3085, 0x04881d05, 0xd9d4d039,
        0xe6db99e5, 0x1fa27cf8, 0xc4ac5665, 0xf4292244, 0x432aff97, 0xab9423a7, 0xfc93a039, 0x655b59c3, 0x8f0ccc92,
        0xffeff47d, 0x85845dd1, 0x6fa87e4f, 0xfe2ce6e0, 0xa3014314, 0x4e0811a1, 0xf7537e82, 0xbd3af235, 0x2ad7d2bb,
        0xeb86d391,
    ];
    let bit_len = (bytes.len() as u64).wrapping_mul(8);
    let mut msg = bytes.to_vec();
    msg.push(0x80);
    while msg.len() % 64 != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bit_len.to_le_bytes());
    let (mut a0, mut b0, mut c0, mut d0) = (0x6745_2301u32, 0xefcd_ab89u32, 0x98ba_dcfeu32, 0x1032_5476u32);
    for chunk in msg.as_chunks::<64>().0 {
        let mut m = [0u32; 16];
        for (i, word) in m.iter_mut().enumerate() {
            *word = u32::from_le_bytes(chunk[i * 4..i * 4 + 4].try_into().expect("a word of the block"));
        }
        let (mut a, mut b, mut c, mut d) = (a0, b0, c0, d0);
        for i in 0..64 {
            let (f, g) = match i / 16 {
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

/// The stage folder; `None` without `NETLABEL_CAP_DIR` (the gate's
/// early ok).
fn cap_dir() -> Option<std::path::PathBuf> {
    std::env::var_os("NETLABEL_CAP_DIR").map(std::path::PathBuf::from)
}

/// Verifies the pipelabels stages' md5s against the folder's
/// `MANIFEST.md5` — before anything reads them. A missing manifest or
/// entry, or a differing digest, is the failure (the folder's capture
/// is the oracle; a test that reads other bytes proves nothing).
fn check_manifest(dir: &std::path::Path) {
    let manifest_path = dir.join("MANIFEST.md5");
    let manifest = std::fs::read_to_string(&manifest_path)
        .unwrap_or_else(|e| panic!("{}: no MANIFEST.md5 to verify the stages against: {e}", manifest_path.display()));
    for name in ["P0_pipelabels_0.dwg", "P1_pipelabels_1.dwg", "P2_pipelabels_2.dwg", "P3_pipelabels_3.dwg"] {
        let mut recorded = None;
        for line in manifest.lines() {
            let mut parts = line.split_whitespace();
            if let (Some(digest), Some(file)) = (parts.next(), parts.next()) {
                if file == name {
                    recorded = Some(digest.to_string());
                    break;
                }
            }
        }
        let recorded = recorded.unwrap_or_else(|| panic!("MANIFEST.md5 has no entry for {name}"));
        let bytes = std::fs::read(dir.join(name)).unwrap_or_else(|e| panic!("{name}: read: {e}"));
        assert_eq!(md5_hex(&bytes), recorded, "{name}'s bytes differ from the manifest");
    }
}

/// The erase legs' own manifest check: the parent `P2_pipelabels_2.dwg`
/// and the leg's application stage against `MANIFEST.md5` — before
/// anything reads them (`check_manifest` names the P0–P3 run's four
/// files; this one serves the per-class erase legs).
fn check_erase_manifest(dir: &std::path::Path, stage: &str) {
    let manifest_path = dir.join("MANIFEST.md5");
    let manifest = std::fs::read_to_string(&manifest_path)
        .unwrap_or_else(|e| panic!("{}: no MANIFEST.md5 to verify the stages against: {e}", manifest_path.display()));
    for name in ["P2_pipelabels_2.dwg", stage] {
        let mut recorded = None;
        for line in manifest.lines() {
            let mut parts = line.split_whitespace();
            if let (Some(digest), Some(file)) = (parts.next(), parts.next()) {
                if file == name {
                    recorded = Some(digest.to_string());
                    break;
                }
            }
        }
        let recorded = recorded.unwrap_or_else(|| panic!("MANIFEST.md5 has no entry for {name}"));
        let bytes = std::fs::read(dir.join(name)).unwrap_or_else(|e| panic!("{name}: read: {e}"));
        assert_eq!(md5_hex(&bytes), recorded, "{name}'s bytes differ from the manifest");
    }
}

fn open(dir: &std::path::Path, name: &str) -> acadrust::CadDocument {
    DwgReader::from_file(dir.join(name))
        .unwrap_or_else(|e| panic!("{name}: open: {e}"))
        .read()
        .unwrap_or_else(|e| panic!("{name}: parse: {e}"))
}

/// Per-class record counts of one drawing, in the five classes' order
/// (pipe, structure, pipe profile, structure profile, spanning pipe).
fn counts(doc: &acadrust::CadDocument) -> [usize; 5] {
    let mut counts = [0usize; 5];
    for e in doc.entities() {
        if let EntityType::Extended(x) = e {
            if let ExtendedEntityData::Arch(a) = &x.data {
                match a.dxf_name.as_str() {
                    "AECC_PIPE_LABEL" => counts[0] += 1,
                    "AECC_STRUCTURE_LABEL" => counts[1] += 1,
                    "AECC_PIPE_PROFILE_LABEL" => counts[2] += 1,
                    "AECC_STRUCTURE_PROFILE_LABEL" => counts[3] += 1,
                    "AECC_SPANNING_PIPE_LABEL" => counts[4] += 1,
                    _ => {}
                }
            }
        }
    }
    counts
}

/// Every record of the five classes in the drawing, decoded by the
/// public reader.
fn labels(doc: &acadrust::CadDocument) -> Vec<NetworkPartLabel> {
    doc.entities()
        .filter_map(|e| match e {
            EntityType::Extended(x) => match &x.data {
                ExtendedEntityData::Arch(a) => a.network_part_label(),
                _ => None,
            },
            _ => None,
        })
        .collect()
}

/// The target class names of the entity's references (`None` where the
/// reference does not resolve to an entity — the style slots name a
/// dictionary object).
fn ref_targets(doc: &acadrust::CadDocument, handles: &[(u64, u8)]) -> Vec<Option<String>> {
    handles
        .iter()
        .map(|(h, _)| {
            doc.get_entity(Handle::new(*h)).map(|t| match t {
                EntityType::Extended(x) => match &x.data {
                    ExtendedEntityData::Arch(a) => a.dxf_name.clone(),
                    _ => String::new(),
                },
                _ => String::new(),
            })
        })
        .collect()
}

/// The typed label of one recorded entity, by handle.
fn label_of(doc: &acadrust::CadDocument, handle: u64) -> (NetworkPartLabel, Vec<(u64, u8)>) {
    for e in doc.entities() {
        let EntityType::Extended(x) = e else { continue };
        if x.common.handle.value() != handle {
            continue;
        }
        let ExtendedEntityData::Arch(a) = &x.data else {
            panic!("{handle:X} is not a civil record");
        };
        let label = a
            .network_part_label()
            .unwrap_or_else(|| panic!("{handle:X} {} decodes by its fields", a.dxf_name));
        return (label, a.typed_handles());
    }
    panic!("{handle:X} is not in the drawing");
}

/// The five created records' DXF names, by handle; `None` for any
/// other.
fn created_dxf(handle: u64) -> Option<&'static str> {
    match handle {
        0x1B74 => Some("AECC_PIPE_LABEL"),
        0x1B75 => Some("AECC_STRUCTURE_LABEL"),
        0x1B76 => Some("AECC_PIPE_PROFILE_LABEL"),
        0x1B77 => Some("AECC_STRUCTURE_PROFILE_LABEL"),
        0x1B78 => Some("AECC_SPANNING_PIPE_LABEL"),
        _ => None,
    }
}

/// The application's created records' typed fields, by handle (the
/// stages' `1B74`–`1B78`; `P3` erased the pipe label). The fields are
/// the capture's: the pipe-shaped records carry the part-item id key
/// and list it in the node's ids list, the structure-shaped records
/// carry the structure-relative anchor instead, the profile records
/// the view flag and their drag, the structure profile record under
/// the structure-shaped header and the flag head with its low bit set.
fn assert_created(doc: &acadrust::CadDocument, stage: &str, handle: u64) {
    let dxf = created_dxf(handle).expect("a created record's handle");
    let (label, refs) = label_of(doc, handle);
    let targets = ref_targets(doc, &refs);
    let kind = match handle {
        0x1B74 => NetworkLabelKind::Pipe,
        0x1B75 => NetworkLabelKind::Structure,
        0x1B76 => NetworkLabelKind::PipeProfile,
        0x1B77 => NetworkLabelKind::StructureProfile,
        _ => NetworkLabelKind::SpanningPipe,
    };
    assert_eq!(label.kind, kind, "{stage} {dxf} kind");
    let pipe_shaped = matches!(handle, 0x1B74 | 0x1B76 | 0x1B78);
    assert_eq!(label.item_id, pipe_shaped.then_some(0x0800_B174), "{stage} {dxf} item id");
    assert_eq!(label.item_id_listed, pipe_shaped, "{stage} {dxf} ids list");
    assert_eq!(label.anchor_ratio, if pipe_shaped { 0.5 } else { 0.0 }, "{stage} {dxf} anchor ratio");
    assert_eq!(
        label.structure_anchor,
        (!pipe_shaped).then_some([0.0, 0.0, 0.0]),
        "{stage} {dxf} structure anchor"
    );
    assert_eq!(
        label.view_flag,
        matches!(handle, 0x1B76 | 0x1B77).then_some(0),
        "{stage} {dxf} view flag"
    );
    let dragged = matches!(handle, 0x1B76 | 0x1B77);
    assert_eq!(label.overrides.len(), usize::from(dragged), "{stage} {dxf} drag");
    let structure_shaped = matches!(handle, 0x1B75 | 0x1B77);
    assert_eq!(label.style_key, if structure_shaped { 0x0F00_B43C } else { 0x0F00_B43B }, "{stage} {dxf} set key");
    assert_eq!(label.words, if structure_shaped { (77, 1) } else { (71, 1) }, "{stage} {dxf} words");
    assert_eq!(label.doubles, [0.0, 0.0, 1.0 / 12.0, 1.0 / 6.0], "{stage} {dxf} doubles");
    assert_eq!(label.stagger, 0, "{stage} {dxf} stagger");
    // The references: the part named soft then hard, the style hard
    // between them; a profile label names its profile view soft and
    // closes on it soft; a spanning label names its anchor pipe again
    // soft and its members soft after.
    let part = match handle {
        0x1B74 | 0x1B78 => "AECC_PIPE",
        0x1B75 => "AECC_STRUCTURE",
        _ => "AECC_GRAPH_PROFILE_NETWORK_PART",
    };
    assert_eq!(targets[2].as_deref(), Some(part), "{stage} {dxf} part soft");
    match handle {
        0x1B74 | 0x1B78 => {
            assert_eq!(targets[4].as_deref(), Some("AECC_PIPE"), "{stage} {dxf} part hard");
            assert_eq!(refs[2].0, refs[4].0, "{stage} {dxf} names its part twice");
        }
        0x1B75 => {
            assert_eq!(targets[4].as_deref(), Some("AECC_STRUCTURE"), "{stage} {dxf} part hard");
            assert_eq!(refs[2].0, refs[4].0, "{stage} {dxf} names its part twice");
        }
        _ => {
            assert_eq!(targets[4].as_deref(), Some("AECC_PROFILE_VIEW"), "{stage} {dxf} view soft");
            assert_eq!(targets[5].as_deref(), Some(part), "{stage} {dxf} part hard");
            assert_eq!(targets[8].as_deref(), Some("AECC_PROFILE_VIEW"), "{stage} {dxf} view closing soft");
            assert_eq!(refs[2].0, refs[5].0, "{stage} {dxf} names its part twice");
            assert_eq!(refs[4].0, refs[8].0, "{stage} {dxf} names its view twice");
        }
    }
    if handle == 0x1B78 {
        assert_eq!(refs[5].0, refs[2].0, "{stage} 1B78 names its anchor again");
        assert_eq!(targets[6].as_deref(), Some("AECC_PIPE"), "{stage} 1B78's first member");
        assert_eq!(targets[7].as_deref(), Some("AECC_STRUCTURE"), "{stage} 1B78's second member");
    }
}

/// Every record of the five classes decodes and re-encodes bit for bit
/// at its recorded position (the class-body compare through the shared
/// grammar; the run is carried verbatim).
fn assert_reencodes(doc: &acadrust::CadDocument, stage: &str) {
    for e in doc.entities() {
        let EntityType::Extended(x) = e else { continue };
        let ExtendedEntityData::Arch(a) = &x.data else { continue };
        if NetworkLabelKind::of_dxf_name(a.dxf_name.as_str()).is_none() {
            continue;
        }
        let name = a.dxf_name.as_str();
        let Some((record, start, end)) = a.label_group_record_at() else {
            panic!("{stage} {name} reads as a label record");
        };
        let out = record.encoded();
        let raw = a.raw_dwg_data.as_deref().expect("raw body");
        let nbits = end - start;
        assert!(out.len() * 8 >= nbits, "{stage} {name}: re-encode too short");
        let mut mismatches = 0usize;
        for i in 0..nbits {
            let got = (out[i / 8] >> (7 - (i % 8))) & 1;
            let at = start + i;
            let want = (raw[at / 8] >> (7 - (at % 8))) & 1;
            mismatches += usize::from(got != want);
        }
        assert_eq!(mismatches, 0, "{stage} {name}: {mismatches} bit diffs");
    }
}

#[test]
fn the_stages_verify_the_manifest_and_every_record_reads() {
    let Some(dir) = cap_dir() else {
        println!("NETLABEL_CAP_DIR not set — nothing to verify");
        return;
    };
    check_manifest(&dir);
    // The census per stage (the codec's own counts; the helper's
    // order is pipe, structure, pipe profile, structure profile,
    // spanning pipe), and every record of the five classes decoded,
    // in all four stages.
    for (name, census) in [
        ("P0_pipelabels_0.dwg", [11usize, 12, 2, 0, 1]),
        ("P1_pipelabels_1.dwg", [12, 13, 3, 1, 2]),
        ("P2_pipelabels_2.dwg", [12, 13, 3, 1, 2]),
        ("P3_pipelabels_3.dwg", [11, 13, 3, 1, 2]),
    ] {
        let doc = open(&dir, name);
        assert_eq!(counts(&doc), census, "{name} per-class record counts");
        let decoded = labels(&doc).len();
        assert_eq!(decoded, census.iter().sum::<usize>(), "{name}: every record decodes");
        assert_reencodes(&doc, name);
    }
}

#[test]
fn the_created_records_read_by_their_fields() {
    let Some(dir) = cap_dir() else { return };
    check_manifest(&dir);
    let p1 = open(&dir, "P1_pipelabels_1.dwg");
    for handle in [0x1B74u64, 0x1B75, 0x1B76, 0x1B77, 0x1B78] {
        assert_created(&p1, "P1", handle);
    }
    // P2: the same records, the style slots swapped (the pipe-shaped
    // labels to 0x1068, the structure-shaped to 0x92F), the records'
    // bytes unchanged.
    let p2 = open(&dir, "P2_pipelabels_2.dwg");
    for handle in [0x1B74u64, 0x1B75, 0x1B76, 0x1B77, 0x1B78] {
        assert_created(&p2, "P2", handle);
        let (_, refs) = label_of(&p2, handle);
        let style = if matches!(handle, 0x1B75 | 0x1B77) { 0x92F } else { 0x1068 };
        assert_eq!(refs[3], (style, 5u8), "P2 {handle:X} style slot swapped");
    }
    // P3: the pipe label erased, the other four unchanged.
    let p3 = open(&dir, "P3_pipelabels_3.dwg");
    for e in p3.entities() {
        let EntityType::Extended(x) = e else { continue };
        assert_ne!(x.common.handle.value(), 0x1B74, "P3 erased the pipe label");
    }
    for handle in [0x1B75u64, 0x1B76, 0x1B77, 0x1B78] {
        assert_created(&p3, "P3", handle);
    }
}

#[test]
fn the_pre_existing_records_read_through_the_extended_reader() {
    let Some(dir) = cap_dir() else { return };
    check_manifest(&dir);
    // P0's corpus records: the pipe profile labels carry their drag,
    // the spanning label its members, everything reads by fields (the
    // per-class assertions are the carrier test's,
    // `tests/rt_network_labels.rs`).
    let p0 = open(&dir, "P0_pipelabels_0.dwg");
    assert_eq!(counts(&p0), [11, 12, 2, 0, 1], "P0 census");
    assert_eq!(labels(&p0).len(), 26, "P0: every record decodes");
}

// ════════════════════════════════════════════════════════════════════════════
//  Part 2: the crate's own writes — create, restyle, erase — and the
//  crate-made files read against the application's after-stages.
// ════════════════════════════════════════════════════════════════════════════

use acadrust::classes::civil::{
    add_pipe_label, add_pipe_profile_label, add_spanning_pipe_label, add_structure_label,
    add_structure_profile_label, remove_network_label, set_network_label_style,
};
use acadrust::io::dwg::DwgWriter;
use std::path::{Path, PathBuf};

/// The directory the crate-made files and the compare logs go to:
/// `NETLABEL_WORK_DIR` for the durable run, a fresh scratch directory
/// beside the system temp otherwise (the pid keeps runs apart).
fn work_dir() -> PathBuf {
    match std::env::var_os("NETLABEL_WORK_DIR") {
        Some(d) => {
            let d = PathBuf::from(d);
            std::fs::create_dir_all(&d).expect("NETLABEL_WORK_DIR: create");
            d
        }
        None => {
            let d = std::env::temp_dir().join(format!("netlabelcrud_work_{}", std::process::id()));
            std::fs::create_dir_all(&d).expect("scratch work dir: create");
            d
        }
    }
}

/// The path for a new artifact; an existing file is never overwritten
/// (the lane's rule — a repeat run moves the old one aside with a `_2`
/// name first).
fn fresh(work: &Path, name: &str) -> PathBuf {
    let at = work.join(name);
    assert!(
        !at.exists(),
        "{} exists — the lane never overwrites; move it aside (a `_2` name) first",
        at.display()
    );
    at
}

/// A stage copied into the work dir — the crate mutates its copy; the
/// capture itself is never touched.
fn copy_stage(dir: &Path, work: &Path, name: &str, as_name: &str) -> PathBuf {
    let to = fresh(work, as_name);
    std::fs::copy(dir.join(name), &to)
        .unwrap_or_else(|e| panic!("{name} -> {}: copy: {e}", to.display()));
    to
}

fn open_path(at: &Path) -> acadrust::CadDocument {
    DwgReader::from_file(at)
        .unwrap_or_else(|e| panic!("{}: open: {e}", at.display()))
        .read()
        .unwrap_or_else(|e| panic!("{}: parse: {e}", at.display()))
}

/// The record-level facts of one label entity: the class, its own
/// handle, layer, owner, references, decoded fields, the record's bit
/// span and the body's byte length — everything the compare logs
/// carry per record.
#[derive(Debug)]
struct RecordFacts {
    handle: u64,
    dxf: String,
    layer: String,
    owner: u64,
    refs: Vec<(u64, u8)>,
    label: NetworkPartLabel,
    record_bits: usize,
    body_bytes: usize,
}

fn record_of(doc: &acadrust::CadDocument, handle: u64) -> RecordFacts {
    for e in doc.entities() {
        let EntityType::Extended(x) = e else { continue };
        if x.common.handle.value() != handle {
            continue;
        }
        let ExtendedEntityData::Arch(a) = &x.data else {
            panic!("{handle:X} is not a civil record");
        };
        let (_, start, end) = a.label_group_record_at().unwrap_or_else(|| {
            panic!("{handle:X} {} does not read as a label record", a.dxf_name)
        });
        return RecordFacts {
            handle,
            dxf: a.dxf_name.clone(),
            layer: x.common.layer.clone(),
            owner: x.common.owner_handle.value(),
            refs: a.typed_handles(),
            label: a.network_part_label()
                .unwrap_or_else(|| panic!("{handle:X} {} does not decode by its fields", a.dxf_name)),
            record_bits: end - start,
            body_bytes: a.raw_dwg_data.as_deref().map_or(0, |d| d.len()),
        };
    }
    panic!("{handle:X} is not in the drawing");
}

/// The created records' named body gap per class (the orchestrator's
/// interim decision, BRIEF_LN3 §0): the application's created record
/// carries data outside the class body that this writer does not
/// write — the application's `body_bytes` minus the crate's is the
/// class's named gap. `None` for a class with no named gap. The
/// spanning class's gap: LN2's 341 was measured against the writer
/// that lacked the anchor's soft self-reference; the (iii) fix writes
/// that 3-byte pointer, so the gap is 338.
fn created_body_gap(dxf: &str) -> Option<usize> {
    match dxf {
        "AECC_PIPE_LABEL" => Some(323),
        "AECC_STRUCTURE_LABEL" => Some(330),
        "AECC_PIPE_PROFILE_LABEL" => Some(334),
        "AECC_STRUCTURE_PROFILE_LABEL" => Some(347),
        "AECC_SPANNING_PIPE_LABEL" => Some(338),
        _ => None,
    }
}

/// The created records' one named reference difference (BRIEF_LN3 §0
/// (ii)): slot 7 of the two profile classes, a null reference on both
/// sides — the crate encodes it soft `(0, 4)`, the application hard
/// `(0, 5)`. Allowed at that slot of those classes only.
fn named_null_slot(dxf: &str, slot: usize, crate_ref: (u64, u8), app_ref: (u64, u8)) -> bool {
    slot == 7
        && crate_ref == (0, 4)
        && app_ref == (0, 5)
        && matches!(
            dxf,
            "AECC_PIPE_PROFILE_LABEL" | "AECC_STRUCTURE_PROFILE_LABEL"
        )
}

/// The two records' facts for the compare log: each fact's crate and
/// application values, equal or not — a difference is named, never
/// passed over silently. `created` names the created records' named
/// differences (the body gap; the profile classes' null slot 7): in
/// that mode the log prints each reference's slot, code, value and
/// target class and names every difference; otherwise the references
/// must be equal outright.
fn compare_lines(
    crate_at: &RecordFacts,
    app_at: &RecordFacts,
    crate_doc: &acadrust::CadDocument,
    app_doc: &acadrust::CadDocument,
    created: bool,
) -> Vec<String> {
    let eq = |same: bool| if same { "equal" } else { "DIFF" };
    let mut out = vec![format!(
        "record {} — crate {:X} | app {:X}",
        crate_at.dxf, crate_at.handle, app_at.handle
    )];
    out.push(if crate_at.handle == app_at.handle {
        "  handle: equal".to_string()
    } else {
        format!(
            "  handle: DIFF — the crate allocated {:X}, the application {:X} (the allocators' stride: the created record's own handle, named per the lane's rule)",
            crate_at.handle, app_at.handle
        )
    });
    out.push(format!(
        "  class: crate {} | app {} | {}",
        crate_at.dxf,
        app_at.dxf,
        eq(crate_at.dxf == app_at.dxf)
    ));
    out.push(format!(
        "  layer: crate {:?} | app {:?} | {}",
        crate_at.layer,
        app_at.layer,
        eq(crate_at.layer == app_at.layer)
    ));
    out.push(format!(
        "  owner: crate {:X} | app {:X} | {}",
        crate_at.owner,
        app_at.owner,
        eq(crate_at.owner == app_at.owner)
    ));
    out.push(format!(
        "  style slot (refs[3]): crate {:?} | app {:?} | {}",
        crate_at.refs.get(3),
        app_at.refs.get(3),
        eq(crate_at.refs.get(3) == app_at.refs.get(3))
    ));
    if created {
        // Each reference: slot, code and value both sides, the target
        // class each side resolves to, the slot's verdict.
        let crate_targets = ref_targets(crate_doc, &crate_at.refs);
        let app_targets = ref_targets(app_doc, &app_at.refs);
        let target = |t: &Option<String>| t.clone().unwrap_or_else(|| "-".into());
        for (i, ((cv, cc), (av, ac))) in crate_at.refs.iter().zip(&app_at.refs).enumerate() {
            let verdict = if (*cv, *cc) == (*av, *ac) {
                "equal".to_string()
            } else if named_null_slot(&crate_at.dxf, i, (*cv, *cc), (*av, *ac)) {
                "NAMED — the null slot 7's encoding: the crate's soft (0,4), the application's hard (0,5)".to_string()
            } else {
                "UNNAMED DIFF — fails".to_string()
            };
            out.push(format!(
                "  reference {i}: crate ({cv:X},{cc}) target {} | app ({av:X},{ac}) target {} | {verdict}",
                crate_targets.get(i).map(&target).unwrap_or_else(|| "-".into()),
                app_targets.get(i).map(&target).unwrap_or_else(|| "-".into()),
            ));
        }
    } else {
        out.push(format!(
            "  references: crate {:X?} | app {:X?} | {}",
            crate_at.refs,
            app_at.refs,
            eq(crate_at.refs == app_at.refs)
        ));
    }
    out.push(format!(
        "  raw: crate {} bits / {} body bytes | app {} bits / {} body bytes | record bits {}",
        crate_at.record_bits,
        crate_at.body_bytes,
        app_at.record_bits,
        app_at.body_bytes,
        eq(crate_at.record_bits == app_at.record_bits)
    ));
    if created {
        match created_body_gap(&crate_at.dxf) {
            Some(gap) => out.push(format!(
                "  body bytes: app {} - crate {} = {} | named gap {gap} | {}",
                app_at.body_bytes,
                crate_at.body_bytes,
                app_at.body_bytes - crate_at.body_bytes,
                eq(app_at.body_bytes - crate_at.body_bytes == gap)
            )),
            None => out.push("  body bytes: no named gap for this class — fails".to_string()),
        }
    } else {
        out.push(format!(
            "  body bytes: crate {} | app {} | {}",
            crate_at.body_bytes,
            app_at.body_bytes,
            eq(crate_at.body_bytes == app_at.body_bytes)
        ));
    }
    out.push(format!(
        "  decoded fields: {}",
        if crate_at.label == app_at.label {
            "equal".to_string()
        } else {
            format!("DIFF — crate {:?} | app {:?}", crate_at.label, app_at.label)
        }
    ));
    out
}

/// One record pair against each other: the record-level
/// field-for-field proof (class, layer, owner, style reference, every
/// reference slot, decoded fields, raw length), the differences named
/// in the log. `created` applies the created records' named
/// differences — the application's `body_bytes` minus the crate's
/// equals the class's named gap, and the profile classes' null slot 7
/// may differ in its encoding (soft `(0, 4)` against hard `(0, 5)`);
/// otherwise every field must be equal outright.
fn assert_records_match(c: &RecordFacts, a: &RecordFacts, what: &str, created: bool) {
    let h = c.handle;
    assert_eq!(c.dxf, a.dxf, "{what} {h:X}: class");
    assert_eq!(c.layer, a.layer, "{what} {h:X}: layer");
    assert_eq!(c.owner, a.owner, "{what} {h:X}: owner");
    assert_eq!(
        c.refs.len(),
        a.refs.len(),
        "{what} {h:X}: the references' count"
    );
    for (i, (cr, ar)) in c.refs.iter().zip(&a.refs).enumerate() {
        assert_eq!(cr.0, ar.0, "{what} {h:X}: reference {i}'s value");
        if cr.1 != ar.1 {
            assert!(
                created && named_null_slot(&c.dxf, i, *cr, *ar),
                "{what} {h:X}: reference {i}'s code: crate {} | app {} — not a named difference",
                cr.1,
                ar.1
            );
        }
    }
    assert_eq!(c.label, a.label, "{what} {h:X}: decoded fields");
    assert_eq!(c.record_bits, a.record_bits, "{what} {h:X}: record bits");
    if created {
        let gap = created_body_gap(&c.dxf)
            .unwrap_or_else(|| panic!("{what} {h:X}: {} carries no named body gap", c.dxf));
        assert_eq!(
            a.body_bytes - c.body_bytes,
            gap,
            "{what} {h:X}: the application's created record carries {} bytes outside the class body; this writer writes the class body (crate {} | app {} | named gap {gap})",
            a.body_bytes - c.body_bytes,
            c.body_bytes,
            a.body_bytes
        );
    } else {
        assert_eq!(c.body_bytes, a.body_bytes, "{what} {h:X}: body bytes");
    }
}

/// The five creates over the crate's own copy of the application's
/// P0 stage, the records read against the application's P1.
///
/// The named differences (the orchestrator's interim decision,
/// BRIEF_LN3 §0), each resting on the application's own check of the
/// crate-made `LN_creates.dwg` (Part 2, `REPORT_LN3.md`: the typed
/// reads equal and the records kept):
///
/// - the created records' own handles (`1B55`–`1B59` against the
///   application's `1B74`–`1B78`, the allocators' stride);
/// - the body bytes: the application's created record carries its
///   class's named gap (323, 330, 334, 347 bytes by class; spanning
///   338 — LN2's 341 less the 3 bytes of the anchor's soft
///   self-reference this writer writes since the (iii) fix) outside
///   the class body; this writer writes the class body;
/// - the profile classes' slot 7: a null reference on both sides, the
///   crate's soft `(0, 4)` against the application's hard `(0, 5)`.
///
/// Every other field — class, layer, owner, every other reference's
/// code and value, the record's bit span, every decoded field — must
/// be equal.
#[test]
fn the_crate_creates_the_five_labels_the_application_way() {
    let Some(dir) = cap_dir() else { return };
    check_manifest(&dir);
    let work = work_dir();

    // The create arguments are the application's own created records'
    // fields, read through the crate's reader from its P1 stage (the
    // lane's reading rule), and the references those records carry:
    // the part, the style, the profile view, the spanning members.
    let p1 = open(&dir, "P1_pipelabels_1.dwg");
    let (pipe_label, pipe_refs) = label_of(&p1, 0x1B74);
    let (struct_label, struct_refs) = label_of(&p1, 0x1B75);
    let (pp_label, pp_refs) = label_of(&p1, 0x1B76);
    let (sp_label, sp_refs) = label_of(&p1, 0x1B77);
    let (span_label, span_refs) = label_of(&p1, 0x1B78);

    // The crate's file: its own copy of the P0 stage, the five
    // creates over it, written and re-opened from disk.
    let src = copy_stage(&dir, &work, "P0_pipelabels_0.dwg", "src_creates_from_P0.dwg");
    let mut doc = open_path(&src);
    assert_eq!(counts(&doc), [11, 12, 2, 0, 1], "the P0 copy's census before the creates");
    let made = [
        add_pipe_label(&mut doc, Handle::new(pipe_refs[2].0), Handle::new(pipe_refs[3].0), None, &pipe_label)
            .unwrap_or_else(|e| panic!("create the pipe label: {e}"))
            .value(),
        add_structure_label(&mut doc, Handle::new(struct_refs[2].0), Handle::new(struct_refs[3].0), None, &struct_label)
            .unwrap_or_else(|e| panic!("create the structure label: {e}"))
            .value(),
        add_pipe_profile_label(
            &mut doc,
            Handle::new(pp_refs[2].0), // the part first — this crate's and the application's own order
            Handle::new(pp_refs[4].0),
            Handle::new(pp_refs[3].0),
            None,
            &pp_label,
        )
        .unwrap_or_else(|e| panic!("create the pipe profile label: {e}"))
        .value(),
        add_structure_profile_label(
            &mut doc,
            Handle::new(sp_refs[2].0), // the part first; the application's Create call is reversed (view, part)
            Handle::new(sp_refs[4].0),
            Handle::new(sp_refs[3].0),
            None,
            &sp_label,
        )
        .unwrap_or_else(|e| panic!("create the structure profile label: {e}"))
        .value(),
        add_spanning_pipe_label(
            &mut doc,
            Handle::new(span_refs[2].0),
            &[Handle::new(span_refs[6].0), Handle::new(span_refs[7].0)],
            Handle::new(span_refs[3].0),
            None,
            &span_label,
        )
        .unwrap_or_else(|e| panic!("create the spanning pipe label: {e}"))
        .value(),
    ];
    let at = fresh(&work, "LN_creates.dwg");
    DwgWriter::write_to_file(&at, &doc).unwrap_or_else(|e| panic!("write LN_creates.dwg: {e}"));
    let made_doc = open_path(&at);

    // Round trip create -> read: every created record reads back
    // exactly its typed input.
    let inputs = [&pipe_label, &struct_label, &pp_label, &sp_label, &span_label];
    for (handle, input) in made.iter().zip(&inputs) {
        assert_eq!(&record_of(&made_doc, *handle).label, *input, "{handle:X} reads back its typed input");
    }

    // Against the application's P1: the census of both files, then
    // every record's facts (the compare log written before the
    // asserts, so the facts are on disk either way).
    let app = [0x1B74u64, 0x1B75, 0x1B76, 0x1B77, 0x1B78];
    let mut log = vec![
        "LN_creates.dwg — the crate's five creates over its P0 copy, read against the application's P1".to_string(),
        format!(
            "census: crate {:?} | app P1 {:?} (pipe, structure, pipe profile, structure profile, spanning pipe)",
            counts(&made_doc),
            counts(&p1)
        ),
        format!(
            "entities: crate {} | app P1 {}",
            made_doc.entities().count(),
            p1.entities().count()
        ),
    ];
    for (handle, app_handle) in made.iter().zip(&app) {
        log.extend(compare_lines(
            &record_of(&made_doc, *handle),
            &record_of(&p1, *app_handle),
            &made_doc,
            &p1,
            true,
        ));
    }
    std::fs::write(fresh(&work, "cmp_ln_creates.log"), log.join("\n").as_bytes())
        .expect("write cmp_ln_creates.log");
    assert_eq!(counts(&made_doc), counts(&p1), "LN_creates against the application's P1: per-class census");
    assert_eq!(
        made_doc.entities().count(),
        p1.entities().count(),
        "LN_creates against the application's P1: entity count"
    );
    for (handle, app_handle) in made.iter().zip(&app) {
        // The created record's own handle is the one field the
        // allocators may disagree on — named in the log; everything
        // else must match field for field.
        let c = record_of(&made_doc, *handle);
        let a = record_of(&p1, *app_handle);
        assert_records_match(&c, &a, "LN_creates", true);
        assert_eq!(c.dxf, a.dxf, "LN_creates {:X}: the application's {:X} is the same class", *handle, *app_handle);
    }
}

#[test]
fn the_crate_restylers_all_five_kinds_and_refuses_by_name() {
    let Some(dir) = cap_dir() else { return };
    check_manifest(&dir);
    let work = work_dir();

    let p1 = open(&dir, "P1_pipelabels_1.dwg");
    let p2 = open(&dir, "P2_pipelabels_2.dwg");

    // The crate's file: its copy of the application's P1 stage, the
    // five restyles over it, written and re-opened from disk.
    let src = copy_stage(&dir, &work, "P1_pipelabels_1.dwg", "src_restyle_from_P1.dwg");
    let mut doc = open_path(&src);

    // Refusals, by name: another class's record, a style the drawing
    // does not hold, a style that is not a label collector style, and
    // a style of the other kind (the pipe collection holds 4E4 and
    // 1068, the structure collection 4E0 and 92F — the mechanism's
    // measured form).
    let eec = label_of(&p1, 0x1B75).1[2].0; // the structure the structure label marks — not a label
    assert!(
        set_network_label_style(&mut doc, Handle::new(eec), Handle::new(0x1068)).is_err(),
        "a structure part is not a network label"
    );
    assert!(
        set_network_label_style(&mut doc, Handle::new(0x1B74), Handle::new(0xDEAD)).is_err(),
        "a style the drawing does not hold is refused"
    );
    assert!(
        set_network_label_style(&mut doc, Handle::new(0x1B74), Handle::new(0x4E5)).is_err(),
        "a text style is not a label collector style"
    );
    assert!(
        set_network_label_style(&mut doc, Handle::new(0x1B74), Handle::new(0x92F)).is_err(),
        "a pipe label refuses a structure style"
    );
    assert!(
        set_network_label_style(&mut doc, Handle::new(0x1B75), Handle::new(0x1068)).is_err(),
        "a structure label refuses a pipe style"
    );

    // The five restyles — the pipe-shaped labels to 1068, the
    // structure-shaped to 92F, the application's own P2.
    let handles = [0x1B74u64, 0x1B75, 0x1B76, 0x1B77, 0x1B78];
    let to = [0x1068u64, 0x92F, 0x1068, 0x92F, 0x1068];
    for (&h, &s) in handles.iter().zip(&to) {
        set_network_label_style(&mut doc, Handle::new(h), Handle::new(s))
            .unwrap_or_else(|e| panic!("restyle {h:X} to {s:X}: {e}"));
    }
    let at = fresh(&work, "LN_restyle.dwg");
    DwgWriter::write_to_file(&at, &doc).unwrap_or_else(|e| panic!("write LN_restyle.dwg: {e}"));
    let made = open_path(&at);

    // Round trip restyle -> read: the style slots swapped, the
    // decoded fields, the other references, the raw lengths, the
    // layer and the owner unchanged from P1.
    for (&h, &s) in handles.iter().zip(&to) {
        let c = record_of(&made, h);
        let before = record_of(&p1, h);
        assert_eq!(c.refs[3], (s, 5u8), "{h:X} restyled: the style slot swapped");
        let mut want = before.refs.clone();
        want[3] = (s, 5);
        assert_eq!(c.refs, want, "{h:X} restyled: only the style slot moved");
        assert_eq!(c.label, before.label, "{h:X} restyled: the decoded fields carry");
        assert_eq!(
            (c.record_bits, c.body_bytes),
            (before.record_bits, before.body_bytes),
            "{h:X} restyled: the record's raw length carries"
        );
        assert_eq!(
            (c.layer.as_str(), c.owner),
            (before.layer.as_str(), before.owner),
            "{h:X} restyled: layer and owner carry"
        );
    }

    // Against the application's P2: the census of both files, then
    // every record's facts — the handles are the application's own
    // here, so the records must match field for field.
    let mut log = vec![
        "LN_restyle.dwg — the crate's five restyles over its P1 copy, read against the application's P2".to_string(),
        format!(
            "census: crate {:?} | app P2 {:?}",
            counts(&made),
            counts(&p2)
        ),
        format!(
            "entities: crate {} | app P2 {}",
            made.entities().count(),
            p2.entities().count()
        ),
    ];
    for &h in &handles {
        log.extend(compare_lines(
            &record_of(&made, h),
            &record_of(&p2, h),
            &made,
            &p2,
            false,
        ));
    }
    std::fs::write(fresh(&work, "cmp_ln_restyle.log"), log.join("\n").as_bytes())
        .expect("write cmp_ln_restyle.log");
    assert_eq!(counts(&made), counts(&p2), "LN_restyle against the application's P2: per-class census");
    assert_eq!(
        made.entities().count(),
        p2.entities().count(),
        "LN_restyle against the application's P2: entity count"
    );
    for &h in &handles {
        assert_records_match(&record_of(&made, h), &record_of(&p2, h), "LN_restyle", false);
    }
}

#[test]
fn the_crate_erases_any_kind_the_fifth_included() {
    let Some(dir) = cap_dir() else { return };
    check_manifest(&dir);
    let work = work_dir();
    let p2 = open(&dir, "P2_pipelabels_2.dwg");
    let p3 = open(&dir, "P3_pipelabels_3.dwg");

    // The application's own erase: the pipe label 1B74 (its P3). The
    // crate's file: its copy of P2, the erase, written and re-opened
    // from disk.
    let src = copy_stage(&dir, &work, "P2_pipelabels_2.dwg", "src_erase_from_P2.dwg");
    let mut doc = open_path(&src);
    let eec = label_of(&p2, 0x1B75).1[2].0;
    assert!(
        remove_network_label(&mut doc, Handle::new(eec)).is_err(),
        "a structure part is not a network label"
    );
    remove_network_label(&mut doc, Handle::new(0x1B74))
        .unwrap_or_else(|e| panic!("erase the pipe label: {e}"));
    let at = fresh(&work, "LN_erase.dwg");
    DwgWriter::write_to_file(&at, &doc).unwrap_or_else(|e| panic!("write LN_erase.dwg: {e}"));
    let made = open_path(&at);

    // Round trip erase -> gone: the record is absent, the census is
    // P3's, the four remaining created records read against the
    // application's P3 field for field.
    assert!(
        !made.entities().any(|e| matches!(&e, EntityType::Extended(x) if x.common.handle.value() == 0x1B74)),
        "LN_erase: the pipe label is gone"
    );
    let mut log = vec![
        "LN_erase.dwg — the crate's erase of the pipe label 1B74 over its P2 copy, read against the application's P3".to_string(),
        format!(
            "census: crate {:?} | app P3 {:?}",
            counts(&made),
            counts(&p3)
        ),
        format!(
            "entities: crate {} | app P3 {}",
            made.entities().count(),
            p3.entities().count()
        ),
    ];
    for h in [0x1B75u64, 0x1B76, 0x1B77, 0x1B78] {
        log.extend(compare_lines(
            &record_of(&made, h),
            &record_of(&p3, h),
            &made,
            &p3,
            false,
        ));
    }
    std::fs::write(fresh(&work, "cmp_ln_erase.log"), log.join("\n").as_bytes())
        .expect("write cmp_ln_erase.log");
    assert_eq!(counts(&made), counts(&p3), "LN_erase against the application's P3: per-class census");
    assert_eq!(
        made.entities().count(),
        p3.entities().count(),
        "LN_erase against the application's P3: entity count"
    );
    for h in [0x1B75u64, 0x1B76, 0x1B77, 0x1B78] {
        assert_records_match(&record_of(&made, h), &record_of(&p3, h), "LN_erase", false);
    }

    // The fifth kind: the structure profile label 1B77 — the erase is
    // kind-generic, the fifth class served like the other four (the
    // proof file stays beside the three, the capture untouched).
    let src2 = copy_stage(&dir, &work, "P2_pipelabels_2.dwg", "src_erase_sp_from_P2.dwg");
    let mut doc2 = open_path(&src2);
    remove_network_label(&mut doc2, Handle::new(0x1B77))
        .unwrap_or_else(|e| panic!("erase the structure profile label: {e}"));
    let at2 = fresh(&work, "LN_erase_structure_profile.dwg");
    DwgWriter::write_to_file(&at2, &doc2).unwrap_or_else(|e| panic!("write LN_erase_structure_profile.dwg: {e}"));
    let made2 = open_path(&at2);
    assert!(
        !made2.entities().any(|e| matches!(&e, EntityType::Extended(x) if x.common.handle.value() == 0x1B77)),
        "LN_erase_structure_profile: the structure profile label is gone"
    );
    assert_eq!(counts(&made2), [12, 13, 3, 0, 2], "the fifth kind's erase census");
}

// ════════════════════════════════════════════════════════════════════════════
//  Part 3: the per-class erases the application staged (rows 48, 49, 52,
//  50 D) — the crate's erase of each of the four remaining label classes
//  read against the application's own erase stage by the pair rules
//  (`tests/rt_alignment_label_groups_cap.rs`'s `assert_stage_pair` port;
//  the pair is `[(h, h)]`, no unpaired additions).
// ════════════════════════════════════════════════════════════════════════════

use std::collections::BTreeMap;
use std::fmt::Write as _;

/// Every AECC entity's handle → class (rule 3's sets).
fn aecc_handles(doc: &acadrust::CadDocument) -> BTreeMap<u64, String> {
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
fn census_of(doc: &acadrust::CadDocument) -> BTreeMap<String, usize> {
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

/// One AECC column: the class and the raw stream bytes, per handle
/// (rule 2's columns) — EVERY `AECC_` record, no family filter.
struct FamilyRec {
    dxf: String,
    raw: Vec<u8>,
}

fn family_map(doc: &acadrust::CadDocument) -> BTreeMap<u64, FamilyRec> {
    let mut map = BTreeMap::new();
    for e in doc.entities() {
        let EntityType::Extended(x) = e else { continue };
        let ExtendedEntityData::Arch(a) = &x.data else { continue };
        if !a.dxf_name.starts_with("AECC_") {
            continue;
        }
        let raw = a
            .raw_dwg_data
            .clone()
            .unwrap_or_else(|| panic!("{:#x}: no raw stream", x.common.handle.value()));
        map.insert(x.common.handle.value(), FamilyRec {
            dxf: a.dxf_name.clone(),
            raw,
        });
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

/// The erase pair rules, asserted. `c` is the crate's saved file, `a`
/// the application's stage (its own erase of the same label), `t` the
/// parent `P2_pipelabels_2.dwg` the application erased from; `erased`
/// is the operated handle (the pair `[(erased, erased)]`).
fn assert_erase_pair(
    c: &acadrust::CadDocument,
    a: &acadrust::CadDocument,
    t: &acadrust::CadDocument,
    erased: u64,
    what: &str,
) {
    let pairs = [(erased, erased)];

    // Rule 4 — the AECC census of the crate's file equals the stage's.
    let (cen_c, cen_a) = (census_of(c), census_of(a));
    let mut diff = String::new();
    for k in cen_a.keys().chain(cen_c.keys()).collect::<std::collections::BTreeSet<_>>() {
        if cen_a.get(k) != cen_c.get(k) {
            #[expect(clippy::let_underscore_must_use, reason = "writing to a `String` cannot fail")]
            let _ = write!(diff, " {}={:?} vs {:?}", k.trim_start_matches("AECC_"), cen_c.get(k), cen_a.get(k));
        }
    }
    assert!(diff.is_empty(), "{what}: the AECC census differs (C vs A):{diff}");

    // Rule 3 — the AECC handle sets' differences against P2 are the
    // same on both sides (the application's save churn), the entity
    // counts equal.
    let (ha, hc, ht) = (aecc_handles(a), aecc_handles(c), aecc_handles(t));
    let pruned_a: Vec<u64> = ht.keys().copied().filter(|h| !ha.contains_key(h)).collect();
    let pruned_c: Vec<u64> = ht.keys().copied().filter(|h| !hc.contains_key(h)).collect();
    assert_eq!(pruned_a, pruned_c, "{what}: the pruned handles differ (C vs A)");
    let added_a: Vec<u64> = ha.keys().copied().filter(|h| !ht.contains_key(h)).collect();
    let added_c: Vec<u64> = hc.keys().copied().filter(|h| !ht.contains_key(h)).collect();
    assert_eq!(
        added_a.len(),
        added_c.len(),
        "{what}: the additions' counts differ (C has [{}], A has [{}])",
        added_c.iter().map(|h| format!("{h:#x}")).collect::<Vec<_>>().join(","),
        added_a.iter().map(|h| format!("{h:#x}")).collect::<Vec<_>>().join(",")
    );
    for &ah in &added_a {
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
    assert_eq!(
        c.entities().count(),
        a.entities().count(),
        "{what}: the entity counts differ"
    );

    // Rule 1 — the erased record is absent on both sides.
    assert!(!ha.contains_key(&erased), "{what}: the application's stage still holds {erased:#x}");
    assert!(!hc.contains_key(&erased), "{what}: the crate's file still holds {erased:#x}");

    // Rule 2 — every other AECC record equals the stage's byte for
    // byte; where it does not, the SAME difference stands in the
    // application's own pair (stage against P2) and the crate's file
    // keeps P2's bytes there. Anything else is an UNNAMED difference.
    let (fa, fc, ft) = (family_map(a), family_map(c), family_map(t));
    for (h, ra) in &fa {
        if pairs.iter().any(|&(x, y)| x == *h || y == *h) {
            continue; // the erased record: rule 1 above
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

/// One erase leg: the crate's erase of `handle` (a fresh copy of the
/// parent P2, the erase, written and re-opened from disk) read against
/// the application's own erase stage `stage` by the pair rules.
fn erase_the_application_way(
    dir: &std::path::Path,
    work: &Path,
    stage: &str,
    src_name: &str,
    made_name: &str,
    handle: u64,
    kind: &str,
) {
    check_erase_manifest(dir, stage);
    let p2 = open(dir, "P2_pipelabels_2.dwg");
    let application = open(dir, stage);
    let src = copy_stage(dir, work, "P2_pipelabels_2.dwg", src_name);
    let mut doc = open_path(&src);
    remove_network_label(&mut doc, Handle::new(handle))
        .unwrap_or_else(|e| panic!("the erase of the {kind} label {handle:#x} refused: {e}"));
    let at = fresh(work, made_name);
    DwgWriter::write_to_file(&at, &doc).unwrap_or_else(|e| panic!("write {}: {e}", at.display()));
    let made = open_path(&at);
    assert_erase_pair(&made, &application, &p2, handle, &format!("the {kind} label's erase"));
}

/// Row 48: the application erased the structure label `1B75`
/// (`AECC_STRUCTURE_LABEL`) and saved `LN_pipelabels_erase_struct_1.dwg`.
#[test]
fn the_crate_erases_the_structure_label_the_application_way() {
    let Some(dir) = cap_dir() else { return };
    let work = work_dir();
    erase_the_application_way(
        &dir,
        &work,
        "LN_pipelabels_erase_struct_1.dwg",
        "src_erase_struct_the_app_way.dwg",
        "LN_erase_struct_the_app_way.dwg",
        0x1B75,
        "structure",
    );
}

/// Row 49: the application erased the pipe profile label `1B76`
/// (`AECC_PIPE_PROFILE_LABEL`) and saved `LN_pipelabels_erase_pipeprof_1.dwg`.
#[test]
fn the_crate_erases_the_pipe_profile_label_the_application_way() {
    let Some(dir) = cap_dir() else { return };
    let work = work_dir();
    erase_the_application_way(
        &dir,
        &work,
        "LN_pipelabels_erase_pipeprof_1.dwg",
        "src_erase_pipeprof_the_app_way.dwg",
        "LN_erase_pipeprof_the_app_way.dwg",
        0x1B76,
        "pipe profile",
    );
}

/// Row 52: the application erased the spanning pipe label `1B78`
/// (`AECC_SPANNING_PIPE_LABEL`) and saved `LN_pipelabels_erase_spanning_1.dwg`.
#[test]
fn the_crate_erases_the_spanning_pipe_label_the_application_way() {
    let Some(dir) = cap_dir() else { return };
    let work = work_dir();
    erase_the_application_way(
        &dir,
        &work,
        "LN_pipelabels_erase_spanning_1.dwg",
        "src_erase_spanning_the_app_way.dwg",
        "LN_erase_spanning_the_app_way.dwg",
        0x1B78,
        "spanning pipe",
    );
}

/// Row 50 D: the application erased the structure profile label `1B77`
/// (`AECC_STRUCTURE_PROFILE_LABEL`) and saved `LN_pipelabels_erase_strprof_1.dwg`.
#[test]
fn the_crate_erases_the_structure_profile_label_the_application_way() {
    let Some(dir) = cap_dir() else { return };
    let work = work_dir();
    erase_the_application_way(
        &dir,
        &work,
        "LN_pipelabels_erase_strprof_1.dwg",
        "src_erase_strprof_the_app_way.dwg",
        "LN_erase_strprof_the_app_way.dwg",
        0x1B77,
        "structure profile",
    );
}
