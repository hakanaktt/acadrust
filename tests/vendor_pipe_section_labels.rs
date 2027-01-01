//! The vendor sweep of the pipe section labels: every
//! `AECC_PIPE_SECTION_LABEL` (`AeccDbPipeSectionLabel`) record of the
//! AutoCAD 2026 sample drawings decodes through the shared label
//! grammar and re-encodes bit for bit. The class entered the entity
//! registry this leg.
//!
//! Oracle: `DE_Kanal 2026.DWG` (12 records), `Kanalnetzänderung/`
//! (3), `Schachtskizzen/` (3) — 18 records, all of one shape. Runs
//! when `ACADRUST_VENDOR_SAMPLE_DIR` is set (the vendor `samples/`
//! folder; the drawings are never committed).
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
        if a.dxf_name != "AECC_PIPE_SECTION_LABEL" {
            continue;
        }
        assert_eq!(
            a.civil_kind(),
            Some(CivilKind::Label),
            "{name}: registered Label class"
        );
        assert_eq!(
            cpp_class_name(&a.dxf_name),
            Some("AeccDbPipeSectionLabel"),
            "{name}: wrong C++ class name"
        );
        let Some((record, start, end)) = a.label_group_record_at() else {
            panic!(
                "{name} {:#x}: record does not decode",
                x.common.handle.value()
            );
        };
        // The header: the class's own short tag, the plain 2-bit form,
        // the shared class word.
        assert_eq!(record.bits, 0b10, "{name}: the plain 2-bit header form");
        assert_eq!(record.tag, 0x0012, "{name}: the class's tag");
        assert_eq!(record.word, 0x00FF_FFFF, "{name}: the header long");
        assert_eq!(
            record.class_word, 0x1002_5F04,
            "{name}: the shared class word"
        );
        assert_eq!(record.form_byte, None, "{name}: no form byte");
        assert!(!record.close, "{name}: the close bit is false");
        // One label per record: five keys (2 bytes, 1 long, 1 vector,
        // 1 double), no nested labels, one override; the node ids are
        // the same five numbers in every record of every drawing.
        assert_eq!(record.labels.len(), 1, "{name}: one label");
        let label = &record.labels[0];
        assert!(label.node.nested.is_empty(), "{name}: no nested labels");
        assert_eq!(label.overrides.len(), 1, "{name}: one override");
        assert_eq!(label.node.head, (0, 1, 0x8000), "{name}: the node head");
        assert_eq!(
            label.node.ids,
            vec![
                16_781_349,
                33_558_566,
                150_999_125,
                436_211_811,
                436_211_812
            ],
            "{name}: the node ids"
        );
        let ids: Vec<u32> = label.node.keys.iter().map(|(k, _)| *k).collect();
        assert_eq!(
            ids,
            vec![
                0x1A00_1063,
                0x0100_1025,
                0x0900_1055,
                0x1A00_1064,
                0x0200_1026
            ],
            "{name}: the five keys"
        );
        assert!(
            matches!(label.node.keys[0].1, KeyValue::Byte(0)),
            "{name}: key 0"
        );
        assert!(
            matches!(label.node.keys[1].1, KeyValue::Long(0)),
            "{name}: key 1"
        );
        assert!(
            matches!(&label.node.keys[2].1, KeyValue::Vector(v) if *v == [0.0, 1.0, 0.0]),
            "{name}: key 2"
        );
        assert!(
            matches!(label.node.keys[3].1, KeyValue::Byte(0)),
            "{name}: key 3"
        );
        assert!(
            matches!(label.node.keys[4].1, KeyValue::Double(0.0)),
            "{name}: key 4"
        );
        // The settings and the 245-bit residual.
        assert_eq!(record.settings.keys, vec![(0x0F00_B45C, KeyValue::None)]);
        assert_eq!(record.settings.words, (77, 1));
        assert_eq!(record.settings.doubles, [0.0, 0.0, 0.025, 0.05]);
        assert_eq!(record.settings.stagger, 0);
        assert_eq!(record.residual_bits, 245, "{name}: the residual");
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
fn vendor_pipe_section_labels_decode() {
    let Some(dir) = std::env::var_os("ACADRUST_VENDOR_SAMPLE_DIR") else {
        println!("ACADRUST_VENDOR_SAMPLE_DIR not set — nothing to sweep");
        return;
    };
    let dir = std::path::PathBuf::from(dir);
    let mut total = sweep(&dir.join("DE_Kanal 2026.DWG"), "DE_Kanal 2026.DWG", 12);
    total += sweep(
        &dir.join("Kanalnetzänderung/DE_Kanalnetzänderung_2026.dwg"),
        "DE_Kanalnetzänderung_2026.dwg",
        3,
    );
    total += sweep(
        &dir.join("Schachtskizzen/DE_Schachtskizzen_2026.dwg"),
        "DE_Schachtskizzen_2026.dwg",
        3,
    );
    assert_eq!(total, 18, "18 pipe section label records expected");
    println!("swept: {total} pipe section records, all re-encoded bit for bit");
}
