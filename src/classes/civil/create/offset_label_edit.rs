//! The offset elevation label's delete writer — the application's
//! deletion of an EXISTING `AECC_OFFSET_ELEVATION_LABEL` (the
//! `AeccDbOffsetElevationLabel`): the label's own `Erase`.
//!
//! The captured application form (the appcheck8-probe lane's oel
//! series, stages `P3_oel_3.dwg` → `P4_oel_4.dwg`, Civil 3D 2027): the
//! user's delete of offset elevation label `0x1F6C` (a 905-byte
//! record) removes the label's record and nothing that names it — the
//! section view's remaining offset elevation label `0x1F6D` carries
//! byte-identical, the offset-elevation-label census falls twelve to
//! eleven, and the `*Model_Space` block's entity count falls 674 → 673.
//!
//! What the capture does NOT show, and the writer therefore does not
//! claim: any repair naming the erased label back (the section view's
//! record carries without one, the depth label's rule), and the
//! application save's own churn — each save re-writes same-length
//! objects' contents and prunes a rolling set of objects (an
//! `AECC_CLASS_NODE`, an `AECC_USER_DEFINED_ATTRIBUTE_CLASSIFICATION`
//! and two `XRecord`s). That churn is the save's doing, not the
//! deletion's; this writer removes the label, it does not attempt it.

use std::collections::HashMap;

use crate::entities::{EntityType, ExtendedEntityData};
use crate::error::DxfError;
use crate::io::dwg::dwg_reference_type::DwgReferenceType;
use crate::io::dwg::dwg_stream_readers::object_reader::DwgObjectReader;
use crate::types::{DxfVersion, Handle};
use crate::CadDocument;

use super::support::invalid;

/// The class's dxf name.
const DXF: &str = "AECC_OFFSET_ELEVATION_LABEL";

/// Whether `handle` names an offset elevation label whose record this
/// crate reads and re-encodes bit for bit (all-or-nothing, the depth
/// label's rule).
fn qualify(doc: &CadDocument, handle: Handle) -> Result<(), DxfError> {
    let Some(EntityType::Extended(x)) = doc.get_entity(handle) else {
        return Err(invalid("the offset elevation label was not found"));
    };
    let ExtendedEntityData::Arch(a) = &x.data else {
        return Err(invalid("the record is not an offset elevation label"));
    };
    if a.dxf_name != DXF {
        return Err(invalid("the record is not an offset elevation label"));
    }
    let data = a.raw_dwg_data.clone().unwrap_or_default();
    let Some((record, start, end)) = a.label_group_record_at() else {
        return Err(invalid(
            "the offset elevation label's record is not one this crate reads",
        ));
    };
    let out = record.encoded();
    let reencodes = out.len() * 8 >= end - start
        && (0..(end - start)).all(|i| {
            let at = start + i;
            (out[i / 8] >> (7 - (i % 8))) & 1 == (data[at / 8] >> (7 - (at % 8))) & 1
        });
    if !reencodes {
        return Err(invalid(
            "the offset elevation label's record does not re-encode bit for bit",
        ));
    }
    if a.offset_elevation_label().is_none() {
        return Err(invalid(
            "the offset elevation label's record is not one this crate reads",
        ));
    }
    Ok(())
}

/// Removes an existing offset elevation label (`label`) from the
/// drawing — the application's deletion of such a label (the label's
/// own `Erase`). The capture (the appcheck8-probe lane's oel series,
/// stages `P3_oel_3.dwg` → `P4_oel_4.dwg`) shows what that leaves in
/// the file: the label's record disappears and the drawing carries
/// without it — the section view's remaining offset elevation label
/// carries byte-identical (no dangling reference: nothing names the
/// erased label back), and the label owns nothing (its removal through
/// the shared erase leaves every other handle in place), so the
/// offset-elevation-label census falls by one and the `*Model_Space`
/// block's entity count by one — no repair is written and no derived
/// record is removed. The application save's own churn around it (the
/// class-churn objects each save prunes and recreates at new handles,
/// and the same-length content re-writes) is the save's doing, not the
/// deletion's.
///
/// The record is qualified first (all-or-nothing): it must be an
/// offset elevation label that decodes through the reader by its
/// fields and re-encodes bit for bit.
///
/// Refused, by name: a `label` that is not a civil record; a record of
/// another class; a record that is not one this crate reads or does
/// not re-encode bit for bit.
pub fn remove_offset_elevation_label(doc: &mut CadDocument, label: Handle) -> Result<(), DxfError> {
    qualify(doc, label)?;
    if doc.remove_entity(label).is_none() {
        return Err(invalid("the offset elevation label was not found"));
    }
    Ok(())
}

