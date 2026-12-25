//! The segment label's update and delete writers — the application's
//! edits of an EXISTING segment label record (`AECC_PARCEL_SEGMENT_LABEL`
//! or `AECC_GENERAL_SEGMENT_LABEL`, the label the application hangs off
//! a parcel segment, a survey figure or a feature line): the label's
//! overrides (a text override, a drag — the property blocks the
//! 2026-12-12 captures record) and the label's deletion.
//!
//! The captured application forms (the labelcrud2 lane's stages C1–C3,
//! Civil 3D 2027, one typed edit each on a scratch copy of the tutorial
//! corpus's Survey-5B.dwg, saved by the application):
//!
//! * a drag (`Label.LabelLocation = …`) adds one property to the label's
//!   override block — id 0x02, set C0 0C, the offset as a type-9 point,
//!   after the block's own properties, its RC 8 × property count — and
//!   the record's reference slots stand unchanged (these records carry
//!   no per-label anchor references);
//! * a text override (`SetTextComponentOverride`) adds the label a
//!   SECOND override whose block holds the text property (id 0x2C, set
//!   C0 0C, the text with its trailing zero) beside the id 0x2A byte —
//!   and the application's save also appends the label a tenth hard
//!   slot naming the text style the label's last style slot's collector
//!   style owns. That slot is part of the form, not save churn: a crate
//!   file whose overridden label lacks it is opened and saved by the
//!   application with the label ERASED — the label gone, every other
//!   entity of the file intact (the parcelstyle4 acceptance finding,
//!   2026-12-13: ACCEPT.dwg, one surviving crate-created label, the
//!   application's SaveAs kept zero segment labels).
//! * the label's deletion (the label's own `Erase`) removes the record
//!   and nothing else changes — nothing names a segment label back.
//!
//! The record's class stream and reference slots (the nine label slots:
//! the labeled entity, itself, the styles) carry verbatim — a drag's
//! captured slots equal the application's own; the text override's fresh
//! anchor slot is the application's save form, stated, not written.

use super::super::labels::{LabelOverride, LabelOverrideBlock, LabelValue, LabelGroupRecord};
use super::support::{hard_pointer, soft_pointer};
use crate::classes::aec::civil::LabelOverrideValue;
use super::support::{invalid, put_entity, Body};
use crate::classes::aec::civil::LabelOverrideProperty;
use crate::entities::{EntityType, ExtendedEntityData};
use crate::error::DxfError;
use crate::types::Handle;
use crate::CadDocument;

/// A segment label's update: the label's overrides — override → blocks →
/// properties, replacing the record's own (the application writes one
/// label per record; the drag's offset property joins the record's own
/// block, a text override adds a second override, as captured).
#[derive(Debug, Clone, PartialEq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct SegmentLabelUpdate {
    /// The label's overrides: override → blocks → properties.
    pub overrides: Vec<Vec<Vec<LabelOverrideProperty>>>,
}

/// The record's bits re-encode from `record` exactly (the writers'
/// qualification: an edit is written only over a record this crate
/// reproduces bit for bit).
fn reencodes(data: &[u8], record: &LabelGroupRecord, start: usize, end: usize) -> bool {
    let out = record.encoded();
    let nbits = end - start;
    out.len() * 8 >= nbits
        && (0..nbits).all(|i| (out[i / 8] >> (7 - i % 8)) & 1 == (data[(start + i) / 8] >> (7 - (start + i) % 8)) & 1)
}

/// The record's dxf name, when it is a segment label's.
fn segment_dxf(dxf: &str) -> Option<&'static str> {
    Some(match dxf {
        "AECC_PARCEL_SEGMENT_LABEL" => "AECC_PARCEL_SEGMENT_LABEL",
        "AECC_GENERAL_SEGMENT_LABEL" => "AECC_GENERAL_SEGMENT_LABEL",
        _ => return None,
    })
}

