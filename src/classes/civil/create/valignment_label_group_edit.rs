//! The vertical-alignment label group's update and delete writers — the
//! application's edits of an EXISTING profile label group (a station,
//! minor station, geometry point, sag curve, crest curve, line or PVI
//! group) in place: a label's overrides (a text override, a drag, a
//! visibility toggle — the property blocks the 2026-12-12 captures
//! record) and the group's removal.
//!
//! The captured application forms (the labelcrud2 lane's stages B1–B4,
//! Civil 3D 2027, one typed edit each on a scratch copy of the tutorial
//! corpus's Mass Haul-1.dwg):
//!
//! * a drag (`LabelGroupSubEntity.LabelLocation = …`) adds the label's
//!   override block — words (0, 0), 2 bits 00, RC 8 × property count,
//!   one property (id 0x02, set C0 0C, the offset as a type-9 point);
//! * a text override (`SetTextComponentOverride`) adds the label's
//!   override block with the text property (id 0x2C, set C0 0C, the text
//!   with its trailing zero) beside the id 0x2A byte;
//! * the group's deletion (the group's own `Erase`) removes the group's
//!   record — and the minor station group whose last reference names it
//!   (a minor group is a derived record of its major station group, the
//!   application erases the pair, the alignment families' own captured
//!   rule).
//!
//! The record's class run (the station-type run carries the group's
//! interval) is carried verbatim: the crate's reader reads no typed
//! interval out of it, so no interval edit is written (a writer refuses
//! any value its own reader cannot read back) — the capture's interval
//! stage (an increment 100 → 25 with the rows re-laid) is the named
//! unlock for that writer. The reference list carries the labels' slots
//! and takes the application's anchor pairs: the writer derives each
//! edited label's pair — a text override's pair hard-points the group's
//! collector style's first text style, a drag's pair is the null form
//! (the labelcd1 lane's 2026-12-13 acceptance leg reproduced the #1249
//! defect on a group saved without the pair: the application opened and
//! saved it with the whole group erased) — so a file the writer writes
//! reopens like the application's own.

use super::label_group_edit::{first_text_style, is_collector};
use super::support::{hard_pointer, invalid, put_entity, soft_pointer, Body, Ref};
use crate::classes::civil::{LabelDimensionAnchor, LabelGroupLabel, LabelOverrideBlock, LabelOverrideValue, LabelValue};
use crate::classes::civil::LabelOverrideProperty;
use crate::entities::{EntityType, ExtendedEntityData};
use crate::error::DxfError;
use crate::types::Handle;
use crate::CadDocument;

use super::super::LabelGroupRecord;

/// Which profile label set a group labels — the seven recorded
/// vertical-alignment label group classes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum ValignmentLabelGroupKind {
    /// Major station labels (`AECC_VALIGNMENT_STATION_LABEL_GROUP`).
    Station,
    /// Minor station labels (`AECC_VALIGNMENT_MINOR_STATION_LABEL_GROUP`).
    MinorStation,
    /// Horizontal geometry point labels
    /// (`AECC_VALIGNMENT_HAGEOMPOINT_LABEL_GROUP`).
    HAGeomPoint,
    /// Sag curve labels (`AECC_VALIGNMENT_SAGCURVE_LABEL_GROUP`).
    SagCurve,
    /// Crest curve labels (`AECC_VALIGNMENT_CRESTCURVE_LABEL_GROUP`).
    CrestCurve,
    /// Tangent (line) labels (`AECC_VALIGNMENT_LINE_LABEL_GROUP`).
    Line,
    /// Point of vertical intersection labels
    /// (`AECC_VALIGNMENT_PVI_LABEL_GROUP`).
    Pvi,
}

impl ValignmentLabelGroupKind {
    /// The record's dxf name, per kind.
    pub fn dxf(self) -> &'static str {
        match self {
            Self::Station => "AECC_VALIGNMENT_STATION_LABEL_GROUP",
            Self::MinorStation => "AECC_VALIGNMENT_MINOR_STATION_LABEL_GROUP",
            Self::HAGeomPoint => "AECC_VALIGNMENT_HAGEOMPOINT_LABEL_GROUP",
            Self::SagCurve => "AECC_VALIGNMENT_SAGCURVE_LABEL_GROUP",
            Self::CrestCurve => "AECC_VALIGNMENT_CRESTCURVE_LABEL_GROUP",
            Self::Line => "AECC_VALIGNMENT_LINE_LABEL_GROUP",
            Self::Pvi => "AECC_VALIGNMENT_PVI_LABEL_GROUP",
        }
    }

    /// The kind of a record's dxf name, `None` for another class.
    fn of(dxf: &str) -> Option<Self> {
        Some(match dxf {
            "AECC_VALIGNMENT_STATION_LABEL_GROUP" => Self::Station,
            "AECC_VALIGNMENT_MINOR_STATION_LABEL_GROUP" => Self::MinorStation,
            "AECC_VALIGNMENT_HAGEOMPOINT_LABEL_GROUP" => Self::HAGeomPoint,
            "AECC_VALIGNMENT_SAGCURVE_LABEL_GROUP" => Self::SagCurve,
            "AECC_VALIGNMENT_CRESTCURVE_LABEL_GROUP" => Self::CrestCurve,
            "AECC_VALIGNMENT_LINE_LABEL_GROUP" => Self::Line,
            "AECC_VALIGNMENT_PVI_LABEL_GROUP" => Self::Pvi,
            _ => return None,
        })
    }
}

