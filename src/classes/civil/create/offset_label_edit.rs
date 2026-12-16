//! The offset elevation label's delete writer — the application's
//! deletion of an EXISTING `AECC_OFFSET_ELEVATION_LABEL` (the
//! `AeccDbOffsetElevationLabel`): the label's own `Erase`.
//!
//! The captured application form (the appcheck8-probe lane's oel
//! series, stages `P3_oel_3.dwg` → `P4_oel_4.dwg`, Civil 3D 2027): the
//! user's delete of offset elevation label `0x1F6C` (a 905-byte
//! record) removes the label's record and nothing that names it — the
//! section view's remaining offset elevation label `0x1F6D` carries
//! byte-identical, the offset-elevation-label census falls twelve to
//! eleven, and the `*Model_Space` block's entity count falls 674 → 673.
//!
//! What the capture does NOT show, and the writer therefore does not
//! claim: any repair naming the erased label back (the section view's
//! record carries without one, the depth label's rule), and the
//! application save's own churn — each save re-writes same-length
//! objects' contents and prunes a rolling set of objects (an
//! `AECC_CLASS_NODE`, an `AECC_USER_DEFINED_ATTRIBUTE_CLASSIFICATION`
//! and two `XRecord`s). That churn is the save's doing, not the
//! deletion's; this writer removes the label, it does not attempt it.

use crate::entities::{EntityType, ExtendedEntityData};
use crate::error::DxfError;
use crate::types::Handle;
use crate::CadDocument;

use super::support::invalid;

/// The class's dxf name.
const DXF: &str = "AECC_OFFSET_ELEVATION_LABEL";

/// Whether `handle` names an offset elevation label whose record this
/// crate reads and re-encodes bit for bit (all-or-nothing, the depth
/// label's rule).
fn qualify(doc: &CadDocument, handle: Handle) -> Result<(), DxfError> {
    let Some(EntityType::Extended(x)) = doc.get_entity(handle) else {
        return Err(invalid("the offset elevation label was not found"));
    };
    let ExtendedEntityData::Arch(a) = &x.data else {
        return Err(invalid("the record is not an offset elevation label"));
    };
    if a.dxf_name != DXF {
        return Err(invalid("the record is not an offset elevation label"));
    }
    let data = a.raw_dwg_data.clone().unwrap_or_default();
    let Some((record, start, end)) = a.label_group_record_at() else {
        return Err(invalid(
            "the offset elevation label's record is not one this crate reads",
        ));
    };
    let out = record.encoded();
    let reencodes = out.len() * 8 >= end - start
        && (0..(end - start)).all(|i| {
            let at = start + i;
            (out[i / 8] >> (7 - (i % 8))) & 1 == (data[at / 8] >> (7 - (at % 8))) & 1
        });
    if !reencodes {
        return Err(invalid(
            "the offset elevation label's record does not re-encode bit for bit",
        ));
    }
    if a.offset_elevation_label().is_none() {
        return Err(invalid(
            "the offset elevation label's record is not one this crate reads",
        ));
    }
    Ok(())
}

