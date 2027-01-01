//! The pipe network's label entities — pipe plan labels
//! (`AECC_PIPE_LABEL`), structure plan labels (`AECC_STRUCTURE_LABEL`),
//! pipe profile labels (`AECC_PIPE_PROFILE_LABEL`) and spanning pipe
//! labels (`AECC_SPANNING_PIPE_LABEL`) — decode through the public
//! reader and re-encode bit for bit.
//!
//! Oracle: the Civil Tutorials Drawings corpus (D013) — every record of
//! the four classes across its drawings (they ride Pipe Networks-3B and
//! Pipe Networks-3C: 22 pipe, 24 structure, 4 pipe profile and 2
//! spanning pipe labels). Runs when `ACADRUST_CIVIL_TUTORIALS_DIR` is
//! set.
#![cfg(feature = "civil")]

use acadrust::classes::aec::civil::NetworkPartLabel;
use acadrust::entities::{EntityType, ExtendedEntityData};
use acadrust::io::dwg::DwgReader;

/// Every record of the four classes in the drawing, decoded.
fn labels(doc: &acadrust::CadDocument) -> Vec<NetworkPartLabel> {
    doc.entities()
        .filter_map(|e| match e {
            EntityType::Extended(x) => match &x.data {
                ExtendedEntityData::Civil(a) => a.network_part_label(),
                _ => None,
            },
            _ => None,
        })
        .collect()
}

/// Per-class record counts of one drawing.
fn counts(doc: &acadrust::CadDocument) -> [usize; 4] {
    let mut counts = [0usize; 4];
    for e in doc.entities() {
        if let EntityType::Extended(x) = e {
            if let ExtendedEntityData::Civil(a) = &x.data {
                match a.dxf_name.as_str() {
                    "AECC_PIPE_LABEL" => counts[0] += 1,
                    "AECC_STRUCTURE_LABEL" => counts[1] += 1,
                    "AECC_PIPE_PROFILE_LABEL" => counts[2] += 1,
                    "AECC_SPANNING_PIPE_LABEL" => counts[3] += 1,
                    _ => {}
                }
            }
        }
    }
    counts
}

#[test]
fn corpus_network_labels_decode() {
    let Some(dir) = std::env::var_os("ACADRUST_CIVIL_TUTORIALS_DIR") else {
        println!("ACADRUST_CIVIL_TUTORIALS_DIR not set — nothing to sweep");
        return;
    };
    let mut files: Vec<_> = std::fs::read_dir(&dir)
        .expect("corpus directory")
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "dwg"))
        .collect();
    files.sort();
    let mut totals = [0usize; 4];
    let mut failures = 0usize;
    for path in &files {
        let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("?").to_string();
        let doc = match DwgReader::from_file(path) {
            Ok(mut r) => r.read(),
            Err(e) => {
                eprintln!("FAIL {name}: open: {e}");
                failures += 1;
                continue;
            }
        };
        let doc = match doc {
            Ok(d) => d,
            Err(e) => {
                eprintln!("FAIL {name}: parse: {e}");
                failures += 1;
                continue;
            }
        };
        let counts = counts(&doc);
        let decoded = labels(&doc).len();
        let total: usize = counts.iter().sum();
        if decoded != total {
            eprintln!("FAIL {name}: {decoded} of {total} records decode ({counts:?})");
            failures += 1;
        }
        for (i, n) in counts.iter().enumerate() {
            totals[i] += n;
        }
    }
    assert_eq!(failures, 0, "corpus drawings that fail");
    assert_eq!(totals, [22, 24, 4, 2], "the corpus's per-class record counts");
}

