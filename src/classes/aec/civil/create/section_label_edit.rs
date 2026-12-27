//! The section view's label groups' update and delete writers — the
//! application's edits of an EXISTING group of the four classes
//! ([`section_labels.rs`](super::super::section_labels) reads:
//! `AECC_SECTION_OFFSET_LABEL_GROUP`,
//! `AECC_SECTION_MINOR_OFFSET_LABEL_GROUP`,
//! `AECC_SECTION_SEGMENT_LABEL_GROUP` and
//! `AECC_SECTION_CORRIDOR_POINT_LABEL_GROUP`) in place: a label's drag
//! (its position override), one label's removal and the whole group's
//! removal.
//!
//! The captured application forms (the userclicks4 lane's L3 pair,
//! Civil 3D 2027, 2026-12-13, a drag on the second label of the
//! tutorial drawing's offset group and the deletion of the whole
//! segment label group, read through the shared label-group grammar):
//!
//! * a drag (`Label.LabelLocation` on the group's label) appends the
//!   label's override block — words (0, 0), 2 bits 00, RC 8, the one
//!   property id 0x02, set `0x0CC0`, the offset as the label grammar's
//!   type-9 point (`LabelValue::Offset`, three BD) — and inserts the
//!   application's null anchor pair (soft 0, hard 0) beside the
//!   dragged label's own references: after its section slot in the
//!   pair form (captured, the offset group: the pair section hard,
//!   view soft becomes section hard, soft 0, hard 0, view soft); the
//!   same pair form the #1302 band captures record ("a dragged label's
//!   pair is the captured null form"). The minor offset class's drag is
//!   captured too (the userclicks4 lane's O0 pair, 2026-12-14: the
//!   minor offset label group's dragged label — the same block,
//!   the null pair beside its slots, the record +200 bits); the segment
//!   and corridor point classes' drags remain derived from the captured
//!   forms: the block identical, the null pair inserted after the
//!   dragged label's section slot in the class's own per-label
//!   references (the pairs' second slot, the corridor point triples'
//!   middle slot);
//! * one label's removal rewrites the group over the base form: the
//!   label node and the label's own references gone, everything else
//!   carried. No application stage of a single-label removal exists
//!   (the L3 pair deletes the whole group) — the form is the record's
//!   own (an empty group of each class is a recorded form), stated as
//!   derived, proven by the record form and the file round trip;
//! * a label group is deleted as a group: the section offset label
//!   and the section minor offset label are GROUP labels — one object
//!   labels the view's offsets, and no individual label inside the
//!   group is pickable or deletable. The captured group deletes show
//!   the offset classes' rule: deleting the view's offset label group
//!   removes, with it, the minor offset label group whose trailing
//!   hard reference names it back — one click, both records, no other
//!   record changed and no reference repair (the O0 pair's second
//!   save and the O7→O8 pair both show exactly that pair of handles
//!   go). The whole group's deletion of the other classes removes the
//!   group's record and nothing else (the L3 capture: the segment
//!   group with its 16 labels gone, the empty segment group beside it
//!   byte-equal, no other record changed). A minor offset group alone
//!   is not a captured delete — no application stage of one exists.
//!
//! All-or-nothing: the record qualifies first (class, lossless decode,
//! bit-exact re-encode, base-form references) and the rewritten entity
//! is put in one write, so a refusal or a failed write leaves the
//! drawing untouched.

use super::label_group_edit::reencodes;
use super::support::{hard_pointer, invalid, put_entity, soft_pointer, Body};
use crate::classes::aec::civil::labels::{LabelGroupRecord, LabelOverride, LabelOverrideBlock, LabelProperty, LabelValue};
use crate::entities::{EntityType, ExtendedEntityData};
use crate::error::DxfError;
use crate::types::Handle;
use crate::CadDocument;

/// Which section view's label group — the four recorded section label
/// group classes this lane edits and deletes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum SectionLabelGroupKind {
    /// The section view's offset label group
    /// (`AECC_SECTION_OFFSET_LABEL_GROUP`).
    Offset,
    /// The section view's minor offset label group
    /// (`AECC_SECTION_MINOR_OFFSET_LABEL_GROUP`).
    MinorOffset,
    /// The section view's link label group
    /// (`AECC_SECTION_SEGMENT_LABEL_GROUP`).
    Segment,
    /// The section view's corridor point label group
    /// (`AECC_SECTION_CORRIDOR_POINT_LABEL_GROUP`).
    CorridorPoint,
}

