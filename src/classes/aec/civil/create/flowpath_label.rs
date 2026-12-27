//! A catchment flow path label, written from its fields.
//!
//! The flow path label (`AECC_FLOWPATH_LABEL`,
//! `AeccDbFlowSegmentLabel`) is the label the application's Annotate
//! catchment command adds over a catchment's flow path: one record
//! naming the catchment, its text generated from the label style (see
//! [`super::super::catchment_labels`]). The record's keyed node form
//! (one key where the catchment area label's node carries none) is the
//! form [`super::super::catchment_labels::of_record`] refuses — the
//! keyed form stays the flow path label's own.
//!
//! ```text
//! header (the shared class header: 80, 0, 80, 80, 0, 0x10025F04,
//!         0b010010, 16 bytes, 80, 80, 0x04BE0000, 0x00FFFFFF, 010)
//! BL 1, 1 x label        one label over the keyed node (key 0x01074038
//!                        with its stored long 0, the same value in the
//!                        node's ids; head 0, 1, 0x14001; no nested
//!                        labels or overrides)
//! settings               one reference key, two words, four doubles,
//!                        the stagger
//! class run              the class's cached bits, carried verbatim —
//!                        the created label gets the application-added
//!                        record's 135-bit run (the create form; the
//!                        application recomputes the run's cached
//!                        values on edit, a label rebuilt from a
//!                        recorded drawing carries that drawing's run —
//!                        the #688 `guid` precedent)
//! B, BS 0x04BE           (close)
//! references: soft 0, soft 0, the catchment (soft), the label style
//!   (hard), the catchment (hard)
//! texts: the class's `AeccImp*` name, three empty texts
//! ```
//!
//! The writer's constants are the application-added record's — the ten
//! md5-verified guarded stage copies of the catchment-labels and
//! band-catchment captures (`probes/C-Temp-scratch`, one recorded form,
//! 797 bits each): the label-set key `0x0F00B591` (the
//! `CatchmentFlowSegment` chain key of the `add_new_label_style`
//! catalog), the node key `0x01074038`, the words `71, 1`, the
//! `0.0, 0.0, 1/12, 1/6` anchor-and-stagger doubles, the plain header
//! form and the zero guid.

use super::support::*;
use crate::classes::aec::civil::labels::{LabelGroupLabel, LabelGroupRecord, LabelNode, LabelOverride, LabelOverrideBlock, LabelProperty, LabelValue};
use crate::entities::EntityCommon;
use crate::error::DxfError;
use crate::types::Handle;
use crate::CadDocument;

/// The dxf name of the label class.
const DXF: &str = "AECC_FLOWPATH_LABEL";

/// The implementation class name the record's first text carries (the
/// object enabler resolves it at load; the RX class name alone falls
/// back to a zombie — the #713 lesson).
const CLASS_TEXT: &str = "AeccImpFlowSegmentLabel";

/// The label-set key the settings name (a bare key: type 0x0F carries
/// no value) — the `CatchmentFlowSegment` chain key. Pinned on the
/// application-added record.
const SET_KEY: u32 = 0x0F00_B591;

/// The node key the class's record stores, with the value long it
/// carries (0) and the same value again in the node's ids (see
/// [`super::super::catchment_labels`]).
const NODE_KEY: u32 = 0x0107_4038;

/// The node head the class's record stores.
const NODE_HEAD: (u8, u8, u32) = (0, 1, 0x14001);

/// The class run the created labels get: the application-added record's
/// 135-bit run — the guarded stages' create form (the application
/// recomputes the run's cached values on edit; a label rebuilt from a
/// recorded drawing carries that drawing's own recorded run).
fn default_run() -> (Vec<u8>, usize) {
    (
        vec![0x39, 0xB0, 0xC9, 0x88, 0xF8, 0x0A, 0x2C, 0xD0, 0x0C, 0x41, 0x68, 0xFC, 0x2A, 0x45, 0x3A, 0xC4, 0x0A],
        135,
    )
}

