//! The alignment single-label writers — the application's create, drag,
//! restyle and erase of the station offset label
//! (`AECC_STATION_OFFSET_LABEL`, rows 15 and 16 of LABEL_CRUD.md) and of
//! the spiral, tangent-intersect and indexed point-of-intersection
//! labels (`AECC_ALIGNMENT_SPIRAL_LABEL`, `AECC_ALIGNMENT_PI_LABEL`,
//! `AECC_ALIGNMENT_INDEXED_PI_LABEL`, rows 11, 12 and 14; the tangent
//! and curve labels' create is [`super::add_alignment_element_label`],
//! their edits ride this file's update and erase).
//!
//! Evidence: the mcpthree `alsingle` series (Civil 3D 2026, stages
//! P0–P4, 2026-12-14; md5s verified against the stage folder's
//! MANIFEST.md5 before reading). All 30 station offset and 40
//! alignment single-label stage records decode and re-encode bit for
//! bit through the shared label grammar. The captured forms this file
//! writes:
//!
//! - Create (station offset, the fixed-point form): one keyed label at
//!   the point key `0x0600102B`, node head `(0, 1, 6)`, one override
//!   block (words `(0, 0)`, 2 bits 00, RC 8) carrying the label's own
//!   reference property (id `0x1C`, set `C0 0C`, type 16), the
//!   settings key `0x0F00B406` with words `(77, 1)`, the four doubles
//!   and no stagger; the eight-reference form (two soft 0, the
//!   alignment soft and hard, the style hard, two trailing soft 0 /
//!   hard 0 slots, the marker style hard). The application's
//!   `StationOffsetLabel.Create(alignment, labelStyle, markerStyle,
//!   point)` produced exactly this for all four created labels.
//! - Create (spiral): the ratio `0x0200D61D`, carried long `0x0100D621`
//!   and element `0x0100D61E` keys, head `(0, 1, 0x1001)`, ids
//!   `[D61E, D621, D61D]`, settings key `0x0F00B409`, words `(71, 1)`,
//!   the five-reference form, no overrides. Create (tangent-intersect
//!   and indexed point-of-intersection): the index key `0x0100D61E`
//!   alone, head `(0, 1, 0x1002)`, settings keys `0x0F00B407` and
//!   `0x0F00B601`, words `(69, 1)`.
//! - The class runs are carried, not derived (the #724 rule): records
//!   whose label keys are equal carry equal runs across this series
//!   (the PI 4 and indexed-PI 4 labels share one run, the PI 5 and
//!   indexed-PI 5 another). A created label gets its class's captured
//!   create run; a caller may carry any run verbatim.
//! - Drag: the label gains the dragged offset — the override property
//!   `0x02` in set `C0 0C`, a type 9 value — appended to the block the
//!   record already has for the station offset label (its RC byte
//!   doubles to 16) and as a fresh block for the alignment single
//!   labels (whose created records carry no block); the alignment
//!   single labels' reference list gains the two trailing soft 0 /
//!   hard 0 anchor slots (the station offset label's list already
//!   carries them from its create). Keys, settings and class run
//!   carry.
//! - Restyle: the style slot only swaps (reference 4, the hard style
//!   slot; everything else byte-identical). The indexed
//!   point-of-intersection label's restyle is refused by name: the
//!   application's own restyle threw ArgumentException (the series'
//!   P2 stage) and no saved pair exists.
//! - Erase: the record disappears and nothing else changes — no other
//!   record names the erased label back (the series' whole-file diffs
//!   show only the per-save churn objects, the #1029 precedent), so no
//!   repair is written.
//!
//! The station offset label's anchored anchor form (the station
//! `0x0200D020` and offset `0x0200D022` doubles) ships beside the
//! fixed-point form: `add_anchored_station_offset_label` writes the
//! anchored create (the owner-controlled `staoffanch` series' P0→P1
//! pairs: two labels "station 100 offset 10" and "station 100 offset
//! −10", each with the anchored keys, node head flag 7 and its own
//! carried class run), and the drag and restyle write the anchored
//! records exactly as the fixed ones (the series' P1→P2 pairs: the
//! same appended dragged-offset property and the same style-slot
//! swap; the drag does not re-anchor — the keys carry). The erase is
//! proven on the same series (P2→P3→P4). Evidence for both series:
//! mcpthree `alsingle` and the userclicks5 `staoffanch` stages
//! (Civil 3D 2026, 2026-12-14; md5s verified against the stage
//! folders' MANIFEST.md5 before reading).
//!
//! Every update qualifies its record first (all-or-nothing): it must
//! decode losslessly, re-encode bit for bit, hold exactly one label
//! and carry the captured reference form; after the write the record
//! is read back and compared, and on a mismatch the original record is
//! written back and the failure is named (the #1163 follow-up's rule).

use super::support::{hard_pointer, invalid, object, put_entity, soft_pointer, Body};
use super::ClassRun;
use crate::classes::civil::{
    LabelGroupLabel, LabelGroupRecord, LabelGroupSettings, LabelNode, LabelOverride, LabelOverrideBlock,
    LabelProperty, LabelValue,
};
use crate::entities::{EntityCommon, EntityType, ExtendedEntityData};
use crate::error::DxfError;
use crate::types::Handle;
use crate::CadDocument;

use super::super::alignment::KeyValue;

/// The station offset label's dxf name.
const STAOFF: &str = "AECC_STATION_OFFSET_LABEL";
/// The five alignment single-label classes the update and erase write.
const SINGLE_CLASSES: [&str; 5] = [
    "AECC_ALIGNMENT_TANGENT_LABEL",
    "AECC_ALIGNMENT_CURVE_LABEL",
    "AECC_ALIGNMENT_SPIRAL_LABEL",
    "AECC_ALIGNMENT_PI_LABEL",
    "AECC_ALIGNMENT_INDEXED_PI_LABEL",
];

/// The label's own reference property (id `0x1C`, set `C0 0C`, type 16
/// — the property names a reference; no stored value), the one override
/// property a created station offset label carries.
fn own_reference_property() -> LabelProperty {
    LabelProperty { id: 0x1C, set: 0x0CC0, value: LabelValue::Ref }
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

/// The dragged offset property (id `0x02`, set `C0 0C`, a type 9 value
/// — the offset from the labelled point to the dragged label).
fn drag_property(drag: [f64; 3]) -> LabelProperty {
    LabelProperty { id: 0x02, set: 0x0CC0, value: LabelValue::Offset(drag) }
}

/// Whether the record's one label already carries the dragged offset
/// property.
fn already_dragged(record: &LabelGroupRecord) -> bool {
    record.labels[0]
        .overrides
        .iter()
        .flat_map(|o| &o.blocks)
        .flat_map(|b| &b.properties)
        .any(|p| p.set == 0x0CC0 && p.id == 0x02)
}

/// A created station offset label's parts by its fields: the point it
/// sits at and the carried class run.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct StationOffsetLabelCreate {
    /// The drawing point the label sits at (the fixed-point anchor
    /// form's keyed point; the series' created labels all sit at the
    /// application's picked point).
    pub point: [f64; 2],
    /// The class run carried (see the module notes). `None` takes the
    /// series' created records' run.
    pub run: Option<ClassRun>,
}

impl StationOffsetLabelCreate {
    /// A created label's fields: the point and the captured create run.
    pub fn new(point: [f64; 2]) -> Self {
        Self { point, run: None }
    }
}

/// The station offset label's captured create run (the class's run on
/// the series' four created labels — byte-identical across them).
fn staoff_default_run() -> ClassRun {
    ClassRun {
        bytes: vec![0x3B, 0x47, 0x52, 0x8D, 0x1F, 0xBF, 0x6C, 0xD0, 0x05, 0xA6, 0xB5, 0x8F, 0xA4, 0xB2, 0x2A, 0xF4, 0x08],
        bits: 135,
    }
}

/// Writes a station offset label at `create.point` — the application's
/// `StationOffsetLabel.Create(alignment, labelStyle, markerStyle,
/// point)` — labeled with `style`, marked with `marker`, on `layer`
/// (the drawing's default when `None`). The record is the captured
/// fixed-point create form (see the [module](self) notes); the
/// references are the captured eight-slot form.
///
/// Refuses a non-finite point, an unknown layer, an alignment that is
/// not an `AECC_ALIGNMENT`, a style or marker that is no civil record,
/// and a class run wider than its bytes. The anchored anchor form is
/// [`add_anchored_station_offset_label`]'s create form (a caller names
/// the anchor form in the type, so the two creates cannot be mixed).
pub fn add_station_offset_label(
    doc: &mut CadDocument,
    alignment: Handle,
    style: Handle,
    marker: Handle,
    layer: Option<&str>,
    create: &StationOffsetLabelCreate,
) -> Result<Handle, DxfError> {
    if !create.point.iter().all(|v| v.is_finite()) {
        return Err(invalid("the station offset label's point is not finite"));
    }
    if create.run.as_ref().is_some_and(|r| r.bits > r.bytes.len() * 8) {
        return Err(invalid("the class run's bit count exceeds its bytes"));
    }
    let is_alignment = arch_of(doc, alignment).is_some_and(|name| crate::classes::civil::kind_of(&name) == Some(crate::classes::civil::CivilKind::Alignment));
    if !is_alignment {
        return Err(invalid("the station offset label's alignment is not an AECC_ALIGNMENT"));
    }
    for (what, handle) in [("style", style), ("marker", marker)] {
        if !(arch_of(doc, handle).is_some() || object(doc, handle).is_some()) {
            return Err(invalid(&format!("the station offset label's {what} must be a civil record")));
        }
    }
    let layer = layer.unwrap_or("0");
    let layer_handle = doc.layers.get(layer).map(|l| l.handle).ok_or_else(|| invalid("layer does not exist"))?;
    let owner = doc.header.model_space_block_handle;
    let handle = doc.allocate_handle();
    let common = EntityCommon {
        handle,
        owner_handle: owner,
        layer: layer.into(),
        layer_handle: Some(layer_handle),
        ..EntityCommon::default()
    };
    let run = create.run.clone().unwrap_or_else(staoff_default_run);
    let record = LabelGroupRecord {
        tag: 0b01_0010,
        tag_bits: None,
        guid: [0; 16],
        word: 0x00FF_FFFF,
        bits: 0b010,
        class_word: 0x1002_5F04,
        form_byte: None,
        labels: vec![LabelGroupLabel {
            node: LabelNode {
                keys: vec![(0x0600_102B, KeyValue::Point(create.point))],
                head: (0, 1, 6),
                ids: vec![0x0600_102B],
                nested: Vec::new(),
            },
            overrides: vec![LabelOverride {
                blocks: vec![LabelOverrideBlock { words: (0, 0), bits: 0, rc: 0x8, properties: vec![own_reference_property()] }],
            }],
        }],
        settings: LabelGroupSettings {
            keys: vec![(0x0F00_B406, KeyValue::None)],
            words: (77, 1),
            doubles: [0.0, 0.0, 0.025, 0.05],
            stagger: 0,
        },
        residual: run.bytes.clone(),
        residual_bits: run.bits,
        close: false,
    };
    let refs = vec![
        soft_pointer(0),
        soft_pointer(0),
        soft_pointer(alignment.value()),
        hard_pointer(style.value()),
        hard_pointer(alignment.value()),
        soft_pointer(0),
        hard_pointer(0),
        hard_pointer(marker.value()),
    ];
    let strings = vec!["AeccImpStaOffsetLabel".to_string(), String::new(), String::new(), String::new()];
    put_entity(doc, STAOFF, common, |w| crate::classes::civil::labels::write_record(w, &record), Body { refs, strings })?;
    Ok(handle)
}

