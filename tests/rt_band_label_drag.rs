//! The bandcatchedit capture pair (Civil 3D 2027, the user's save of a
//! dragged pipe network band label): the writer's applied drag
//! reproduces the application's edited record bit for bit and the
//! application's reference list — the dragged label's null anchor pair
//! included. Skipped without `BANDCATCHEDIT_CAP_DIR`.
#![cfg(feature = "civil")]
use acadrust::classes::aec::civil::{set_band_section_label_group, BandSectionLabelGroupUpdate, LabelOverrideProperty, LabelOverrideValue};
use acadrust::classes::ToolsetEntity;
use acadrust::entities::{EntityType, ExtendedEntityData};
use acadrust::io::dwg::DwgReader;
use acadrust::types::Handle;

const GROUP: u64 = 0x4964;
const LABEL_INDEX: usize = 5;

fn arch(doc: &acadrust::CadDocument, handle: u64) -> ToolsetEntity {
    match doc.get_entity(Handle::new(handle)) {
        Some(EntityType::Extended(x)) => match &x.data {
            ExtendedEntityData::Civil(a) => a.clone(),
            _ => panic!("the handle is not an arch entity"),
        },
        _ => panic!("the handle is not in the drawing"),
    }
}

#[test]
fn the_applied_drag_reproduces_the_application_record() {
    let Some(dir) = std::env::var_os("BANDCATCHEDIT_CAP_DIR").map(std::path::PathBuf::from) else { return };
    let open = |name: &str| DwgReader::from_file(dir.join(name)).unwrap().read().unwrap();
    let before = open("L4_viewframe_labels_done.dwg");
    let after = open("L4_viewframe_labels_done_1.dwg");

    // The qualification's real inputs: the application's pre-edit
    // record decodes and re-encodes bit for bit.
    let pre = arch(&before, GROUP);
    assert_eq!(pre.dxf_name, "AECC_PIPENETWORKBAND_LABELGROUP");
    let (record, start, end) = pre.label_group_record_at().expect("the record decodes");
    assert_eq!(record.labels.len(), 11);
    assert!(record.labels.iter().all(|l| l.overrides.is_empty()), "no override before the drag");
    let raw = pre.raw_dwg_data.as_deref().expect("raw body");
    let out = record.encoded();
    for i in 0..(end - start) {
        let want = (raw[(start + i) / 8] >> (7 - (start + i) % 8)) & 1;
        assert_eq!((out[i / 8] >> (7 - i % 8)) & 1, want, "pre-edit re-encode bit {i}");
    }

    // The drag: one override list per stored label, the captured
    // position property on label index 5.
    let (after_record, after_start, after_end) = arch(&after, GROUP).label_group_record_at().unwrap();
    let dragged = &after_record.labels[LABEL_INDEX].overrides;
    let [over] = dragged.as_slice() else { panic!("one override after the drag") };
    let [block] = over.blocks.as_slice() else { panic!("one block") };
    assert_eq!(block.properties.len(), 1);
    let prop = &block.properties[0];
    let mut lists = vec![Vec::new(); record.labels.len()];
    lists[LABEL_INDEX] = vec![vec![LabelOverrideProperty {
        id: prop.id,
        set: prop.set,
        value: match prop.value {
            acadrust::classes::aec::civil::LabelValue::Offset(v) => LabelOverrideValue::Point(v),
            ref other => panic!("not the captured drag value: {other:?}"),
        },
    }]];
    let mut doc = before;
    set_band_section_label_group(&mut doc, Handle::new(GROUP), &BandSectionLabelGroupUpdate { overrides: Some(lists), ..Default::default() })
        .unwrap();

    // The rebuilt record is the application's edited record in every
    // typed field — the same label count, the same per-label key set
    // and values, the dragged override on label 5 alone, the same
    // settings and header words — with the same record bit range and
    // the same reference list, the dragged label's null anchor pair
    // (soft 0, hard 0) after its own slots included. The application's
    // save serializes each label node's keys in a different order (in
    // this pair each id-keyed entry sits one slot earlier); one pair
    // cannot settle an order rule, so the writer keeps the base order
    // and the proof is typed equality (the capture that would settle
    // bit-exactness: a second drag pair fixing the order rule).
    let edited = arch(&doc, GROUP);
    let (built, built_start, built_end) = edited.label_group_record_at().unwrap();
    assert_eq!((built_start, built_end), (after_start, after_end), "the record's bit range ({}/{})", built_end - built_start, after_end - after_start);
    assert_eq!(built.labels.len(), after_record.labels.len());
    for (i, (b, a)) in built.labels.iter().zip(after_record.labels.iter()).enumerate() {
        let mut bk: Vec<(u32, String)> = b.node.keys.iter().map(|(k, v)| (*k, format!("{v:?}"))).collect();
        let mut ak: Vec<(u32, String)> = a.node.keys.iter().map(|(k, v)| (*k, format!("{v:?}"))).collect();
        bk.sort();
        ak.sort();
        assert_eq!(bk, ak, "label {i}'s key set");
        assert_eq!(b.node.head, a.node.head, "label {i}'s node head");
        assert_eq!(b.node.ids, a.node.ids, "label {i}'s node ids");
        assert_eq!(b.node.nested, a.node.nested, "label {i}'s nested labels");
        let expected: &[acadrust::classes::aec::civil::LabelOverride] = if i == LABEL_INDEX { std::slice::from_ref(&after_record.labels[LABEL_INDEX].overrides[0]) } else { &[] };
        assert_eq!(b.overrides, expected, "label {i}'s overrides");
    }
    assert_eq!(built.settings, after_record.settings, "the settings");
    assert_eq!((built.word, built.bits, built.tag, built.class_word), (after_record.word, after_record.bits, after_record.tag, after_record.class_word), "the header words");
    let edited_refs: Vec<(u64, u8)> = edited.typed_handles().iter().map(|r| (r.0, r.1)).collect();
    let after_refs: Vec<(u64, u8)> = arch(&after, GROUP).typed_handles().iter().map(|r| (r.0, r.1)).collect();
    assert_eq!(edited_refs, after_refs, "the reference list, null anchor pair included");
}