/// A catchment flow path label, by its fields — the reader's keyed
/// record plus the header form and class run a created record carries.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct NewFlowPathLabel {
    /// The shared class header's 6-bit class tag (`0b010010`, the plain
    /// form of the application-added record).
    pub tag: u8,
    /// The 3 extra bits of the `0b010110` tag form (`None` here).
    pub tag_bits: Option<u8>,
    /// The header's 16 bytes (the create form carries zeros).
    pub guid: [u8; 16],
    /// The long between the `0x04BE0000` word and the trailing 3 bits.
    pub word: u32,
    /// The header's trailing 3 bits.
    pub bits: u8,
    /// The shared class header's own long.
    pub class_word: u32,
    /// The label's overrides (the recorded form carries none — the
    /// label's text is the style's; the writer refuses any).
    pub overrides: Vec<LabelOverride>,
    /// The settings' reference keys (the label set; the create form
    /// carries the one key [`SET_KEY`]).
    pub keys: Vec<(u32, crate::classes::aec::civil::KeyValue)>,
    /// The settings' two words (`71, 1`).
    pub words: (u32, u32),
    /// The settings' four doubles (the anchor value, the weeding and
    /// the two stagger line heights).
    pub doubles: [f64; 4],
    /// The label stagger (0 none).
    pub stagger: u32,
    /// The class's own run, carried verbatim; a created label gets the
    /// stages' 135-bit run, a label rebuilt from a recorded drawing
    /// that drawing's recorded run.
    pub run: Vec<u8>,
    /// The class run's bit count.
    pub run_bits: usize,
}

impl NewFlowPathLabel {
    /// The create form: the application-added record's header, keyed
    /// label node, settings and class run, no overrides.
    pub fn new() -> Self {
        let (run, run_bits) = default_run();
        Self {
            tag: 0b01_0010,
            tag_bits: None,
            guid: [0; 16],
            word: 0x00FF_FFFF,
            bits: 0b010,
            class_word: 0x1002_5F04,
            overrides: Vec::new(),
            keys: vec![(SET_KEY, crate::classes::aec::civil::KeyValue::None)],
            words: (71, 1),
            doubles: [0.0, 0.0, 1.0 / 12.0, 1.0 / 6.0],
            stagger: 0,
            run,
            run_bits,
        }
    }

    /// The label's record bits, re-encoded (the writer pads the stream
    /// to whole bytes; compare bit for bit against the source's class
    /// body).
    pub fn encoded(&self) -> Vec<u8> {
        self.record().encoded()
    }

    /// The label's record, ready to encode.
    fn record(&self) -> LabelGroupRecord {
        LabelGroupRecord {
            tag: self.tag,
            tag_bits: self.tag_bits,
            guid: self.guid,
            word: self.word,
            bits: self.bits,
            form_byte: None,
            class_word: self.class_word,
            labels: vec![LabelGroupLabel {
                node: LabelNode {
                    keys: vec![(NODE_KEY, crate::classes::aec::civil::KeyValue::Long(0))],
                    head: NODE_HEAD,
                    ids: vec![NODE_KEY],
                    nested: Vec::new(),
                },
                overrides: self.overrides.clone(),
            }],
            settings: crate::classes::aec::civil::labels::LabelGroupSettings {
                keys: self.keys.clone(),
                words: self.words,
                doubles: self.doubles,
                stagger: self.stagger,
            },
            residual: self.run.clone(),
            residual_bits: self.run_bits,
            close: false,
        }
    }
}

impl Default for NewFlowPathLabel {
    fn default() -> Self {
        Self::new()
    }
}

