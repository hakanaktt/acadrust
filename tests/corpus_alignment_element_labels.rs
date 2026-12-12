//! The corpus sweep of the alignment tangent and curve labels
//! (`AECC_ALIGNMENT_TANGENT_LABEL`, `AECC_ALIGNMENT_CURVE_LABEL`): the
//! two classes decode through the shared label-group grammar (see
//! [`acadrust::classes::civil::LabelGroupRecord`]) once they are
//! registered (see `ENTITY_CLASSES`), every record re-encodes bit for
//! bit, and each label names an element of its parent alignment of the
//! right kind — a tangent label a line element, a curve label an arc
//! element.
//!
//! Oracle: the Civil Tutorials Drawings corpus (D013) — every
//! `AECC_ALIGNMENT_TANGENT_LABEL` (71 records in 14 drawings) and
//! `AECC_ALIGNMENT_CURVE_LABEL` (32 records in 8 drawings) record across
//! its drawings. Runs when `ACADRUST_CIVIL_TUTORIALS_DIR` is set.

use acadrust::classes::civil::{CivilKind, KeyValue, LabelGroupRecord};
use acadrust::entities::{EntityType, ExtendedEntityData};
use acadrust::DwgReader;

/// The keys every corpus record's labels carry: the element's id and
/// the label's anchor ratio (the typed read), and the third key the
/// grammar carries verbatim (-1 in every record so far).
const ELEMENT_INDEX: u32 = 0x0100_D61E;
const ELEMENT_RATIO: u32 = 0x0200_D61D;
const MINUS_ONE: u32 = 0x0100_D621;
/// The settings' label-set reference keys per class (the values ride the
/// handle stream; the record stores the bare keys).
const TANGENT_SETTING_KEYS: [u32; 2] = [0x0F00_B408, 0x0F00_B437];
const CURVE_SETTING_KEYS: [u32; 2] = [0x0F00_B40A, 0x0F00_B438];

