//! The catchment area label's edit writers — the application's edits
//! of a catchment's area label (`AECC_CATCHMENTAREA_LABEL`, the
//! application's `AeccDbCatchmentAreaLabel`): the label's removal, the
//! label's flip and the label's drag.
//!
//! The captured application form (the bandcatchedit capture, Civil 3D
//! 2027, the user's delete of a catchment's area label on a scratch
//! copy of the tutorial corpus's Grading-3 round): the label's entity
//! disappears and nothing else changes — no tombstone, no empty group
//! (the class stores one label per entity, not a group's set), and no
//! back-reference repair. What the deleted record named is one-sided:
//! its handle stream carries the labelled catchment soft and hard (the
//! hard slot is its owner) and the label's collector style hard, while
//! the catchment does not name its labels (its references are its
//! group container and its label style), so the deletion leaves no
//! dangling reference behind.
//!
//! The captured flip (the catchuseries capture, Civil 3D 2027, stages
//! `P3_catchu_3.dwg` → `P4_catchu_4.dwg`, the flip of the label whose
//! text is overridden; the lane's `out/a0/A0.md` characterizes it):
//! the flip is the label's own override block — properties `{id 6,
//! set C0 0C, byte 1}` in a block that precedes the label's other
//! override blocks — and the handle stream takes the captured null
//! anchor pair (soft 0, hard 0) in the position the block order names:
//! the stream is the five base pairs, then one null soft separator and
//! one anchor pair per override block in block order (the flip's
//! `(0,5)`; the text block's is its style hard). Everything else of
//! the record carries: the stored location (in the class run), the
//! keys, ids, node heads, texts, settings, handle, owner, layer and
//! graphic image.
//!
//! Each record is qualified first (all-or-nothing; nothing is written
//! before the qualification): it must be a catchment area label the
//! typed reader reads ([`super::super::catchment_area_label`]) and its
//! record must re-encode bit for bit.

use super::support::{invalid, put_entity, soft_pointer, Body, hard_pointer};
use crate::classes::aec::civil::labels::{LabelGroupRecord, LabelOverride, LabelOverrideBlock, LabelProperty, LabelValue};
use crate::entities::{EntityCommon, EntityType, ExtendedEntityData};
use crate::error::DxfError;
use crate::objects::ObjectType;
use crate::types::Handle;
use crate::CadDocument;

/// The record's bits re-encode from `data` exactly (the writers'
/// qualification: an edit is made only over a record this crate
/// reproduces bit for bit).
fn reencodes(data: &[u8], record: &LabelGroupRecord, start: usize, end: usize) -> bool {
    let out = record.encoded();
    let nbits = end - start;
    out.len() * 8 >= nbits
        && (0..nbits).all(|i| (out[i / 8] >> (7 - i % 8)) & 1 == (data[(start + i) / 8] >> (7 - (start + i) % 8)) & 1)
}

/// A qualified label: everything the state writers rewrite, read
/// all-or-nothing (nothing is written before the qualification).
struct QualifiedLabel {
    common: EntityCommon,
    record: LabelGroupRecord,
    /// The handle stream (handle, code) pairs, in stream order.
    refs: Vec<(u64, u8)>,
    strings: Vec<String>,
    dxf: String,
}

/// Qualifies `label` for a state edit: a catchment area label the
/// typed reader reads, whose record re-encodes bit for bit, storing
/// the class's one label per record, over a reference list in the
/// base form.
fn qualify(doc: &CadDocument, label: Handle) -> Result<QualifiedLabel, DxfError> {
    let Some(EntityType::Extended(x)) = doc.get_entity(label) else {
        return Err(invalid("the catchment area label was not found"));
    };
    let ExtendedEntityData::Civil(a) = &x.data else {
        return Err(invalid("the record is not a catchment area label"));
    };
    if a.dxf_name != "AECC_CATCHMENTAREA_LABEL" {
        return Err(invalid("the record is not a catchment area label"));
    }
    let data = a.raw_dwg_data.clone().unwrap_or_default();
    if a.catchment_area_label().is_none() {
        return Err(invalid("the catchment area label's record is not one this crate reads"));
    }
    let Some((record, start, end)) = a.label_group_record_at() else {
        return Err(invalid("the catchment area label's record is not one this crate reads"));
    };
    if !reencodes(&data, &record, start, end) {
        return Err(invalid("the catchment area label's record does not re-encode bit for bit"));
    }
    if record.labels.len() != 1 {
        return Err(invalid("the record does not store the class's one label per record"));
    }
    let refs = a.typed_handles();
    if base_pairs(&refs).is_none() {
        return Err(invalid("the record's reference list is not a catchment area label's base form"));
    }
    Ok(QualifiedLabel { common: x.common.clone(), record, refs, strings: a.decode().strings, dxf: a.dxf_name.clone() })
}