/// The BD form whose payload is a full 64-bit little-endian double.
const BD_FULL: u8 = 0b00;

/// The BD at `at`: its two form bits and, for the full form, the
/// little-endian double they carry (the stream's first payload bit is
/// the double's first little-endian byte's most significant bit).
fn bd_at(data: &[u8], at: usize) -> Option<(u8, f64)> {
    if at + 66 > data.len() * 8 {
        return None;
    }
    let form = ((data[at / 8] >> (7 - at % 8)) & 1) as u8 * 2
        + ((data[(at + 1) / 8] >> (7 - (at + 1) % 8)) & 1);
    let mut w = 0u64;
    for i in 0..64 {
        let b = (data[(at + 2 + i) / 8] >> (7 - (at + 2 + i) % 8)) & 1;
        w |= (b as u64) << (63 - i);
    }
    Some((form, f64::from_bits(w.swap_bytes())))
}

/// Writes `bytes` as the stream's 8-bit groups at `at` — each byte
/// most significant bit first, the stream's bit convention.
fn write_raw_bytes(data: &mut [u8], at: usize, bytes: &[u8]) {
    for (j, byte) in bytes.iter().enumerate() {
        for k in 0..8 {
            let bit = at + j * 8 + k;
            let mask = 1u8 << (7 - bit % 8);
            if byte & (1 << (7 - k)) != 0 {
                data[bit / 8] |= mask;
            } else {
                data[bit / 8] &= !mask;
            }
        }
    }
}

/// Writes `value` as the 64 little-endian stream bits at `at` — the
/// payload of a full-form BD, read back by [`bd_at`] at `at - 2`.
fn write_raw_double(data: &mut [u8], at: usize, value: f64) {
    write_raw_bytes(data, at, &value.to_bits().to_le_bytes());
}

/// The span's full-form BDs whose payload is `value` bit for bit.
fn full_bd_copies(data: &[u8], start: usize, end: usize, value: f64) -> Vec<usize> {
    let mut hits = Vec::new();
    if data.len() * 8 < end {
        return hits;
    }
    let mut at = start;
    while at + 66 <= end {
        if let Some((BD_FULL, d)) = bd_at(data, at) {
            if d.to_bits() == value.to_bits() {
                hits.push(at);
            }
        }
        at += 1;
    }
    hits
}

/// The record's span, its typed values, and a copy of its raw bytes,
/// after qualification.
fn qualified(
    doc: &CadDocument,
    label: Handle,
) -> Result<(usize, usize, crate::classes::civil::OffsetElevationLabel, Vec<u8>), DxfError> {
    let Some(EntityType::Extended(x)) = doc.get_entity(label) else {
        return Err(invalid("the offset elevation label was not found"));
    };
    let ExtendedEntityData::Arch(a) = &x.data else {
        return Err(invalid("the record is not an offset elevation label"));
    };
    let Some(typed) = a.offset_elevation_label() else {
        return Err(invalid(
            "the offset elevation label's record is not one this crate reads",
        ));
    };
    let (_, start, end) = a.label_group_record_at().ok_or_else(|| {
        invalid("the offset elevation label's record is not one this crate reads")
    })?;
    let data = a.raw_dwg_data.clone().unwrap_or_default();
    Ok((start, end, typed, data))
}

