//! The sample line labeling writer — `AECC_SAMPLELINE_LABELING`
//! (`AeccDbSampleLineLabeling`), the sample line group's label set
//! over the group's sample lines (read by the shared label grammar,
//! [`label_group_record`](crate::classes::aec::civil::ToolsetEntity::label_group_record)).
//! Two writers: [`add_sample_line_labeling`], the application's
//! create (one labeling record for the group, one label node per
//! sample line), and [`remove_sample_line_labeling`], the `Erase()` —
//! proved against the row-65 `sl65` capture. The class is already in
//! every captured drawing's table (the corpus holds sample line
//! labelings), so the create registers nothing.

use super::label_group_edit::reencodes;
use super::support::*;
use crate::classes::aec::civil::{
    KeyValue, LabelGroupLabel, LabelGroupRecord, LabelGroupSettings, LabelNode, LabelOverride,
    LabelOverrideBlock, LabelProperty, LabelValue,
};
use crate::entities::{EntityCommon, EntityType, ExtendedEntityData};
use crate::error::DxfError;
use crate::types::Handle;
use crate::CadDocument;

/// The class and texts, measured from the sl65 capture: the dxf name,
/// the class text (`AeccImp` + the class's own suffix — the corpus's
/// label rule), three empties — four strings in total.
const SLL_CLASS_DXF: &str = "AECC_SAMPLELINE_LABELING";
const SLL_CLASS_TEXT: &str = "AeccImpSampleLineLabeling";
const SLL_EMPTY_TEXTS: usize = 3;

/// The record's class run — the one byte (7 bits) the application's
/// created record carries after the settings (the sl65 capture's
/// residual; carried, not derived — the create's named gap, as the
/// station elevation's above; the shared range reader reads the
/// capture's range form — flags 7, 0.0, 0.0 — from these bytes).
const SLL_RUN: [u8; 1] = [244];

/// The recorded run's bit length (7 bits).
const SLL_RUN_BITS: usize = 7;

/// Each label node's one stamped key: the `0x1A02A054` byte, the
/// identity value the corpus stamps in every node of the capture's 32
/// (the create's named gap — no create computes it).
const SLL_NODE_KEY: u32 = 0x1A02_A054;

/// The label set's reference key in the settings (the reader reads the
/// settings' one `0x..` key only).
const SLL_SETTINGS_KEY: u32 = 0x1002_A00F;

/// The label node head shared by every label (the capture's).
const SLL_NODE_HEAD: (u8, u8, u32) = (0, 1, 45056);

/// The fields an update writer carries or rewrites over a qualified
/// sample line labeling: the entity's common part, the decoded record,
/// the reference list as `(handle, flag)` pairs and the class texts.
type SampleLineQualified = (EntityCommon, LabelGroupRecord, Vec<(u64, u8)>, Vec<String>);

/// Qualifies `label` as a sample line labeling the crate reads and can
/// re-encode bit for bit (the writers' all-or-nothing gate), and
/// returns the fields the writers carry or rewrite.
fn qualify_sample_line_labeling(doc: &CadDocument, label: Handle) -> Result<SampleLineQualified, DxfError> {
    let Some(EntityType::Extended(x)) = doc.get_entity(label) else {
        return Err(invalid("the sample line labeling was not found"));
    };
    let ExtendedEntityData::Civil(a) = &x.data else {
        return Err(invalid("the record is not a sample line labeling"));
    };
    if a.dxf_name != SLL_CLASS_DXF {
        return Err(invalid("the record is not a sample line labeling"));
    }
    let Some((record, start, end)) = a.label_group_record_at() else {
        return Err(invalid("the sample line labeling's record is not one this crate reads"));
    };
    let data = a.raw_dwg_data.clone().unwrap_or_default();
    if !reencodes(&data, &record, start, end) {
        return Err(invalid("the sample line labeling's record does not re-encode bit for bit"));
    }
    Ok((x.common.clone(), record, a.typed_handles(), a.decode().strings))
}

