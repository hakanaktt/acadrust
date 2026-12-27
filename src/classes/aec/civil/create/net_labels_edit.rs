//! The pipe network's label update and delete writers — the
//! application's edits of an EXISTING network label record
//! (`AECC_PIPE_LABEL`, `AECC_STRUCTURE_LABEL`, `AECC_PIPE_PROFILE_LABEL`
//! or `AECC_SPANNING_PIPE_LABEL`): the label's text override and the
//! label's deletion.
//!
//! The captured application form (the labelcd2 lane's stages NP1–NSP2,
//! Civil 3D 2027, one typed edit each on a fresh scratch copy of the
//! tutorial corpus's Pipe Networks-3B.dwg, saved by the application
//! under a new name):
//!
//! * a text override (`Label.SetTextComponentOverride`) APPENDS the
//!   label one override block — words (0, 0), 2 bits 00, RC 8 ×
//!   property count, the text property (id 0x2C, set C0 0C) beside the
//!   id 0x2A byte — and the record's reference list gains the pair the
//!   #1294 lesson made the segment labels carry: a soft null and a
//!   hard pointer to the collector's text style (the label's slot 3
//!   collector owns it — the first `AECC_LABEL_TEXT_STYLE` in its
//!   reference stream). The pair's place is the class's own: appended
//!   after the part's hard slot for the pipe and structure plan
//!   labels (the list's end), after the part's hard slot for the
//!   spanning labels (before the member slots), and before the
//!   closing view slot for the pipe profile labels;
//! * the label's deletion (the label's own `Erase`) removes the record
//!   and nothing else changes — no class of the drawing names a
//!   network label back (the four erase stages' class sets).
//!
//! A drag or flip override on a network label is not on record — an
//! update whose blocks are not the captured text form is refused by
//! name.

use super::super::labels::LabelGroupRecord;
use super::super::net_labels::NetworkLabelKind;
use super::support::{hard_pointer, invalid, put_entity, soft_pointer, Body, Ref};
use crate::classes::aec::civil::{LabelOverride, LabelOverrideProperty, LabelOverrideValue};
use crate::entities::{EntityType, ExtendedEntityData};
use crate::error::DxfError;
use crate::types::Handle;
use crate::CadDocument;

/// A network label's update: the label's overrides — override → blocks →
/// properties, replacing the record's own (the application writes one
/// label per record; the text override's block joins or starts the
/// list, as the carried record and the capture give it).
#[derive(Debug, Clone, PartialEq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct NetworkLabelUpdate {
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

/// The typed overrides as the record's own blocks (the captured block
/// shape: words (0, 0), 2 bits 00, RC 8 × property count).
fn blocks_in(overrides: &[Vec<LabelOverrideProperty>]) -> Vec<crate::classes::aec::civil::LabelOverrideBlock> {
    overrides
        .iter()
        .map(|properties| crate::classes::aec::civil::LabelOverrideBlock {
            words: (0, 0),
            bits: 0b00,
            rc: (properties.len() * 8) as u8,
            properties: properties
                .iter()
                .map(|p| crate::classes::aec::civil::LabelProperty {
                    id: p.id,
                    set: p.set,
                    value: match &p.value {
                        LabelOverrideValue::Double(v) => crate::classes::aec::civil::LabelValue::Double(*v),
                        LabelOverrideValue::Byte(v) => crate::classes::aec::civil::LabelValue::Byte(*v),
                        LabelOverrideValue::Point(v) => crate::classes::aec::civil::LabelValue::Offset(*v),
                        LabelOverrideValue::Long(v) => crate::classes::aec::civil::LabelValue::Long(*v),
                        LabelOverrideValue::Text(t) => crate::classes::aec::civil::LabelValue::Text(t.clone()),
                        LabelOverrideValue::None => crate::classes::aec::civil::LabelValue::Ref,
                    },
                })
                .collect(),
        })
        .collect()
}

/// The captured text-override block's property ids: the text property
/// (id 0x2C = 44) and the byte beside it (id 0x2A = 42). An update
/// carrying anything else is not the captured form.
fn text_property(update: &NetworkLabelUpdate) -> bool {
    update
        .overrides
        .iter()
        .flatten()
        .flatten()
        .any(|p| p.id == 44)
}