/// Sets an existing offset elevation label's `offset` and `elevation`
/// (the application's values edit of such a label; the appcheck8-probe
/// lane's oel series, stages `P0_oel_0.dwg` → `P1_oel_1.dwg`). The
/// captured form: the record's two keys — `OFFSET` and `ELEVATION` —
/// are full-form BDs (a two-bit form and a 64-bit little-endian
/// double), and the edit rewrites exactly their 64 payload bits in
/// place, so the record keeps its length (905 → 905 bytes in the
/// capture). A1's classification of that capture (the lane's
/// `out/u/A1_values_classes.txt`): the only bit-aligned copies of the
/// two values in the label record are the two keys themselves — one
/// each, in the mapped span, nothing further to rewrite.
///
/// The record is qualified first (all-or-nothing, as the delete
/// writer): it must be an offset elevation label that decodes through
/// the reader by its fields and re-encodes bit for bit, and each old
/// value must sit as exactly one full-form BD in the record's span
/// (the new values are written in the same full form, so the width
/// never changes). The record's other doubles are NOT written: the
/// settings' four doubles (the capture shows the application leaves
/// them unchanged) and the residual run and preview bitmap (which the
/// application recomputes at its own save).
///
/// Refused, by name: a `label` that is not a civil record or of
/// another class; a record that is not one this crate reads or does
/// not re-encode bit for bit; a record whose stored offset or
/// elevation has no full-form BD copy — a form this writer does not
/// rewrite; a rewrite that would change the record's bit width (the
/// old value stored as the compressed form of 0.0 or 1.0); a record
/// carrying more than one copy of either value.
pub fn set_offset_elevation_label_values(
    doc: &mut CadDocument,
    label: Handle,
    offset: f64,
    elevation: f64,
) -> Result<(), DxfError> {
    qualify(doc, label)?;
    let (start, end, typed, data) = qualified(doc, label)?;
    let elevation_at = one_full_bd_copy(&data, start, end, typed.elevation, "elevation")?;
    let offset_at = one_full_bd_copy(&data, start, end, typed.offset, "offset")?;
    if elevation_at == offset_at {
        return Err(invalid(
            "the record's offset and elevation copies are the same bits, not two values this writer can set apart",
        ));
    }
    let Some(EntityType::Extended(x)) = doc.get_entity_mut(label) else {
        return Err(invalid("the offset elevation label was not found"));
    };
    let ExtendedEntityData::Arch(a) = &mut x.data else {
        return Err(invalid("the record is not an offset elevation label"));
    };
    let Some(raw) = a.raw_dwg_data.as_mut() else {
        return Err(invalid(
            "the offset elevation label's record is not one this crate reads",
        ));
    };
    write_raw_double(raw, elevation_at, elevation);
    write_raw_double(raw, offset_at, offset);
    Ok(())
}

/// The span's single full-form BD whose payload is `value` bit for
/// bit, as its payload's first bit — refused by name otherwise: a
/// value stored as the compressed BD of 0.0 or 1.0 would change the
/// record's bit width, a value with no full-form copy is a form this
/// writer does not rewrite, and more than one copy is not a form the
/// class writes.
fn one_full_bd_copy(
    data: &[u8],
    start: usize,
    end: usize,
    value: f64,
    name: &str,
) -> Result<usize, DxfError> {
    let hits = full_bd_copies(data, start, end, value);
    match hits.as_slice() {
        [one] => Ok(one + 2),
        [] if value.to_bits() == 0.0f64.to_bits() || value.to_bits() == 1.0f64.to_bits() => {
            Err(invalid(&format!(
                "setting the {name} would change the record's bit width: its stored form is the compressed BD of {value}"
            )))
        }
        [] => Err(invalid(&format!(
            "the {name}'s stored BD has no full-form copy in the record: a form this writer does not rewrite"
        ))),
        more => Err(invalid(&format!(
            "the record carries {} full-form copies of its {name}, not the one the class writes",
            more.len()
        ))),
    }
}

/// One class-body reference as the record's handle stream stores it:
/// the form byte's stream bit, the first value byte's stream bit, the
/// form's reference code (`0x0`–`0x5` name the value absolutely), the
/// reference kind, the stored byte count, and the resolved value.
/// The stream's bits are the record's own — the stream runs from the
/// record's `dwg_handle_bits` boundary to its last bit, so a walker
/// holding a position in the stream holds a position in the record.
#[derive(Clone, Copy, PartialEq, Debug)]
struct HandleEntry {
    form_bit: usize,
    value_bit: usize,
    code: u8,
    kind: u8,
    byte_count: u8,
    value: u64,
}

