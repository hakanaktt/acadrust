//! The plan-production label groups' update and delete writers — the
//! application's edits of an EXISTING view frame or match line label
//! group (`AECC_VIEWFRAME_LABEL_GROUP` / `AECC_MATCHLINE_LABEL_GROUP`,
//! the application's `AeccDbViewFrameLabeling` /
//! `AeccDbMatchLineLabeling`, see
//! [`super::super::plan_prod_labels`]) in place: a label's drag
//! (position override) and the group's removal.
//!
//! One writer serves both classes: the captured form is the same for
//! them, and the only thing that differs is the per-label unit of the
//! reference list each class's own reader defines (the view frame
//! group's pair `[frame soft, group hard]`, the match line group's
//! triple `[soft 0, match line soft, group hard]`).
//!
//! The captured application forms (the matchlineedit lane's stages,
//! Civil 3D 2027, one typed edit each on the user's plan-production
//! stages of the tutorial corpus's Plan Production-View
//! Frames-Create.dwg; the same-session pairs are record-stable, the
//! cross-session pair only permutes each label's key ids):
//!
//! * a dragged label rewrites the group's record in place at the same
//!   handle: the label gains one override block — words (0, 0), 2 bits
//!   00, RC 8 × property count, the offset property (id 2, set C0 0C,
//!   value the offset triple) — the same block form the band, section
//!   and vertical-alignment families' captures record; and the
//!   reference list gains a null anchor pair (soft 0, hard 0)
//!   immediately after the dragged label's own unit — the label's own
//!   pair (the view frame group's `[frame soft, group hard]`) or triple
//!   (the match line group's `[soft 0, match line soft, group hard]`)
//!   carries in place. Nothing is derived — unlike a band text
//!   override's anchor (a freshly allocated text style) the inserted
//!   pair is the captured null form;
//! * the label's deletion removes the whole group entity: the file's
//!   entity count falls by one and nothing else changes — the labelled
//!   match lines and view frames carry byte for byte, no record names
//!   the group back (the plan-production view frame group
//!   `AECC_PLANPROD` keeps its references), and the group has no
//!   derived minor. A plan-production label group is ONE label: the
//!   record's stored labels are the label's text components, so
//!   deleting "a label" in the application deletes the group (removing
//!   a single component from a group's record is not a captured form).
//!
//! The drag also moves position doubles in the entity's regenerated
//! graphic region, outside the typed record (the application redraws
//! the label's metafile) — churn this writer does not claim, so the
//! proof is at the record, the #1029 precedent.

use super::support::{hard_pointer, invalid, put_entity, soft_pointer, Body};
use super::label_group_edit::reencodes;
use crate::entities::{EntityType, ExtendedEntityData};
use crate::error::DxfError;
use crate::types::Handle;
use crate::CadDocument;

use crate::classes::civil::{LabelOverride, LabelOverrideBlock, LabelProperty, LabelValue};

/// Which labelled object a group serves — the two recorded
/// plan-production label group classes this lane edits and deletes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum PlanProdLabelGroupKind {
    /// The view frames' label group (`AECC_VIEWFRAME_LABEL_GROUP`).
    ViewFrame,
    /// The match lines' label group (`AECC_MATCHLINE_LABEL_GROUP`).
    MatchLine,
}

impl PlanProdLabelGroupKind {
    /// The record's dxf name, per kind.
    pub fn dxf(self) -> &'static str {
        match self {
            Self::ViewFrame => "AECC_VIEWFRAME_LABEL_GROUP",
            Self::MatchLine => "AECC_MATCHLINE_LABEL_GROUP",
        }
    }

    /// The kind of a record's dxf name, `None` for another class.
    fn of(dxf: &str) -> Option<Self> {
        Some(match dxf {
            "AECC_VIEWFRAME_LABEL_GROUP" => Self::ViewFrame,
            "AECC_MATCHLINE_LABEL_GROUP" => Self::MatchLine,
            _ => return None,
        })
    }

    /// The references per stored label (the class's own reader's unit).
    fn unit(self) -> usize {
        match self {
            Self::ViewFrame => 2,
            Self::MatchLine => 3,
        }
    }
}