/// Writes a sample line labeling for the sample line group `group`
/// with `style`, one label node per entry of `sample_lines` (the
/// group's own sample lines — the application's create enumerates
/// them off the group; the enumeration itself is not a captured form,
/// so the writer takes the group's sample lines as named handles and
/// pairs each with the group in the reference list, the capture's
/// `(sample line/soft, group/hard)` pairs), on `layer` (the drawing's
/// default when `None`).
///
/// The record is the shared label grammar's form: the header (the
/// plain 6-bit tag `0b010010`, no guid — the created record's 16 guid
/// bytes are zero — the `0x00FFFFFF` word and the `0b010` trailing
/// bits), one label per sample line — each node the single stamped
/// key ([`SLL_NODE_KEY`], head [`SLL_NODE_HEAD`]) and no overrides,
/// the capture's created form — the settings with the label set's
/// reference key (`0x1002A00F`, words (69, 1), the four setting
/// doubles), the class's 7-bit run carried verbatim ([`SLL_RUN`]),
/// and the `B, BS 0x04BE` close. No text-override block: the
/// capture's restyle stage offers the group's `ICommonLabel` no text
/// component ids (the update writer's named constraint).
///
/// The reference list is the sample line labeling's own form: two
/// leading nulls, the group soft (slot 2), the label style hard (slot
/// 3), then per sample line the `(sample line soft, group hard)` pair
/// — the capture's 68 slots for 32 sample lines.
///
/// Refused, by name: a `group` that is not an `AECC_SAMPLE_LINE_GROUP`,
/// a `style` that is not a civil object this crate reads, a
/// `sample_lines` entry that is not an `AECC_SAMPLE_LINE`, an empty
/// `sample_lines` (no captured create makes one), and an unknown layer.
pub fn add_sample_line_labeling(
    doc: &mut CadDocument,
    group: Handle,
    style: Handle,
    sample_lines: &[Handle],
    layer: Option<&str>,
) -> Result<Handle, DxfError> {
    if sample_lines.is_empty() {
        return Err(invalid("no sample lines named — the capture's create always labels the group's lines"));
    }
    let Some(EntityType::Extended(x)) = doc.get_entity(group) else {
        return Err(invalid("the label's group is not an AECC_SAMPLE_LINE_GROUP"));
    };
    let ExtendedEntityData::Civil(a) = &x.data else {
        return Err(invalid("the label's group is not an AECC_SAMPLE_LINE_GROUP"));
    };
    if a.dxf_name != "AECC_SAMPLE_LINE_GROUP" {
        return Err(invalid("the label's group is not an AECC_SAMPLE_LINE_GROUP"));
    }
    for &line in sample_lines {
        let Some(EntityType::Extended(x)) = doc.get_entity(line) else {
            return Err(invalid("a named sample line is not an AECC_SAMPLE_LINE"));
        };
        let ExtendedEntityData::Civil(a) = &x.data else {
            return Err(invalid("a named sample line is not an AECC_SAMPLE_LINE"));
        };
        if a.dxf_name != "AECC_SAMPLE_LINE" {
            return Err(invalid("a named sample line is not an AECC_SAMPLE_LINE"));
        }
    }
    if object(doc, style).is_none() {
        return Err(invalid("the label's style is not a civil object this crate reads"));
    }
    let layer = layer.unwrap_or("0");
    let layer_handle = doc
        .layers
        .get(layer)
        .map(|l| l.handle)
        .ok_or_else(|| invalid("layer does not exist"))?;
    let common = EntityCommon {
        handle: doc.allocate_handle(),
        owner_handle: doc.header.model_space_block_handle,
        layer: layer.into(),
        layer_handle: Some(layer_handle),
        ..EntityCommon::default()
    };
    let handle = common.handle;
    let mut refs = vec![
        soft_pointer(0),
        soft_pointer(0),
        soft_pointer(group.value()),
        hard_pointer(style.value()),
    ];
    for line in sample_lines {
        refs.push(soft_pointer(line.value()));
        refs.push(hard_pointer(group.value()));
    }
    put_entity(doc, SLL_CLASS_DXF, common, |w| {
        let record = LabelGroupRecord {
            tag: 0b01_0010,
            tag_bits: None,
            guid: [0; 16],
            word: 0x00FF_FFFF,
            bits: 0b010,
            form_byte: None,
            class_word: 0x1002_5F04,
            labels: sample_lines
                .iter()
                .map(|_| LabelGroupLabel {
                    node: LabelNode {
                        keys: vec![(SLL_NODE_KEY, KeyValue::Byte(0))],
                        head: SLL_NODE_HEAD,
                        ids: vec![SLL_NODE_KEY],
                        nested: Vec::new(),
                    },
                    overrides: Vec::new(),
                })
                .collect(),
            settings: LabelGroupSettings {
                keys: vec![(SLL_SETTINGS_KEY, KeyValue::None)],
                words: (69, 1),
                doubles: [0.0, 0.0, 0.083_333_333_333_333_33, 0.166_666_666_666_666_66],
                stagger: 0,
            },
            residual: SLL_RUN.into(),
            residual_bits: SLL_RUN_BITS,
            close: false,
        };
        crate::classes::aec::civil::labels::write_record(w, &record);
    }, Body {
        refs,
        strings: std::iter::once(SLL_CLASS_TEXT.to_string())
            .chain(std::iter::repeat_n(String::new(), SLL_EMPTY_TEXTS))
            .collect(),
    })?;
    Ok(handle)
}