/// The typed overrides as the record's own blocks (the captured block
/// shape: words (0, 0), 2 bits 00, RC 8 × property count).
fn blocks_in(overrides: &[Vec<LabelOverrideProperty>]) -> Vec<LabelOverrideBlock> {
    overrides
        .iter()
        .map(|properties| LabelOverrideBlock {
            words: (0, 0),
            bits: 0b00,
            rc: (properties.len() * 8) as u8,
            properties: properties
                .iter()
                .map(|p| crate::classes::aec::civil::LabelProperty {
                    id: p.id,
                    set: p.set,
                    value: match &p.value {
                        LabelOverrideValue::Double(v) => LabelValue::Double(*v),
                        LabelOverrideValue::Byte(v) => LabelValue::Byte(*v),
                        LabelOverrideValue::Point(v) => LabelValue::Offset(*v),
                        LabelOverrideValue::Long(v) => LabelValue::Long(*v),
                        LabelOverrideValue::Text(t) => LabelValue::Text(t.clone()),
                        LabelOverrideValue::None => LabelValue::Ref,
                    },
                })
                .collect(),
        })
        .collect()
}

/// Rewrites the label of an existing segment label record (`label`) with
/// `update` — the application's per-label edits: a text override, a
/// drag. The record's class stream around the label (the head, the
/// settings, the class run), its reference slots, texts, handle, owner
/// and layer carry.
///
/// A text override also writes the application's tenth slot (the
/// text-style anchor — see [`text_style_anchor`]); a drag writes none.
///
/// The record is qualified first: it must be a segment label and decode
/// losslessly and re-encode bit for bit, and it must carry exactly one
/// label (the form every recorded segment label stores).
///
/// Refused, by name: a `label` that is not a civil record; a record of
/// another class; a record that is not one this crate reads or does not
/// re-encode bit for bit; a record that stores a different label count;
/// a text override whose label's text-style anchor is not derivable
/// (the collector style owns none this crate reads).
pub fn set_segment_label(doc: &mut CadDocument, label: Handle, update: &SegmentLabelUpdate) -> Result<(), DxfError> {
    let (common, mut record, refs, strings, dxf) = {
        let Some(EntityType::Extended(x)) = doc.get_entity(label) else {
            return Err(invalid("the segment label was not found"));
        };
        let ExtendedEntityData::Civil(a) = &x.data else {
            return Err(invalid("the record is not a segment label"));
        };
        let dxf = segment_dxf(a.dxf_name.as_str()).ok_or_else(|| invalid("the record is not a segment label"))?;
        let data = a.raw_dwg_data.clone().unwrap_or_default();
        let Some((record, start, end)) = a.label_group_record_at() else {
            return Err(invalid("the segment label's record is not one this crate reads"));
        };
        if !reencodes(&data, &record, start, end) {
            return Err(invalid("the segment label's record does not re-encode bit for bit"));
        }
        if record.labels.len() != 1 {
            return Err(invalid("the segment label's record does not store one label"));
        }
        (x.common.clone(), record, a.typed_handles(), a.decode().strings, dxf)
    };
    record.labels[0].overrides = update
        .overrides
        .iter()
        .map(|blocks| LabelOverride { blocks: blocks_in(blocks) })
        .filter(|o| !o.blocks.is_empty())
        .collect();
    let body_refs: Vec<_> = refs
        .iter()
        .map(|r| if r.1 == 5 { hard_pointer(r.0) } else { soft_pointer(r.0) })
        .collect();
    // The application's text-style anchor slot: part of the text
    // override's form (see `text_style_anchor`), written when the update
    // carries the text property and the record does not carry the anchor
    // already (a re-edit of an application-saved overridden label).
    if update
        .overrides
        .iter()
        .flatten()
        .flatten()
        .any(|p| p.id == 44)
        && !refs.iter().any(|r| r.1 == 5 && is_text_style(doc, r.0))
    {
        let anchor = text_style_anchor(doc, &refs)?;
        let mut with_anchor = body_refs;
        with_anchor.push(hard_pointer(anchor));
        put_entity(doc, dxf, common, |w| super::super::labels::write_record(w, &record), Body { refs: with_anchor, strings })?;
        return Ok(());
    }
    put_entity(doc, dxf, common, |w| super::super::labels::write_record(w, &record), Body { refs: body_refs, strings })?;
    Ok(())
}

