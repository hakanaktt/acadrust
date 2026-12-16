//! The section view depth label's update and delete writers — the
//! application's edits of an EXISTING `AECC_SECTION_VIEW_DEPTH_LABEL`
//! (the `AeccDbSectionViewDepthLabel`): a label's drag and the label's
//! removal.
//!
//! The captured application forms (the userclicks4 lane's stages
//! L3_depth_1 → L3_depth_2 → L3_depth_3, Civil 3D 2027, edits on a copy
//! of the D013 tutorial corpus's Sections-Data-Band.dwg):
//!
//! * a drag restates the label's two offset/elevation point pairs in
//!   place — the stored keys (`0x0201D010`, `0x0201D00F`,
//!   `0x0201D011`, `0x0201D00E`, in that stored order) carry their
//!   values, all four doubles change together (the drag moves the
//!   measured span's both ends) — and the label's own override block
//!   carries a changed property double (the block's shape — words,
//!   bits, rc, the two properties — is unchanged); the record's
//!   references, settings, class run and texts carry, and NO anchor
//!   pair is added (the section view groups' own captured rule, the
//!   S_S5 precedent of #1302);
//! * the label's deletion (the label's own `Erase`) removes the
//!   label's record — and nothing else: no empty group (a depth label
//!   is a single-label entity, not a group), no dangling reference
//!   (nothing names the label back), no label-set entry (the section
//!   view's record carries byte-identical).
//!
//! What the capture does NOT show, and the writer therefore does not
//! claim: the meaning of the override block's first property double
//! (id 53, set `0x64`) — the update carries the label's override
//! blocks verbatim, it does not derive them; an edit that also moved
//! the settings, the class run or a reference (the application's saves
//! carry all three).

use super::support::{hard_pointer, invalid, put_entity, soft_pointer, Body};
use crate::classes::civil::{LabelGroupRecord, LabelOverride, SectionViewDepthLabel};
use crate::entities::{EntityCommon, EntityType, ExtendedEntityData};
use crate::error::DxfError;
use crate::types::Handle;
use crate::CadDocument;

use super::super::alignment::KeyValue;
use super::super::depth_labels::{ELEVATION_1, ELEVATION_2, OFFSET_1, OFFSET_2};

/// The class's dxf name.
const DXF: &str = "AECC_SECTION_VIEW_DEPTH_LABEL";

/// An update of an existing section view depth label — the captured
/// drag's fields. `None` carries a field.
#[derive(Debug, Clone, PartialEq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct SectionViewDepthLabelUpdate {
    /// The label's two measured points: (first offset, first
    /// elevation, second offset, second elevation) — the drag's
    /// restated pair values, all four together (the capture's drag
    /// moves both ends of the measured span).
    pub points: Option<(f64, f64, f64, f64)>,
    /// The label's override blocks, carried verbatim (the drag's
    /// changed property double rides in the block the record already
    /// has; its meaning is not on record).
    pub overrides: Option<Vec<LabelOverride>>,
}

/// What qualification returns: the record, the typed label, the
/// entity's common form, references and strings.
struct Qualified {
    record: LabelGroupRecord,
    typed: SectionViewDepthLabel,
    common: EntityCommon,
    refs: Vec<(u64, u8)>,
    strings: Vec<String>,
}

/// Whether `handle` names a depth label whose record this crate reads
/// and re-encodes bit for bit; on success returns the qualified form.
fn qualify(doc: &CadDocument, handle: Handle) -> Result<Qualified, DxfError> {
    let Some(EntityType::Extended(x)) = doc.get_entity(handle) else {
        return Err(invalid("the depth label was not found"));
    };
    let ExtendedEntityData::Arch(a) = &x.data else {
        return Err(invalid("the record is not a section view depth label"));
    };
    if a.dxf_name != DXF {
        return Err(invalid("the record is not a section view depth label"));
    }
    let data = a.raw_dwg_data.clone().unwrap_or_default();
    let Some((record, start, end)) = a.label_group_record_at() else {
        return Err(invalid("the depth label's record is not one this crate reads"));
    };
    let out = record.encoded();
    let reencodes = out.len() * 8 >= end - start
        && (0..(end - start)).all(|i| {
            let at = start + i;
            (out[i / 8] >> (7 - (i % 8))) & 1 == (data[at / 8] >> (7 - (at % 8))) & 1
        });
    if !reencodes {
        return Err(invalid("the depth label's record does not re-encode bit for bit"));
    }
    let Some(typed) = a.section_view_depth_label() else {
        return Err(invalid("the depth label's record is not one this crate reads"));
    };
    Ok(Qualified { record, typed, common: x.common.clone(), refs: a.typed_handles(), strings: a.decode().strings })
}