/// Removes an existing offset elevation label (`label`) from the
/// drawing — the application's deletion of such a label (the label's
/// own `Erase`). The capture (the appcheck8-probe lane's oel series,
/// stages `P3_oel_3.dwg` → `P4_oel_4.dwg`) shows what that leaves in
/// the file: the label's record disappears and the drawing carries
/// without it — the section view's remaining offset elevation label
/// carries byte-identical (no dangling reference: nothing names the
/// erased label back), and the label owns nothing (its removal through
/// the shared erase leaves every other handle in place), so the
/// offset-elevation-label census falls by one and the `*Model_Space`
/// block's entity count by one — no repair is written and no derived
/// record is removed. The application save's own churn around it (the
/// class-churn objects each save prunes and recreates at new handles,
/// and the same-length content re-writes) is the save's doing, not the
/// deletion's.
///
/// The record is qualified first (all-or-nothing): it must be an
/// offset elevation label that decodes through the reader by its
/// fields and re-encodes bit for bit.
///
/// Refused, by name: a `label` that is not a civil record; a record of
/// another class; a record that is not one this crate reads or does
/// not re-encode bit for bit.
pub fn remove_offset_elevation_label(doc: &mut CadDocument, label: Handle) -> Result<(), DxfError> {
    qualify(doc, label)?;
    if doc.remove_entity(label).is_none() {
        return Err(invalid("the offset elevation label was not found"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::classes::civil::{
        ensure_civil, KeyValue, LabelGroupLabel, LabelGroupRecord, LabelGroupSettings, LabelNode,
        LabelOverride, LabelOverrideBlock, LabelProperty, LabelValue, OffsetElevationLabel,
    };
    use crate::entities::EntityCommon;
    use crate::io::dwg::{DwgReader, DwgWriter};
    use crate::types::DxfVersion;

    use super::super::support::{hard_pointer, put_entity, soft_pointer, Body};
    use super::super::super::offset_labels::{ELEVATION, OFFSET};

    /// A record of the reader's form (the corpus's shape, generic
    /// values — no capture bytes).
    fn offset_record() -> LabelGroupRecord {
        LabelGroupRecord {
            tag: 0b01_0010,
            tag_bits: None,
            guid: [0; 16],
            word: 0x00FF_FFFF,
            bits: 0b010,
            form_byte: None,
            class_word: 0x1002_5F04,
            labels: vec![LabelGroupLabel {
                node: LabelNode {
                    keys: vec![
                        (ELEVATION, KeyValue::Double(605.0)),
                        (OFFSET, KeyValue::Double(-25.0)),
                    ],
                    head: (0, 1, 1),
                    ids: vec![OFFSET, ELEVATION],
                    nested: Vec::new(),
                },
                overrides: vec![LabelOverride {
                    blocks: vec![LabelOverrideBlock {
                        words: (0, 0),
                        bits: 0,
                        rc: 8,
                        properties: vec![LabelProperty {
                            id: 28,
                            set: 3264,
                            value: LabelValue::Ref,
                        }],
                    }],
                }],
            }],
            settings: LabelGroupSettings {
                keys: vec![(0x0F00_B453, KeyValue::None)],
                words: (77, 1),
                doubles: [0.0, 0.0, 1.0 / 12.0, 1.0 / 6.0],
                stagger: 0,
            },
            residual: vec![0; 17],
            residual_bits: 135,
            close: false,
        }
    }

    /// A record of another form (the net labels' key word): the same
    /// class, not one this crate reads.
    fn unreadable_record() -> LabelGroupRecord {
        let mut r = offset_record();
        r.word = 0x0800_B174;
        r
    }

    /// A drawing with one crate-written offset elevation label whose
    /// record is `record`; returns the doc and the label's handle. The
    /// references name fresh handles (the eight slots the create
    /// writer and the capture's records carry).
    fn stage_with(record: &LabelGroupRecord) -> (CadDocument, Handle) {
        let mut doc = CadDocument::new();
        doc.version = DxfVersion::AC1032;
        ensure_civil(&mut doc).unwrap();
        let view = doc.allocate_handle().value();
        let collector = doc.allocate_handle().value();
        let style = doc.allocate_handle().value();
        let refs = vec![
            soft_pointer(0),
            soft_pointer(0),
            soft_pointer(view),
            hard_pointer(collector),
            hard_pointer(view),
            soft_pointer(0),
            hard_pointer(0),
            hard_pointer(style),
        ];
        let strings = std::iter::once("AeccImpOffsetElevLabel".to_owned())
            .chain(std::iter::repeat_n(String::new(), 4))
            .collect();
        let common = EntityCommon { handle: doc.allocate_handle(), ..EntityCommon::default() };
        let handle = common.handle;
        put_entity(&mut doc, DXF, common, |w| {
            crate::classes::civil::labels::write_record(w, record);
        }, Body { refs, strings })
        .unwrap();
        (doc, handle)
    }

    fn stage() -> (CadDocument, Handle) {
        stage_with(&offset_record())
    }

    /// A drawing written to a file and read back.
    fn roundtrip(doc: &CadDocument, tag: &str) -> CadDocument {
        let path = std::env::temp_dir().join(format!("rt_offset_edit_{tag}_{}.dwg", std::process::id()));
        DwgWriter::write_to_file(&path, doc).unwrap();
        let back = DwgReader::from_file(&path).unwrap().read().unwrap();
        std::fs::remove_file(&path).unwrap();
        back
    }

    fn typed(doc: &CadDocument, h: Handle) -> Option<OffsetElevationLabel> {
        match doc.get_entity(h) {
            Some(EntityType::Extended(x)) => match &x.data {
                ExtendedEntityData::Arch(a) => a.offset_elevation_label(),
                _ => None,
            },
            _ => None,
        }
    }

    #[test]
    fn the_removal_leaves_nothing_behind() {
        let (mut doc, h) = stage();
        let entities_before = doc.entities().count();
        remove_offset_elevation_label(&mut doc, h).unwrap();
        assert_eq!(doc.entities().count(), entities_before - 1, "the label's record is gone and nothing else");
        assert_eq!(typed(&doc, h), None);
        // the removal of a removed label is refused by name
        let r = remove_offset_elevation_label(&mut doc, h);
        assert!(matches!(r, Err(e) if e.to_string().contains("was not found")));
        let back = roundtrip(&doc, "remove");
        assert_eq!(typed(&back, h), None, "the removal re-reads");
    }

    #[test]
    fn refusals_are_named() {
        // a handle that is not in the drawing
        let (mut doc, _h) = stage();
        let r = remove_offset_elevation_label(&mut doc, Handle::new(0xDEAD));
        assert!(matches!(r, Err(e) if e.to_string().contains("was not found")));
        // a record of the class that the reader does not read
        let (mut doc2, h2) = stage_with(&unreadable_record());
        let r = remove_offset_elevation_label(&mut doc2, h2);
        assert!(matches!(r, Err(e) if e.to_string().contains("not one this crate reads")));
    }
}
