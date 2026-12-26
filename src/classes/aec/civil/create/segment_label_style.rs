//! The segment label's style reassignment — the application's in-place
//! restyle of an EXISTING segment label record (`AECC_PARCEL_SEGMENT_LABEL`
//! or `AECC_GENERAL_SEGMENT_LABEL`): setting the label's line label style
//! (`Label.LineLabelStyleId = …`), the one operation of the four label
//! edits (drag, text override, style reassignment, delete) the sibling
//! writers ([`super::segment_label_edit`]) do not cover.
//!
//! # The captured form
//!
//! One typed edit on a fresh scratch copy of a crate-created label
//! (Civil 3D 2027, 2026-12-13, the label `0x5422`
//! `add_parcel_segment_label` had written onto a Labels-Parcels copy,
//! saved by the application): setting `LineLabelStyleId` rewrites the
//! record's reference slot **8** — the slot the crate's reader surfaces
//! as the label's `alt_label_style` — from one
//! `AECC_LABEL_COLLECTOR_STYLE` handle to another and touches **nothing
//! else of the record**: the class body re-encodes identically before
//! and after (the same 1046 bits), every other reference slot, the state
//! word and the attachment (the lot-line segment and its fraction) stand
//! unchanged. The application's save also churns the entity stream
//! around the record (the capture's record grew from 215 to 549 raw
//! bytes) — the #1029 record-level save-churn precedent, stated, not
//! written. (The reader's `label_style`/`alt_label_style` slot naming
//! does not follow the application's line/curve naming: the application
//! reads `LineLabelStyleId` from the reader's *alt* slot. The same
//! application save shows the create writer's first collector argument
//! landing in the application's curve slot; that naming is recorded
//! here, not changed.)
//!
//! The slot to swap is located by its recorded value (the reader's
//! `alt_label_style` handle), never by position alone: a record whose
//! line-style slot is null names the refusal (a label with no line
//! style assigned is not on record; the capture that would lift this —
//! a label created with an explicit null line style and then restyled —
//! is named in the refusal message).

use super::support::{hard_pointer, invalid, put_entity, soft_pointer, Body};
use crate::entities::{EntityType, ExtendedEntityData};
use crate::error::DxfError;
use crate::types::Handle;
use crate::CadDocument;

/// The record's dxf name, when it is a segment label's.
fn segment_dxf(dxf: &str) -> Option<&'static str> {
    Some(match dxf {
        "AECC_PARCEL_SEGMENT_LABEL" => "AECC_PARCEL_SEGMENT_LABEL",
        "AECC_GENERAL_SEGMENT_LABEL" => "AECC_GENERAL_SEGMENT_LABEL",
        _ => return None,
    })
}

/// The record's bits re-encode from `record` exactly (the writers'
/// qualification: an edit is written only over a record this crate
/// reproduces bit for bit).
fn reencodes(
    data: &[u8],
    record: &super::super::labels::LabelGroupRecord,
    start: usize,
    end: usize,
) -> bool {
    let out = record.encoded();
    let nbits = end - start;
    out.len() * 8 >= nbits
        && (0..nbits).all(|i| {
            (out[i / 8] >> (7 - i % 8)) & 1 == (data[(start + i) / 8] >> (7 - (start + i) % 8)) & 1
        })
}