/// Rewrites an existing section view depth label (`label`) with
/// `update` — the application's edit of such a label: the drag that
/// restates the label's two measured points in place and carries the
/// label's override blocks (whose changed property double the update
/// supplies verbatim). The record's references, settings, class run,
/// texts, handle, owner and layer carry.
///
/// The record is qualified first: it must be a depth label that
/// decodes through the reader by its fields and re-encodes bit for
/// bit. After the write the label is read back through the reader and
/// compared with the update's expected form; on a mismatch the
/// original record is written back and the failure is named
/// (all-or-nothing, the #1163 follow-up's rule).
///
/// Refused, by name: a `label` that is not a civil record; a record of
/// another class; a record that is not one this crate reads or does
/// not re-encode bit for bit; a non-finite point in the update.
pub fn set_section_view_depth_label(doc: &mut CadDocument, label: Handle, update: &SectionViewDepthLabelUpdate) -> Result<(), DxfError> {
    let Qualified { record, typed, common, refs, strings } = qualify(doc, label)?;
    let mut new_record = record.clone();
    if let Some((offset_1, elevation_1, offset_2, elevation_2)) = update.points {
        if [offset_1, elevation_1, offset_2, elevation_2].iter().any(|d| !d.is_finite()) {
            return Err(invalid("the update's point is not finite"));
        }
        let points = [(OFFSET_1, offset_1), (ELEVATION_1, elevation_1), (OFFSET_2, offset_2), (ELEVATION_2, elevation_2)];
        for (key, value) in &mut new_record.labels[0].node.keys {
            let Some(point) = points.iter().find(|(k, _)| k == key).map(|(_, v)| *v) else {
                return Err(invalid("the label's node carries a key outside the class's own four"));
            };
            *value = KeyValue::Double(point);
        }
    }
    if let Some(overrides) = &update.overrides {
        new_record.labels[0].overrides = overrides.clone();
    }
    let mut expected = typed;
    if let Some((offset_1, elevation_1, offset_2, elevation_2)) = update.points {
        expected.offset_1 = offset_1;
        expected.elevation_1 = elevation_1;
        expected.offset_2 = offset_2;
        expected.elevation_2 = elevation_2;
    }
    if let Some(overrides) = &update.overrides {
        expected.overrides = overrides.clone();
    }
    let write = |doc: &mut CadDocument, record: &LabelGroupRecord| -> Result<(), DxfError> {
        let refs: Vec<_> = refs.iter().map(|r| if r.1 == 5 { hard_pointer(r.0) } else { soft_pointer(r.0) }).collect();
        let strings = strings.clone();
        let common = common.clone();
        put_entity(doc, DXF, common, |w| {
            super::super::labels::write_record(w, record);
        }, Body { refs, strings })?;
        Ok(())
    };
    write(doc, &new_record)?;
    // The reader reads the written label back; on a mismatch the
    // original record is restored and the failure is named.
    let read_back = match doc.get_entity(label) {
        Some(EntityType::Extended(x)) => match &x.data {
            ExtendedEntityData::Arch(a) => a.section_view_depth_label(),
            _ => None,
        },
        _ => None,
    };
    if read_back.as_ref() != Some(&expected) {
        write(doc, &record)?;
        return Err(invalid("the written depth label does not read back through the reader"));
    }
    Ok(())
}

