//! The surface labels, written by their fields.
//!
//! Each writer writes the record the
//! [`surface_labels.rs`](super::super::surface_labels) reader reads:
//! the shared label grammar's header with the label's 16 residual
//! bytes, the one label over the anchor-point key, the settings with
//! the kind's one reference key, the class's own run and the
//! `B, BS 0x04BE` close. The surface the label sits on, its label
//! style and — a spot elevation label — the drawing's roadway marker
//! style are the entity's references:
//!
//! ```text
//! slope:          soft 0, soft 0, the surface (soft), the style
//!                 (hard), the surface (hard)
//! spot elevation: soft 0, soft 0, the surface (soft), the style
//!                 (hard), the surface (hard), soft 0, hard 0, the
//!                 roadway marker style (hard)
//! ```
//!
//! The computed values the labels show (the slope, the elevation) are
//! not stored — the application computes both from the surface at the
//! anchor when it draws the label — so a writer has no value field to
//! refuse there. A label the reader refuses is not writable: the
//! typed fields cannot hold a second or nested label, a key beyond the
//! anchor key, or a settings key block beyond the kind's one
//! reference key, and the writer leaves such a label as a gap.

use super::label_group_edit::reencodes;
use super::support::*;
use crate::classes::civil::surface_labels::SurfaceLabelKind;
use crate::classes::civil::surface_labels::ANCHOR_KEY;
use crate::classes::civil::{LabelGroupLabel, LabelGroupRecord, LabelGroupSettings, LabelNode, SurfaceLabel, TinSurface};
use crate::entities::{EntityCommon, EntityType, ExtendedEntityData};
use crate::error::DxfError;
use crate::io::dwg::dwg_stream_writers::merged_writer::DwgMergedWriter;
use crate::types::Handle;
use crate::CadDocument;

/// The dxf name and record texts of the two classes: the entity's dxf
/// name, its class text (`AeccImp*Label`) and the three empty texts
/// that follow it (the capture's records' form).
fn class_of(kind: SurfaceLabelKind) -> (&'static str, &'static str, usize) {
    match kind {
        SurfaceLabelKind::Slope => ("AECC_SURFACE_SLOPE_LABEL", "AeccImpSurfaceSlopeLabel", 3),
        SurfaceLabelKind::SpotElevation => ("AECC_SURFACE_ELEVATION_LABEL", "AeccImpSurfaceElevLabel", 3),
    }
}