/// Writes a catchment flow path label for the catchment `catchment`,
/// styled with the label style `style`, on `layer` (the drawing's
/// default when `None`). The record is [`NewFlowPathLabel`]; the
/// references are the application-added record's: soft 0, soft 0, the
/// catchment (soft), the label style (hard), the catchment (hard).
///
/// Refuses a catchment that is not an `AECC_CATCHMENT`, a style that is
/// no civil record, an unknown layer, a class run wider than its bytes,
/// and overrides (the recorded form carries none — the label's text is
/// the style's).
pub fn add_flow_path_label(
    doc: &mut CadDocument,
    catchment: Handle,
    style: Handle,
    layer: Option<&str>,
    label: &NewFlowPathLabel,
) -> Result<Handle, DxfError> {
    let is_catchment = aec_of(doc, catchment)
        .is_some_and(|name| name == "AECC_CATCHMENT");
    if !is_catchment {
        return Err(invalid("the flow path label's catchment is not an AECC_CATCHMENT"));
    }
    if !(aec_of(doc, style).is_some() || object(doc, style).is_some()) {
        return Err(invalid("the flow path label's style must be a civil record"));
    }
    if !label.overrides.is_empty() {
        return Err(invalid("the flow path label's overrides are out of the recorded form — the label's text is the style's"));
    }
    let layer = layer.unwrap_or("0");
    let layer_handle = doc.layers.get(layer).map(|l| l.handle).ok_or_else(|| invalid("layer does not exist"))?;
    if label.run_bits > label.run.len() * 8 {
        return Err(invalid("the class run's bit count exceeds its bytes"));
    }
    let owner = doc.header.model_space_block_handle;
    let handle = doc.allocate_handle();
    let common = EntityCommon {
        handle,
        owner_handle: owner,
        layer: layer.into(),
        layer_handle: Some(layer_handle),
        ..EntityCommon::default()
    };
    let refs = vec![
        soft_pointer(0),
        soft_pointer(0),
        soft_pointer(catchment.value()),
        hard_pointer(style.value()),
        hard_pointer(catchment.value()),
    ];
    let strings = vec![CLASS_TEXT.to_string(), String::new(), String::new(), String::new()];
    let record = label.record();
    put_entity(doc, DXF, common, |w| crate::classes::aec::civil::labels::write_record(w, &record), Body { refs, strings })?;
    Ok(handle)
}

/// The dxf name of the entity at `handle`, when it is an Arch entity.
fn aec_of(doc: &CadDocument, handle: Handle) -> Option<String> {
    match doc.get_entity(handle) {
        Some(crate::entities::EntityType::Extended(e)) => match &e.data {
            crate::entities::ExtendedEntityData::Civil(a) => Some(a.dxf_name.clone()),
            _ => None,
        },
        _ => None,
    }
}

/// The record's bits re-encode from `data` exactly (the update writers'
/// qualification: an edit is made only over a record this crate
/// reproduces bit for bit).
fn reencodes(data: &[u8], record: &LabelGroupRecord, start: usize, end: usize) -> bool {
    let out = record.encoded();
    let nbits = end - start;
    out.len() * 8 >= nbits
        && (0..nbits).all(|i| (out[i / 8] >> (7 - i % 8)) & 1 == (data[(start + i) / 8] >> (7 - (start + i) % 8)) & 1)
}

/// A qualified flow path label: everything the update writers rewrite,
/// read all-or-nothing (nothing is written before the qualification).
/// The class has no typed reader of its own — its keyed node form is
/// the record's own ([`NewFlowPathLabel`]'s module docs) — so the
/// lossless record reader `labels::record_full`, reached through
/// `ToolsetEntity::label_group_record_at`, is the reader that
/// qualifies it.
struct QualifiedLabel {
    common: EntityCommon,
    record: LabelGroupRecord,
    /// The handle stream (handle, code) pairs, in stream order.
    refs: Vec<(u64, u8)>,
    strings: Vec<String>,
    dxf: String,
}