/// A label's drag: the label's index in the group's stored order and
/// the offset triple the label's captured offset property carries (the
/// record's labels keep their count; the group's other labels and keys
/// carry).
#[derive(Debug, Clone, Copy, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct PlanProdLabelDrag {
    /// The label's index in the record's stored order.
    pub label: usize,
    /// The offset triple of the label's captured offset property
    /// (id 2, set C0 0C).
    pub offset: [f64; 3],
}

/// The group's reference list in its base form (the head of two null
/// soft slots, the plan-production view frame group soft and the label
/// style hard, then one unit per label, the class's own reader's
/// layout), split into the head and the per-label units.
fn base_refs(kind: PlanProdLabelGroupKind, refs: &[(u64, u8)]) -> Option<(Vec<(u64, u8)>, Vec<Vec<(u64, u8)>>)> {
    if refs.len() < 4 {
        return None;
    }
    let (head, rest) = refs.split_at(4);
    if head[0] != (0, 4) || head[1] != (0, 4) || head[2].1 != 4 || head[3].1 != 5 {
        return None;
    }
    let unit = kind.unit();
    if rest.len() % unit != 0 {
        return None;
    }
    Some((head.to_vec(), rest.chunks(unit).map(|c| c.to_vec()).collect()))
}

/// Rewrites an existing plan-production label group (`group`) with
/// `drag` — the application's drag of one of the group's labels: the
/// label gains the captured offset override block and the reference
/// list takes the captured null anchor pair (soft 0, hard 0) after the
/// label's own unit. The labels' keys, ids and node heads carry, as do
/// the record's settings, class run, texts, handle, owner, layer and
/// graphic image, and the reference list carries otherwise verbatim.
///
/// The record is qualified first (all-or-nothing): it must be one of
/// the two plan-production label group classes, decode losslessly and
/// re-encode bit for bit, and its reference list must be the base form
/// — a list that already carries a dragged label's saved anchor pair is
/// refused by name (the application's form after a second drag is not
/// captured), which also refuses a group this crate has already
/// dragged once.
///
/// Refused, by name: a `group` that is not a civil record; a record of
/// another class; a record that is not one this crate reads or does
/// not re-encode bit for bit; a label index outside the record; an
/// offset that is not finite (the reader reads raw doubles, so a
/// non-finite value would not read back as written); a reference list
/// that is not the base form.
pub fn set_plan_prod_label_group_drag(doc: &mut CadDocument, group: Handle, drag: &PlanProdLabelDrag) -> Result<(), DxfError> {
    if !drag.offset.iter().all(|v| v.is_finite()) {
        return Err(invalid("the drag offset is not finite — the record's reader would not read back what this writer writes"));
    }
    let (common, mut record, refs, strings, dxf, kind) = {
        let Some(EntityType::Extended(x)) = doc.get_entity(group) else {
            return Err(invalid("the label group was not found"));
        };
        let ExtendedEntityData::Arch(a) = &x.data else {
            return Err(invalid("the record is not a plan-production label group"));
        };
        let kind = PlanProdLabelGroupKind::of(a.dxf_name.as_str())
            .ok_or_else(|| invalid("the record is not a plan-production label group (this writer's delete takes the whole group; deleting a match line or view frame entity itself is not a captured form)"))?;
        let data = a.raw_dwg_data.clone().unwrap_or_default();
        let Some((record, start, end)) = a.label_group_record_at() else {
            return Err(invalid("the label group's record is not one this crate reads"));
        };
        if !reencodes(&data, &record, start, end) {
            return Err(invalid("the label group's record does not re-encode bit for bit"));
        }
        if drag.label >= record.labels.len() {
            return Err(invalid(
                "the drag's label index is outside the record's labels — removing one label from a group's record is not a captured form (the application deletes the whole group)",
            ));
        }
        let refs = a.typed_handles();
        if base_refs(kind, &refs).is_none() {
            return Err(invalid(
                "the record's reference list is not a plan-production label group's base form (a dragged label's saved anchor pair already sits in it, or the layout is another class's)",
            ));
        }
        (x.common.clone(), record, refs, a.decode().strings, kind.dxf(), kind)
    };
    record.labels[drag.label].overrides = vec![LabelOverride {
        blocks: vec![LabelOverrideBlock {
            words: (0, 0),
            bits: 0b00,
            rc: 8,
            properties: vec![LabelProperty { id: 2, set: 0xCC0, value: LabelValue::Offset(drag.offset) }],
        }],
    }];
    // The reference list: the dragged label's own unit carries in
    // place; a null anchor pair (soft 0, hard 0) is inserted
    // immediately after it (the captured form — nothing derived).
    let unit = kind.unit();
    let mut new_refs: Vec<_> = refs.iter().map(|r| if r.1 == 5 { hard_pointer(r.0) } else { soft_pointer(r.0) }).collect();
    let at = 4 + unit * drag.label + unit;
    new_refs.splice(at..at, [soft_pointer(0), hard_pointer(0)]);
    put_entity(doc, dxf, common, |w| {
        super::super::labels::write_record(w, &record);
    }, Body { refs: new_refs, strings })?;
    Ok(())
}