/// Whether `handle` is a text style object (`AECC_LABEL_TEXT_STYLE`).
fn is_text_style(doc: &CadDocument, handle: u64) -> bool {
    matches!(
        doc.objects.get(&Handle::new(handle)),
        Some(crate::objects::ObjectType::Civil(a)) if a.dxf_name == "AECC_LABEL_TEXT_STYLE"
    )
}

/// The application's text-style anchor slot for a text-overridden label:
/// the first `AECC_LABEL_TEXT_STYLE` in the reference stream of the
/// label's last hard style slot (the collector style). The captured
/// application form (the labelcrud2 lane's stages C_C0→C_C3, and the
/// parcelstyle4 acceptance leg, 2026-12-13): the overridden label's
/// ninth slot hard-points the collector style, the collector's own
/// stream names its text styles, and the application's overridden
/// record hard-points the collector's first text style as its tenth
/// slot — a label saved without that slot is opened and saved by the
/// application with the label erased (the label gone, every other
/// entity intact).
///
/// Refused, by name, when the anchor is not derivable: the label's last
/// hard slot is null or not a label collector style this crate reads,
/// or the collector names no text style. The capture that would settle
/// the choice where a collector owns several text styles is an
/// application save of a label whose overridden component's text style
/// is not the collector's first.
fn text_style_anchor(doc: &CadDocument, refs: &[(u64, u8)]) -> Result<u64, DxfError> {
    let collector = refs
        .iter()
        .rev()
        .find(|r| r.1 == 5 && r.0 != 0)
        .map(|r| r.0)
        .ok_or_else(|| {
            invalid(
                "the label's style slots are all null; the application's text-style anchor is not derivable (capture: an application save of a text-overridden label with a null collector slot)",
            )
        })?;
    let Some(crate::objects::ObjectType::Civil(style)) = doc.objects.get(&Handle::new(collector)) else {
        return Err(invalid(
            "the label's collector style is not a civil object this crate reads; the application's text-style anchor is not derivable",
        ));
    };
    if style.dxf_name != "AECC_LABEL_COLLECTOR_STYLE" {
        return Err(invalid(
            "the label's last style slot is not a label collector style; the application's text-style anchor is not derivable",
        ));
    }
    style
        .typed_handles()
        .iter()
        .find(|r| is_text_style(doc, r.0))
        .map(|r| r.0)
        .ok_or_else(|| {
            invalid(
                "the label's collector style names no text style this crate reads; the application's text-style anchor is not derivable (capture: an application save of a text-overridden label whose collector owns no text style)",
            )
        })
}