/// The reference stream's base form (the class's own reader's layout,
/// the application-added record's): two null soft slots, the labelled
/// catchment's soft, the label's collector style hard and the
/// catchment's hard — the five pairs before any override's own.
fn base_pairs(refs: &[(u64, u8)]) -> Option<Vec<(u64, u8)>> {
    if refs.len() < 5
        || refs[0] != (0, 4)
        || refs[1] != (0, 4)
        || refs[2].1 != 4
        || refs[3].1 != 5
        || refs[4].1 != 5
    {
        return None;
    }
    Some(refs[..5].to_vec())
}

/// The text component style's handle: the `AECC_LABEL_TEXT_STYLE`
/// object the label's collector style (`style`) owns — exactly one of
/// the objects the collector style hard-points names it its owner.
fn text_style_handle(doc: &CadDocument, style: u64) -> Option<u64> {
    let refs = match doc.objects.get(&Handle::new(style)) {
        Some(ObjectType::Civil(a)) => a.typed_handles(),
        _ => return None,
    };
    let mut found = None;
    for (h, code) in refs {
        if code != 5 || h == 0 {
            continue;
        }
        if let Some(ObjectType::Civil(a)) = doc.objects.get(&Handle::new(h)) {
            if a.dxf_name == "AECC_LABEL_TEXT_STYLE" && a.owner.value() == style {
                if found.is_some() {
                    return None;
                }
                found = Some(h);
            }
        }
    }
    found
}

/// The stream the record's blocks carry: the base five, then — when
/// any block exists — one null soft separator and one anchor pair per
/// block in block order, `(0, 5)` for a value block and the text
/// style's hard pair for a text block. The catchuseries lane's A0
/// classification of the three captured transitions (`out/a0/A0.md`).
/// `None` when a text block's style handle is not resolvable.
fn expected_stream(base: &[(u64, u8)], blocks: &[LabelOverrideBlock], text_style: Option<u64>) -> Option<Vec<(u64, u8)>> {
    let mut out = base.to_vec();
    if blocks.is_empty() {
        return Some(out);
    }
    out.push((0, 4));
    for block in blocks {
        if block.properties.iter().any(|p| matches!(p.value, LabelValue::Text(_))) {
            out.push((text_style?, 5));
        } else {
            out.push((0, 5));
        }
    }
    Some(out)
}

/// Flips an existing catchment's area label (`label`) — the
/// application's flip of such a label (`flipped` true; clearing a flip
/// is not a captured application form and is refused). The captured
/// application form (the catchuseries capture, stages
/// `P3_catchu_3.dwg` → `P4_catchu_4.dwg`, the flip of the label whose
/// text is overridden) stores the flip as the label's own override
/// block — properties `{id 6, set C0 0C, byte 1}` in a block that
/// precedes the label's other override blocks — and takes the captured
/// null anchor pair (soft 0, hard 0) in the stream position the block
/// order names. The application walks `Flipped = true` from the
/// block's presence; no flag bit is written.
///
/// A flip of a label that carries no override is not an application
/// stage; this writer builds it with the same block grammar the
/// captured from-empty drag stores (the anchor pair appended after the
/// base five) — the doc says so, and the proof tests cover the
/// captured form. A second flip of an already-flipped label is not a
/// captured form — refused by name.
///
/// The record is qualified first (all-or-nothing; nothing is written
/// before the qualification): it must be a catchment area label the
/// typed reader reads, its record must re-encode bit for bit, and its
/// reference list must be exactly the stream the blocks' grammar
/// carries.
///
/// Refused, by name: a `label` that is not a civil record; a record of
/// another class; a record that is not one the typed reader reads or
/// does not re-encode bit for bit; a record that stores not exactly
/// the class's one label; a reference list that is not the captured
/// grammar; `flipped = false`; a label that already carries the flip
/// block; a label whose text block's style object cannot be resolved.
pub fn flip_catchment_area_label(doc: &mut CadDocument, label: Handle, flipped: bool) -> Result<(), DxfError> {
    if !flipped {
        return Err(invalid(
            "clearing the flip is not a captured application form (the captured flip is false to true)",
        ));
    }
    let q = qualify(doc, label)?;
    let label_ = &q.record.labels[0];
    if label_.overrides.iter().any(|o| o.blocks.iter().any(|b| b.properties.iter().any(|p| p.id == 6))) {
        return Err(invalid(
            "the label already carries the flip block — the application's second flip is not a captured form",
        ));
    }
    if label_.overrides.len() > 1 {
        return Err(invalid("the label carries more than one override — not a captured form"));
    }
    let blocks: Vec<LabelOverrideBlock> = label_.overrides.first().map(|o| o.blocks.clone()).unwrap_or_default();
    let has_text = blocks.iter().any(|b| b.properties.iter().any(|p| matches!(p.value, LabelValue::Text(_))));
    let text_style = if has_text {
        let style = q.refs[3].0;
        Some(text_style_handle(doc, style).ok_or_else(|| {
            invalid("the label's collector style's text component object was not found — the record's reference stream cannot be qualified")
        })?)
    } else {
        None
    };
    let base = base_pairs(&q.refs).ok_or_else(|| invalid("the record's reference list is not a catchment area label's base form"))?;
    if expected_stream(&base, &blocks, text_style).as_deref() != Some(q.refs.as_slice()) {
        return Err(invalid(
            "the record's reference list does not match the captured stream grammar for its override blocks",
        ));
    }
    let mut new_blocks = blocks;
    new_blocks.insert(
        0,
        LabelOverrideBlock {
            words: (0, 0),
            bits: 0b00,
            rc: 8,
            properties: vec![LabelProperty { id: 6, set: 0xCC0, value: LabelValue::Byte(1) }],
        },
    );
    let new_refs = expected_stream(&base, &new_blocks, text_style)
        .ok_or_else(|| invalid("the label's collector style's text component object was not found"))?;
    let mut record = q.record;
    match record.labels[0].overrides.first_mut() {
        Some(o) => o.blocks = new_blocks,
        None => record.labels[0].overrides.push(LabelOverride { blocks: new_blocks }),
    }
    let refs = new_refs
        .iter()
        .map(|r| if r.1 == 5 { hard_pointer(r.0) } else { soft_pointer(r.0) })
        .collect();
    put_entity(doc, &q.dxf, q.common, |w| super::super::labels::write_record(w, &record), Body {
        refs,
        strings: q.strings,
    })?;
    Ok(())
}