/// Removes an existing plan-production label group (`group`) from the
/// drawing — the application's deletion of a plan-production label (the
/// group's own `Erase`; a plan-production label group is ONE label, its
/// record's stored labels are the label's text components). The
/// captures (the matchlineedit lane's four stages, 2026-12-13) show
/// what that leaves in the file: the group's entity disappears and
/// nothing else changes — the labelled match lines and view frames
/// carry byte for byte, the plan-production view frame group keeps its
/// references, and no record names the group back, so no repair is
/// written and no derived record is removed (a plan-production label
/// group has no minor).
///
/// The record is qualified first (all-or-nothing): it must be one of
/// the two plan-production label group classes, decode losslessly and
/// re-encode bit for bit.
///
/// Refused, by name: a `group` that is not a civil record; a record of
/// another class — including the labelled `AECC_MATCHLINE` /
/// `AECC_VIEWFRAME` entities themselves (deleting one is not a
/// captured form); a record that is not one this crate reads or does
/// not re-encode bit for bit.
pub fn remove_plan_prod_label_group(doc: &mut CadDocument, group: Handle) -> Result<(), DxfError> {
    {
        let Some(EntityType::Extended(x)) = doc.get_entity(group) else {
            return Err(invalid("the label group was not found"));
        };
        let ExtendedEntityData::Arch(a) = &x.data else {
            return Err(invalid("the record is not a plan-production label group"));
        };
        if PlanProdLabelGroupKind::of(a.dxf_name.as_str()).is_none() {
            return Err(invalid("the record is not a plan-production label group (deleting the labelled match line or view frame entity itself is not a captured form)"));
        }
        let data = a.raw_dwg_data.clone().unwrap_or_default();
        let Some((record, start, end)) = a.label_group_record_at() else {
            return Err(invalid("the label group's record is not one this crate reads"));
        };
        if !reencodes(&data, &record, start, end) {
            return Err(invalid("the label group's record does not re-encode bit for bit"));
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
    use crate::classes::civil::KeyValue;
    use crate::io::dwg::{DwgReader, DwgWriter};

    /// The matchlineedit lane's guarded capture stages (2026-12-13),
    /// one typed edit each on the user's plan-production stages of the
    /// tutorial corpus's Plan Production-View Frames-Create.dwg. The
    /// tests below run only when the captures' folder is named.
    fn cap(name: &str) -> Option<CadDocument> {
        let dir = std::env::var_os("MATCHLINEEDIT_CAP_DIR").map(std::path::PathBuf::from)?;
        Some(DwgReader::from_file(dir.join(name)).expect("open capture").read().expect("parse capture"))
    }

    fn roundtrip(doc: &CadDocument, tag: &str) -> CadDocument {
        let path = std::env::temp_dir().join(format!("rt_plan_prod_edit_{tag}_{}.dwg", std::process::id()));
        DwgWriter::write_to_file(&path, doc).unwrap();
        let back = DwgReader::from_file(&path).unwrap().read().unwrap();
        std::fs::remove_file(&path).unwrap();
        back
    }

    fn arch(doc: &CadDocument, h: u64) -> crate::classes::arch::ArchEntityData {
        match doc.get_entity(Handle::new(h)) {
            Some(crate::entities::EntityType::Extended(e)) => match &e.data {
                crate::entities::ExtendedEntityData::Arch(a) => a.clone(),
                _ => panic!("handle {h:X} is not an arch entity"),
            },
            _ => panic!("handle {h:X} missing"),
        }
    }

    /// The record's bit range of one entity.
    fn record_bits(doc: &CadDocument, h: u64) -> (Vec<u8>, usize, usize) {
        let a = arch(doc, h);
        let (start, end) = {
            let raw = a.raw_dwg_data.clone().unwrap_or_default();
            match a.label_group_record_at() {
                Some((_, s, e)) => (s, e),
                None => panic!("handle {h:X}: no record"),
            }
        };
        (a.raw_dwg_data.unwrap_or_default(), start, end)
    }

    fn assert_bits_equal(want: &[u8], wstart: usize, wend: usize, got: &[u8], gstart: usize, gend: usize, what: &str) {
        assert_eq!(wend - wstart, gend - gstart, "{what}: record bit lengths differ");
        for i in 0..(wend - wstart) {
            let wb = (want[(wstart + i) / 8] >> (7 - (wstart + i) % 8)) & 1;
            let gb = (got[(gstart + i) / 8] >> (7 - (gstart + i) % 8)) & 1;
            assert_eq!(wb, gb, "{what}: record bit {i}");
        }
    }

    fn keys_of(doc: &CadDocument, h: u64, label: usize) -> Vec<(u32, KeyValue)> {
        let a = arch(doc, h);
        let Some((rec, _, _)) = a.label_group_record_at() else { panic!("no record on {h:X}") };
        rec.labels[label].node.keys.iter().map(|(k, v)| (*k, v.clone())).collect()
    }

    fn ids_of(doc: &CadDocument, h: u64, label: usize) -> Vec<u32> {
        let a = arch(doc, h);
        let Some((rec, _, _)) = a.label_group_record_at() else { panic!("no record on {h:X}") };
        rec.labels[label].node.ids.iter().copied().collect()
    }

    /// The captured match line drag (label 1 of the second group, the
    /// same-session pair L4b -> L4c) is reproduced: the written
    /// record's bits equal the captured record's bit for bit, the
    /// reference list is typed-equal, and the written entity re-reads.
    #[test]
    fn the_captured_match_line_drag_is_reproduced() {
        let Some(base) = cap("L4b_viewframes_1.dwg") else { return };
        let Some(target) = cap("L4c_viewframes_1.dwg") else { return };
        let captured = arch(&target, 0x4974);
        let offset = {
            let Some((rec, _, _)) = captured.label_group_record_at() else { panic!("target has no record") };
            let crate::classes::civil::LabelValue::Offset(o) = rec.labels[1].overrides[0].blocks[0].properties[0].value.clone() else {
                panic!("the captured override is not an offset");
            };
            o
        };
        let mut doc = base;
        set_plan_prod_label_group_drag(&mut doc, Handle::new(0x4974), &PlanProdLabelDrag { label: 1, offset }).expect("the drag writes");
        let (want_raw, wstart, wend) = record_bits(&target, 0x4974);
        let (got_raw, gstart, gend) = record_bits(&doc, 0x4974);
        assert_bits_equal(&want_raw, wstart, wend, &got_raw, gstart, gend, "match line drag record");
        assert_eq!(arch(&doc, 0x4974).typed_handles(), captured.typed_handles(), "reference lists differ");
        assert_eq!(arch(&doc, 0x4974).decode().strings, captured.decode().strings, "texts differ");
        // The written entity survives the crate's own save and re-read.
        let back = roundtrip(&doc, "ml_drag");
        let (back_raw, bstart, bend) = record_bits(&back, 0x4974);
        assert_bits_equal(&want_raw, wstart, wend, &back_raw, bstart, bend, "match line drag re-read");
        assert_eq!(arch(&back, 0x4974).typed_handles(), captured.typed_handles(), "re-read reference lists differ");
    }

    /// The captured view frame drag (label 0 of the group, the
    /// cross-session pair L4a -> L4e_2) is reproduced at typed
    /// equality: the application's save permutes each label's key ids'
    /// order (its own per-save churn, stated), so the keys carry in
    /// order, the ids as sets, and the override block exactly.
    #[test]
    fn the_captured_view_frame_drag_is_reproduced_typed() {
        let Some(base) = cap("L4a_viewframes_1.dwg") else { return };
        let Some(target) = cap("L4e_viewframes_2.dwg") else { return };
        let captured = arch(&target, 0x4970);
        let offset = {
            let Some((rec, _, _)) = captured.label_group_record_at() else { panic!("target has no record") };
            let crate::classes::civil::LabelValue::Offset(o) = rec.labels[0].overrides[0].blocks[0].properties[0].value.clone() else {
                panic!("the captured override is not an offset");
            };
            o
        };
        let mut doc = base;
        set_plan_prod_label_group_drag(&mut doc, Handle::new(0x4970), &PlanProdLabelDrag { label: 0, offset }).expect("the drag writes");
        let written = arch(&doc, 0x4970);
        let Some((wrec, _, _)) = written.label_group_record_at() else { panic!("written has no record") };
        let Some((trec, _, _)) = captured.label_group_record_at() else { panic!("target has no record") };
        assert_eq!(wrec.settings, trec.settings, "settings differ");
        assert_eq!(wrec.labels.len(), trec.labels.len());
        for (i, (w, t)) in wrec.labels.iter().zip(&trec.labels).enumerate() {
            assert_eq!(w.node.head, t.node.head, "label {i} head differs");
            assert_eq!(w.node.keys, t.node.keys, "label {i} keys differ");
            let mut wi: Vec<u32> = w.node.ids.iter().copied().collect();
            let mut ti: Vec<u32> = t.node.ids.iter().copied().collect();
            wi.sort_unstable();
            ti.sort_unstable();
            assert_eq!(wi, ti, "label {i} ids differ");
            assert_eq!(w.overrides, t.overrides, "label {i} overrides differ");
        }
        assert_eq!(written.typed_handles(), captured.typed_handles(), "reference lists differ");
        // The reader reads the written drag form back, frames intact.
        assert_eq!(written.view_frame_label_group().map(|g| g.frames), captured.view_frame_label_group().map(|g| g.frames));
    }

    /// The captured delete forms: removing a group leaves the class
    /// counts of the application's own next stage and the surviving
    /// records' bits untouched.
    #[test]
    fn the_captured_deletes_are_reproduced() {
        // L4a -> L4b: the first match line group goes.
        if let (Some(base), Some(target)) = (cap("L4a_viewframes_1.dwg"), cap("L4b_viewframes_1.dwg")) {
            let mut doc = base;
            remove_plan_prod_label_group(&mut doc, Handle::new(0x4973)).expect("the remove writes");
            let counts = |d: &CadDocument, class: &str| {
                d.entities().filter(|e| matches!(e, crate::entities::EntityType::Extended(x) if matches!(&x.data, crate::entities::ExtendedEntityData::Arch(a) if a.dxf_name == class))).count()
            };
            assert_eq!(counts(&doc, "AECC_MATCHLINE_LABEL_GROUP"), counts(&target, "AECC_MATCHLINE_LABEL_GROUP"));
            assert_eq!(counts(&doc, "AECC_MATCHLINE"), counts(&target, "AECC_MATCHLINE"));
            assert_eq!(counts(&doc, "AECC_VIEWFRAME_LABEL_GROUP"), counts(&target, "AECC_VIEWFRAME_LABEL_GROUP"));
            let (want, ws, we) = record_bits(&target, 0x4974);
            let (got, gs, ge) = record_bits(&doc, 0x4974);
            assert_bits_equal(&want, ws, we, &got, gs, ge, "surviving match line group");
        }
        // L4c -> L4d: the second match line group goes; L4e_2 -> L4e_3:
        // the view frame group goes.
        for (base_name, target_name, handle) in [
            ("L4c_viewframes_1.dwg", "L4d_viewframes_1.dwg", 0x4974),
            ("L4e_viewframes_2.dwg", "L4e_viewframes_3.dwg", 0x4970),
        ] {
            let (Some(base), Some(target)) = (cap(base_name), cap(target_name)) else { continue };
            let mut doc = base;
            remove_plan_prod_label_group(&mut doc, Handle::new(handle)).expect("the remove writes");
            let groups = |d: &CadDocument, class: &str| {
                d.entities().filter(|e| matches!(e, crate::entities::EntityType::Extended(x) if matches!(&x.data, crate::entities::ExtendedEntityData::Arch(a) if a.dxf_name == class))).count()
            };
            assert_eq!(groups(&doc, "AECC_MATCHLINE_LABEL_GROUP"), groups(&target, "AECC_MATCHLINE_LABEL_GROUP"), "{base_name}");
            assert_eq!(groups(&doc, "AECC_VIEWFRAME_LABEL_GROUP"), groups(&target, "AECC_VIEWFRAME_LABEL_GROUP"), "{base_name}");
            assert_eq!(groups(&doc, "AECC_MATCHLINE"), groups(&target, "AECC_MATCHLINE"), "{base_name}");
        }
    }

    /// The extended readers read the captured dragged forms back with
    /// the labels' objects intact.
    #[test]
    fn the_readers_read_the_captured_drag_forms() {
        if let Some(doc) = cap("L4c_viewframes_1.dwg") {
            let g = arch(&doc, 0x4974).match_line_label_group().expect("the dragged match line group reads");
            assert_eq!(g.record.labels.len(), 4);
            assert_eq!(g.match_lines, vec![0x4968, 0x496A, 0x496C, 0x496E]);
        }
        if let Some(doc) = cap("L4e_viewframes_2.dwg") {
            let g = arch(&doc, 0x4970).view_frame_label_group().expect("the dragged view frame group reads");
            assert_eq!(g.record.labels.len(), 5);
            assert_eq!(g.frames, vec![0x4967, 0x4969, 0x496B, 0x496D, 0x496F]);
        }
    }

    /// The writers refuse, by name, what the captures do not show.
    #[test]
    fn the_writers_refuse_by_name() {
        let Some(base) = cap("L4a_viewframes_1.dwg") else { return };
        let Some(dragged) = cap("L4c_viewframes_1.dwg") else { return };
        let offset = [1.0, 2.0, 0.0];
        // A match line entity itself is not a plan-production label
        // group: both writers refuse it (deleting the match line itself
        // is not a captured form).
        let mut doc = base.clone();
        assert!(matches!(
            set_plan_prod_label_group_drag(&mut doc, Handle::new(0x4968), &PlanProdLabelDrag { label: 0, offset }),
            Err(_)
        ));
        assert!(matches!(remove_plan_prod_label_group(&mut doc, Handle::new(0x4968)), Err(_)));
        // A missing handle.
        let mut doc = base.clone();
        assert!(matches!(remove_plan_prod_label_group(&mut doc, Handle::new(0x9999)), Err(_)));
        // A label index outside the record.
        let mut doc = base.clone();
        assert!(matches!(
            set_plan_prod_label_group_drag(&mut doc, Handle::new(0x4974), &PlanProdLabelDrag { label: 4, offset }),
            Err(_)
        ));
        // A non-finite offset.
        let mut doc = base;
        assert!(matches!(
            set_plan_prod_label_group_drag(&mut doc, Handle::new(0x4974), &PlanProdLabelDrag { label: 0, offset: [f64::NAN, 0.0, 0.0] }),
            Err(_)
        ));
        // A second drag: the group whose list already carries a dragged
        // label's saved anchor pair is not a base form.
        let mut doc = dragged;
        assert!(matches!(
            set_plan_prod_label_group_drag(&mut doc, Handle::new(0x4974), &PlanProdLabelDrag { label: 2, offset }),
            Err(_)
        ));
    }
}