/// A created anchored station offset label's parts by its fields: the
/// station and offset it anchors at along the alignment, and the
/// carried class run.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct AnchoredStationOffsetLabelCreate {
    /// The station along the labelled alignment (the anchored form's
    /// key `0x0200D020`; the series' created labels anchor at 100).
    pub station: f64,
    /// The offset from the alignment (the anchored form's key
    /// `0x0200D022`; the series' created labels carry 10 and −10).
    pub offset: f64,
    /// The class run carried (see the module notes). The anchored
    /// create has no single default — the series' two created records
    /// each carry their own 17-byte run (records whose label keys are
    /// equal share a run; the anchored keys differ here) — so the
    /// caller carries the run the record is compared against.
    pub run: ClassRun,
}

/// Writes a station offset label anchored at `create.station` /
/// `create.offset` along the alignment — the application's create of
/// the anchored anchor form (the owner's "station 100 offset 10" /
/// "station 100 offset −10" labels), labeled with `style`, marked with
/// `marker`, on `layer` (the drawing's default when `None`). The
/// record is the captured anchored create form (see the
/// [module](self) notes and `FIELD_MAP_STAOFFANCH.md` of lane
/// `anchpnl`): the anchored keys `0x0200D020`/`0x0200D022` in the
/// captured stored order (offset first), node head flag 7, ids
/// `[0x0200D020, 0x0200D022]`, the fixed create's override block,
/// settings, eight-reference form and texts, and `create.run` as the
/// class run.
///
/// Refuses a non-finite station or offset, a class run wider than its
/// bytes, an unknown layer, an alignment that is not an
/// `AECC_ALIGNMENT`, and a style or marker that is no civil record.
pub fn add_anchored_station_offset_label(
    doc: &mut CadDocument,
    alignment: Handle,
    style: Handle,
    marker: Handle,
    layer: Option<&str>,
    create: &AnchoredStationOffsetLabelCreate,
) -> Result<Handle, DxfError> {
    if !create.station.is_finite() || !create.offset.is_finite() {
        return Err(invalid("the station offset label's station and offset must be finite"));
    }
    if create.run.bits > create.run.bytes.len() * 8 {
        return Err(invalid("the class run's bit count exceeds its bytes"));
    }
    let is_alignment = arch_of(doc, alignment).is_some_and(|name| crate::classes::civil::kind_of(&name) == Some(crate::classes::civil::CivilKind::Alignment));
    if !is_alignment {
        return Err(invalid("the station offset label's alignment is not an AECC_ALIGNMENT"));
    }
    for (what, handle) in [("style", style), ("marker", marker)] {
        if !(arch_of(doc, handle).is_some() || object(doc, handle).is_some()) {
            return Err(invalid(&format!("the station offset label's {what} must be a civil record")));
        }
    }
    let layer = layer.unwrap_or("0");
    let layer_handle = doc.layers.get(layer).map(|l| l.handle).ok_or_else(|| invalid("layer does not exist"))?;
    let owner = doc.header.model_space_block_handle;
    let handle = doc.allocate_handle();
    let common = EntityCommon {
        handle,
        owner_handle: owner,
        layer: layer.into(),
        layer_handle: Some(layer_handle),
        ..EntityCommon::default()
    };
    let record = LabelGroupRecord {
        tag: 0b01_0010,
        tag_bits: None,
        guid: [0; 16],
        word: 0x00FF_FFFF,
        bits: 0b010,
        class_word: 0x1002_5F04,
        form_byte: None,
        labels: vec![LabelGroupLabel {
            node: LabelNode {
                keys: vec![
                    // The captured stored order: the offset key first,
                    // the station key second (every anchored record of
                    // the series stores them this way).
                    (0x0200_D022, KeyValue::Double(create.offset)),
                    (0x0200_D020, KeyValue::Double(create.station)),
                ],
                head: (0, 1, 7),
                ids: vec![0x0200_D020, 0x0200_D022],
                nested: Vec::new(),
            },
            overrides: vec![LabelOverride {
                blocks: vec![LabelOverrideBlock { words: (0, 0), bits: 0, rc: 0x8, properties: vec![own_reference_property()] }],
            }],
        }],
        settings: LabelGroupSettings {
            keys: vec![(0x0F00_B406, KeyValue::None)],
            words: (77, 1),
            doubles: [0.0, 0.0, 0.025, 0.05],
            stagger: 0,
        },
        residual: create.run.bytes.clone(),
        residual_bits: create.run.bits,
        close: false,
    };
    let refs = vec![
        soft_pointer(0),
        soft_pointer(0),
        soft_pointer(alignment.value()),
        hard_pointer(style.value()),
        hard_pointer(alignment.value()),
        soft_pointer(0),
        hard_pointer(0),
        hard_pointer(marker.value()),
    ];
    let strings = vec!["AeccImpStaOffsetLabel".to_string(), String::new(), String::new(), String::new()];
    put_entity(doc, STAOFF, common, |w| crate::classes::civil::labels::write_record(w, &record), Body { refs, strings })?;
    Ok(handle)
}

/// Which alignment single label an `add_alignment_single_label` call
/// writes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum AlignmentSingleLabelKind {
    /// A spiral label: `AECC_ALIGNMENT_SPIRAL_LABEL`.
    Spiral,
    /// A tangent-intersect label: `AECC_ALIGNMENT_PI_LABEL`.
    TangentIntersection,
    /// An indexed point-of-intersection label:
    /// `AECC_ALIGNMENT_INDEXED_PI_LABEL`.
    IndexedPointOfIntersection,
}

impl AlignmentSingleLabelKind {
    /// The record's dxf name.
    pub fn dxf(self) -> &'static str {
        match self {
            Self::Spiral => "AECC_ALIGNMENT_SPIRAL_LABEL",
            Self::TangentIntersection => "AECC_ALIGNMENT_PI_LABEL",
            Self::IndexedPointOfIntersection => "AECC_ALIGNMENT_INDEXED_PI_LABEL",
        }
    }

    /// The implementation class name the record's first text carries
    /// (the object enabler resolves it at load; the #713 lesson).
    fn class_text(self) -> &'static str {
        match self {
            Self::Spiral => "AeccImpAlignmentSpiralLabel",
            Self::TangentIntersection => "AeccImpAlignmentPILabel",
            Self::IndexedPointOfIntersection => "AeccImpAlignmentIndexedPILabel",
        }
    }

    /// The one bare label-set key the settings name.
    fn set_key(self) -> u32 {
        match self {
            Self::Spiral => 0x0F00_B409,
            Self::TangentIntersection => 0x0F00_B407,
            Self::IndexedPointOfIntersection => 0x0F00_B601,
        }
    }

    /// The settings block's two words.
    fn words(self) -> (u32, u32) {
        match self {
            Self::Spiral => (71, 1),
            Self::TangentIntersection | Self::IndexedPointOfIntersection => (69, 1),
        }
    }

    /// The node head (2 bits, the RC byte, the flag long) and the key
    /// ids the label lists, per the captured create forms.
    fn node_form(self) -> ((u8, u8, u32), Vec<u32>) {
        match self {
            Self::Spiral => ((0, 1, 0x1001), vec![0x0100_D61E, 0x0100_D621, 0x0200_D61D]),
            Self::TangentIntersection | Self::IndexedPointOfIntersection => ((0, 1, 0x1002), vec![0x0100_D61E]),
        }
    }

    /// The class run a created label gets: the captured create run of
    /// the class's created records whose keys are equal (the runs
    /// cluster by key content — the module notes). The two PI classes'
    /// created records carry index 4 and 5, the only indices with a
    /// proven run; another index takes `create.run`.
    fn default_run(self, index: i32) -> Option<ClassRun> {
        let bytes: fn(Vec<u8>) -> ClassRun = |bytes| ClassRun { bytes, bits: 135 };
        match self {
            Self::Spiral => Some(bytes(vec![0x2F, 0xA0, 0x66, 0x1B, 0x98, 0x44, 0x6D, 0x10, 0x09, 0x54, 0x68, 0xCC, 0x38, 0x93, 0x9A, 0xF4, 0x0A])),
            Self::TangentIntersection | Self::IndexedPointOfIntersection => match index {
                4 => Some(bytes(vec![0x15, 0x7E, 0x35, 0x79, 0xAA, 0x0F, 0x6D, 0x10, 0x07, 0x03, 0x1C, 0xB1, 0x7F, 0xD1, 0xBA, 0xF4, 0x0A])),
                5 => Some(bytes(vec![0x0F, 0x84, 0xE2, 0xA9, 0x43, 0x7C, 0x6D, 0x50, 0x0E, 0x37, 0xB9, 0x59, 0x55, 0xA9, 0x5A, 0xF4, 0x0A])),
                _ => None,
            },
        }
    }
}

/// A created alignment single label's parts by its fields.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct AlignmentSingleLabelCreate {
    /// Which label the call writes.
    pub kind: AlignmentSingleLabelKind,
    /// The carried index key `0x0100D61E`: a spiral label names its
    /// spiral element (the application's 1-based element ids); the two
    /// PI classes' records carry the value as the application's create
    /// kept it (the series' created records carry 4 and 5 — what the
    /// value counts is not proven here, and no PI-count check is
    /// claimed).
    pub index: i32,
    /// A spiral label's anchor ratio (key `0x0200D61D`, a fraction of
    /// the element's length; the created records carry 0.5). The two PI
    /// classes carry no ratio key.
    pub ratio: Option<f64>,
    /// A spiral label's carried long (key `0x0100D621`; the created
    /// records carry 273 — its semantics are not proven from the
    /// records, so the caller carries it). The two PI classes carry no
    /// such key.
    pub anchor_long: Option<i32>,
    /// The class run carried (see the module notes). `None` takes the
    /// class's captured create run where one is proven for the keys.
    pub run: Option<ClassRun>,
}

