//! The vendor sweep of the station elevation labels: every
//! `AECC_STATION_ELEVATION_LABEL` (`AeccDbStaElevLabel`) record of the
//! AutoCAD 2026 sample drawings decodes through the shared label
//! grammar (`ToolsetEntity::label_group_record_at` — the class is a
//! registered `CivilKind::Label`, no reader of its own) and re-encodes
//! bit for bit.
//!
//! Oracle: `DE_Tiefbau 2026.DWG` — 3 records (handles `0x1A462`,
//! `0x1A46A`, `0x1A46B`), the only sample drawings that carry the
//! class. Runs when `ACADRUST_VENDOR_SAMPLE_DIR` is set (the vendor
//! `samples/` folder; the drawings are never committed).
#![cfg(feature = "civil")]

use acadrust::classes::aec::civil::{CivilKind, KeyValue};
use acadrust::entities::{EntityType, ExtendedEntityData};
use acadrust::DwgReader;

#[test]
fn vendor_station_elevation_labels_decode() {
    let Some(dir) = std::env::var_os("ACADRUST_VENDOR_SAMPLE_DIR") else {
        println!("ACADRUST_VENDOR_SAMPLE_DIR not set — nothing to sweep");
        return;
    };
    let mut files: Vec<_> = std::fs::read_dir(&dir)
        .expect("vendor directory")
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| p.is_file() && p.extension().is_some_and(|x| x == "DWG" || x == "dwg"))
        .collect();
    files.sort();
    let mut total = 0usize;
    let mut tiefbau = 0usize;
    for path in &files {
        let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        let mut reader = DwgReader::from_file(path).expect("vendor drawing opens");
        let doc = reader.read().expect("vendor drawing parses");
        for e in doc.entities() {
            let EntityType::Extended(x) = e else { continue };
            let ExtendedEntityData::Civil(a) = &x.data else {
                continue;
            };
            if a.dxf_name != "AECC_STATION_ELEVATION_LABEL" {
                continue;
            }
            assert_eq!(
                a.civil_kind(),
                Some(CivilKind::Label),
                "{name}: registered Label class"
            );
            let Some((record, start, end)) = a.label_group_record_at() else {
                panic!(
                    "{name} {:#x}: record does not decode",
                    x.common.handle.value()
                );
            };
            // The header: the class's own short tag, the plain 2-bit
            // form (no form byte), the shared class word.
            assert_eq!(record.bits, 0b10, "{name}: the plain 2-bit header form");
            assert_eq!(record.tag, 0x0012, "{name}: the class's tag");
            assert_eq!(record.word, 0x00FF_FFFF, "{name}: the header long");
            assert_eq!(
                record.class_word, 0x1002_5F04,
                "{name}: the shared class word"
            );
            assert_eq!(record.form_byte, None, "{name}: no form byte");
            assert!(!record.close, "{name}: the close bit is false");
            // One label per record; its two keys are the station and
            // the elevation it names.
            assert_eq!(record.labels.len(), 1, "{name}: one label");
            let label = &record.labels[0];
            let keys = &label.node.keys;
            assert_eq!(keys.len(), 2, "{name}: two keys");
            assert_eq!(keys[0].0, 0x0201_8007, "{name}: the station key");
            assert!(
                matches!(keys[0].1, KeyValue::Double(_)),
                "{name}: the station is a double"
            );
            assert_eq!(keys[1].0, 0x0200_D020, "{name}: the elevation key");
            assert!(
                matches!(keys[1].1, KeyValue::Double(_)),
                "{name}: the elevation is a double"
            );
            assert!(label.node.nested.is_empty(), "{name}: no nested labels");
            assert_eq!(label.overrides.len(), 1, "{name}: one override");
            // The settings and the 135-bit residual (anchor position,
            // trailing bits, close).
            assert_eq!(record.settings.keys, vec![(0x0F00_B41A, KeyValue::None)]);
            assert_eq!(record.settings.words, (77, 1));
            assert_eq!(record.settings.doubles, [0.0, 0.0, 0.025, 0.05]);
            assert_eq!(record.settings.stagger, 0);
            assert_eq!(record.residual_bits, 135, "{name}: the residual");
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
            // The anchor reads (the drawing position, from the residual).
            assert!(a.label_anchor().is_some(), "{name}: the anchor reads");
            total += 1;
            if name == "DE_Tiefbau 2026.DWG" {
                tiefbau += 1;
            } else {
                panic!("unexpected drawing {name} carries the class");
            }
        }
    }
    assert_eq!(total, 3, "3 station elevation label records expected");
    assert_eq!(tiefbau, 3, "all three in DE_Tiefbau 2026.DWG");
    println!("swept: {total} station elevation records, all re-encoded bit for bit");
}
