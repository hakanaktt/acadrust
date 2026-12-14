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

use super::support::*;
use crate::classes::civil::surface_labels::SurfaceLabelKind;
use crate::classes::civil::surface_labels::ANCHOR_KEY;
use crate::classes::civil::{LabelGroupLabel, LabelGroupRecord, LabelGroupSettings, LabelNode, SurfaceLabel};
use crate::entities::EntityCommon;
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
