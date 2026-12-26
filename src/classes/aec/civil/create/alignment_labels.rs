//! Alignment label groups (a labeled alignment's station, minor station
//! and geometry point labels), written by their fields.
//!
//! A label group is an entity in model space whose class data is the
//! record [`labels.rs`](super::super::labels) reads: a class header, the
//! labels as keyed property sets with their overrides, then the group's
//! settings (a label set key, two words, five doubles, the band range)
//! and the kind's own tail (a station increment, or the geometry point
//! kinds), closed by `B, BS 0x04BE`. The record names no handle; the
//! alignment and the label style are the entity's references:
//!
//! ```text
//! references: soft 0, soft 0, alignment (soft), label style (hard),
//!   per label { alignment (hard) }
//! texts: the kind's implementation class text (`AeccImp*`), three empty texts
//! ```
//!
//! The form is the corpus's (Align-2, Align-6A, Labels-Alignments,
//! Parcel-1A): every label carries `2 bits 00, RC 1, BL flag` after its
//! keys and lists its label set's key ids; the first and last label of a
//! station group carry the begin/end marks instead of a station when the
//! alignment is labeled left to right. Records a drawing stores in
//! another form (nested labels, unknown override value types) are not
//! written: the typed fields below cannot hold them, and the corpus
//! builder leaves such a group as a gap.

use super::support::*;
use super::ClassRun;
use crate::entities::EntityCommon;
use crate::error::DxfError;
use crate::types::Handle;
use crate::CadDocument;

/// The kind of an alignment label group: which labeled set it places
/// labels for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum AlignmentLabelGroupKind {
    /// Major station labels (`AECC_ALIGNMENT_STATION_LABEL_GROUP`).
    Station,
    /// Minor station labels (`AECC_ALIGNMENT_MINOR_STATION_LABEL_GROUP`).
    MinorStation,
    /// Geometry point labels (`AECC_ALIGNMENT_GEOMPOINT_LABEL_GROUP`).
    GeomPoint,
    /// Station equation labels (`AECC_ALIGNMENT_STAEQU_LABEL_GROUP`).
    /// The recorded created form is an EMPTY group whose class run is
    /// not the mapped range/increment run — the create serves it
    /// through [`add_alignment_label_group_with_raw_run`], with the
    /// class run's bits given raw.
    StaEqu,
    /// Design speed labels (`AECC_ALIGNMENT_DESIGNSPEED_LABEL_GROUP`).
    /// Same created form as [`Self::StaEqu`]: EMPTY, the class run
    /// given raw.
    DesignSpeed,
    /// Superelevation labels (`AECC_ALIGNMENT_SUPERELEVATION_LABEL_GROUP`).
    /// Same created form as [`Self::StaEqu`]: EMPTY, the class run
    /// (the critical-point table) given raw. The kind takes the style
    /// restyle (`set_alignment_label_group` with the record's own
    /// labels and the class run given raw) — the ln7 oracle's isolated
    /// restyle pair.
    SuperElevation,
    /// Vertical geometry point labels
    /// (`AECC_ALIGNMENT_VAGEOMPOINT_LABELING`). The created form is a
    /// 139-label record whose per-label head and per-label reference
    /// pair the create's label grammar does not serve: the create is
    /// [`add_alignment_label_group_with_record`], the application's own
    /// record and references given verbatim. The kind takes the style
    /// restyle (`set_alignment_label_group`, the record's own labels
    /// and class run given raw) — the ln6 oracle, whose stage carries
    /// the drag of sub-entity 0 the update does not serve.
    VerticalGeomPoint,
    /// Cant labels (`AECC_ALIGNMENT_CANT_LABEL_GROUP`). Same created
    /// form as [`Self::StaEqu`]: EMPTY, the class run given raw. No
    /// update is recorded for the kind (the ln8 oracle's application
    /// restyle threw), so [`set_alignment_label_group`] refuses it by
    /// name.
    Cant,
}

impl AlignmentLabelGroupKind {
    /// The entity class and its C++ name, per kind.
    pub fn dxf(self) -> &'static str {
        match self {
            Self::Station => "AECC_ALIGNMENT_STATION_LABEL_GROUP",
            Self::MinorStation => "AECC_ALIGNMENT_MINOR_STATION_LABEL_GROUP",
            Self::GeomPoint => "AECC_ALIGNMENT_GEOMPOINT_LABEL_GROUP",
            Self::StaEqu => "AECC_ALIGNMENT_STAEQU_LABEL_GROUP",
            Self::DesignSpeed => "AECC_ALIGNMENT_DESIGNSPEED_LABEL_GROUP",
            Self::SuperElevation => "AECC_ALIGNMENT_SUPERELEVATION_LABEL_GROUP",
            Self::VerticalGeomPoint => "AECC_ALIGNMENT_VAGEOMPOINT_LABELING",
            Self::Cant => "AECC_ALIGNMENT_CANT_LABEL_GROUP",
        }
    }

    /// The class text the record carries (strings[0]): the implementation
    /// class's name — Civil creates the object through its `AeccImp*` class,
    /// and the enabler resolves that name at load.
    fn class_text(self) -> &'static str {
        match self {
            Self::Station => "AeccImpAlignmentStationLabeling",
            Self::MinorStation => "AeccImpAlignmentMinorStationLabeling",
            Self::GeomPoint => "AeccImpAlignmentGeomPointLabeling",
            Self::StaEqu => "AeccImpAlignmentStaEquLabeling",
            Self::DesignSpeed => "AeccImpAlignmentDesignSpeedLabeling",
            Self::SuperElevation => "AeccImpAlignmentSuperelevationLabeling",
            Self::VerticalGeomPoint => "AeccImpAlignmentVAGeomPointLabeling",
            Self::Cant => "AeccImpAlignmentCantLabeling",
        }
    }

    /// The label set key the group's settings name (a bare key: type
    /// 0x0F carries no value).
    fn set_key(self) -> u32 {
        match self {
            Self::Station => 0x0F00_B401,
            Self::MinorStation => 0x0F00_B402,
            Self::GeomPoint => 0x0F00_B403,
            Self::StaEqu => 0x0F00_B404,
            Self::DesignSpeed => 0x0F00_B405,
            Self::SuperElevation => 0x0F00_B40B,
            Self::VerticalGeomPoint => 0x0F00_B600,
            Self::Cant => 0x0F00_B602,
        }
    }

    /// The BL every label carries after its keys (station and minor
    /// station labels 0x1000, geometry point labels 0x1003). The
    /// station-equation kind has no recorded label form and never
    /// reaches this value: the create refuses labels for it, and the
    /// update refuses the class.
    fn label_flag(self) -> u32 {
        match self {
            Self::Station | Self::MinorStation => 0x1000,
            Self::GeomPoint => 0x1003,
            Self::StaEqu | Self::DesignSpeed | Self::SuperElevation | Self::VerticalGeomPoint | Self::Cant => 0,
        }
    }

    /// The key ids a label lists, in the samples' order (the label set's
    /// fields: a station group labels stations and the begin/end marks, a
    /// minor group only stations, a geometry point group the point's
    /// property, index and mark keys).
    fn label_ids(self) -> &'static [u32] {
        match self {
            Self::Station => &[0x0200_D020, 0x0300_D622, 0x0300_D623],
            Self::MinorStation => &[0x0200_D020],
            Self::GeomPoint => &[0x0100_D068, 0x0100_D61E, 0x0100_D621, 0x0200_D61D],
            // No recorded label form (see `label_flag`): the guards
            // above refuse labels for the kind before this is reached.
            Self::StaEqu | Self::DesignSpeed | Self::SuperElevation | Self::VerticalGeomPoint | Self::Cant => &[],
        }
    }
}

/// The typed value of a label's key.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum LabelKeyValue {
    /// A BD (`0x02..` keys: the station 0x0200D020, the intervals
    /// 0x0200D61F major and 0x0200D620 minor, the geometry point mark
    /// 0x0200D61D).
    Double(f64),
    /// A BL (`0x01..` keys: the geometry point property 0x0100D068 and
    /// index 0x0100D61E).
    Long(u32),
    /// One byte (`0x03..` keys: the begin/end marks 0x0300D622/23).
    Byte(u8),
}

/// The value of a label override's property, by the property's 7-bit
/// type (`labels.rs` reads these five).
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum LabelOverrideValue {
    /// Type 3 or 26: one byte.
    Byte(u8),
    /// Type 2: a BD.
    Double(f64),
    /// Types 8 and 9: three BD (a point, a dragged offset).
    Point([f64; 3]),
    /// Types 13 and 25: a BL.
    Long(u32),
    /// Type 24: the label's overridden text (the string the record
    /// stores, its property ids numeric and its trailing zero included,
    /// as the crate's own reader surfaces it).
    Text(String),
    /// Type 16: the property names a reference; no value.
    None,
}

impl LabelOverrideValue {
    fn type_bits(&self) -> u32 {
        match self {
            Self::Double(_) => 2,
            Self::Byte(_) => 3,
            Self::Point(_) => 9,
            Self::Long(_) => 13,
            Self::Text(_) => 24,
            Self::None => 16,
        }
    }
}

/// One property of a label's override: the property set `set` (bytes C0
/// 0C for the label's own overrides), the property's `id` in it, and the
/// typed value.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct LabelOverrideProperty {
    pub id: u8,
    pub set: u16,
    pub value: LabelOverrideValue,
}

/// One label of the group: its keys with their values, in stored order
/// (the first key's value sits at the label's start), the key ids it
/// lists, and its overrides (one per dragged or flipped state; an empty
/// list leaves the label in place).
#[derive(Debug, Clone, PartialEq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct AlignmentGroupLabel {
    pub keys: Vec<(u32, LabelKeyValue)>,
    /// The key ids the label lists; the group's kind gives the sample
    /// order when empty.
    pub ids: Vec<u32>,
    /// The label's overrides, each a list of properties.
    #[cfg_attr(feature = "serde", serde(default))]
    pub overrides: Vec<Vec<LabelOverrideProperty>>,
}

/// An alignment label group's record, by its fields.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct AlignmentLabelGroup {
    /// Which labels the group places.
    pub kind: AlignmentLabelGroupKind,
    /// The labels, in stored order.
    pub labels: Vec<AlignmentGroupLabel>,
    /// The two words of the settings block (`69, 1` in the samples).
    pub words: (u32, u32),
    /// The five doubles of the settings block (text heights as fractions
    /// of the drawing scale in the samples).
    pub doubles: [f64; 5],
    /// The band range: flag bits, start station, end station (`7, 0, 0`
    /// — an automatic range — in the samples).
    pub range: (u32, f64, f64),
    /// The station increment (station and minor station groups only).
    pub increment: Option<f64>,
    /// The geometry point kinds the settings list (geometry point groups
    /// only). The recorded words: the corpus writes each as
    /// `0x0100 | kind` — the low byte is the kind the reader surfaces.
    /// The samples write each word as a full 32-bit long, which the
    /// writer reproduces.
    pub point_kinds: Vec<u32>,
    /// The 16 bytes the record carries after its class tag. The
    /// application does not keep them: across the corpus they are zeros,
    /// UTF-16 string fragments and heap addresses — residual bytes the
    /// reader skips. Zeros are what a new group gets; a group rebuilt
    /// from a recorded drawing carries the recorded bytes verbatim.
    #[cfg_attr(feature = "serde", serde(default))]
    pub guid: [u8; 16],
}

impl AlignmentLabelGroup {
    /// The labels with the group kind's flag and key ids applied to
    /// labels that leave the ids unset (a decoded group carries its ids
    /// on every label; a hand-built one may rely on the kind). The
    /// kind's flag and ids are read only when there are labels — the
    /// kinds with no recorded label form refuse in `label_flag`.
    fn resolved_labels(&self) -> impl Iterator<Item = (&AlignmentGroupLabel, u32, &[u32])> {
        const NO_IDS: &[u32] = &[];
        let (flag, ids): (u32, &[u32]) = if self.labels.is_empty() {
            (0, NO_IDS)
        } else {
            (self.kind.label_flag(), self.kind.label_ids())
        };
        self.labels.iter().map(move |l| (l, flag, if l.ids.is_empty() { ids } else { &l.ids }))
    }
}

/// The class header every label record opens with (the samples' bit run:
/// `BL 80, 0, 80, 80, 0, 0x10025F04`, the 6-bit class tag `0b010010`,
/// the record's 16 residual bytes, `BL 80, 80, 0x04BE0000, 0xFFFFFF`,
/// 3 bits).
fn header(w: &mut crate::io::dwg::dwg_stream_writers::merged_writer::DwgMergedWriter, guid: &[u8; 16]) {
    for v in [80u32, 0, 80, 80, 0, 0x1002_5F04] {
        w.write_bit_long(v as i32);
    }
    bits(w, "010010");
    w.write_bytes(guid);
    for v in [80u32, 80, 0x04BE_0000, 0x00FF_FFFF] {
        w.write_bit_long(v as i32);
    }
    bits(w, "010");
}