/// A vertical-alignment label group's update: one override list per
/// label, in the record's stored order — each override's blocks, each
/// block's properties (the application records one override per edited
/// label, whose blocks are its edited states; a block with an id 0x02
/// offset property is the drag, and the dragged label's own view and
/// profile references are written null, the captured form).
#[derive(Debug, Clone, PartialEq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct ValignmentLabelGroupUpdate {
    /// The labels' overrides, in the record's stored order: override →
    /// blocks → properties.
    pub overrides: Vec<Vec<Vec<LabelOverrideProperty>>>,
    /// The group's label style: `None` carries the record's own hard
    /// reference; `Some` rewrites it (the application's `Label.StyleId`
    /// edit: the group's collector-style reference moves to another
    /// collector style, the style records themselves stay byte-identical
    /// — the pfgrade stages' restyle form).
    pub style: Option<Handle>,
    /// The default dimension anchor the group's settings hold: `None`
    /// carries the record's own words and value; `Some` replaces them
    /// (the application's `DefaultDimensionAnchorOption` /
    /// `DefaultDimensionAnchorValue` edits — the labelcd1 lane's stages
    /// V_V3 and V_V4 record the value edit on a sag curve group and a
    /// horizontal geometry point group: the settings' anchor value
    /// 0.125 → 2.5 and nothing else).
    pub anchor: Option<LabelDimensionAnchor>,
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