/// Reassigns the line label style of an existing segment label (`label`)
/// to `style` — the application's `Label.LineLabelStyleId = …` on a
/// parcel segment or general segment label. Only the record's line-style
/// reference slot changes (the application's captured form: the class
/// body, every other reference slot, the state word and the attachment
/// carry); the slot is located by its recorded value, the reader's
/// `alt_label_style` (see the [module](self) notes on the slot naming).
///
/// `style` must resolve to a label collector style record
/// (`AECC_LABEL_COLLECTOR_STYLE`) in the same drawing.
///
/// The record is qualified first: it must decode losslessly and
/// re-encode bit for bit, and it must store exactly one label (the form
/// every recorded segment label stores). The rewrite is all-or-nothing:
/// the entity is encoded in full before it replaces the record, and a
/// failed encode leaves the drawing untouched.
///
/// Refused, by name: a `label` that is not a civil record; a record of
/// another class; a record that is not one this crate reads or does not
/// re-encode bit for bit; a record that stores a different label count;
/// a `style` that is not a label collector style; a record whose
/// line-style slot is null (no captured form locates the slot then).
pub fn set_segment_label_line_style(
    doc: &mut CadDocument,
    label: Handle,
    style: Handle,
) -> Result<(), DxfError> {
    match super::support::object(doc, style) {
        Some(a) if a.dxf_name == "AECC_LABEL_COLLECTOR_STYLE" => {}
        _ => return Err(invalid("the style is not a label collector style record")),
    }
    let (common, record, refs, strings, dxf, line_slot) = {
        let Some(EntityType::Extended(x)) = doc.get_entity(label) else {
            return Err(invalid("the segment label was not found"));
        };
        let ExtendedEntityData::Civil(a) = &x.data else {
            return Err(invalid("the record is not a segment label"));
        };
        let dxf = segment_dxf(a.dxf_name.as_str())
            .ok_or_else(|| invalid("the record is not a segment label"))?;
        let data = a.raw_dwg_data.clone().unwrap_or_default();
        let Some((record, start, end)) = a.label_group_record_at() else {
            return Err(invalid("the segment label's record is not one this crate reads"));
        };
        if !reencodes(&data, &record, start, end) {
            return Err(invalid(
                "the segment label's record does not re-encode bit for bit",
            ));
        }
        if record.labels.len() != 1 {
            return Err(invalid("the segment label's record does not store one label"));
        }
        let decoded = a
            .segment_label()
            .ok_or_else(|| invalid("the segment label's record does not decode"))?;
        if decoded.alt_label_style == 0 {
            return Err(invalid(
                "the segment label's line-style slot is null; no captured form locates it (a label with an explicit null line style, then restyled, is the capture that would lift this)",
            ));
        }
        let refs = a.typed_handles();
        let slot = refs
            .iter()
            .position(|r| r.0 == decoded.alt_label_style)
            .ok_or_else(|| {
                invalid("the segment label's line-style slot was not found in its reference list")
            })?;
        (x.common.clone(), record, refs, a.decode().strings, dxf, slot)
    };
    let body_refs = refs
        .iter()
        .enumerate()
        .map(|(i, r)| {
            let h = if i == line_slot { style.value() } else { r.0 };
            if r.1 == 5 {
                hard_pointer(h)
            } else {
                soft_pointer(h)
            }
        })
        .collect();
    // the class body carries unchanged: the application's restyled
    // record re-encodes identically to the record it replaces
    put_entity(
        doc,
        dxf,
        common,
        |w| super::super::labels::write_record(w, &record),
        Body { refs: body_refs, strings },
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::io::dwg::{DwgReader, DwgWriter};

    /// The parcelstyle4 capture directory (the PS4 stage pair: the
    /// crate-created label 0x5422 before the restyle, `SL0.dwg`, and
    /// the application-saved restyle of it, `RS_restyle.dwg`).
    fn cap_dir() -> Option<std::path::PathBuf> {
        std::env::var_os("PARCELSTYLE4_CAP_DIR").map(std::path::PathBuf::from)
    }

    fn open(name: &str, dir: &std::path::Path) -> CadDocument {
        DwgReader::from_file(dir.join(name)).unwrap().read().unwrap()
    }

    fn record_of(doc: &CadDocument, handle: u64) -> (Vec<u8>, Vec<(u64, u8)>) {
        doc.entities()
            .find_map(|e| match e {
                EntityType::Extended(x) if x.common.handle.value() == handle => match &x.data {
                    ExtendedEntityData::Civil(a) => Some((
                        a.label_group_record().unwrap().encoded(),
                        a.typed_handles().iter().map(|r| (r.0, r.1)).collect(),
                    )),
                    _ => None,
                },
                _ => None,
            })
            .unwrap()
    }

    /// The restyle writes what the application wrote: the one-edit
    /// record's class body equals the application's restyled record's
    /// bit for bit (the body carries — the application's restyle
    /// touched only the line-style reference slot), the swapped slot
    /// carries the new style's handle with its recorded reference kind,
    /// every other slot stands, and the written edit survives a file
    /// round trip. Skipped without the captures.
    #[test]
    fn the_restyle_writes_the_application_s_swapped_slot() {
        let Some(dir) = cap_dir() else { return };
        let pre = open("SL0.dwg", &dir);
        let app = open("RS_restyle.dwg", &dir);
        let (pre_body, pre_refs) = record_of(&pre, 0x5422);
        let (app_body, app_refs) = record_of(&app, 0x5422);
        // the application's restyle: the class body carries, one slot swaps
        assert_eq!(pre_body, app_body, "the application's restyled class body must equal the record it replaced");
        assert_ne!(pre_refs[8], app_refs[8], "the application's restyle must have swapped the line-style slot");
        assert_eq!(app_refs[8].1, 5, "the line-style slot is a hard pointer, as captured");
        for (i, (p, a)) in pre_refs.iter().zip(app_refs.iter()).enumerate() {
            if i != 8 {
                assert_eq!(p, a, "slot {i} must stand");
            }
        }
        // the writer's one edit on the pre-edit record
        let mut doc = pre;
        let new_style = Handle::new(app_refs[8].0);
        set_segment_label_line_style(&mut doc, Handle::new(0x5422), new_style).unwrap();
        let (out_body, out_refs) = record_of(&doc, 0x5422);
        assert_eq!(out_body, app_body, "the written class body must equal the application's restyled record's");
        assert_eq!(out_refs, app_refs, "the written reference slots must equal the application's restyled record's");
        // the reader reads back what the writer wrote
        let read = doc
            .entities()
            .find_map(|e| match e {
                EntityType::Extended(x) if x.common.handle.value() == 0x5422 => match &x.data {
                    ExtendedEntityData::Civil(a) => Some(a.segment_label().unwrap()),
                    _ => None,
                },
                _ => None,
            })
            .unwrap();
        assert_eq!(read.alt_label_style, new_style.value(), "the reader's alt slot must read the new style");
        assert_eq!(read.label_style, pre_refs[7].0, "the reader's other style slot must stand");
        // and the edit survives a file round trip
        let path = std::env::temp_dir().join(format!("ps4_restyle_rt_{}.dwg", std::process::id()));
        DwgWriter::write_to_file(&path, &doc).unwrap();
        let back = DwgReader::from_file(&path).unwrap().read().unwrap();
        std::fs::remove_file(&path).unwrap();
        assert_eq!(record_of(&back, 0x5422), (out_body, out_refs), "the written edit must survive a file round trip");
    }

    /// The named refusals: a handle that is not in the drawing; a
    /// record of another class; a style that is not a label collector
    /// style record. (The null-slot and non-re-encoding refusals need
    /// records the corpus does not carry; their forms are the sibling
    /// writers' qualified-record refusals.) Skipped without the captures.
    #[test]
    fn refusals() {
        let Some(dir) = cap_dir() else { return };
        let pre = open("SL0.dwg", &dir);
        let app = open("RS_restyle.dwg", &dir);
        let (pre_body, pre_refs) = record_of(&pre, 0x5422);
        let (_, app_refs) = record_of(&app, 0x5422);
        let new_style = Handle::new(app_refs[8].0);
        let mut doc = pre;

        // a handle that is not in the drawing
        assert!(matches!(
            set_segment_label_line_style(&mut doc, Handle::new(0xDEAD), new_style),
            Err(_)
        ));
        // a record of another class (the labeled lot line)
        assert!(matches!(
            set_segment_label_line_style(&mut doc, Handle::new(0x4678), new_style),
            Err(_)
        ));
        // a style that is not a label collector style record (the
        // labeled lot line's handle again)
        assert!(matches!(
            set_segment_label_line_style(&mut doc, Handle::new(0x5422), Handle::new(0x4678)),
            Err(_)
        ));
        // the refusals wrote nothing: the record still carries the
        // pre-edit class body and reference slots
        assert_eq!(record_of(&doc, 0x5422), (pre_body, pre_refs), "a refused restyle must leave the record as it was");
    }
}