/// Writes a surface label of `kind` anchored at `label.anchor` on
/// `surface` (the `AECC_TIN_SURFACE` the label reads), with `style`
/// (the label's label style, the record's hard reference) and — a spot
/// elevation label — `marker` (the drawing's roadway marker style, the
/// record's last hard reference), on `layer` (the drawing's default
/// when `None`).
///
/// Refused, by name: a `surface` that is not the class's own entity
/// class (the capture proves the TIN surface only — a grid surface's
/// records are not captured), a `style` that is not a label style
/// collector, a spot elevation label without its roadway marker style,
/// a marker on a slope label (the slope record's reference stream has
/// no marker slot), a style key that is not the kind's own reference
/// key (the reader reads the kind's one key only), a non-finite anchor
/// or settings double, and a class run that is not in the reader's own
/// byte form (a length other than `run_bits.div_ceil(8)` bytes, or
/// padding bits in the last byte — a run the reader would read back as
/// different bytes).
fn add(
    doc: &mut CadDocument,
    kind: SurfaceLabelKind,
    surface: Handle,
    style: Handle,
    marker: Option<Handle>,
    layer: Option<&str>,
    label: &SurfaceLabel,
) -> Result<Handle, DxfError> {
    if label.kind != kind {
        return Err(invalid("the label's kind is not the writer's class"));
    }
    let is_surface = matches!(doc.get_entity(surface), Some(crate::entities::EntityType::Extended(e)) if matches!(&e.data, crate::entities::ExtendedEntityData::Arch(a) if a.dxf_name == "AECC_TIN_SURFACE"));
    if !is_surface {
        return Err(invalid("the label's surface is not an AECC_TIN_SURFACE (the captured form; a grid surface's records are not captured)"));
    }
    if !object(doc, style).is_some_and(|o| o.dxf_name == "AECC_LABEL_COLLECTOR_STYLE") {
        return Err(invalid("the label's style is not a label style collector"));
    }
    if kind == SurfaceLabelKind::SpotElevation {
        let ok = marker.is_some_and(|m| object(doc, m).is_some_and(|o| o.dxf_name == "AECC_ROADWAYMARKER_STYLE"));
        if !ok {
            return Err(invalid("a spot elevation label needs its roadway marker style"));
        }
    }
    if kind == SurfaceLabelKind::Slope && marker.is_some() {
        return Err(invalid("the slope record's reference stream has no marker slot"));
    }
    if label.style_key != kind.style_key() {
        return Err(invalid("the settings' key is not the kind's own reference key"));
    }
    if !label.anchor.iter().all(|v| v.is_finite()) || label.doubles.iter().any(|d| !d.is_finite()) {
        return Err(invalid("the anchor or a settings double is not finite"));
    }
    let bytes = label.run_bits.div_ceil(8);
    if label.run.len() != bytes {
        return Err(invalid(
            "the class run's bytes are not the reader's form (run.len() != run_bits.div_ceil(8))",
        ));
    }
    if let (Some(last), rem) = (label.run.last(), label.run_bits % 8) {
        if rem > 0 && last & ((1u8 << (8 - rem)) - 1) != 0 {
            return Err(invalid("the class run's last byte carries bits past run_bits"));
        }
    }
    let layer = layer.unwrap_or("0");
    let layer_handle = doc
        .layers
        .get(layer)
        .map(|l| l.handle)
        .ok_or_else(|| invalid("layer does not exist"))?;
    let owner = doc.header.model_space_block_handle;
    let common = EntityCommon {
        handle: doc.allocate_handle(),
        owner_handle: owner,
        layer: layer.into(),
        layer_handle: Some(layer_handle),
        ..EntityCommon::default()
    };
    let mut refs = vec![
        soft_pointer(0),
        soft_pointer(0),
        soft_pointer(surface.value()),
        hard_pointer(style.value()),
        hard_pointer(surface.value()),
    ];
    if let Some(marker) = marker {
        refs.push(soft_pointer(0));
        refs.push(hard_pointer(0));
        refs.push(hard_pointer(marker.value()));
    }
    let (dxf, class_text, empties) = class_of(kind);
    let strings: Vec<String> = std::iter::once(class_text.to_string())
        .chain(std::iter::repeat_n(String::new(), empties))
        .collect();
    let handle = common.handle;
    put_entity(doc, dxf, common, |w| put_record(w, label), Body { refs, strings })?;
    Ok(handle)
}

/// Writes a surface slope label anchored at `label.anchor` on
/// `surface` with `style` (the label's label style, the record's hard
/// reference), on `layer` (the drawing's default when `None`). See
/// [`add`] for the refusals.
pub fn add_surface_slope_label(
    doc: &mut CadDocument,
    surface: Handle,
    style: Handle,
    layer: Option<&str>,
    label: &SurfaceLabel,
) -> Result<Handle, DxfError> {
    add(doc, SurfaceLabelKind::Slope, surface, style, None, layer, label)
}

/// Writes a surface spot elevation label anchored at `label.anchor` on
/// `surface` with `style` (the label's label style, the record's hard
/// reference) and `marker` (the drawing's roadway marker style, the
/// record's last hard reference), on `layer` (the drawing's default
/// when `None`). See [`add`] for the refusals.
pub fn add_spot_elevation_label(
    doc: &mut CadDocument,
    surface: Handle,
    style: Handle,
    marker: Handle,
    layer: Option<&str>,
    label: &SurfaceLabel,
) -> Result<Handle, DxfError> {
    add(doc, SurfaceLabelKind::SpotElevation, surface, style, Some(marker), layer, label)
}

/// The record's body, by the typed label's fields.
fn put_record(w: &mut DwgMergedWriter, label: &SurfaceLabel) {
    let record = LabelGroupRecord {
        tag: 0b01_0010,
        tag_bits: None,
        guid: label.guid,
        word: 0x00FF_FFFF,
        bits: 0b010,
        form_byte: None,
        class_word: 0x1002_5F04,
        labels: vec![LabelGroupLabel {
            node: LabelNode {
                keys: vec![(ANCHOR_KEY, crate::classes::civil::KeyValue::Point(label.anchor))],
                head: (0, 1, 1),
                ids: vec![ANCHOR_KEY],
                nested: Vec::new(),
            },
            overrides: label.overrides.clone(),
        }],
        settings: LabelGroupSettings {
            keys: vec![(label.style_key, crate::classes::civil::KeyValue::None)],
            words: label.words,
            doubles: label.doubles,
            stagger: label.stagger,
        },
        residual: label.run.clone(),
        residual_bits: label.run_bits,
        close: false,
    };
    crate::classes::civil::labels::write_record(w, &record);
}