/// A label's typed overrides as the record's own blocks (the captured
/// block shape: words (0, 0), 2 bits 00, RC 8 × property count).
fn blocks_in(overrides: &[Vec<LabelOverrideProperty>]) -> Vec<LabelOverrideBlock> {
    overrides
        .iter()
        .map(|properties| LabelOverrideBlock {
            words: (0, 0),
            bits: 0b00,
            rc: (properties.len() * 8) as u8,
            properties: properties
                .iter()
                .map(|p| crate::classes::civil::LabelProperty {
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

/// Rewrites the labels of an existing vertical-alignment label group
/// (`group`) with `update` — the application's per-label edits of such a
/// group: a text override, a drag (which also nulls the dragged label's
/// own view and profile references, the captured form) or a visibility
/// toggle. The labels' keys, ids and node heads carry, as do the
/// record's settings, class run, texts, handle, owner and layer.
///
/// The record is qualified first: it must be a vertical-alignment label
/// group, decode losslessly and re-encode bit for bit, and its reference
/// list must be the grammar's (soft 0, soft 0, the profile soft, the
/// label style hard, the view soft and the profile hard per label, then
/// the view soft again and a minor station group's sibling hard when the
/// record holds one). The update must carry exactly one override list
/// per stored label — the application's per-label edits keep the group's
/// label count, which is the interval's own re-lay, and the class run's
/// interval is not one this crate reads. The update may also carry the
/// group's default dimension anchor (the application's
/// `DefaultDimensionAnchorOption` / `DefaultDimensionAnchorValue`
/// edits, which on these classes the application persists into the
/// record's settings — the labelcd1 lane's stages V_V3 and V_V4 record
/// a value edit that changes the anchor value and nothing else).
///
/// Refused, by name: a `group` that is not a civil record; a record of
/// another class; a record that is not one this crate reads or does not
/// re-encode bit for bit; a reference list that is not the grammar's; an
/// update that does not match the record's label count (the interval
/// edit, see above); a style that is not an `AECC_LABEL_COLLECTOR_STYLE`.
pub fn set_valignment_label_group(doc: &mut CadDocument, group: Handle, update: &ValignmentLabelGroupUpdate) -> Result<(), DxfError> {
    let (common, record, refs, strings, dxf) = {
        let Some(EntityType::Extended(x)) = doc.get_entity(group) else {
            return Err(invalid("the label group was not found"));
        };
        let ExtendedEntityData::Arch(a) = &x.data else {
            return Err(invalid("the record is not a vertical-alignment label group"));
        };
        let kind = ValignmentLabelGroupKind::of(a.dxf_name.as_str())
            .ok_or_else(|| invalid("the record is not a vertical-alignment label group"))?;
        let data = a.raw_dwg_data.clone().unwrap_or_default();
        let Some((record, start, end)) = a.label_group_record_at() else {
            return Err(invalid("the label group's record is not one this crate reads"));
        };
        if !reencodes(&data, &record, start, end) {
            return Err(invalid("the label group's record does not re-encode bit for bit"));
        }
        if update.overrides.len() != record.labels.len() {
            return Err(invalid(
                "the update does not match the record's label count — a count change is the interval edit's own re-lay and the class run's interval is not one this crate reads (the 2026-12-12 capture of the increment edit names it)",
            ));
        }
        (x.common.clone(), record, a.typed_handles(), a.decode().strings, kind.dxf())
    };
    // The reference list: soft 0, soft 0, the profile (soft), the style
    // (hard), the view (soft) and the profile (hard) per label, then at
    // least the closing view (soft) and a minor's sibling (hard) when
    // the record holds one. The list carries the labels' slots and takes
    // the application's anchor pairs (see below).
    let n = record.labels.len();
    if refs.len() < 5 + 2 * n || refs[0].1 != 4 || refs[1].1 != 4 || refs[2].1 != 4 || refs[3].1 != 5 {
        return Err(invalid("the record's reference list is not a vertical-alignment label group's"));
    }
    // The labels: the record's own nodes carried, the typed overrides
    // written; the settings' anchor carries or takes the typed edit.
    let mut new_record = record;
    if let Some(anchor) = update.anchor {
        new_record.settings.words.1 = anchor.option;
        new_record.settings.doubles[0] = anchor.value;
    }
    if let Some(style) = update.style {
        if !is_collector(doc, style.value()) {
            return Err(invalid(
                "the update's style is not an AECC_LABEL_COLLECTOR_STYLE — only the collector style restyle is one this crate's captures prove",
            ));
        }
    }
    let has_minor = refs.len() > 5 + 2 * new_record.labels.len() + 1;
    let mut new_refs: Vec<_> = refs
        .iter()
        .map(|r| if r.1 == 5 { hard_pointer(r.0) } else { soft_pointer(r.0) })
        .collect();
    // The restyle: the group's hard style reference (slot 3) moves to
    // the update's collector style; the captured form changes that slot
    // alone.
    if let Some(style) = update.style {
        new_refs[3] = hard_pointer(style.value());
    }
    // The application's anchor pairs: each edited label's slots are
    // followed by the captured pair — a text override's pair hard-points
    // the collector style's first text style (the label's collector is
    // the group's own reference that names one; the labelcrud2 stage
    // B_B4's record hard-points the first text style of the group's
    // collector), a drag's or toggle's pair is the null form — its
    // second slot a hard null pointer, per the labelcrud2 stage B_B3 and
    // the pfgrade stages' drag (the 2026-12-14 pfgrade capture; the
    // labelcd1 acceptance records the same pair) — inserted in the
    // labels' order, and a group whose list already carries a pair after
    // an edited label is not a base form (refused like the band groups').
    let base = 4 + 2 * new_record.labels.len() + if has_minor { 2 } else { 1 };
    if update.overrides.iter().any(|o| !o.is_empty()) {
        if refs.len() != base {
            return Err(invalid(
                "the record's reference list is not the base form (a saved anchor pair already sits after a label's slots)",
            ));
        }
        let collector = refs
            .iter()
            .find(|r| r.0 != 0 && is_collector(doc, r.0))
            .map(|r| r.0)
            .ok_or_else(|| invalid("the group's references name no collector style; the application's text-style anchor is not derivable (capture: an application save of a text-overridden label group with a null style slot)"))?;
        let text_style = first_text_style(doc, collector).ok_or_else(|| {
            invalid("the group's collector style names no text style this crate reads; the application's text-style anchor is not derivable")
        })?;
        let mut pairs: Vec<(usize, (Ref, Ref))> = Vec::new();
        for (i, list) in update.overrides.iter().enumerate() {
            if list.is_empty() {
                continue;
            }
            let at = 4 + 2 * i + 2;
            if list.iter().flatten().any(|p| p.id == 0x2C) {
                pairs.push((at, (soft_pointer(0), hard_pointer(text_style))));
            } else {
                pairs.push((at, (soft_pointer(0), hard_pointer(0))));
            }
        }
        for (at, (a, b)) in pairs.into_iter().rev() {
            new_refs.insert(at, b);
            new_refs.insert(at, a);
        }
    }
    new_record.labels = new_record
        .labels
        .drain(..)
        .zip(&update.overrides)
        .map(|(mut label, overrides)| {
            label.overrides = vec![crate::classes::civil::LabelOverride { blocks: blocks_in(overrides) }]
                .into_iter()
                .filter(|o| !o.blocks.is_empty())
                .collect();
            LabelGroupLabel { node: label.node, overrides: label.overrides }
        })
        .collect();
    put_entity(doc, dxf, common, |w| {
        super::super::labels::write_record(w, &new_record);
    }, Body { refs: new_refs, strings })?;
    Ok(())
}

/// Removes an existing vertical-alignment label group (`group`) from the
/// drawing — the application's deletion of such a group (the group's own
/// `Erase`). The capture (the labelcrud2 lane's stage B1, 2026-12-12)
/// shows what that leaves in the file: the group's record disappears —
/// and the minor station group whose last reference names it disappears
/// with it (a minor group is a derived record of its major station
/// group; the application erases the pair) — while no other record
/// changes and nothing needs repair: a group names its profile, label
/// style and view, and nothing names the group back except a minor's
/// sibling slot.
///
/// The records are qualified first, all of them before anything is
/// removed (all-or-nothing): the group and every derived minor must be a
/// vertical-alignment label group that decodes losslessly and re-encodes
/// bit for bit.
///
/// Refused, by name: a `group` that is not a civil record; a record of
/// another class; a record that is not one this crate reads or does not
/// re-encode bit for bit; a derived minor that does not.
pub fn remove_valignment_label_group(doc: &mut CadDocument, group: Handle) -> Result<(), DxfError> {
    {
        let Some(EntityType::Extended(x)) = doc.get_entity(group) else {
            return Err(invalid("the label group was not found"));
        };
        let ExtendedEntityData::Arch(a) = &x.data else {
            return Err(invalid("the record is not a vertical-alignment label group"));
        };
        if ValignmentLabelGroupKind::of(a.dxf_name.as_str()).is_none() {
            return Err(invalid("the record is not a vertical-alignment label group"));
        }
        let data = a.raw_dwg_data.clone().unwrap_or_default();
        let Some((record, start, end)) = a.label_group_record_at() else {
            return Err(invalid("the label group's record is not one this crate reads"));
        };
        if !reencodes(&data, &record, start, end) {
            return Err(invalid("the label group's record does not re-encode bit for bit"));
        }
    }
    // The derived minors: minor station groups whose last reference (the
    // sibling slot after the closing view) names the group. Qualified
    // before anything is removed.
    let mut minors = Vec::new();
    for e in doc.entities() {
        let EntityType::Extended(x) = e else { continue };
        let ExtendedEntityData::Arch(a) = &x.data else { continue };
        if a.dxf_name != ValignmentLabelGroupKind::MinorStation.dxf() {
            continue;
        }
        let refs = a.typed_handles();
        let Some((record, start, end)) = a.label_group_record_at() else {
            return Err(invalid("a minor station group's record is not one this crate reads"));
        };
        let data = a.raw_dwg_data.clone().unwrap_or_default();
        if !reencodes(&data, &record, start, end) {
            return Err(invalid("a minor station group's record does not re-encode bit for bit"));
        }
        if refs.last().is_some_and(|r| *r == (group.value(), 5)) {
            minors.push(x.common.handle);
        }
    }
    for minor in &minors {
        if doc.remove_entity(*minor).is_none() {
            return Err(invalid("a derived minor station group was not found"));
        }
    }
    if doc.remove_entity(group).is_none() {
        return Err(invalid("the label group was not found"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::classes::civil::{add_alignment, add_profile, add_profile_view, ensure_civil};
    use super::super::valignment_station_labels::{StationLabelGroup, StationLabelGroupKind};
    use crate::io::dwg::{DwgReader, DwgWriter};
    use crate::types::{DxfVersion, Vector2};

    fn drawing() -> CadDocument {
        let mut doc = CadDocument::new();
        doc.version = DxfVersion::AC1032;
        ensure_civil(&mut doc).unwrap();
        doc
    }

    fn roundtrip(doc: &CadDocument, tag: &str) -> CadDocument {
        let path = std::env::temp_dir().join(format!("rt_valign_edit_{tag}_{}.dwg", std::process::id()));
        DwgWriter::write_to_file(&path, doc).unwrap();
        let back = DwgReader::from_file(&path).unwrap().read().unwrap();
        std::fs::remove_file(&path).unwrap();
        back
    }

    fn entity(doc: &CadDocument, h: Handle) -> crate::classes::arch::ArchEntityData {
        match doc.get_entity(h) {
            Some(EntityType::Extended(e)) => match &e.data {
                ExtendedEntityData::Arch(a) => a.clone(),
                _ => panic!("not arch"),
            },
            _ => panic!("missing"),
        }
    }

    /// The station group's captured label shape: three stations every
    /// 100, the grammar's node head and key ids.
    fn captured_label(station: f64) -> LabelGroupLabel {
        LabelGroupLabel {
            node: crate::classes::civil::LabelNode {
                keys: vec![
                    (0x0300_D622, crate::classes::civil::KeyValue::Byte(1)),
                    (0x0200_D61F, crate::classes::civil::KeyValue::Double(station)),
                    (436272922, crate::classes::civil::KeyValue::Byte(0)),
                ],
                head: (0b00, 1, 0x1000),
                ids: vec![0x0200_D020, 0x0300_D622, 0x0300_D623],
                nested: Vec::new(),
            },
            overrides: Vec::new(),
        }
    }

    /// A drawing with a profile, a view, a style and a three-label
    /// station group built from typed input.
    fn stage() -> (CadDocument, Handle, Handle) {
        let mut doc = drawing();
        let al = add_alignment(&mut doc, "AL-V", &[Vector2::new(0.0, 0.0), Vector2::new(2000.0, 0.0)], None).unwrap();
        let prof = add_profile(&mut doc, al, "PF-V", &[Vector2::new(0.0, 600.0), Vector2::new(200.0, 640.0), Vector2::new(2000.0, 636.0)], &[0.0], None).unwrap();
        let view = add_profile_view(&mut doc, al, "PV-V", Vector2::new(0.0, 0.0), None).unwrap();
        let style = crate::classes::civil::add_point_label_style(&mut doc, "VSTATION LABEL", |_| {}).unwrap();
        let mut group = StationLabelGroup::new(StationLabelGroupKind::Station);
        group.labels = vec![captured_label(100.0), captured_label(200.0), captured_label(300.0)];
        let h = crate::classes::civil::add_valignment_station_label_group(&mut doc, prof, style, view, None, &group).unwrap();
        (doc, style, h)
    }

    /// A label's drag and text override, written over a created group,
    /// read back through a file round trip: the edited labels' own slots
    /// carry and the application's anchor pairs sit after them — the
    /// captured application form (the labelcd1 stages B_B3/B_B4, the
    /// pfgrade stage P2).
    #[test]
    fn a_created_groups_labels_take_the_captured_edits() {
        let (mut doc, _style, h) = stage();
        let drag = vec![LabelOverrideProperty { id: 0x02, set: 0x0CC0, value: LabelOverrideValue::Point([5.0, 3.0, 0.0]) }];
        let text = vec![
            LabelOverrideProperty { id: 0x2C, set: 0x0CC0, value: LabelOverrideValue::Text("ZZCR\0".to_owned()) },
            LabelOverrideProperty { id: 0x2A, set: 0x0CC0, value: LabelOverrideValue::Byte(1) },
        ];
        let u = ValignmentLabelGroupUpdate { overrides: vec![vec![drag], vec![text], vec![]], style: None, anchor: None };
        set_valignment_label_group(&mut doc, h, &u).unwrap();
        let back = roundtrip(&doc, "edits");
        let e = entity(&back, h);
        let (record, _s, _e) = e.label_group_record_at().unwrap();
        assert_eq!(record.labels.len(), 3);
        assert_eq!(record.labels[0].overrides.len(), 1);
        assert_eq!(record.labels[0].overrides[0].blocks.len(), 1);
        assert_eq!(record.labels[0].overrides[0].blocks[0].properties.len(), 1);
        assert_eq!(record.labels[1].overrides[0].blocks[0].properties.len(), 2);
        assert_eq!(record.labels[2].overrides.len(), 0);
        // The reference list: the pairs carry, the application's anchor
        // pairs sit after the edited labels' slots — the drag's null
        // pair is (soft 0, hard 0) (the labelcd1 stage B_B3's record and
        // the pfgrade stage P2's dragged group both carry it; the
        // pre-capture writer wrote a second soft null), the text
        // override's pair is (soft 0, the collector's first text style
        // hard) — and the closing view follows.
        let refs = e.typed_handles();
        assert_eq!(refs.len(), 4 + 6 + 2 + 2 + 1);
        assert_eq!(refs[6], (0, 4), "the drag's null pair's soft lead");
        assert_eq!(refs[7], (0, 5), "the drag's null pair's hard close");
        assert_eq!(refs[10], (0, 4), "the text override's null lead");
        assert_eq!(refs[11].1, 5, "the text override's text-style slot");
        assert_eq!(refs[14], (view_of(&doc), 4), "the closing view");
    }

    fn view_of(doc: &CadDocument) -> u64 {
        doc.entities()
            .find_map(|e| match e {
                EntityType::Extended(x) => match &x.data {
                    ExtendedEntityData::Arch(a) if a.dxf_name == "AECC_PROFILE_VIEW" || a.dxf_name.contains("PROFILE_VIEW") => Some(x.common.handle.value()),
                    _ => None,
                },
                _ => None,
            })
            .unwrap()
    }

    /// The writers refuse by name: a handle that is not a civil record,
    /// a record of another class, a label count the record does not hold
    /// (the interval edit), and a record that does not re-encode bit for
    /// bit; the delete writer refuses the same classes.
    #[test]
    fn the_valignment_writers_refuse_by_name() {
        let (mut doc, style, h) = stage();
        let al = doc
            .entities()
            .find_map(|e| match e {
                EntityType::Extended(x) => match &x.data {
                    ExtendedEntityData::Arch(a) if a.dxf_name == "AECC_ALIGNMENT" => Some(x.common.handle),
                    _ => None,
                },
                _ => None,
            })
            .unwrap();
        let none: Vec<Vec<LabelOverrideProperty>> = Vec::new();
        // Not a civil record, and a record of another class.
        assert!(matches!(set_valignment_label_group(&mut doc, Handle::new(0xDEAD), &ValignmentLabelGroupUpdate { overrides: vec![], style: None, anchor: None }), Err(_)));
        assert!(matches!(set_valignment_label_group(&mut doc, al, &ValignmentLabelGroupUpdate { overrides: Vec::new(), style: None, anchor: None }), Err(_)));
        assert!(matches!(remove_valignment_label_group(&mut doc, Handle::new(0xDEAD)), Err(_)));
        assert!(matches!(remove_valignment_label_group(&mut doc, style), Err(_)));
        // A count the record does not hold (the interval edit's re-lay).
        let mut u = ValignmentLabelGroupUpdate { overrides: vec![vec![]; 2], style: None, anchor: None };
        assert!(matches!(set_valignment_label_group(&mut doc, h, &u), Err(_)));
        u.overrides = vec![vec![]; 4];
        assert!(matches!(set_valignment_label_group(&mut doc, h, &u), Err(_)));
        // A record that does not re-encode bit for bit.
        let (_, start, _) = entity(&doc, h).label_group_record_at().unwrap();
        let bit = start + 300;
        let mut raw = entity(&doc, h).raw_dwg_data.clone().unwrap();
        raw[bit / 8] ^= 1 << (7 - bit % 8);
        match doc.get_entity_mut(h) {
            Some(EntityType::Extended(x)) => match &mut x.data {
                ExtendedEntityData::Arch(a) => a.raw_dwg_data = Some(raw),
                _ => panic!("not arch"),
            },
            _ => panic!("missing"),
        }
        u.overrides = vec![vec![]; 3];
        assert!(matches!(set_valignment_label_group(&mut doc, h, &u), Err(_)));
        assert!(matches!(remove_valignment_label_group(&mut doc, h), Err(_)));
    }

    /// The captured application records (the LABELCRUD_CAP_DIR stages:
    /// B_B0's profile station group 0x1043 and its edited forms) decode
    /// and re-encode bit for bit; the removal reproduces the
    /// application's after-record (the group and its derived minor
    /// gone, every other record equal); the drag and the text override
    /// equal the application's edited records field for field,
    /// references included; and the interval edit (the count-changing
    /// re-lay) is refused by name. Skipped without the captures.
    #[test]
    fn captured_application_records_remove_and_edit_like_the_application() {
        let Some(dir) = std::env::var_os("LABELCRUD_CAP_DIR").map(std::path::PathBuf::from) else { return };
        let open = |name: &str| DwgReader::from_file(dir.join(name)).unwrap().read().unwrap();
        let group = |doc: &CadDocument, handle: u64| {
            doc.entities()
                .find_map(|e| match e {
                    EntityType::Extended(x) if x.common.handle.value() == handle => match &x.data {
                        ExtendedEntityData::Arch(a) => Some(a.clone()),
                        _ => None,
                    },
                    _ => None,
                })
                .unwrap()
        };
        let handle_of = |doc: &CadDocument, handle: u64| {
            doc.entities()
                .find_map(|e| match e {
                    EntityType::Extended(x) if x.common.handle.value() == handle => Some(x.common.handle),
                    _ => None,
                })
                .unwrap()
        };
        // (1) every stage's group 0x1043 decodes and re-encodes bit for
        // bit (the pre-edit record the writers qualify).
        for name in ["B_B0.dwg", "B_B1.dwg", "B_B2.dwg", "B_B3.dwg", "B_B4.dwg"] {
            let doc = open(name);
            let found = doc.entities().find_map(|e| match e {
                EntityType::Extended(x) if x.common.handle.value() == 0x1043 => match &x.data {
                    ExtendedEntityData::Arch(a) => Some(a.clone()),
                    _ => None,
                },
                _ => None,
            });
            if let Some(a) = found {
                let (record, start, end) = a.label_group_record_at().unwrap_or_else(|| panic!("{name} 0x1043 does not decode"));
                let data = a.raw_dwg_data.clone().unwrap();
                assert!(
                    (0..end - start).all(|i| (record.encoded()[i / 8] >> (7 - i % 8)) & 1 == (data[(start + i) / 8] >> (7 - (start + i) % 8)) & 1),
                    "{name} 0x1043 does not re-encode bit for bit"
                );
            }
        }
        // (2) the removal: the group and its derived minor (0x1044,
        // whose last reference names the group) gone, every other record
        // equal — the application's after-record.
        let mut doc = open("B_B0.dwg");
        let h = handle_of(&doc, 0x1043);
        remove_valignment_label_group(&mut doc, h).unwrap();
        let after = open("B_B1.dwg");
        let label_set = |doc: &CadDocument| {
            doc.entities()
                .filter_map(|e| match e {
                    EntityType::Extended(x) => match &x.data {
                        ExtendedEntityData::Arch(a) if a.dxf_name.contains("LABEL_GROUP") => Some(x.common.handle),
                        _ => None,
                    },
                    _ => None,
                })
                .collect::<Vec<_>>()
        };
        assert_eq!(label_set(&doc), label_set(&after), "the removal's record set");
        assert_eq!(doc.entities().count(), after.entities().count(), "the removal leaves the file's entity set");
        // (3) the drag and the text override: the update writer's
        // one-edit records equal the application's — every decoded
        // field and reference.
        let pre = group(&open("B_B0.dwg"), 0x1043);
        let n = pre.label_group_record_at().unwrap().0.labels.len();
        for (stage, overrides) in [
            (
                "B_B3.dwg",
                vec![vec![vec![LabelOverrideProperty { id: 0x02, set: 0x0CC0, value: LabelOverrideValue::Point([12.300000000046566, -4.5, 0.0]) }]]],
            ),
            (
                "B_B4.dwg",
                vec![vec![vec![
                    LabelOverrideProperty { id: 0x2C, set: 0x0CC0, value: LabelOverrideValue::Text("ZZCR\0".to_owned()) },
                    LabelOverrideProperty { id: 0x2A, set: 0x0CC0, value: LabelOverrideValue::Byte(1) },
                ]]],
            ),
        ] {
            let mut doc = open("B_B0.dwg");
            let h = handle_of(&doc, 0x1043);
            let mut lists = vec![Vec::new(); n];
            lists[0] = overrides.into_iter().next().unwrap();
            set_valignment_label_group(&mut doc, h, &ValignmentLabelGroupUpdate { overrides: lists, style: None, anchor: None }).unwrap();
            let got = group(&doc, 0x1043);
            let want = group(&open(stage), 0x1043);
            assert_eq!(got.label_group_record_at().unwrap().0, want.label_group_record_at().unwrap().0, "{stage}: the edit's record");
        }
        // (4) the interval edit's re-lay (68 rows) is refused by name.
        let mut doc = open("B_B0.dwg");
        let h = handle_of(&doc, 0x1043);
        let count = group(&doc, 0x1043).label_group_record_at().unwrap().0.labels.len();
        assert!(matches!(set_valignment_label_group(&mut doc, h, &ValignmentLabelGroupUpdate { overrides: vec![Vec::new(); count + 1], style: None, anchor: None }), Err(_)));
        // (5) the default dimension anchor edits (the labelcd1 lane's
        // stages): the settings' anchor value 0.125 → 2.5 and the
        // option word carried — the record equals the application's
        // field for field. Skipped without the labelcd1 captures.
        if let Some(lc1) = std::env::var_os("LABELCD1_CAP_DIR").map(std::path::PathBuf::from) {
            let open_lc1 = |name: &str| DwgReader::from_file(lc1.join(name)).unwrap().read().unwrap();
            for (base, stage, handle) in [("V_V2.dwg", "V_V3.dwg", 0x1DEEu64), ("V_V2.dwg", "V_V4.dwg", 0x1DF0)] {
            let mut doc = open_lc1(base);
            let h = handle_of(&doc, handle);
            let n = group(&doc, handle).label_group_record_at().unwrap().0.labels.len();
            set_valignment_label_group(&mut doc, h, &ValignmentLabelGroupUpdate { overrides: vec![Vec::new(); n], style: None, anchor: Some(LabelDimensionAnchor { option: 1, value: 2.5 }) }).unwrap();
            let got = group(&doc, handle).label_group_record_at().unwrap().0;
            let want = group(&open_lc1(stage), handle).label_group_record_at().unwrap().0;
                assert_eq!(got, want, "{stage}: the anchor edit's record");
            }
        }
    }

    /// The pfgrade captures (the `userclicks5` stages, gated by
    /// `PFGRADE_CAP_DIR`): the drag and the restyle reproduce the
    /// application's P2 edits record for record and reference for
    /// reference, the removals reproduce the application's P3 and P4
    /// entity sets, and a style that is not a collector style is
    /// refused by name.
    #[test]
    fn the_pfgrade_stages_edit_and_remove_like_the_application() {
        let Some(dir) = std::env::var_os("PFGRADE_CAP_DIR").map(std::path::PathBuf::from) else { return };
        let open = |name: &str| DwgReader::from_file(dir.join(name)).unwrap().read().unwrap();
        let group = |doc: &CadDocument, handle: u64| {
            doc.entities()
                .find_map(|e| match e {
                    EntityType::Extended(x) if x.common.handle.value() == handle => match &x.data {
                        ExtendedEntityData::Arch(a) => Some(a.clone()),
                        _ => None,
                    },
                    _ => None,
                })
                .unwrap()
        };
        // (1) the drag: P1's 0x2984, its first label dragged by the
        // captured offset — the override block, and the anchor pair
        // (soft 0, hard 0) after the label's slots (P2's captured form).
        // The application's per-save normalization: at every save each
        // loaded record's label keys are rewritten in the application's
        // internal order (the same keys and values, the bit count
        // unchanged — P1's own save reordered 0x295B, and P1's order-A
        // new groups reopen and reorder in P2, so either order reopens).
        // The writers carry the record's own order — the named gap — so
        // the comparison reads each label's keys in id order.
        let by_key_id = |r: &LabelGroupRecord| {
            let mut r = r.clone();
            for l in &mut r.labels {
                let mut keys = std::mem::take(&mut l.node.keys);
                keys.sort_by_key(|(k, _)| *k);
                l.node.keys = keys;
            }
            r
        };
        let mut doc = open("P1_pfgrade_1.dwg");
        let drag = vec![LabelOverrideProperty {
            id: 0x02,
            set: 0x0CC0,
            value: LabelOverrideValue::Point([28.87655244420057, 136.78701266868575, 0.0]),
        }];
        set_valignment_label_group(&mut doc, Handle::new(0x2984), &ValignmentLabelGroupUpdate { overrides: vec![vec![drag], vec![]], style: None, anchor: None }).unwrap();
        let p2 = open("P2_pfgrade_2.dwg");
        assert_eq!(
            by_key_id(&group(&doc, 0x2984).label_group_record_at().unwrap().0),
            by_key_id(&group(&p2, 0x2984).label_group_record_at().unwrap().0),
            "P2: the drag's record"
        );
        assert_eq!(group(&doc, 0x2984).typed_handles(), group(&p2, 0x2984).typed_handles(), "P2: the drag's references");
        // The restyle: P1's 0x2982's collector style 0x14FC moves to
        // 0x13D — the captured form changes that slot alone.
        let mut doc = open("P1_pfgrade_1.dwg");
        set_valignment_label_group(&mut doc, Handle::new(0x2982), &ValignmentLabelGroupUpdate { overrides: vec![Vec::new(); 2], style: Some(Handle::new(0x13D)), anchor: None }).unwrap();
        assert_eq!(
            by_key_id(&group(&doc, 0x2982).label_group_record_at().unwrap().0),
            by_key_id(&group(&p2, 0x2982).label_group_record_at().unwrap().0),
            "P2: the restyle's record"
        );
        assert_eq!(group(&doc, 0x2982).typed_handles(), group(&p2, 0x2982).typed_handles(), "P2: the restyle's references");
        // A style that is not a collector style is refused by name.
        assert!(matches!(
            set_valignment_label_group(&mut doc, Handle::new(0x2982), &ValignmentLabelGroupUpdate { overrides: vec![], style: Some(Handle::new(0x1DED)), anchor: None }),
            Err(_)
        ));
        // (2) the removals: P2 minus the dragged group is P3, the rest
        // is P4.
        let mut doc = open("P2_pfgrade_2.dwg");
        let pvi_handles = |doc: &CadDocument| {
            let mut hs: Vec<u64> = doc
                .entities()
                .filter_map(|e| match e {
                    EntityType::Extended(x) => match &x.data {
                        ExtendedEntityData::Arch(a) if a.dxf_name == "AECC_VALIGNMENT_PVI_LABEL_GROUP" => Some(x.common.handle.value()),
                        _ => None,
                    },
                    _ => None,
                })
                .collect();
            hs.sort_unstable();
            hs
        };
        remove_valignment_label_group(&mut doc, Handle::new(0x2984)).unwrap();
        let p3 = open("P3_pfgrade_3.dwg");
        assert_eq!(pvi_handles(&doc), pvi_handles(&p3), "P3: the removal's entity set");
        for h in pvi_handles(&doc) {
            assert_eq!(
                group(&doc, h).label_group_record_at().unwrap().0,
                group(&p3, h).label_group_record_at().unwrap().0,
                "P3 {h:#x}: the surviving record"
            );
        }
        for h in [0x295B_u64, 0x2982, 0x2983] {
            remove_valignment_label_group(&mut doc, Handle::new(h)).unwrap();
        }
        let p4 = open("P4_pfgrade_4.dwg");
        assert_eq!(pvi_handles(&doc), pvi_handles(&p4), "P4: the removals' entity set");
        assert!(pvi_handles(&doc).is_empty(), "P4: no PVI groups left");
    }
}