/// Writes an alignment single label of `create` — the application's
/// create of a spiral, tangent-intersect or indexed
/// point-of-intersection label — labeled with `style`, on `layer` (the
/// drawing's default when `None`). The record is the captured create
/// form of the class (see the [module](self) notes); the references
/// are the captured five-slot form.
///
/// Refuses a spiral whose ratio is missing, not finite or off [0, 1],
/// whose carried long is missing, or whose element is not a spiral
/// element of the alignment (a spiral element is neither a line nor an
/// arc — the element kinds this crate reads); a PI label that carries a
/// ratio or a carried long; an unknown layer; an alignment that is not
/// an `AECC_ALIGNMENT`; a style that is no civil record; a class run
/// wider than its bytes; and a PI index with no proven create run and
/// no carried run.
pub fn add_alignment_single_label(
    doc: &mut CadDocument,
    alignment: Handle,
    style: Handle,
    layer: Option<&str>,
    create: &AlignmentSingleLabelCreate,
) -> Result<Handle, DxfError> {
    let kind = create.kind;
    let (head, ids) = kind.node_form();
    let keys = match kind {
        AlignmentSingleLabelKind::Spiral => {
            let ratio = create.ratio.ok_or_else(|| invalid("the spiral label's anchor ratio is missing (the created records carry 0.5)"))?;
            if !ratio.is_finite() || !(0.0..=1.0).contains(&ratio) {
                return Err(invalid("the spiral label's anchor ratio is not a fraction of the element in [0, 1]"));
            }
            let anchor_long = create.anchor_long.ok_or_else(|| invalid("the spiral label's carried long is missing (the created records carry 273; its semantics are not proven)"))?;
            vec![
                (0x0200_D61D, KeyValue::Double(ratio)),
                (0x0100_D621, KeyValue::Long(anchor_long)),
                (0x0100_D61E, KeyValue::Long(create.index)),
            ]
        }
        AlignmentSingleLabelKind::TangentIntersection | AlignmentSingleLabelKind::IndexedPointOfIntersection => {
            if create.ratio.is_some() || create.anchor_long.is_some() {
                return Err(invalid("the PI labels carry no ratio or carried-long key (the created records key the index alone)"));
            }
            vec![(0x0100_D61E, KeyValue::Long(create.index))]
        }
    };
    if create.run.as_ref().is_some_and(|r| r.bits > r.bytes.len() * 8) {
        return Err(invalid("the class run's bit count exceeds its bytes"));
    }
    let run = create
        .run
        .clone()
        .or_else(|| kind.default_run(create.index))
        .ok_or_else(|| invalid("no create run is proven for the PI label's index (the created records carry 4 and 5); carry the class run to create it"))?;
    let is_alignment = arch_of(doc, alignment).is_some_and(|name| crate::classes::civil::kind_of(&name) == Some(crate::classes::civil::CivilKind::Alignment));
    if !is_alignment {
        return Err(invalid("the single label's alignment is not an AECC_ALIGNMENT"));
    }
    if !(arch_of(doc, style).is_some() || object(doc, style).is_some()) {
        return Err(invalid("the single label's style must be a civil record"));
    }
    if kind == AlignmentSingleLabelKind::Spiral {
        let spiral = doc
            .get_entity(alignment)
            .and_then(|e| match e {
                crate::entities::EntityType::Extended(x) => match &x.data {
                    crate::entities::ExtendedEntityData::Arch(a) => a.alignment_elements(),
                    _ => None,
                },
                _ => None,
            })
            .ok_or_else(|| invalid("the spiral label's alignment does not read"))?
            .into_iter()
            .find(|e| i32::from(e.id) == create.index)
            .ok_or_else(|| invalid("the spiral label names an element the alignment does not hold"))?;
        if spiral.kind.is_line() || spiral.kind.is_arc() {
            return Err(invalid("the spiral label's element is not a spiral element (a spiral element is neither a line nor an arc)"));
        }
    }
    let layer = layer.unwrap_or("0");
    let layer_handle = doc.layers.get(layer).map(|l| l.handle).ok_or_else(|| invalid("layer does not exist"))?;
    let owner = doc.header.model_space_block_handle;
    let handle = doc.allocate_handle();
    let common = EntityCommon {
        handle,
        owner_handle: owner,
        layer: layer.into(),
        layer_handle: Some(layer_handle),
        ..EntityCommon::default()
    };
    let record = LabelGroupRecord {
        tag: 0b01_0010,
        tag_bits: None,
        guid: [0; 16],
        word: 0x00FF_FFFF,
        bits: 0b010,
        class_word: 0x1002_5F04,
        form_byte: None,
        labels: vec![LabelGroupLabel {
            node: LabelNode { keys, head, ids, nested: Vec::new() },
            overrides: Vec::new(),
        }],
        settings: LabelGroupSettings {
            keys: vec![(kind.set_key(), KeyValue::None)],
            words: kind.words(),
            doubles: [0.0, 0.0, 0.025, 0.05],
            stagger: 0,
        },
        residual: run.bytes.clone(),
        residual_bits: run.bits,
        close: false,
    };
    let refs = vec![
        soft_pointer(0),
        soft_pointer(0),
        soft_pointer(alignment.value()),
        hard_pointer(style.value()),
        hard_pointer(alignment.value()),
    ];
    let strings = vec![kind.class_text().to_string(), String::new(), String::new(), String::new()];
    put_entity(doc, kind.dxf(), common, |w| crate::classes::civil::labels::write_record(w, &record), Body { refs, strings })?;
    Ok(handle)
}

/// What qualification returns: the record, the entity's common form,
/// its references and texts.
struct Qualified {
    record: LabelGroupRecord,
    common: EntityCommon,
    refs: Vec<(u64, u8)>,
    strings: Vec<String>,
    dxf: String,
}

/// Whether `handle` names a record of `classes` whose record this crate
/// reads and re-encodes bit for bit, holding exactly one label; on
/// success returns the qualified form.
fn qualify(doc: &CadDocument, handle: Handle, classes: &[&str], what: &str) -> Result<Qualified, DxfError> {
    let Some(EntityType::Extended(x)) = doc.get_entity(handle) else {
        return Err(invalid(&format!("the {what} was not found")));
    };
    let ExtendedEntityData::Arch(a) = &x.data else {
        return Err(invalid(&format!("the record is not a {what}")));
    };
    if !classes.contains(&a.dxf_name.as_str()) {
        return Err(invalid(&format!("the record is not a {what}")));
    }
    let data = a.raw_dwg_data.clone().unwrap_or_default();
    let Some((record, start, end)) = a.label_group_record_at() else {
        return Err(invalid(&format!("the {what}'s record is not one this crate reads")));
    };
    if !super::label_group_edit::reencodes(&data, &record, start, end) {
        return Err(invalid(&format!("the {what}'s record does not re-encode bit for bit")));
    }
    if record.labels.len() != 1 {
        return Err(invalid(&format!("the {what}'s record does not hold exactly one label")));
    }
    Ok(Qualified { record, common: x.common.clone(), refs: a.typed_handles(), strings: a.decode().strings, dxf: a.dxf_name.clone() })
}

/// Rebuilds the qualified entity's references as the writer writes them
/// (the size code tells the kind: 5 hard, else soft).
fn ref_list(refs: &[(u64, u8)]) -> Vec<super::support::Ref> {
    refs.iter().map(|r| if r.1 == 5 { hard_pointer(r.0) } else { soft_pointer(r.0) }).collect()
}

/// Writes the qualified entity back with `record` and `refs`.
fn write_qualified(doc: &mut CadDocument, q: &Qualified, record: &LabelGroupRecord, refs: &[(u64, u8)]) -> Result<(), DxfError> {
    put_entity(
        doc,
        &q.dxf,
        q.common.clone(),
        |w| crate::classes::civil::labels::write_record(w, record),
        Body { refs: ref_list(refs), strings: q.strings.clone() },
    )?;
    Ok(())
}

/// Reads the written entity's record and references back.
fn snapshot(doc: &CadDocument, handle: Handle) -> Option<(LabelGroupRecord, Vec<(u64, u8)>)> {
    match doc.get_entity(handle) {
        Some(EntityType::Extended(x)) => match &x.data {
            ExtendedEntityData::Arch(a) => Some((a.label_group_record()?, a.typed_handles())),
            _ => None,
        },
        _ => None,
    }
}

/// An update of an existing station offset label — the captured edit
/// forms. `None` carries a field; the application's saves carry one
/// edit, so the writers refuse an update that sets both.
#[derive(Debug, Clone, PartialEq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct StationOffsetLabelUpdate {
    /// The dragged offset (the override property `0x02`, set `C0 0C`, a
    /// type 9 value — the offset from the labelled point to the dragged
    /// label; the series' drags carry `[10, 10, 0]`).
    pub drag: Option<[f64; 3]>,
    /// The label's new style (the hard style slot swaps; everything
    /// else carries).
    pub style: Option<Handle>,
}

/// Rewrites an existing station offset label (`label`) with `update` —
/// the application's drag or restyle of such a label. The record's
/// keys, settings, class run, texts, handle, owner and layer carry.
///
/// The record is qualified first (see the [module](self) notes). After
/// the write the record is read back and compared; on a mismatch the
/// original record is written back and the failure is named.
///
/// Refused, by name: a `label` that is not a civil record; a record of
/// another class; a record that is not one this crate reads or does
/// not re-encode bit for bit; an update that sets both fields; a drag
/// on a label that already carries the dragged offset; an update whose
/// reference list is not the captured eight-slot form; a restyle whose
/// style slot (reference 4) is not the hard style slot.
pub fn set_station_offset_label(doc: &mut CadDocument, label: Handle, update: &StationOffsetLabelUpdate) -> Result<(), DxfError> {
    let q = qualify(doc, label, &[STAOFF], "station offset label")?;
    if update.drag.is_some() && update.style.is_some() {
        return Err(invalid("the update sets a drag and a restyle (the application's saves carry one edit)"));
    }
    let record = &q.record;
    if q.refs.len() != 8 {
        return Err(invalid("the label's reference list is not the captured eight-slot create form"));
    }
    let mut new_record = record.clone();
    let mut new_refs = q.refs.clone();
    if let Some(drag) = update.drag {
        if already_dragged(record) {
            return Err(invalid("the label already carries the dragged offset"));
        }
        let label0 = &mut new_record.labels[0];
        let block = match label0.overrides.last_mut() {
            Some(block) => match block.blocks.last_mut() {
                Some(block) => block,
                None => return Err(invalid("the label's carried override holds no block")),
            },
            None => {
                label0.overrides.push(LabelOverride {
                    blocks: vec![LabelOverrideBlock { words: (0, 0), bits: 0, rc: 0, properties: Vec::new() }],
                });
                label0.overrides.last_mut().unwrap().blocks.last_mut().unwrap()
            }
        };
        block.properties.push(drag_property(drag));
        block.rc = (block.properties.len() * 8) as u8;
    }
    if let Some(style) = update.style {
        if q.refs[3].1 != 5 {
            return Err(invalid("the label's style slot (reference 4) is not the hard style slot"));
        }
        if !(arch_of(doc, style).is_some() || object(doc, style).is_some()) {
            return Err(invalid("the label's new style must be a civil record"));
        }
        new_refs[3] = (style.value(), 5);
    }
    write_qualified(doc, &q, &new_record, &new_refs)?;
    // The record and references read back as written; on a mismatch the
    // original record is restored and the failure is named.
    if snapshot(doc, label).as_ref() != Some(&(new_record, new_refs.clone())) {
        write_qualified(doc, &q, record, &q.refs)?;
        return Err(invalid("the written station offset label does not read back through the reader"));
    }
    Ok(())
}

/// Removes an existing station offset label (`label`) from the drawing
/// — the application's deletion of such a label (the label's own
/// `Erase`). The capture (the mcpthree `alsingle` series' P2 → P3 and
/// P3 → P4 stages) shows what that leaves in the file: the label's
/// record disappears and nothing else changes — nothing names the label
/// back (the series' whole-file diffs show only the per-save churn
/// objects), so no repair is written.
///
/// The record is qualified first (all-or-nothing): it must be a station
/// offset label that decodes losslessly and re-encodes bit for bit.
///
/// Refused, by name: a `label` that is not a civil record; a record of
/// another class; a record that is not one this crate reads or does not
/// re-encode bit for bit.
pub fn remove_station_offset_label(doc: &mut CadDocument, label: Handle) -> Result<(), DxfError> {
    qualify(doc, label, &[STAOFF], "station offset label")?;
    if doc.remove_entity(label).is_none() {
        return Err(invalid("the station offset label was not found"));
    }
    Ok(())
}