/// Qualifies `label` for an update: a flow path label the record reader
/// reads, whose record re-encodes bit for bit, storing the class's one
/// label per record.
fn qualify(doc: &CadDocument, label: Handle) -> Result<QualifiedLabel, DxfError> {
    let Some(crate::entities::EntityType::Extended(x)) = doc.get_entity(label) else {
        return Err(invalid("the flow path label was not found"));
    };
    let crate::entities::ExtendedEntityData::Civil(a) = &x.data else {
        return Err(invalid("the record is not a flow path label"));
    };
    if a.dxf_name != DXF {
        return Err(invalid("the record is not a flow path label"));
    }
    let data = a.raw_dwg_data.clone().unwrap_or_default();
    let Some((record, start, end)) = a.label_group_record_at() else {
        return Err(invalid("the flow path label's record is not one this crate reads"));
    };
    if !reencodes(&data, &record, start, end) {
        return Err(invalid("the flow path label's record does not re-encode bit for bit"));
    }
    if record.labels.len() != 1 {
        return Err(invalid("the record does not store the class's one label per record"));
    }
    Ok(QualifiedLabel {
        common: x.common.clone(),
        record,
        refs: a.typed_handles(),
        strings: a.decode().strings,
        dxf: a.dxf_name.clone(),
    })
}

/// The label's carried stream, ready to encode (the update writers
/// carry the reference stream verbatim — the captured flip and delete
/// move none of it).
fn carried_refs(refs: &[(u64, u8)]) -> Vec<Ref> {
    refs.iter()
        .map(|r| if r.1 == 5 { hard_pointer(r.0) } else { soft_pointer(r.0) })
        .collect()
}

/// Flips an existing catchment flow path label (`label`) — the
/// application's flip of such a label (`flipped` true; clearing a flip
/// is not a captured application form and is refused). The flip is
/// captured in both of the label's own states, and the writer writes
/// both:
///
/// * **from an untouched label** — the label carries no override block.
///   The captured application form (the labelcap1 capture's guarded
///   LB61_update stages, `LB61_update_1.dwg` → `LB61_update_2.dwg`, the
///   flip of the Annotate command's own untouched label `0x2031`) gives
///   the label its first override block — words `(0, 0)`, no preview
///   bits, RC 8 — born carrying the flip property alone, `{id 6, set C0
///   0C, byte 1}`, and appends the block's two null slots to the
///   reference stream (soft 0, hard 0) — the same pair the fpud20
///   capture's block was born with at its own creating stage (the P0 →
///   P1 drag), so the pair rides the block's creation, not the flip.
/// * **from a dragged label** — the label carries the one RC-8
///   one-property override block. The captured application form (the
///   fpud20 capture, Civil 3D 2027, the guarded userclicks8 stages
///   `P2_fpud20_2.dwg` → `P3_fpud20_3.dwg`, the flip of the label the
///   earlier stages dragged and restyled; the cap19 stage reads,
///   `parity_lanes/cap19/out/CMP19.txt` sections P2 and P3) stores the
///   flip as the block's new first property — `{id 6, set C0 0C,
///   byte 1}` prepended before the block's carried property — and the
///   block's RC grows by the grammar's RC 8 × property count (8 → 16).
///   The reference stream carries verbatim (the fpud20 flip moved none
///   of it).
///
/// In both forms the texts, the settings, the node and the class run
/// carry bit for bit; the application walks `Flipped = true` from the
/// property's presence, no flag bit is written. The application's flip
/// also re-anchors the label — the captured LB61_update pair rewrites
/// the unmapped anchor doubles of the label's raw (bytes 24..38 and
/// 216..330 of 523) — zones no reader of this crate maps; the writer
/// carries the opened entity's bytes there (see
/// `tests/rt_flowpath_label_flip_lb61_cap.rs`).
///
/// Refused, each by name: a second flip (the record already carries the
/// flip property), an override block that is not the grammar's RC-8
/// one-property form, more than one override or more than one block,
/// `flipped = false`, a `label` that is not a civil record, a record of
/// another class, a record that is not one the record reader reads or
/// does not re-encode bit for bit, and a record that stores not exactly
/// the class's one label.
///
/// The record is qualified first (all-or-nothing; nothing is written
/// before the qualification).
pub fn flip_flow_path_label(doc: &mut CadDocument, label: Handle, flipped: bool) -> Result<(), DxfError> {
    if !flipped {
        return Err(invalid(
            "clearing the flip is not a captured application form (the captured flip is false to true)",
        ));
    }
    let q = qualify(doc, label)?;
    let label_ = &q.record.labels[0];
    // The label's own state picks the captured form: no override block
    // (the LB61_update from-untouched form) or the dragged label's one
    // RC-8 one-property block (the fpud20 P2 → P3 form).
    enum Flip {
        Untouched,
        Dragged,
    }
    let case = match label_.overrides.as_slice() {
        [] => Flip::Untouched,
        [one] if one.blocks.len() == 1 => Flip::Dragged,
        [_one] => {
            return Err(invalid(
                "the label's override does not carry exactly one block — not a captured flip form",
            ));
        }
        [..] => {
            return Err(invalid(
                "the label carries more than one override — not a captured flip form",
            ));
        }
    };
    if let Flip::Dragged = case {
        let block = &label_.overrides[0].blocks[0];
        if block.rc != 8 || block.properties.len() != 1 {
            return Err(invalid(
                "the label's override block is not the grammar's RC-8 one-property form — not a captured flip form",
            ));
        }
        if block.properties.iter().any(|p| p.id == 6) {
            return Err(invalid(
                "the label already carries the flip property — the application's second flip is not a captured form",
            ));
        }
    }
    let mut record = q.record;
    let mut refs = carried_refs(&q.refs);
    match case {
        Flip::Untouched => {
            record.labels[0].overrides = vec![LabelOverride {
                blocks: vec![LabelOverrideBlock {
                    words: (0, 0),
                    bits: 0b00,
                    rc: 8,
                    properties: vec![LabelProperty { id: 6, set: 0x0CC0, value: LabelValue::Byte(1) }],
                }],
            }];
            // The block's two null slots ride its creation (the fpud20
            // drag's P0 → P1 pair; the LB61_update flip's appended
            // slots).
            refs.push(soft_pointer(0));
            refs.push(hard_pointer(0));
        }
        Flip::Dragged => {
            let block = &mut record.labels[0].overrides[0].blocks[0];
            block.properties.insert(0, LabelProperty { id: 6, set: 0x0CC0, value: LabelValue::Byte(1) });
            block.rc = (block.properties.len() as u8) * 8;
        }
    }
    put_entity(doc, &q.dxf, q.common, |w| crate::classes::aec::civil::labels::write_record(w, &record), Body { refs, strings: q.strings })?;
    Ok(())
}