impl SectionLabelGroupKind {
    /// The record's dxf name, per kind.
    pub fn dxf(self) -> &'static str {
        match self {
            Self::Offset => "AECC_SECTION_OFFSET_LABEL_GROUP",
            Self::MinorOffset => "AECC_SECTION_MINOR_OFFSET_LABEL_GROUP",
            Self::Segment => "AECC_SECTION_SEGMENT_LABEL_GROUP",
            Self::CorridorPoint => "AECC_SECTION_CORRIDOR_POINT_LABEL_GROUP",
        }
    }

    /// The kind of a record's dxf name, `None` for another class.
    fn of(dxf: &str) -> Option<Self> {
        Some(match dxf {
            "AECC_SECTION_OFFSET_LABEL_GROUP" => Self::Offset,
            "AECC_SECTION_MINOR_OFFSET_LABEL_GROUP" => Self::MinorOffset,
            "AECC_SECTION_SEGMENT_LABEL_GROUP" => Self::Segment,
            "AECC_SECTION_CORRIDOR_POINT_LABEL_GROUP" => Self::CorridorPoint,
            _ => return None,
        })
    }

    /// The per-label reference slots of the class's base form (a
    /// (section hard, view soft) pair for offset, minor offset and
    /// segment; a (subassembly soft, section hard, view soft) triple
    /// for corridor point), after the leading five.
    fn slots(self) -> usize {
        match self {
            Self::CorridorPoint => 3,
            _ => 2,
        }
    }

    /// Where the application's null anchor pair is inserted beside a
    /// dragged label's own references: after the label's section slot
    /// (the pairs' first, the triples' second — the captured offset
    /// form's position, derived per class layout).
    fn anchor_after(self) -> usize {
        match self {
            Self::CorridorPoint => 2,
            _ => 1,
        }
    }
}

/// The dragged label's override block, the captured form: words (0, 0),
/// 2 bits 00, RC 8 (one property × 8), the position as the property
/// id 0x02, set `0x0CC0`, the label grammar's type-9 offset point.
fn drag_block(position: [f64; 3]) -> LabelOverrideBlock {
    LabelOverrideBlock {
        words: (0, 0),
        bits: 0b00,
        rc: 8,
        properties: vec![LabelProperty { id: 2, set: 0x0CC0, value: LabelValue::Offset(position) }],
    }
}

/// The fields a writer carries or rewrites over a qualified record (see
/// [`qualify`]): the entity's common part, the decoded record, the
/// reference list, the texts, the dxf name and the kind.
type Qualified = (
    crate::entities::EntityCommon,
    LabelGroupRecord,
    Vec<(u64, u8)>,
    Vec<String>,
    &'static str,
    SectionLabelGroupKind,
);

/// Qualifies `group` (all-or-nothing): it must be one of the four
/// section label group classes, decode losslessly through the shared
/// grammar and re-encode bit for bit. Returns the fields the writers
/// carry or rewrite: the entity's common part, the decoded record, the
/// reference list, the texts, the dxf name and the kind.
fn qualify(doc: &CadDocument, group: Handle) -> Result<Qualified, DxfError> {
    let Some(EntityType::Extended(x)) = doc.get_entity(group) else {
        return Err(invalid("the label group was not found"));
    };
    let ExtendedEntityData::Civil(a) = &x.data else {
        return Err(invalid("the record is not a section label group"));
    };
    let kind = SectionLabelGroupKind::of(a.dxf_name.as_str())
        .ok_or_else(|| invalid("the record is not a section label group (the band, alignment and vertical-alignment label groups have their own writers)"))?;
    let data = a.raw_dwg_data.clone().unwrap_or_default();
    let Some((record, start, end)) = a.label_group_record_at() else {
        return Err(invalid("the label group's record is not one this crate reads"));
    };
    if !reencodes(&data, &record, start, end) {
        return Err(invalid("the label group's record does not re-encode bit for bit"));
    }
    Ok((x.common.clone(), record, a.typed_handles(), a.decode().strings, kind.dxf(), kind))
}

/// The record's reference list must be the class's base form: the
/// leading five, the per-label slots and the minor offset group's
/// trailing offset-group reference — nothing more (a saved null anchor
/// pair already sits beside a label's slot).
fn base_refs(kind: SectionLabelGroupKind, refs: &[(u64, u8)], labels: usize) -> Result<(), DxfError> {
    let want = 5 + kind.slots() * labels + usize::from(kind == SectionLabelGroupKind::MinorOffset);
    if refs.len() != want {
        return Err(invalid(
            "the record's reference list is not the class's base form (a saved null anchor pair already sits beside a label's slot)",
        ));
    }
    Ok(())
}

/// The references as written: the record's own flags and handles, with
/// the application's null anchor pair (soft 0, hard 0) inserted after
/// the dragged label's section slot.
fn anchored_refs(kind: SectionLabelGroupKind, refs: &[(u64, u8)], label: usize) -> Vec<super::support::Ref> {
    let mut out: Vec<_> = refs.iter().map(|r| if r.1 == 5 { hard_pointer(r.0) } else { soft_pointer(r.0) }).collect();
    let at = 5 + kind.slots() * label + kind.anchor_after();
    out.insert(at, hard_pointer(0));
    out.insert(at, soft_pointer(0));
    out
}