/// Whether the update carries a property that is neither the captured
/// text form nor one of the record's own carried properties (a carried
/// block is the record's own value; a drag, flip or other NEW override
/// on a network label has no capture).
fn carries_other(update: &NetworkLabelUpdate, record: &LabelGroupRecord) -> bool {
    let carried: Vec<LabelOverrideProperty> = record
        .labels
        .iter()
        .flat_map(|l| &l.overrides)
        .flat_map(|o| &o.blocks)
        .flat_map(|b| &b.properties)
        .filter_map(|p| {
            Some(LabelOverrideProperty {
                id: p.id,
                set: p.set,
                value: match &p.value {
                    crate::classes::aec::civil::LabelValue::Double(v) => LabelOverrideValue::Double(*v),
                    crate::classes::aec::civil::LabelValue::Byte(v) => LabelOverrideValue::Byte(*v),
                    crate::classes::aec::civil::LabelValue::Offset(v) => LabelOverrideValue::Point(*v),
                    crate::classes::aec::civil::LabelValue::Long(v) => LabelOverrideValue::Long(*v),
                    crate::classes::aec::civil::LabelValue::Text(t) => LabelOverrideValue::Text(t.clone()),
                    crate::classes::aec::civil::LabelValue::Ref => LabelOverrideValue::None,
                    crate::classes::aec::civil::LabelValue::Point(v) => LabelOverrideValue::Point(*v),
                    crate::classes::aec::civil::LabelValue::Long25(v) => LabelOverrideValue::Long(*v),
                    crate::classes::aec::civil::LabelValue::Byte26(v) => LabelOverrideValue::Byte(*v),
                },
            })
        })
        .collect();
    let same = |a: &LabelOverrideProperty, b: &LabelOverrideProperty| -> bool {
        a.id == b.id
            && a.set == b.set
            && match (&a.value, &b.value) {
                (LabelOverrideValue::Text(x), LabelOverrideValue::Text(y)) => x == y,
                (LabelOverrideValue::Byte(x), LabelOverrideValue::Byte(y)) => x == y,
                (LabelOverrideValue::Double(x), LabelOverrideValue::Double(y)) => x == y,
                (LabelOverrideValue::Long(x), LabelOverrideValue::Long(y)) => x == y,
                (LabelOverrideValue::Point(x), LabelOverrideValue::Point(y)) => x == y,
                (LabelOverrideValue::None, LabelOverrideValue::None) => true,
                _ => false,
            }
    };
    update
        .overrides
        .iter()
        .flatten()
        .flatten()
        .any(|p| p.id != 44 && p.id != 42 && !carried.iter().any(|c| same(p, c)))
}

/// Whether `handle` is a text style object (`AECC_LABEL_TEXT_STYLE`).
fn is_text_style(doc: &CadDocument, handle: u64) -> bool {
    matches!(
        doc.objects.get(&Handle::new(handle)),
        Some(crate::objects::ObjectType::Civil(a)) if a.dxf_name == "AECC_LABEL_TEXT_STYLE"
    )
}

/// The application's text-style anchor for a text-overridden network
/// label: the first `AECC_LABEL_TEXT_STYLE` in the reference stream of
/// the label's slot-3 collector style (the captured form: NP1's 0x4E5,
/// NS1's 0x930, NPP1's 0x4E5, NSP1's 0x92E). Refused, by name, when
/// the collector slot is null or not a label collector style this
/// crate reads, or the collector names no text style.
fn text_style_anchor(doc: &CadDocument, refs: &[(u64, u8)]) -> Result<u64, DxfError> {
    let collector = refs
        .get(3)
        .filter(|(_, code)| *code == 5)
        .map(|(h, _)| *h)
        .ok_or_else(|| {
            invalid(
                "the label's slot 3 is null or not a hard reference; the application's text-style anchor is not derivable (capture: an application save of a text-overridden network label with a null collector slot)",
            )
        })?;
    let Some(crate::objects::ObjectType::Civil(style)) = doc.objects.get(&Handle::new(collector)) else {
        return Err(invalid(
            "the label's collector style is not a civil object this crate reads; the application's text-style anchor is not derivable",
        ));
    };
    if style.dxf_name != "AECC_LABEL_COLLECTOR_STYLE" {
        return Err(invalid(
            "the label's slot 3 is not a label collector style; the application's text-style anchor is not derivable",
        ));
    }
    style
        .typed_handles()
        .iter()
        .find(|r| is_text_style(doc, r.0))
        .map(|r| r.0)
        .ok_or_else(|| {
            invalid(
                "the label's collector style names no text style this crate reads; the application's text-style anchor is not derivable (capture: an application save of a text-overridden network label whose collector owns no text style)",
            )
        })
}