/// Removes an existing catchment's area label (`label`) from the
/// drawing — the application's deletion of such a label. The capture
/// (the bandcatchedit pair) shows what that leaves in the file: the
/// label's entity disappears and nothing else changes; the catchment
/// keeps its record (its references do not name the label), so no
/// repair is written and no other record is removed.
///
/// Refused, by name: a `label` that is not a civil record; a record of
/// another class; a record that is not one the typed reader reads or
/// does not re-encode bit for bit.
pub fn remove_catchment_area_label(doc: &mut CadDocument, label: Handle) -> Result<(), DxfError> {
    {
        let Some(EntityType::Extended(x)) = doc.get_entity(label) else {
            return Err(invalid("the catchment area label was not found"));
        };
        let ExtendedEntityData::Civil(a) = &x.data else {
            return Err(invalid("the record is not a catchment area label"));
        };
        if a.dxf_name != "AECC_CATCHMENTAREA_LABEL" {
            return Err(invalid("the record is not a catchment area label"));
        }
        let data = a.raw_dwg_data.clone().unwrap_or_default();
        if a.catchment_area_label().is_none() {
            return Err(invalid("the catchment area label's record is not one this crate reads"));
        }
        let Some((record, start, end)) = a.label_group_record_at() else {
            return Err(invalid("the catchment area label's record is not one this crate reads"));
        };
        if !reencodes(&data, &record, start, end) {
            return Err(invalid("the catchment area label's record does not re-encode bit for bit"));
        }
    }
    if doc.remove_entity(label).is_none() {
        return Err(invalid("the catchment area label was not found"));
    }
    Ok(())
}