/// Rewrites an existing section label group (`group`) with the drag of
/// its label at `label` (0-based, the record's stored order) to
/// `position` — the application's `Label.LabelLocation` on a label of
/// such a group: the label's override block (the captured form, see
/// the module docs) and the application's null anchor pair beside the
/// label's references. The labels' keys, ids and node heads carry, as
/// do the record's class run, texts, handle, owner and layer, and the
/// reference list carries beside the inserted pair (the minor offset
/// group's trailing offset-group reference keeps its place at the end).
///
/// The record is qualified first (all-or-nothing): it must be one of
/// the four section label group classes, decode losslessly and
/// re-encode bit for bit, and its reference list must be the base form.
///
/// The offset group's drag (the L3 pair) and the minor offset group's
/// drag (the O0 pair, 2026-12-14) are the captures; the segment and
/// corridor point classes' drags are derived from them (the same shared
/// grammar, the same block, the null pair at the class's own per-label
/// position).
///
/// Refused, by name: a `group` that is not a civil record; a record of
/// another class; a record that is not one this crate reads or does
/// not re-encode bit for bit; a `label` past the record's stored
/// labels; a label that already carries an override block (the
/// application's re-edit form is not captured — the capture that would
/// settle it: an application save of a twice-dragged label); a
/// non-finite position double; a reference list that is not the base
/// form.
pub fn set_section_label_override(doc: &mut CadDocument, group: Handle, label: usize, position: [f64; 3]) -> Result<(), DxfError> {
    let (common, mut record, refs, strings, dxf, kind) = qualify(doc, group)?;
    if label >= record.labels.len() {
        return Err(invalid("the label index is past the record's stored labels"));
    }
    if !record.labels[label].overrides.is_empty() {
        return Err(invalid(
            "the label already carries an override block; the application's re-edit form is not captured (the capture that would settle it: an application save of a twice-dragged label)",
        ));
    }
    if !position.iter().all(|d| d.is_finite()) {
        return Err(invalid("a drag position double is not finite"));
    }
    base_refs(kind, &refs, record.labels.len())?;
    record.labels[label].overrides = vec![LabelOverride { blocks: vec![drag_block(position)] }];
    let new_refs = anchored_refs(kind, &refs, label);
    put_entity(doc, dxf, common, |w| super::super::labels::write_record(w, &record), Body { refs: new_refs, strings })?;
    Ok(())
}

/// Restyles an existing section corridor point label group (`group`) to
/// the label style `style` — the application's `LabelGroup.StyleId` on
/// such a group (the labelcap1 capture, round 14: the group's hard
/// style reference — the fourth of the base five — moves to the new
/// style and nothing else of the record changes; the app's stages
/// `scl_u_restyle.dwg`/`scl_u_restyle2.dwg` move group `0x2693` from
/// style `0x268F` to `0x2696`, the class-body record byte-identical on
/// both sides and only the handle stream's style entry changed). The
/// record's own bits — labels, settings, class run — carry verbatim,
/// as do the other references, the texts, the handle, the owner and
/// the layer.
///
/// The record is qualified first (all-or-nothing), as in
/// [`set_section_label_override`]: the class, a lossless decode, a
/// bit-for-bit re-encode and the base reference form.
///
/// Refused, by name: the setter's class, read, re-encode and base-form
/// refusals; a record of one of the other three section label group
/// classes (only the corridor point class's restyle is one this
/// crate's captures prove; the grade-break class's collector-style
/// restyle is the band writer's); a `style` that names no arch object
/// (a label style is one).
pub fn set_section_corridor_point_group_style(doc: &mut CadDocument, group: Handle, style: Handle) -> Result<(), DxfError> {
    let (common, record, refs, strings, dxf, kind) = qualify(doc, group)?;
    if kind != SectionLabelGroupKind::CorridorPoint {
        return Err(invalid(
            "the record is not a section corridor point label group (only the corridor point class's restyle is one this crate's captures prove; the grade-break class's collector-style restyle is the band writer's)",
        ));
    }
    if !matches!(doc.objects.get(&style), Some(crate::objects::ObjectType::Civil(_))) {
        return Err(invalid("the style handle names no label style object"));
    }
    base_refs(kind, &refs, record.labels.len())?;
    if refs[3].1 != 5 {
        return Err(invalid("the record's style slot is not a hard pointer"));
    }
    let mut new_refs: Vec<_> = refs
        .iter()
        .map(|r| if r.1 == 5 { hard_pointer(r.0) } else { soft_pointer(r.0) })
        .collect();
    new_refs[3] = hard_pointer(style.value());
    put_entity(doc, dxf, common, |w| super::super::labels::write_record(w, &record), Body { refs: new_refs, strings })?;
    Ok(())
}