/// The graphic-image section the application's created records of these
/// kinds open with (the enabler block): B(1) + BLL + a payload the
/// envelope encoder writes from [`EntityCommon::graphic_data`], where the
/// application's own created records carry the same section (B(1) at
/// record bit 44 — bit 60 for the cant kind's 4-byte record handle — the
/// payload byte-aligned at bit 64, the rest of the common data 37 bits
/// after it). The payload: u32 size, u32 3, u32 (string-region end − 8),
/// u32 36, 12 head doubles, the label style's DB class word UTF-16LE
/// NUL-terminated and zero-padded to a 4-byte boundary, u32 132, 6, 5,
/// 15 tail doubles, u32 8, 21. The head/tail settings doubles are the
/// recorded per-kind form (they vary by kind over the recorded captures
/// and their derivation from the drawing's inputs is not mapped), written
/// as the recorded constants; the kinds the recorded creates carry no
/// block for return `None`.
fn label_group_graphic(kind: AlignmentLabelGroupKind) -> Option<Vec<u8>> {
    /// One payload: the head ints, the 12 head doubles, the DB class
    /// word, the ints 132/6/5, the 15 tail doubles and 8/21.
    fn payload(word: &str, head: &[f64; 12], tail: &[f64; 15]) -> Vec<u8> {
        let mut units: Vec<u16> = word.encode_utf16().collect();
        units.push(0);
        units.resize((units.len() * 2).div_ceil(4) * 4 / 2, 0);
        let tail_start = 112 + units.len() * 2;
        let mut v = Vec::with_capacity(tail_start + 140);
        for x in [(tail_start + 140) as u32, 3, (tail_start - 8) as u32, 36] {
            v.extend_from_slice(&x.to_le_bytes());
        }
        for d in head {
            v.extend_from_slice(&d.to_le_bytes());
        }
        for u in &units {
            v.extend_from_slice(&u.to_le_bytes());
        }
        for x in [132u32, 6, 5] {
            v.extend_from_slice(&x.to_le_bytes());
        }
        for d in tail {
            v.extend_from_slice(&d.to_le_bytes());
        }
        for x in [8u32, 21] {
            v.extend_from_slice(&x.to_le_bytes());
        }
        v
    }
    match kind {
        AlignmentLabelGroupKind::StaEqu => Some(payload(
            "AeccDbAlignmentStaEquLabeling (AeccLand130)",
            &[0.1, 0.1, 0.0, 0.0, 0.0, 1.0, 1.0, 0.0, 0.0, 0.2, 1.0, 0.0],
            &[
                0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 1.0, 0.4, 0.0, 0.0, 0.4, 0.0, 0.0, 0.0, 0.0,
            ],
        )),
        AlignmentLabelGroupKind::DesignSpeed => Some(payload(
            "AeccDbAlignmentDesignSpeedLabeling (AeccLand130)",
            &[0.1, 0.1, 0.0, 0.0, 0.0, 1.0, 1.0, 0.0, 0.0, 0.2, 1.0, 0.0],
            &[
                0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 1.0, 0.4, 0.0, 0.0, 0.4, 0.0, 0.0, 0.0, 0.0,
            ],
        )),
        AlignmentLabelGroupKind::SuperElevation => Some(payload(
            "AeccDbAlignmentSuperelevationLabeling (AeccLand130)",
            &[0.1, 0.1, 0.0, 0.0, 0.0, 1.0, 1.0, 0.0, 0.0, 0.2, 1.0, 0.0],
            &[
                0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 1.0, 0.4, 0.0, 0.0, 0.4, 0.0, 0.0, 0.0, 0.0,
            ],
        )),
        AlignmentLabelGroupKind::Cant => Some(payload(
            "AeccDbAlignmentCantLabeling (AeccLand130)",
            &[1.25, 1.25, 0.0, 0.0, 0.0, 1.0, 1.0, 0.0, 0.0, 2.5, 1.0, 0.0],
            &[
                0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 1.0, 5.0, 0.0, 0.0, 5.0, 0.0, 0.0, 0.0, 0.0,
            ],
        )),
        _ => None,
    }
}

fn key_value(w: &mut crate::io::dwg::dwg_stream_writers::merged_writer::DwgMergedWriter, value: &LabelKeyValue) {
    match value {
        LabelKeyValue::Double(v) => w.write_bit_double(*v),
        LabelKeyValue::Long(v) => w.write_bit_long(*v as i32),
        LabelKeyValue::Byte(v) => bits(w, &format!("{v:08b}")),
    }
}

fn override_property(w: &mut crate::io::dwg::dwg_stream_writers::merged_writer::DwgMergedWriter, p: &LabelOverrideProperty, last: bool) {
    w.write_byte(p.id);
    let set = p.set.to_le_bytes();
    w.write_byte(set[0]);
    w.write_byte(set[1]);
    bits(w, &format!("{:07b}", (&p.value).type_bits()));
    match &p.value {
        LabelOverrideValue::Byte(v) => w.write_byte(*v),
        LabelOverrideValue::Double(v) => w.write_bit_double(*v),
        LabelOverrideValue::Point(v) => {
            for c in v {
                w.write_bit_double(*c);
            }
        }
        LabelOverrideValue::Long(v) => w.write_bit_long(*v as i32),
        LabelOverrideValue::Text(text) => {
            let units: Vec<u16> = text.encode_utf16().collect();
            w.write_bit_long((units.len() * 2) as i32);
            for u in units {
                w.write_byte(u as u8);
                w.write_byte((u >> 8) as u8);
            }
        }
        LabelOverrideValue::None => {}
    }
    bits(w, if last { "010" } else { "000" });
}

/// Writes an alignment label group of `alignment` labeled with `style`
/// (the group's label style), on `layer` (the drawing's default when
/// `None`). The record is [`AlignmentLabelGroup`]; the references are
/// the samples': soft 0, soft 0, the alignment (soft), the style (hard),
/// then one alignment soft pointer per label.
///
/// Refuses an unknown layer, an alignment that is not an `AECC_ALIGNMENT`
/// and a range or increment outside the form. The empty label list is
/// accepted for the minor-station kind alone (the application's recorded
/// zero-label minor-station form); every other kind refuses it.
pub fn add_alignment_label_group(
    doc: &mut CadDocument,
    alignment: Handle,
    style: Handle,
    layer: Option<&str>,
    group: &AlignmentLabelGroup,
) -> Result<Handle, DxfError> {
    if matches!(
        group.kind,
        AlignmentLabelGroupKind::StaEqu | AlignmentLabelGroupKind::DesignSpeed | AlignmentLabelGroupKind::SuperElevation
            | AlignmentLabelGroupKind::Cant
    ) {
        return Err(invalid(
            "this label group kind's class run is not mapped — give the class run raw (add_alignment_label_group_with_raw_run)",
        ));
    }
    if group.kind == AlignmentLabelGroupKind::VerticalGeomPoint {
        return Err(invalid(
            "the vertical-geometry-point label group's labels and class run are not mapped — give the record verbatim (add_alignment_label_group_with_record)",
        ));
    }
    add_label_group(doc, alignment, style, layer, group, None)
}

/// [`add_alignment_label_group`] for the kinds whose created class run
/// the crate does not map: `run`/`run_bits` are the class run's raw
/// bits, given verbatim by the caller and written verbatim after the
/// settings — the struct's `range`, `increment` and `point_kinds` are
/// NOT written by this form. The recorded forms it serves: the created
/// EMPTY groups whose run is the 7 bits `0xF4` (the station-equation
/// and design-speed oracles' 493- and 515-byte records — no range the
/// reader maps), and the created groups with unmapped tails (the
/// superelevation critical-point table, the cant table, the
/// vertical-geometry-point's range-and-tail), labels included.
pub fn add_alignment_label_group_with_raw_run(
    doc: &mut CadDocument,
    alignment: Handle,
    style: Handle,
    layer: Option<&str>,
    group: &AlignmentLabelGroup,
    run: &[u8],
    run_bits: usize,
) -> Result<Handle, DxfError> {
    if run_bits > run.len() * 8 {
        return Err(invalid("the raw class run's bit count exceeds its bytes"));
    }
    add_label_group(doc, alignment, style, layer, group, Some((run, run_bits)))
}

/// Creates an alignment label group from the application's own record,
/// verbatim — the form for the kinds whose labels and class run the
/// create's label grammar does not serve ([`AlignmentLabelGroupKind::
/// VerticalGeomPoint`]): the vertical-geometry-point group's created
/// record carries 139 labels, each with its own per-label head and a
/// two-reference pair of its own (profile, alignment), and a class run
/// the crate does not map. The record, the references and the class
/// texts are given exactly as the application's own record holds them
/// (the decoded [`crate::classes::aec::civil::LabelGroupRecord`], its
/// reference list as `(handle, kind)` pairs — 4 soft pointer, 5 hard
/// pointer — and the class text strings), and the crate writes them
/// verbatim through the reader's own lossless record writer.
///
/// The record is qualified before anything is created: it must name the
/// kind's label set (the one bare settings key), the references must be
/// a label group's (at least the header four, the third the alignment,
/// the fourth the style, every kind a recorded pointer), the alignment
/// must be an `AECC_ALIGNMENT` and the layer must exist.
///
/// Refused, by name: an `alignment` that is not an `AECC_ALIGNMENT`; a
/// `layer` that does not exist; a record whose settings do not name the
/// kind's label set; a reference list that is not a label group's.
#[expect(clippy::too_many_arguments, reason = "public API: grouping the arguments into a struct would break callers")]
pub fn add_alignment_label_group_with_record(
    doc: &mut CadDocument,
    alignment: Handle,
    style: Handle,
    layer: Option<&str>,
    kind: AlignmentLabelGroupKind,
    record: &crate::classes::aec::civil::LabelGroupRecord,
    refs: &[(u64, u8)],
    strings: Vec<String>,
) -> Result<Handle, DxfError> {
    let is_alignment = aec_of(doc, alignment).is_some_and(|name| crate::classes::aec::civil::kind_of(&name) == Some(crate::classes::aec::civil::CivilKind::Alignment));
    if !is_alignment {
        return Err(invalid("the label group's alignment is not an AECC_ALIGNMENT"));
    }
    let layer = layer.unwrap_or("0");
    let layer_handle = doc.layers.get(layer).map(|l| l.handle).ok_or_else(|| invalid("layer does not exist"))?;
    if record.settings.keys.len() != 1 || record.settings.keys[0] != (kind.set_key(), super::super::alignment::KeyValue::None) {
        return Err(invalid("the record's settings do not name the kind's label set"));
    }
    if refs.len() < 4 || refs[2].0 != alignment.value() || refs[3].0 != style.value() {
        return Err(invalid("the record's reference list is not a label group's (the third the alignment, the fourth the style)"));
    }
    let mut body_refs = refs
        .iter()
        .map(|&(v, c)| typed_pointer(v, c))
        .collect::<Result<Vec<_>, _>>()?;
    body_refs[3] = hard_pointer(style.value());
    let owner = doc.header.model_space_block_handle;
    let handle = doc.allocate_handle();
    let common = EntityCommon {
        handle,
        owner_handle: owner,
        layer: layer.into(),
        layer_handle: Some(layer_handle),
        ..EntityCommon::default()
    };
    put_entity(
        doc,
        kind.dxf(),
        common,
        |w| super::super::labels::write_record(w, record),
        Body { refs: body_refs, strings },
    )?;
    Ok(handle)
}

/// The create's one body: the qualification, the references, the record.
/// `run` is the raw class run for the unmapped-tail forms ([Self::
/// add_alignment_label_group_with_raw_run]); `None` writes the mapped
/// run from the struct's own fields.
fn add_label_group(
    doc: &mut CadDocument,
    alignment: Handle,
    style: Handle,
    layer: Option<&str>,
    group: &AlignmentLabelGroup,
    run: Option<(&[u8], usize)>,
) -> Result<Handle, DxfError> {
    let is_alignment = aec_of(doc, alignment).is_some_and(|name| crate::classes::aec::civil::kind_of(&name) == Some(crate::classes::aec::civil::CivilKind::Alignment));
    if !is_alignment {
        return Err(invalid("the label group's alignment is not an AECC_ALIGNMENT"));
    }
    let layer = layer.unwrap_or("0");
    let layer_handle = doc.layers.get(layer).map(|l| l.handle).ok_or_else(|| invalid("layer does not exist"))?;
    match run {
        None => {
            let (range_bits, _, _) = group.range;
            // The empty list is the minor-station kind's own recorded form: the
            // application's almingeo capture (Civil 3D 2027) holds a zero-label
            // minor-station group at `5E57` — reference list [soft 0, soft 0,
            // the alignment, the style, the sibling], body header + BL(0) + the
            // class run, range (0, 0) and its own increment. Every other kind
            // refuses (a label group of no labels is otherwise out of the
            // recorded form).
            if range_bits > 7 || (group.labels.is_empty() && group.kind != AlignmentLabelGroupKind::MinorStation) {
                return Err(invalid("alignment label group out of the recorded form"));
            }
            let tailed = match group.kind {
                AlignmentLabelGroupKind::GeomPoint => group.increment.is_none(),
                _ => group.increment.is_some() && group.point_kinds.is_empty(),
            };
            if !tailed {
                // A geometry point group lists kinds; a station group has an
                // increment and no kinds. Exactly one of the two.
                return Err(invalid("the label group's kind does not match its tail"));
            }
        }
        // The raw-run form: the tail is the caller's bits, so the range
        // and tail guards do not apply. The recorded forms (the ln3–ln8
        // oracles) carry their labels through the mapped label grammar
        // and their class run raw; the station-equation and design-speed
        // kinds have no recorded label form and refuse labels by name.
        Some(_) if !group.labels.is_empty()
            && matches!(
                group.kind,
                AlignmentLabelGroupKind::StaEqu | AlignmentLabelGroupKind::DesignSpeed | AlignmentLabelGroupKind::SuperElevation
                    | AlignmentLabelGroupKind::Cant
            ) =>
        {
            return Err(invalid("this label group kind has no recorded label form"));
        }
        // The vertical-geometry-point kind's labels and class run are
        // both unmapped: the kind is the verbatim-record create's.
        Some(_) if group.kind == AlignmentLabelGroupKind::VerticalGeomPoint => {
            return Err(invalid(
                "the vertical-geometry-point label group's labels and class run are not mapped — give the record verbatim (add_alignment_label_group_with_record)",
            ));
        }
        Some(_) => {}
    }
    let owner = doc.header.model_space_block_handle;
    let handle = doc.allocate_handle();
    let common = EntityCommon {
        handle,
        owner_handle: owner,
        layer: layer.into(),
        layer_handle: Some(layer_handle),
        graphic_data: label_group_graphic(group.kind),
        ..EntityCommon::default()
    };
    let mut refs = vec![soft_pointer(0), soft_pointer(0), soft_pointer(alignment.value()), hard_pointer(style.value())];
    for _ in &group.labels {
        refs.push(hard_pointer(alignment.value()));
    }
    // A minor-station group ends its reference list with a hard pointer to
    // its sibling station group — the station group of the same alignment,
    // when the drawing carries one (the oracles' every minor-station group:
    // Profile-4A/4B's ends 66820/5, the station group of 66819; Align-2's
    // 8107/5; Align-6C's 24637/5; Assembly-1a's). Station and geometry-point
    // groups carry no such tail. The reference section is what the
    // application walks per label (the C-2 lesson: the class stream can be
    // bit-identical while a reference-list desync has the record erased).
    let sibling = if group.kind == AlignmentLabelGroupKind::MinorStation {
        doc.entities().find_map(|e| {
            let crate::entities::EntityType::Extended(x) = e else { return None };
            let crate::entities::ExtendedEntityData::Civil(a) = &x.data else { return None };
            if a.dxf_name != AlignmentLabelGroupKind::Station.dxf() {
                return None;
            }
            a.typed_handles().get(2).filter(|r| r.0 == alignment.value()).map(|_| x.common.handle)
        })
    } else {
        None
    };
    if let Some(sibling) = sibling {
        refs.push(hard_pointer(sibling.value()));
    }
    let strings = vec![group.kind.class_text().to_string(), String::new(), String::new(), String::new()];
    put_entity(
        doc,
        group.kind.dxf(),
        common,
        |w| {
            header(w, &group.guid);
            w.write_bit_long(group.labels.len() as i32);
            for (label, flag, ids) in group.resolved_labels() {
                w.write_bit_long(label.keys.len() as i32);
                for (k, v) in &label.keys {
                    w.write_bit_long(*k as i32);
                    key_value(w, v);
                }
                bits(w, "00");
                w.write_byte(1);
                w.write_bit_long(flag as i32);
                w.write_bit_long(ids.len() as i32);
                for id in ids {
                    w.write_bit_long(*id as i32);
                }
                w.write_bit_long(0);
                w.write_bit_long(label.overrides.len() as i32);
                for override_props in &label.overrides {
                    w.write_bit_long(1);
                    w.write_bit_long(0);
                    w.write_bit_long(0);
                    bits(w, "00");
                    w.write_byte((override_props.len() * 8) as u8);
                    for (i, p) in override_props.iter().enumerate() {
                        override_property(w, p, i + 1 == override_props.len());
                    }
                }
            }
            // The settings: one bare key (the label set), two words, five
            // doubles.
            w.write_bit_long(1);
            w.write_bit_long(group.kind.set_key() as i32);
            w.write_bit_long(group.words.0 as i32);
            w.write_bit_long(group.words.1 as i32);
            for d in &group.doubles {
                w.write_bit_double(*d);
            }
            // The class run: the mapped run from the struct's fields, or
            // the caller's raw bits verbatim (the unmapped-tail forms).
            match run {
                Some((bytes, bits)) => {
                    for i in 0..bits {
                        w.write_bit((bytes[i / 8] >> (7 - i % 8)) & 1 != 0);
                    }
                }
                None => write_class_run(w, group.range, group.increment, &group.point_kinds),
            }
            // Close: B, BS 0x04BE.
            w.write_bit(false);
            w.write_bit_short(0x04BE);
        },
        Body { refs, strings },
    )?;
    Ok(handle)
}