/// Removes an existing segment label (`label` — a parcel segment label or
/// a general segment label) from the drawing — the application's deletion
/// of such a label (the label's own `Erase`). The capture (the labelcrud2
/// lane's stage C1, 2026-12-12) shows what that leaves in the file: the
/// label's record disappears and no other record changes — nothing names
/// a segment label back (its reference slots name the labeled entity,
/// itself and the styles).
///
/// The record is qualified first, the update writers' rule: it must be a
/// segment label and decode losslessly and re-encode bit for bit.
///
/// Refused, by name: a `label` that is not a civil record; a record of
/// another class; a record that is not one this crate reads or does not
/// re-encode bit for bit.
pub fn remove_segment_label(doc: &mut CadDocument, label: Handle) -> Result<(), DxfError> {
    {
        let Some(EntityType::Extended(x)) = doc.get_entity(label) else {
            return Err(invalid("the segment label was not found"));
        };
        let ExtendedEntityData::Civil(a) = &x.data else {
            return Err(invalid("the record is not a segment label"));
        };
        if segment_dxf(a.dxf_name.as_str()).is_none() {
            return Err(invalid("the record is not a segment label"));
        }
        let data = a.raw_dwg_data.clone().unwrap_or_default();
        let Some((record, start, end)) = a.label_group_record_at() else {
            return Err(invalid("the segment label's record is not one this crate reads"));
        };
        if !reencodes(&data, &record, start, end) {
            return Err(invalid("the segment label's record does not re-encode bit for bit"));
        }
    }
    if doc.remove_entity(label).is_none() {
        return Err(invalid("the segment label was not found"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::io::dwg::{DwgReader, DwgWriter};

    fn open(name: &str, dir: Option<&std::path::Path>) -> CadDocument {
        let path = match dir {
            Some(d) => d.join(name),
            None => std::path::PathBuf::from(name),
        };
        DwgReader::from_file(path).unwrap().read().unwrap()
    }

    fn roundtrip(doc: &CadDocument, tag: &str) -> CadDocument {
        let path = std::env::temp_dir().join(format!("rt_segment_edit_{tag}_{}.dwg", std::process::id()));
        DwgWriter::write_to_file(&path, doc).unwrap();
        let back = DwgReader::from_file(&path).unwrap().read().unwrap();
        std::fs::remove_file(&path).unwrap();
        back
    }

    fn record_of(doc: &CadDocument, handle: u64) -> (LabelGroupRecord, Vec<(u64, u8)>, String) {
        doc.entities()
            .find_map(|e| match e {
                EntityType::Extended(x) if x.common.handle.value() == handle => match &x.data {
                    ExtendedEntityData::Civil(a) => Some((
                        a.label_group_record_at().unwrap().0,
                        a.typed_handles().iter().map(|r| (r.0, r.1)).collect(),
                        a.decode().strings.join("|"),
                    )),
                    _ => None,
                },
                _ => None,
            })
            .unwrap()
    }

    fn handle_of(doc: &CadDocument, handle: u64) -> Handle {
        doc.entities()
            .find_map(|e| match e {
                EntityType::Extended(x) if x.common.handle.value() == handle => Some(x.common.handle),
                _ => None,
            })
            .unwrap()
    }

    /// The captured application records (the LABELCRUD_CAP_DIR stages:
    /// C_C0's parcel segment label 0x396D and its edited forms) decode
    /// and re-encode bit for bit; the removal reproduces the
    /// application's after-record; the drag and the text override equal
    /// the application's edited records field for field — these
    /// records' reference slots included, for they carry. Skipped
    /// without the captures.
    #[test]
    fn captured_application_records_remove_and_edit_like_the_application() {
        let Some(dir) = std::env::var_os("LABELCRUD_CAP_DIR").map(std::path::PathBuf::from) else { return };
        let open = |name: &str| open(name, Some(&dir));
        // (1) the pre-edit record qualifies.
        let pre_doc = open("C_C0.dwg");
        let (pre, _pre_refs, _pre_strings) = record_of(&pre_doc, 0x396D);
        let a = pre_doc
            .entities()
            .find_map(|e| match e {
                EntityType::Extended(x) if x.common.handle.value() == 0x396D => match &x.data {
                    ExtendedEntityData::Civil(a) => Some(a.clone()),
                    _ => None,
                },
                _ => None,
            })
            .unwrap();
        let (record, start, end) = a.label_group_record_at().unwrap();
        let data = a.raw_dwg_data.clone().unwrap();
        assert!(
            (0..end - start).all(|i| (record.encoded()[i / 8] >> (7 - i % 8)) & 1 == (data[(start + i) / 8] >> (7 - (start + i) % 8)) & 1),
            "C_C0 0x396D does not re-encode bit for bit"
        );
        // (2) the removal: the label gone, every other record of the
        // file equal — the application's after-record.
        let mut doc = open("C_C0.dwg");
        let h = handle_of(&doc, 0x396D);
        remove_segment_label(&mut doc, h).unwrap();
        let after = open("C_C1.dwg");
        let labels = |doc: &CadDocument| {
            doc.entities()
                .filter_map(|e| match e {
                    EntityType::Extended(x) => match &x.data {
                        ExtendedEntityData::Civil(a) if a.dxf_name.contains("SEGMENT_LABEL") => Some(x.common.handle),
                        _ => None,
                    },
                    _ => None,
                })
                .collect::<Vec<_>>()
        };
        assert_eq!(labels(&doc), labels(&after), "the removal's record set");
        assert_eq!(doc.entities().count(), after.entities().count(), "the removal leaves the file's entity set");
        // (3) the drag and the text override: the update writer's
        // one-edit records equal the application's. The drag's
        // reference slots equal too (they carry); the text override's
        // now equal as well — the tenth slot the application appends
        // (the collector's text style, 15094) is written, the
        // parcelstyle4 acceptance finding: an overridden label saved
        // without it is erased by the application at open.
        for (stage, overrides) in [
            (
                "C_C2.dwg",
                vec![vec![vec![
                    LabelOverrideProperty { id: 24, set: 0x0CC0, value: LabelOverrideValue::None },
                    LabelOverrideProperty { id: 6, set: 0x0CC0, value: LabelOverrideValue::Byte(0) },
                    LabelOverrideProperty { id: 22, set: 0x0CC0, value: LabelOverrideValue::None },
                    LabelOverrideProperty { id: 2, set: 0x0CC0, value: LabelOverrideValue::Point([3.0, 2.0, 0.0]) },
                ]]],
            ),
            (
                "C_C3.dwg",
                vec![vec![
                    vec![
                        LabelOverrideProperty { id: 24, set: 0x0CC0, value: LabelOverrideValue::None },
                        LabelOverrideProperty { id: 6, set: 0x0CC0, value: LabelOverrideValue::Byte(0) },
                        LabelOverrideProperty { id: 22, set: 0x0CC0, value: LabelOverrideValue::None },
                    ],
                    vec![
                        LabelOverrideProperty { id: 44, set: 0x0CC0, value: LabelOverrideValue::Text("ZZCR\0".to_owned()) },
                        LabelOverrideProperty { id: 42, set: 0x0CC0, value: LabelOverrideValue::Byte(1) },
                    ],
                ]],
            ),
        ] {
            let mut doc = open("C_C0.dwg");
            let h = handle_of(&doc, 0x396D);
            set_segment_label(&mut doc, h, &SegmentLabelUpdate { overrides: overrides.clone() }).unwrap();
            let (got, refs, strings) = record_of(&doc, 0x396D);
            let (want, want_refs, want_strings) = record_of(&open(stage), 0x396D);
            assert_eq!(got, want, "{stage}: the edit's record");
            assert_eq!(strings, want_strings, "{stage}: the edit's texts");
            assert_eq!(refs, want_refs, "{stage}: the edit's reference slots");
            if stage == "C_C3.dwg" {
                // The text-style anchor slot the application appends with
                // a text override: the collector's text style, hard-pointed
                // after the styles.
                assert_eq!(refs.last().map(|r| *r), Some((15094, 5)), "{stage}: the text-style anchor slot");
            }
            let back = roundtrip(&doc, stage);
            let (back_record, _, _) = record_of(&back, 0x396D);
            assert_eq!(back_record, got, "{stage}: the edit survives a file round trip");
        }
        // The drag's captured block: the offset property APPENDS to the
        // record's own properties (the pre-record's three, RC 24, grow
        // to four, RC 32).
        assert_eq!(pre.labels[0].overrides.len(), 1);
        assert_eq!(pre.labels[0].overrides[0].blocks[0].properties.len(), 3);
    }

    /// The captured note stages (the labelcd2 lane's NO1/NO2, Civil 3D
    /// 2027, one typed edit each on a fresh scratch copy of the corpus's
    /// Survey-5B.dwg, saved by the application under a new name): the
    /// note's text override appends the text block beside the record's
    /// own carried block and the hard text-style slot (the collector's
    /// first, the last hard slot's stream — the #1294 derivation); the
    /// update writer's record equals the application's — its raw class
    /// body included; the removal reproduces the application's
    /// after-record. Skipped without the captures.
    #[test]
    fn the_note_text_override_and_delete_match_the_application() {
        use crate::classes::aec::civil::{LabelOverrideBlock, LabelProperty, LabelValue};
        let Some(dir) = std::env::var_os("LABELCD2_CAP_DIR").map(std::path::PathBuf::from) else { return };
        let dir = dir.as_path();
        let corpus = std::env::var_os("ACADRUST_CIVIL_TUTORIALS_DIR").expect("corpus dir");
        let mut doc = open("Survey-5B.dwg", Some(std::path::Path::new(&corpus)));
        let h = doc
            .entities()
            .find_map(|e| match e {
                EntityType::Extended(x) if x.common.handle.value() == 0x383C => Some(x.common.handle),
                _ => None,
            })
            .unwrap();
        // The record's own carried blocks, as typed values.
        let carried: Vec<Vec<Vec<LabelOverrideProperty>>> = {
            let Some(EntityType::Extended(x)) = doc.get_entity(h) else { panic!("missing") };
            let ExtendedEntityData::Civil(a) = &x.data else { panic!("not arch") };
            let (record, ..) = a.label_group_record_at().unwrap();
            record.labels[0]
                .overrides
                .iter()
                .map(|o| {
                    o.blocks
                        .iter()
                        .map(|b: &LabelOverrideBlock| {
                            b.properties
                                .iter()
                                .map(|p: &LabelProperty| LabelOverrideProperty {
                                    id: p.id,
                                    set: p.set,
                                    value: match &p.value {
                                        LabelValue::Double(v) => LabelOverrideValue::Double(*v),
                                        LabelValue::Byte(v) => LabelOverrideValue::Byte(*v),
                                        LabelValue::Offset(v) => LabelOverrideValue::Point(*v),
                                        LabelValue::Long(v) => LabelOverrideValue::Long(*v),
                                        LabelValue::Long25(v) => LabelOverrideValue::Long(*v),
                                        LabelValue::Byte26(v) => LabelOverrideValue::Byte(*v),
                                        LabelValue::Point(v) => LabelOverrideValue::Point(*v),
                                        LabelValue::Text(t) => LabelOverrideValue::Text(t.clone()),
                                        LabelValue::Ref => LabelOverrideValue::None,
                                    },
                                })
                                .collect()
                        })
                        .collect()
                })
                .collect()
        };
        let text = vec![vec![
            LabelOverrideProperty { id: 44, set: 0x0CC0, value: LabelOverrideValue::Text("ZZCR\0".to_owned()) },
            LabelOverrideProperty { id: 42, set: 0x0CC0, value: LabelOverrideValue::Byte(1) },
        ]];
        // The application appends the text block INSIDE the note's own
        // override (the captured form: one override, two blocks).
        let mut blocks = carried.into_iter().next().unwrap();
        blocks.extend(text);
        set_segment_label(&mut doc, h, &SegmentLabelUpdate { overrides: vec![blocks] }).unwrap();
        let stage = open("NO1.dwg", Some(dir));
        let raw_of = |d: &CadDocument, handle: u64| {
            d.entities()
                .find_map(|e| match e {
                    EntityType::Extended(x) if x.common.handle.value() == handle => match &x.data {
                        ExtendedEntityData::Civil(a) => Some(a.raw_dwg_data.clone().unwrap()),
                        _ => None,
                    },
                    _ => None,
                })
                .unwrap()
        };
        let (got, refs, strings) = record_of(&doc, 0x383C);
        let (want, want_refs, want_strings) = record_of(&stage, 0x383C);
        assert_eq!(got, want, "NO1: the note override's record");
        assert_eq!(refs, want_refs, "NO1: the note override's reference slots");
        assert_eq!(strings, want_strings, "NO1: the note override's texts");
        // The raw class bodies equal except the record's final partial
        // byte: the application fills the unmapped trailing bits past
        // the record's content with 1s where the writer pads 0s —
        // padding the reader skips, the decode above is the mapped
        // form and it is equal.
        let (mine, apps) = (raw_of(&doc, 0x383C), raw_of(&stage, 0x383C));
        assert_eq!(mine.len(), apps.len(), "NO1: the raw class body's length");
        assert_eq!(&mine[..mine.len() - 1], &apps[..apps.len() - 1], "NO1: the raw class body's bytes");
        let (a, b) = (mine[mine.len() - 1], apps[apps.len() - 1]);
        assert!(a | b == b && a != b, "NO1: the final byte differs only in the writer's zero padding");
        // The removal equals the application's after-record.
        let mut doc = open("Survey-5B.dwg", Some(std::path::Path::new(&corpus)));
        let h = doc
            .entities()
            .find_map(|e| match e {
                EntityType::Extended(x) if x.common.handle.value() == 0x383C => Some(x.common.handle),
                _ => None,
            })
            .unwrap();
        remove_segment_label(&mut doc, h).unwrap();
        let after = open("NO2.dwg", Some(dir));
        let labels = |d: &CadDocument| {
            d.entities()
                .filter(|e| matches!(e, EntityType::Extended(x) if matches!(&x.data, ExtendedEntityData::Civil(a) if a.dxf_name == "AECC_GENERAL_SEGMENT_LABEL")))
                .count()
        };
        assert_eq!(labels(&doc), labels(&after), "NO2: the removal's note set");
        assert_eq!(doc.entities().count(), after.entities().count(), "NO2: the removal leaves the file's entity set");
    }

    /// The writers refuse by name: a handle that is not a civil record,
    /// a record of another class, and a record that does not re-encode
    /// bit for bit.
    #[test]
    fn the_segment_writers_refuse_by_name() {
        let Some(dir) = std::env::var_os("LABELCRUD_CAP_DIR").map(std::path::PathBuf::from) else {
            // Without the captures a corrupt-record refusal is proven on
            // any drawing the test can find none of; skip.
            return;
        };
        let mut doc = open("C_C0.dwg", Some(&dir));
        let other = doc
            .entities()
            .find_map(|e| match e {
                EntityType::Extended(x) => match &x.data {
                    ExtendedEntityData::Civil(a) if !a.dxf_name.contains("SEGMENT_LABEL") => Some(x.common.handle),
                    _ => None,
                },
                _ => None,
            })
            .unwrap();
        // Not a civil record, and a record of another class.
        assert!(matches!(set_segment_label(&mut doc, Handle::new(0xDEAD), &SegmentLabelUpdate { overrides: Vec::new() }), Err(_)));
        assert!(matches!(set_segment_label(&mut doc, other, &SegmentLabelUpdate { overrides: Vec::new() }), Err(_)));
        assert!(matches!(remove_segment_label(&mut doc, Handle::new(0xDEAD)), Err(_)));
        assert!(matches!(remove_segment_label(&mut doc, other), Err(_)));
        // A record that does not re-encode bit for bit.
        let h = handle_of(&doc, 0x396D);
        let a = doc
            .entities()
            .find_map(|e| match e {
                EntityType::Extended(x) if x.common.handle.value() == 0x396D => match &x.data {
                    ExtendedEntityData::Civil(a) => Some(a.clone()),
                    _ => None,
                },
                _ => None,
            })
            .unwrap();
        let (_, start, _) = a.label_group_record_at().unwrap();
        let bit = start + 300;
        let mut raw = a.raw_dwg_data.clone().unwrap();
        raw[bit / 8] ^= 1 << (7 - bit % 8);
        match doc.get_entity_mut(h) {
            Some(EntityType::Extended(x)) => match &mut x.data {
                ExtendedEntityData::Civil(a) => a.raw_dwg_data = Some(raw),
                _ => panic!("not arch"),
            },
            _ => panic!("missing"),
        }
        assert!(matches!(set_segment_label(&mut doc, h, &SegmentLabelUpdate { overrides: Vec::new() }), Err(_)));
        assert!(matches!(remove_segment_label(&mut doc, h), Err(_)));
    }
}
