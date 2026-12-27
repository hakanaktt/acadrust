//! The surface style's watershed label-style reference — the
//! application's assignment and switch of
//! `SurfaceWatershedStyle.LabelStyleId` on a surface style
//! (`AECC_SURFACE_STYLE`).
//!
//! The observed application form (the 2026-12-14 five-stage `watershed`
//! round, mcpwshed, read under `WSHED_CAP_DIR`; no captured byte ships
//! in the tree): the reference is a settings key of the surface style
//! itself (`0x0F00B44D`, type `0x0F`), not a field of a separate
//! watershed object — no class with `WATERSHED` in its name exists in
//! any stage's object map, and the watershed label styles
//! ("Watershed B1", "Watershed B2") are records of the existing
//! `AECC_LABEL_COLLECTOR_STYLE` class under the surface styles' label
//! collection. Assignment (stage P1) and switch (P2) change that one
//! key's reference alone; the plan display toggle (P3) and the no-op
//! save (P4) leave it in place — the application re-orders the record's
//! key list and re-stamps its time keys on every save, which is churn
//! this writer does not claim: it replays the record's class body bit
//! for bit and rewrites only the one reference slot.
//!
//! The record must qualify before anything is written
//! (all-or-nothing): a surface style the crate reads by dxf name, with
//! a main stream, whose keys read as a style and whose key list carries
//! `0x0F00B44D` among the keys that take a reference.

use super::support::{fields_of, invalid, object, refs_of, rewrite_object, Body};
use crate::classes::aec::civil::WATERSHED_LABEL_STYLE_KEY;
use crate::error::DxfError;
use crate::types::Handle;
use crate::CadDocument;

/// Assigns the label style `label_style` as the watershed label style of
/// the surface style `surface_style`, or unassigns it (`label_style`
/// handle 0) — the application's `SurfaceWatershedStyle.LabelStyleId`
/// write. The record's class body, other references and texts carry.
///
/// Refused, by name: a `surface_style` that is not a surface style this
/// crate reads, or one whose key list does not carry the watershed key;
/// a `label_style` that is neither 0 nor a label style
/// (`AECC_LABEL_COLLECTOR_STYLE`) this crate reads.
pub fn set_surface_watershed_label_style(doc: &mut CadDocument, surface_style: Handle, label_style: Handle) -> Result<(), DxfError> {
    let bad_style = || invalid("not a surface style whose watershed key this crate reads");
    let a = object(doc, surface_style).filter(|a| a.dxf_name == "AECC_SURFACE_STYLE").ok_or_else(bad_style)?;
    if label_style.value() != 0 {
        let target = object(doc, label_style).filter(|a| a.dxf_name == "AECC_LABEL_COLLECTOR_STYLE").ok_or_else(|| invalid("not a label style this crate reads"))?;
        if target.label_style_name().is_none() {
            return Err(invalid("not a named label style this crate reads"));
        }
    }
    let (data, start, end) = a.main_stream().ok_or_else(bad_style)?;
    let (preceding, keys) = crate::classes::aec::civil::style::style_keys(data, start, end).ok_or_else(bad_style)?;
    let position = keys
        .iter()
        .filter(|(key, _)| crate::classes::aec::civil::alignment::KeyValue::has_reference(*key))
        .position(|(key, _)| *key == WATERSHED_LABEL_STYLE_KEY)
        .ok_or_else(|| invalid("the surface style's keys do not carry the watershed label-style key"))?;
    let mut refs = refs_of(a).ok_or_else(bad_style)?;
    let slot = refs.get_mut(preceding + position).ok_or_else(bad_style)?;
    // The reference keeps the form the record used; only its value moves.
    slot.1 = label_style.value();
    let strings = a.decode().strings;
    let (_, fstart, fend) = fields_of(a).ok_or_else(bad_style)?;
    let fields: Vec<bool> = (fstart..fend).map(|p| data[p / 8] >> (7 - p % 8) & 1 == 1).collect();
    rewrite_object(doc, surface_style, |w| fields.iter().for_each(|b| w.write_bit(*b)), Body { refs, strings })
}