/// The class run after the shared settings: the band range (3 flag bits,
/// start, end) and the kind's tail — a station increment, or the kinds
/// (each a full 32-bit long, as the samples write them). Shared by the
/// create writer and the update writer's residual builder.
fn write_class_run(w: &mut crate::io::dwg::dwg_stream_writers::merged_writer::DwgMergedWriter, range: (u32, f64, f64), increment: Option<f64>, point_kinds: &[u32]) {
    let (range_bits, range_start, range_end) = range;
    bits(w, &format!("{range_bits:03b}"));
    w.write_bit_double(range_start);
    w.write_bit_double(range_end);
    if let Some(inc) = increment {
        w.write_bit_double(inc);
    } else {
        w.write_bit_long(point_kinds.len() as i32);
        for k in point_kinds {
            // The samples write each kind as a full BL (mode 00,
            // 32 raw bits) even for one-digit kinds.
            w.write_2bits(0);
            w.write_raw_long(*k as i32);
        }
    }
}

/// The class run (see [`write_class_run`]) as a residual bit run: the
/// bytes and the exact bit count.
fn run_bits(range: (u32, f64, f64), increment: Option<f64>, point_kinds: &[u32]) -> (Vec<u8>, usize) {
    let mut w = crate::io::dwg::dwg_stream_writers::merged_writer::DwgMergedWriter::new(
        crate::io::dwg::DwgVersion::AC24,
        crate::types::DxfVersion::AC1032,
    );
    write_class_run(&mut w, range, increment, point_kinds);
    let nbits = w.main().position_in_bits() as usize;
    (w.main().to_bytes_snapshot(), nbits)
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

// ---- The alignment element labels ----
//
// A tangent or curve label (`AECC_ALIGNMENT_TANGENT_LABEL`,
// `AECC_ALIGNMENT_CURVE_LABEL`) is one label on one alignment element,
// the keyed-label-grammar record `labels.rs` reads with a single
// keyed label (the corpus's 103 records, all of one form):
//
// ```text
// header (the shared class header: 80, 0, 80, 80, 0, 0x10025F04, tag
//         0b010010, 16 bytes, 80, 80, 0x04BE0000, 0x00FFFFFF, 010)
// BL 1, the label:
//   keys  BL 3, BD ratio (0x0200D61D), BL -1 (0x0100D621),
//         BL element id (0x0100D61E)
//   head  2 bits 00, RC 1, BL 0x1001
//   ids   BL 3, BL 0x0100D61E, BL 0x0100D621, BL 0x0200D61D
//   no nested labels, no overrides
// settings (two bare label-set keys, words 71, 1, the doubles
//           0.0, 0.0, 0.025, 0.05, no stagger)
// class run    (the recorded form's 135-bit run, verbatim)
// B, BS 0x04BE (close)
// references: soft 0, soft 0, the alignment (soft), the label style
//   (hard), the alignment (hard)
// texts: the class's `AeccImp*` name, three empty texts
// ```
//
// The 16 header bytes and the class run are the record's carried parts:
// the application's saved records hold heap residue there (path
// fragments, addresses) and per-label cached data it re-lays on edit
// (the #724 class-run rule). 28 of the corpus's 103 records are the
// dragged form: their label carries the drag override block and their
// reference list two records more; the create form writes the 75
// undragged records' five-reference form and carries the overrides
// (`AlignmentElementLabelGroup::overrides`) as the record keeps them.

/// Which element kind an alignment element label labels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum AlignmentElementLabelKind {
    /// A label on a line element: `AECC_ALIGNMENT_TANGENT_LABEL`.
    Tangent,
    /// A label on an arc element: `AECC_ALIGNMENT_CURVE_LABEL`.
    Curve,
}

impl AlignmentElementLabelKind {
    /// The record's dxf name.
    pub fn dxf(self) -> &'static str {
        match self {
            Self::Tangent => "AECC_ALIGNMENT_TANGENT_LABEL",
            Self::Curve => "AECC_ALIGNMENT_CURVE_LABEL",
        }
    }

    /// The implementation class name the record's first text carries (the
    /// object enabler resolves it at load; the #713 lesson).
    fn class_text(self) -> &'static str {
        match self {
            Self::Tangent => "AeccImpAlignmentTangentLabel",
            Self::Curve => "AeccImpAlignmentCurveLabel",
        }
    }

    /// The two bare label-set keys the settings name, in stored order
    /// (the corpus's records, both classes).
    fn set_keys(self) -> [u32; 2] {
        match self {
            Self::Tangent => [0x0F00_B408, 0x0F00_B437],
            Self::Curve => [0x0F00_B40A, 0x0F00_B438],
        }
    }

    /// The class run a created label gets: the class's most common
    /// recorded run (Labels-2b, the D013 corpus; the application re-lays
    /// the run's cached values on edit — the #724 rule).
    fn default_run(self) -> ClassRun {
        match self {
            Self::Tangent => ClassRun {
                bytes: vec![0x12, 0x0B, 0x1E, 0xAA, 0xAC, 0x4D, 0xC4, 0x90, 0x47, 0xD6, 0x82, 0xD7, 0x66, 0x39, 0xCE, 0xA4, 0x0A],
                bits: 135,
            },
            Self::Curve => ClassRun {
                bytes: vec![0x17, 0x53, 0xAE, 0xC9, 0x71, 0x0D, 0x44, 0x90, 0x41, 0x18, 0x4D, 0x78, 0xE9, 0xFA, 0x7E, 0xA4, 0x0A],
                bits: 135,
            },
        }
    }
}

/// The parts of an element label's record that are carried, not derived:
/// the 16 header bytes (heap residue in the application's records) and
/// the class's own run.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct AlignmentElementLabelCarried {
    /// The 16 bytes the header carries after its class tag. A created
    /// label gets 16 zero bytes ([`Self::created`]); the application's
    /// saved records hold heap bytes there, which it re-lays on its save.
    pub bytes: [u8; 16],
    /// The class's own run (see [`AlignmentElementLabelKind::default_run`]);
    /// a label rebuilt from a recorded drawing carries the drawing's run.
    pub run: ClassRun,
}

impl AlignmentElementLabelCarried {
    /// A created label's carried parts: 16 zero bytes and the kind's
    /// recorded default run.
    pub fn created(kind: AlignmentElementLabelKind) -> Self {
        Self { bytes: [0; 16], run: kind.default_run() }
    }
}

/// An element label by its fields: which element kind it labels, the
/// element's id, the anchor ratio, and the label's overrides.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct AlignmentElementLabelGroup {
    /// Which element kind the label labels.
    pub kind: AlignmentElementLabelKind,
    /// The id of the parent alignment's element the label is on.
    pub index: i32,
    /// The label's anchor position as a fraction of the element's length
    /// (0.0 the begin, 1.0 the end; the corpus keeps 0.5, the middle).
    pub ratio: f64,
    /// The label's overrides. The recorded form is the dragged state:
    /// one block of words (0, 0) and 2 bits 00 carrying the dragged
    /// offset (property `0x02` in set `C0 0C`, a type 9 value — the
    /// offset from the labelled point to the dragged label); a dragged
    /// tangent label carries the flip (`0x5A` long 25, `0x58` offset)
    /// before the drag. Carried as the record keeps it; a created label
    /// carries none.
    pub overrides: Vec<crate::classes::aec::civil::LabelOverride>,
    /// The record's carried parts (see [`AlignmentElementLabelCarried`]).
    pub carried: AlignmentElementLabelCarried,
}

impl AlignmentElementLabelGroup {
    /// A created label: no overrides, the carried parts of
    /// [`AlignmentElementLabelCarried::created`].
    pub fn new(kind: AlignmentElementLabelKind, index: i32, ratio: f64) -> Self {
        Self { kind, index, ratio, overrides: Vec::new(), carried: AlignmentElementLabelCarried::created(kind) }
    }
}

/// Writes an element label of `group` — the element `group.index` of
/// `alignment`, anchored at `group.ratio` of the element's length,
/// `group.overrides` carried — labeled with `style`, on `layer` (the
/// drawing's default when `None`). The record is the corpus's create
/// form (see the [module](self) notes); the references are the
/// five-reference form's (a dragged label's own two trailing references
/// are the application's save form, not a created record's).
///
/// Refuses a non-finite or out-of-[0, 1] ratio, an unknown layer, an
/// alignment that is not an `AECC_ALIGNMENT`, a style that is no civil
/// record, an `index` the alignment's elements do not hold, an element
/// whose kind is neither a line nor an arc (a tangent label labels a
/// line element, a curve label an arc element), and a class run wider
/// than its bytes.
pub fn add_alignment_element_label(
    doc: &mut CadDocument,
    alignment: Handle,
    style: Handle,
    layer: Option<&str>,
    group: &AlignmentElementLabelGroup,
) -> Result<Handle, DxfError> {
    let kind = group.kind;
    if !group.ratio.is_finite() || !(0.0..=1.0).contains(&group.ratio) {
        return Err(invalid("the element label's anchor ratio is not a fraction of the element in [0, 1]"));
    }
    if group.carried.run.bits > group.carried.run.bytes.len() * 8 {
        return Err(invalid("the class run's bit count exceeds its bytes"));
    }
    let is_alignment = aec_of(doc, alignment).is_some_and(|name| crate::classes::aec::civil::kind_of(&name) == Some(crate::classes::aec::civil::CivilKind::Alignment));
    if !is_alignment {
        return Err(invalid("the element label's alignment is not an AECC_ALIGNMENT"));
    }
    if !(aec_of(doc, style).is_some() || object(doc, style).is_some()) {
        return Err(invalid("the element label's style must be a civil record"));
    }
    // The label names an element of the alignment's own design, of the
    // kind its class labels.
    let element = doc
        .get_entity(alignment)
        .and_then(|e| match e {
            crate::entities::EntityType::Extended(x) => match &x.data {
                crate::entities::ExtendedEntityData::Civil(a) => a.alignment_elements(),
                _ => None,
            },
            _ => None,
        })
        .ok_or_else(|| invalid("the element label's alignment does not read"))?
        .into_iter()
        .find(|e| i32::from(e.id) == group.index)
        .ok_or_else(|| invalid("the element label names an element the alignment does not hold"))?;
    let right_kind = match kind {
        AlignmentElementLabelKind::Tangent => element.kind.is_line(),
        AlignmentElementLabelKind::Curve => element.kind.is_arc(),
    };
    if !right_kind {
        return Err(invalid("the element label's kind does not match the element's (a tangent label labels a line element, a curve label an arc element)"));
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
    let refs = vec![
        soft_pointer(0),
        soft_pointer(0),
        soft_pointer(alignment.value()),
        hard_pointer(style.value()),
        hard_pointer(alignment.value()),
    ];
    let strings = vec![kind.class_text().to_string(), String::new(), String::new(), String::new()];
    // The one keyed label: ratio, the -1 key, the element id (the
    // corpus's key order and head; the ids list the keys), the
    // overrides carried.
    let record = crate::classes::aec::civil::LabelGroupRecord {
        tag: 0b01_0010,
        tag_bits: None,
        guid: group.carried.bytes,
        word: 0x00FF_FFFF,
        bits: 0b010,
        form_byte: None,
        class_word: 0x1002_5F04,
        labels: vec![crate::classes::aec::civil::LabelGroupLabel {
            node: crate::classes::aec::civil::LabelNode {
                keys: vec![
                    (0x0200_D61D, crate::classes::aec::civil::KeyValue::Double(group.ratio)),
                    (0x0100_D621, crate::classes::aec::civil::KeyValue::Long(-1)),
                    (0x0100_D61E, crate::classes::aec::civil::KeyValue::Long(group.index)),
                ],
                head: (0, 1, 0x1001),
                ids: vec![0x0100_D61E, 0x0100_D621, 0x0200_D61D],
                nested: Vec::new(),
            },
            overrides: group.overrides.clone(),
        }],
        settings: crate::classes::aec::civil::labels::LabelGroupSettings {
            keys: kind.set_keys().map(|k| (k, crate::classes::aec::civil::KeyValue::None)).to_vec(),
            words: (71, 1),
            doubles: [0.0, 0.0, 0.025, 0.05],
            stagger: 0,
        },
        residual: group.carried.run.bytes.clone(),
        residual_bits: group.carried.run.bits,
        close: false,
    };
    put_entity(
        doc,
        kind.dxf(),
        common,
        |w| crate::classes::aec::civil::labels::write_record(w, &record),
        Body { refs, strings },
    )?;
    Ok(handle)
}

// ---- The update writer ----
//
// An existing group's labels are edited in place (the application's label
// toggles, text overrides, drags, increment and range): the record is read
// losslessly, qualified by a bit-for-bit re-encode, and rewritten with the
// typed labels — the record's own header words, settings keys, stagger and
// texts carried, the references rebuilt per label from the record's own
// alignment and style pointers. The 2026-12-07 Civil 3D 2027 captures
// (the staged-edit ladder under C:\Temp\labeltext) show the application's
// edited form of these records is exactly the form this file writes: a
// label's edits are override blocks in the label's own property set (C0
// 0C) — a visibility toggle property (id 0x0C, a byte), a text override
// (id 0x2C, type 24, the text with numeric property ids and its trailing
// zero) beside an id 0x2A byte, a drag (id 0x02, a type 9 offset) — each
// block `words (0, 0), 2 bits 00, RC 8 x property count`; an increment or
// range change re-lays the rows (the marks kept at the range's own ends)
// and writes the residual's range words and increment.

/// One label of an update: its keys with their values, in stored order,
/// the key ids it lists, and its overrides — each override's blocks, each
/// block's properties (the application records one override per edited
/// label, whose blocks are its edited states).
#[derive(Debug, Clone, PartialEq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct AlignmentUpdateLabel {
    pub keys: Vec<(u32, LabelKeyValue)>,
    /// The key ids the label lists; the group's kind gives the sample
    /// order when empty.
    pub ids: Vec<u32>,
    /// The label's overrides: override → blocks → properties.
    #[cfg_attr(feature = "serde", serde(default))]
    pub overrides: Vec<Vec<Vec<LabelOverrideProperty>>>,
}

