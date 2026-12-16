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