/// The text-override pair's place in the reference list (the captured
/// forms): appended at the end for the pipe and structure plan labels,
/// and after the part's hard slot (index 5, before the member slots)
/// for the spanning labels. The pipe profile labels carry the anchor
/// alone, without a leading soft null, before their closing view slot
/// (index 8) — the class's own captured form.
fn anchor_position(kind: NetworkLabelKind, refs: &[Ref]) -> usize {
    match kind {
        NetworkLabelKind::Pipe | NetworkLabelKind::Structure => refs.len(),
        NetworkLabelKind::SpanningPipe => 5,
        NetworkLabelKind::PipeProfile | NetworkLabelKind::StructureProfile => 8,
    }
}

/// Whether the class's captured anchor form carries the leading soft
/// null beside the hard text-style slot (every class but the profile
/// labels — the pipe profile's and the structure profile's carry the
/// anchor alone).
fn anchor_with_soft_null(kind: NetworkLabelKind) -> bool {
    !matches!(kind, NetworkLabelKind::PipeProfile | NetworkLabelKind::StructureProfile)
}

/// Rewrites the label of an existing network label record (`label`) with
/// `update` — the application's per-label text override. The record's
/// class stream around the label (the head, the settings, the class
/// run), its other reference slots, texts, handle, owner and layer
/// carry.
///
/// The record is qualified first: it must be a network label and decode
/// losslessly and re-encode bit for bit, and it must carry exactly one
/// label (the form every recorded network label stores).
///
/// Refused, by name: a `label` that is not a civil record; a record of
/// another class; a record that is not one this crate reads or does not
/// re-encode bit for bit; a record that stores a different label count;
/// an update whose properties are not the captured text form (a drag,
/// flip or other override on a network label has no capture); and a
/// text override whose anchor is not derivable.
pub fn set_network_label(doc: &mut CadDocument, label: Handle, update: &NetworkLabelUpdate) -> Result<(), DxfError> {
    let (common, mut record, refs, strings, dxf, kind) = {
        let Some(EntityType::Extended(x)) = doc.get_entity(label) else {
            return Err(invalid("the network label was not found"));
        };
        let ExtendedEntityData::Civil(a) = &x.data else {
            return Err(invalid("the record is not a network label"));
        };
        let kind = NetworkLabelKind::of_dxf_name(a.dxf_name.as_str())
            .ok_or_else(|| invalid("the record is not a network label"))?;
        let data = a.raw_dwg_data.clone().unwrap_or_default();
        let Some((record, start, end)) = a.label_group_record_at() else {
            return Err(invalid("the network label's record is not one this crate reads"));
        };
        if !reencodes(&data, &record, start, end) {
            return Err(invalid("the network label's record does not re-encode bit for bit"));
        }
        if record.labels.len() != 1 {
            return Err(invalid("the network label's record does not store one label"));
        }
        (x.common.clone(), record, a.typed_handles(), a.decode().strings, a.dxf_name.clone(), kind)
    };
    if carries_other(update, &record) {
        return Err(invalid(
            "the update carries a property that is not the captured text-override form (ids 0x2C and 0x2A); a drag, flip or other override on a network label has no capture (capture: an application save of a dragged network label)",
        ));
    }
    let mut body_refs: Vec<_> = refs
        .iter()
        .map(|r| if r.1 == 5 { hard_pointer(r.0) } else { soft_pointer(r.0) })
        .collect();
    if text_property(update) && !refs.iter().any(|r| r.1 == 5 && is_text_style(doc, r.0)) {
        let anchor = text_style_anchor(doc, &refs)?;
        let at = anchor_position(kind, &body_refs);
        if anchor_with_soft_null(kind) {
            body_refs.insert(at, soft_pointer(0));
            body_refs.insert(at + 1, hard_pointer(anchor));
        } else {
            body_refs.insert(at, hard_pointer(anchor));
        }
    }
    record.labels[0].overrides = update
        .overrides
        .iter()
        .map(|blocks| LabelOverride { blocks: blocks_in(blocks) })
        .filter(|o| !o.blocks.is_empty())
        .collect();
    put_entity(doc, &dxf, common, |w| super::super::labels::write_record(w, &record), Body { refs: body_refs, strings })?;
    Ok(())
}