/// The record's class run: the anchor as BD full doubles — x, y and the
/// surface elevation at the anchor — then the run's carried trailing
/// bit (the application's save writes the elevation at the anchor into
/// the run: the move capture's runs decode `166.60290852093993408` and,
/// after the move, `170.04293691318900983`, both the crate's own TIN
/// interpolation at the anchor to the bit). `None` when the run is not
/// in that form (the three BDs are not full doubles, or the run does
/// not hold 198 bits plus at least the trailing bit) or its x, y are
/// not `anchor`'s.
fn run_anchor_z(run: &[u8], run_bits: usize) -> Option<([f64; 2], f64)> {
    if run_bits < 199 {
        return None;
    }
    let bit = |i: usize| (run[i / 8] >> (7 - i % 8)) & 1;
    let full_double = |at: usize| -> Option<f64> {
        if bit(at) != 0 || bit(at + 1) != 0 {
            return None;
        }
        let mut le = [0u8; 8];
        for (k, byte) in le.iter_mut().enumerate() {
            for j in 0..8 {
                *byte |= bit(at + 2 + k * 8 + j) << (7 - j);
            }
        }
        Some(f64::from_le_bytes(le))
    };
    let x = full_double(0)?;
    let y = full_double(66)?;
    let z = full_double(132)?;
    Some(([x, y], z))
}

/// The run's bits with the anchor replaced: BD full doubles x, y, z,
/// then the carried trailing bits (the run's own, never invented).
fn run_with_anchor(run: &[u8], run_bits: usize, anchor: [f64; 2], z: f64) -> Vec<u8> {
    let mut bits = Vec::with_capacity(run_bits);
    let push_double = |value: f64, bits: &mut Vec<u8>| {
        bits.push(0);
        bits.push(0);
        for byte in value.to_le_bytes() {
            for j in 0..8 {
                bits.push((byte >> (7 - j)) & 1);
            }
        }
    };
    push_double(anchor[0], &mut bits);
    push_double(anchor[1], &mut bits);
    push_double(z, &mut bits);
    for i in 198..run_bits {
        bits.push((run[i / 8] >> (7 - i % 8)) & 1);
    }
    let mut out = vec![0u8; run_bits.div_ceil(8)];
    for (i, bit) in bits.iter().enumerate() {
        out[i / 8] |= bit << (7 - i % 8);
    }
    out
}

/// The surface elevation at `anchor`: the plane of the visible TIN
/// triangle that contains the point (the crate's own interpolation; the
/// capture proves it to the bit — see [`run_anchor_z`]). `None` when no
/// visible triangle contains the point (the label would hang off the
/// surface).
fn surface_elevation(surface: &TinSurface, anchor: [f64; 2]) -> Option<f64> {
    for triangle in surface.visible_triangles() {
        let [a, b, c] = triangle.map(|p| (p.x, p.y, p.z));
        let det = (b.1 - c.1) * (a.0 - c.0) + (c.0 - b.0) * (a.1 - c.1);
        if det == 0.0 {
            continue;
        }
        let w0 = ((b.1 - c.1) * (anchor[0] - c.0) + (c.0 - b.0) * (anchor[1] - c.1)) / det;
        let w1 = ((c.1 - a.1) * (anchor[0] - c.0) + (a.0 - c.0) * (anchor[1] - c.1)) / det;
        let w2 = 1.0 - w0 - w1;
        if w0 >= 0.0 && w1 >= 0.0 && w2 >= 0.0 {
            return Some(w0 * a.2 + w1 * b.2 + w2 * c.2);
        }
    }
    None
}

