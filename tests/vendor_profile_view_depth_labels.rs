//! The vendor sweep of the profile view depth labels: every
//! `AECC_PROFILE_VIEW_DEPTH_LABEL` (`AeccDbProfileViewDepthLabel`)
//! record of the AutoCAD 2026 sample drawings decodes through the
//! shared label grammar and re-encodes bit for bit. The class entered
//! the entity registry this leg (it was unlisted before — every other
//! label class of these drawings was already registered).
//!
//! Oracle: `DE_Tiefbau 2026.DWG` (3 records), `DE_Druckleitung 2026.DWG`
//! (1), `RE2012/` four drawings (11, 11, 5, 5) — 36 records. Runs when
//! `ACADRUST_VENDOR_SAMPLE_DIR` is set (the vendor `samples/` folder;
//! the drawings are never committed).
#![cfg(feature = "civil")]

use acadrust::classes::aec::civil::{cpp_class_name, CivilKind, KeyValue};
use acadrust::entities::{EntityType, ExtendedEntityData};
use acadrust::DwgReader;

/// The class's records in one drawing, decoded + re-encoded bit for
/// bit; panics on any shape this crate does not map.
fn sweep(path: &std::path::Path, name: &str, expected: usize) -> usize {
    let mut reader = DwgReader::from_file(path).expect("vendor drawing opens");
    let doc = reader.read().expect("vendor drawing parses");
    let mut count = 0usize;
    for e in doc.entities() {
        let EntityType::Extended(x) = e else { continue };
        let ExtendedEntityData::Civil(a) = &x.data else {
            continue;
        };
        if a.dxf_name != "AECC_PROFILE_VIEW_DEPTH_LABEL" {
            continue;
        }
        assert_eq!(
            a.civil_kind(),
            Some(CivilKind::Label),
            "{name}: registered Label class"
        );
        assert_eq!(
            cpp_class_name(&a.dxf_name),
            Some("AeccDbProfileViewDepthLabel"),
            "{name}: wrong C++ class name"
        );
        let Some((record, start, end)) = a.label_group_record_at() else {
            panic!(
                "{name} {:#x}: record does not decode",
                x.common.handle.value()
            );
        };
        // The header: the class's own short tag, the 3-bit form (no
        // form byte), the shared class word.
        assert_eq!(record.bits, 0b110, "{name}: the 3-bit header form");
        assert_eq!(record.tag, 0x0012, "{name}: the class's tag");
        assert_eq!(record.word, 0x00FF_FFFF, "{name}: the header long");
        assert_eq!(
            record.class_word, 0x1002_5F04,
            "{name}: the shared class word"
        );
        assert_eq!(record.form_byte, None, "{name}: no form byte");
        assert!(!record.close, "{name}: the close bit is false");
        // One label per record; its four keys name the depth and the
        // station at both ends.
        assert_eq!(record.labels.len(), 1, "{name}: one label");
        let label = &record.labels[0];
        assert!(label.node.nested.is_empty(), "{name}: no nested labels");
        assert_eq!(label.overrides.len(), 1, "{name}: one override");
        let ids: Vec<u32> = label.node.keys.iter().map(|(k, _)| *k).collect();
        assert_eq!(
            ids,
            vec![0x0201_8011, 0x0201_8010, 0x0201_8012, 0x0201_800F],
            "{name}: the four keys"
        );
        assert!(
            label
                .node
                .keys
                .iter()
                .all(|(_, v)| matches!(v, KeyValue::Double(_))),
            "{name}: all four keys are doubles"
        );
        // The settings; the residual carries the rest (135 bits, or
        // 199 in DE_Tiefbau's three records).
        assert_eq!(record.settings.keys, vec![(0x0F00_B41B, KeyValue::None)]);
        assert_eq!(record.settings.words, (124, 1));
        assert_eq!(record.settings.doubles, [0.0, 0.0, 0.025, 0.05]);
        assert_eq!(record.settings.stagger, 0);
        assert!(
            record.residual_bits == 135 || record.residual_bits == 199,
            "{name}: the residual"
        );
        // The anchor reader does not apply to this class.
        assert!(a.label_anchor().is_none(), "{name}: no anchor");
        // The re-encode must match the class body bit for bit.
        let out = record.encoded();
        let raw = a.raw_dwg_data.as_deref().expect("raw class body");
        for i in 0..(end - start) {
            let got = (out[i / 8] >> (7 - (i % 8))) & 1;
            let at = start + i;
            let want = (raw[at / 8] >> (7 - (at % 8))) & 1;
            assert_eq!(
                got,
                want,
                "{name} handle {:#x}: re-encode differs at body bit {i}",
                x.common.handle.value()
            );
        }
        count += 1;
    }
    assert_eq!(count, expected, "{name}: record count");
    count
}

#[test]
fn vendor_profile_view_depth_labels_decode() {
    let Some(dir) = std::env::var_os("ACADRUST_VENDOR_SAMPLE_DIR") else {
        println!("ACADRUST_VENDOR_SAMPLE_DIR not set — nothing to sweep");
        return;
    };
    let dir = std::path::PathBuf::from(dir);
    let mut total = sweep(&dir.join("DE_Tiefbau 2026.DWG"), "DE_Tiefbau 2026.DWG", 3);
    total += sweep(
        &dir.join("DE_Druckleitung 2026.DWG"),
        "DE_Druckleitung 2026.DWG",
        1,
    );
    let re2012 = dir.join("RE2012");
    let mut re: Vec<_> = std::fs::read_dir(&re2012)
        .expect("RE2012 directory")
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| p.is_file())
        .collect();
    re.sort();
    assert_eq!(re.len(), 4, "the four RE2012 drawings");
    for p in &re {
        let name = p.file_name().and_then(|n| n.to_str()).expect("file name");
        let want = match name {
            "DE_RE2012_Feststellungsentwurf_1000-500_2026.DWG" => 11,
            "DE_RE2012_Vorentwurf_5000_2026.dwg" => 11,
            "DE_RE2012_Voruntersuchung_10000_2026.dwg" => 5,
            "DE_RE2012_Übersichtskarte_100000-Voruntersuchung_25000_2026.dwg" => 5,
            other => panic!("unexpected RE2012 drawing {other}"),
        };
        total += sweep(p, name, want);
    }
    assert_eq!(total, 36, "36 profile view depth label records expected");
    println!("swept: {total} profile view depth records, all re-encoded bit for bit");
}