/// Drags an existing catchment's area label (`label`) to `location` —
/// the application's drag of such a label (the catchuseries capture,
/// stages `P2_catchu_2.dwg` → `P3_catchu_3.dwg`, the drag of the
/// untouched label; the lane's `out/a0/A0.md` characterizes it). The
/// captured form stores the drag as the label's own override block —
/// properties `{id 2, set C0 0C, three BD, the dragged offset}` in a
/// block appended after the label's other override blocks — and takes
/// the captured null anchor pair (soft 0, hard 0) after the stream's
/// separator, the stream being the five base pairs, then one null soft
/// separator and the block's anchor.
///
/// The offset is derived. The walked `LabelLocation` the caller names
/// is not stored: the record keeps its stored base — the class run's
/// full-form bit doubles (x at run bit 0, y at run bit 66, z the 0.0
/// short form at run bit 132) — and the writer writes
/// `offset = location − base`, the triple the application walks the
/// location back from (`LabelLocation = base + DraggedOffset`); the
/// `Dragged` state is the block's presence, no flag bit is written.
///
/// The application's save also re-renders the label's preview image
/// and rewrites its render state; those bytes are not the record's
/// stored state and this writer does not render — the proof names the
/// preview zones (A0's classification of the transition) as the only
/// differences it allows.
///
/// A drag of a label that carries an override is not a captured
/// application form — refused by name (the captured drag's label is
/// untouched; the application's drag of an already-overridden label is
/// not a stage).
///
/// The record is qualified first (all-or-nothing; nothing is written
/// before the qualification): it must be a catchment area label the
/// typed reader reads, its record must re-encode bit for bit, its
/// stored base must be the captured run form, and its reference list
/// must be exactly the base five pairs.
///
/// Refused, by name: a `label` that is not a civil record; a record of
/// another class; a record that is not one the typed reader reads or
/// does not re-encode bit for bit; a record that stores not exactly
/// the class's one label; a reference list that is not the base form;
/// a `location` (or the derived offset) that is not finite; a stored
/// base that is not the captured run form (a full-form x and y and the
/// 0.0 short-form z); a label that already carries an override.
pub fn drag_catchment_area_label(doc: &mut CadDocument, label: Handle, location: [f64; 3]) -> Result<(), DxfError> {
    if !location.iter().all(|v| v.is_finite()) {
        return Err(invalid(
            "the drag location is not finite — the record's reader would not read back what this writer writes",
        ));
    }
    let q = qualify(doc, label)?;
    let label_ = &q.record.labels[0];
    if !label_.overrides.is_empty() {
        return Err(invalid(
            "the label already carries an override — the application's drag of an already-overridden label is not a captured form",
        ));
    }
    let base = stored_base(&q.record.residual, q.record.residual_bits).ok_or_else(|| {
        invalid(
            "the record's stored base location is not the captured run form (full-form x and y at run bits 0 and 66, the 0.0 short-form z at run bit 132)",
        )
    })?;
    let offset = [location[0] - base[0], location[1] - base[1], location[2] - base[2]];
    if !offset.iter().all(|v| v.is_finite()) {
        return Err(invalid(
            "the derived drag offset is not finite — the record's reader would not read back what this writer writes",
        ));
    }
    let base = base_pairs(&q.refs).ok_or_else(|| invalid("the record's reference list is not a catchment area label's base form"))?;
    if q.refs.len() != base.len() {
        return Err(invalid(
            "the record's reference list is not the base form — it carries pairs beyond the base five",
        ));
    }
    let mut record = q.record;
    record.labels[0].overrides.push(LabelOverride {
        blocks: vec![LabelOverrideBlock {
            words: (0, 0),
            bits: 0b00,
            rc: 8,
            properties: vec![LabelProperty { id: 2, set: 0xCC0, value: LabelValue::Offset(offset) }],
        }],
    });
    let mut refs: Vec<_> = q
        .refs
        .iter()
        .map(|r| if r.1 == 5 { hard_pointer(r.0) } else { soft_pointer(r.0) })
        .collect();
    refs.push(soft_pointer(0));
    refs.push(hard_pointer(0));
    put_entity(doc, &q.dxf, q.common, |w| super::super::labels::write_record(w, &record), Body {
        refs,
        strings: q.strings,
    })?;
    Ok(())
}

/// The class run's stored base location: the full-form bit double at
/// `bit` in `data` (the 0b00 selector and the 64-bit little-endian
/// value after it).
fn full_bd(data: &[u8], bit: usize) -> Option<f64> {
    if bit + 66 > data.len() * 8 {
        return None;
    }
    for i in 0..2 {
        if (data[(bit + i) / 8] >> (7 - (bit + i) % 8)) & 1 != 0 {
            return None;
        }
    }
    let mut bytes = [0u8; 8];
    for i in 0..64 {
        if (data[(bit + 2 + i) / 8] >> (7 - (bit + 2 + i) % 8)) & 1 == 1 {
            bytes[i / 8] |= 1 << (7 - i % 8);
        }
    }
    Some(f64::from_le_bytes(bytes))
}

/// The stored base location of the class run (`residual`, `bits` long):
/// x at run bit 0 and y at run bit 66 as full-form bit doubles, z the
/// `0b10` short form (the 0.0) at run bit 132 — the captured form in
/// all four stages and both labels (the lane's `out/a0/A0.md`). `None`
/// on any other form.
fn stored_base(residual: &[u8], bits: usize) -> Option<[f64; 3]> {
    if bits < 134 {
        return None;
    }
    let x = full_bd(residual, 0)?;
    let y = full_bd(residual, 66)?;
    let z_selector = ((residual[132 / 8] >> (7 - 132 % 8)) & 1) << 1 | ((residual[133 / 8] >> (7 - 133 % 8)) & 1);
    if z_selector != 0b10 {
        return None;
    }
    Some([x, y, 0.0])
}

