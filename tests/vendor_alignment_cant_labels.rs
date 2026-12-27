//! The vendor sweep of the alignment cant label groups: every
//! `AECC_ALIGNMENT_CANT_LABEL_GROUP` (`AeccDbAlignmentCantLabeling`)
//! record of the AutoCAD 2026 sample drawings decodes through the
//! shared label grammar and re-encodes bit for bit. The class entered
//! the entity registry this leg.
//!
//! Oracle: `DE_Gleisplanung_2026.dwg` — 2 records (`0x202B671`,
//! `0x202BD32`), 10 labels each (the cant critical points of one
//! alignment each). Runs when `ACADRUST_VENDOR_SAMPLE_DIR` is set (the
//! vendor `samples/` folder; the drawings are never committed).
#![cfg(feature = "civil")]

use acadrust::classes::aec::civil::{cpp_class_name, CivilKind, KeyValue};
use acadrust::entities::{EntityType, ExtendedEntityData};
use acadrust::DwgReader;

/// The node ids every cant label carries (same six numbers in every
/// label of both records).
const NODE_IDS: [u32; 6] = [
    16_781_349, 16_831_825, 16_831_857, 33_609_245, 50_335_808, 67_163_503,
];

#[test]
fn vendor_alignment_cant_labels_decode() {
    let Some(dir) = std::env::var_os("ACADRUST_VENDOR_SAMPLE_DIR") else {
        println!("ACADRUST_VENDOR_SAMPLE_DIR not set — nothing to sweep");
        return;
    };
    let path = std::path::PathBuf::from(dir).join("DE_Gleisplanung_2026.dwg");
    let mut reader = DwgReader::from_file(&path).expect("vendor drawing opens");
    let doc = reader.read().expect("vendor drawing parses");
    let mut handles: Vec<u64> = Vec::new();
    for e in doc.entities() {
        let EntityType::Extended(x) = e else { continue };
        let ExtendedEntityData::Civil(a) = &x.data else {
            continue;
        };
        if a.dxf_name != "AECC_ALIGNMENT_CANT_LABEL_GROUP" {
            continue;
        }
        let handle = x.common.handle.value();
        assert_eq!(
            a.civil_kind(),
            Some(CivilKind::Label),
            "{handle:#x}: registered Label class"
        );
        assert_eq!(
            cpp_class_name(&a.dxf_name),
            Some("AeccDbAlignmentCantLabeling"),
            "{handle:#x}: wrong C++ class name"
        );
        let Some((record, start, end)) = a.label_group_record_at() else {
            panic!("{handle:#x}: record does not decode");
        };
        // The header: the class's own short tag, the plain 2-bit form,
        // the shared class word.
        assert_eq!(
            record.bits, 0b10,
            "{handle:#x}: the plain 2-bit header form"
        );
        assert_eq!(record.tag, 0x0012, "{handle:#x}: the class's tag");
        assert_eq!(record.word, 0x00FF_FFFF, "{handle:#x}: the header long");
        assert_eq!(
            record.class_word, 0x1002_5F04,
            "{handle:#x}: the shared class word"
        );
        assert_eq!(record.form_byte, None, "{handle:#x}: no form byte");
        assert!(!record.close, "{handle:#x}: the close bit is false");
        // Ten labels: the cant critical points. Every label opens with
        // a None-valued key and ends with a Long(0); the label ids and
        // the node heads are the same in every label.
        assert_eq!(record.labels.len(), 10, "{handle:#x}: ten cant labels");
        let mut nested_free = 0usize;
        let mut overrides = 0usize;
        for (li, l) in record.labels.iter().enumerate() {
            assert_eq!(
                l.node.head,
                (0, 1, 4100),
                "{handle:#x} label[{li}]: the node head"
            );
            assert_eq!(
                l.node.ids, NODE_IDS,
                "{handle:#x} label[{li}]: the node ids"
            );
            assert!(
                l.node.nested.is_empty() || l.node.nested.len() == 2,
                "{handle:#x} label[{li}]: no or two nested labels"
            );
            if l.node.nested.is_empty() {
                nested_free += 1;
            }
            overrides += l.overrides.len();
            let ids: Vec<u32> = l.node.keys.iter().map(|(k, _)| *k).collect();
            assert_eq!(
                ids.first(),
                Some(&0x0400_D56F),
                "{handle:#x} label[{li}]: opens with the None key"
            );
            assert!(
                matches!(l.node.keys[0].1, KeyValue::None),
                "{handle:#x} label[{li}]: the None key"
            );
            assert_eq!(
                ids.last(),
                Some(&0x0100_D571),
                "{handle:#x} label[{li}]: ends with the Long key"
            );
            assert!(
                matches!(l.node.keys.last(), Some((_, KeyValue::Long(0)))),
                "{handle:#x} label[{li}]: Long(0)"
            );
            let mid: Vec<u32> = ids[1..ids.len() - 1].to_vec();
            assert!(
                mid.contains(&0x0100_D551),
                "{handle:#x} label[{li}]: the label kind key"
            );
            assert!(
                mid.contains(&0x0100_1025),
                "{handle:#x} label[{li}]: the label index key"
            );
            assert!(
                mid.contains(&0x0200_D61D),
                "{handle:#x} label[{li}]: the double key"
            );
            let kind = l
                .node
                .keys
                .iter()
                .find(|(k, _)| *k == 0x0100_D551)
                .map(|(_, v)| match v {
                    KeyValue::Long(n) => *n,
                    _ => i32::MAX,
                })
                .unwrap_or(i32::MAX);
            assert!(
                [0, 14, 15, 16, 17].contains(&kind),
                "{handle:#x} label[{li}]: the kind is {kind}"
            );
            let index = l
                .node
                .keys
                .iter()
                .find(|(k, _)| *k == 0x0100_1025)
                .map(|(_, v)| match v {
                    KeyValue::Long(n) => *n,
                    _ => i32::MAX,
                })
                .unwrap_or(i32::MAX);
            assert!(
                [1, 2, 3].contains(&index),
                "{handle:#x} label[{li}]: the index is {index}"
            );
        }
        assert_eq!(
            nested_free, 2,
            "{handle:#x}: two plain labels (the run's ends)"
        );
        assert!(overrides <= 1, "{handle:#x}: at most one dragged label");
        // The settings and the 255-bit residual.
        assert_eq!(record.settings.keys, vec![(0x0F00_B602, KeyValue::None)]);
        assert_eq!(record.settings.words, (69, 1));
        assert_eq!(record.settings.doubles, [0.0, 0.0, 0.025, 0.05]);
        assert_eq!(record.settings.stagger, 0);
        assert_eq!(record.residual_bits, 255, "{handle:#x}: the residual");
        assert!(a.label_anchor().is_none(), "{handle:#x}: no anchor");
        // The re-encode must match the class body bit for bit.
        let out = record.encoded();
        let raw = a.raw_dwg_data.as_deref().expect("raw class body");
        for i in 0..(end - start) {
            let got = (out[i / 8] >> (7 - (i % 8))) & 1;
            let at = start + i;
            let want = (raw[at / 8] >> (7 - (at % 8))) & 1;
            assert_eq!(got, want, "{handle:#x}: re-encode differs at body bit {i}");
        }
        handles.push(handle);
    }
    handles.sort();
    assert_eq!(handles, vec![0x202B671, 0x202BD32], "the two cant records");
    println!("swept: 2 cant label group records, 10 labels each, all re-encoded bit for bit");
}