#[test]
fn corpus_alignment_element_labels_decode() {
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
    let (mut tangent, mut curve, mut failures) = (0usize, 0usize, 0usize);
    let (mut tangent_files, mut curve_files) = (0usize, 0usize);
    for path in &files {
        let Some(name) = path.file_name().and_then(|n| n.to_str()) else { continue };
        let mut reader = match DwgReader::from_file(path) {
            Ok(r) => r,
            Err(e) => {
                eprintln!("FAIL {name}: open: {e}");
                failures += 1;
                continue;
            }
        };
        let doc = match reader.read() {
            Ok(d) => d,
            Err(e) => {
                eprintln!("FAIL {name}: parse: {e}");
                failures += 1;
                continue;
            }
        };
        // The alignments by handle, for the label-to-element join.
        let mut alignments = std::collections::BTreeMap::new();
        for e in doc.entities() {
            let EntityType::Extended(x) = e else { continue };
            let ExtendedEntityData::Arch(a) = &x.data else { continue };
            if a.dxf_name == "AECC_ALIGNMENT" {
                alignments.insert(x.common.handle.value(), a.alignment_elements().unwrap_or_default());
            }
        }
        let mut file_tangent = 0usize;
        let mut file_curve = 0usize;
        for e in doc.entities() {
            let EntityType::Extended(x) = e else { continue };
            let ExtendedEntityData::Arch(a) = &x.data else { continue };
            let is_tangent = a.dxf_name == "AECC_ALIGNMENT_TANGENT_LABEL";
            let is_curve = a.dxf_name == "AECC_ALIGNMENT_CURVE_LABEL";
            if !is_tangent && !is_curve {
                continue;
            }
            let at = |what: &str| {
                panic!("{name} {} {:#x}: {what}", a.dxf_name, x.common.handle.value());
            };
            if a.civil_kind() != Some(CivilKind::Label) {
                at("not a registered Label class");
            }
            // The whole record decodes losslessly and re-encodes bit for
            // bit at its recorded position.
            let Some((record, start, end)) = a.label_group_record_at() else {
                at("the grammar does not map the record");
                unreachable!("at panics");
            };
            bit_exact(name, a.dxf_name.as_str(), x.common.handle.value(), &record, a, start, end);
            // The settings carry the class's two label-set keys.
            let setting_keys: Vec<u32> = record.settings.keys.iter().map(|(k, _)| *k).collect();
            let want = if is_tangent { TANGENT_SETTING_KEYS } else { CURVE_SETTING_KEYS };
            if setting_keys != want {
                at(&format!("settings keys {setting_keys:X?} are not {want:X?}"));
            }
            // Each label names an element of the parent alignment of the
            // right kind, at a fraction of the element in [0, 1].
            let labels = a.label_element_labels();
            if labels.len() != record.labels.len() {
                at("not every label names an element");
            }
            let elements = parent_elements(&alignments, a).unwrap_or_default();
            for l in &labels {
                if !(0.0..=1.0).contains(&l.ratio) {
                    at(&format!("anchor ratio {} out of [0, 1]", l.ratio));
                }
                let Some(element) = elements.iter().find(|e| i32::from(e.id) == l.index) else {
                    at(&format!("names element {} the parent alignment does not have", l.index));
                    unreachable!("at panics");
                };
                let line = element_is_line(&element.kind);
                if line != is_tangent {
                    at(&format!(
                        "element {} is {} but the label is {}",
                        l.index,
                        if line { "a line" } else { "an arc" },
                        a.dxf_name
                    ));
                }
            }
            // The record's own keys: exactly the three the corpus form
            // carries, the third always -1.
            for l in &record.labels {
                let mut keys: Vec<u32> = l.node.keys.iter().map(|(k, _)| *k).collect();
                keys.sort_unstable();
                if keys != [ELEMENT_INDEX, MINUS_ONE, ELEMENT_RATIO] {
                    at(&format!("label keys {keys:X?} are not the corpus form"));
                }
                if !matches!(
                    l.node.keys.iter().find(|(k, _)| *k == MINUS_ONE),
                    Some((_, KeyValue::Long(-1)))
                ) {
                    at("the third key is not -1");
                }
            }
            if is_tangent {
                tangent += 1;
                file_tangent += 1;
            } else {
                curve += 1;
                file_curve += 1;
            }
        }
        if file_tangent > 0 {
            tangent_files += 1;
        }
        if file_curve > 0 {
            curve_files += 1;
        }
    }
    assert_eq!(tangent, 71, "71 tangent labels expected (14 files)");
    assert_eq!(curve, 32, "32 curve labels expected (8 files)");
    assert_eq!(tangent_files, 14, "14 tangent carrier files expected");
    assert_eq!(curve_files, 8, "8 curve carrier files expected");
    assert_eq!(failures, 0, "every corpus file must open and parse");
    println!("swept: tangent {tangent} in {tangent_files} files, curve {curve} in {curve_files} files, failures {failures}");
}

/// The record's re-encoding must match its class body bit for bit.
fn bit_exact(
    file: &str,
    dxf: &str,
    handle: u64,
    record: &LabelGroupRecord,
    a: &acadrust::classes::arch::ArchEntityData,
    start: usize,
    end: usize,
) {
    let out = record.encoded();
    let raw = a.raw_dwg_data.as_deref().expect("raw class body");
    let nbits = end - start;
    assert!(out.len() * 8 >= nbits, "{file} {dxf} {handle:#x}: re-encode too short");
    for i in 0..nbits {
        let got = (out[i / 8] >> (7 - (i % 8))) & 1;
        let at = start + i;
        let want = (raw[at / 8] >> (7 - (at % 8))) & 1;
        assert_eq!(got, want, "{file} {dxf} {handle:#x}: bit {i} differs");
    }
}

/// The elements of the alignment the record references (its typed
/// handles naming one); `None` when none does.
fn parent_elements(
    alignments: &std::collections::BTreeMap<u64, Vec<acadrust::classes::civil::AlignmentElement>>,
    a: &acadrust::classes::arch::ArchEntityData,
) -> Option<Vec<acadrust::classes::civil::AlignmentElement>> {
    a.typed_handles()
        .iter()
        .find_map(|(h, _)| alignments.get(h).cloned())
}

/// Whether an element kind is one of the line kinds (everything else
/// curves or spirals).
fn element_is_line(kind: &acadrust::classes::civil::AlignmentElementKind) -> bool {
    use acadrust::classes::civil::AlignmentElementKind as K;
    matches!(
        kind,
        K::FixedLine { .. }
            | K::FloatingLine { .. }
            | K::FloatingLineOnNext { .. }
            | K::FreeLine
            | K::FloatingLineFrom { .. }
    )
}
