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
use crate::classes::civil::labels::{LabelGroupLabel, LabelGroupRecord, LabelNode};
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
    pub overrides: Vec<crate::classes::civil::LabelOverride>,
    /// The settings' reference keys (the label set; the create form
    /// carries the one key [`SET_KEY`]).
    pub keys: Vec<(u32, crate::classes::civil::KeyValue)>,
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
            keys: vec![(SET_KEY, crate::classes::civil::KeyValue::None)],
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
                    keys: vec![(NODE_KEY, crate::classes::civil::KeyValue::Long(0))],
                    head: NODE_HEAD,
                    ids: vec![NODE_KEY],
                    nested: Vec::new(),
                },
                overrides: self.overrides.clone(),
            }],
            settings: crate::classes::civil::labels::LabelGroupSettings {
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
    let is_catchment = arch_of(doc, catchment)
        .is_some_and(|name| name == "AECC_CATCHMENT");
    if !is_catchment {
        return Err(invalid("the flow path label's catchment is not an AECC_CATCHMENT"));
    }
    if !(arch_of(doc, style).is_some() || object(doc, style).is_some()) {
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
    put_entity(doc, DXF, common, |w| crate::classes::civil::labels::write_record(w, &record), Body { refs, strings })?;
    Ok(handle)
}

/// The dxf name of the entity at `handle`, when it is an Arch entity.
fn arch_of(doc: &CadDocument, handle: Handle) -> Option<String> {
    match doc.get_entity(handle) {
        Some(crate::entities::EntityType::Extended(e)) => match &e.data {
            crate::entities::ExtendedEntityData::Arch(a) => Some(a.dxf_name.clone()),
            _ => None,
        },
        _ => None,
    }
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
    fn arch(doc: &CadDocument, h: Handle) -> crate::classes::arch::ArchEntityData {
        match doc.get_entity(h) {
            Some(EntityType::Extended(e)) => match &e.data {
                ExtendedEntityData::Arch(a) => a.clone(),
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
        overridden.overrides.push(crate::classes::civil::LabelOverride { blocks: Vec::new() });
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
                    ExtendedEntityData::Arch(a) if a.dxf_name == "AECC_FLOWPATH_LABEL" => {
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
            vec![(NODE_KEY, crate::classes::civil::KeyValue::Long(0))],
            "the node key"
        );
        assert_eq!(decoded.labels[0].node.head, NODE_HEAD, "the node head");
        assert_eq!(decoded.labels[0].node.ids, vec![NODE_KEY], "the node ids");
        assert_eq!(decoded.settings.keys, vec![(SET_KEY, crate::classes::civil::KeyValue::None)], "the set key");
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
