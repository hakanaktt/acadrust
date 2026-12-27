//! The create writer for the surface contour label group —
//! `AECC_SURFACE_CONTOUR_LABEL_GROUP` (class `AeccDbSurfaceContourLabeling`).
//!
//! The application's create (Civil 3D 2027, the `LN_cv41_*` capture of the
//! contour lane) adds a label group beside the surface's own owner: a record
//! of the shared label-group grammar ([`crate::classes::aec::civil::
//! LabelGroupRecord`]) whose class run — the bits between the settings' end
//! and the closing bit, which this crate does not map — holds the contour
//! run (three flag bits, a start and an end value, the run's points, the
//! `11` terminator and two tail bits), and whose reference list names the
//! drawing (two null soft pointers), the surface (soft), a null hard
//! pointer, one hard pointer per label and the three label styles (hard),
//! all in the stream's absolute form.
//!
//! Every byte's source is one of three things. A class constant, with its
//! evidence the application's own created records (`0x742D`..`0x7454` of
//! `P1` and `P2`'s `0x742D` — the tag `0b010010`, the 16 zero guid bytes,
//! the `0xFFFFFF` word, the `0x10025F04` class word, the open record's
//! `false` close, the class texts `AeccImpSurfaceContourLabeling` and three
//! empties, the `4:0 4:0` leading soft pointers, the leading `5:0`, the
//! `11` run terminator and the run tail's second bit). A document value,
//! as the document holds it: the owner is the surface's own owner (the
//! created records sit under `0x1F`, the surface `0x72AF`'s owner — not
//! under the surface), and the per-label self slots name the create's own
//! assigned handle. An input field: the labels and the settings (the
//! reader's own public types), the run's flags, start, end and points, the
//! run tail's minor-label visibility bit, the three style handles in stream
//! order, the header form, the layer and the per-label reference slots.
//!
//! The per-label slots are inputs because no rule derives them: the
//! application's `0x742D` carries its fourteen slots naming the created
//! group itself while `0x742E` — fourteen labels of the same grammar, the
//! same settings, a byte-equal graphic block — carries fourteen nulls, and
//! the captured originals split both ways under the same run shape
//! (`0x73DC`..`0x73E1` self, `0x73E2`/`0x73E3` null). A slot is either the
//! group's own handle or zero; nothing else is recorded.
//!
//! The layer is an input because neither candidate document value holds:
//! the recorded creates carry `C-TOPO-TEXT` while their surface
//! (`0x72AF`) sits on `C-TOPO` and the drawings' current layer is `0`.
//!
//! The graphic-image block the application's records carry is not written:
//! its rectangle is the contour lines' own geometry and A's form adds a
//! second region of the same kind — bytes the record's fields do not
//! carry, so the create leaves the block out (a byte without a source is
//! not written).
//!
//! Refused, by name: a surface that is not an `AECC_TIN_SURFACE` (the only
//! recorded create surface); a layer that does not exist; a run with no
//! points or more than the one-byte form holds; run flags out of the
//! three-bit form; a header form out of the three-bit form; a per-label
//! slot count that does not match the label count; a label count beyond
//! the one-byte form.

use super::super::labels::{LabelGroupLabel, LabelGroupRecord, LabelGroupSettings};
use super::support::*;
use crate::entities::EntityCommon;
use crate::error::DxfError;
use crate::io::dwg::dwg_stream_writers::DwgMergedWriter;
use crate::io::dwg::DwgVersion;
use crate::types::{DxfVersion, Handle};
use crate::CadDocument;

/// The created record's 6-bit class tag (`0b010010` in every corpus
/// record, created or original).
const TAG: u8 = 0b010010;
/// The created record's 16 guid bytes (zero in all 208 corpus records).
const GUID: [u8; 16] = [0; 16];
/// The created record's word between the `0x04BE0000` word and the
/// trailing 3 bits (`0xFFFFFF` in all 208 corpus records).
const WORD: u32 = 0x00FF_FFFF;
/// The created record's class word (`0x10025F04` in all 208 corpus
/// records).
const CLASS_WORD: u32 = 0x1002_5F04;
/// The created record's class texts (`AeccImpSurfaceContourLabeling` and
/// three empties in every record the capture carries).
const CLASS_TEXTS: [&str; 4] = ["AeccImpSurfaceContourLabeling", "", "", ""];
/// The created record's close bit (`false` — the record stays open for its
/// owner's handle stream; all 208 corpus records).
const CLOSE: bool = false;

/// The create's inputs: one whole surface contour label group, as the
/// application's own created records hold their fields.
#[derive(Debug, Clone, PartialEq)]
pub struct SurfaceContourLabelGroup {
    /// The surface the group labels — the reference list's third slot
    /// (soft pointer) and the owner's fellow tenant.
    pub surface: Handle,
    /// The labels, in the record's stored order (the reader's own type).
    pub labels: Vec<LabelGroupLabel>,
    /// The settings section (the reader's own type).
    pub settings: LabelGroupSettings,
    /// The run's three flag bits (`0b111` in every recorded create).
    pub run_flags: u8,
    /// The run's start value (`0.0` in every recorded create).
    pub run_start: f64,
    /// The run's end value (`0.0` in every recorded create).
    pub run_end: f64,
    /// The run's points `(x, y, z)`, in stream order — the group's
    /// bounding corners for the whole-surface form (`0x742D`), the two
    /// segment endpoints at the contour elevation for an interval group
    /// (`0x742F`..`0x7454`).
    pub run_points: Vec<[f64; 3]>,
    /// The run tail's first bit — the minor labels' visibility (`0x742D`
    /// flips it in the restyle capture: `1` in `P1`, `0` in `P2`).
    pub minor_labels_visible: bool,
    /// The three label-style handles, in stream order (hard pointers).
    pub styles: [Handle; 3],
    /// The per-label hard-pointer slots, one per label: `true` names the
    /// created group's own handle (the application's self form —
    /// `0x742D`'s fourteen), `false` the absolute-zero slot (`0x742E`'s
    /// fourteen, every interval group's one).
    pub label_self_refs: Vec<bool>,
    /// The header's trailing 3 bits (`0b010` in every created record).
    pub bits: u8,
    /// The header's optional form byte (`None` in every created record —
    /// the capture's `0b001`-form records are originals only).
    pub form_byte: Option<u8>,
    /// The layer the group sits on (`C-TOPO-TEXT` in the recorded
    /// creates — neither the surface's layer nor the drawing's current
    /// layer, so it is named here).
    pub layer: String,
}