#[test]
fn the_carrier_records_decode_by_their_fields_and_reencode_bit_for_bit() {
    let Some(dir) = std::env::var_os("ACADRUST_CIVIL_TUTORIALS_DIR") else { return };
    let dir = std::path::Path::new(&dir);
    for (file, expected) in [
        ("Pipe Networks-3B.dwg", [11usize, 12, 2, 1]),
        ("Pipe Networks-3C.dwg", [11, 12, 2, 1]),
    ] {
        let path = dir.join(file);
        if !path.exists() {
            continue;
        }
        let doc = DwgReader::from_file(&path).unwrap().read().unwrap();
        assert_eq!(counts(&doc), expected, "{file} per-class record counts");
        for e in doc.entities() {
            let EntityType::Extended(x) = e else { continue };
            let ExtendedEntityData::Civil(a) = &x.data else { continue };
            let name = a.dxf_name.as_str();
            if !matches!(
                name,
                "AECC_PIPE_LABEL" | "AECC_STRUCTURE_LABEL" | "AECC_PIPE_PROFILE_LABEL" | "AECC_SPANNING_PIPE_LABEL"
            ) {
                continue;
            }
            let label = a.network_part_label().unwrap_or_else(|| panic!("{file} {name} decodes"));
            // The typed values agree with the drawing: the reference
            // the label names its part by is the class's part (a pipe
            // plan label stands on a pipe, a structure label on a
            // structure, a pipe profile label on a profiled network
            // part in its profile view), the pipe-shaped classes'
            // item id is the application's constant, and a pipe plan
            // or spanning pipe label anchors at the part's middle.
            let refs = a.typed_handles();
            let targets: Vec<Option<String>> = refs
                .iter()
                .map(|(h, _)| {
                    doc.get_entity(acadrust::types::Handle::new(*h)).map(|t| match t {
                        EntityType::Extended(x) => match &x.data {
                            ExtendedEntityData::Civil(a) => a.dxf_name.clone(),
                            _ => String::new(),
                        },
                        _ => String::new(),
                    })
                })
                .collect();
            match name {
                "AECC_STRUCTURE_LABEL" => {
                    assert_eq!(label.item_id, None, "{file} structure label carries no item id");
                    assert_eq!(label.structure_anchor, Some([0.0, 0.0, 0.0]), "{file} structure anchor");
                    assert_eq!(label.anchor_ratio, 0.0, "{file} structure anchor ratio");
                    assert!(label.overrides.is_empty(), "{file} structure label undragged");
                    // refs: soft 0, soft 0, the structure (soft), the
                    // label style (hard), the structure (hard).
                    assert_eq!(targets, vec![None, None, Some("AECC_STRUCTURE".into()), None, Some("AECC_STRUCTURE".into())], "{file} structure label references");
                    assert_eq!(refs[2].0, refs[4].0, "{file} structure label names its structure twice");
                }
                "AECC_PIPE_PROFILE_LABEL" => {
                    assert_eq!(label.item_id, Some(0x0800_B174), "{file} profile label item id");
                    assert_eq!(label.view_flag, Some(0), "{file} profile label view flag");
                    assert_eq!(label.overrides.len(), 1, "{file} profile label carries its drag");
                    assert_eq!(targets[2].as_deref(), Some("AECC_GRAPH_PROFILE_NETWORK_PART"), "{file} profile label names the profiled part");
                    assert_eq!(targets[4].as_deref(), Some("AECC_PROFILE_VIEW"), "{file} profile label names the profile view");
                    assert_eq!(refs[2].0, refs[5].0, "{file} profile label names its part twice");
                }
                _ => {
                    assert_eq!(label.item_id, Some(0x0800_B174), "{file} {name} item id");
                    assert_eq!(label.anchor_ratio, 0.5, "{file} {name} anchors at the part's middle");
                    assert!(label.overrides.is_empty(), "{file} {name} undragged");
                    assert_eq!(targets[2].as_deref(), Some("AECC_PIPE"), "{file} {name} names a pipe");
                    assert_eq!(targets[4].as_deref(), Some("AECC_PIPE"), "{file} {name} names its pipe hard");
                    assert_eq!(refs[2].0, refs[4].0, "{file} {name} names its part twice");
                }
            }
            // The settings' reference key and the shared settings.
            assert!(label.style_key >> 24 == 0x0F, "{file} {name} style key is a reference key");
            assert_eq!(label.doubles, [0.0, 0.0, 1.0 / 12.0, 1.0 / 6.0], "{file} {name} settings doubles");
            assert_eq!(label.stagger, 0, "{file} {name} stagger");
            match name {
                "AECC_STRUCTURE_LABEL" => {
                    assert_eq!(label.style_key, 0x0F00_B43C, "{file} structure label set key");
                    assert_eq!(label.words, (77, 1), "{file} structure label words");
                }
                _ => {
                    assert_eq!(label.style_key, 0x0F00_B43B, "{file} {name} label set key");
                    assert_eq!(label.words, (71, 1), "{file} {name} words");
                }
            }
            // The record re-encodes bit for bit at its recorded
            // position through the shared grammar (the typed fields'
            // own re-encode; the run is carried verbatim).
            let Some((record, start, end)) = a.label_group_record_at() else {
                panic!("{file} {name} reads as a label record");
            };
            let out = record.encoded();
            let raw = a.raw_dwg_data.as_deref().expect("raw body");
            let nbits = end - start;
            assert!(out.len() * 8 >= nbits, "{file} {name}: re-encode too short");
            let mut mismatches = 0usize;
            for i in 0..nbits {
                let got = (out[i / 8] >> (7 - (i % 8))) & 1;
                let at = start + i;
                let want = (raw[at / 8] >> (7 - (at % 8))) & 1;
                if got != want {
                    mismatches += 1;
                }
            }
            assert_eq!(mismatches, 0, "{file} {name}: {mismatches} bit diffs");
        }
    }
}
