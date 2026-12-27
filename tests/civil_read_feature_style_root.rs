//! The feature-style root records of drawings the application wrote: one
//! per drawing, the class's style/name-holding form — the drawing's
//! feature-line style collection, the container-unknowns inventory's
//! U-3 (2026-12-01, `artifacts/2026-12-01T03-1x_continv`; the recorded
//! 111 were the child-carrying subset, the 50 zero-child roots walked as
//! the satellites' empty form there). Set `ACADRUST_CIVIL_TUTORIALS_DIR`
//! to the corpus; without it these checks skip.
//!
//! Every root re-encodes its main stream bit for bit
//! (`write_feature_style_root`), and the site containers keep reading
//! through the shipped topology unchanged (the forms refuse each other).
#![cfg(feature = "civil")]

use acadrust::classes::ToolsetObject;
use acadrust::classes::aec::civil::{write_feature_style_root, FeatureStyleRoot};
use acadrust::io::dwg::dwg_stream_readers::object_reader::DwgObjectReader;
use acadrust::objects::ObjectType;
use acadrust::types::{DxfVersion, Handle};
use acadrust::{CadDocument, DwgReader};
use std::path::Path;

/// The corpus drawings, sorted by name.
fn corpus() -> Vec<(String, CadDocument)> {
    let Some(dir) = std::env::var_os("ACADRUST_CIVIL_TUTORIALS_DIR") else { return Vec::new() };
    let mut files: Vec<String> = std::fs::read_dir(&dir)
        .expect("corpus dir")
        .filter_map(|e| {
            let p = e.ok()?.path();
            let n = p.to_string_lossy().to_string();
            n.ends_with(".dwg").then_some(n)
        })
        .collect();
    files.sort();
    files
        .into_iter()
        .map(|f| {
            let name = Path::new(&f).file_name().unwrap().to_string_lossy().to_string();
            let doc = DwgReader::from_file(Path::new(&f)).unwrap().read().unwrap();
            (name, doc)
        })
        .collect()
}

/// A record's class body: its raw bytes and the bit range of the main
/// stream (the reader's own span).
fn main_stream(a: &ToolsetObject) -> (Vec<u8>, usize, usize) {
    let raw = a.raw_dwg_data.as_deref().expect("raw record");
    let version = a.raw_dwg_version.unwrap_or(DxfVersion::AC1032);
    let objects = DwgObjectReader::new(Vec::new(), version, Default::default()).expect("object reader");
    let (type_code, mut reader) = objects.read_raw_record(raw, a.raw_dwg_handle_bits).expect("raw record");
    reader.set_ref_handle(a.handle.value());
    objects.read_common_non_entity_data(&mut reader, type_code);
    let start = reader.position_in_bits() as usize;
    let end = start + reader.main_remaining_bits() as usize;
    (raw.to_vec(), start, end)
}

/// Writes `root` into a fresh drawing and returns the written record.
fn reencoded(root: &FeatureStyleRoot) -> ToolsetObject {
    let mut doc = CadDocument::new();
    doc.version = DxfVersion::AC1032;
    let owner = doc.allocate_handle();
    let handle = doc.allocate_handle();
    write_feature_style_root(&mut doc, handle, owner, root).expect("the root writes");
    match doc.objects.get(&handle) {
        Some(ObjectType::Civil(a)) => a.clone(),
        _ => panic!("the root record is in the drawing"),
    }
}

#[test]
fn every_drawing_has_one_feature_style_root_and_it_reencodes_bit_exact() {
    let corpus = corpus();
    if corpus.is_empty() {
        return;
    }
    let (mut roots, mut containers, mut neither, mut children) = (0usize, 0usize, 0usize, 0usize);
    let mut child_census: std::collections::BTreeMap<usize, usize> = Default::default();
    for (name, doc) in &corpus {
        let mut per_drawing = 0usize;
        #[expect(clippy::iter_over_hash_type, reason = "each entry is checked on its own")]
        for o in doc.objects.values() {
            let ObjectType::Civil(a) = o else { continue };
            if a.dxf_name != "AECC_FEATURE_STYLE" {
                continue;
            }
            match a.feature_style_root() {
                Some(root) => {
                    per_drawing += 1;
                    roots += 1;
                    children += root.children.len();
                    *child_census.entry(root.children.len()).or_default() += 1;
                    // One GUID per child, and each child a feature-style
                    // record owned by the root.
                    assert_eq!(root.children.len(), root.guids.len(), "{name} {:#x}: GUIDs per child", a.handle.value());
                    assert_eq!(root.children.len(), root.reference_words.len(), "{name} {:#x}: words per child", a.handle.value());
                    assert!(root.reference_words.iter().all(|w| *w < 0), "{name} {:#x}: the flagged words", a.handle.value());
                    for (h, guid) in root.children.iter().zip(&root.guids) {
                        assert_eq!(guid.len(), 32, "{name} {:#x}: GUID width", a.handle.value());
                        assert!(guid.chars().all(|c| c.is_ascii_hexdigit()), "{name} {:#x}: GUID hex", a.handle.value());
                        match doc.objects.get(&Handle::new(*h)) {
                            Some(ObjectType::Civil(c)) if c.dxf_name == "AECC_FEATURE_STYLE" && c.owner.value() == a.handle.value() => {}
                            other => panic!("{name} {:#x}: child {h:#x} is {:?}, not a feature style of the root", a.handle.value(), other.map(|o| match o { ObjectType::Civil(a) => a.dxf_name.clone(), _ => "other".into() })),
                        }
                    }
                    // The re-encode: the main stream bit for bit, the
                    // record's own decode equal to what went in.
                    let (raw, start, end) = main_stream(a);
                    let written = reencoded(&root);
                    let (wraw, wstart, wend) = main_stream(&written);
                    assert_eq!(wend - wstart, end - start, "{name} {:#x}: re-encoded main-stream width", a.handle.value());
                    for i in 0..end - start {
                        let want = (raw[(start + i) / 8] >> (7 - (start + i) % 8)) & 1;
                        let got = (wraw[(wstart + i) / 8] >> (7 - (wstart + i) % 8)) & 1;
                        assert_eq!(got, want, "{name} {:#x}: re-encode bit {i}", a.handle.value());
                    }
                    let back = written.feature_style_root().expect("the re-encoded root decodes");
                    assert_eq!(back, root, "{name} {:#x}: the re-encoded root decodes equal", a.handle.value());
                }
                None => {
                    // The forms refuse each other: a container reads
                    // through the shipped topology, everything else is a
                    // recorded refusal.
                    if a.topology().is_some() {
                        containers += 1;
                    } else {
                        neither += 1;
                    }
                }
            }
        }
        assert_eq!(per_drawing, 1, "{name}: one feature-style root per drawing");
    }
    assert_eq!(roots, 161, "the corpus's roots");
    assert_eq!(containers, 548, "the corpus's site containers (topology reads)");
    assert_eq!(neither, 696, "the corpus's recorded refusals (satellites and the corridor targets' edges-head form)");
    assert_eq!(children, 413, "the corpus's child styles");
    assert_eq!(child_census, std::collections::BTreeMap::from([(0, 50), (1, 33), (2, 31), (3, 21), (4, 12), (6, 1), (7, 2), (8, 5), (16, 4), (34, 1), (49, 1)]));
}