/// Removes an existing catchment flow path label (`label`) from the
/// drawing — the application's deletion of such a label. The capture
/// (the fpud20 capture's `P3_fpud20_3.dwg` → `P4_fpud20_4.dwg`, the
/// owner's select-and-Delete of the label; the cap19 stage reads'
/// section P4) shows what that leaves in the file: the label's entity
/// disappears — the class stores one label per record (the keyed node
/// form is the record's own), so the record and its label-group
/// membership go with it — and nothing else changes: the application's
/// P4 holds zero `AECC_FLOWPATH_LABEL` records, its model-space census
/// equals the pre-delete census minus the label's own line, and no
/// entity names the deleted label back.
///
/// Refused, by name: a `label` that is not a civil record; a record of
/// another class; a record that is not one the record reader reads or
/// does not re-encode bit for bit; a record that stores not exactly
/// the class's one label.
pub fn remove_flow_path_label(doc: &mut CadDocument, label: Handle) -> Result<(), DxfError> {
    {
        let Some(crate::entities::EntityType::Extended(x)) = doc.get_entity(label) else {
            return Err(invalid("the flow path label was not found"));
        };
        let crate::entities::ExtendedEntityData::Civil(a) = &x.data else {
            return Err(invalid("the record is not a flow path label"));
        };
        if a.dxf_name != DXF {
            return Err(invalid("the record is not a flow path label"));
        }
        let data = a.raw_dwg_data.clone().unwrap_or_default();
        let Some((record, start, end)) = a.label_group_record_at() else {
            return Err(invalid("the flow path label's record is not one this crate reads"));
        };
        if !reencodes(&data, &record, start, end) {
            return Err(invalid("the flow path label's record does not re-encode bit for bit"));
        }
        if record.labels.len() != 1 {
            return Err(invalid("the record does not store the class's one label per record"));
        }
    }
    if doc.remove_entity(label).is_none() {
        return Err(invalid("the flow path label was not found"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::entities::{EntityType, ExtendedEntityData};
    use crate::io::dwg::{DwgReader, DwgWriter};

    /// The capture drawing under `CATCHMENTLABELS_CAP_DIR` that carries
    /// the application-added flow path label (the Grading-3 round's
    /// `L5_catchment_labels_done.dwg`, the same capture the catchment
    /// area label's tests read).
    fn done_drawing() -> Option<CadDocument> {
        let dir = std::env::var_os("CATCHMENTLABELS_CAP_DIR")?;
        let path = std::path::Path::new(&dir).join("L5_catchment_labels_done.dwg");
        if !path.exists() {
            return None;
        }
        Some(DwgReader::from_file(&path).unwrap().read().unwrap())
    }

    /// Writes `doc` to a scratch file and reads it back (the round pin:
    /// what the crate wrote is what its own reader reads).
    fn roundtrip(doc: &CadDocument, tag: &str) -> CadDocument {
        let path = std::env::temp_dir().join(format!("rt_flowpath_label_{tag}_{}.dwg", std::process::id()));
        DwgWriter::write_to_file(&path, doc).unwrap();
        let back = DwgReader::from_file(&path).unwrap().read().unwrap();
        std::fs::remove_file(&path).unwrap();
        back
    }

    /// The arch entity at `handle`.
    fn arch(doc: &CadDocument, h: Handle) -> crate::classes::ToolsetEntity {
        match doc.get_entity(h) {
            Some(EntityType::Extended(e)) => match &e.data {
                ExtendedEntityData::Civil(a) => a.clone(),
                _ => panic!("not arch"),
            },
            _ => panic!("missing"),
        }
    }

    /// The writer refuses a catchment that is not an AECC_CATCHMENT, a
    /// style that is no civil record, an unknown layer, overrides (the
    /// recorded form carries none) and a class run wider than its
    /// bytes — each with a named error, nothing written.
    #[test]
    fn the_writer_refuses_out_of_form_input() {
        let mut doc = {
            let mut d = CadDocument::new();
            d.version = crate::types::DxfVersion::AC1032;
            d
        };
        // test-side fixtures: a catchment and a style entity (only the
        // dxf names the writer qualifies; their bodies stay empty —
        // this test never reads them back)
        let catchment_handle = doc.allocate_handle();
        let catchment = put_entity(
            &mut doc,
            "AECC_CATCHMENT",
            EntityCommon { handle: catchment_handle, ..EntityCommon::default() },
            |_| {},
            Body { refs: Vec::new(), strings: vec!["AeccImpCatchmentArea".into()] },
        )
        .unwrap();
        let style_handle = doc.allocate_handle();
        let style = put_entity(
            &mut doc,
            "AECC_CATCHMENT",
            EntityCommon { handle: style_handle, ..EntityCommon::default() },
            |_| {},
            Body { refs: Vec::new(), strings: vec!["AeccImpCatchmentArea".into()] },
        )
        .unwrap();
        let label = NewFlowPathLabel::new();
        // no catchment entity at all
        assert!(matches!(
            add_flow_path_label(&mut doc, Handle::new(0x10), style, None, &label),
            Err(DxfError::Parse(_))
        ));
        // a style that is no civil record
        assert!(matches!(
            add_flow_path_label(&mut doc, catchment, Handle::new(0x11), None, &label),
            Err(DxfError::Parse(_))
        ));
        // an unknown layer
        assert!(matches!(
            add_flow_path_label(&mut doc, catchment, style, Some("NOPE"), &label),
            Err(DxfError::Parse(_))
        ));
        // a class run wider than its bytes
        let mut wide = NewFlowPathLabel::new();
        wide.run_bits = wide.run.len() * 8 + 1;
        assert!(matches!(
            add_flow_path_label(&mut doc, catchment, style, None, &wide),
            Err(DxfError::Parse(_))
        ));
        // overrides are out of the recorded form
        let mut overridden = NewFlowPathLabel::new();
        overridden.overrides.push(LabelOverride { blocks: Vec::new() });
        assert!(matches!(
            add_flow_path_label(&mut doc, catchment, style, None, &overridden),
            Err(DxfError::Parse(_))
        ));
    }

    /// A label written through the create form from the decoded values
    /// of the application-added record is written, re-read, and its
    /// class body equals the application record's bit for bit; the
    /// references are the record's (the catchment soft and hard, the
    /// label style hard between them) and the first text the class's
    /// `AeccImp*` name.
    #[test]
    fn a_written_flow_path_label_reads_back_bit_for_bit() {
        let Some(doc) = done_drawing() else {
            println!("CATCHMENTLABELS_CAP_DIR not mounted — nothing to replay");
            return;
        };
        // the application-added record and its recorded class-body bits
        let (app, app_bits, start, end) = doc
            .entities()
            .find_map(|e| match e {
                EntityType::Extended(x) => match &x.data {
                    ExtendedEntityData::Civil(a) if a.dxf_name == "AECC_FLOWPATH_LABEL" => {
                        let (_, start, end) = a.label_group_record_at()?;
                        let raw = a.raw_dwg_data.as_deref()?;
                        let bits: Vec<bool> =
                            (start..end).map(|p| raw[p / 8] >> (7 - p % 8) & 1 == 1).collect();
                        Some((a.clone(), bits, start, end))
                    }
                    _ => None,
                },
                _ => None,
            })
            .expect("the application-added flow path label");
        let refs = app.typed_handles();
        let catchment = Handle::new(refs[2].0);
        let style = Handle::new(refs[3].0);
        // the create form re-encodes the application record's class
        // body bit for bit before anything is written
        let written_bits = {
            let out = NewFlowPathLabel::new().encoded();
            let n = end - start;
            assert!(out.len() * 8 >= n, "re-encode too short");
            (0..n).map(|i| (out[i / 8] >> (7 - i % 8)) & 1 == 1).collect::<Vec<_>>()
        };
        assert_eq!(written_bits, app_bits, "the create form is the application record's class body");
        // the create form's record carries the application record's
        // keyed node, settings and run (the reader's lossless model)
        let decoded = app.label_group_record_at().expect("the record decodes").0;
        assert_eq!(decoded.labels.len(), 1, "one label");
        assert_eq!(
            decoded.labels[0].node.keys,
            vec![(NODE_KEY, crate::classes::aec::civil::KeyValue::Long(0))],
            "the node key"
        );
        assert_eq!(decoded.labels[0].node.head, NODE_HEAD, "the node head");
        assert_eq!(decoded.labels[0].node.ids, vec![NODE_KEY], "the node ids");
        assert_eq!(decoded.settings.keys, vec![(SET_KEY, crate::classes::aec::civil::KeyValue::None)], "the set key");
        assert_eq!(decoded.settings.words, (71, 1), "the settings words");
        assert_eq!(decoded.settings.doubles, [0.0, 0.0, 1.0 / 12.0, 1.0 / 6.0], "the settings doubles");
        assert_eq!(decoded.residual, NewFlowPathLabel::new().run, "the class run");
        assert_eq!(decoded.residual_bits, NewFlowPathLabel::new().run_bits, "the class run's bits");
        // write a label of the same form and read it back
        let mut staged = doc;
        let handle = add_flow_path_label(&mut staged, catchment, style, None, &NewFlowPathLabel::new()).unwrap();
        let back = roundtrip(&staged, "bitexact");
        let written = arch(&back, handle);
        let (_, w_start, w_end) = written.label_group_record_at().expect("reads as a label record");
        let w_raw = written.raw_dwg_data.as_deref().expect("raw body");
        let w_bits: Vec<bool> = (w_start..w_end).map(|p| w_raw[p / 8] >> (7 - p % 8) & 1 == 1).collect();
        assert_eq!(w_bits.len(), app_bits.len(), "the same body length");
        assert_eq!(w_bits, app_bits, "the written class body is the application record's");
        assert_eq!(written.typed_handles(), refs, "the same references");
        assert_eq!(written.decode().strings, app.decode().strings, "the same texts");
    }
}
