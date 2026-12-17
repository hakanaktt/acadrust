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
use super::super::labels::key_value_bits;
use super::super::offset_labels::{ELEVATION, OFFSET};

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

/// The walked BD at `at` must be the full form carrying `value` bit
/// for bit — the value the reader read out of this very key — before
/// the writer rewrites its 64 payload bits. Refused, by name: the
/// compressed BD of 1.0 or 0.0 (a rewrite would change the record's
/// bit width), and a walked BD that does not hold the reader's value
/// (a form this writer does not rewrite).
fn checked_key_bd(data: &[u8], at: usize, value: f64, name: &str) -> Result<(), DxfError> {
    match bd_at(data, at) {
        Some((BD_FULL, stored)) if stored.to_bits() == value.to_bits() => Ok(()),
        Some((form @ (0b01 | 0b10), _)) => {
            let compressed = if form == 0b01 { 1.0 } else { 0.0 };
            Err(invalid(&format!(
                "setting the {name} would change the record's bit width: its stored form is the compressed BD of {compressed}"
            )))
        }
        _ => Err(invalid(&format!(
            "the {name}'s walked BD does not hold the value the reader read: a form this writer does not rewrite"
        ))),
    }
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
/// capture).
///
/// The two keys are located by the record's grammar, not by their
/// value: the reader's own lossless field walk
/// ([`key_value_bits`](crate::classes::civil::labels::key_value_bits))
/// reports, as it reads each key, the stream bit where the key's BD
/// starts, and the writer takes the two positions from that walk and
/// rewrites those two BDs. The record's other doubles are NOT
/// written: the settings' four doubles (the capture shows the
/// application leaves them unchanged) and the residual run and
/// preview bitmap (which the application recomputes at its own save).
///
/// The record is qualified first (all-or-nothing, as the delete
/// writer): it must be an offset elevation label that decodes through
/// the reader by its fields and re-encodes bit for bit. Both keys'
/// positions are resolved and both stored forms are checked BEFORE the
/// first byte is written, and the new values are written in the same
/// full form, so the width never changes.
///
/// Refused, by name: a `label` that is not a civil record or of
/// another class; a record that is not one this crate reads or does
/// not re-encode bit for bit (a walked shape that is not one label
/// with one `OFFSET` and one `ELEVATION` key among them); a key
/// stored as the compressed BD of 0.0 or 1.0 — a rewrite would change
/// the record's bit width; a walked BD that does not hold the value
/// the reader read — a form this writer does not rewrite.
pub fn set_offset_elevation_label_values(
    doc: &mut CadDocument,
    label: Handle,
    offset: f64,
    elevation: f64,
) -> Result<(), DxfError> {
    qualify(doc, label)?;
    let (start, end, typed, data) = qualified(doc, label)?;
    let labels = key_value_bits(&data, start, end).ok_or_else(|| {
        invalid("the offset elevation label's record is not one this crate reads")
    })?;
    let [keys] = labels.as_slice() else {
        return Err(invalid(
            "the offset elevation label's record is not one this crate reads",
        ));
    };
    let at_of = |id: u32| -> Option<usize> {
        let mut hits = keys.iter().filter(|(key, _)| *key == id);
        let at = hits.next()?.1;
        (hits.next().is_none()).then_some(at)
    };
    let offset_at = at_of(OFFSET).ok_or_else(|| {
        invalid("the offset elevation label's record is not one this crate reads")
    })?;
    let elevation_at = at_of(ELEVATION).ok_or_else(|| {
        invalid("the offset elevation label's record is not one this crate reads")
    })?;
    // both stored forms checked before the first byte is written
    checked_key_bd(&data, elevation_at, typed.elevation, "elevation")?;
    checked_key_bd(&data, offset_at, typed.offset, "offset")?;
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
    write_raw_double(raw, elevation_at + 2, elevation);
    write_raw_double(raw, offset_at + 2, offset);
    Ok(())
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
/// reader walks them (`ArchEntityData::typed_handles`): a fresh
/// record reader over the raw bytes, the record's common entity data
/// read first, so the entity's own handles (its owner, reactors,
/// extension dictionary and the like) are consumed before the walk
/// and the list is the class body's; each entry's span is what the
/// walk consumed. `None` when the record's bytes do not walk as this
/// crate reads them.
fn handle_entries(
    raw: &[u8],
    handle_bits: i64,
    version: Option<DxfVersion>,
    own: Handle,
) -> Option<Vec<HandleEntry>> {
    let version = version.unwrap_or(DxfVersion::AC1032);
    let objects = DwgObjectReader::new(Vec::new(), version, HashMap::new()).ok()?;
    let (type_code, mut reader) = objects.read_raw_record(raw, handle_bits).ok()?;
    objects.read_common_entity_data(&mut reader, type_code);
    reader.set_ref_handle(own.value());
    reader.check_error().ok()?;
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
/// pointer stored absolutely — and the edit rewrites exactly that
/// entry's value bytes in place, so the record keeps its length
/// (905 → 905 bytes in the capture) and the application's walk
/// carries the new handle as the label's `StyleId`. The record's
/// keys, settings, residual run and preview bitmap are not written:
/// the capture shows the application leaves them unchanged, and the
/// preview is the application save's own rewrite.
///
/// The reference is located by its place in the class body, never by
/// its value: the record's FOURTH walked class-body reference — the
/// one the application's walk reports as the label's `StyleId` (`9E0`
/// → `17F` over the capture's style edit). The crate's docs name this
/// slot the collector style's and the record's seventh the label
/// style's; the application's walks name them the other way round,
/// and the crossed names are kept as the reader's docs carry them.
/// The entry's form is kept: the same reference code and the same
/// byte count, so the record's bit width never changes.
///
/// Refused, by name: a `label` that is not a civil record or of
/// another class; a record that is not one this crate reads, does not
/// re-encode bit for bit, or whose class-body references do not walk;
/// a record carrying fewer than the four class-body references the
/// class writes, or whose fourth reference is not a hard pointer
/// stored in bytes — a form this writer does not rewrite; and a
/// `style` that would change the record's bit width (one needing more
/// bytes than the record stores the style in).
pub fn set_offset_elevation_label_style(
    doc: &mut CadDocument,
    label: Handle,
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
        let Some(entry) = entries.get(3) else {
            return Err(invalid(&format!(
                "the record carries {} class-body references, fewer than the four the class writes: a form this writer does not rewrite",
                entries.len()
            )));
        };
        if entry.kind != DwgReferenceType::HardPointer.code() || entry.byte_count == 0 {
            return Err(invalid(
                "the record's fourth reference — the label style's place — is not a hard pointer stored in bytes: a form this writer does not rewrite",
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

    use super::super::support::{hard_pointer, put_entity, soft_pointer, Body, Ref};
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
        stage_refs(record, |view, collector, style| {
            vec![
                soft_pointer(0),
                soft_pointer(0),
                soft_pointer(view),
                hard_pointer(collector),
                hard_pointer(view),
                soft_pointer(0),
                hard_pointer(0),
                hard_pointer(style),
            ]
        })
    }

    /// `stage_with` with the reference list the caller builds: the
    /// doc's next three handles name the section view, the collector
    /// style and the label style, as the create writer's do. The
    /// refusal cases that need another reference list stage through
    /// it.
    fn stage_refs(
        record: &LabelGroupRecord,
        refs: impl FnOnce(u64, u64, u64) -> Vec<Ref>,
    ) -> (CadDocument, Handle) {
        let mut doc = CadDocument::new();
        doc.version = DxfVersion::AC1032;
        ensure_civil(&mut doc).unwrap();
        let view = doc.allocate_handle().value();
        let collector = doc.allocate_handle().value();
        let style = doc.allocate_handle().value();
        let refs = refs(view, collector, style);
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

    /// The label's raw record bytes and the record's bit range in
    /// them (the range [`key_value_bits`] takes).
    fn record_bytes(doc: &CadDocument, h: Handle) -> (Vec<u8>, usize, usize) {
        match doc.get_entity(h) {
            Some(EntityType::Extended(x)) => match &x.data {
                ExtendedEntityData::Arch(a) => {
                    let (_, start, end) = a.label_group_record_at().expect("the record reads");
                    (a.raw_dwg_data.clone().unwrap_or_default(), start, end)
                }
                _ => panic!("the stage's label is a civil record"),
            },
            _ => panic!("the stage's label is in the drawing"),
        }
    }

    /// The stream's bit at `i` (most significant bit first).
    fn bit(data: &[u8], i: usize) -> u8 {
        (data[i / 8] >> (7 - i % 8)) & 1
    }

    #[test]
    fn a_decoy_double_is_left_alone() {
        // the settings' doubles carry both key values again: the scan
        // for the stored value would see several copies, the field
        // walk sees the two keys
        let mut record = offset_record();
        record.settings.doubles = [605.0, -25.0, 1.0 / 12.0, 1.0 / 6.0];
        let (mut doc, h) = stage_with(&record);
        let (before, start, end) = record_bytes(&doc, h);
        let len_before = record_len(&doc, h);
        set_offset_elevation_label_values(&mut doc, h, 42.5, 123.25).unwrap();
        let after_typed = typed(&doc, h).expect("the edited record still decodes");
        assert_eq!(after_typed.offset, 42.5, "the offset key carries the new value");
        assert_eq!(after_typed.elevation, 123.25, "the elevation key carries the new value");
        assert_eq!(
            after_typed.doubles.map(f64::to_bits),
            [605.0, -25.0, 1.0 / 12.0, 1.0 / 6.0].map(f64::to_bits),
            "the settings' doubles carry bit for bit — the decoys are not written"
        );
        assert_eq!(record_len(&doc, h), len_before, "the record keeps its length");
        let (after, start_after, end_after) = record_bytes(&doc, h);
        assert_eq!((start_after, end_after), (start, end), "the record's span carries");
        // every differing bit lies inside the two keys' 66-bit spans
        // the walk reports
        let labels = key_value_bits(&after, start, end).expect("the edited record walks");
        assert_eq!(labels.len(), 1, "one stored label");
        let spans: Vec<(usize, usize)> = labels[0].iter().map(|(_, at)| (*at, *at + 66)).collect();
        assert_eq!(spans.len(), 2, "the two keys' spans");
        assert_eq!(before.len(), after.len(), "the same length");
        for i in 0..before.len() * 8 {
            if bit(&before, i) != bit(&after, i) {
                assert!(
                    spans.iter().any(|(lo, hi)| i >= *lo && i < *hi),
                    "differing bit {i} lies outside the two keys' spans"
                );
            }
        }
    }

    #[test]
    fn the_walk_reports_the_keys_bd_bits() {
        let (doc, h) = stage();
        let (raw, start, end) = record_bytes(&doc, h);
        let labels = key_value_bits(&raw, start, end).expect("the record walks");
        assert_eq!(labels.len(), 1, "one stored label");
        let keys = &labels[0];
        assert_eq!(keys.len(), 2, "the two keys");
        assert_eq!(keys[0].0, ELEVATION, "stored order: the elevation key first");
        assert_eq!(keys[1].0, OFFSET, "stored order: the offset key second");
        let (elevation_form, elevation) = bd_at(&raw, keys[0].1).expect("the elevation key's BD");
        let (offset_form, offset) = bd_at(&raw, keys[1].1).expect("the offset key's BD");
        assert_eq!(elevation_form, BD_FULL, "the elevation key is a full-form BD");
        assert_eq!(offset_form, BD_FULL, "the offset key is a full-form BD");
        assert_eq!(
            elevation.to_bits(),
            605.0f64.to_bits(),
            "the walked BD holds the elevation bit for bit"
        );
        assert_eq!(
            offset.to_bits(),
            (-25.0f64).to_bits(),
            "the walked BD holds the offset bit for bit"
        );
        // The walk is the record's grammar alone: it gates no class
        // word (the word gate is the typed read's, `of_record`, run by
        // `qualify` before any write), so the unreadable stage's
        // record walks to the same two keys — its refusal is
        // `qualify`'s, not the walk's.
        let (doc2, h2) = stage_with(&unreadable_record());
        let (raw2, start2, end2) = record_bytes(&doc2, h2);
        let other = key_value_bits(&raw2, start2, end2).expect("the grammar walk does not gate the word");
        assert_eq!(other, labels, "the same two keys, by the grammar");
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
        // The canonical stage: the class's own eight references, the
        // collector style HARD at class slot 3 and the label style
        // HARD at class slot 7. The walk is the class body alone (the
        // record's common entity data is read first, as the reader
        // does), so the walked FOURTH entry — the slot the writer
        // rewrites — is the collector's reference.
        let (mut doc, h) = stage();
        let before = walked(&doc, h);
        let typed_before = typed(&doc, h).expect("the record decodes");
        let len_before = record_len(&doc, h);
        // the slot to rewrite: the record's FOURTH walked
        // reference — the label style's place, located by its place in
        // the class body, never by its value
        assert_eq!(before.len(), 8, "the class's eight references");
        assert_eq!(
            (before[3].code, before[3].kind),
            (5u8, DwgReferenceType::HardPointer.code()),
            "the stage's fourth reference is an absolute hard pointer"
        );
        assert!(
            before[3].byte_count > 0,
            "the stage's fourth reference is stored in bytes"
        );
        let slot = 3;
        let current = Handle::new(before[slot].value);
        let style = doc.allocate_handle();
        set_offset_elevation_label_style(&mut doc, h, style).unwrap();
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
        let (mut doc1, _h1) = stage();
        let r = set_offset_elevation_label_style(&mut doc1, Handle::new(0xDEAD), Handle::new(0x5422));
        assert!(matches!(r, Err(e) if e.to_string().contains("was not found")));
        // a record of the class that the reader does not read
        let (mut doc2, h2) = stage_with(&unreadable_record());
        let r = set_offset_elevation_label_style(&mut doc2, h2, Handle::new(0x5422));
        assert!(matches!(r, Err(e) if e.to_string().contains("not one this crate reads")));
        // a record whose fourth reference is not a hard pointer stored
        // in bytes: a soft pointer at class slot 3, the other seven
        // references as the class writes them
        let (mut doc3, h3) = stage_refs(&offset_record(), |view, collector, style| {
            vec![
                soft_pointer(0),
                soft_pointer(0),
                soft_pointer(view),
                soft_pointer(collector),
                hard_pointer(view),
                soft_pointer(0),
                hard_pointer(0),
                hard_pointer(style),
            ]
        });
        let r = set_offset_elevation_label_style(&mut doc3, h3, Handle::new(0x5422));
        assert!(matches!(r, Err(e) if e.to_string().contains("fourth reference")));
        // a record carrying fewer than the four references the class
        // writes: three class-body references, no fourth to locate
        let (mut doc4, h4) = stage_refs(&offset_record(), |view, _collector, _style| {
            vec![soft_pointer(0), soft_pointer(0), soft_pointer(view)]
        });
        let r = set_offset_elevation_label_style(&mut doc4, h4, Handle::new(0x5422));
        assert!(matches!(r, Err(e) if e.to_string().contains("fewer than the four")));
        // a style that would change the record's bit width: the
        // canonical stage, whose fourth reference — the collector's —
        // is stored in one byte (asserted below, as measured)
        let (mut doc5, h5) = stage();
        let width = walked(&doc5, h5)[3].byte_count as usize;
        assert!(
            width < 8,
            "the stage's fourth reference is stored in fewer than eight bytes"
        );
        let style = Handle::new(1u64 << (width.min(7) * 8));
        let r = set_offset_elevation_label_style(&mut doc5, h5, style);
        assert!(matches!(r, Err(e) if e.to_string().contains("would change the record's bit width")));
    }

    #[test]
    fn the_walk_is_the_readers_list() {
        // The writer's walk opens the record the way the reader does
        // (`ArchEntityData::typed_handles`): the record's common
        // entity data is read first, so the walked list is the class
        // body, entry for entry the reader's list. Without the common
        // data the staged record walks as ten — the entity's own
        // standard entries precede the eight class references.
        let (doc, h) = stage();
        let a = match doc.get_entity(h) {
            Some(EntityType::Extended(x)) => match &x.data {
                ExtendedEntityData::Arch(a) => a,
                _ => panic!("the stage's label is a civil record"),
            },
            _ => panic!("the stage's label is in the drawing"),
        };
        let readers = a.typed_handles();
        let entries = walked(&doc, h);
        assert_eq!(
            entries.len(),
            readers.len(),
            "the walk is the reader's list"
        );
        assert_eq!(entries.len(), 8, "the class's eight references");
        for (i, entry) in entries.iter().enumerate() {
            assert_eq!(
                (entry.value, entry.kind),
                readers[i],
                "reference {i} is the reader's (value, kind)"
            );
        }
        // the fourth reference is the collector style's, the seventh
        // the label style's — both stored absolutely
        assert_eq!(
            (entries[3].code, entries[3].kind, entries[3].value),
            (5u8, DwgReferenceType::HardPointer.code(), readers[3].0),
            "the fourth reference is the collector's hard pointer"
        );
        assert_eq!(
            (entries[7].code, entries[7].kind, entries[7].value),
            (5u8, DwgReferenceType::HardPointer.code(), readers[7].0),
            "the seventh reference is the label style's"
        );
    }
}