/// The record's class-body references, walked exactly as the merged
/// reader walks them (a fresh record reader over the raw bytes; each
/// entry's span is what the walk consumed). `None` when the record's
/// bytes do not walk as this crate reads them.
fn handle_entries(
    raw: &[u8],
    handle_bits: i64,
    version: Option<DxfVersion>,
    own: Handle,
) -> Option<Vec<HandleEntry>> {
    let version = version.unwrap_or(DxfVersion::AC1032);
    let objects = DwgObjectReader::new(Vec::new(), version, HashMap::new()).ok()?;
    let (_, mut reader) = objects.read_raw_record(raw, handle_bits).ok()?;
    reader.set_ref_handle(own.value());
    let total = raw.len() as i64 * 8;
    let mut entries = Vec::new();
    let mut form_bit = total - reader.handle_remaining_bits();
    while reader.handle_remaining_bits() >= 8 {
        let remaining = reader.handle_remaining_bits();
        let (value, kind, form) = reader.read_handle_reference_formed(own.value());
        let end = total - reader.handle_remaining_bits();
        if reader.handle_remaining_bits() >= remaining {
            break;
        }
        let Some(form) = form else {
            break;
        };
        entries.push(HandleEntry {
            form_bit: form_bit as usize,
            value_bit: (end - form.byte_count as i64 * 8) as usize,
            code: form.code,
            kind: kind.code(),
            byte_count: form.byte_count,
            value,
        });
        form_bit = end;
    }
    Some(entries)
}