/// An alignment label group's update, by its fields (the same fields as
/// [`AlignmentLabelGroup`], with the labels' overrides in the record's
/// own override → blocks → properties shape).
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct AlignmentLabelGroupUpdate {
    /// Which labels the group places — the record's own kind must match.
    pub kind: AlignmentLabelGroupKind,
    /// The labels, in stored order.
    pub labels: Vec<AlignmentUpdateLabel>,
    /// The two words of the settings block (`69, 1` in the samples).
    pub words: (u32, u32),
    /// The five doubles of the settings block (text heights as fractions
    /// of the drawing scale in the samples). The third sits where the
    /// recorded settings' stagger reads and must be 0.0 (the recorded
    /// stagger is 0); the record's own stagger is carried.
    pub doubles: [f64; 5],
    /// The band range: flag bits, start station, end station (`7, 0, 0`
    /// — an automatic range — in the samples; a fixed range is the
    /// application's `SetRange` edit).
    pub range: (u32, f64, f64),
    /// The station increment (station and minor station groups only).
    pub increment: Option<f64>,
    /// The geometry point kinds (geometry point groups only), each a full
    /// word as the samples write them (`0x0100 | kind`).
    pub point_kinds: Vec<u32>,
    /// The label style to restyle the group to (`None` keeps the
    /// record's own): written into the record's style slot — reference
    /// 3, a hard pointer — exactly as the application's restyle writes
    /// it; nothing else of the record changes. The handle must name an
    /// existing style object.
    pub style: Option<Handle>,
    /// The class run's raw bits, given verbatim by the caller and
    /// written verbatim as the record's residual (the unmapped-tail
    /// forms — the superelevation critical-point table and its like):
    /// `None` writes the mapped run from `range`, `increment` and
    /// `point_kinds`. With the raw run the update serves the kinds
    /// whose created form holds no labels (the labels stay the
    /// record's own, empty) and the settings are carried verbatim.
    pub raw_run: Option<(Vec<u8>, usize)>,
}

/// The record's own reference, verbatim: the kind the reader gives
/// (4 soft pointer, 5 hard pointer — the label groups' recorded kinds).
fn typed_pointer(value: u64, code: u8) -> Result<Ref, DxfError> {
    let kind = match code {
        4 => crate::io::dwg::dwg_reference_type::DwgReferenceType::SoftPointer,
        5 => crate::io::dwg::dwg_reference_type::DwgReferenceType::HardPointer,
        _ => return Err(invalid("the record's reference kind is not a recorded pointer")),
    };
    Ok(Ref(kind, value))
}

/// The application's saved bag order — the record's own form on every
/// restyle save the capture holds, verified bag by bag on the 34 bags of
/// the `almingeo` stage pair (`UPDATE_ALGUPD14.md`): from the first
/// double key on, the double keys lead in read order and the remaining
/// keys follow reversed; keys BEFORE the first double stay in place —
/// the station groups' begin/end marks (`0x0300D622/23`, byte 1) sit
/// before the label's station double in the application's own records
/// (the ln3 series' station group `4B9D`, 42 labels, byte-identical
/// across the `_0`→`_3` saves; the tutorial records the create writer
/// rebuilds bit for bit) and an all-double bag is unchanged.
fn application_bag_order(keys: &mut [(u32, super::super::alignment::KeyValue)]) {
    let Some(lead) = keys
        .iter()
        .position(|(_, v)| matches!(v, super::super::alignment::KeyValue::Double(_)))
    else {
        return; // no double key: no recorded rewrite form — the keys stay.
    };
    let rest = &mut keys[lead..];
    rest.sort_by_key(|(_, v)| !matches!(v, super::super::alignment::KeyValue::Double(_)));
    let split =
        rest.partition_point(|(_, v)| matches!(v, super::super::alignment::KeyValue::Double(_)));
    rest[split..].reverse();
}

/// The update's label set as the record's own lossless labels (the
/// create form's constant node head; one block per input block, in the
/// create form's constant block shape `words (0, 0), 2 bits 00,
/// RC 8 x property count` — the shape the application records). Each
/// bag's keys are written in the application's saved order
/// ([`application_bag_order`]): on a restyle save the application
/// rewrites the bag from its first double key on (the double keys lead
/// in read order, the remaining keys follow reversed; keys before the
/// first double — the station groups' begin/end marks — stay), and the crate's restyled records
/// reproduce it — the geometry-point records come out byte for byte the
/// application's P2 records' (the lane's proof test).
fn labels_in(
    kind: AlignmentLabelGroupKind,
    labels: &[AlignmentUpdateLabel],
) -> Vec<crate::classes::aec::civil::LabelGroupLabel> {
    const NO_IDS: &[u32] = &[];
    let (flag, default_ids): (u32, &[u32]) = if labels.is_empty() {
        (0, NO_IDS)
    } else {
        (kind.label_flag(), kind.label_ids())
    };
    labels
        .iter()
        .map(|label| crate::classes::aec::civil::LabelGroupLabel {
            node: crate::classes::aec::civil::LabelNode {
                keys: {
                    let mut keys: Vec<(u32, super::super::alignment::KeyValue)> = label
                        .keys
                        .iter()
                        .map(|(k, v)| {
                            (
                                *k,
                                match v {
                                    LabelKeyValue::Double(v) => {
                                        super::super::alignment::KeyValue::Double(*v)
                                    }
                                    LabelKeyValue::Long(v) => {
                                        super::super::alignment::KeyValue::Long(*v as i32)
                                    }
                                    LabelKeyValue::Byte(v) => {
                                        super::super::alignment::KeyValue::Byte(*v)
                                    }
                                },
                            )
                        })
                        .collect();
                    application_bag_order(&mut keys);
                    keys
                },
                head: (0b00, 1, flag),
                ids: if label.ids.is_empty() {
                    default_ids.to_vec()
                } else {
                    label.ids.clone()
                },
                nested: Vec::new(),
            },
            overrides: label
                .overrides
                .iter()
                .map(|blocks| crate::classes::aec::civil::LabelOverride {
                    blocks: blocks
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
                        .collect(),
                })
                .collect(),
        })
        .collect()
}

/// Whether the record's bits re-encode from `record` exactly (the update
/// writer's qualification: an edited record is written only over a record
/// this crate reproduces bit for bit).
fn reencodes(data: &[u8], record: &crate::classes::aec::civil::LabelGroupRecord, start: usize, end: usize) -> bool {
    let out = record.encoded();
    let nbits = end - start;
    out.len() * 8 >= nbits
        && (0..nbits).all(|i| (out[i / 8] >> (7 - i % 8)) & 1 == (data[(start + i) / 8] >> (7 - (start + i) % 8)) & 1)
}

/// Rewrites the labels of an existing alignment label group (`group`, a
/// station, minor station, geometry point, station equation or design
/// speed group) with `update` — the application's edits of such a group:
/// which labels the group places (the rows), each label's overrides (a
/// visibility toggle, a text override, a drag — the properties the
/// 2026-12-07 captures record), the settings' words and doubles, the
/// band range and the kind's tail (the increment, or the geometry point
/// kinds).
///
/// The station equation and design speed groups' recorded form is an
/// EMPTY group — the mapped path does not apply, and their updates are
/// served through the raw-run form: the labels stay the record's own
/// (empty) and the class run's bits are carried verbatim, the style slot
/// alone changes (the lane's inverse-restyle oracle: the application's
/// own `_2` → `_1` restyles of the `LN_ln3`/`LN_ln4` stage pairs, proven
/// byte for byte).
///
/// The record is qualified first: it must decode losslessly and re-encode
/// bit for bit, its class run must be the kind's own (a station group's
/// range and increment, a geometry point group's kinds), its settings
/// must name the kind's label set, and its reference list must be a label
/// group's. The rewrite keeps the record's own header words, residual tag
/// bytes, settings keys, stagger and class texts, and its handle, owner,
/// layer, graphic data — the alignment and label style the record already
/// names (the references rebuilt one per label from them, a minor station
/// group's sibling tail carried when the record holds one). Only the
/// labels, the mapped settings and the kind's tail are written from
/// `update`.
///
/// Refused, by name: a `group` that is not an alignment label group; an
/// update whose [`AlignmentLabelGroupKind`] does not match the record's;
/// a record that is not one this crate reads or does not re-encode bit
/// for bit; a class run that is not the kind's form; settings that do not
/// name the kind's label set; a reference list that is not a label
/// group's; and every out-of-form input of the create writer (an empty
/// label list, a range wider than 3 bits, a tail that does not match the
/// kind, and a third settings double other than 0.0 — it sits where the
/// recorded settings' stagger reads, and the recorded form's stagger is
/// 0).
pub fn set_alignment_label_group(doc: &mut CadDocument, group: Handle, update: &AlignmentLabelGroupUpdate) -> Result<(), DxfError> {
    // The typed input's form (the create writer's checks, plus the one
    // field the shared settings grammar carries where the create form
    // writes a double). The raw-run form serves the kinds whose class
    // run the crate does not map: the labels stay the record's own
    // (empty) and the settings are carried verbatim, so the labels and
    // tail guards do not apply.
    match &update.raw_run {
        Some((bytes, bits)) => {
            if *bits > bytes.len() * 8 {
                return Err(invalid("the raw class run's bit count exceeds its bytes"));
            }
            if !update.labels.is_empty() {
                return Err(invalid("this label group kind has no recorded label form — the raw-run update keeps the record's own labels"));
            }
        }
        None => {
            if update.labels.is_empty() {
                return Err(invalid("the update carries no labels"));
            }
            if update.range.0 > 7 {
                return Err(invalid("alignment label group out of the recorded form"));
            }
            let tailed = match update.kind {
                AlignmentLabelGroupKind::GeomPoint => update.increment.is_none(),
                _ => update.increment.is_some() && update.point_kinds.is_empty(),
            };
            if !tailed {
                return Err(invalid("the label group's kind does not match its tail"));
            }
        }
    }
    if update.doubles[2] != 0.0 {
        return Err(invalid("the settings' third double sits where the recorded settings' stagger reads (only 0.0 is the recorded form)"));
    }
    if let Some(style) = update.style {
        if !matches!(doc.objects.get(&style), Some(crate::objects::ObjectType::Civil(_))) {
            return Err(invalid("the update's style handle names no label style object"));
        }
    }
    // The record as it is.
    let (common, refs, strings, mut record) = {
        let Some(crate::entities::EntityType::Extended(x)) = doc.get_entity(group) else {
            return Err(invalid("the label group was not found"));
        };
        let crate::entities::ExtendedEntityData::Civil(a) = &x.data else {
            return Err(invalid("the record is not an alignment label group"));
        };
        let kind = match a.dxf_name.as_str() {
            "AECC_ALIGNMENT_STATION_LABEL_GROUP" => AlignmentLabelGroupKind::Station,
            "AECC_ALIGNMENT_MINOR_STATION_LABEL_GROUP" => AlignmentLabelGroupKind::MinorStation,
            "AECC_ALIGNMENT_GEOMPOINT_LABEL_GROUP" => AlignmentLabelGroupKind::GeomPoint,
            "AECC_ALIGNMENT_STAEQU_LABEL_GROUP" => AlignmentLabelGroupKind::StaEqu,
            "AECC_ALIGNMENT_DESIGNSPEED_LABEL_GROUP" => AlignmentLabelGroupKind::DesignSpeed,
            "AECC_ALIGNMENT_SUPERELEVATION_LABEL_GROUP" => AlignmentLabelGroupKind::SuperElevation,
            "AECC_ALIGNMENT_VAGEOMPOINT_LABELING" => AlignmentLabelGroupKind::VerticalGeomPoint,
            "AECC_ALIGNMENT_CANT_LABEL_GROUP" => {
                return Err(invalid("the cant label group takes no update"))
            }
            _ => return Err(invalid("the record is not an alignment label group")),
        };
        if update.kind != kind {
            return Err(invalid("the update's kind does not match the record's"));
        }
        let data = a.raw_dwg_data.clone().unwrap_or_default();
        let Some((record, start, end)) = a.label_group_record_at() else {
            return Err(invalid("the label group's record is not one this crate reads"));
        };
        if !reencodes(&data, &record, start, end) {
            return Err(invalid("the record does not re-encode bit for bit"));
        }
        // The class run must be the kind's mapped form — the raw-run
        // update writes the record's own bits back verbatim, so the
        // mapped forms do not apply there.
        if update.raw_run.is_none() {
            let ok_run = match kind {
                AlignmentLabelGroupKind::GeomPoint => {
                    super::super::labels::group_point_kinds(&data, start, end).is_some()
                }
                _ => super::super::labels::group_stations(&data, start, end).is_some(),
            };
            if !ok_run {
                return Err(invalid("the record's class run is not the kind's form"));
            }
        }
        if record.settings.keys.len() != 1 || record.settings.keys[0] != (kind.set_key(), super::super::alignment::KeyValue::None) {
            return Err(invalid("the record's settings do not name the kind's label set"));
        }
        // The reference list: soft 0, soft 0, the alignment (soft), the
        // label style (hard), one alignment pointer per label (hard), and
        // a minor station group's sibling tail (hard) when the record
        // holds one. The raw-run update takes the record's own
        // references whatever their shape — the kinds whose labels carry
        // their own reference pairs (the vertical-geometry-point
        // group's 283: the header four, 139 labels' own pairs, the one
        // profile tail pointer) — the header slots are still checked.
        let refs = a.typed_handles();
        let n = record.labels.len();
        let tail = match kind {
            AlignmentLabelGroupKind::MinorStation if refs.len() == 5 + n => 1,
            _ if refs.len() == 4 + n => 0,
            _ if update.raw_run.is_some() && refs.len() >= 4 => 0,
            _ => return Err(invalid("the record's reference list is not a label group's")),
        };
        if refs[0].1 != 4 || refs[1].1 != 4 || refs[2].1 != 4 || refs[3].1 != 5
            || (update.raw_run.is_none() && !refs[4..4 + n].iter().all(|r| r.1 == 5))
        {
            return Err(invalid("the record's reference list is not a label group's"));
        }
        if tail == 1 && refs[4 + n].1 != 5 {
            return Err(invalid("the record's reference list is not a label group's"));
        }
        (x.common.clone(), refs, a.decode().strings, record)
    };
    // The record's own references: the alignment (third) and the label
    // style (fourth), one alignment pointer per label, the sibling tail
    // carried when the record holds one. (The application's save adds
    // each edited label an anchor pair after its pointer — a null pair
    // for a drag or a visibility toggle, a pair ending in a freshly
    // allocated object for a text override; that churn is the
    // application's own save form, not a typed form this writer claims
    // — the 2026-12-07 ladder and the 2026-12-12 A stages record it.)
    let alignment = refs[2].0;
    let style = update.style.map_or(refs[3].0, |h| h.value());
    let new_refs = if update.raw_run.is_some() {
        // The raw-run restyle keeps the record's own references and
        // changes the style slot only (the ln6/ln7 oracles: a per-label
        // pointer pair the mapped rebuild would flatten).
        let mut r = refs.iter().map(|&(v, c)| typed_pointer(v, c)).collect::<Result<Vec<_>, _>>()?;
        r[3] = hard_pointer(style);
        r
    } else {
        let mut r = vec![soft_pointer(0), soft_pointer(0), soft_pointer(alignment), hard_pointer(style)];
        for _ in &update.labels {
            r.push(hard_pointer(alignment));
        }
        let n_old = record.labels.len();
        if update.kind == AlignmentLabelGroupKind::MinorStation && refs.len() == 5 + n_old {
            r.push(hard_pointer(refs[4 + n_old].0));
        }
        r
    };
    // The mapped parts from the typed input; the record's own header
    // words, keys and stagger carry. The raw-run update changes the
    // style slot alone — the record's own labels, settings words and
    // doubles stay (the kinds whose labels and class run are the
    // record's own unmapped forms).
    if update.raw_run.is_none() {
        record.labels = labels_in(update.kind, &update.labels);
        record.settings.words = (update.words.0, update.words.1);
        record.settings.doubles = [update.doubles[0], update.doubles[1], update.doubles[3], update.doubles[4]];
    }
    let (residual, residual_bits) = match &update.raw_run {
        Some((bytes, bits)) => (bytes.clone(), *bits),
        None => run_bits(update.range, update.increment, &update.point_kinds),
    };
    record.residual = residual;
    record.residual_bits = residual_bits;
    put_entity(doc, update.kind.dxf(), common, |w| {
        super::super::labels::write_record(w, &record);
    }, Body { refs: new_refs, strings })?;
    Ok(())
}