/// Overrides the text of an existing catchment's area label (`label`)
/// with `text` — the application's text override of such a label (the
/// catchuseries capture, stages `P1_catchu_1.dwg` → `P2_catchu_2.dwg`,
/// the override of the untouched label with `AREA-X`; the lane's
/// `out/a0/A0.md` characterizes it). The captured form stores the
/// override as the label's own override block — properties `{id 44,
/// set C0 0C, the overridden text}` and `{id 42, set C0 0C, byte 1}`
/// in one rc-16 block appended after the label's other override
/// blocks, the stored text in the class's own encoding and carrying
/// the NUL terminator the application stores — and takes the text
/// component style's hard pair after the stream's separator, the
/// stream being the five base pairs, then one null soft separator and
/// the text style's hard pair. The text style is the
/// `AECC_LABEL_TEXT_STYLE` object the label's collector style (the
/// stream's fourth base pair) owns — the resolution refuses when the
/// objects do not name exactly one.
///
/// Clearing an override is not this function's: no application stage
/// proves it, and the captured form's label carries no override — a
/// label that already carries one is refused by name.
///
/// The record is qualified first (all-or-nothing; nothing is written
/// before the qualification): it must be a catchment area label the
/// typed reader reads, its record must re-encode bit for bit, and its
/// reference list must be exactly the base five pairs.
///
/// Refused, by name: an empty `text`; a `label` that is not a civil
/// record; a record of another class; a record that is not one the
/// typed reader reads or does not re-encode bit for bit; a record that
/// stores not exactly the class's one label; a reference list that is
/// not the base form; a label that already carries an override; a
/// label whose collector style's text component object cannot be
/// resolved to exactly one.
pub fn set_catchment_area_label_text_override(doc: &mut CadDocument, label: Handle, text: &str) -> Result<(), DxfError> {
    if text.is_empty() {
        return Err(invalid("an empty text override is refused — the application's clearing of an override is not a captured form"));
    }
    let q = qualify(doc, label)?;
    let label_ = &q.record.labels[0];
    if !label_.overrides.is_empty() {
        return Err(invalid(
            "the label already carries an override — the application's override of an already-overridden label (and the clearing of one) is not a captured form",
        ));
    }
    let style = q.refs[3].0;
    let text_style = text_style_handle(doc, style).ok_or_else(|| {
        invalid("the label's collector style's text component object was not found (not resolved to exactly one) — the override's style pair cannot be written")
    })?;
    let base = base_pairs(&q.refs).ok_or_else(|| invalid("the record's reference list is not a catchment area label's base form"))?;
    if q.refs.len() != base.len() {
        return Err(invalid(
            "the record's reference list is not the base form — it carries pairs beyond the base five",
        ));
    }
    let mut record = q.record;
    let new_blocks = vec![LabelOverrideBlock {
        words: (0, 0),
        bits: 0b00,
        rc: 16,
        properties: vec![
            LabelProperty { id: 44, set: 0xCC0, value: LabelValue::Text(format!("{text}\0")) },
            LabelProperty { id: 42, set: 0xCC0, value: LabelValue::Byte(1) },
        ],
    }];
    let new_refs = expected_stream(&base, &new_blocks, Some(text_style))
        .ok_or_else(|| invalid("the label's collector style's text component object was not found"))?;
    record.labels[0].overrides.push(LabelOverride { blocks: new_blocks });
    let refs = new_refs
        .iter()
        .map(|r| if r.1 == 5 { hard_pointer(r.0) } else { soft_pointer(r.0) })
        .collect();
    put_entity(doc, &q.dxf, q.common, |w| super::super::labels::write_record(w, &record), Body {
        refs,
        strings: q.strings,
    })?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::classes::aec::civil::{ensure_civil, KeyValue, LabelGroupLabel, LabelGroupSettings, LabelNode};
    use crate::io::dwg::{DwgReader, DwgWriter};
    use crate::types::DxfVersion;

    fn drawing() -> CadDocument {
        let mut doc = CadDocument::new();
        doc.version = DxfVersion::AC1032;
        ensure_civil(&mut doc).unwrap();
        doc
    }

    fn roundtrip(doc: &CadDocument, tag: &str) -> CadDocument {
        let path = std::env::temp_dir().join(format!("rt_catchment_edit_{tag}_{}.dwg", std::process::id()));
        DwgWriter::write_to_file(&path, doc).unwrap();
        let back = DwgReader::from_file(&path).unwrap().read().unwrap();
        std::fs::remove_file(&path).unwrap();
        back
    }

    /// A crate-built catchment area label over the class's recorded
    /// form (the application-added record's fields: the keyless label,
    /// the one reference key, the carried class run).
    fn add_label(doc: &mut CadDocument, handle: u64) -> Handle {
        let record = LabelGroupRecord {
            tag: 0b01_0010,
            tag_bits: None,
            guid: [0; 16],
            word: 0x00FF_FFFF,
            bits: 0b010,
            form_byte: None,
            class_word: 0x1002_5F04,
            labels: vec![LabelGroupLabel {
                node: LabelNode { keys: Vec::new(), head: (0, 1, 0x14000), ids: Vec::new(), nested: Vec::new() },
                overrides: Vec::new(),
            }],
            settings: LabelGroupSettings {
                keys: vec![(0x0F00_B590, KeyValue::None)],
                words: (69, 1),
                doubles: [0.0, 0.0, 1.0 / 12.0, 1.0 / 6.0],
                stagger: 0,
            },
            residual: residual_with_captured_z_selector(),
            residual_bits: 135,
            close: false,
        };
        let common = EntityCommon { handle: Handle::new(handle), ..EntityCommon::default() };
        put_entity(
            doc,
            "AECC_CATCHMENTAREA_LABEL",
            common,
            |w| super::super::super::labels::write_record(w, &record),
            Body {
                refs: vec![
                    soft_pointer(0),
                    soft_pointer(0),
                    soft_pointer(0x202F),
                    hard_pointer(0x190D),
                    hard_pointer(0x202F),
                ],
                strings: vec!["AeccImpCatchmentAreaLabel".to_string(), String::new(), String::new(), String::new()],
            },
        )
        .unwrap()
    }

    /// The class run the synthetic records carry: all-zero (so the
    /// stored base decodes as 0, 0) with the captured 0.0 short-form z
    /// selector at run bit 132.
    fn residual_with_captured_z_selector() -> Vec<u8> {
        let mut residual = vec![0u8; 17];
        residual[16] = 0x08;
        residual
    }

    fn count(doc: &CadDocument) -> usize {
        doc.entities()
            .filter_map(|e| match e {
                EntityType::Extended(x) => match &x.data {
                    ExtendedEntityData::Civil(a) if a.dxf_name == "AECC_CATCHMENTAREA_LABEL" => Some(()),
                    _ => None,
                },
                _ => None,
            })
            .count()
    }

    fn typed_of(doc: &CadDocument, handle: Handle) -> crate::classes::aec::civil::CatchmentAreaLabel {
        match doc.get_entity(handle) {
            Some(EntityType::Extended(x)) => match &x.data {
                ExtendedEntityData::Civil(a) => a.catchment_area_label().expect("the label reads"),
                _ => panic!("not arch"),
            },
            _ => panic!("missing"),
        }
    }

    /// A created label's removal leaves every other record: the record
    /// set loses exactly the label (the captured application form).
    #[test]
    fn a_created_label_is_removed_alone() {
        let mut doc = drawing();
        let first = add_label(&mut doc, 0x9001);
        let second = add_label(&mut doc, 0x9002);
        assert_eq!(count(&doc), 2);
        remove_catchment_area_label(&mut doc, first).unwrap();
        assert_eq!(count(&doc), 1, "only the removed label's record is gone");
        let back = roundtrip(&doc, "remove-alone");
        assert_eq!(count(&back), 1);
        // The surviving label reads back (its record round-trips).
        match back.get_entity(second) {
            Some(EntityType::Extended(x)) => match &x.data {
                ExtendedEntityData::Civil(a) => {
                    assert!(a.catchment_area_label().is_some(), "the surviving label reads");
                }
                _ => panic!("not arch"),
            },
            _ => panic!("the surviving label is gone"),
        }
    }

    /// The removal writer refuses by name: a handle that is not a
    /// civil record, a record of another class, and a record that does
    /// not re-encode bit for bit.
    #[test]
    fn the_removal_refuses_by_name() {
        let mut doc = drawing();
        let label = add_label(&mut doc, 0x9003);
        assert!(matches!(remove_catchment_area_label(&mut doc, Handle::new(0xDEAD)), Err(_)));
        // A corrupted record fails the bit-exact qualification and is
        // not removed.
        let mut raw = match doc.get_entity(label) {
            Some(EntityType::Extended(x)) => match &x.data {
                ExtendedEntityData::Civil(a) => a.raw_dwg_data.clone().unwrap(),
                _ => panic!("not arch"),
            },
            _ => panic!("missing"),
        };
        let (_, start, _) = match doc.get_entity(label) {
            Some(EntityType::Extended(x)) => match &x.data {
                ExtendedEntityData::Civil(a) => a.label_group_record_at().unwrap(),
                _ => panic!("not arch"),
            },
            _ => panic!("missing"),
        };
        let bit = start + 300;
        raw[bit / 8] ^= 1 << (7 - bit % 8);
        match doc.get_entity_mut(label) {
            Some(EntityType::Extended(x)) => match &mut x.data {
                ExtendedEntityData::Civil(a) => a.raw_dwg_data = Some(raw),
                _ => panic!("not arch"),
            },
            _ => panic!("missing"),
        }
        assert!(matches!(remove_catchment_area_label(&mut doc, label), Err(_)));
        assert_eq!(count(&doc), 1, "nothing is removed when the qualification fails");
    }

    /// A created label's flip builds the captured block grammar: the
    /// id-6 block first, the null anchor pair appended after the base
    /// five, and the flip survives the save.
    #[test]
    fn a_flip_of_a_created_label_carries_the_block() {
        let mut doc = drawing();
        let label = add_label(&mut doc, 0x9004);
        flip_catchment_area_label(&mut doc, label, true).unwrap();
        let typed = typed_of(&doc, label);
        assert_eq!(typed.overrides.len(), 1, "one override");
        assert_eq!(typed.overrides[0].blocks.len(), 1, "one block");
        assert_eq!(
            typed.overrides[0].blocks[0].properties,
            vec![LabelProperty { id: 6, set: 0xCC0, value: LabelValue::Byte(1) }]
        );
        let refs = match doc.get_entity(label) {
            Some(EntityType::Extended(x)) => match &x.data {
                ExtendedEntityData::Civil(a) => a.typed_handles(),
                _ => panic!("not arch"),
            },
            _ => panic!("missing"),
        };
        assert_eq!(
            refs,
            vec![(0, 4), (0, 4), (0x202F, 4), (0x190D, 5), (0x202F, 5), (0, 4), (0, 5)],
            "the captured anchor pair is appended"
        );
        let back = roundtrip(&doc, "flip-created");
        let back_typed = typed_of(&back, label);
        assert_eq!(back_typed.overrides, typed.overrides, "the flip survives the save");
        let back_refs = match back.get_entity(label) {
            Some(EntityType::Extended(x)) => match &x.data {
                ExtendedEntityData::Civil(a) => a.typed_handles(),
                _ => panic!("not arch"),
            },
            _ => panic!("missing"),
        };
        assert_eq!(back_refs, refs, "the anchor pair survives the save");
    }

    /// The flip writer refuses by name: clearing, a second flip, a
    /// handle that is not a civil record, and a record that does not
    /// re-encode bit for bit.
    #[test]
    fn the_flip_refuses_by_name() {
        let mut doc = drawing();
        let label = add_label(&mut doc, 0x9005);
        assert!(matches!(flip_catchment_area_label(&mut doc, label, false), Err(DxfError::Parse(_))));
        assert!(matches!(flip_catchment_area_label(&mut doc, Handle::new(0xDEAD), true), Err(DxfError::Parse(_))));
        flip_catchment_area_label(&mut doc, label, true).unwrap();
        assert!(matches!(flip_catchment_area_label(&mut doc, label, true), Err(DxfError::Parse(_))), "a second flip");
        // A corrupted record fails the bit-exact qualification.
        let mut doc2 = drawing();
        let label2 = add_label(&mut doc2, 0x9006);
        let mut raw = match doc2.get_entity(label2) {
            Some(EntityType::Extended(x)) => match &x.data {
                ExtendedEntityData::Civil(a) => a.raw_dwg_data.clone().unwrap(),
                _ => panic!("not arch"),
            },
            _ => panic!("missing"),
        };
        let start = match doc2.get_entity(label2) {
            Some(EntityType::Extended(x)) => match &x.data {
                ExtendedEntityData::Civil(a) => a.label_group_record_at().unwrap().1,
                _ => panic!("not arch"),
            },
            _ => panic!("missing"),
        };
        let bit = start + 300;
        raw[bit / 8] ^= 1 << (7 - bit % 8);
        match doc2.get_entity_mut(label2) {
            Some(EntityType::Extended(x)) => match &mut x.data {
                ExtendedEntityData::Civil(a) => a.raw_dwg_data = Some(raw),
                _ => panic!("not arch"),
            },
            _ => panic!("missing"),
        }
        assert!(matches!(flip_catchment_area_label(&mut doc2, label2, true), Err(DxfError::Parse(_))));
    }

    /// A drag of a created label stores the derived offset triple (the
    /// synthetic base is 0, 0, 0, so the offset is the location) and
    /// the captured anchor pair, and the drag survives the save.
    #[test]
    fn a_drag_of_a_created_label_carries_the_offset() {
        let mut doc = drawing();
        let label = add_label(&mut doc, 0x9007);
        drag_catchment_area_label(&mut doc, label, [10.0, 0.0, 0.0]).unwrap();
        let typed = typed_of(&doc, label);
        assert_eq!(typed.overrides.len(), 1, "one override");
        assert_eq!(typed.overrides[0].blocks.len(), 1, "one block");
        assert_eq!(
            typed.overrides[0].blocks[0].properties,
            vec![LabelProperty { id: 2, set: 0xCC0, value: LabelValue::Offset([10.0, 0.0, 0.0]) }]
        );
        let refs = match doc.get_entity(label) {
            Some(EntityType::Extended(x)) => match &x.data {
                ExtendedEntityData::Civil(a) => a.typed_handles(),
                _ => panic!("not arch"),
            },
            _ => panic!("missing"),
        };
        assert_eq!(
            refs,
            vec![(0, 4), (0, 4), (0x202F, 4), (0x190D, 5), (0x202F, 5), (0, 4), (0, 5)],
            "the captured anchor pair is appended after the separator"
        );
        let back = roundtrip(&doc, "drag-created");
        let back_typed = typed_of(&back, label);
        assert_eq!(back_typed.overrides, typed.overrides, "the drag survives the save");
        let back_refs = match back.get_entity(label) {
            Some(EntityType::Extended(x)) => match &x.data {
                ExtendedEntityData::Civil(a) => a.typed_handles(),
                _ => panic!("not arch"),
            },
            _ => panic!("missing"),
        };
        assert_eq!(back_refs, refs, "the anchor pair survives the save");
    }

    /// The drag writer refuses by name: a handle that is not a civil
    /// record, a non-finite location, a label that already carries an
    /// override (the flip's block), and a second drag.
    #[test]
    fn the_drag_refuses_by_name() {
        let mut doc = drawing();
        let label = add_label(&mut doc, 0x9008);
        assert!(matches!(drag_catchment_area_label(&mut doc, Handle::new(0xDEAD), [0.0; 3]), Err(DxfError::Parse(_))));
        assert!(matches!(drag_catchment_area_label(&mut doc, label, [f64::NAN, 0.0, 0.0]), Err(DxfError::Parse(_))));
        drag_catchment_area_label(&mut doc, label, [10.0, 0.0, 0.0]).unwrap();
        assert!(
            matches!(drag_catchment_area_label(&mut doc, label, [20.0, 0.0, 0.0]), Err(DxfError::Parse(_))),
            "a second drag"
        );
    }

    /// The synthetic style chain the text override resolves: the
    /// collector style the created labels name (hard pair 4) owns one
    /// `AECC_LABEL_TEXT_STYLE` object.
    fn add_style_chain(doc: &mut CadDocument) {
        super::super::support::put_object(
            doc,
            "AECC_LABEL_TEXT_STYLE",
            Handle::new(0x190E),
            Handle::new(0x190D),
            Vec::new(),
            |_w| {},
            Body { refs: Vec::new(), strings: Vec::new() },
        )
        .unwrap();
        super::super::support::put_object(
            doc,
            "AECC_LABEL_COLLECTOR_STYLE",
            Handle::new(0x190D),
            Handle::new(0x190C),
            Vec::new(),
            |_w| {},
            Body { refs: vec![hard_pointer(0x190E)], strings: Vec::new() },
        )
        .unwrap();
    }

    /// A text override of a created label stores the captured rc-16
    /// block (the text with its NUL terminator and the byte 1) and the
    /// text style's hard pair, and the override survives the save.
    #[test]
    fn a_text_override_of_a_created_label_carries_the_block() {
        let mut doc = drawing();
        add_style_chain(&mut doc);
        let label = add_label(&mut doc, 0x9009);
        set_catchment_area_label_text_override(&mut doc, label, "AREA-X").unwrap();
        let typed = typed_of(&doc, label);
        assert_eq!(typed.overrides.len(), 1, "one override");
        assert_eq!(typed.overrides[0].blocks.len(), 1, "one block");
        assert_eq!(typed.overrides[0].blocks[0].rc, 16, "the captured rc");
        assert_eq!(
            typed.overrides[0].blocks[0].properties,
            vec![
                LabelProperty { id: 44, set: 0xCC0, value: LabelValue::Text("AREA-X\0".to_string()) },
                LabelProperty { id: 42, set: 0xCC0, value: LabelValue::Byte(1) },
            ]
        );
        let refs = match doc.get_entity(label) {
            Some(EntityType::Extended(x)) => match &x.data {
                ExtendedEntityData::Civil(a) => a.typed_handles(),
                _ => panic!("not arch"),
            },
            _ => panic!("missing"),
        };
        assert_eq!(
            refs,
            vec![(0, 4), (0, 4), (0x202F, 4), (0x190D, 5), (0x202F, 5), (0, 4), (0x190E, 5)],
            "the text style's hard pair is appended after the separator"
        );
        let back = roundtrip(&doc, "text-created");
        let back_typed = typed_of(&back, label);
        assert_eq!(back_typed.overrides, typed.overrides, "the override survives the save");
        let back_refs = match back.get_entity(label) {
            Some(EntityType::Extended(x)) => match &x.data {
                ExtendedEntityData::Civil(a) => a.typed_handles(),
                _ => panic!("not arch"),
            },
            _ => panic!("missing"),
        };
        assert_eq!(back_refs, refs, "the style pair survives the save");
    }

    /// The text override refuses by name: an empty text, a handle that
    /// is not a civil record, a label whose style chain does not
    /// resolve, and a label that already carries an override.
    #[test]
    fn the_text_override_refuses_by_name() {
        let mut doc = drawing();
        add_style_chain(&mut doc);
        let label = add_label(&mut doc, 0x900A);
        assert!(matches!(set_catchment_area_label_text_override(&mut doc, label, ""), Err(DxfError::Parse(_))));
        assert!(matches!(set_catchment_area_label_text_override(&mut doc, Handle::new(0xDEAD), "X"), Err(DxfError::Parse(_))));
        set_catchment_area_label_text_override(&mut doc, label, "AREA-X").unwrap();
        assert!(
            matches!(set_catchment_area_label_text_override(&mut doc, label, "AREA-Y"), Err(DxfError::Parse(_))),
            "a second override"
        );
        // A drawing without the style chain: the writer refuses before
        // anything is written.
        let mut doc2 = drawing();
        let label2 = add_label(&mut doc2, 0x900B);
        assert!(matches!(set_catchment_area_label_text_override(&mut doc2, label2, "AREA-X"), Err(DxfError::Parse(_))));
    }
}