/// Moves an EXISTING surface slope label (`label`) onto `anchor` — the
/// application's `Label.LabelLocation` drag of such a label (Civil 3D
/// 2027, captured 2026-12-13 on the same drawing pair the readers and
/// create writers prove: the label's record rewritten IN PLACE, same
/// handle, same length; the anchor key restated and the class run's
/// stored surface elevation re-derived at the new anchor; the label's
/// rendered graphic-image cache, which the application regenerates on
/// open, is the one part the crate does not reproduce, as with every
/// label writer).
///
/// The record is qualified first (all-or-nothing — nothing is written
/// until the whole record is in hand): it must be a surface label this
/// crate reads, re-encode bit for bit, and its class run must be the
/// recorded anchor form (`[BD x][BD y][BD z]` as full doubles — the
/// anchor and the surface elevation at it — then the carried trailing
/// bit). The new elevation is derived from the surface the record
/// names: the crate's TIN interpolation at `anchor`, which the capture
/// proves to the bit. The record's head, settings, overrides,
/// references and texts carry verbatim.
///
/// Refused, by name: a `label` that is not a civil record; a record of
/// another class (the other label families have their own writers); a
/// record that is not one this crate reads or does not re-encode bit
/// for bit; a class run that is not in the recorded anchor form; a
/// non-finite `anchor`; a surface that is not a TIN surface this crate
/// reads; an `anchor` outside the surface's visible triangles (the
/// application draws the label on the surface; the capture that would
/// settle off-surface moves: an application save of a label dragged
/// past the surface's boundary).
pub fn set_surface_slope_label_position(doc: &mut CadDocument, label: Handle, anchor: [f64; 2]) -> Result<(), DxfError> {
    set_position(doc, SurfaceLabelKind::Slope, label, anchor)
}

/// Moves an EXISTING surface spot elevation label (`label`) onto
/// `anchor`. The record shares the slope label's grammar and class-run
/// form (the capture's spot label decodes the same
/// `[BD x][BD y][BD z][1 bit]` run), so the edit qualifies and reads
/// back the same way; the MOVE itself is read-back-proven, not
/// capture-proven — the captured move is the slope label's (the capture
/// that would settle the spot elevation label's own save form: an
/// application save of a moved spot elevation label). See
/// [`set_surface_slope_label_position`] for the qualification and the
/// refusals.
pub fn set_spot_elevation_label_position(doc: &mut CadDocument, label: Handle, anchor: [f64; 2]) -> Result<(), DxfError> {
    set_position(doc, SurfaceLabelKind::SpotElevation, label, anchor)
}

/// The position edit's one path (see
/// [`set_surface_slope_label_position`]).
fn set_position(doc: &mut CadDocument, kind: SurfaceLabelKind, label: Handle, anchor: [f64; 2]) -> Result<(), DxfError> {
    if !anchor.iter().all(|v| v.is_finite()) {
        return Err(invalid("the new anchor is not finite"));
    }
    let (common, typed, refs, strings, dxf) = {
        let Some(EntityType::Extended(x)) = doc.get_entity(label) else {
            return Err(invalid("the surface label was not found"));
        };
        let ExtendedEntityData::Arch(a) = &x.data else {
            return Err(invalid("the record is not a surface label"));
        };
        if SurfaceLabelKind::of_dxf_name(&a.dxf_name) != Some(kind) {
            return Err(invalid("the record is not a surface label (the other label families have their own writers)"));
        }
        let data = a.raw_dwg_data.clone().unwrap_or_default();
        let Some((record, start, end)) = a.label_group_record_at() else {
            return Err(invalid("the surface label's record is not one this crate reads"));
        };
        if !reencodes(&data, &record, start, end) {
            return Err(invalid("the surface label's record does not re-encode bit for bit"));
        }
        let typed = match kind {
            SurfaceLabelKind::Slope => a.surface_slope_label(),
            SurfaceLabelKind::SpotElevation => a.spot_elevation_label(),
        }
        .ok_or_else(|| invalid("the surface label's record is not one this crate reads"))?;
        (x.common.clone(), typed, a.typed_handles(), a.decode().strings, a.dxf_name.clone())
    };
    // The run's recorded anchor form: the anchor it stores must be the
    // key's own (the two state the same position), so the run's
    // substitution is proven, not guessed.
    let (run_anchor, _z) = run_anchor_z(&typed.run, typed.run_bits)
        .ok_or_else(|| invalid("the class run is not the recorded anchor form ([BD x][BD y][BD z] as full doubles, then the carried trailing bit)"))?;
    if run_anchor != typed.anchor {
        return Err(invalid("the class run's stored anchor is not the record's anchor key"));
    }
    // The surface elevation at the new anchor, derived from the surface
    // the record names (its soft reference).
    let surface_handle = refs
        .get(2)
        .map(|(h, _)| Handle::new(*h))
        .ok_or_else(|| invalid("the record names no surface (its reference stream is shorter than the captured form)"))?;
    let surface = match doc.get_entity(surface_handle) {
        Some(EntityType::Extended(x)) => match &x.data {
            ExtendedEntityData::Arch(a) => a.tin_snapshot(),
            _ => None,
        },
        _ => None,
    };
    let Some(surface) = surface else {
        return Err(invalid("the label's surface is not an AECC_TIN_SURFACE this crate reads"));
    };
    let z = surface_elevation(&surface, anchor)
        .ok_or_else(|| invalid("the new anchor lies outside the surface's visible triangles (the application draws the label on the surface; the capture that would settle off-surface moves: an application save of a label dragged past the surface's boundary)"))?;
    if !z.is_finite() {
        return Err(invalid("the surface elevation at the new anchor is not finite"));
    }
    let mut written = typed.clone();
    written.anchor = anchor;
    written.run = run_with_anchor(&typed.run, typed.run_bits, anchor, z);
    put_entity(doc, &dxf, common, |w| put_record(w, &written), Body { refs: refs.into_iter().map(|(h, tag)| if tag == 5 { hard_pointer(h) } else { soft_pointer(h) }).collect(), strings })?;
    Ok(())
}

