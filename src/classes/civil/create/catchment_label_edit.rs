//! The catchment area label's removal writer — the application's
//! deletion of a catchment's area label (`AECC_CATCHMENTAREA_LABEL`,
//! the application's `AeccDbCatchmentAreaLabel`).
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
//! The record is qualified first (all-or-nothing; nothing is written
//! before the qualification): it must be a catchment area label the
//! typed reader reads ([`super::super::catchment_area_label`]) and its
//! record must re-encode bit for bit.

use super::support::invalid;
use crate::entities::{EntityType, ExtendedEntityData};
use crate::error::DxfError;
use crate::types::Handle;
use crate::CadDocument;

/// The record's bits re-encode from `data` exactly (the writers'
/// qualification: an edit is made only over a record this crate
/// reproduces bit for bit).
fn reencodes(data: &[u8], record: &super::super::labels::LabelGroupRecord, start: usize, end: usize) -> bool {
    let out = record.encoded();
    let nbits = end - start;
    out.len() * 8 >= nbits
        && (0..nbits).all(|i| (out[i / 8] >> (7 - i % 8)) & 1 == (data[(start + i) / 8] >> (7 - (start + i) % 8)) & 1)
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
        let ExtendedEntityData::Arch(a) = &x.data else {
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::classes::civil::{ensure_civil, KeyValue, LabelGroupLabel, LabelGroupRecord, LabelGroupSettings, LabelNode};
    use crate::io::dwg::{DwgReader, DwgWriter};
    use crate::types::DxfVersion;
    use crate::entities::EntityCommon;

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
            residual: vec![0; 17],
            residual_bits: 135,
            close: false,
        };
        let common = EntityCommon { handle: Handle::new(handle), ..EntityCommon::default() };
        super::super::support::put_entity(
            doc,
            "AECC_CATCHMENTAREA_LABEL",
            common,
            |w| super::super::super::labels::write_record(w, &record),
            super::super::support::Body {
                refs: vec![
                    super::super::support::soft_pointer(0),
                    super::super::support::soft_pointer(0),
                    super::super::support::soft_pointer(0x202F),
                    super::super::support::hard_pointer(0x190D),
                    super::super::support::hard_pointer(0x202F),
                ],
                strings: vec!["AeccImpCatchmentAreaLabel".to_string(), String::new(), String::new(), String::new()],
            },
        )
        .unwrap()
    }

    fn count(doc: &CadDocument) -> usize {
        doc.entities()
            .filter_map(|e| match e {
                EntityType::Extended(x) => match &x.data {
                    ExtendedEntityData::Arch(a) if a.dxf_name == "AECC_CATCHMENTAREA_LABEL" => Some(()),
                    _ => None,
                },
                _ => None,
            })
            .count()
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
                ExtendedEntityData::Arch(a) => {
                    assert!(a.catchment_area_label().is_some(), "the surviving label reads");
                }
                _ => panic!("not arch"),
            },
            _ => panic!("the surviving label is gone"),
        }
    }

    /// The writer refuses by name: a handle that is not a civil record,
    /// a record of another class, and a record that does not re-encode
    /// bit for bit.
    #[test]
    fn the_removal_refuses_by_name() {
        let mut doc = drawing();
        let label = add_label(&mut doc, 0x9003);
        assert!(matches!(remove_catchment_area_label(&mut doc, Handle::new(0xDEAD)), Err(_)));
        // A corrupted record fails the bit-exact qualification and is
        // not removed.
        let mut raw = match doc.get_entity(label) {
            Some(EntityType::Extended(x)) => match &x.data {
                ExtendedEntityData::Arch(a) => a.raw_dwg_data.clone().unwrap(),
                _ => panic!("not arch"),
            },
            _ => panic!("missing"),
        };
        let (_, start, _) = match doc.get_entity(label) {
            Some(EntityType::Extended(x)) => match &x.data {
                ExtendedEntityData::Arch(a) => a.label_group_record_at().unwrap(),
                _ => panic!("not arch"),
            },
            _ => panic!("missing"),
        };
        let bit = start + 300;
        raw[bit / 8] ^= 1 << (7 - bit % 8);
        match doc.get_entity_mut(label) {
            Some(EntityType::Extended(x)) => match &mut x.data {
                ExtendedEntityData::Arch(a) => a.raw_dwg_data = Some(raw),
                _ => panic!("not arch"),
            },
            _ => panic!("missing"),
        }
        assert!(matches!(remove_catchment_area_label(&mut doc, label), Err(_)));
        assert_eq!(count(&doc), 1, "nothing is removed when the qualification fails");
    }
}