/// An update of an existing alignment single label (the tangent, curve,
/// spiral, tangent-intersect and indexed point-of-intersection classes)
/// — the captured edit forms. `None` carries a field; the application's
/// saves carry one edit, so the writers refuse an update that sets both.
#[derive(Debug, Clone, PartialEq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct AlignmentSingleLabelUpdate {
    /// The dragged offset (the override property `0x02`, set `C0 0C`, a
    /// type 9 value — the offset from the labelled point to the dragged
    /// label; the series' drags carry `[10, 10, 0]`).
    pub drag: Option<[f64; 3]>,
    /// The label's new style (the hard style slot swaps; everything
    /// else carries).
    pub style: Option<Handle>,
}

/// Rewrites an existing alignment single label (`label`) with `update`
/// — the application's drag or restyle of such a label. The record's
/// keys, settings, class run, texts, handle, owner and layer carry.
///
/// The record is qualified first (see the [module](self) notes). After
/// the write the record is read back and compared; on a mismatch the
/// original record is written back and the failure is named.
///
/// Refused, by name: a `label` that is not a civil record; a record of
/// another class (the station offset label has its own writer); a
/// record that is not one this crate reads or does not re-encode bit
/// for bit; an update that sets both fields; a drag on a record that
/// already carries an override block (the series' drags ride on bare
/// created records — the capture that would settle it: an application
/// save of a label dragged a second time); a drag whose reference list
/// is not the captured five-slot create form; a restyle of the indexed
/// point-of-intersection class (the application's own restyle threw
/// ArgumentException — no saved pair exists); a restyle whose style slot
/// (reference 4) is not the hard style slot.
pub fn set_alignment_single_label(doc: &mut CadDocument, label: Handle, update: &AlignmentSingleLabelUpdate) -> Result<(), DxfError> {
    let q = qualify(doc, label, &SINGLE_CLASSES, "alignment single label")?;
    if q.dxf == "AECC_STATION_OFFSET_LABEL" {
        return Err(invalid("the record is a station offset label (it has its own writer)"));
    }
    if update.drag.is_some() && update.style.is_some() {
        return Err(invalid("the update sets a drag and a restyle (the application's saves carry one edit)"));
    }
    if !q.record.labels[0].overrides.is_empty() {
        return Err(invalid(
            "the label already carries an override block and no drag-after-override pair is captured (the capture that would settle it: an application save of a label dragged a second time)",
        ));
    }
    let mut new_record = q.record.clone();
    let mut new_refs = q.refs.clone();
    if let Some(drag) = update.drag {
        if q.refs.len() != 5 {
            return Err(invalid("the label's reference list is not the captured five-slot create form (a dragged record's seven-slot form has no saved second drag)"));
        }
        new_record.labels[0].overrides = vec![LabelOverride {
            blocks: vec![LabelOverrideBlock {
                words: (0, 0),
                bits: 0,
                rc: 0x8,
                properties: vec![drag_property(drag)],
            }],
        }];
        // The dragged record's two trailing anchor slots (soft 0, hard 0).
        new_refs.push((0, 4));
        new_refs.push((0, 5));
    }
    if let Some(style) = update.style {
        if q.dxf == "AECC_ALIGNMENT_INDEXED_PI_LABEL" {
            return Err(invalid(
                "the indexed point-of-intersection label's restyle pair is not captured (the application's own restyle threw ArgumentException — the series' P2 stage)",
            ));
        }
        if q.refs.len() != 5 {
            return Err(invalid("the label's reference list is not the captured five-slot create form"));
        }
        if q.refs[3].1 != 5 {
            return Err(invalid("the label's style slot (reference 4) is not the hard style slot"));
        }
        if !(arch_of(doc, style).is_some() || object(doc, style).is_some()) {
            return Err(invalid("the label's new style must be a civil record"));
        }
        new_refs[3] = (style.value(), 5);
    }
    write_qualified(doc, &q, &new_record, &new_refs)?;
    // The record and references read back as written; on a mismatch the
    // original record is restored and the failure is named.
    if snapshot(doc, label).as_ref() != Some(&(new_record, new_refs.clone())) {
        write_qualified(doc, &q, &q.record, &q.refs)?;
        return Err(invalid("the written alignment single label does not read back through the reader"));
    }
    Ok(())
}