/// Removes an existing section view depth label (`label`) from the
/// drawing — the application's deletion of such a label (the label's
/// own `Erase`). The capture (the userclicks4 lane's stage
/// L3_depth_2 → L3_depth_3, 2026-12-13) shows what that leaves in the
/// file: the label's record disappears and NOTHING else changes — no
/// empty group (a depth label is a single-label entity, not a group),
/// no dangling reference (nothing names the label back: the section
/// view's record and its collector style carry byte-identical), no
/// label-set entry — so no repair is written and no derived record is
/// removed.
///
/// The record is qualified first (all-or-nothing): it must be a depth
/// label that decodes through the reader by its fields and re-encodes
/// bit for bit.
///
/// Refused, by name: a `label` that is not a civil record; a record of
/// another class; a record that is not one this crate reads or does
/// not re-encode bit for bit.
pub fn remove_section_view_depth_label(doc: &mut CadDocument, label: Handle) -> Result<(), DxfError> {
    qualify(doc, label)?;
    if doc.remove_entity(label).is_none() {
        return Err(invalid("the depth label was not found"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::classes::civil::{
        ensure_civil, LabelGroupLabel, LabelGroupSettings, LabelNode, LabelOverrideBlock, LabelProperty, LabelValue,
    };
    use crate::io::dwg::{DwgReader, DwgWriter};
    use crate::types::{DxfVersion};

    use super::super::support::{hard_pointer, soft_pointer};

    /// A record of the reader's form (the corpus's shape, generic
    /// values — no capture bytes).
    fn depth_record() -> LabelGroupRecord {
        LabelGroupRecord {
            tag: 0b01_0010,
            tag_bits: None,
            guid: [0; 16],
            word: 0x00FF_FFFF,
            bits: 0b110,
            form_byte: None,
            class_word: 0x1002_5F04,
            labels: vec![LabelGroupLabel {
                node: LabelNode {
                    keys: vec![
                        (OFFSET_2, KeyValue::Double(140.0)),
                        (ELEVATION_1, KeyValue::Double(600.0)),
                        (ELEVATION_2, KeyValue::Double(610.0)),
                        (OFFSET_1, KeyValue::Double(80.0)),
                    ],
                    head: (0, 1, 0xA000),
                    ids: vec![OFFSET_1, ELEVATION_1, OFFSET_2, ELEVATION_2],
                    nested: Vec::new(),
                },
                overrides: vec![LabelOverride {
                    blocks: vec![LabelOverrideBlock {
                        words: (0, 0),
                        bits: 0,
                        rc: 0x10,
                        properties: vec![
                            LabelProperty { id: 53, set: 0x64, value: LabelValue::Double(0.0) },
                            LabelProperty { id: 51, set: 0x64, value: LabelValue::Long(1) },
                        ],
                    }],
                }],
            }],
            settings: LabelGroupSettings {
                keys: vec![(0x0F00_B454, KeyValue::None)],
                words: (124, 1),
                doubles: [0.0, 0.0, 1.0 / 12.0, 1.0 / 6.0],
                stagger: 0,
            },
            residual: vec![0; 17],
            residual_bits: 135,
            close: false,
        }
    }

    /// A drawing with one crate-written depth label; returns the doc
    /// and the label's handle. The references name fresh handles (the
    /// view's soft and hard slots and the collector's), which the
    /// writer carries.
    fn stage() -> (CadDocument, Handle) {
        let mut doc = CadDocument::new();
        doc.version = DxfVersion::AC1032;
        ensure_civil(&mut doc).unwrap();
        let view = doc.allocate_handle().value();
        let collector = doc.allocate_handle().value();
        let refs = vec![
            soft_pointer(0),
            soft_pointer(0),
            soft_pointer(view),
            hard_pointer(collector),
            hard_pointer(view),
            soft_pointer(0),
            hard_pointer(0),
        ];
        let strings = std::iter::once("AeccImpSectionViewDepthLabel".to_owned())
            .chain(std::iter::repeat_n(String::new(), 4))
            .collect();
        let common = EntityCommon { handle: doc.allocate_handle(), ..EntityCommon::default() };
        let handle = common.handle;
        let record = depth_record();
        put_entity(&mut doc, DXF, common, |w| {
            crate::classes::civil::labels::write_record(w, &record);
        }, Body { refs, strings }).unwrap();
        (doc, handle)
    }

    /// A drawing written to a file and read back.
    fn roundtrip(doc: &CadDocument, tag: &str) -> CadDocument {
        let path = std::env::temp_dir().join(format!("rt_depth_edit_{tag}_{}.dwg", std::process::id()));
        DwgWriter::write_to_file(&path, doc).unwrap();
        let back = DwgReader::from_file(&path).unwrap().read().unwrap();
        std::fs::remove_file(&path).unwrap();
        back
    }

    fn typed(doc: &CadDocument, h: Handle) -> Option<SectionViewDepthLabel> {
        match doc.get_entity(h) {
            Some(EntityType::Extended(x)) => match &x.data {
                ExtendedEntityData::Arch(a) => a.section_view_depth_label(),
                _ => None,
            },
            _ => None,
        }
    }

    /// The entity's raw record body, its record's bit span and the
    /// record's class-run bit count.
    fn raw_at(doc: &CadDocument, h: Handle) -> (Vec<u8>, usize, usize, usize) {
        match doc.get_entity(h) {
            Some(EntityType::Extended(x)) => match &x.data {
                ExtendedEntityData::Arch(a) => {
                    let (record, start, end) = a.label_group_record_at().expect("the record reads");
                    (a.raw_dwg_data.clone().unwrap(), start, end, record.residual_bits)
                }
                _ => panic!("the record is present"),
            },
            _ => panic!("the record is present"),
        }
    }

    #[test]
    fn the_drag_restates_the_points_and_carries_the_rest() {
        let (mut doc, h) = stage();
        let before = typed(&doc, h).unwrap();
        let refs_before = match doc.get_entity(h) {
            Some(EntityType::Extended(x)) => match &x.data {
                ExtendedEntityData::Arch(a) => a.typed_handles(),
                _ => panic!("the label is present"),
            },
            _ => panic!("the label is present"),
        };
        let update = SectionViewDepthLabelUpdate {
            points: Some((100.0, 620.0, 150.0, 640.0)),
            overrides: Some(vec![LabelOverride {
                blocks: vec![LabelOverrideBlock {
                    words: (0, 0),
                    bits: 0,
                    rc: 0x10,
                    properties: vec![
                        LabelProperty { id: 53, set: 0x64, value: LabelValue::Double(0.25) },
                        LabelProperty { id: 51, set: 0x64, value: LabelValue::Long(1) },
                    ],
                }],
            }]),
        };
        set_section_view_depth_label(&mut doc, h, &update).unwrap();
        let after = typed(&doc, h).unwrap();
        assert_eq!((after.offset_1, after.elevation_1, after.offset_2, after.elevation_2), (100.0, 620.0, 150.0, 640.0));
        assert_eq!(after.style_key, before.style_key, "the settings carry");
        assert_eq!(after.words, before.words, "the settings carry");
        assert_eq!(after.doubles, before.doubles, "the settings carry");
        assert_eq!(after.run_bits, before.run_bits, "the class run carries");
        assert_eq!(after.run, before.run, "the class run carries");
        assert_eq!(after.overrides[0].blocks[0].properties[0].value, LabelValue::Double(0.25), "the override's double is the update's");
        let refs_after = match doc.get_entity(h) {
            Some(EntityType::Extended(x)) => match &x.data {
                ExtendedEntityData::Arch(a) => a.typed_handles(),
                _ => panic!("the label is present"),
            },
            _ => panic!("the label is present"),
        };
        assert_eq!(refs_after, refs_before, "the references carry (no anchor pair is added)");
        // and the round trip holds the written form
        let back = roundtrip(&doc, "drag");
        assert_eq!(typed(&back, h), Some(after), "the written label re-reads");
    }

    #[test]
    fn a_none_update_carries_the_record() {
        let (mut doc, h) = stage();
        let before = typed(&doc, h).unwrap();
        set_section_view_depth_label(&mut doc, h, &SectionViewDepthLabelUpdate::default()).unwrap();
        assert_eq!(typed(&doc, h), Some(before), "an empty update changes nothing");
    }

    #[test]
    fn refusals_are_named() {
        let (mut doc, h) = stage();
        // a non-finite point
        let r = set_section_view_depth_label(&mut doc, h, &SectionViewDepthLabelUpdate {
            points: Some((0.0, f64::NAN, 0.0, 0.0)),
            overrides: None,
        });
        assert!(matches!(r, Err(e) if e.to_string().contains("not finite")));
        assert!(typed(&doc, h).is_some(), "the label carries after a refusal");
        // a handle that is not in the drawing
        let r = set_section_view_depth_label(&mut doc, Handle::new(0xDEAD), &SectionViewDepthLabelUpdate::default());
        assert!(matches!(r, Err(e) if e.to_string().contains("was not found")));
    }

    #[test]
    fn the_removal_leaves_nothing_behind() {
        let (mut doc, h) = stage();
        let entities_before = doc.entities().count();
        remove_section_view_depth_label(&mut doc, h).unwrap();
        assert_eq!(doc.entities().count(), entities_before - 1, "the label's record is gone and nothing else");
        assert_eq!(typed(&doc, h), None);
        // the removal of a removed label is refused by name
        let r = remove_section_view_depth_label(&mut doc, h);
        assert!(matches!(r, Err(e) if e.to_string().contains("was not found")));
        let back = roundtrip(&doc, "remove");
        assert_eq!(typed(&back, h), None, "the removal re-reads");
    }

    /// The captured proof (the userclicks4 lane's stages, mounted at
    /// `DEPTHEDIT_CAP_DIR`): from stage 1 apply the captured drag to
    /// label 0x1F56 and compare the rebuilt record with stage 2's
    /// record at the same handle bit for bit; delete the label from
    /// the rebuilt stage and compare class counts and remaining
    /// records with stage 3. Runs only with the captures mounted.
    #[test]
    fn the_captured_drag_and_delete_rebuild_bit_for_bit() {
        let Some(dir) = std::env::var_os("DEPTHEDIT_CAP_DIR").map(std::path::PathBuf::from) else { return };
        let stage1 = DwgReader::from_file(dir.join("L3_depth_1.dwg")).unwrap().read().unwrap();
        let stage2 = DwgReader::from_file(dir.join("L3_depth_2.dwg")).unwrap().read().unwrap();
        let stage3 = DwgReader::from_file(dir.join("L3_depth_3.dwg")).unwrap().read().unwrap();
        let h = Handle::new(0x1F56);

        // The drag: the update carries stage 2's own values for the
        // dragged fields (read from the capture, not embedded here).
        let dragged = typed(&stage2, h).unwrap();
        let update = SectionViewDepthLabelUpdate {
            points: Some((dragged.offset_1, dragged.elevation_1, dragged.offset_2, dragged.elevation_2)),
            overrides: Some(dragged.overrides.clone()),
        };
        let stage1_raw: std::collections::BTreeMap<u64, Option<Vec<u8>>> = stage1
            .entities()
            .filter_map(|e| match e {
                EntityType::Extended(x) => match &x.data {
                    ExtendedEntityData::Arch(a) => Some((x.common.handle.value(), a.raw_dwg_data.clone())),
                    _ => None,
                },
                _ => None,
            })
            .collect();
        let mut doc = stage1;
        set_section_view_depth_label(&mut doc, h, &update).unwrap();
        // the writer's own effect is exactly the one record: the
        // edited stage with every other entity's body byte-identical
        // to stage 1's (the crate's file rewrite re-encodes records'
        // trailing bytes — the comparisons against the application's
        // files are the dragged record's above and the delete leg's
        // after-record sets below, the #1302 precedent)
        let raw_of = |doc: &CadDocument, hh: Handle| -> Option<Vec<u8>> {
            match doc.get_entity(hh) {
                Some(EntityType::Extended(x)) => match &x.data {
                    ExtendedEntityData::Arch(a) => a.raw_dwg_data.clone(),
                    _ => None,
                },
                _ => None,
            }
        };
        for e in doc.entities() {
            let EntityType::Extended(x) = e else { continue };
            if x.common.handle == h {
                continue;
            }
            assert_eq!(stage1_raw.get(&x.common.handle.value()).cloned().flatten(), raw_of(&doc, x.common.handle), "record {:X} carries", x.common.handle);
        }

        // the dragged record, written and re-read: stage 2's record at
        // the same handle, bit for bit
        let path = std::env::temp_dir().join(format!("depthedit_drag_{}.dwg", std::process::id()));
        DwgWriter::write_to_file(&path, &doc).unwrap();
        let rebuilt = DwgReader::from_file(&path).unwrap().read().unwrap();
        std::fs::remove_file(&path).unwrap();
        let (a_raw, a_start, a_end, a_run) = raw_at(&rebuilt, h);
        let (b_raw, b_start, b_end, b_run) = raw_at(&stage2, h);
        assert_eq!(a_end - a_start, b_end - b_start, "the rebuilt record's length is stage 2's");
        assert_eq!(a_run, b_run, "the rebuilt record's class-run length is stage 2's");
        // The mapped grammar's bits, bit for bit; the class run (the
        // 135-bit residual the reader does not decode) is the
        // application's own per-save re-encode — churn this writer
        // does not claim (the #1302 record-level precedent), compared
        // typed without it below.
        let mapped = (a_end - a_start) - a_run - 19;
        for i in 0..mapped {
            let got = (a_raw[(a_start + i) / 8] >> (7 - ((a_start + i) % 8))) & 1;
            let want = (b_raw[(b_start + i) / 8] >> (7 - ((b_start + i) % 8))) & 1;
            assert_eq!(got, want, "rebuilt record bit {i} against stage 2");
        }
        let strip_run = |mut l: SectionViewDepthLabel| {
            l.run.clear();
            l.run_bits = 0;
            l
        };
        assert_eq!(
            strip_run(typed(&rebuilt, h).unwrap()),
            strip_run(typed(&stage2, h).unwrap()),
            "the rebuilt record equals stage 2's typed, without the class run"
        );

        // The delete: from the rebuilt stage remove the label and
        // compare class counts and remaining records with stage 3.
        let mut doc = rebuilt;
        remove_section_view_depth_label(&mut doc, h).unwrap();
        let path = std::env::temp_dir().join(format!("depthedit_delete_{}.dwg", std::process::id()));
        DwgWriter::write_to_file(&path, &doc).unwrap();
        let deleted = DwgReader::from_file(&path).unwrap().read().unwrap();
        std::fs::remove_file(&path).unwrap();
        let counts = |doc: &CadDocument| -> std::collections::BTreeMap<String, usize> {
            let mut counts = std::collections::BTreeMap::new();
            for e in doc.entities() {
                let EntityType::Extended(x) = e else { continue };
                let ExtendedEntityData::Arch(a) = &x.data else { continue };
                *counts.entry(a.dxf_name.clone()).or_default() += 1;
            }
            counts
        };
        let after_set = |doc: &CadDocument| -> std::collections::BTreeMap<u64, String> {
            doc.entities()
                .filter_map(|e| match e {
                    EntityType::Extended(x) => match &x.data {
                        ExtendedEntityData::Arch(a) => Some((x.common.handle.value(), a.dxf_name.clone())),
                        _ => None,
                    },
                    _ => None,
                })
                .collect()
        };
        assert_eq!(counts(&deleted), counts(&stage3), "the class counts are stage 3's");
        assert_eq!(after_set(&deleted), after_set(&stage3), "the remaining records are stage 3's");
        assert_eq!(after_set(&doc), after_set(&deleted), "the written removal is the writer's own");
    }
}