/// Removes an existing alignment label group (`group` — a station, minor
/// station, geometry point, station-equation, design-speed,
/// superelevation, vertical-geometry-point or cant group) from the
/// drawing — the application's deletion of such a group (the group's
/// own `Erase`). The capture (the
/// labelcrud2 lane's stage A1, 2026-12-12) shows what that leaves in the
/// file: the group's record disappears — and a minor station group whose
/// sibling slot names the removed group disappears with it (a minor
/// group is a derived record of its major: the application erases the
/// pair). Nothing else changes and nothing needs repair, because a label
/// group names its alignment and label style while nothing names the
/// group back except a minor's sibling slot.
///
/// The records are qualified first, the update writer's rule, all of
/// them before anything is removed (all-or-nothing): the group must be an
/// alignment label group, and it and every derived minor must decode
/// losslessly and re-encode bit for bit.
///
/// Refused, by name: a `group` that is not a civil record; a record of
/// another class; a record that is not one this crate reads or does not
/// re-encode bit for bit; a derived minor that does not.
pub fn remove_alignment_label_group(doc: &mut CadDocument, group: Handle) -> Result<(), DxfError> {
    {
        let Some(crate::entities::EntityType::Extended(x)) = doc.get_entity(group) else {
            return Err(invalid("the label group was not found"));
        };
        let crate::entities::ExtendedEntityData::Civil(a) = &x.data else {
            return Err(invalid("the record is not an alignment label group"));
        };
        match a.dxf_name.as_str() {
            "AECC_ALIGNMENT_STATION_LABEL_GROUP"
            | "AECC_ALIGNMENT_MINOR_STATION_LABEL_GROUP"
            | "AECC_ALIGNMENT_GEOMPOINT_LABEL_GROUP"
            | "AECC_ALIGNMENT_STAEQU_LABEL_GROUP"
            | "AECC_ALIGNMENT_DESIGNSPEED_LABEL_GROUP"
            | "AECC_ALIGNMENT_SUPERELEVATION_LABEL_GROUP"
            | "AECC_ALIGNMENT_VAGEOMPOINT_LABELING"
            | "AECC_ALIGNMENT_CANT_LABEL_GROUP" => {}
            _ => return Err(invalid("the record is not an alignment label group")),
        }
        let Some((record, start, end)) = a.label_group_record_at() else {
            return Err(invalid("the label group's record is not one this crate reads"));
        };
        let data = a.raw_dwg_data.clone().unwrap_or_default();
        if !reencodes(&data, &record, start, end) {
            return Err(invalid("the label group's record does not re-encode bit for bit"));
        }
    }
    // The derived minors: minor station groups whose sibling slot (the
    // reference after the per-label pointers) names the group. Qualified
    // before anything is removed.
    let mut minors = Vec::new();
    for e in doc.entities() {
        let crate::entities::EntityType::Extended(x) = e else { continue };
        let crate::entities::ExtendedEntityData::Civil(a) = &x.data else { continue };
        if a.dxf_name != "AECC_ALIGNMENT_MINOR_STATION_LABEL_GROUP" {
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
        if refs.len() > 4 + record.labels.len() && refs[4 + record.labels.len()].0 == group.value() {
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
    use crate::classes::aec::civil::add_alignment;
    use crate::io::dwg::{DwgReader, DwgWriter};
    use crate::types::{DxfVersion, Vector2};

    fn drawing() -> CadDocument {
        let mut doc = CadDocument::new();
        doc.version = DxfVersion::AC1032;
        ensure_civil(&mut doc).unwrap();
        doc
    }

    fn roundtrip(doc: &CadDocument, tag: &str) -> CadDocument {
        let path = std::env::temp_dir().join(format!("rt_alignlabel_{tag}_{}.dwg", std::process::id()));
        DwgWriter::write_to_file(&path, doc).unwrap();
        let back = DwgReader::from_file(&path).unwrap().read().unwrap();
        std::fs::remove_file(&path).unwrap();
        back
    }

    fn entity(doc: &CadDocument, h: Handle) -> crate::classes::ToolsetEntity {
        match doc.get_entity(h) {
            Some(crate::entities::EntityType::Extended(e)) => match &e.data {
                crate::entities::ExtendedEntityData::Civil(a) => a.clone(),
                _ => panic!("not arch"),
            },
            _ => panic!("missing"),
        }
    }

    fn refs(data: &crate::classes::ToolsetEntity) -> Vec<(u64, u8)> {
        data.typed_handles().iter().map(|r| (r.0, r.1)).collect()
    }

    /// The Align-2 station group's fields: 13 stations every 100, the
    /// begin and end marks around them, the settings' five doubles and
    /// the automatic range.
    fn align2_station() -> AlignmentLabelGroup {
        let station = |v: f64| LabelKeyValue::Double(v);
        let mut labels = vec![AlignmentGroupLabel {
            keys: vec![(0x0300_D622, LabelKeyValue::Byte(1)), (0x0200_D61F, station(100.0))],
            ids: vec![0x0200_D020, 0x0300_D622, 0x0300_D623],
            overrides: Vec::new(),
        }];
        for i in 1..=13u32 {
            labels.push(AlignmentGroupLabel {
                keys: vec![(0x0200_D61F, station(100.0)), (0x0200_D020, station(i as f64 * 100.0))],
                ids: vec![0x0200_D020, 0x0300_D622, 0x0300_D623],
                overrides: Vec::new(),
            });
        }
        labels.push(AlignmentGroupLabel {
            keys: vec![(0x0200_D61F, station(100.0)), (0x0300_D623, LabelKeyValue::Byte(1))],
            ids: vec![0x0200_D020, 0x0300_D622, 0x0300_D623],
            overrides: Vec::new(),
        });
        AlignmentLabelGroup {
            kind: AlignmentLabelGroupKind::Station,
            labels,
            words: (69, 1),
            doubles: [0.0, 0.0, 0.0, 1.0 / 12.0, 1.0 / 6.0],
            range: (7, 0.0, 0.0),
            increment: Some(100.0),
            point_kinds: Vec::new(),
            guid: [0; 16],
        }
    }

    /// The Align-2 geometry point group's fields: four labels (the
    /// alignment's beginning, one curve point pair and its end), the
    /// kinds list 1..=13.
    fn align2_geompoint() -> AlignmentLabelGroup {
        let label = |mark: f64, property: u32, index: u32| AlignmentGroupLabel {
            keys: vec![(0x0200_D61D, LabelKeyValue::Double(mark)), (0x0100_D068, LabelKeyValue::Long(property)), (0x0100_D61E, LabelKeyValue::Long(index))],
            ids: vec![0x0100_D068, 0x0100_D61E, 0x0100_D621, 0x0200_D61D],
            overrides: Vec::new(),
        };
        AlignmentLabelGroup {
            kind: AlignmentLabelGroupKind::GeomPoint,
            labels: vec![
                label(0.0, 0x0200_D004, 1),
                label(1.0, 0x0400_D052, 1),
                label(1.0, 0x0400_D052, 2),
                label(1.0, 0x0200_D005, 3),
            ],
            words: (69, 1),
            doubles: [0.0, 0.0, 0.0, 1.0 / 12.0, 1.0 / 6.0],
            range: (7, 0.0, 0.0),
            increment: None,
            point_kinds: (1..=13).map(|k| 0x100 | k).collect(),
            guid: [0; 16],
        }
    }

    /// The Align-2 minor station group's fields: 13 stations every 100
    /// from 50, major 100, minor 50, increment 50.
    fn align2_minor() -> AlignmentLabelGroup {
        let mut labels = Vec::new();
        for i in 0..13u32 {
            labels.push(AlignmentGroupLabel {
                keys: vec![(0x0200_D61F, LabelKeyValue::Double(100.0)), (0x0200_D620, LabelKeyValue::Double(50.0)), (0x0200_D020, LabelKeyValue::Double(50.0 + i as f64 * 100.0))],
                ids: vec![0x0200_D020],
                overrides: Vec::new(),
            });
        }
        AlignmentLabelGroup {
            kind: AlignmentLabelGroupKind::MinorStation,
            labels,
            words: (69, 1),
            doubles: [0.0, 0.0, 0.0, 1.0 / 12.0, 1.0 / 6.0],
            range: (7, 0.0, 0.0),
            increment: Some(50.0),
            point_kinds: Vec::new(),
            guid: [0; 16],
        }
    }

    #[test]
    fn station_group_round_trips_by_its_fields() {
        let mut doc = drawing();
        let al = add_alignment(&mut doc, "AL-L", &[Vector2::new(0.0, 0.0), Vector2::new(1400.0, 0.0)], None).unwrap();
        let style = crate::classes::aec::civil::add_point_label_style(&mut doc, "STATION LABEL", |_| {}).unwrap();
        let group = align2_station();
        let h = add_alignment_label_group(&mut doc, al, style, None, &group).unwrap();
        let back = roundtrip(&doc, "station");
        let e = entity(&back, h);
        assert_eq!(e.dxf_name, "AECC_ALIGNMENT_STATION_LABEL_GROUP");
        assert_eq!(e.cpp_class_name, "AeccDbAlignmentStationLabeling");
        // The stations decode to the fixture's, the markers' labels
        // excepted.
        assert_eq!(e.label_stations(), (1..=13).map(|i| i as f64 * 100.0).collect::<Vec<_>>());
        assert_eq!(e.label_anchor(), None);
        // References: soft 0, soft 0, alignment, style, one alignment per
        // label. Kinds: 2 soft pointer, 5 hard pointer (decode.rs).
        let r = refs(&e);
        assert_eq!(r[0], (0, 4));
        assert_eq!(r[1], (0, 4));
        assert_eq!(r[2], (al.value(), 4));
        assert_eq!(r[3], (style.value(), 5));
        assert_eq!(r.len(), 4 + group.labels.len());
        assert!(r[4..].iter().all(|r| *r == (al.value(), 5)));
    }

    #[test]
    fn minor_and_geompoint_groups_round_trip_by_their_fields() {
        let mut doc = drawing();
        let al = add_alignment(&mut doc, "AL-M", &[Vector2::new(0.0, 0.0), Vector2::new(1400.0, 0.0)], None).unwrap();
        let style = crate::classes::aec::civil::add_point_label_style(&mut doc, "GROUP LABEL", |_| {}).unwrap();
        let minor = align2_minor();
        let points = align2_geompoint();
        let hm = add_alignment_label_group(&mut doc, al, style, None, &minor).unwrap();
        let hp = add_alignment_label_group(&mut doc, al, style, None, &points).unwrap();
        let back = roundtrip(&doc, "kinds");
        let m = entity(&back, hm);
        assert_eq!(m.dxf_name, "AECC_ALIGNMENT_MINOR_STATION_LABEL_GROUP");
        assert_eq!(m.label_stations(), (0..13).map(|i| 50.0 + i as f64 * 100.0).collect::<Vec<_>>());
        let p = entity(&back, hp);
        assert_eq!(p.dxf_name, "AECC_ALIGNMENT_GEOMPOINT_LABEL_GROUP");
        assert_eq!(p.label_stations(), Vec::<f64>::new());
        assert_eq!(p.label_geometry_point_kinds(), (1..=13).collect::<Vec<_>>());
    }

    #[test]
    fn a_minor_station_group_points_at_its_sibling_station_group() {
        // The oracles' every minor-station group ends its reference list
        // with a hard pointer to the station group of the same alignment
        // (Profile-4A/4B: 66820/5; Align-2: 8107/5; Align-6C: 24637/5);
        // station and geometry-point groups carry no such tail. E-3: the
        // reference section is what the application walks per label (C-2).
        let mut doc = drawing();
        let al = add_alignment(&mut doc, "AL-S", &[Vector2::new(0.0, 0.0), Vector2::new(1400.0, 0.0)], None).unwrap();
        let other = add_alignment(&mut doc, "AL-T", &[Vector2::new(0.0, 500.0), Vector2::new(1400.0, 500.0)], None).unwrap();
        let style = crate::classes::aec::civil::add_point_label_style(&mut doc, "GROUP LABEL", |_| {}).unwrap();
        let hs = add_alignment_label_group(&mut doc, al, style, None, &align2_station()).unwrap();
        let hm = add_alignment_label_group(&mut doc, al, style, None, &align2_minor()).unwrap();
        // A minor-station group of ANOTHER alignment must not adopt this
        // alignment's station group.
        let ho = add_alignment_label_group(&mut doc, other, style, None, &align2_minor()).unwrap();
        let back = roundtrip(&doc, "sibling");
        let r = refs(&entity(&back, hm));
        assert_eq!(r.len(), 4 + align2_minor().labels.len() + 1);
        assert_eq!(*r.last().unwrap(), (hs.value(), 5));
        assert!(r[4..r.len() - 1].iter().all(|r| *r == (al.value(), 5)));
        // The station group itself, and the unpaired minor-station group,
        // carry no tail.
        assert_eq!(refs(&entity(&back, hs)).len(), 4 + align2_station().labels.len());
        assert_eq!(refs(&entity(&back, ho)).len(), 4 + align2_minor().labels.len());
        // The fields still round-trip with the tail in place.
        assert_eq!(entity(&back, hm).label_stations(), (0..13).map(|i| 50.0 + i as f64 * 100.0).collect::<Vec<_>>());
    }

    #[test]
    fn overrides_and_layers_round_trip() {
        let mut doc = drawing();
        doc.layers.add(crate::tables::Layer::new("C-ROAD-TEXT")).unwrap();
        let al = add_alignment(&mut doc, "AL-O", &[Vector2::new(0.0, 0.0), Vector2::new(600.0, 0.0)], None).unwrap();
        let style = crate::classes::aec::civil::add_point_label_style(&mut doc, "GROUP LABEL", |_| {}).unwrap();
        // The Parcel-1A form: the end label flipped (a type 3 override in
        // the label's own property set C0 0C) and the group on a named
        // layer.
        let mut group = align2_station();
        group.labels[0].overrides = vec![vec![LabelOverrideProperty { id: 12, set: 0x0CC0, value: LabelOverrideValue::Byte(0) }]];
        let h = add_alignment_label_group(&mut doc, al, style, Some("C-ROAD-TEXT"), &group).unwrap();
        let back = roundtrip(&doc, "overrides");
        let e = entity(&back, h);
        assert_eq!(e.label_stations(), (1..=13).map(|i| i as f64 * 100.0).collect::<Vec<_>>());
        let common = match back.get_entity(h) {
            Some(crate::entities::EntityType::Extended(e)) => e.common.clone(),
            _ => panic!("missing"),
        };
        assert_eq!(common.layer, "C-ROAD-TEXT");
        // The dragged offset stays None (the override's value is a byte,
        // not a point).
        assert_eq!(e.label_dragged_offset(), None);
    }

    #[test]
    fn the_writer_refuses_out_of_form_groups() {
        let mut doc = drawing();
        let al = add_alignment(&mut doc, "AL-R", &[Vector2::new(0.0, 0.0), Vector2::new(100.0, 0.0)], None).unwrap();
        let style = crate::classes::aec::civil::add_point_label_style(&mut doc, "GROUP LABEL", |_| {}).unwrap();
        // A geometry point group with an increment (or a station group
        // with kinds) does not match the kind's tail.
        let mut group = align2_geompoint();
        group.increment = Some(10.0);
        add_alignment_label_group(&mut doc, al, style, None, &group).unwrap_err();
        let mut group = align2_station();
        group.point_kinds = vec![1, 2];
        add_alignment_label_group(&mut doc, al, style, None, &group).unwrap_err();
        // A range wider than 3 bits and an unknown layer refuse too.
        let mut group = align2_station();
        group.range = (8, 0.0, 0.0);
        add_alignment_label_group(&mut doc, al, style, None, &group).unwrap_err();
        let mut group = align2_station();
        group.range = (7, 0.0, 0.0);
        add_alignment_label_group(&mut doc, al, style, Some("NO-SUCH"), &group).unwrap_err();
        // An empty group refuses — the station kind's (the minor-station
        // kind's zero-label form is the one recorded exception, see the
        // next test).
        let mut group = align2_station();
        group.labels.clear();
        add_alignment_label_group(&mut doc, al, style, None, &group).unwrap_err();
    }

    /// The application's recorded zero-label minor-station form (the
    /// almingeo capture's `5E57`): no labels, the class run's flags, a
    /// (0, 0) range and the group's own increment.
    fn zero_label_minor() -> AlignmentLabelGroup {
        AlignmentLabelGroup {
            kind: AlignmentLabelGroupKind::MinorStation,
            labels: Vec::new(),
            words: (69, 1),
            doubles: [0.0, 0.0, 0.0, 1.0 / 12.0, 1.0 / 6.0],
            range: (7, 0.0, 0.0),
            increment: Some(20.0),
            point_kinds: Vec::new(),
            guid: [0; 16],
        }
    }

    #[test]
    fn the_zero_label_minor_station_form_is_accepted() {
        let mut doc = drawing();
        let al = add_alignment(&mut doc, "AL-R", &[Vector2::new(0.0, 0.0), Vector2::new(100.0, 0.0)], None).unwrap();
        let style = crate::classes::aec::civil::add_point_label_style(&mut doc, "ZERO MINOR", |_| {}).unwrap();
        // The minor-station kind accepts the empty list; the record
        // round-trips (the writer's own save/load path).
        let h = add_alignment_label_group(&mut doc, al, style, None, &zero_label_minor())
            .expect("the zero-label minor form must be accepted");
        let data = entity(&roundtrip(&doc, "zero_label_minor"), h);
        assert_eq!(data.dxf_name, AlignmentLabelGroupKind::MinorStation.dxf());
        let refs = refs(&data);
        assert_eq!(refs.len(), 4, "no labels and no sibling in the unit drawing: the four header slots alone");
        let (r, _, _) = data.label_group_record_at().expect("the record decodes");
        assert_eq!(r.labels.len(), 0, "the record holds no labels");
    }

    // ---- the update writer ----

    use crate::classes::aec::civil::{LabelGroupRecord, LabelValue};

    /// The typed update equivalent of a decoded record: its labels, its
    /// settings words and doubles (the shared grammar's stagger where the
    /// create form's third double sits), with the class run's typed
    /// fields given (the range, the increment or the point kinds).
    fn update_of(record: &LabelGroupRecord, kind: AlignmentLabelGroupKind, range: (u32, f64, f64), increment: Option<f64>, point_kinds: &[u32]) -> AlignmentLabelGroupUpdate {
        AlignmentLabelGroupUpdate {
            kind,
            labels: labels_of(record),
            words: record.settings.words,
            doubles: [record.settings.doubles[0], record.settings.doubles[1], 0.0, record.settings.doubles[2], record.settings.doubles[3]],
            range,
            increment,
            point_kinds: point_kinds.to_vec(),
            style: None,
            raw_run: None,
        }
    }

    /// A decoded record's labels as typed update labels.
    fn labels_of(record: &LabelGroupRecord) -> Vec<AlignmentUpdateLabel> {
        record
            .labels
            .iter()
            .map(|l| AlignmentUpdateLabel {
                keys: l
                    .node
                    .keys
                    .iter()
                    .map(|(k, v)| {
                        (
                            *k,
                            match v {
                                crate::classes::aec::civil::KeyValue::Double(v) => LabelKeyValue::Double(*v),
                                crate::classes::aec::civil::KeyValue::Long(v) => LabelKeyValue::Long(*v as u32),
                                crate::classes::aec::civil::KeyValue::Byte(v) => LabelKeyValue::Byte(*v),
                                other => panic!("key not in the typed form: {other:?}"),
                            },
                        )
                    })
                    .collect(),
                ids: l.node.ids.clone(),
                overrides: l
                    .overrides
                    .iter()
                    .map(|o| {
                        o.blocks
                            .iter()
                            .map(|b| b.properties.iter().map(prop_of).collect::<Vec<_>>())
                            .collect::<Vec<_>>()
                    })
                    .collect(),
            })
            .collect()
    }

    /// A decoded override property as a typed one.
    fn prop_of(p: &crate::classes::aec::civil::LabelProperty) -> LabelOverrideProperty {
        LabelOverrideProperty {
            id: p.id,
            set: p.set,
            value: match &p.value {
                LabelValue::Double(v) => LabelOverrideValue::Double(*v),
                LabelValue::Byte(v) | LabelValue::Byte26(v) => LabelOverrideValue::Byte(*v),
                LabelValue::Point(v) | LabelValue::Offset(v) => LabelOverrideValue::Point(*v),
                LabelValue::Long(v) | LabelValue::Long25(v) => LabelOverrideValue::Long(*v),
                LabelValue::Text(t) => LabelOverrideValue::Text(t.clone()),
                LabelValue::Ref => LabelOverrideValue::None,
            },
        }
    }

    /// A zero-change update of a crate-written group reproduces the
    /// record bit for bit — the qualification the update writer demands
    /// of application records, holding for this crate's own.
    #[test]
    fn a_zero_change_update_reproduces_the_record_bit_for_bit() {
        let mut doc = drawing();
        let al = add_alignment(&mut doc, "AL-Z", &[Vector2::new(0.0, 0.0), Vector2::new(1400.0, 0.0)], None).unwrap();
        let style = crate::classes::aec::civil::add_point_label_style(&mut doc, "GROUP LABEL", |_| {}).unwrap();
        let group = align2_station();
        let h = add_alignment_label_group(&mut doc, al, style, None, &group).unwrap();
        let (record, start, end) = entity(&doc, h).label_group_record_at().unwrap();
        let before = entity(&doc, h).raw_dwg_data.clone().unwrap();
        let update = update_of(&record, AlignmentLabelGroupKind::Station, group.range, group.increment, &[]);
        set_alignment_label_group(&mut doc, h, &update).unwrap();
        let (after, start2, end2) = entity(&doc, h).label_group_record_at().unwrap();
        assert_eq!((start, end), (start2, end2));
        assert_eq!(record, after);
        assert_eq!(before, entity(&doc, h).raw_dwg_data.clone().unwrap());
    }

    /// A zero-change update qualifies a record read back from a file and
    /// leaves it byte for byte.
    #[test]
    fn a_zero_change_update_qualifies_a_round_tripped_record() {
        let mut doc = drawing();
        let al = add_alignment(&mut doc, "AL-Q", &[Vector2::new(0.0, 0.0), Vector2::new(1400.0, 0.0)], None).unwrap();
        let style = crate::classes::aec::civil::add_point_label_style(&mut doc, "GROUP LABEL", |_| {}).unwrap();
        let group = align2_minor();
        let hs = add_alignment_label_group(&mut doc, al, style, None, &align2_station()).unwrap();
        let h = add_alignment_label_group(&mut doc, al, style, None, &group).unwrap();
        let mut back = roundtrip(&doc, "update_qualify");
        let (record, start, end) = entity(&back, h).label_group_record_at().unwrap();
        let before = entity(&back, h).raw_dwg_data.clone().unwrap();
        let update = update_of(
            &record,
            AlignmentLabelGroupKind::MinorStation,
            group.range,
            group.increment,
            &[],
        );
        set_alignment_label_group(&mut back, h, &update).unwrap();
        let (after, start2, end2) = entity(&back, h).label_group_record_at().unwrap();
        assert_eq!((start, end), (start2, end2));
        assert_eq!(record, after);
        assert_eq!(before, entity(&back, h).raw_dwg_data.clone().unwrap());
        // The sibling tail carried (the minor group's last reference).
        let refs = |d: &CadDocument, k: Handle| entity(d, k).typed_handles();
        assert_eq!(refs(&back, h).len(), 4 + group.labels.len() + 1);
        assert_eq!(refs(&back, h).last().unwrap().0, hs.value());
    }

    /// An update re-lays rows and writes overrides in place: the stations,
    /// the dragged offset and the text override read back as given, the
    /// references follow the label count, and a file roundtrip keeps them.
    #[test]
    fn an_update_re_lays_rows_and_writes_overrides() {
        let mut doc = drawing();
        let al = add_alignment(&mut doc, "AL-U", &[Vector2::new(0.0, 0.0), Vector2::new(1400.0, 0.0)], None).unwrap();
        let style = crate::classes::aec::civil::add_point_label_style(&mut doc, "GROUP LABEL", |_| {}).unwrap();
        let h = add_alignment_label_group(&mut doc, al, style, None, &align2_station()).unwrap();
        // Five stations every 200, the second dragged, the third's text
        // overridden (the recorded form: the property ids numeric, the
        // trailing zero carried).
        let row = |station: f64| AlignmentUpdateLabel {
            keys: vec![(0x0200_D61F, LabelKeyValue::Double(200.0)), (0x0200_D020, LabelKeyValue::Double(station))],
            ids: vec![0x0200_D020, 0x0300_D622, 0x0300_D623],
            overrides: Vec::new(),
        };
        let mut labels: Vec<AlignmentUpdateLabel> = (1..=5).map(|i| row(i as f64 * 200.0)).collect();
        labels[1].overrides = vec![vec![vec![LabelOverrideProperty { id: 0x02, set: 0x0CC0, value: LabelOverrideValue::Point([3.0, -2.0, 0.0]) }]]];
        labels[2].overrides = vec![vec![vec![LabelOverrideProperty { id: 0x2C, set: 0x0CC0, value: LabelOverrideValue::Text("OVR <[3148]>".to_owned()) }]]];
        let update = AlignmentLabelGroupUpdate {
            kind: AlignmentLabelGroupKind::Station,
            labels,
            words: (69, 1),
            doubles: align2_station().doubles,
            range: (7, 0.0, 0.0),
            increment: Some(200.0),
            point_kinds: Vec::new(),
            style: None,
            raw_run: None,
        };
        set_alignment_label_group(&mut doc, h, &update).unwrap();
        let e = entity(&doc, h);
        assert_eq!(e.label_stations(), (1..=5).map(|i| i as f64 * 200.0).collect::<Vec<_>>());
        assert_eq!(e.label_dragged_offsets()[1].map(|d| (d.x, d.y)), Some((3.0, -2.0)));
        let refs = e.typed_handles();
        assert_eq!(refs.len(), 4 + 5);
        assert!(refs[4..].iter().all(|r| *r == (al.value(), 5)));
        let back = roundtrip(&doc, "update_edit");
        let e = entity(&back, h);
        assert_eq!(e.label_stations(), (1..=5).map(|i| i as f64 * 200.0).collect::<Vec<_>>());
        assert_eq!(e.label_dragged_offsets()[1].map(|d| (d.x, d.y)), Some((3.0, -2.0)));
        assert_eq!(e.label_dragged_offsets()[2], None);
    }

    /// The named refusals of the update writer.
    #[test]
    fn updates_out_of_form_are_refused_by_name() {
        let mut doc = drawing();
        let al = add_alignment(&mut doc, "AL-RU", &[Vector2::new(0.0, 0.0), Vector2::new(1400.0, 0.0)], None).unwrap();
        let style = crate::classes::aec::civil::add_point_label_style(&mut doc, "GROUP LABEL", |_| {}).unwrap();
        let h = add_alignment_label_group(&mut doc, al, style, None, &align2_station()).unwrap();
        let (record, _, _) = entity(&doc, h).label_group_record_at().unwrap();
        let good = update_of(&record, AlignmentLabelGroupKind::Station, (7, 0.0, 0.0), Some(100.0), &[]);
        // the update's kind does not match the record's
        let mut u = good.clone();
        u.kind = AlignmentLabelGroupKind::MinorStation;
        assert!(set_alignment_label_group(&mut doc, h, &u).is_err());
        // an empty label list, a range wider than 3 bits, a tail that does
        // not match the kind, a third settings double other than 0.0
        let mut u = good.clone();
        u.labels.clear();
        assert!(set_alignment_label_group(&mut doc, h, &u).is_err());
        let mut u = good.clone();
        u.range = (8, 0.0, 0.0);
        assert!(set_alignment_label_group(&mut doc, h, &u).is_err());
        let mut u = good.clone();
        u.increment = None;
        assert!(set_alignment_label_group(&mut doc, h, &u).is_err());
        let mut u = good.clone();
        u.doubles[2] = 0.5;
        assert!(set_alignment_label_group(&mut doc, h, &u).is_err());
        // a group handle that is not an alignment label group
        assert!(set_alignment_label_group(&mut doc, al, &good).is_err());
        assert!(set_alignment_label_group(&mut doc, Handle::new(0xDEAD), &good).is_err());
        // a record that does not re-encode bit for bit (a corrupted class
        // body bit)
        let (_, start, _) = entity(&doc, h).label_group_record_at().unwrap();
        let bit = start + 300;
        let broken = {
            let mut raw = match doc.get_entity(h) {
                Some(crate::entities::EntityType::Extended(x)) => match &x.data {
                    crate::entities::ExtendedEntityData::Civil(a) => a.raw_dwg_data.clone().unwrap(),
                    _ => panic!("not arch"),
                },
                _ => panic!("missing"),
            };
            raw[bit / 8] ^= 1 << (7 - bit % 8);
            raw
        };
        match doc.get_entity_mut(h) {
            Some(crate::entities::EntityType::Extended(x)) => match &mut x.data {
                crate::entities::ExtendedEntityData::Civil(a) => a.raw_dwg_data = Some(broken),
                _ => panic!("not arch"),
            },
            _ => panic!("missing"),
        }
        let u = good.clone();
        assert!(set_alignment_label_group(&mut doc, h, &u).is_err());
        // restore, then: settings that do not name the kind's label set,
        // and a class run that is not the kind's form
        let rewrite = |doc: &mut CadDocument, r: LabelGroupRecord| {
            let common = match doc.get_entity(h) {
                Some(crate::entities::EntityType::Extended(x)) => x.common.clone(),
                _ => panic!("missing"),
            };
            put_entity(doc, "AECC_ALIGNMENT_STATION_LABEL_GROUP", common, |w| super::super::super::labels::write_record(w, &r), Body { refs: vec![], strings: vec![] }).unwrap();
        };
        let mut u = good.clone();
        u.labels = labels_of(&record);
        let mut r = record.clone();
        r.settings.keys[0].0 = 0x0F00_B409;
        rewrite(&mut doc, r);
        assert!(set_alignment_label_group(&mut doc, h, &u).is_err());
        let mut r = record.clone();
        r.residual.push(0);
        r.residual_bits += 8;
        rewrite(&mut doc, r);
        assert!(set_alignment_label_group(&mut doc, h, &u).is_err());
    }

    /// The captured application records (the LABELTEXT_CAP_DIR ladder:
    /// stage1's four groups and the five edited forms of its station
    /// group 0x1043) decode and re-encode bit for bit, and the one-edit
    /// updates equal the application's own edited records — every decoded
    /// field, bit for bit. Skipped without the captures.
    #[test]
    fn captured_application_records_update_to_the_application_edited_records() {
        let Some(dir) = std::env::var_os("LABELTEXT_CAP_DIR").map(std::path::PathBuf::from) else { return };
        let open = |name: &str| {
            DwgReader::from_file(dir.join(name)).unwrap().read().unwrap()
        };
        let group = |doc: &CadDocument, handle: u64| {
            doc.entities()
                .find_map(|e| match e {
                    crate::entities::EntityType::Extended(x) if x.common.handle.value() == handle => match &x.data {
                        crate::entities::ExtendedEntityData::Civil(a) => Some(a.clone()),
                        _ => None,
                    },
                    _ => None,
                })
                .unwrap()
        };
        // (1) every captured application record decodes and re-encodes
        // bit for bit.
        for name in ["stage1.dwg", "stage2off.dwg", "stage2on.dwg", "stage3text.dwg", "stage4inc.dwg", "stage5range.dwg", "stage6drag.dwg"] {
            let doc = open(name);
            for h in [0x1043u64, 0x1044, 0x1047, 0x1048] {
                let a = group(&doc, h);
                let (record, start, end) = a.label_group_record_at().unwrap_or_else(|| panic!("{name} {h:#x} does not decode"));
                let data = a.raw_dwg_data.clone().unwrap();
                assert!(
                    (0..end - start).all(|i| (record.encoded()[i / 8] >> (7 - i % 8)) & 1 == (data[(start + i) / 8] >> (7 - (start + i) % 8)) & 1),
                    "{name} {h:#x} does not re-encode bit for bit"
                );
            }
        }
        // (2) one-edit updates equal the application's edited records.
        let handle_of = |doc: &CadDocument, handle: u64| {
            doc.entities()
                .find_map(|e| match e {
                    crate::entities::EntityType::Extended(x) if x.common.handle.value() == handle => Some(x.common.handle),
                    _ => None,
                })
                .unwrap()
        };
        let pre_doc = open("stage1.dwg");
        let (pre, _, _) = group(&pre_doc, 0x1043).label_group_record_at().unwrap();
        let toggle = |vis: u8| {
            let mut u = update_of(&pre, AlignmentLabelGroupKind::Station, (7, 0.0, 0.0), Some(20.0), &[]);
            u.labels[3].overrides = vec![vec![vec![LabelOverrideProperty { id: 0x0C, set: 0x0CC0, value: LabelOverrideValue::Byte(vis) }]]];
            u
        };
        // The visibility toggle: the application's record is this record
        // with the one override block — every decoded field equal.
        let mut doc = open("stage1.dwg");
        let h = handle_of(&doc, 0x1043);
        set_alignment_label_group(&mut doc, h, &toggle(0)).unwrap();
        let (got, _, _) = group(&doc, 0x1043).label_group_record_at().unwrap();
        let (want, _, _) = group(&open("stage2off.dwg"), 0x1043).label_group_record_at().unwrap();
        assert_eq!(got, want, "the visibility toggle's record");
        // The text override: a second block in the same override, the
        // text as recorded (property ids numeric, trailing zero carried).
        let mut doc = open("stage1.dwg");
        let h = handle_of(&doc, 0x1043);
        let mut u = toggle(1);
        u.labels[3].overrides = vec![vec![
            vec![LabelOverrideProperty { id: 0x0C, set: 0x0CC0, value: LabelOverrideValue::Byte(1) }],
            vec![
                LabelOverrideProperty { id: 0x2C, set: 0x0CC0, value: LabelOverrideValue::Text("OVR <[3148(2593|2385|2706)]>\0".to_owned()) },
                LabelOverrideProperty { id: 0x2A, set: 0x0CC0, value: LabelOverrideValue::Byte(1) },
            ],
        ]];
        set_alignment_label_group(&mut doc, h, &u).unwrap();
        let (got, _, _) = group(&doc, 0x1043).label_group_record_at().unwrap();
        let (want, _, _) = group(&open("stage3text.dwg"), 0x1043).label_group_record_at().unwrap();
        assert_eq!(got, want, "the text override's record");
        // The increment: the re-laid rows as the application records them
        // (end mark first) and the new increment in the class run.
        let station_row = |station: f64| AlignmentUpdateLabel {
            keys: vec![(0x0200_D61F, LabelKeyValue::Double(100.0)), (0x0200_D020, LabelKeyValue::Double(station))],
            ids: vec![0x0200_D020, 0x0300_D622, 0x0300_D623],
            overrides: Vec::new(),
        };
        let mut rows = vec![
            AlignmentUpdateLabel {
                keys: vec![(0x0200_D61F, LabelKeyValue::Double(100.0)), (0x0300_D623, LabelKeyValue::Byte(1))],
                ids: vec![0x0200_D020, 0x0300_D622, 0x0300_D623],
                overrides: Vec::new(),
            },
            AlignmentUpdateLabel {
                keys: vec![(0x0300_D622, LabelKeyValue::Byte(1)), (0x0200_D61F, LabelKeyValue::Double(100.0))],
                ids: vec![0x0200_D020, 0x0300_D622, 0x0300_D623],
                overrides: Vec::new(),
            },
        ];
        rows.extend((1..=5u32).map(|i| station_row(i as f64 * 100.0)));
        let mut doc = open("stage1.dwg");
        let h = handle_of(&doc, 0x1043);
        let mut u = update_of(&pre, AlignmentLabelGroupKind::Station, (7, 0.0, 0.0), Some(100.0), &[]);
        u.labels = rows;
        set_alignment_label_group(&mut doc, h, &u).unwrap();
        let (got, _, _) = group(&doc, 0x1043).label_group_record_at().unwrap();
        let (want, _, _) = group(&open("stage4inc.dwg"), 0x1043).label_group_record_at().unwrap();
        assert_eq!(got, want, "the increment edit's record");
        // The fixed range: five station rows, no marks, the range words
        // in the class run.
        let mut doc = open("stage1.dwg");
        let h = handle_of(&doc, 0x1043);
        let mut u = update_of(&pre, AlignmentLabelGroupKind::Station, (4, 100.0, 500.0), Some(100.0), &[]);
        u.labels = (1..=5u32).map(|i| station_row(i as f64 * 100.0)).collect();
        set_alignment_label_group(&mut doc, h, &u).unwrap();
        let (got, _, _) = group(&doc, 0x1043).label_group_record_at().unwrap();
        let (want, _, _) = group(&open("stage5range.dwg"), 0x1043).label_group_record_at().unwrap();
        assert_eq!(got, want, "the range edit's record");
        // The drag: the ranged rows with the dragged label's offset block.
        let mut doc = open("stage1.dwg");
        let h = handle_of(&doc, 0x1043);
        let mut u = update_of(&pre, AlignmentLabelGroupKind::Station, (4, 100.0, 500.0), Some(100.0), &[]);
        u.labels = (1..=5u32).map(|i| station_row(i as f64 * 100.0)).collect();
        u.labels[3].overrides = vec![vec![vec![LabelOverrideProperty { id: 0x02, set: 0x0CC0, value: LabelOverrideValue::Point([5.0, 3.0, 0.0]) }]]];
        set_alignment_label_group(&mut doc, h, &u).unwrap();
        let (got, _, _) = group(&doc, 0x1043).label_group_record_at().unwrap();
        let (want, _, _) = group(&open("stage6drag.dwg"), 0x1043).label_group_record_at().unwrap();
        assert_eq!(got, want, "the drag edit's record");
    }

    /// A created tangent label on a line element and a created curve
    /// label on an arc element round-trip their fields, references and
    /// class text.
    #[test]
    fn created_element_labels_round_trip() {
        let mut doc = drawing();
        doc.layers.add(crate::tables::Layer::new("C-TOPO")).unwrap();
        let al = crate::classes::aec::civil::add_alignment_with_curves(
            &mut doc,
            "AL-E",
            &[Vector2::new(0.0, 0.0), Vector2::new(100.0, 0.0), Vector2::new(200.0, 60.0)],
            &[crate::classes::aec::civil::VertexCurve::Arc(80.0)],
            None,
        )
        .unwrap();
        let style = crate::classes::aec::civil::add_point_label_style(&mut doc, "ELEMENT LABEL", |_| {}).unwrap();
        let elements = entity(&doc, al).alignment_elements().unwrap();
        let line = elements.iter().find(|e| e.kind.is_line()).unwrap().id as i32;
        let arc = elements.iter().find(|e| e.kind.is_arc()).unwrap().id as i32;
        let t = add_alignment_element_label(
            &mut doc,
            al,
            style,
            None,
            &AlignmentElementLabelGroup::new(AlignmentElementLabelKind::Tangent, line, 0.5),
        )
        .unwrap();
        let c = add_alignment_element_label(
            &mut doc,
            al,
            style,
            Some("C-TOPO"),
            &AlignmentElementLabelGroup::new(AlignmentElementLabelKind::Curve, arc, 0.25),
        )
        .unwrap();
        let back = roundtrip(&doc, "elem");
        let e = entity(&back, t);
        assert_eq!(e.dxf_name, "AECC_ALIGNMENT_TANGENT_LABEL");
        assert_eq!(e.cpp_class_name, "AeccDbAlignmentTangentLabel");
        assert_eq!(e.decode().strings[0], "AeccImpAlignmentTangentLabel");
        assert_eq!(e.label_element_labels(), vec![crate::classes::aec::civil::AlignmentElementLabel { index: line, ratio: 0.5 }]);
        let record = e.label_group_record().expect("the record decodes");
        assert_eq!(record.settings.words, (71, 1));
        assert_eq!(record.residual_bits, 135);
        assert_eq!(record.residual, AlignmentElementLabelKind::Tangent.default_run().bytes);
        let rs = refs(&e);
        assert_eq!(rs.len(), 5);
        assert_eq!(rs[0], (0, 4));
        assert_eq!(rs[1], (0, 4));
        assert_eq!(rs[2], (al.value(), 4));
        assert_eq!(rs[3], (style.value(), 5));
        assert_eq!(rs[4], (al.value(), 5));
        let e2 = entity(&back, c);
        assert_eq!(e2.dxf_name, "AECC_ALIGNMENT_CURVE_LABEL");
        assert_eq!(e2.decode().strings[0], "AeccImpAlignmentCurveLabel");
        assert_eq!(e2.label_element_labels(), vec![crate::classes::aec::civil::AlignmentElementLabel { index: arc, ratio: 0.25 }]);
        assert_eq!(e2.label_group_record().expect("decodes").residual, AlignmentElementLabelKind::Curve.default_run().bytes);
        let common = match back.get_entity(c) {
            Some(crate::entities::EntityType::Extended(e)) => e.common.clone(),
            _ => panic!("missing"),
        };
        assert_eq!(common.layer, "C-TOPO");
    }

    /// The writer refuses out-of-form input: a ratio off [0, 1], an
    /// element the alignment does not hold, a kind that does not match
    /// the element's, an unknown layer, a non-alignment and an over-long
    /// class run.
    #[test]
    fn the_element_label_writer_refuses_out_of_form_input() {
        let mut doc = drawing();
        let al = crate::classes::aec::civil::add_alignment_with_curves(
            &mut doc,
            "AL-R",
            &[Vector2::new(0.0, 0.0), Vector2::new(100.0, 0.0), Vector2::new(200.0, 60.0)],
            &[crate::classes::aec::civil::VertexCurve::Arc(80.0)],
            None,
        )
        .unwrap();
        let style = crate::classes::aec::civil::add_point_label_style(&mut doc, "ELEMENT LABEL", |_| {}).unwrap();
        let elements = entity(&doc, al).alignment_elements().unwrap();
        let line = elements.iter().find(|e| e.kind.is_line()).unwrap().id as i32;
        let arc = elements.iter().find(|e| e.kind.is_arc()).unwrap().id as i32;
        // A ratio that is not a fraction of the element.
        add_alignment_element_label(&mut doc, al, style, None, &AlignmentElementLabelGroup::new(AlignmentElementLabelKind::Tangent, line, 1.5)).unwrap_err();
        add_alignment_element_label(&mut doc, al, style, None, &AlignmentElementLabelGroup::new(AlignmentElementLabelKind::Tangent, line, f64::NAN)).unwrap_err();
        // An element the alignment does not hold.
        add_alignment_element_label(&mut doc, al, style, None, &AlignmentElementLabelGroup::new(AlignmentElementLabelKind::Tangent, 99, 0.5)).unwrap_err();
        // A tangent label on an arc element, a curve label on a line.
        add_alignment_element_label(&mut doc, al, style, None, &AlignmentElementLabelGroup::new(AlignmentElementLabelKind::Tangent, arc, 0.5)).unwrap_err();
        add_alignment_element_label(&mut doc, al, style, None, &AlignmentElementLabelGroup::new(AlignmentElementLabelKind::Curve, line, 0.5)).unwrap_err();
        // An unknown layer, and a non-alignment as the parent.
        add_alignment_element_label(&mut doc, al, style, Some("NO-SUCH"), &AlignmentElementLabelGroup::new(AlignmentElementLabelKind::Tangent, line, 0.5)).unwrap_err();
        add_alignment_element_label(&mut doc, style, style, None, &AlignmentElementLabelGroup::new(AlignmentElementLabelKind::Tangent, line, 0.5)).unwrap_err();
        // A class run wider than its bytes.
        let mut long = AlignmentElementLabelGroup::new(AlignmentElementLabelKind::Tangent, line, 0.5);
        long.carried.run.bits = long.carried.run.bytes.len() * 8 + 1;
        add_alignment_element_label(&mut doc, al, style, None, &long).unwrap_err();
    }

    // ---- the delete writer ----

    /// The drawing's label-group handles, in stored order.
    fn label_groups(doc: &CadDocument) -> Vec<Handle> {
        doc.entities()
            .filter_map(|e| match e {
                crate::entities::EntityType::Extended(x) => match &x.data {
                    crate::entities::ExtendedEntityData::Civil(a) if a.dxf_name.contains("LABEL_GROUP") => Some(x.common.handle),
                    _ => None,
                },
                _ => None,
            })
            .collect()
    }

    /// Removing one of two groups removes only that record: the other
    /// group and the alignment read back unchanged, and the file round
    /// trips (the model space keeps no dangling entry — the 2026-12-12
    /// capture's application form: the group's record alone disappears).
    #[test]
    fn a_removed_group_leaves_nothing_behind() {
        let mut doc = drawing();
        let al = add_alignment(&mut doc, "AL-R", &[Vector2::new(0.0, 0.0), Vector2::new(1400.0, 0.0)], None).unwrap();
        let style = crate::classes::aec::civil::add_point_label_style(&mut doc, "REMOVE LABEL", |_| {}).unwrap();
        let hs = add_alignment_label_group(&mut doc, al, style, None, &align2_station()).unwrap();
        let hp = add_alignment_label_group(&mut doc, al, style, None, &align2_geompoint()).unwrap();
        let (_station_before, point_before) = (entity(&doc, hs), entity(&doc, hp));
        remove_alignment_label_group(&mut doc, hs).unwrap();
        assert!(doc.get_entity(hs).is_none());
        let back = roundtrip(&doc, "remove");
        assert!(back.get_entity(hs).is_none(), "the removed group must be gone from the file");
        // The sibling group and the alignment read back as they were.
        assert_eq!(entity(&back, hp), point_before);
        assert_eq!(entity(&back, al).label_stations(), entity(&doc, al).label_stations());
        assert_eq!(label_groups(&back), vec![hp]);
        // Every other record the file holds survives the removal.
        assert_eq!(back.entities().count(), doc.entities().count());
    }

    /// The delete writer refuses by name: a handle that is not a civil
    /// record, a record of another class, a record this crate does not
    /// read, and a record that does not re-encode bit for bit.
    #[test]
    fn the_delete_writer_refuses_by_name() {
        let mut doc = drawing();
        let al = add_alignment(&mut doc, "AL-R2", &[Vector2::new(0.0, 0.0), Vector2::new(1400.0, 0.0)], None).unwrap();
        let style = crate::classes::aec::civil::add_point_label_style(&mut doc, "REMOVE LABEL 2", |_| {}).unwrap();
        let h = add_alignment_label_group(&mut doc, al, style, None, &align2_station()).unwrap();
        // Not a civil record, and a record of another class.
        assert!(matches!(remove_alignment_label_group(&mut doc, Handle::new(0xDEAD)), Err(_)));
        assert!(matches!(remove_alignment_label_group(&mut doc, al), Err(_)));
        // A record that is not one this crate reads.
        let common = match doc.get_entity(h) {
            Some(crate::entities::EntityType::Extended(x)) => x.common.clone(),
            _ => panic!("missing"),
        };
        put_entity(&mut doc, "AECC_ALIGNMENT_STATION_LABEL_GROUP", common, |w| {
            w.write_bit_long(0x1234_5678);
        }, Body { refs: vec![], strings: vec![] }).unwrap();
        assert!(matches!(remove_alignment_label_group(&mut doc, h), Err(_)));
        // A record that does not re-encode bit for bit (a corrupted
        // class body bit).
        let h2 = add_alignment_label_group(&mut doc, al, style, None, &align2_geompoint()).unwrap();
        let (_, start, _) = entity(&doc, h2).label_group_record_at().unwrap();
        let bit = start + 300;
        let mut raw = entity(&doc, h2).raw_dwg_data.clone().unwrap();
        raw[bit / 8] ^= 1 << (7 - bit % 8);
        match doc.get_entity_mut(h2) {
            Some(crate::entities::EntityType::Extended(x)) => match &mut x.data {
                crate::entities::ExtendedEntityData::Civil(a) => a.raw_dwg_data = Some(raw),
                _ => panic!("not arch"),
            },
            _ => panic!("missing"),
        }
        assert!(matches!(remove_alignment_label_group(&mut doc, h2), Err(_)));
    }

    /// The captured application records (the LABELCRUD_CAP_DIR stages:
    /// A_A0's alignment station group 0x4130 and its three edited forms)
    /// decode and re-encode bit for bit; the removal leaves exactly the
    /// application's after-record; the drag and the text override equal
    /// the application's edited records field for field. Skipped without
    /// the captures.
    #[test]
    fn captured_application_records_remove_and_edit_like_the_application() {
        let Some(dir) = std::env::var_os("LABELCRUD_CAP_DIR").map(std::path::PathBuf::from) else { return };
        let open = |name: &str| DwgReader::from_file(dir.join(name)).unwrap().read().unwrap();
        let group = |doc: &CadDocument, handle: u64| {
            doc.entities()
                .find_map(|e| match e {
                    crate::entities::EntityType::Extended(x) if x.common.handle.value() == handle => match &x.data {
                        crate::entities::ExtendedEntityData::Civil(a) => Some(a.clone()),
                        _ => None,
                    },
                    _ => None,
                })
                .unwrap()
        };
        // (1) every captured stage's records decode and re-encode bit for
        // bit, and the removal of group 0x4130 reproduces the
        // application's after-record: the group gone, every other record
        // of the file equal, and the file's own entity set equal.
        for name in ["A_A0.dwg", "A_A1.dwg", "A_A2.dwg", "A_A3.dwg"] {
            let doc = open(name);
            for h in [0x4130u64, 0x4133, 0x424B, 0x424C] {
                let Some(a) = doc.entities().find_map(|e| match e {
                    crate::entities::EntityType::Extended(x) if x.common.handle.value() == h => match &x.data {
                        crate::entities::ExtendedEntityData::Civil(a) => Some(a.clone()),
                        _ => None,
                    },
                    _ => None,
                }) else {
                    continue;
                };
                let (record, start, end) = a.label_group_record_at().unwrap_or_else(|| panic!("{name} {h:#x} does not decode"));
                let data = a.raw_dwg_data.clone().unwrap();
                assert!(
                    (0..end - start).all(|i| (record.encoded()[i / 8] >> (7 - i % 8)) & 1 == (data[(start + i) / 8] >> (7 - (start + i) % 8)) & 1),
                    "{name} {h:#x} does not re-encode bit for bit"
                );
            }
        }
        let mut doc = open("A_A0.dwg");
        let hs = doc
            .entities()
            .find_map(|e| match e {
                crate::entities::EntityType::Extended(x) if x.common.handle.value() == 0x4130 => Some(x.common.handle),
                _ => None,
            })
            .unwrap();
        remove_alignment_label_group(&mut doc, hs).unwrap();
        let after = open("A_A1.dwg");
        assert_eq!(label_groups(&doc), label_groups(&after), "the removal's record set");
        assert_eq!(doc.entities().count(), after.entities().count(), "the removal leaves the file's entity set");
        // (2) the drag and the text override: the update writer's
        // one-edit records equal the application's — every decoded field.
        let pre_record = group(&open("A_A0.dwg"), 0x4130);
        let (pre, _, _) = pre_record.label_group_record_at().unwrap();
        for (stage, overrides) in [
            (
                "A_A2.dwg",
                vec![vec![vec![LabelOverrideProperty { id: 0x02, set: 0x0CC0, value: LabelOverrideValue::Point([12.299999999988358, -4.5, 0.0]) }]]],
            ),
            (
                "A_A3.dwg",
                vec![vec![vec![
                    LabelOverrideProperty { id: 0x2C, set: 0x0CC0, value: LabelOverrideValue::Text("ZZCR\0".to_owned()) },
                    LabelOverrideProperty { id: 0x2A, set: 0x0CC0, value: LabelOverrideValue::Byte(1) },
                ]]],
            ),
        ] {
            let mut doc = open("A_A0.dwg");
            let h = doc
                .entities()
                .find_map(|e| match e {
                    crate::entities::EntityType::Extended(x) if x.common.handle.value() == 0x4130 => Some(x.common.handle),
                    _ => None,
                })
                .unwrap();
            let mut u = update_of(&pre, AlignmentLabelGroupKind::Station, (7, 0.0, 0.0), Some(20.0), &[]);
            u.labels[0].overrides = overrides;
            set_alignment_label_group(&mut doc, h, &u).unwrap();
            let got = group(&doc, 0x4130);
            let want = group(&open(stage), 0x4130);
            assert_eq!(got.label_group_record_at().unwrap().0, want.label_group_record_at().unwrap().0, "{stage}: the edit's record");
        }
    }
}