/// Removes an existing alignment single label (`label`) from the
/// drawing — the application's deletion of such a label (the label's
/// own `Erase`). The capture (the mcpthree `alsingle` series' P2 → P3
/// and P3 → P4 stages) shows what that leaves in the file: the label's
/// record disappears and nothing else changes — nothing names the label
/// back, so no repair is written.
///
/// The record is qualified first (all-or-nothing): it must be one of
/// the five alignment single-label classes and decode losslessly and
/// re-encode bit for bit.
///
/// Refused, by name: a `label` that is not a civil record; a record of
/// another class (the station offset label has its own writer); a
/// record that is not one this crate reads or does not re-encode bit
/// for bit.
pub fn remove_alignment_single_label(doc: &mut CadDocument, label: Handle) -> Result<(), DxfError> {
    let q = qualify(doc, label, &SINGLE_CLASSES, "alignment single label")?;
    if q.dxf == "AECC_STATION_OFFSET_LABEL" {
        return Err(invalid("the record is a station offset label (it has its own writer)"));
    }
    if doc.remove_entity(label).is_none() {
        return Err(invalid("the alignment single label was not found"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::super::alignment_labels::{add_alignment_element_label, AlignmentElementLabelCarried, AlignmentElementLabelGroup, AlignmentElementLabelKind};
    use crate::classes::civil::{
        add_alignment_with_curves, add_point_label_style, ensure_civil, StationOffsetAnchor, VertexCurve,
    };
    use crate::classes::arch::ArchEntityData;
    use crate::io::dwg::{DwgReader, DwgWriter};
    use crate::types::{DxfVersion, Vector2};

    fn drawing() -> CadDocument {
        let mut doc = CadDocument::new();
        doc.version = DxfVersion::AC1032;
        ensure_civil(&mut doc).unwrap();
        doc
    }

    fn entity(doc: &CadDocument, h: Handle) -> ArchEntityData {
        match doc.get_entity(h) {
            Some(EntityType::Extended(e)) => match &e.data {
                ExtendedEntityData::Arch(a) => a.clone(),
                _ => panic!("not arch"),
            },
            _ => panic!("missing"),
        }
    }

    fn refs_of(data: &ArchEntityData) -> Vec<(u64, u8)> {
        data.typed_handles().iter().map(|r| (r.0, r.1)).collect()
    }

    /// The record and references of the entity at `h`.
    fn snap(doc: &CadDocument, h: Handle) -> (LabelGroupRecord, Vec<(u64, u8)>) {
        let a = entity(doc, h);
        (a.label_group_record().expect("the record decodes"), refs_of(&a))
    }

    fn roundtrip(doc: &CadDocument, tag: &str) -> CadDocument {
        let path = std::env::temp_dir().join(format!("rt_singlelabel_{tag}_{}.dwg", std::process::id()));
        DwgWriter::write_to_file(&path, doc).unwrap();
        let back = DwgReader::from_file(&path).unwrap().read().unwrap();
        std::fs::remove_file(&path).unwrap();
        back
    }

    /// An alignment with a spiral element (an L-spiral-L), and the id of
    /// its spiral element.
    fn spiral_alignment(doc: &mut CadDocument) -> (Handle, i32) {
        let al = add_alignment_with_curves(
            doc,
            "AL-S",
            &[Vector2::new(0.0, 0.0), Vector2::new(100.0, 0.0), Vector2::new(200.0, 60.0)],
            &[VertexCurve::SpiralCurveSpiral { spiral_in: 20.0, radius: 60.0, spiral_out: 20.0 }],
            None,
        )
        .unwrap();
        let spiral = entity(doc, al)
            .alignment_elements()
            .unwrap()
            .into_iter()
            .find(|e| !e.kind.is_line() && !e.kind.is_arc())
            .expect("the alignment holds a spiral element");
        (al, i32::from(spiral.id))
    }

    /// A created station offset label round-trips its fields, references,
    /// class text and class run; the drag and restyle reproduce the
    /// captured edit forms (the property appended to the carried block
    /// with its RC doubled; the style slot alone swapped); the erase
    /// removes the record alone.
    #[test]
    fn created_station_offset_label_round_trip_and_edits() {
        let mut doc = drawing();
        let al = add_alignment_with_curves(
            &mut doc,
            "AL-O",
            &[Vector2::new(0.0, 0.0), Vector2::new(100.0, 0.0), Vector2::new(200.0, 60.0)],
            &[VertexCurve::Arc(80.0)],
            None,
        )
        .unwrap();
        let style = add_point_label_style(&mut doc, "STAOFF", |_| {}).unwrap();
        let marker = add_point_label_style(&mut doc, "STAOFF MARKER", |_| {}).unwrap();
        let other = add_point_label_style(&mut doc, "STAOFF OTHER", |_| {}).unwrap();
        let h = add_station_offset_label(&mut doc, al, style, marker, None, &StationOffsetLabelCreate::new([100.0, 50.0])).unwrap();
        let a = entity(&doc, h);
        assert_eq!(a.dxf_name, "AECC_STATION_OFFSET_LABEL");
        assert_eq!(a.cpp_class_name, "AeccDbStaOffsetLabel");
        assert_eq!(a.decode().strings[0], "AeccImpStaOffsetLabel");
        assert_eq!(
            a.station_offset_labels(),
            Some(vec![crate::classes::civil::StationOffsetLabel { anchor: StationOffsetAnchor::Fixed([100.0, 50.0]), dragged: None }])
        );
        let record = a.label_group_record().expect("the record decodes");
        assert_eq!(record.settings.words, (77, 1));
        assert_eq!(record.settings.keys, vec![(0x0F00_B406, crate::classes::civil::KeyValue::None)]);
        assert_eq!(record.residual, staoff_default_run().bytes);
        assert_eq!(record.residual_bits, 135);
        let block = &record.labels[0].overrides[0].blocks[0];
        assert_eq!((block.words, block.bits, block.rc), ((0, 0), 0, 0x8));
        assert_eq!(block.properties, vec![own_reference_property()]);
        assert_eq!(
            refs_of(&a),
            vec![(0, 4), (0, 4), (al.value(), 4), (style.value(), 5), (al.value(), 5), (0, 4), (0, 5), (marker.value(), 5)]
        );
        // The drag: the property appended to the carried block, its RC
        // doubled, the references untouched.
        set_station_offset_label(&mut doc, h, &StationOffsetLabelUpdate { drag: Some([10.0, 10.0, 0.0]), ..Default::default() }).unwrap();
        let a = entity(&doc, h);
        assert_eq!(
            a.station_offset_labels().unwrap()[0].dragged,
            Some([10.0, 10.0, 0.0])
        );
        let record = a.label_group_record().unwrap();
        let block = &record.labels[0].overrides[0].blocks[0];
        assert_eq!((block.properties.len(), block.rc), (2, 0x10));
        assert_eq!(block.properties[0], own_reference_property());
        assert_eq!(block.properties[1], drag_property([10.0, 10.0, 0.0]));
        assert_eq!(refs_of(&a).len(), 8);
        // A second drag is refused.
        let r = set_station_offset_label(&mut doc, h, &StationOffsetLabelUpdate { drag: Some([1.0, 1.0, 0.0]), ..Default::default() });
        assert!(matches!(r, Err(e) if e.to_string().contains("already carries the dragged offset")));
        // The restyle: the style slot alone swaps.
        set_station_offset_label(&mut doc, h, &StationOffsetLabelUpdate { style: Some(other), ..Default::default() }).unwrap();
        let a = entity(&doc, h);
        assert_eq!(refs_of(&a)[3], (other.value(), 5));
        assert_eq!(a.label_group_record().unwrap(), record, "the record carries");
        // Both fields set is refused.
        let r = set_station_offset_label(&mut doc, h, &StationOffsetLabelUpdate { drag: Some([1.0, 1.0, 0.0]), style: Some(style) });
        assert!(matches!(r, Err(e) if e.to_string().contains("sets a drag and a restyle")));
        // The round trip.
        let back = roundtrip(&doc, "staoff");
        let a = entity(&back, h);
        assert_eq!(a.station_offset_labels().unwrap()[0].dragged, Some([10.0, 10.0, 0.0]));
        assert_eq!(refs_of(&a)[3], (other.value(), 5));
        // The erase: the record gone; a second erase refused.
        remove_station_offset_label(&mut doc, h).unwrap();
        assert!(doc.get_entity(h).is_none());
        let r = remove_station_offset_label(&mut doc, h);
        assert!(matches!(r, Err(e) if e.to_string().contains("was not found")));
    }

    /// A created anchored station offset label round-trips its
    /// anchored keys, references, class text and carried run; a
    /// non-finite station and a run wider than its bytes are refused.
    #[test]
    fn created_anchored_station_offset_label_round_trips() {
        let mut doc = drawing();
        let al = add_alignment_with_curves(&mut doc, "AL-AN", &[Vector2::new(0.0, 0.0), Vector2::new(100.0, 0.0)], &[], None).unwrap();
        let style = add_point_label_style(&mut doc, "STAOFF A", |_| {}).unwrap();
        let marker = add_point_label_style(&mut doc, "STAOFF MARKER", |_| {}).unwrap();
        let create = AnchoredStationOffsetLabelCreate { station: 100.0, offset: 10.0, run: staoff_default_run() };
        let h = add_anchored_station_offset_label(&mut doc, al, style, marker, None, &create).unwrap();
        let a = entity(&doc, h);
        assert_eq!(a.dxf_name, "AECC_STATION_OFFSET_LABEL");
        assert_eq!(a.cpp_class_name, "AeccDbStaOffsetLabel");
        assert_eq!(a.decode().strings[0], "AeccImpStaOffsetLabel");
        assert_eq!(
            a.station_offset_labels(),
            Some(vec![crate::classes::civil::StationOffsetLabel {
                anchor: StationOffsetAnchor::Anchored { station: 100.0, offset: 10.0 },
                dragged: None,
            }])
        );
        // The anchored record form: the anchored keys in the captured
        // stored order (offset first), node head flag 7, the ids in the
        // captured order, the fixed create's override block, settings,
        // eight-reference form and carried run.
        let record = a.label_group_record().expect("the record decodes");
        assert_eq!(record.labels[0].node.keys, vec![(0x0200_D022, KeyValue::Double(10.0)), (0x0200_D020, KeyValue::Double(100.0))]);
        assert_eq!(record.labels[0].node.head, (0, 1, 7));
        assert_eq!(record.labels[0].node.ids, vec![0x0200_D020, 0x0200_D022]);
        let block = &record.labels[0].overrides[0].blocks[0];
        assert_eq!((block.words, block.bits, block.rc), ((0, 0), 0, 0x8));
        assert_eq!(block.properties, vec![own_reference_property()]);
        assert_eq!(record.settings.words, (77, 1));
        assert_eq!(record.residual, staoff_default_run().bytes);
        assert_eq!(record.residual_bits, 135);
        assert_eq!(
            refs_of(&a),
            vec![(0, 4), (0, 4), (al.value(), 4), (style.value(), 5), (al.value(), 5), (0, 4), (0, 5), (marker.value(), 5)]
        );
        // The round trip.
        let back = roundtrip(&doc, "staoff_anchored");
        let a = entity(&back, h);
        assert_eq!(
            a.station_offset_labels().unwrap()[0].anchor,
            StationOffsetAnchor::Anchored { station: 100.0, offset: 10.0 }
        );
        // The refusals: a non-finite station; a run wider than its
        // bytes; an unknown alignment.
        let wide = AnchoredStationOffsetLabelCreate { station: 100.0, offset: 10.0, run: ClassRun { bytes: vec![0; 4], bits: 40 } };
        let r = add_anchored_station_offset_label(&mut doc, al, style, marker, None, &wide);
        assert!(matches!(r, Err(e) if e.to_string().contains("bit count exceeds its bytes")));
        let nan = AnchoredStationOffsetLabelCreate { station: f64::NAN, offset: 10.0, run: staoff_default_run() };
        let r = add_anchored_station_offset_label(&mut doc, al, style, marker, None, &nan);
        assert!(matches!(r, Err(e) if e.to_string().contains("must be finite")));
        let r = add_anchored_station_offset_label(&mut doc, style, style, marker, None, &create);
        assert!(matches!(r, Err(e) if e.to_string().contains("not an AECC_ALIGNMENT")));
    }

    /// The anchored anchor form (the user labels' station/offset keys)
    /// reads through the typed reader and refuses every edit by name;
    /// its erase works.
    #[test]
    fn the_anchored_anchor_form_edits_and_erases() {
        let mut doc = drawing();
        let al = add_alignment_with_curves(
            &mut doc,
            "AL-A",
            &[Vector2::new(0.0, 0.0), Vector2::new(100.0, 0.0)],
            &[],
            None,
        )
        .unwrap();
        let style = add_point_label_style(&mut doc, "STAOFF", |_| {}).unwrap();
        let marker = add_point_label_style(&mut doc, "STAOFF MARKER", |_| {}).unwrap();
        // The anchored record, hand-laid in the captured form (the
        // series' P0 user labels: the offset and station keys in the
        // captured stored order, the node head (0, 1, 7), the ids in
        // the captured order).
        let owner = doc.header.model_space_block_handle;
        let handle = doc.allocate_handle();
        let common = EntityCommon {
            handle,
            owner_handle: owner,
            layer: "0".into(),
            layer_handle: doc.layers.get("0").map(|l| l.handle),
            ..EntityCommon::default()
        };
        let record = LabelGroupRecord {
            tag: 0b01_0010,
            tag_bits: None,
            guid: [0; 16],
            word: 0x00FF_FFFF,
            bits: 0b010,
            class_word: 0x1002_5F04,
            form_byte: None,
            labels: vec![LabelGroupLabel {
                node: LabelNode {
                    keys: vec![(0x0200_D022, KeyValue::Double(19.69)), (0x0200_D020, KeyValue::Double(316.81))],
                    head: (0, 1, 7),
                    ids: vec![0x0200_D020, 0x0200_D022],
                    nested: Vec::new(),
                },
                overrides: vec![LabelOverride {
                    blocks: vec![LabelOverrideBlock { words: (0, 0), bits: 0, rc: 0x8, properties: vec![own_reference_property()] }],
                }],
            }],
            settings: LabelGroupSettings {
                keys: vec![(0x0F00_B406, KeyValue::None)],
                words: (77, 1),
                doubles: [0.0, 0.0, 0.025, 0.05],
                stagger: 0,
            },
            residual: staoff_default_run().bytes,
            residual_bits: 135,
            close: false,
        };
        let refs = vec![
            soft_pointer(0),
            soft_pointer(0),
            soft_pointer(al.value()),
            hard_pointer(style.value()),
            hard_pointer(al.value()),
            soft_pointer(0),
            hard_pointer(0),
            hard_pointer(marker.value()),
        ];
        put_entity(&mut doc, STAOFF, common, |w| crate::classes::civil::labels::write_record(w, &record), Body { refs, strings: vec![String::new(); 4] }).unwrap();
        let a = entity(&doc, handle);
        assert_eq!(
            a.station_offset_labels().unwrap()[0].anchor,
            StationOffsetAnchor::Anchored { station: 316.81, offset: 19.69 }
        );
        // The drag appends the dragged-offset property to the carried
        // block, its RC doubled (the staoffanch series' P1→P2 form);
        // the keys carry — the label stays anchored at its station.
        set_station_offset_label(&mut doc, handle, &StationOffsetLabelUpdate { drag: Some([10.0, 10.0, 0.0]), ..Default::default() }).unwrap();
        let a = entity(&doc, handle);
        let (record, _) = snap(&doc, handle);
        assert_eq!(record.labels[0].overrides[0].blocks[0].rc, 0x10, "the block's RC doubles");
        assert_eq!(a.station_offset_labels().unwrap()[0].dragged, Some([10.0, 10.0, 0.0]));
        assert_eq!(
            a.station_offset_labels().unwrap()[0].anchor,
            StationOffsetAnchor::Anchored { station: 316.81, offset: 19.69 },
            "the drag does not re-anchor"
        );
        // A second drag is refused (the record already carries it).
        assert!(matches!(
            set_station_offset_label(&mut doc, handle, &StationOffsetLabelUpdate { drag: Some([1.0, 1.0, 0.0]), ..Default::default() }),
            Err(_)
        ));
        // The restyle swaps the style slot alone (the staoffanch
        // series' P1→P2 form; the anchored keys carry).
        let other = add_point_label_style(&mut doc, "STAOFF B", |_| {}).unwrap();
        set_station_offset_label(&mut doc, handle, &StationOffsetLabelUpdate { style: Some(other), ..Default::default() }).unwrap();
        let (record, refs) = snap(&doc, handle);
        assert_eq!(refs[3], (other.value(), 5), "the style slot swapped");
        assert_eq!(record.labels[0].overrides[0].blocks[0].rc, 0x10, "the restyle leaves the drag in place");
        // The erase removes the record alone.
        remove_station_offset_label(&mut doc, handle).unwrap();
        assert!(doc.get_entity(handle).is_none());
    }

    /// A created spiral, tangent-intersect and indexed
    /// point-of-intersection label round-trip their fields, references,
    /// class texts, settings and captured create runs.
    #[test]
    fn created_alignment_single_labels_round_trip() {
        let mut doc = drawing();
        let (al, spiral_id) = spiral_alignment(&mut doc);
        let style = add_point_label_style(&mut doc, "SINGLE", |_| {}).unwrap();
        let spiral = add_alignment_single_label(
            &mut doc,
            al,
            style,
            None,
            &AlignmentSingleLabelCreate {
                kind: AlignmentSingleLabelKind::Spiral,
                index: spiral_id,
                ratio: Some(0.5),
                anchor_long: Some(273),
                run: None,
            },
        )
        .unwrap();
        let pi = add_alignment_single_label(
            &mut doc,
            al,
            style,
            None,
            &AlignmentSingleLabelCreate {
                kind: AlignmentSingleLabelKind::TangentIntersection,
                index: 4,
                ratio: None,
                anchor_long: None,
                run: None,
            },
        )
        .unwrap();
        let ipi = add_alignment_single_label(
            &mut doc,
            al,
            style,
            Some("0"),
            &AlignmentSingleLabelCreate {
                kind: AlignmentSingleLabelKind::IndexedPointOfIntersection,
                index: 5,
                ratio: None,
                anchor_long: None,
                run: None,
            },
        )
        .unwrap();
        let a = entity(&doc, spiral);
        assert_eq!(a.dxf_name, "AECC_ALIGNMENT_SPIRAL_LABEL");
        assert_eq!(a.cpp_class_name, "AeccDbAlignmentSpiralLabel");
        assert_eq!(a.decode().strings[0], "AeccImpAlignmentSpiralLabel");
        assert_eq!(a.label_spiral_labels(), vec![crate::classes::civil::AlignmentSpiralLabel { index: spiral_id, ratio: 0.5, anchor_long: 273 }]);
        let record = a.label_group_record().unwrap();
        assert_eq!(record.settings.words, (71, 1));
        assert_eq!(record.settings.keys, vec![(0x0F00_B409, crate::classes::civil::KeyValue::None)]);
        assert_eq!(record.residual, AlignmentSingleLabelKind::Spiral.default_run(0).unwrap().bytes);
        assert_eq!(record.labels[0].node.head, (0, 1, 0x1001));
        assert_eq!(record.labels[0].node.ids, vec![0x0100_D61E, 0x0100_D621, 0x0200_D61D]);
        assert_eq!(refs_of(&a), vec![(0, 4), (0, 4), (al.value(), 4), (style.value(), 5), (al.value(), 5)]);
        let a = entity(&doc, pi);
        assert_eq!(a.dxf_name, "AECC_ALIGNMENT_PI_LABEL");
        assert_eq!(a.decode().strings[0], "AeccImpAlignmentPILabel");
        assert_eq!(a.label_pi_labels(), vec![crate::classes::civil::AlignmentPiLabel { index: 4 }]);
        let record = a.label_group_record().unwrap();
        assert_eq!(record.settings.words, (69, 1));
        assert_eq!(record.settings.keys, vec![(0x0F00_B407, crate::classes::civil::KeyValue::None)]);
        assert_eq!(record.labels[0].node.head, (0, 1, 0x1002));
        assert_eq!(record.residual, AlignmentSingleLabelKind::TangentIntersection.default_run(4).unwrap().bytes);
        let a = entity(&doc, ipi);
        assert_eq!(a.dxf_name, "AECC_ALIGNMENT_INDEXED_PI_LABEL");
        assert_eq!(a.decode().strings[0], "AeccImpAlignmentIndexedPILabel");
        assert_eq!(a.label_pi_labels(), vec![crate::classes::civil::AlignmentPiLabel { index: 5 }]);
        let record = a.label_group_record().unwrap();
        assert_eq!(record.settings.keys, vec![(0x0F00_B601, crate::classes::civil::KeyValue::None)]);
        assert_eq!(record.residual, AlignmentSingleLabelKind::IndexedPointOfIntersection.default_run(5).unwrap().bytes);
        let back = roundtrip(&doc, "single");
        assert_eq!(entity(&back, spiral).label_spiral_labels(), entity(&doc, spiral).label_spiral_labels());
        assert_eq!(entity(&back, pi).label_pi_labels(), entity(&doc, pi).label_pi_labels());
        assert_eq!(entity(&back, ipi).label_pi_labels(), entity(&doc, ipi).label_pi_labels());
    }

    /// The writers refuse out-of-form input: a spiral without its ratio
    /// or carried long or on a line element, a ratio off [0, 1], a PI
    /// with a ratio key, a PI index without a proven run and without a
    /// carried run, a non-finite station offset point, an unknown layer,
    /// a non-alignment and a style that is no civil record.
    #[test]
    fn the_single_label_writers_refuse_out_of_form_input() {
        let mut doc = drawing();
        let (al, spiral_id) = spiral_alignment(&mut doc);
        let style = add_point_label_style(&mut doc, "SINGLE", |_| {}).unwrap();
        let line_id = entity(&doc, al).alignment_elements().unwrap().into_iter().find(|e| e.kind.is_line()).unwrap().id as i32;
        let create = |doc: &mut CadDocument, kind: AlignmentSingleLabelKind, index: i32, ratio: Option<f64>, long: Option<i32>, run: Option<ClassRun>| {
            add_alignment_single_label(doc, al, style, None, &AlignmentSingleLabelCreate { kind, index, ratio, anchor_long: long, run })
        };
        let refuse = |r: Result<Handle, DxfError>, phrase: &str| assert!(matches!(r, Err(e) if e.to_string().contains(phrase)), "wanted {phrase:?}");
        refuse(create(&mut doc, AlignmentSingleLabelKind::Spiral, spiral_id, None, Some(273), None), "anchor ratio is missing");
        refuse(create(&mut doc, AlignmentSingleLabelKind::Spiral, spiral_id, Some(1.5), Some(273), None), "not a fraction of the element");
        refuse(create(&mut doc, AlignmentSingleLabelKind::Spiral, spiral_id, Some(f64::NAN), Some(273), None), "not a fraction of the element");
        refuse(create(&mut doc, AlignmentSingleLabelKind::Spiral, spiral_id, Some(0.5), None, None), "carried long is missing");
        refuse(create(&mut doc, AlignmentSingleLabelKind::Spiral, line_id, Some(0.5), Some(273), None), "not a spiral element");
        refuse(create(&mut doc, AlignmentSingleLabelKind::Spiral, 99, Some(0.5), Some(273), None), "does not hold");
        refuse(create(&mut doc, AlignmentSingleLabelKind::TangentIntersection, 4, Some(0.5), None, None), "carry no ratio or carried-long key");
        refuse(create(&mut doc, AlignmentSingleLabelKind::TangentIntersection, 4, None, Some(273), None), "carry no ratio or carried-long key");
        refuse(create(&mut doc, AlignmentSingleLabelKind::TangentIntersection, 7, None, None, None), "no create run is proven");
        // The same index with a carried run is accepted.
        create(&mut doc, AlignmentSingleLabelKind::TangentIntersection, 7, None, None, Some(staoff_default_run())).unwrap();
        // A class run wider than its bytes.
        refuse(
            create(&mut doc, AlignmentSingleLabelKind::Spiral, spiral_id, Some(0.5), Some(273), Some(ClassRun { bytes: vec![0; 4], bits: 135 })),
            "bit count exceeds its bytes",
        );
        // A point that is not finite, an unknown layer, a style that is
        // no civil record.
        refuse(add_station_offset_label(&mut doc, al, style, style, None, &StationOffsetLabelCreate::new([f64::NAN, 0.0])), "point is not finite");
        refuse(add_station_offset_label(&mut doc, al, style, style, Some("NOPE"), &StationOffsetLabelCreate::new([0.0, 0.0])), "layer does not exist");
        refuse(add_station_offset_label(&mut doc, al, Handle::new(0xDEAD), style, None, &StationOffsetLabelCreate::new([0.0, 0.0])), "style must be a civil record");
        // An alignment that is not an alignment.
        let not_alignment = add_point_label_style(&mut doc, "NOT AN ALIGNMENT", |_| {}).unwrap();
        refuse(
            add_station_offset_label(&mut doc, not_alignment, style, style, None, &StationOffsetLabelCreate::new([0.0, 0.0])),
            "alignment is not an AECC_ALIGNMENT",
        );
    }

    /// The alignment single labels' drag and restyle reproduce the
    /// captured edit forms (a fresh override block and the two trailing
    /// anchor slots on a drag; the style slot alone on a restyle); the
    /// indexed point-of-intersection restyle and every second edit are
    /// refused by name; the erase removes the record alone.
    #[test]
    fn alignment_single_label_edits_and_erase() {
        let mut doc = drawing();
        let (al, spiral_id) = spiral_alignment(&mut doc);
        let style = add_point_label_style(&mut doc, "SINGLE", |_| {}).unwrap();
        let other = add_point_label_style(&mut doc, "SINGLE OTHER", |_| {}).unwrap();
        let mut create = |kind: AlignmentSingleLabelKind, index: i32| {
            let (ratio, long) = if kind == AlignmentSingleLabelKind::Spiral { (Some(0.5), Some(273)) } else { (None, None) };
            add_alignment_single_label(&mut doc, al, style, None, &AlignmentSingleLabelCreate { kind, index, ratio, anchor_long: long, run: None }).unwrap()
        };
        let spiral = create(AlignmentSingleLabelKind::Spiral, spiral_id);
        let pi = create(AlignmentSingleLabelKind::TangentIntersection, 4);
        let ipi = create(AlignmentSingleLabelKind::IndexedPointOfIntersection, 5);
        // The drag: a fresh override block, the two trailing anchor
        // slots.
        let drag = AlignmentSingleLabelUpdate { drag: Some([10.0, 10.0, 0.0]), ..Default::default() };
        set_alignment_single_label(&mut doc, spiral, &drag).unwrap();
        let a = entity(&doc, spiral);
        let block = &a.label_group_record().unwrap().labels[0].overrides[0].blocks[0];
        assert_eq!((block.words, block.bits, block.rc), ((0, 0), 0, 0x8));
        assert_eq!(block.properties, vec![drag_property([10.0, 10.0, 0.0])]);
        assert_eq!(refs_of(&a), vec![(0, 4), (0, 4), (al.value(), 4), (style.value(), 5), (al.value(), 5), (0, 4), (0, 5)]);
        // A second drag is refused.
        let r = set_alignment_single_label(&mut doc, spiral, &drag);
        assert!(matches!(r, Err(e) if e.to_string().contains("already carries an override block")));
        // The restyle swaps the style slot alone; the indexed
        // point-of-intersection restyle is refused by name.
        let restyle = AlignmentSingleLabelUpdate { style: Some(other), ..Default::default() };
        set_alignment_single_label(&mut doc, pi, &restyle).unwrap();
        assert_eq!(refs_of(&entity(&doc, pi))[3], (other.value(), 5));
        let err = set_alignment_single_label(&mut doc, ipi, &restyle).unwrap_err().to_string();
        assert!(err.contains("restyle pair is not captured"), "{err}");
        assert_eq!(snap(&doc, ipi).0.residual, AlignmentSingleLabelKind::IndexedPointOfIntersection.default_run(5).unwrap().bytes);
        // Both fields set is refused.
        let r = set_alignment_single_label(&mut doc, pi, &AlignmentSingleLabelUpdate { drag: Some([1.0, 1.0, 0.0]), style: Some(style) });
        assert!(matches!(r, Err(e) if e.to_string().contains("sets a drag and a restyle")));
        // The erases: the records gone; a second erase refused.
        remove_alignment_single_label(&mut doc, spiral).unwrap();
        remove_alignment_single_label(&mut doc, pi).unwrap();
        remove_alignment_single_label(&mut doc, ipi).unwrap();
        assert!(doc.get_entity(spiral).is_none() && doc.get_entity(pi).is_none() && doc.get_entity(ipi).is_none());
        let r = remove_alignment_single_label(&mut doc, spiral);
        assert!(matches!(r, Err(e) if e.to_string().contains("was not found")));
    }

    // ---- The captured application stages (read-only; the tests skip
    // without the capture folders) ----

    /// The captured stage folder's drawing, opened.
    fn cap_open(dir: &std::path::Path, name: &str) -> CadDocument {
        DwgReader::from_file(dir.join(name)).unwrap().read().unwrap()
    }

    /// The entity data at `handle` (a captured drawing's own handle).
    fn arch_at(doc: &CadDocument, handle: u64) -> ArchEntityData {
        match doc.get_entity(Handle::new(handle)) {
            Some(EntityType::Extended(e)) => match &e.data {
                ExtendedEntityData::Arch(a) => a.clone(),
                _ => panic!("{handle:#x} is not an arch entity"),
            },
            _ => panic!("{handle:#x} is missing"),
        }
    }

    /// Everything a create or edit is compared on (see [`full`]).
    type Recorded = (LabelGroupRecord, Vec<(u64, u8)>, Vec<String>, String, String, String);

    /// The sorted handles of `classes`' records in the drawing.
    fn class_handles(doc: &CadDocument, classes: &[&str]) -> Vec<u64> {
        let mut v: Vec<u64> = doc
            .entities()
            .filter_map(|e| match e {
                EntityType::Extended(x) => match &x.data {
                    ExtendedEntityData::Arch(a) if classes.contains(&a.dxf_name.as_str()) => Some(x.common.handle.value()),
                    _ => None,
                },
                _ => None,
            })
            .collect();
        v.sort();
        v
    }

    /// The handles `later` holds and `earlier` does not (the stage's
    /// created or erased records, per the handle sets alone).
    fn stage_diff(later: &CadDocument, earlier: &CadDocument, classes: &[&str]) -> Vec<u64> {
        let old = class_handles(earlier, classes);
        class_handles(later, classes).into_iter().filter(|h| old.binary_search(h).is_err()).collect()
    }

    /// The record, references, texts, dxf name, cpp class and layer of
    /// `handle` — everything a create or edit is compared on.
    fn full(doc: &CadDocument, handle: u64) -> Recorded {
        let a = arch_at(doc, handle);
        let layer = match doc.get_entity(Handle::new(handle)) {
            Some(EntityType::Extended(e)) => e.common.layer.clone(),
            _ => panic!("the label is an extended entity"),
        };
        (a.label_group_record().expect("the record decodes"), a.typed_handles(), a.decode().strings, a.dxf_name.clone(), a.cpp_class_name.clone(), layer)
    }

    /// Every record of `classes` in the drawing decodes and re-encodes
    /// bit for bit.
    fn assert_all_reencode(doc: &CadDocument, classes: &[&str], stage: &str) {
        for h in class_handles(doc, classes) {
            let a = arch_at(doc, h);
            let data = a.raw_dwg_data.clone().unwrap_or_default();
            let Some((record, start, end)) = a.label_group_record_at() else {
                panic!("{stage} {h:#x} does not decode");
            };
            assert!(super::super::label_group_edit::reencodes(&data, &record, start, end), "{stage} {h:#x} does not re-encode bit for bit");
        }
    }

    /// The captured drag's offset (the override property `0x02`'s value).
    fn drag_offset(record: &LabelGroupRecord) -> [f64; 3] {
        for p in record.labels[0].overrides.iter().flat_map(|o| &o.blocks).flat_map(|b| &b.properties) {
            if p.id == 0x02 {
                match &p.value {
                    crate::classes::civil::LabelValue::Offset(d) => return *d,
                    _ => panic!("the captured drag's property is no offset"),
                }
            }
        }
        panic!("the captured drag carries no offset property");
    }

    /// The captured application stages (the `STAOFF_CAP_DIR` folder:
    /// `P0_staoff_0.dwg` … `P4_staoff_4.dwg`) decode and re-encode bit
    /// for bit; the writers reproduce the application's create, drag,
    /// restyle and erase records field for field: the four created
    /// labels from the stage's own point, style, marker and layer; the
    /// two drags with the stage's own offset (the property appended to
    /// the carried block, its RC doubled); the two restyles with the
    /// stage's own target (the style slot alone swaps); the erases
    /// leave exactly the application's after-record sets; and the
    /// edited drawing round-trips with every remaining record equal to
    /// the application's. Skipped without the capture.
    #[test]
    fn captured_staoff_stages_reproduce() {
        let Some(dir) = std::env::var_os("STAOFF_CAP_DIR").map(std::path::PathBuf::from) else { return };
        let stage = |n: &str| format!("P{n}_staoff_{n}.dwg");
        // (1) every stage's records decode and re-encode bit for bit.
        for n in ["0", "1", "2", "3", "4"] {
            assert_all_reencode(&cap_open(&dir, &stage(n)), &[STAOFF], &stage(n));
        }
        let p0 = cap_open(&dir, &stage("0"));
        let p1 = cap_open(&dir, &stage("1"));
        let p2 = cap_open(&dir, &stage("2"));
        let p3 = cap_open(&dir, &stage("3"));
        let p4 = cap_open(&dir, &stage("4"));
        let created = stage_diff(&p1, &p0, &[STAOFF]);
        assert_eq!(created.len(), 4, "the capture creates four station offset labels");
        // (2) the creates: the stage's own point, style, marker, layer
        // and run — each written record equals the application's field
        // for field.
        let mut doc = p0;
        for app in &created {
            let (record, refs, strings, dxf, cpp, layer) = full(&p1, *app);
            let point = match &record.labels[0].node.keys[0].1 {
                crate::classes::civil::KeyValue::Point(p) => *p,
                v => panic!("the created label's key is {v:?}, not the fixed point"),
            };
            let h = add_station_offset_label(
                &mut doc,
                Handle::new(refs[2].0),
                Handle::new(refs[3].0),
                Handle::new(refs[7].0),
                Some(&layer),
                &StationOffsetLabelCreate { point, run: None },
            )
            .unwrap();
            assert_eq!(full(&doc, h.value()), (record, refs, strings, dxf, cpp, layer), "{app:#x}: the created record");
        }
        // (3) the edits: per created label, the P2 stage names the edit
        // — the record grew (a drag) or the style slot alone moved (a
        // restyle). The restyle target sits in the P1 stage.
        let mut doc = cap_open(&dir, &stage("1"));
        for app in &created {
            let h = Handle::new(*app);
            let (p1record, p1refs, ..) = full(&doc, *app);
            let (p2record, p2refs, ..) = full(&p2, *app);
            if p2record != p1record {
                let drag = drag_offset(&p2record);
                set_station_offset_label(&mut doc, h, &StationOffsetLabelUpdate { drag: Some(drag), ..Default::default() }).unwrap();
            } else {
                assert!(p2refs[3].0 != p1refs[3].0, "{app:#x}: the P2 stage names no edit");
                let target = p2refs[3].0;
                assert!(doc.objects.contains_key(&Handle::new(target)), "{app:#x}: the captured restyle target {target:#x} sits in P1");
                set_station_offset_label(&mut doc, h, &StationOffsetLabelUpdate { style: Some(Handle::new(target)), ..Default::default() }).unwrap();
            }
            assert_eq!(full(&doc, *app), full(&p2, *app), "{app:#x}: the edited record");
        }
        // (4) the erases: exactly the application's after-record sets.
        let erased3 = stage_diff(&p2, &p3, &[STAOFF]);
        assert_eq!(erased3.len(), 2, "the P2→P3 stage erases two labels");
        for app in &erased3 {
            remove_station_offset_label(&mut doc, Handle::new(*app)).unwrap();
        }
        assert_eq!(class_handles(&doc, &[STAOFF]), class_handles(&p3, &[STAOFF]), "P3: the after-erase set");
        let erased4 = stage_diff(&p3, &p4, &[STAOFF]);
        assert_eq!(erased4.len(), 2, "the P3→P4 stage erases two labels");
        for app in &erased4 {
            remove_station_offset_label(&mut doc, Handle::new(*app)).unwrap();
        }
        assert_eq!(class_handles(&doc, &[STAOFF]), class_handles(&p4, &[STAOFF]), "P4: the after-erase set");
        // (5) the edited drawing round-trips; every remaining record
        // still equals the application's.
        let back = roundtrip(&doc, "staoff_cap");
        for app in class_handles(&p4, &[STAOFF]) {
            assert_eq!(full(&back, app), full(&p4, app), "{app:#x}: the round-tripped record");
        }
    }

    /// The captured application stages (the `ALSINGLE_CAP_DIR` folder:
    /// `P0_alsingle_0.dwg` … `P4_alsingle_4.dwg`) decode and re-encode
    /// bit for bit; the writers reproduce the application's create,
    /// drag, restyle and erase: the spiral, tangent-intersect and
    /// indexed point-of-intersection labels from the stage's own keys,
    /// style, layer and run; the element labels (rows 9 and 10) join
    /// through their own shipped writer with the stage's own run so the
    /// edits compare exactly; each drag appends the stage's own offset
    /// property and the two trailing anchor slots; each restyle swaps
    /// the style slot alone (the spiral's and tangent-intersect's
    /// targets are new in P2, so where the target does not resolve in
    /// the P1 drawing the writer takes one that sits there and the
    /// comparison is the slot's swap alone); the indexed
    /// point-of-intersection restyle is refused (the application's own
    /// threw) and its record carries; the erases leave exactly the
    /// application's after-record sets; the edited drawing round-trips.
    /// Skipped without the capture.
    #[test]
    fn captured_alsingle_stages_reproduce() {
        let Some(dir) = std::env::var_os("ALSINGLE_CAP_DIR").map(std::path::PathBuf::from) else { return };
        let single = ["AECC_ALIGNMENT_TANGENT_LABEL", "AECC_ALIGNMENT_CURVE_LABEL", "AECC_ALIGNMENT_SPIRAL_LABEL", "AECC_ALIGNMENT_PI_LABEL", "AECC_ALIGNMENT_INDEXED_PI_LABEL"];
        let creates = ["AECC_ALIGNMENT_SPIRAL_LABEL", "AECC_ALIGNMENT_PI_LABEL", "AECC_ALIGNMENT_INDEXED_PI_LABEL"];
        let stage = |n: &str| format!("P{n}_alsingle_{n}.dwg");
        // (1) every stage's records decode and re-encode bit for bit.
        for n in ["0", "1", "2", "3", "4"] {
            assert_all_reencode(&cap_open(&dir, &stage(n)), &single, &stage(n));
        }
        let p0 = cap_open(&dir, &stage("0"));
        let p1 = cap_open(&dir, &stage("1"));
        let p2 = cap_open(&dir, &stage("2"));
        let p3 = cap_open(&dir, &stage("3"));
        let p4 = cap_open(&dir, &stage("4"));
        // The stage's created records, per class (the P1\P0 sets).
        let mut created = std::collections::BTreeMap::<&str, Vec<u64>>::new();
        for class in single {
            let d = stage_diff(&p1, &p0, &[class]);
            created.insert(class, d);
        }
        // (2) the creates: the three single-label classes through this
        // file's writer, exact.
        let mut doc = p0;
        for class in creates {
            for app in &created[class] {
                let (record, refs, strings, dxf, cpp, layer) = full(&p1, *app);
                let kind = match dxf.as_str() {
                    "AECC_ALIGNMENT_SPIRAL_LABEL" => AlignmentSingleLabelKind::Spiral,
                    "AECC_ALIGNMENT_PI_LABEL" => AlignmentSingleLabelKind::TangentIntersection,
                    _ => AlignmentSingleLabelKind::IndexedPointOfIntersection,
                };
                let (index, ratio, long) = match kind {
                    AlignmentSingleLabelKind::Spiral => {
                        let l = arch_at(&p1, *app).label_spiral_labels()[0];
                        (l.index, Some(l.ratio), Some(l.anchor_long))
                    }
                    _ => (arch_at(&p1, *app).label_pi_labels()[0].index, None, None),
                };
                let h = add_alignment_single_label(
                    &mut doc,
                    Handle::new(refs[2].0),
                    Handle::new(refs[3].0),
                    Some(&layer),
                    &AlignmentSingleLabelCreate { kind, index, ratio, anchor_long: long, run: None },
                )
                .unwrap();
                assert_eq!(full(&doc, h.value()), (record, refs, strings, dxf, cpp, layer), "{app:#x}: the created record");
            }
        }
        // The element labels (rows 9 and 10) join through their own
        // shipped writer with the stage's own run, so the edited forms
        // compare exactly.
        for class in ["AECC_ALIGNMENT_TANGENT_LABEL", "AECC_ALIGNMENT_CURVE_LABEL"] {
            for app in &created[class] {
                let (record, refs, strings, dxf, cpp, layer) = full(&p1, *app);
                let kind = if dxf == "AECC_ALIGNMENT_TANGENT_LABEL" { AlignmentElementLabelKind::Tangent } else { AlignmentElementLabelKind::Curve };
                let l = arch_at(&p1, *app).label_element_labels()[0];
                let group = AlignmentElementLabelGroup {
                    kind,
                    index: l.index,
                    ratio: l.ratio,
                    overrides: Vec::new(),
                    carried: AlignmentElementLabelCarried { bytes: [0; 16], run: ClassRun { bytes: record.residual.clone(), bits: record.residual_bits } },
                };
                let h = add_alignment_element_label(&mut doc, Handle::new(refs[2].0), Handle::new(refs[3].0), Some(&layer), &group).unwrap();
                assert_eq!(full(&doc, h.value()), (record, refs, strings, dxf, cpp, layer), "{app:#x}: the created record");
            }
        }
        // (3) the edits: per created label, the P2 stage names the edit
        // — the record grew (a drag) or the style slot alone moved (a
        // restyle). A label neither dragged nor restyled is the indexed
        // point-of-intersection one whose restyle the application's own
        // save threw away: the writer refuses the restyle by name.
        let mut doc = cap_open(&dir, &stage("1"));
        // Styles the P1 drawing holds (the created records' own style
        // slots), for the restyles whose captured target is new in P2.
        let mut styles: Vec<u64> = single.iter().flat_map(|c| created[c].iter()).map(|app| full(&p1, *app).1[3].0).collect();
        styles.sort_unstable();
        styles.dedup();
        for class in single {
            for app in &created[class] {
                let h = Handle::new(*app);
                let (p1record, p1refs, ..) = full(&doc, *app);
                let (p2record, p2refs, ..) = full(&p2, *app);
                if p2record != p1record {
                    let drag = drag_offset(&p2record);
                    set_alignment_single_label(&mut doc, h, &AlignmentSingleLabelUpdate { drag: Some(drag), ..Default::default() }).unwrap();
                    assert_eq!(full(&doc, *app), full(&p2, *app), "{app:#x}: the dragged record");
                } else if p2refs != p1refs {
                    assert_eq!(p2record, p1record, "{app:#x}: the restyled record carries");
                    let target = p2refs[3].0;
                    let chosen = if doc.objects.contains_key(&Handle::new(target)) {
                        target
                    } else {
                        *styles.iter().find(|s| **s != p1refs[3].0).expect("another style sits in P1")
                    };
                    assert_ne!(chosen, p1refs[3].0, "{app:#x}: the restyle moves the slot");
                    set_alignment_single_label(&mut doc, h, &AlignmentSingleLabelUpdate { style: Some(Handle::new(chosen)), ..Default::default() }).unwrap();
                    let (got_record, got_refs, got_strings, got_dxf, got_cpp, got_layer) = full(&doc, *app);
                    let (want_record, want_refs, want_strings, want_dxf, want_cpp, want_layer) = full(&p2, *app);
                    assert_eq!(got_record, want_record, "{app:#x}: the restyled record");
                    assert_eq!(got_refs.len(), want_refs.len(), "{app:#x}: the restyled reference count");
                    for i in 0..got_refs.len() {
                        if i == 3 {
                            assert_eq!(got_refs[3], (chosen, 5), "{app:#x}: the style slot");
                        } else {
                            assert_eq!(got_refs[i], want_refs[i], "{app:#x}: reference {i} carries");
                        }
                    }
                    assert_eq!((got_strings, got_dxf, got_cpp, got_layer), (want_strings, want_dxf, want_cpp, want_layer), "{app:#x}: the restyled form");
                } else {
                    // The application's own restyle threw (the P2 stage
                    // keeps the label): the writer refuses the restyle
                    // by name and the record carries.
                    let chosen = *styles.iter().find(|s| **s != p1refs[3].0).expect("another style sits in P1");
                    let err = set_alignment_single_label(&mut doc, h, &AlignmentSingleLabelUpdate { style: Some(Handle::new(chosen)), ..Default::default() })
                        .expect_err("the indexed point-of-intersection restyle is refused")
                        .to_string();
                    assert!(err.contains("restyle pair is not captured"), "{err}");
                    assert_eq!(full(&doc, *app), full(&p2, *app), "{app:#x}: the refused label carries");
                }
            }
        }
        // (4) the erases: exactly the application's after-record sets.
        let erased3 = stage_diff(&p2, &p3, &single);
        assert_eq!(erased3.len(), 5, "the P2→P3 stage erases the dragged five");
        for app in &erased3 {
            remove_alignment_single_label(&mut doc, Handle::new(*app)).unwrap();
        }
        assert_eq!(class_handles(&doc, &single), class_handles(&p3, &single), "P3: the after-erase set");
        let erased4 = stage_diff(&p3, &p4, &single);
        assert_eq!(erased4.len(), 5, "the P3→P4 stage erases the restyled five and the refused label");
        for app in &erased4 {
            remove_alignment_single_label(&mut doc, Handle::new(*app)).unwrap();
        }
        assert_eq!(class_handles(&doc, &single), class_handles(&p4, &single), "P4: the after-erase set");
        // (5) the edited drawing round-trips; every remaining record
        // still equals the application's.
        let back = roundtrip(&doc, "alsingle_cap");
        for app in class_handles(&p4, &single) {
            assert_eq!(full(&back, app), full(&p4, app), "{app:#x}: the round-tripped record");
        }
    }

    /// The captured anchored-create stages (the `STAOFFANCH_CAP_DIR`
    /// folder: `P0_staoffanch_0.dwg` … `P4_staoffanch_4.dwg`) hold the
    /// series' five stages with the captured counts, and every record
    /// decodes and re-encodes bit for bit. The anchored create
    /// reproduces the application's two created records field for field
    /// from the stage's own station, offset, style, marker, layer and
    /// run (the run carried from the record itself — the anchored
    /// create has no single default); the drag reproduces the
    /// application's dragged record exactly (the stage's own offset,
    /// the keys carrying); the restyle the stage's own target (the
    /// style slot alone swaps); the erases leave exactly the
    /// application's after-record sets; the edited drawing round-trips
    /// with every surviving record equal to the application's. Skipped
    /// without the capture.
    #[test]
    fn captured_staoffanch_stages_reproduce() {
        let Some(dir) = std::env::var_os("STAOFFANCH_CAP_DIR").map(std::path::PathBuf::from) else { return };
        let stage = |n: &str| format!("P{n}_staoffanch_{n}.dwg");
        // (1) the folder holds the series' five stages with the
        // captured counts, and every record decodes and re-encodes
        // bit for bit.
        for (n, want) in [("0", 4usize), ("1", 6), ("2", 6), ("3", 5), ("4", 4)] {
            let doc = cap_open(&dir, &stage(n));
            assert_eq!(class_handles(&doc, &[STAOFF]).len(), want, "{}: the stage's record count", stage(n));
            assert_all_reencode(&doc, &[STAOFF], &stage(n));
        }
        let p0 = cap_open(&dir, &stage("0"));
        let p1 = cap_open(&dir, &stage("1"));
        let p2 = cap_open(&dir, &stage("2"));
        let p3 = cap_open(&dir, &stage("3"));
        let p4 = cap_open(&dir, &stage("4"));
        // The stage's created records (the P1\P0 set): both anchored.
        let created = stage_diff(&p1, &p0, &[STAOFF]);
        assert_eq!(created.len(), 2, "the capture creates two anchored station offset labels");
        // (2) the creates: the stage's own station, offset, style,
        // marker, layer and carried run — each written record equals
        // the application's field for field.
        let mut doc = p0;
        for app in &created {
            let (record, refs, strings, dxf, cpp, layer) = full(&p1, *app);
            let (mut station, mut offset) = (None, None);
            for (k, v) in &record.labels[0].node.keys {
                match (*k, v) {
                    (0x0200_D020, KeyValue::Double(s)) => station = Some(*s),
                    (0x0200_D022, KeyValue::Double(o)) => offset = Some(*o),
                    _ => panic!("{app:#x}: the created label's key {k:#x} is not the anchored form"),
                }
            }
            let (Some(station), Some(offset)) = (station, offset) else {
                panic!("{app:#x}: the created label's keys are not the anchored form");
            };
            let run = ClassRun { bytes: record.residual.clone(), bits: record.residual_bits };
            let h = add_anchored_station_offset_label(
                &mut doc,
                Handle::new(refs[2].0),
                Handle::new(refs[3].0),
                Handle::new(refs[7].0),
                Some(&layer),
                &AnchoredStationOffsetLabelCreate { station, offset, run },
            )
            .unwrap();
            assert_eq!(full(&doc, h.value()), (record, refs, strings, dxf, cpp, layer), "{app:#x}: the created record");
        }
        // (3) the edits: the record that grew in P2 is the drag (the
        // stage's own offset; the anchored keys carry), the other the
        // restyle (the stage's own target; it sits in the P1 stage).
        let mut doc = cap_open(&dir, &stage("1"));
        for app in &created {
            let h = Handle::new(*app);
            let (p1record, p1refs, ..) = full(&doc, *app);
            let (p2record, p2refs, ..) = full(&p2, *app);
            if p2record != p1record {
                let drag = drag_offset(&p2record);
                set_station_offset_label(&mut doc, h, &StationOffsetLabelUpdate { drag: Some(drag), ..Default::default() }).unwrap();
            } else {
                assert!(p2refs[3].0 != p1refs[3].0, "{app:#x}: the P2 stage names no edit");
                let target = p2refs[3].0;
                assert!(doc.objects.contains_key(&Handle::new(target)), "{app:#x}: the captured restyle target {target:#x} sits in P1");
                set_station_offset_label(&mut doc, h, &StationOffsetLabelUpdate { style: Some(Handle::new(target)), ..Default::default() }).unwrap();
            }
            assert_eq!(full(&doc, *app), full(&p2, *app), "{app:#x}: the edited record");
        }
        // (4) the erases: exactly the application's after-record sets.
        let erased3 = stage_diff(&p2, &p3, &[STAOFF]);
        assert_eq!(erased3.len(), 1, "the P2→P3 stage erases one label");
        for app in &erased3 {
            remove_station_offset_label(&mut doc, Handle::new(*app)).unwrap();
        }
        assert_eq!(class_handles(&doc, &[STAOFF]), class_handles(&p3, &[STAOFF]), "P3: the after-erase set");
        let erased4 = stage_diff(&p3, &p4, &[STAOFF]);
        assert_eq!(erased4.len(), 1, "the P3→P4 stage erases one label");
        for app in &erased4 {
            remove_station_offset_label(&mut doc, Handle::new(*app)).unwrap();
        }
        assert_eq!(class_handles(&doc, &[STAOFF]), class_handles(&p4, &[STAOFF]), "P4: the after-erase set");
        // (5) the edited drawing round-trips; every remaining record
        // still equals the application's.
        let back = roundtrip(&doc, "staoffanch_cap");
        for app in class_handles(&p4, &[STAOFF]) {
            assert_eq!(full(&back, app), full(&p4, app), "{app:#x}: the round-tripped record");
        }
    }
}