/// Reassigns the label style of an existing network label (`label` — a
/// pipe plan, structure plan, pipe profile, structure profile or
/// spanning pipe label) to `style` — the application's restyle of such
/// a label (the appcheck3 round's stage P2: the five created labels'
/// style references swap, the pipe-shaped ones within the pipe styles,
/// the structure-shaped ones within the structure styles, and the
/// records' class body, other reference slots, texts, handle, owner and
/// layer carry — each restyled record is as long as the one it
/// replaces).
///
/// Only the record's style reference slot changes: the fourth reference
/// (index 3), a hard one, in every one of the five classes' captured
/// and corpus records.
///
/// `style` must resolve to a label collector style record
/// (`AECC_LABEL_COLLECTOR_STYLE`) of the label's kind in the same
/// drawing. The kind is the record's own field: the label's settings
/// carry one reference key (`style_key` of the reader) that names the
/// kind's label style collection in the drawing's labels tree —
/// `0x0F00B43B` for the pipe-shaped classes, `0x0F00B43C` for the
/// structure-shaped ones, the same keys as the collection keys of the
/// crate's own new-style chains (`PIPE_PLANPROF.chain = &[317,
/// 0x0F00B43B]`, class "AeccDbPipe"; `ST_STYLE.chain = &[318,
/// 0x0F00B43C]`, class "AeccDbStructure"). The style must sit in that
/// collection node, the tree walked the way the crate's new-style
/// writer walks it (`add_new_label_style`: the styles root's label
/// node, then the chain's keys down to the collection) and the
/// membership read the way [`add_label_style`](super::label_style::add_label_style)
/// reads its collection. (Measured on the appcheck3 stage: the pipe
/// collection holds 4E4 and 1068, the structure collection holds 4E0
/// and 92F; the style records themselves name their labelled class —
/// "AeccDbPipe" / "AeccDbStructure" — the class text slot the
/// new-style writer writes.)
///
/// The record is qualified first, the update writers' rule: it must be
/// a network label and decode losslessly and re-encode bit for bit,
/// and it must store exactly one label. The rewrite is all-or-nothing:
/// the entity is encoded in full before it replaces the record.
///
/// Refused, by name: a `label` that is not a civil record; a record of
/// another class; a record that is not one this crate reads or does
/// not re-encode bit for bit; a record that stores a different label
/// count; a `style` the document does not hold; a style that is not a
/// label collector style; a label whose style key is not a network
/// label collection key; a drawing without the labels tree or without
/// the kind's collection; a style that is not in the label's kind's
/// style collection; and a label whose style slot is not the class's
/// hard style reference.
pub fn set_network_label_style(doc: &mut CadDocument, label: Handle, style: Handle) -> Result<(), DxfError> {
    // The style is qualified before the label is read: it must be in
    // the drawing and a label collector style record.
    match super::support::object(doc, style) {
        Some(a) if a.dxf_name == "AECC_LABEL_COLLECTOR_STYLE" => {}
        Some(_) => return Err(invalid("the style is not a label collector style record")),
        None => return Err(invalid("the style is not in the drawing")),
    }
    let (common, record, refs, strings, dxf, style_key) = {
        let Some(EntityType::Extended(x)) = doc.get_entity(label) else {
            return Err(invalid("the network label was not found"));
        };
        let ExtendedEntityData::Civil(a) = &x.data else {
            return Err(invalid("the record is not a network label"));
        };
        if NetworkLabelKind::of_dxf_name(a.dxf_name.as_str()).is_none() {
            return Err(invalid("the record is not a network label"));
        }
        let data = a.raw_dwg_data.clone().unwrap_or_default();
        let Some((record, start, end)) = a.label_group_record_at() else {
            return Err(invalid("the network label's record is not one this crate reads"));
        };
        if !reencodes(&data, &record, start, end) {
            return Err(invalid("the network label's record does not re-encode bit for bit"));
        }
        if record.labels.len() != 1 {
            return Err(invalid("the network label's record does not store one label"));
        }
        let style_key = a
            .network_part_label()
            .ok_or_else(|| invalid("the network label's record does not decode"))?
            .style_key;
        let refs = a.typed_handles().iter().map(|r| (r.0, r.1)).collect::<Vec<_>>();
        if refs.get(3).map(|r| r.1) != Some(5) {
            return Err(invalid(
                "the label's style slot is not the class's hard style reference (the fourth reference); no captured form locates the style then",
            ));
        }
        (x.common.clone(), record, refs, a.decode().strings, a.dxf_name.clone(), style_key)
    };
    // The kind's collection: the record's style key names it; the
    // chain's keys walk the labels tree down to it.
    let chain: &[i32] = match style_key {
        0x0F00_B43B => super::label_style_more_kinds::PIPE_PLANPROF.chain,
        0x0F00_B43C => super::label_style_more_kinds::ST_STYLE.chain,
        k => return Err(invalid(&format!("the label's style key {k:#x} is not a network label collection key this crate reads"))),
    };
    let styles = super::support::root_node(doc, super::tree::KEY_STYLES).ok_or_else(|| invalid("the drawing has no style tree"))?;
    let labels = super::support::read_node(doc, styles)
        .and_then(|n| n.children.iter().find(|c| c.0 == super::labels::KEY_LABELS).map(|c| Handle::new(c.1)))
        .ok_or_else(|| invalid("the drawing has no label node in its style tree"))?;
    let mut level = labels;
    for &k in chain {
        level = super::support::read_node(doc, level)
            .and_then(|n| n.children.iter().find(|c| c.0 == k).map(|c| Handle::new(c.1)))
            .ok_or_else(|| invalid("the drawing has no label style collection of the label's kind"))?;
    }
    let collection = super::support::read_node(doc, level)
        .ok_or_else(|| invalid("the label's kind's style collection cannot be read"))?;
    if !collection.children.iter().any(|c| c.1 == style.value()) {
        return Err(invalid(
            "the style is not a label style of the label's kind (it is not in the kind's label style collection)",
        ));
    }
    let body_refs = refs
        .iter()
        .enumerate()
        .map(|(i, r)| {
            let h = if i == 3 { style.value() } else { r.0 };
            if r.1 == 5 {
                hard_pointer(h)
            } else {
                soft_pointer(h)
            }
        })
        .collect();
    // the class body carries unchanged: the application's restyled
    // record re-encodes identically to the record it replaces
    put_entity(doc, &dxf, common, |w| super::super::labels::write_record(w, &record), Body { refs: body_refs, strings })?;
    Ok(())
}

