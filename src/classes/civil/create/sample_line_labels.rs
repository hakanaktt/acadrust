//! The sample line labeling writer — `AECC_SAMPLELINE_LABELING`
//! (`AeccDbSampleLineLabeling`), the sample line group's label set
//! over the group's sample lines (read by the shared label grammar,
//! [`label_group_record`](crate::classes::civil::ArchEntityData::label_group_record)).
//! Two writers: [`add_sample_line_labeling`], the application's
//! create (one labeling record for the group, one label node per
//! sample line), and [`remove_sample_line_labeling`], the `Erase()` —
//! proved against the row-65 `sl65` capture. The class is already in
//! every captured drawing's table (the corpus holds sample line
//! labelings), so the create registers nothing.

use super::label_group_edit::reencodes;
use super::support::*;
use crate::classes::civil::{KeyValue, LabelGroupLabel, LabelGroupRecord, LabelGroupSettings, LabelNode};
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

/// Qualifies `label` as a sample line labeling the crate reads and can
/// re-encode bit for bit (the erase's all-or-nothing gate).
fn qualify_sample_line_labeling(doc: &CadDocument, label: Handle) -> Result<(), DxfError> {
    let Some(EntityType::Extended(x)) = doc.get_entity(label) else {
        return Err(invalid("the sample line labeling was not found"));
    };
    let ExtendedEntityData::Arch(a) = &x.data else {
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
    Ok(())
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
    let ExtendedEntityData::Arch(a) = &x.data else {
        return Err(invalid("the label's group is not an AECC_SAMPLE_LINE_GROUP"));
    };
    if a.dxf_name != "AECC_SAMPLE_LINE_GROUP" {
        return Err(invalid("the label's group is not an AECC_SAMPLE_LINE_GROUP"));
    }
    for &line in sample_lines {
        let Some(EntityType::Extended(x)) = doc.get_entity(line) else {
            return Err(invalid("a named sample line is not an AECC_SAMPLE_LINE"));
        };
        let ExtendedEntityData::Arch(a) = &x.data else {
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
        crate::classes::civil::labels::write_record(w, &record);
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