/// Removes an EXISTING surface slope label (`label`) from the drawing —
/// the application's deletion of such a label (the label's own `Erase`).
/// The capture (Civil 3D 2027, 2026-12-13: one spot elevation label
/// erased on the drawing pair the readers prove, saved by the
/// application) shows what that leaves in the file: the label's record
/// disappears and NOTHING else changes — no group record, no empty
/// group, no tombstone, and nothing names the label back (the
/// roadway marker style it referenced stands unchanged), so no repair
/// is written and no derived record is removed.
///
/// The record is qualified first (all-or-nothing): it must be a surface
/// label this crate reads and re-encode bit for bit.
///
/// Refused, by name: a `label` that is not a civil record; a record of
/// another class; a record that is not one this crate reads or does not
/// re-encode bit for bit.
pub fn remove_surface_slope_label(doc: &mut CadDocument, label: Handle) -> Result<(), DxfError> {
    remove(doc, SurfaceLabelKind::Slope, label)
}

/// Removes an EXISTING surface spot elevation label (`label`) from the
/// drawing — the captured deletion is exactly this label class's `Erase`
/// (see [`remove_surface_slope_label`]; the capture's erased label is
/// the spot elevation one, and the slope label shares the form: one
/// record, no group, nothing naming it back).
///
/// Refused, by name: as [`remove_surface_slope_label`].
pub fn remove_spot_elevation_label(doc: &mut CadDocument, label: Handle) -> Result<(), DxfError> {
    remove(doc, SurfaceLabelKind::SpotElevation, label)
}

/// The removal's one path (see [`remove_surface_slope_label`]).
fn remove(doc: &mut CadDocument, kind: SurfaceLabelKind, label: Handle) -> Result<(), DxfError> {
    {
        let Some(EntityType::Extended(x)) = doc.get_entity(label) else {
            return Err(invalid("the surface label was not found"));
        };
        let ExtendedEntityData::Arch(a) = &x.data else {
            return Err(invalid("the record is not a surface label"));
        };
        if SurfaceLabelKind::of_dxf_name(&a.dxf_name) != Some(kind) {
            return Err(invalid("the record is not a surface label (the other label families have their own writers)"));
        }
        let data = a.raw_dwg_data.clone().unwrap_or_default();
        let Some((record, start, end)) = a.label_group_record_at() else {
            return Err(invalid("the surface label's record is not one this crate reads"));
        };
        if !reencodes(&data, &record, start, end) {
            return Err(invalid("the surface label's record does not re-encode bit for bit"));
        }
    }
    if doc.remove_entity(label).is_none() {
        return Err(invalid("the surface label was not found"));
    }
    Ok(())
}