/// Removes one label (at `label`, 0-based, the record's stored order)
/// out of an existing section label group (`group`) — the record form's
/// own removal: the label's node and the label's own references gone,
/// everything else carried (the leading five references, the class run,
/// the texts, the handle, the owner, the layer, and the minor offset
/// group's trailing offset-group reference). The group stays, smaller
/// by one label; an empty group is a recorded form (the captures carry
/// empty groups of every class).
///
/// No application stage of a single-label removal exists (the capture
/// deletes whole groups) — the form is derived, stated in the module
/// docs, proven by the record form and the file round trip.
///
/// The record is qualified first (all-or-nothing), as in
/// [`set_section_label_override`].
///
/// Refused, by name: the setter's class, read, re-encode and base-form
/// refusals, and a `label` past the record's stored labels.
pub fn remove_section_label(doc: &mut CadDocument, group: Handle, label: usize) -> Result<(), DxfError> {
    let (common, mut record, refs, strings, dxf, kind) = qualify(doc, group)?;
    if label >= record.labels.len() {
        return Err(invalid("the label index is past the record's stored labels"));
    }
    base_refs(kind, &refs, record.labels.len())?;
    let at = 5 + kind.slots() * label;
    record.labels.remove(label);
    let mut new_refs: Vec<_> = refs.iter().map(|r| if r.1 == 5 { hard_pointer(r.0) } else { soft_pointer(r.0) }).collect();
    new_refs.drain(at..at + kind.slots());
    put_entity(doc, dxf, common, |w| super::super::labels::write_record(w, &record), Body { refs: new_refs, strings })?;
    Ok(())
}

