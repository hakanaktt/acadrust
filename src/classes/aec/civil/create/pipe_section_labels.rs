//! The pipe section label writer — `AECC_PIPE_SECTION_LABEL`
//! (`AeccDbPipeSectionLabel`), the section view's label over one pipe
//! (read by the shared label grammar,
//! [`label_group_record`](crate::classes::aec::civil::ToolsetEntity::label_group_record)).
//! Two writers: [`add_pipe_section_label`], the application's create
//! (`PipeSectionLabel.Create(sectionView, pipe, partIndex, style)`),
//! and [`remove_pipe_section_label`], the `Erase()` — proved against
//! the row-51 `sv51` capture. The class is already in every captured
//! drawing's table (the corpus holds pipe section labels), so unlike
//! the station elevation and profile view depth labels the create
//! registers nothing.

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

/// The class and texts, measured from the sv51 capture: the dxf name,
/// the class text (`AeccImp` + the class's own suffix — the corpus's
/// label rule), five empties — six strings in total.
const PSL_CLASS_DXF: &str = "AECC_PIPE_SECTION_LABEL";
const PSL_CLASS_TEXT: &str = "AeccImpPipeSectionLabel";
const PSL_EMPTY_TEXTS: usize = 5;

/// The record's class run — the 31 bytes (245 bits) the application's
/// created record carries after the settings (the sv51 capture's
/// residual; carried, not derived — the create's named gap, as the
/// station elevation's above).
const PSL_RUN: [u8; 31] = [
    15, 32, 204, 96, 243, 171, 236, 16, 12, 30, 109, 237, 229, 120, 42, 92, 10, 168, 42, 0, 0, 5, 240, 34, 160, 168,
    0, 0, 23, 192, 144,
];

/// The recorded run's bit length (30 bytes and 5 bits).
const PSL_RUN_BITS: usize = 245;

/// The label's five keys as the created record carries them, in the
/// stored order: the two `0x1A00106x` bytes, the part/component long
/// `0x01001025`, the position vector `0x09001055` and the elevation
/// double `0x02001026` — the identity values the corpus stamps in every
/// pipe section label record (the field map: the same five numbers and
/// zero/identity values in every record of every drawing; the create's
/// named gap — no create computes them). The ids list them in the
/// grammar's own order below.
const PSL_KEY_STORED: [(u32, KeyValue); 5] = [
    (0x1A00_1063, KeyValue::Byte(0)),
    (0x0100_1025, KeyValue::Long(0)),
    (0x0900_1055, KeyValue::Vector([0.0, 0.0, 0.0])),
    (0x1A00_1064, KeyValue::Byte(0)),
    (0x0200_1026, KeyValue::Double(0.0)),
];

/// The label's five key ids in the record's `ids` order (the field
/// map's stable style/component ids).
const PSL_KEY_IDS: [u32; 5] = [0x0100_1025, 0x0200_1026, 0x0900_1055, 0x1A00_1063, 0x1A00_1064];

/// The label set's reference key in the settings (the reader reads the
/// settings' one `0x0F..` key only).
const PSL_SETTINGS_KEY: u32 = 0x0F00_B45C;

/// The created record's one override block: the two properties (id 53
/// `Double 0.0`, id 51 `Long 1`, both set 100) the capture's created
/// record carries — carried, not derived.
fn psl_base_override() -> LabelOverride {
    LabelOverride {
        blocks: vec![LabelOverrideBlock {
            words: (0, 0),
            bits: 0,
            rc: 16,
            properties: vec![
                LabelProperty { id: 53, set: 100, value: LabelValue::Double(0.0) },
                LabelProperty { id: 51, set: 100, value: LabelValue::Long(1) },
            ],
        }],
    }
}

/// The fields an update writer carries or rewrites over a qualified
/// pipe section label: the entity's common part, the decoded record,
/// the reference list as `(handle, flag)` pairs and the class texts.
type PipeSectionQualified = (EntityCommon, LabelGroupRecord, Vec<(u64, u8)>, Vec<String>);