/// Sets an existing offset elevation label's style (the application's
/// style edit of such a label; the appcheck8-probe lane's oel series,
/// stages `P1_oel_1.dwg` → `P2_oel_2.dwg`). The captured form: the
/// record's style is one of its class-body references — a hard
/// pointer stored absolutely, the walked `StyleId` — and the edit
/// rewrites exactly that entry's value bytes in place, so the record
/// keeps its length (905 → 905 bytes in the capture) and the
/// application's walk carries the new handle as the label's `StyleId`.
/// The record's keys, settings, residual run and preview bitmap are
/// not written: the capture shows the application leaves them
/// unchanged, and the preview is the application save's own rewrite.
///
/// The reference is located by its current value (as the values writer
/// locates the keys): `current` must be the value of exactly one
/// hard-pointer reference of the record — the entry this writer
/// rewrites to `style`. The entry's form is kept: the same reference
/// code and the same byte count, so the record's bit width never
/// changes.
///
/// Refused, by name: a `label` that is not a civil record or of
/// another class; a record that is not one this crate reads, does not
/// re-encode bit for bit, or whose class-body references do not walk;
/// a record carrying no hard-pointer reference to `current`, or more
/// than one; and a `style` that would change the record's bit width
/// (one needing more bytes than the record stores the current style
/// in).
pub fn set_offset_elevation_label_style(
    doc: &mut CadDocument,
    label: Handle,
    current: Handle,
    style: Handle,
) -> Result<(), DxfError> {
    qualify(doc, label)?;
    let (at, width) = {
        let Some(EntityType::Extended(x)) = doc.get_entity(label) else {
            return Err(invalid("the offset elevation label was not found"));
        };
        let ExtendedEntityData::Arch(a) = &x.data else {
            return Err(invalid("the record is not an offset elevation label"));
        };
        let Some(raw) = a.raw_dwg_data.as_deref() else {
            return Err(invalid(
                "the offset elevation label's record is not one this crate reads",
            ));
        };
        let entries = handle_entries(raw, a.dwg_handle_bits, a.dwg_source_version, label).ok_or_else(
            || {
                invalid(
                    "the offset elevation label's class-body references do not walk as this crate reads them",
                )
            },
        )?;
        let mut candidates = entries.iter().filter(|e| {
            e.kind == DwgReferenceType::HardPointer.code()
                && e.byte_count > 0
                && e.value == current.value()
        });
        let Some(entry) = candidates.next() else {
            return Err(invalid(
                "the record carries no hard-pointer reference to the current style: a form this writer does not rewrite",
            ));
        };
        if candidates.next().is_some() {
            return Err(invalid(
                "the record carries more than one hard-pointer reference to the current style, not the one the class writes",
            ));
        }
        (entry.value_bit, entry.byte_count as usize)
    };
    if width < 8 && style.value() >= 1u64 << (width * 8) {
        return Err(invalid(&format!(
            "setting the style would change the record's bit width: the record stores its style reference in {width} byte(s)"
        )));
    }
    let bytes = style.value().to_be_bytes()[8 - width..].to_vec();
    let Some(EntityType::Extended(x)) = doc.get_entity_mut(label) else {
        return Err(invalid("the offset elevation label was not found"));
    };
    let ExtendedEntityData::Arch(a) = &mut x.data else {
        return Err(invalid("the record is not an offset elevation label"));
    };
    let Some(raw) = a.raw_dwg_data.as_mut() else {
        return Err(invalid(
            "the offset elevation label's record is not one this crate reads",
        ));
    };
    write_raw_bytes(raw, at, &bytes);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::classes::civil::{
        ensure_civil, KeyValue, LabelGroupLabel, LabelGroupRecord, LabelGroupSettings, LabelNode,
        LabelOverride, LabelOverrideBlock, LabelProperty, LabelValue, OffsetElevationLabel,
    };
    use crate::entities::EntityCommon;
    use crate::io::dwg::{DwgReader, DwgWriter};
    use crate::types::DxfVersion;

    use super::super::support::{hard_pointer, put_entity, soft_pointer, Body};
    use super::super::super::offset_labels::{ELEVATION, OFFSET};

    /// A record of the reader's form (the corpus's shape, generic
    /// values — no capture bytes).
    fn offset_record() -> LabelGroupRecord {
        LabelGroupRecord {
            tag: 0b01_0010,
            tag_bits: None,
            guid: [0; 16],
            word: 0x00FF_FFFF,
            bits: 0b010,
            form_byte: None,
            class_word: 0x1002_5F04,
            labels: vec![LabelGroupLabel {
                node: LabelNode {
                    keys: vec![
                        (ELEVATION, KeyValue::Double(605.0)),
                        (OFFSET, KeyValue::Double(-25.0)),
                    ],
                    head: (0, 1, 1),
                    ids: vec![OFFSET, ELEVATION],
                    nested: Vec::new(),
                },
                overrides: vec![LabelOverride {
                    blocks: vec![LabelOverrideBlock {
                        words: (0, 0),
                        bits: 0,
                        rc: 8,
                        properties: vec![LabelProperty {
                            id: 28,
                            set: 3264,
                            value: LabelValue::Ref,
                        }],
                    }],
                }],
            }],
            settings: LabelGroupSettings {
                keys: vec![(0x0F00_B453, KeyValue::None)],
                words: (77, 1),
                doubles: [0.0, 0.0, 1.0 / 12.0, 1.0 / 6.0],
                stagger: 0,
            },
            residual: vec![0; 17],
            residual_bits: 135,
            close: false,
        }
    }

    /// A record of another form (the net labels' key word): the same
    /// class, not one this crate reads.
    fn unreadable_record() -> LabelGroupRecord {
        let mut r = offset_record();
        r.word = 0x0800_B174;
        r
    }

    /// A drawing with one crate-written offset elevation label whose
    /// record is `record`; returns the doc and the label's handle. The
    /// references name fresh handles (the eight slots the create
    /// writer and the capture's records carry).
    fn stage_with(record: &LabelGroupRecord) -> (CadDocument, Handle) {
        let mut doc = CadDocument::new();
        doc.version = DxfVersion::AC1032;
        ensure_civil(&mut doc).unwrap();
        let view = doc.allocate_handle().value();
        let collector = doc.allocate_handle().value();
        let style = doc.allocate_handle().value();
        let refs = vec![
            soft_pointer(0),
            soft_pointer(0),
            soft_pointer(view),
            hard_pointer(collector),
            hard_pointer(view),
            soft_pointer(0),
            hard_pointer(0),
            hard_pointer(style),
        ];
        let strings = std::iter::once("AeccImpOffsetElevLabel".to_owned())
            .chain(std::iter::repeat_n(String::new(), 4))
            .collect();
        let common = EntityCommon { handle: doc.allocate_handle(), ..EntityCommon::default() };
        let handle = common.handle;
        put_entity(&mut doc, DXF, common, |w| {
            crate::classes::civil::labels::write_record(w, record);
        }, Body { refs, strings })
        .unwrap();
        (doc, handle)
    }

    fn stage() -> (CadDocument, Handle) {
        stage_with(&offset_record())
    }

    /// A drawing written to a file and read back.
    fn roundtrip(doc: &CadDocument, tag: &str) -> CadDocument {
        let path = std::env::temp_dir().join(format!("rt_offset_edit_{tag}_{}.dwg", std::process::id()));
        DwgWriter::write_to_file(&path, doc).unwrap();
        let back = DwgReader::from_file(&path).unwrap().read().unwrap();
        std::fs::remove_file(&path).unwrap();
        back
    }

    fn typed(doc: &CadDocument, h: Handle) -> Option<OffsetElevationLabel> {
        match doc.get_entity(h) {
            Some(EntityType::Extended(x)) => match &x.data {
                ExtendedEntityData::Arch(a) => a.offset_elevation_label(),
                _ => None,
            },
            _ => None,
        }
    }

    #[test]
    fn the_removal_leaves_nothing_behind() {
        let (mut doc, h) = stage();
        let entities_before = doc.entities().count();
        remove_offset_elevation_label(&mut doc, h).unwrap();
        assert_eq!(doc.entities().count(), entities_before - 1, "the label's record is gone and nothing else");
        assert_eq!(typed(&doc, h), None);
        // the removal of a removed label is refused by name
        let r = remove_offset_elevation_label(&mut doc, h);
        assert!(matches!(r, Err(e) if e.to_string().contains("was not found")));
        let back = roundtrip(&doc, "remove");
        assert_eq!(typed(&back, h), None, "the removal re-reads");
    }

    #[test]
    fn refusals_are_named() {
        // a handle that is not in the drawing
        let (mut doc, _h) = stage();
        let r = remove_offset_elevation_label(&mut doc, Handle::new(0xDEAD));
        assert!(matches!(r, Err(e) if e.to_string().contains("was not found")));
        // a record of the class that the reader does not read
        let (mut doc2, h2) = stage_with(&unreadable_record());
        let r = remove_offset_elevation_label(&mut doc2, h2);
        assert!(matches!(r, Err(e) if e.to_string().contains("not one this crate reads")));
    }

    /// The label record's raw length in bytes.
    fn record_len(doc: &CadDocument, h: Handle) -> usize {
        match doc.get_entity(h) {
            Some(EntityType::Extended(x)) => match &x.data {
                ExtendedEntityData::Arch(a) => a.raw_dwg_data.as_ref().map(|r| r.len()).unwrap_or(0),
                _ => 0,
            },
            _ => 0,
        }
    }

    #[test]
    fn the_values_edit_sets_the_two_keys_in_place() {
        let (mut doc, h) = stage();
        let len_before = record_len(&doc, h);
        set_offset_elevation_label_values(&mut doc, h, 42.5, 123.25).unwrap();
        let after = typed(&doc, h).expect("the edited record still decodes");
        assert_eq!(after.offset, 42.5, "the offset key carries the new value");
        assert_eq!(after.elevation, 123.25, "the elevation key carries the new value");
        assert_eq!(
            after.words, (77, 1),
            "the settings are not written"
        );
        assert_eq!(record_len(&doc, h), len_before, "the record keeps its length");
        let back = roundtrip(&doc, "values");
        let round = typed(&back, h).expect("the edited record round-trips");
        assert_eq!(round.offset, 42.5, "the offset survives the save");
        assert_eq!(round.elevation, 123.25, "the elevation survives the save");
    }

    #[test]
    fn the_values_edit_refusals_are_named() {
        // a handle that is not in the drawing
        let (mut doc, _h) = stage();
        let r = set_offset_elevation_label_values(&mut doc, Handle::new(0xDEAD), 1.0, 2.0);
        assert!(matches!(r, Err(e) if e.to_string().contains("was not found")));
        // a record of the class that the reader does not read
        let (mut doc2, h2) = stage_with(&unreadable_record());
        let r = set_offset_elevation_label_values(&mut doc2, h2, 1.0, 2.0);
        assert!(matches!(r, Err(e) if e.to_string().contains("not one this crate reads")));
        // keys stored as the compressed BDs of 1.0 and 0.0: a rewrite
        // would change the record's bit width
        let mut compressed = offset_record();
        compressed.labels[0].node.keys = vec![
            (ELEVATION, KeyValue::Double(1.0)),
            (OFFSET, KeyValue::Double(0.0)),
        ];
        let (mut doc3, h3) = stage_with(&compressed);
        let r = set_offset_elevation_label_values(&mut doc3, h3, 5.0, 6.0);
        assert!(matches!(r, Err(e) if e.to_string().contains("would change the record's bit width")));
    }

    /// The record's walked class-body references.
    fn walked(doc: &CadDocument, h: Handle) -> Vec<HandleEntry> {
        match doc.get_entity(h) {
            Some(EntityType::Extended(x)) => match &x.data {
                ExtendedEntityData::Arch(a) => handle_entries(
                    a.raw_dwg_data.as_deref().unwrap_or(&[]),
                    a.dwg_handle_bits,
                    a.dwg_source_version,
                    h,
                )
                .unwrap_or_default(),
                _ => Vec::new(),
            },
            _ => Vec::new(),
        }
    }

    #[test]
    fn the_style_edit_rewrites_the_style_reference_in_place() {
        let (mut doc, h) = stage();
        let before = walked(&doc, h);
        let typed_before = typed(&doc, h).expect("the record decodes");
        let len_before = record_len(&doc, h);
        // the slot to rewrite: a hard pointer stored in bytes, located
        // by its current value — the writer's own rule (the capture's
        // walked `StyleId` is the class's fourth reference slot, a
        // hard pointer)
        let hard: Vec<usize> = before
            .iter()
            .enumerate()
            .filter(|(_, e)| {
                e.kind == DwgReferenceType::HardPointer.code() && e.byte_count > 0
            })
            .map(|(i, _)| i)
            .collect();
        let slot = *hard.last().expect("the stage carries a hard-pointer reference");
        let current = Handle::new(before[slot].value);
        let style = doc.allocate_handle();
        set_offset_elevation_label_style(&mut doc, h, current, style).unwrap();
        assert_eq!(record_len(&doc, h), len_before, "the record keeps its length");
        let after = walked(&doc, h);
        assert_eq!(after.len(), before.len(), "the reference count carries");
        assert_eq!(
            after[slot].value,
            style.value(),
            "the style reference carries the new style"
        );
        assert_eq!(
            (after[slot].code, after[slot].kind, after[slot].byte_count),
            (before[slot].code, before[slot].kind, before[slot].byte_count),
            "the entry keeps its form"
        );
        for i in (0..before.len()).filter(|i| *i != slot) {
            assert_eq!(after[i], before[i], "reference {i} carries");
        }
        let after_typed = typed(&doc, h).expect("the edited record still decodes");
        assert_eq!(
            after_typed.offset.to_bits(),
            typed_before.offset.to_bits(),
            "the offset key is not written"
        );
        assert_eq!(
            after_typed.elevation.to_bits(),
            typed_before.elevation.to_bits(),
            "the elevation key is not written"
        );
        let back = roundtrip(&doc, "style");
        let walked_back = walked(&back, h);
        assert_eq!(
            walked_back
                .iter()
                .filter(|e| e.value == style.value())
                .count(),
            1,
            "the style survives the save as the record's style reference"
        );
        assert_eq!(
            walked_back.iter().filter(|e| e.value == current.value()).count(),
            0,
            "the current style no longer names the record"
        );
        let back_typed = typed(&back, h).expect("the round-tripped record decodes");
        assert_eq!(
            back_typed.offset.to_bits(),
            typed_before.offset.to_bits(),
            "the offset key survives the save"
        );
    }

    #[test]
    fn the_style_edit_refusals_are_named() {
        // a handle that is not in the drawing
        let (doc, h) = stage();
        let slot = walked(&doc, h)
            .iter()
            .rposition(|e| {
                e.kind == DwgReferenceType::HardPointer.code() && e.byte_count > 0
            })
            .expect("the stage carries a hard-pointer reference");
        let current = Handle::new(walked(&doc, h)[slot].value);
        let (mut doc1, _h1) = stage();
        let r = set_offset_elevation_label_style(&mut doc1, Handle::new(0xDEAD), current, current);
        assert!(matches!(r, Err(e) if e.to_string().contains("was not found")));
        // a record of the class that the reader does not read
        let (mut doc2, h2) = stage_with(&unreadable_record());
        let r = set_offset_elevation_label_style(&mut doc2, h2, current, current);
        assert!(matches!(r, Err(e) if e.to_string().contains("not one this crate reads")));
        // a current style no hard-pointer reference carries
        let (mut doc3, h3) = stage();
        let r = set_offset_elevation_label_style(&mut doc3, h3, Handle::new(0x5421), Handle::new(0x5422));
        assert!(matches!(r, Err(e) if e.to_string().contains("no hard-pointer reference to the current style")));
        // a style that would change the record's bit width
        let (mut doc4, h4) = stage();
        let current = Handle::new(walked(&doc4, h4)[slot].value);
        let width = walked(&doc4, h4)[slot].byte_count as usize;
        let style = Handle::new(1u64 << (width.min(7) * 8));
        let r = set_offset_elevation_label_style(&mut doc4, h4, current, style);
        assert!(matches!(r, Err(e) if e.to_string().contains("would change the record's bit width")));
    }
}