/// Removes an existing section label group (`group`) from the drawing —
/// the application's deletion of such a group. The section offset label
/// and the section minor offset label are GROUP labels (one object
/// labels the view's offsets; no label inside the group is pickable),
/// and the captured group deletes (the O0 pair's second save, then the
/// O7→O8 pair — the same pair of handles) state the offset classes'
/// rule: deleting the view's offset label group removes, with it, the
/// minor offset label group whose trailing hard reference names it
/// back — one user delete, both records, no other record changed and
/// no reference repair. This remover writes that rule: an offset group
/// named back by a minor offset group takes the minor group with it.
/// A segment or corridor point group deletes alone (the L3 capture: no
/// other record changes); a minor offset group asked for alone removes
/// only the minor group (no application stage of a minor-group-alone
/// delete exists — the captured group deletes of the offset classes
/// take the pair together).
///
/// All-or-nothing: the group and every minor group it takes are
/// qualified first (class, lossless decode, bit-exact re-encode, as in
/// [`set_section_label_override`]), so a refusal leaves the drawing
/// untouched.
///
/// Refused, by name: the setter's class, read and re-encode refusals —
/// for the group and for every minor group the delete takes with it.
pub fn remove_section_label_group(doc: &mut CadDocument, group: Handle) -> Result<(), DxfError> {
    let (_, _record, _refs, _, _, kind) = qualify(doc, group)?;
    let mut taken: Vec<Handle> = Vec::new();
    if kind == SectionLabelGroupKind::Offset {
        for e in doc.entities() {
            if let EntityType::Extended(x) = e {
                if let ExtendedEntityData::Civil(a) = &x.data {
                    if a.dxf_name == "AECC_SECTION_MINOR_OFFSET_LABEL_GROUP"
                        && a.typed_handles().last().is_some_and(|r| r.0 == group.value())
                    {
                        taken.push(x.common.handle);
                    }
                }
            }
        }
        for &minor in &taken {
            qualify(doc, minor)?;
        }
    }
    for minor in taken {
        if doc.remove_entity(minor).is_none() {
            return Err(invalid("the minor offset group naming the offset group back was not found"));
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
    use crate::io::dwg::{DwgReader, DwgWriter};

    /// The capture drawing under `SECTIONEDIT_CAP_DIR`, opened.
    fn cap(name: &str) -> Option<CadDocument> {
        let dir = std::env::var_os("SECTIONEDIT_CAP_DIR").map(std::path::PathBuf::from)?;
        Some(DwgReader::from_file(dir.join(name)).unwrap().read().unwrap())
    }

    /// The handles of `doc`'s groups of one dxf name, with their label
    /// counts.
    fn groups(doc: &CadDocument, dxf: &str) -> Vec<(Handle, usize)> {
        doc.entities()
            .filter_map(|e| match e {
                EntityType::Extended(x) => match &x.data {
                    ExtendedEntityData::Civil(a) if a.dxf_name == dxf => {
                        Some((x.common.handle, a.label_group_record_at().map(|(r, _, _)| r.labels.len()).unwrap_or(usize::MAX)))
                    }
                    _ => None,
                },
                _ => None,
            })
            .collect()
    }

    /// The entity at `handle` re-decoded from the document.
    fn entity(doc: &CadDocument, h: Handle) -> crate::classes::ToolsetEntity {
        match doc.get_entity(h) {
            Some(EntityType::Extended(x)) => match &x.data {
                ExtendedEntityData::Civil(a) => a.clone(),
                _ => panic!("not arch"),
            },
            _ => panic!("missing"),
        }
    }

    /// The captured drag: the position of the L3 pair's second save.
    fn drag() -> [f64; 3] {
        [13.815987707434033, 56.135286323002674, 0.0]
    }

    /// The capture's drag rewrites the five-label offset group to the
    /// application's after record: the decoded record equal (the
    /// override block included), the references equal (the null anchor
    /// pair included), and the rewritten record decodes and re-encodes
    /// bit for bit (stable under the crate's own reader).
    #[test]
    fn the_capture_drag_rewrites_the_offset_group_to_the_after_record() {
        let Some(mut doc) = cap("L3_section_labels_done2.dwg") else { return };
        let Some(after) = cap("L3_section_labels_done2_1.dwg") else { return };
        let group = groups(&doc, "AECC_SECTION_OFFSET_LABEL_GROUP").iter().find(|(_, n)| *n == 5).map(|(h, _)| *h).unwrap();
        let target = groups(&after, "AECC_SECTION_OFFSET_LABEL_GROUP").iter().find(|(_, n)| *n == 5).map(|(h, _)| *h).unwrap();
        set_section_label_override(&mut doc, group, 1, drag()).unwrap();
        let edited = entity(&doc, group);
        let want = entity(&after, target);
        let (record, start, end) = edited.label_group_record_at().unwrap();
        let (want_record, want_start, want_end) = want.label_group_record_at().unwrap();
        assert_eq!(record, want_record, "the rewritten record equals the application's");
        assert_eq!((start, end), (want_start, want_end), "the rewritten record's bit range equals the application's");
        assert_eq!(edited.typed_handles(), want.typed_handles(), "the rewritten references equal the application's");
        // The application's null anchor pair sits after the dragged
        // label's section slot.
        assert_eq!(edited.typed_handles().len(), 17);
        assert_eq!((edited.typed_handles()[8], edited.typed_handles()[9]), ((0, 4), (0, 5)));
        // Stable: the rewritten record re-encodes bit for bit.
        let data = edited.raw_dwg_data.clone().unwrap_or_default();
        assert!(reencodes(&data, &record, start, end), "the rewritten record re-encodes bit for bit");
        // The dragged label's keys carry.
        assert_eq!(record.labels[1].node.ids, want_record.labels[1].node.ids);
    }

    /// The capture's whole-group delete leaves the file where the
    /// application's after save is: the segment group gone, the empty
    /// segment group beside it byte-equal, every other group of the
    /// four classes at the application's after state.
    #[test]
    fn the_capture_group_delete_matches_the_after_file() {
        let Some(mut doc) = cap("L3_section_labels_done2.dwg") else { return };
        let Some(after) = cap("L3_section_labels_done2_1.dwg") else { return };
        let segment = groups(&doc, "AECC_SECTION_SEGMENT_LABEL_GROUP").iter().find(|(_, n)| *n == 16).map(|(h, _)| *h).unwrap();
        remove_section_label_group(&mut doc, segment).unwrap();
        for dxf in [
            "AECC_SECTION_OFFSET_LABEL_GROUP",
            "AECC_SECTION_MINOR_OFFSET_LABEL_GROUP",
            "AECC_SECTION_SEGMENT_LABEL_GROUP",
            "AECC_SECTION_CORRIDOR_POINT_LABEL_GROUP",
        ] {
            let mut got: Vec<(u64, usize)> = groups(&doc, dxf).iter().map(|(h, _)| (h.value(), entity(&doc, *h).label_group_record_at().map(|(r, _, _)| r.labels.len()).unwrap_or(usize::MAX))).collect();
            let mut want: Vec<(u64, usize)> = groups(&after, dxf).iter().map(|(h, _)| (h.value(), entity(&after, *h).label_group_record_at().map(|(r, _, _)| r.labels.len()).unwrap_or(usize::MAX))).collect();
            got.sort_unstable();
            want.sort_unstable();
            assert_eq!(got, want, "{dxf} after the group delete");
        }
        // The empty segment group's record equals the application's.
        let empty = groups(&doc, "AECC_SECTION_SEGMENT_LABEL_GROUP").iter().find(|(_, n)| *n == 0).map(|(h, _)| *h).unwrap();
        let empty_after = groups(&after, "AECC_SECTION_SEGMENT_LABEL_GROUP").iter().find(|(_, n)| *n == 0).map(|(h, _)| *h).unwrap();
        assert_eq!(
            entity(&doc, empty).label_group_record_at().unwrap(),
            entity(&after, empty_after).label_group_record_at().unwrap(),
            "the surviving empty segment group's record"
        );
    }

    /// One label's removal rewrites the group over the base form and
    /// survives a file round trip: one label fewer, the label's own
    /// references gone, the leading references and the settings
    /// carried, the rest of the labels' keys carried.
    #[test]
    fn a_label_delete_rewrites_the_group_over_the_base_form() {
        let Some(mut doc) = cap("L3_section_labels_done2.dwg") else { return };
        let segment = groups(&doc, "AECC_SECTION_SEGMENT_LABEL_GROUP").iter().find(|(_, n)| *n == 16).map(|(h, _)| *h).unwrap();
        let link_of = |record: &LabelGroupRecord, i: usize| -> i32 {
            record.labels[i].node.keys.iter().find(|k| k.0 == 0x0102_C10D).map(|k| match k.1 {
                crate::classes::aec::civil::KeyValue::Long(v) => v,
                _ => i32::MAX,
            }).unwrap_or(i32::MAX)
        };
        let before = entity(&doc, segment);
        let (before_record, _, _) = before.label_group_record_at().unwrap();
        assert_eq!(before_record.labels.len(), 16);
        remove_section_label(&mut doc, segment, 0).unwrap();
        let edited = entity(&doc, segment);
        let (record, _, _) = edited.label_group_record_at().unwrap();
        assert_eq!(record.labels.len(), 15);
        assert_eq!(edited.typed_handles().len(), 35, "one (section, view) pair gone");
        assert_eq!(record.settings.words, (69, 1));
        for i in 0..15 {
            assert_eq!(link_of(&record, i), link_of(&before_record, i + 1), "label {i} carries label {}'s keys", i + 1);
        }
        // The file round trip carries the smaller group.
        let path = std::env::temp_dir().join(format!("secedit_delete_label_{}.dwg", std::process::id()));
        DwgWriter::write_to_file(&path, &doc).unwrap();
        let back = DwgReader::from_file(&path).unwrap().read().unwrap();
        std::fs::remove_file(&path).unwrap();
        let back_entity = entity(&back, segment);
        let (back_record, _, _) = back_entity.label_group_record_at().unwrap();
        assert_eq!(back_record, record);
        assert_eq!(back_entity.typed_handles(), edited.typed_handles());
    }

    /// The drag writes on the minor offset, segment and corridor point
    /// classes' records over their own layouts (derived from the
    /// captured offset form) and survives a file round trip.
    #[test]
    fn the_derived_drags_write_the_other_kinds() {
        let Some(mut doc) = cap("L3_section_labels_done2.dwg") else { return };
        let minor = groups(&doc, "AECC_SECTION_MINOR_OFFSET_LABEL_GROUP").iter().find(|(_, n)| *n == 2).map(|(h, _)| *h).unwrap();
        let segment = groups(&doc, "AECC_SECTION_SEGMENT_LABEL_GROUP").iter().find(|(_, n)| *n == 16).map(|(h, _)| *h).unwrap();
        set_section_label_override(&mut doc, minor, 0, drag()).unwrap();
        set_section_label_override(&mut doc, segment, 15, drag()).unwrap();
        let path = std::env::temp_dir().join(format!("secedit_derived_drags_{}.dwg", std::process::id()));
        DwgWriter::write_to_file(&path, &doc).unwrap();
        let back = DwgReader::from_file(&path).unwrap().read().unwrap();
        std::fs::remove_file(&path).unwrap();
        for (h, dragged, want_len, want_refs, pair_at) in [(minor, 0usize, 2usize, 12usize, 6usize), (segment, 15, 16, 39, 5 + 2 * 15 + 1)] {
            let e = entity(&back, h);
            let (record, _, _) = e.label_group_record_at().unwrap();
            assert_eq!(record.labels.len(), want_len);
            assert_eq!(record.labels[dragged].overrides.len(), 1, "the dragged label's override");
            assert_eq!(record.labels.iter().map(|l| l.overrides.len()).sum::<usize>(), 1, "exactly one label overridden");
            assert_eq!(e.typed_handles().len(), want_refs);
            assert_eq!((e.typed_handles()[pair_at], e.typed_handles()[pair_at + 1]), ((0, 4), (0, 5)), "the null anchor pair");
        }
    }

    /// The refusals, by name: another class, a label past the stored
    /// labels, an already-overridden label, and the group delete of an
    /// offset group a minor offset group names back.
    #[test]
    fn the_writers_refuse_by_name() {
        let Some(mut doc) = cap("L3_section_labels_done2.dwg") else { return };
        let Some(mut after) = cap("L3_section_labels_done2_1.dwg") else { return };
        // Another class (a grade-break group is not one of the four —
        // the band families have their own writers).
        let other = groups(&doc, "AECC_SECTION_GRADEBREAK_LABEL_GROUP")[0].0;
        let e = set_section_label_override(&mut doc, other, 0, drag()).unwrap_err();
        assert!(e.to_string().contains("not a section label group"), "{e}");
        // A label past the record's stored labels.
        let empty = groups(&doc, "AECC_SECTION_OFFSET_LABEL_GROUP").iter().find(|(_, n)| *n == 0).map(|(h, _)| *h).unwrap();
        let e = set_section_label_override(&mut doc, empty, 0, drag()).unwrap_err();
        assert!(e.to_string().contains("past the record's stored labels"), "{e}");
        // An already-overridden label (the application's after record).
        let dragged = groups(&after, "AECC_SECTION_OFFSET_LABEL_GROUP").iter().find(|(_, n)| *n == 5).map(|(h, _)| *h).unwrap();
        let e = set_section_label_override(&mut after, dragged, 1, drag()).unwrap_err();
        assert!(e.to_string().contains("already carries an override block"), "{e}");
        // The base-form refusal (the after record's references carry
        // the null anchor pair already).
        let e = remove_section_label(&mut after, dragged, 0).unwrap_err();
        assert!(e.to_string().contains("not the class's base form"), "{e}");
        // The offset group a minor offset group names back: the delete
        // takes the minor group with it (the captured rule — proven
        // against the O0 and O7→O8 stages under MINOFFSET_CAP_DIR in
        // `the_offset_group_delete_takes_its_minor_group_to_the_after_file`;
        // here both records).
        let offset = groups(&doc, "AECC_SECTION_OFFSET_LABEL_GROUP").iter().find(|(_, n)| *n == 5).map(|(h, _)| *h).unwrap();
        let minor = groups(&doc, "AECC_SECTION_MINOR_OFFSET_LABEL_GROUP")
            .into_iter()
            .find(|(h, _)| entity(&doc, *h).typed_handles().last().is_some_and(|r| r.0 == offset.value()))
            .map(|(h, _)| h)
            .unwrap();
        remove_section_label_group(&mut doc, offset).unwrap();
        assert!(doc.get_entity(offset).is_none(), "the offset group gone");
        assert!(doc.get_entity(minor).is_none(), "the naming minor group taken with it");
    }

    /// The derived corridor point drag writes over the triple form and
    /// survives a file round trip (the second capture's stored-label
    /// group under `SECTIONLABELS_CAP_DIR`).
    #[test]
    fn the_derived_corridor_point_drag_writes_over_the_triples() {
        let Some(dir) = std::env::var_os("SECTIONLABELS_CAP_DIR").map(std::path::PathBuf::from) else { return };
        let mut doc = DwgReader::from_file(dir.join("L3_section_labels_done2_1.dwg")).unwrap().read().unwrap();
        let corridor = groups(&doc, "AECC_SECTION_CORRIDOR_POINT_LABEL_GROUP").iter().find(|(_, n)| *n == 54).map(|(h, _)| *h).unwrap();
        set_section_label_override(&mut doc, corridor, 3, drag()).unwrap();
        let path = std::env::temp_dir().join(format!("secedit_corridor_drag_{}.dwg", std::process::id()));
        DwgWriter::write_to_file(&path, &doc).unwrap();
        let back = DwgReader::from_file(&path).unwrap().read().unwrap();
        std::fs::remove_file(&path).unwrap();
        let e = entity(&back, corridor);
        let (record, _, _) = e.label_group_record_at().unwrap();
        assert_eq!(record.labels.len(), 54);
        assert_eq!(e.typed_handles().len(), 5 + 3 * 54 + 2);
        // The null anchor pair after the dragged label's section slot
        // (the triple's middle): label 3's slots at 5 + 9..
        let at = 5 + 3 * 3 + 2;
        assert_eq!((e.typed_handles()[at], e.typed_handles()[at + 1]), ((0, 4), (0, 5)));
        assert_eq!(record.labels[3].overrides.len(), 1);
        assert_eq!(record.labels[3].overrides[0].blocks[0].properties.len(), 1);
    }

    /// The capture drawing under `MINOFFSET_CAP_DIR`, opened.
    fn ocap(name: &str) -> Option<CadDocument> {
        let dir = std::env::var_os("MINOFFSET_CAP_DIR").map(std::path::PathBuf::from)?;
        Some(DwgReader::from_file(dir.join(name)).unwrap().read().unwrap())
    }

    /// The dragged minor offset group of `doc`: the group whose record
    /// stores exactly one label override, with the overridden label's
    /// index and the drag position read from the stored block.
    fn dragged_minor(doc: &CadDocument) -> (Handle, usize, [f64; 3]) {
        groups(doc, "AECC_SECTION_MINOR_OFFSET_LABEL_GROUP")
            .iter()
            .filter_map(|(h, _)| {
                let (record, _, _) = entity(doc, *h).label_group_record_at()?;
                let label = record.labels.iter().position(|l| !l.overrides.is_empty())?;
                let LabelValue::Offset(position) = record.labels[label].overrides[0].blocks[0].properties[0].value else {
                    return None;
                };
                Some((*h, label, position))
            })
            .next()
            .expect("one dragged minor offset group")
    }

    /// The capture's minor offset drag: the setter applied to the
    /// unchanged stage reproduces the application's after record — the
    /// decoded records equal (the override block's words, bits, RC and
    /// property included), the bit ranges equal, and both records
    /// re-encode bit for bit, so the class bodies are bit for bit — the
    /// references equal (the application's null anchor pair beside the
    /// dragged label's slots), and nothing else changed: the four
    /// classes' groups keep the unchanged stage's census. (The drag
    /// position is read from the application's after record, not
    /// restated here.)
    #[test]
    fn the_minor_offset_drag_setter_reproduces_the_captured_record() {
        let Some(mut doc) = ocap("O0_offset_elev_0.dwg") else { return };
        let Some(after) = ocap("O0_offset_elev_1.dwg") else { return };
        let (target, label, position) = dragged_minor(&after);
        let census: Vec<(&str, Vec<(u64, usize)>)> = [
            "AECC_SECTION_OFFSET_LABEL_GROUP",
            "AECC_SECTION_MINOR_OFFSET_LABEL_GROUP",
            "AECC_SECTION_SEGMENT_LABEL_GROUP",
            "AECC_SECTION_CORRIDOR_POINT_LABEL_GROUP",
        ]
        .iter()
        .map(|dxf| (*dxf, groups(&doc, dxf).iter().map(|(h, n)| (h.value(), *n)).collect()))
        .collect();
        set_section_label_override(&mut doc, target, label, position).unwrap();
        let edited = entity(&doc, target);
        let want = entity(&after, target);
        let (record, start, end) = edited.label_group_record_at().unwrap();
        let (want_record, want_start, want_end) = want.label_group_record_at().unwrap();
        assert_eq!(record, want_record, "the rewritten record equals the application's");
        assert_eq!((start, end), (want_start, want_end), "the rewritten record's bit range equals the application's");
        assert!(reencodes(&edited.raw_dwg_data.clone().unwrap_or_default(), &record, start, end));
        assert!(reencodes(&want.raw_dwg_data.clone().unwrap_or_default(), &want_record, want_start, want_end));
        assert_eq!(edited.typed_handles(), want.typed_handles(), "the rewritten references equal the application's");
        let at = 5 + 2 * label + 1;
        assert_eq!((edited.typed_handles()[at], edited.typed_handles()[at + 1]), ((0, 4), (0, 5)), "the null anchor pair");
        for (dxf, before) in census {
            let mut got: Vec<(u64, usize)> = groups(&doc, dxf).iter().map(|(h, n)| (h.value(), *n)).collect();
            got.sort_unstable();
            assert_eq!(got, before, "{dxf} keeps the unchanged stage's census");
        }
    }

    /// The captured group delete (the O0 pair's second save and the
    /// O7→O8 pair): the application's one click on the view's offset
    /// label group removes it AND the minor offset label group whose
    /// trailing hard reference names it back — two records for the one
    /// user delete, no other record changed, no reference repair. The
    /// remover's cascade applied to the unchanged stage reproduces the
    /// application's after file: exactly the pair the after save shows
    /// gone is gone (the click target identified by the capture), every
    /// other group of the four classes at the application's after
    /// census, and the surviving groups' records equal to the
    /// application's.
    #[test]
    fn the_offset_group_delete_takes_its_minor_group_to_the_after_file() {
        for (stage, after_name) in [("O0_offset_elev_1.dwg", "O0_offset_elev_2.dwg"), ("O7_minoroffset_0.dwg", "O8_minoroffset_1.dwg")] {
            let Some(mut doc) = ocap(stage) else { return };
            let Some(after) = ocap(after_name) else { return };
            // The pair the application's one click removed, per the
            // after save: the minor offset group and the offset group
            // absent from the after file.
            let stage_minors: Vec<u64> = groups(&doc, "AECC_SECTION_MINOR_OFFSET_LABEL_GROUP").iter().map(|(h, _)| h.value()).collect();
            let after_minors: Vec<u64> = groups(&after, "AECC_SECTION_MINOR_OFFSET_LABEL_GROUP").iter().map(|(h, _)| h.value()).collect();
            let mut removed_minors: Vec<u64> = stage_minors.iter().filter(|h| !after_minors.contains(h)).copied().collect();
            removed_minors.sort_unstable();
            assert_eq!(removed_minors.len(), 1, "{stage}: the after save removes one minor offset group");
            let minor = Handle::new(removed_minors[0]);
            let offset = Handle::new(entity(&doc, minor).typed_handles().last().unwrap().0);
            remove_section_label_group(&mut doc, offset).unwrap();
            assert!(doc.get_entity(offset).is_none(), "{stage}: the offset group gone");
            assert!(doc.get_entity(minor).is_none(), "{stage}: the naming minor group taken with it");
            for dxf in [
                "AECC_SECTION_OFFSET_LABEL_GROUP",
                "AECC_SECTION_MINOR_OFFSET_LABEL_GROUP",
                "AECC_SECTION_SEGMENT_LABEL_GROUP",
                "AECC_SECTION_CORRIDOR_POINT_LABEL_GROUP",
            ] {
                let mut got: Vec<(u64, usize)> = groups(&doc, dxf).iter().map(|(h, n)| (h.value(), *n)).collect();
                let mut want: Vec<(u64, usize)> = groups(&after, dxf).iter().map(|(h, n)| (h.value(), *n)).collect();
                got.sort_unstable();
                want.sort_unstable();
                assert_eq!(got, want, "{stage} {dxf}: the after census");
                for (h, _) in groups(&doc, dxf) {
                    assert_eq!(
                        entity(&doc, h).label_group_record_at().unwrap(),
                        entity(&after, Handle::new(h.value())).label_group_record_at().unwrap(),
                        "{stage} {dxf} {h}: the surviving record equals the application's"
                    );
                }
            }
        }
    }
}