/// Qualifies `label` as a pipe section label the crate reads and can
/// re-encode bit for bit (the writers' all-or-nothing gate), and
/// returns the fields the writers carry or rewrite.
fn qualify_pipe_section(doc: &CadDocument, label: Handle) -> Result<PipeSectionQualified, DxfError> {
    let Some(EntityType::Extended(x)) = doc.get_entity(label) else {
        return Err(invalid("the pipe section label was not found"));
    };
    let ExtendedEntityData::Civil(a) = &x.data else {
        return Err(invalid("the record is not a pipe section label"));
    };
    if a.dxf_name != PSL_CLASS_DXF {
        return Err(invalid("the record is not a pipe section label"));
    }
    let Some((record, start, end)) = a.label_group_record_at() else {
        return Err(invalid("the pipe section label's record is not one this crate reads"));
    };
    let data = a.raw_dwg_data.clone().unwrap_or_default();
    if !reencodes(&data, &record, start, end) {
        return Err(invalid("the pipe section label's record does not re-encode bit for bit"));
    }
    Ok((x.common.clone(), record, a.typed_handles(), a.decode().strings))
}

/// Writes a pipe section label on the section view `view` over the
/// `pipe` of the section `network` with `style`, on `layer` (the
/// drawing's default when `None`).
///
/// The record is the shared label grammar's form: the header (the
/// plain 6-bit tag `0b010010`, no guid — the created record's 16 guid
/// bytes are zero — the `0x00FFFFFF` word and the `0b010` trailing
/// bits), the one label over the five stamped keys
/// ([`PSL_KEY_STORED`], node head `(0, 1, 32768)`), the created
/// record's one override block ([`psl_base_override`]), the settings
/// with the label set's reference key (`0x0F00B45C`, words (77, 1),
/// the four setting doubles), the class's 245-bit run carried
/// verbatim ([`PSL_RUN`]), and the `B, BS 0x04BE` close.
///
/// The reference list is the pipe section label's eleven-slot form:
/// the network soft (slot 2), the label style hard (slot 3), the
/// section view soft (slot 4), the pipe soft (slot 5), the network
/// hard (slot 6), the closing null pair (slots 7 and 8), then the
/// view and pipe soft again (slots 9 and 10) — the pair the
/// application's later text override precedes with the text style
/// (see the update writer when it lands).
///
/// Refused, by name: a `view` that is not an `AECC_GRAPH_SECTION_VIEW`,
/// a `network` that is not an `AECC_SECTION_PIPE_NETWORK`, a `pipe`
/// that is not an `AECC_PIPE`, a `style` that is not a civil object
/// this crate reads, and an unknown layer.
pub fn add_pipe_section_label(
    doc: &mut CadDocument,
    network: Handle,
    view: Handle,
    pipe: Handle,
    style: Handle,
    layer: Option<&str>,
) -> Result<Handle, DxfError> {
    for (handle, dxf, role) in [
        (view, "AECC_GRAPH_SECTION_VIEW", "the label's view"),
        (network, "AECC_SECTION_PIPE_NETWORK", "the label's network"),
        (pipe, "AECC_PIPE", "the label's pipe"),
    ] {
        let Some(EntityType::Extended(x)) = doc.get_entity(handle) else {
            return Err(invalid(&format!("{role} is not a civil entity")));
        };
        let ExtendedEntityData::Civil(a) = &x.data else {
            return Err(invalid(&format!("{role} is not a civil entity")));
        };
        if a.dxf_name != dxf {
            return Err(invalid(&format!("{role} is not an {dxf}")));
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
    let refs = vec![
        soft_pointer(0),
        soft_pointer(0),
        soft_pointer(network.value()),
        hard_pointer(style.value()),
        soft_pointer(view.value()),
        soft_pointer(pipe.value()),
        hard_pointer(network.value()),
        soft_pointer(0),
        hard_pointer(0),
        soft_pointer(view.value()),
        soft_pointer(pipe.value()),
    ];
    put_entity(doc, PSL_CLASS_DXF, common, |w| {
        let record = LabelGroupRecord {
            tag: 0b01_0010,
            tag_bits: None,
            guid: [0; 16],
            word: 0x00FF_FFFF,
            bits: 0b010,
            form_byte: None,
            class_word: 0x1002_5F04,
            labels: vec![LabelGroupLabel {
                node: LabelNode {
                    keys: PSL_KEY_STORED.to_vec(),
                    head: (0, 1, 32768),
                    ids: PSL_KEY_IDS.to_vec(),
                    nested: Vec::new(),
                },
                overrides: vec![psl_base_override()],
            }],
            settings: LabelGroupSettings {
                keys: vec![(PSL_SETTINGS_KEY, KeyValue::None)],
                words: (77, 1),
                doubles: [0.0, 0.0, 0.025, 0.05],
                stagger: 0,
            },
            residual: PSL_RUN.into(),
            residual_bits: PSL_RUN_BITS,
            close: false,
        };
        crate::classes::aec::civil::labels::write_record(w, &record);
    }, Body {
        refs,
        strings: std::iter::once(PSL_CLASS_TEXT.to_string())
            .chain(std::iter::repeat_n(String::new(), PSL_EMPTY_TEXTS))
            .collect(),
    })?;
    Ok(handle)
}

/// Removes an existing pipe section label (`label`) from the drawing —
/// the application's `Erase()` on such a label. All-or-nothing: the
/// label is qualified first (class, lossless decode, bit-exact
/// re-encode, as in [`qualify_pipe_section`]), so a refusal leaves the
/// drawing untouched. The capture's erase (`LN_sv51_3`) removes the
/// record alone: no sibling, no cascade, no object removal.
///
/// Refused, by name: the qualification refusals.
pub fn remove_pipe_section_label(doc: &mut CadDocument, label: Handle) -> Result<(), DxfError> {
    qualify_pipe_section(doc, label)?;
    if doc.remove_entity(label).is_none() {
        return Err(invalid("the pipe section label was not found"));
    }
    Ok(())
}

/// The label's position vector key and elevation-offset key — the two
/// of the five stamped keys the application's drag writes (the
/// capture's restyle: the vector `[0, 0, 0]` → `[0.707…, 0.707…, 0]`,
/// the double `0` → `1`). No semantics are attested beyond the capture
/// (the corpus stamps identity zeros; the field map names none), so
/// the update takes their values named.
const PSL_VECTOR_KEY: u32 = 0x0900_1055;
const PSL_SCALAR_KEY: u32 = 0x0200_1026;

/// Restyles an existing pipe section label (`label`) the application's
/// one-save restyle form writes it: the new label `style`, the text
/// override (`text` on the component whose style is `text_style`), the
/// drag to `position`, and the two key values the drag writes on the
/// label's own record — `vector` on the position-vector key
/// [`PSL_VECTOR_KEY`] and `scalar` on the elevation key
/// [`PSL_SCALAR_KEY`] (no semantics attested beyond the capture; the
/// caller names them). The captured restyle stage (`LN_sv51_1` →
/// `LN_sv51_2`) does all of that in one save and no stage isolates one
/// of it, so the writer serves that whole form. The text is stored the
/// application's way, with the trailing NUL. Everything else carries:
/// the other three keys, the settings, the class run, the texts, the
/// handle, the owner and the layer.
///
/// The record is qualified first (all-or-nothing, as in
/// [`qualify_pipe_section`]). The captured form, written: the style
/// slot (slot 3) becomes the new style; the text style is inserted at
/// slot 9 — after the closing null pair, before the trailing view and
/// pipe pair; the label's override block gains the drag property (id
/// 2, set `0x0CC0`, the offset point) after its carried properties,
/// and the text override is the second block (id 44 the text, id 42
/// the flag byte, both set `0x0CC0`).
///
/// Refused, by name: a record that is not a pipe section label, not
/// one this crate reads, or does not re-encode bit for bit; a
/// reference list that is not the create's base eleven-slot form (a
/// saved text override already sits in it — the application's re-edit
/// form is not captured); a style slot that is not the class's hard
/// style reference; override blocks that are not the create's base
/// form; a record whose keys are not the five stamped keys; a `text`
/// that carries its own trailing NUL; a non-finite drag position,
/// vector or scalar double; a `style` or `text_style` that is not a
/// civil object this crate reads.
#[expect(clippy::too_many_arguments, reason = "public API: one argument per value the application's restyle writes; grouping them would break callers")]
pub fn set_pipe_section_label(
    doc: &mut CadDocument,
    label: Handle,
    style: Handle,
    text_style: Handle,
    text: &str,
    position: [f64; 3],
    vector: [f64; 3],
    scalar: f64,
) -> Result<(), DxfError> {
    if !position.iter().all(|d| d.is_finite()) || !vector.iter().all(|d| d.is_finite()) || !scalar.is_finite() {
        return Err(invalid("a drag double is not finite"));
    }
    if text.ends_with('\0') {
        return Err(invalid(
            "the text carries its own trailing NUL; the writer stores the application's trailing-NUL form itself — pass the text without it",
        ));
    }
    if object(doc, style).is_none() {
        return Err(invalid("the label's style is not a civil object this crate reads"));
    }
    if object(doc, text_style).is_none() {
        return Err(invalid("the label's text style is not a civil object this crate reads"));
    }
    let (common, mut record, refs, strings) = qualify_pipe_section(doc, label)?;
    if refs.len() != 11 {
        return Err(invalid(
            "the label's reference list is not the create's base eleven-slot form (a saved text override already sits in it; the application's re-edit form is not captured)",
        ));
    }
    if refs[3].1 != 5 {
        return Err(invalid("the label's style slot is not the class's hard style reference"));
    }
    if record.labels.len() != 1
        || record.labels[0].overrides.len() != 1
        || record.labels[0].overrides[0].blocks.len() != 1
    {
        return Err(invalid(
            "the label's override blocks are not the create's base form (a saved text override already sits beside it; the application's re-edit form is not captured)",
        ));
    }
    let keys = &record.labels[0].node.keys;
    if keys.len() != 5 || !keys.iter().any(|(id, _)| *id == PSL_VECTOR_KEY) || !keys.iter().any(|(id, _)| *id == PSL_SCALAR_KEY) {
        return Err(invalid("the label's keys are not the five stamped keys the class's records carry"));
    }
    let mut new_refs: Vec<_> = refs
        .iter()
        .map(|r| if r.1 == 5 { hard_pointer(r.0) } else { soft_pointer(r.0) })
        .collect();
    new_refs[3] = hard_pointer(style.value());
    new_refs.insert(9, hard_pointer(text_style.value()));
    let mut props = record.labels[0].overrides[0].blocks[0].properties.clone();
    props.push(LabelProperty { id: 2, set: 0x0CC0, value: LabelValue::Offset(position) });
    for (id, value) in record.labels[0].node.keys.iter_mut() {
        match *id {
            PSL_VECTOR_KEY => *value = KeyValue::Vector(vector),
            PSL_SCALAR_KEY => *value = KeyValue::Double(scalar),
            _ => {}
        }
    }
    record.labels[0].overrides[0].blocks = vec![
        LabelOverrideBlock { words: (0, 0), bits: 0, rc: 24, properties: props },
        LabelOverrideBlock {
            words: (0, 0),
            bits: 0,
            rc: 16,
            properties: vec![
                LabelProperty { id: 44, set: 0x0CC0, value: LabelValue::Text(format!("{text}\0")) },
                LabelProperty { id: 42, set: 0x0CC0, value: LabelValue::Byte(1) },
            ],
        },
    ];
    put_entity(doc, PSL_CLASS_DXF, common, |w| {
        crate::classes::aec::civil::labels::write_record(w, &record)
    }, Body { refs: new_refs, strings })?;
    Ok(())
}