/// Removes an existing network label (`label` — a pipe plan, structure
/// plan, pipe profile, structure profile or spanning pipe label) from
/// the drawing — the application's deletion of such a label (the
/// label's own `Erase`). The captures (the labelcd2 lane's stages
/// NP2–NSP2, one per class) show what that leaves in the file: the
/// label's record disappears, no other entity class changes, and
/// nothing names the label back.
///
/// The record is qualified first, the update writers' rule: it must be
/// a network label and decode losslessly and re-encode bit for bit.
///
/// Refused, by name: a `label` that is not a civil record; a record of
/// another class; a record that is not one this crate reads or does not
/// re-encode bit for bit.
pub fn remove_network_label(doc: &mut CadDocument, label: Handle) -> Result<(), DxfError> {
    {
        let Some(EntityType::Extended(x)) = doc.get_entity(label) else {
            return Err(invalid("the network label was not found"));
        };
        let ExtendedEntityData::Civil(a) = &x.data else {
            return Err(invalid("the record is not a network label"));
        };
        if NetworkLabelKind::of_dxf_name(a.dxf_name.as_str()).is_none() {
            return Err(invalid("the record is not a network label"));
        }
        let data = a.raw_dwg_data.clone().unwrap_or_default();
        let Some((record, start, end)) = a.label_group_record_at() else {
            return Err(invalid("the network label's record is not one this crate reads"));
        };
        if !reencodes(&data, &record, start, end) {
            return Err(invalid("the network label's record does not re-encode bit for bit"));
        }
    }
    if doc.remove_entity(label).is_none() {
        return Err(invalid("the network label was not found"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::io::dwg::{DwgReader, DwgWriter};

    fn open(name: &str, dir: &std::path::Path) -> CadDocument {
        DwgReader::from_file(dir.join(name)).unwrap().read().unwrap()
    }

    /// The carrier drawing, from the D013 corpus (`ACADRUST_CIVIL_TUTORIALS_DIR`).
    fn base() -> CadDocument {
        let dir = std::env::var_os("ACADRUST_CIVIL_TUTORIALS_DIR").expect("corpus dir");
        open("Pipe Networks-3B.dwg", std::path::Path::new(&dir))
    }

    fn record_of(doc: &CadDocument, handle: u64) -> (LabelGroupRecord, Vec<(u64, u8)>, String, String) {
        doc.entities()
            .find_map(|e| match e {
                EntityType::Extended(x) if x.common.handle.value() == handle => match &x.data {
                    ExtendedEntityData::Civil(a) => Some((
                        a.label_group_record_at().unwrap().0,
                        a.typed_handles().iter().map(|r| (r.0, r.1)).collect(),
                        a.decode().strings.join("|"),
                        a.dxf_name.clone(),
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

    /// The captured text-override block (ids 0x2C and 0x2A, set C0 0C).
    fn text_block() -> Vec<LabelOverrideProperty> {
        vec![
            LabelOverrideProperty { id: 44, set: 0x0CC0, value: LabelOverrideValue::Text("ZZCR\0".to_owned()) },
            LabelOverrideProperty { id: 42, set: 0x0CC0, value: LabelOverrideValue::Byte(1) },
        ]
    }

    /// The captured application stages (the LABELCD2_CAP_DIR NP1–NSP2
    /// drawings): the update writer's one-edit records equal the
    /// application's edited records — the record's decode, its
    /// reference slots (the text-style pair in the class's own place)
    /// and its texts — and the removals reproduce the application's
    /// after-record (the file's entity set, the label classes' counts).
    /// The edits survive a file round trip. Skipped without the
    /// captures.
    #[test]
    fn captured_application_stages_update_and_remove_like_the_application() {
        let Some(dir) = std::env::var_os("LABELCD2_CAP_DIR").map(std::path::PathBuf::from) else { return };
        let dir = dir.as_path();
        // (handle, change stage, delete stage, carried blocks)
        let cases: [(u64, &str, &str, Vec<Vec<LabelOverrideProperty>>); 4] = [
            (0x1078, "NP1.dwg", "NP2.dwg", vec![text_block()]),
            (0x106C, "NS1.dwg", "NS2.dwg", vec![text_block()]),
            (
                0x1067,
                "NPP1.dwg",
                "NPP2.dwg",
                vec![
                    vec![
                        LabelOverrideProperty { id: 53, set: 0x0064, value: LabelOverrideValue::Double(0.0) },
                        LabelOverrideProperty { id: 51, set: 0x0064, value: LabelOverrideValue::Long(0) },
                    ],
                    text_block(),
                ],
            ),
            (0x106B, "NSP1.dwg", "NSP2.dwg", vec![text_block()]),
        ];
        for (handle, change, delete, overrides) in cases {
            // The update: the writer's record equals the application's.
            let stage = open(change, dir);
            let mut doc = base();
            let h = handle_of(&doc, handle);
            set_network_label(&mut doc, h, &NetworkLabelUpdate { overrides: vec![overrides.clone()] }).unwrap();
            let (got, refs, strings, _) = record_of(&doc, handle);
            let (want, want_refs, want_strings, _) = record_of(&stage, handle);
            assert_eq!(got, want, "{change}: the edit's record");
            assert_eq!(refs, want_refs, "{change}: the edit's reference slots");
            assert_eq!(strings, want_strings, "{change}: the edit's texts");
            // The edit survives a file round trip.
            let path = std::env::temp_dir().join(format!("rt_netedit_{}_{}.dwg", handle, std::process::id()));
            DwgWriter::write_to_file(&path, &doc).unwrap();
            let back = DwgReader::from_file(&path).unwrap().read().unwrap();
            std::fs::remove_file(&path).unwrap();
            let (back_record, ..) = record_of(&back, handle);
            assert_eq!(back_record, got, "{change}: the edit survives a file round trip");
            // The record's own bits equal in place: the writer's raw
            // bits over its record's range equal the application's raw
            // bits over the stage record's range (the body outside the
            // record range is the application's save churn, the #1029
            // precedent — stated, not written).
            let range_of = |d: &CadDocument, handle: u64| {
                d.entities()
                    .find_map(|e| match e {
                        EntityType::Extended(x) if x.common.handle.value() == handle => match &x.data {
                            ExtendedEntityData::Civil(a) => Some((
                                a.raw_dwg_data.clone().unwrap(),
                                a.label_group_record_at().map(|(_, s, e)| (s, e)).unwrap(),
                            )),
                            _ => None,
                        },
                        _ => None,
                    })
                    .unwrap()
            };
            let (mine_raw, (ms, me)) = range_of(&doc, handle);
            let (apps_raw, (as_, ae)) = range_of(&stage, handle);
            assert_eq!(me - ms, ae - as_, "{change}: the record's bit length");
            assert!(
                (0..me - ms).all(|i| (mine_raw[(ms + i) / 8] >> (7 - (ms + i) % 8)) & 1 == (apps_raw[(as_ + i) / 8] >> (7 - (as_ + i) % 8)) & 1),
                "{change}: the record's bits equal the application's in place"
            );
            // The removal: the label gone, the file's entity set equal.
            let mut doc = base();
            let h = handle_of(&doc, handle);
            remove_network_label(&mut doc, h).unwrap();
            let after = open(delete, dir);
            let count = |d: &CadDocument| d.entities().count();
            let label_count = |d: &CadDocument| {
                d.entities()
                    .filter(|e| matches!(e, EntityType::Extended(x) if matches!(&x.data, ExtendedEntityData::Civil(a) if NetworkLabelKind::of_dxf_name(a.dxf_name.as_str()).is_some())))
                    .count()
            };
            assert_eq!(count(&doc), count(&after), "{delete}: the removal leaves the file's entity set");
            assert_eq!(label_count(&doc), label_count(&after), "{delete}: the removal's label set");
            assert!(doc.get_entity(h).is_none(), "{delete}: the target is gone");
        }
    }

    /// The writers refuse by name: a handle that is not a civil record,
    /// a record of another class, and a record that does not re-encode
    /// bit for bit; an update that is not the captured text form; and a
    /// text override whose anchor is not derivable. Without the
    /// captures the corrupt-record refusals cannot be staged; skip.
    #[test]
    fn the_network_writers_refuse_by_name() {
        if std::env::var_os("LABELCD2_CAP_DIR").is_none() {
            return;
        }
        let mut doc = base();
        let other = doc
            .entities()
            .find_map(|e| match e {
                EntityType::Extended(x) => match &x.data {
                    ExtendedEntityData::Civil(a) if NetworkLabelKind::of_dxf_name(a.dxf_name.as_str()).is_none() => Some(x.common.handle),
                    _ => None,
                },
                _ => None,
            })
            .unwrap();
        // Not a civil record, and a record of another class.
        let text = NetworkLabelUpdate { overrides: vec![vec![text_block()]] };
        assert!(matches!(set_network_label(&mut doc, Handle::new(0xDEAD), &text), Err(_)));
        assert!(matches!(set_network_label(&mut doc, other, &text), Err(_)));
        assert!(matches!(remove_network_label(&mut doc, Handle::new(0xDEAD)), Err(_)));
        assert!(matches!(remove_network_label(&mut doc, other), Err(_)));
        // An update that is not the captured text form (a drag's id-2
        // offset property): refused with the capture named.
        let drag = NetworkLabelUpdate {
            overrides: vec![vec![vec![LabelOverrideProperty { id: 2, set: 0x0CC0, value: LabelOverrideValue::Point([1.0, 2.0, 0.0]) }]]],
        };
        let h = handle_of(&doc, 0x1078);
        assert!(matches!(set_network_label(&mut doc, h, &drag), Err(_)));
        // A corrupt record: a flipped bit in the raw body.
        let a = doc
            .entities()
            .find_map(|e| match e {
                EntityType::Extended(x) if x.common.handle.value() == 0x1078 => match &x.data {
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
        assert!(matches!(set_network_label(&mut doc, h, &text), Err(_)));
        assert!(matches!(remove_network_label(&mut doc, h), Err(_)));
    }
}