/// Removes an existing sample line labeling (`label`) from the drawing
/// — the application's `Erase()` on such a labeling. All-or-nothing:
/// the labeling is qualified first (class, lossless decode, bit-exact
/// re-encode, as in [`qualify_sample_line_labeling`]), so a refusal
/// leaves the drawing untouched. The capture's erase (`LN_sl65_3`)
/// removes the record alone: the labeling owns no sub-entities, no
/// cascade, no object removal.
///
/// Refused, by name: the qualification refusals.
pub fn remove_sample_line_labeling(doc: &mut CadDocument, label: Handle) -> Result<(), DxfError> {
    qualify_sample_line_labeling(doc, label)?;
    if doc.remove_entity(label).is_none() {
        return Err(invalid("the sample line labeling was not found"));
    }
    Ok(())
}

/// Restyles an existing sample line labeling (`labeling`) the
/// application's one-save restyle form writes it: the new label
/// `style` and the drag of its label at `label` (0-based, the record's
/// stored order) to `position`. The captured restyle stage
/// (`LN_sl65_1` → `LN_sl65_2`) does both in one save and no stage
/// isolates one of them, so the writer serves that whole form. The
/// captured drag form: the label's override block is the drag block
/// alone — the offset point as the property id 2, set `0x0CC0` — and
/// the application's null anchor pair (soft 0, hard 0) is inserted
/// beside the dragged label's own references (after the label's
/// `(sample line soft, group hard)` pair). No text override: the
/// class's own label offers the capture no text component ids — the
/// capture's restyle carries no text block and no text style
/// reference, and the writer refuses nothing for their absence (the
/// form itself has no text slot). Everything else carries: every
/// label's stamped key, the settings, the class run, the texts, the
/// handle, the owner and the layer.
///
/// The record is qualified first (all-or-nothing, as in
/// [`qualify_sample_line_labeling`]).
///
/// Refused, by name: a record that is not a sample line labeling, not
/// one this crate reads, or does not re-encode bit for bit; a
/// reference list that is not the base form (two leading nulls, the
/// group soft, the style hard, then one pair per label — a saved
/// anchor pair already sits beside a label's slot; the application's
/// re-edit form is not captured); a `label` past the record's stored
/// labels; a label that already carries an override block; a style
/// slot that is not the class's hard style reference; a non-finite
/// drag position double; a `style` that is not a civil object this
/// crate reads.
pub fn set_sample_line_labeling(
    doc: &mut CadDocument,
    labeling: Handle,
    label: usize,
    style: Handle,
    position: [f64; 3],
) -> Result<(), DxfError> {
    if !position.iter().all(|d| d.is_finite()) {
        return Err(invalid("a drag position double is not finite"));
    }
    if object(doc, style).is_none() {
        return Err(invalid("the labeling's style is not a civil object this crate reads"));
    }
    let (common, mut record, refs, strings) = qualify_sample_line_labeling(doc, labeling)?;
    if refs.len() != 4 + 2 * record.labels.len() {
        return Err(invalid(
            "the labeling's reference list is not the base form (a saved anchor pair already sits beside a label's slot; the application's re-edit form is not captured)",
        ));
    }
    if refs[3].1 != 5 {
        return Err(invalid("the labeling's style slot is not the class's hard style reference"));
    }
    if label >= record.labels.len() {
        return Err(invalid("the label index is past the record's stored labels"));
    }
    if !record.labels[label].overrides.is_empty() {
        return Err(invalid(
            "the label already carries an override block; the application's re-edit form is not captured (the capture that would settle it: an application save of a twice-dragged label)",
        ));
    }
    let mut new_refs: Vec<_> = refs
        .iter()
        .map(|r| if r.1 == 5 { hard_pointer(r.0) } else { soft_pointer(r.0) })
        .collect();
    new_refs[3] = hard_pointer(style.value());
    let at = 4 + 2 * (label + 1);
    new_refs.insert(at, hard_pointer(0));
    new_refs.insert(at, soft_pointer(0));
    record.labels[label].overrides = vec![LabelOverride {
        blocks: vec![LabelOverrideBlock {
            words: (0, 0),
            bits: 0,
            rc: 8,
            properties: vec![LabelProperty { id: 2, set: 0x0CC0, value: LabelValue::Offset(position) }],
        }],
    }];
    put_entity(doc, SLL_CLASS_DXF, common, |w| {
        crate::classes::aec::civil::labels::write_record(w, &record)
    }, Body { refs: new_refs, strings })?;
    Ok(())
}