/// The class run, built from the inputs with the crate's own bit writers
/// (whose forms the corpus sweep proves equal to the application's: the
/// one-byte BL form for the point count, the compact BD form for `0.0`).
/// Returns the run's bytes and its exact bit count — the record's
/// `residual` and `residual_bits`.
fn run_bits(group: &SurfaceContourLabelGroup) -> Result<(Vec<u8>, usize), DxfError> {
    if group.run_points.is_empty() {
        return Err(invalid(
            "the surface contour label group's run has no points",
        ));
    }
    if group.run_points.len() > 255 {
        return Err(invalid(
            "the surface contour label group's run is longer than the one-byte form",
        ));
    }
    let mut w = DwgMergedWriter::new(DwgVersion::AC24, DxfVersion::AC1032);
    w.write_bit(group.run_flags & 0b100 != 0);
    w.write_bit(group.run_flags & 0b010 != 0);
    w.write_bit(group.run_flags & 0b001 != 0);
    w.write_bit_double(group.run_start);
    w.write_bit_double(group.run_end);
    bl_byte(&mut w, group.run_points.len() as u8);
    for p in &group.run_points {
        w.write_bit_double(p[0]);
        w.write_bit_double(p[1]);
        w.write_bit_double(p[2]);
    }
    w.write_bit(true);
    w.write_bit(true);
    w.write_bit(group.minor_labels_visible);
    w.write_bit(true);
    let bits = w.main().position_in_bits() as usize;
    Ok((w.main().to_bytes_snapshot(), bits))
}

/// The surface's name and owner, as the document holds them.
fn surface_of(doc: &CadDocument, surface: Handle) -> Result<(String, Handle), DxfError> {
    match doc.get_entity(surface) {
        Some(crate::entities::EntityType::Extended(e)) => match &e.data {
            crate::entities::ExtendedEntityData::Civil(a) => {
                Ok((a.dxf_name.clone(), e.common.owner_handle))
            }
            _ => Err(invalid(
                "the surface contour label group's surface is not a civil entity",
            )),
        },
        _ => Err(invalid(
            "the surface contour label group's surface does not exist",
        )),
    }
}

/// Creates the surface contour label group: qualifies the inputs, builds
/// the record (every byte from a class constant, a document value or an
/// input field) and stores it beside the surface's owner. Returns the
/// created group's handle.
pub fn add_surface_contour_label_group(
    doc: &mut CadDocument,
    group: &SurfaceContourLabelGroup,
) -> Result<Handle, DxfError> {
    if group.run_flags > 0b111 {
        return Err(invalid(
            "the surface contour label group's run flags are out of the three-bit form",
        ));
    }
    if group.bits > 0b111 {
        return Err(invalid(
            "the surface contour label group's header form is out of the three-bit form",
        ));
    }
    if group.label_self_refs.len() != group.labels.len() {
        return Err(invalid(
            "the surface contour label group's per-label reference slots do not match its labels",
        ));
    }
    if group.labels.len() > 255 {
        return Err(invalid(
            "the surface contour label group's label count is beyond the one-byte form",
        ));
    }
    let (dxf, owner) = surface_of(doc, group.surface)?;
    if crate::classes::aec::civil::kind_of(&dxf) != Some(crate::classes::aec::civil::CivilKind::TinSurface) {
        return Err(invalid(
            "the surface contour label group's surface is not an AECC_TIN_SURFACE — the only recorded create surface",
        ));
    }
    let layer_handle = doc
        .layers
        .get(&group.layer)
        .map(|l| l.handle)
        .ok_or_else(|| invalid("the surface contour label group's layer does not exist"))?;
    let (residual, residual_bits) = run_bits(group)?;
    let handle = doc.allocate_handle();
    let mut refs = vec![
        soft_pointer(0),
        soft_pointer(0),
        soft_pointer(group.surface.value()),
        hard_pointer(0),
    ];
    for self_ref in &group.label_self_refs {
        refs.push(hard_pointer(if *self_ref { handle.value() } else { 0 }));
    }
    for style in &group.styles {
        refs.push(hard_pointer(style.value()));
    }
    let record = LabelGroupRecord {
        tag: TAG,
        tag_bits: None,
        guid: GUID,
        word: WORD,
        bits: group.bits,
        form_byte: group.form_byte,
        class_word: CLASS_WORD,
        labels: group.labels.clone(),
        settings: group.settings.clone(),
        residual,
        residual_bits,
        close: CLOSE,
    };
    let common = EntityCommon {
        handle,
        owner_handle: owner,
        layer: group.layer.clone(),
        layer_handle: Some(layer_handle),
        ..EntityCommon::default()
    };
    put_entity(
        doc,
        "AECC_SURFACE_CONTOUR_LABEL_GROUP",
        common,
        |w| super::super::labels::write_record(w, &record),
        Body {
            refs,
            strings: CLASS_TEXTS.iter().map(|s| s.to_string()).collect(),
        },
    )?;
    Ok(handle)
}
