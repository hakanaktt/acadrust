//! The section view depth labels (`AECC_SECTION_VIEW_DEPTH_LABEL`, the
//! application's `AeccDbSectionViewDepthLabel`): one record per label a
//! section view carries marking a depth between two points of its
//! section.
//!
//! A record stores the shared label-group grammar (see
//! [`super::labels::LabelGroupRecord`]) with exactly one stored label
//! and the standard settings with one reference key. The stored
//! label's keys carry two offset/elevation points — the record's
//! observed structure (the corpus's three records pair the keys
//! `0x0201D00E`/`0x0201D00F` and `0x0201D010`/`0x0201D011` as two
//! offset/elevation pairs; what the application measures between them
//! is not on record beyond that pairing):
//!
//! ```text
//! shared header (the class's 3 trailing bits are 0b110, against the
//!                offset elevation labels' 0b010)
//! BL 1, 1 x label        the label, no nested label
//! settings               one reference key, two words, four doubles,
//!                        the stagger
//! class run              the class's own bits, carried verbatim
//! ```
//!
//! One override block (two property values; identical in the corpus's
//! records) rides behind the node. The section view the label sits on
//! (soft in slot 2, hard in slot 4) and its collector style (slot 3)
//! are the entity's references, not stored fields.
//!
//! The corpus's records (the D013 tutorial set's Sections-Data-Band:
//! 3 records, all on one section view) all store these forms; the
//! reader refuses a record that stores any other.

use super::alignment::KeyValue;
use super::labels::{self, LabelOverride};

/// The key storing the first point's offset along the section.
pub(super) const OFFSET_1: u32 = 0x0201_D00E;
/// The key storing the first point's elevation.
pub(super) const ELEVATION_1: u32 = 0x0201_D00F;
/// The key storing the second point's offset along the section.
pub(super) const OFFSET_2: u32 = 0x0201_D010;
/// The key storing the second point's elevation.
pub(super) const ELEVATION_2: u32 = 0x0201_D011;

/// What a section view depth label record maps, by its fields.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct SectionViewDepthLabel {
    /// The first point's offset along its section view's section (key
    /// `0x0201D00E`).
    pub offset_1: f64,
    /// The first point's elevation (key `0x0201D00F`).
    pub elevation_1: f64,
    /// The second point's offset along the section (key `0x0201D010`).
    pub offset_2: f64,
    /// The second point's elevation (key `0x0201D011`).
    pub elevation_2: f64,
    /// The label's override blocks (the corpus's records carry one
    /// each: two property values).
    pub overrides: Vec<LabelOverride>,
    /// The settings' one reference key (the label set's; `0x0F00B454`
    /// in the corpus's records).
    pub style_key: u32,
    /// The settings' two words (124 and the default dimension anchor
    /// option 1 in the corpus's records).
    pub words: (u32, u32),
    /// The settings' four doubles (the anchor value, the weeding and
    /// the two stagger line heights; `0.0, 0.0, 1/12, 1/6` in the
    /// corpus's records).
    pub doubles: [f64; 4],
    /// The label stagger (0 none in every corpus record).
    pub stagger: u32,
    /// The 16 bytes the record carries after its class tag — residual
    /// bytes the reader skips but carries (the #688 `guid` precedent).
    #[cfg_attr(feature = "serde", serde(default))]
    pub guid: [u8; 16],
    /// The class's own run: the bits between the settings' end and the
    /// closing bit, byte-aligned from the section's start, carried
    /// verbatim (`run_bits` may be fewer than `run.len() * 8` — the
    /// last byte holds the run's final bits).
    pub run: Vec<u8>,
    /// The class run's bit count (135 in every corpus record).
    pub run_bits: usize,
}

/// The typed label over the shared grammar's fields; `None` for a form
/// the recorded grammar does not map: an unknown class tag or header
/// form, not exactly one label, a nested label, a key block beyond the
/// class's own keys or with another value type, a node head or id list
/// of another form, or a settings key block that is not the one
/// reference key.
fn of_record(record: &labels::LabelGroupRecord) -> Option<SectionViewDepthLabel> {
    if record.labels.len() != 1 {
        return None;
    }
    // The shared header's recorded form: the plain class tag, the
    // 0xFFFFFF word, the class's 3 trailing bits 0b110, not closed
    // early.
    if record.tag != 0b01_0010
        || record.tag_bits.is_some()
        || record.word != 0x00FF_FFFF
        || record.bits != 0b110
        || record.close
    {
        return None;
    }
    // The node head and id list the class's records carry.
    let node = &record.labels[0].node;
    if node.head != (0, 1, 0xA000)
        || node.ids != [OFFSET_1, ELEVATION_1, OFFSET_2, ELEVATION_2]
        || !node.nested.is_empty()
    {
        return None;
    }
    // The class's keys, in stored order, with their value types.
    let (mut offset_1, mut elevation_1, mut offset_2, mut elevation_2) = (None, None, None, None);
    for (key, value) in &node.keys {
        match (*key, value) {
            (OFFSET_1, KeyValue::Double(d)) if offset_1.is_none() => offset_1 = Some(*d),
            (ELEVATION_1, KeyValue::Double(d)) if elevation_1.is_none() => elevation_1 = Some(*d),
            (OFFSET_2, KeyValue::Double(d)) if offset_2.is_none() => offset_2 = Some(*d),
            (ELEVATION_2, KeyValue::Double(d)) if elevation_2.is_none() => elevation_2 = Some(*d),
            _ => return None,
        }
    }
    let [key] = record.settings.keys.as_slice() else { return None };
    if key.0 >> 24 != 0x0F || !matches!(key.1, KeyValue::None) {
        return None;
    }
    Some(SectionViewDepthLabel {
        offset_1: offset_1?,
        elevation_1: elevation_1?,
        offset_2: offset_2?,
        elevation_2: elevation_2?,
        overrides: record.labels[0].overrides.clone(),
        style_key: key.0,
        words: record.settings.words,
        doubles: record.settings.doubles,
        stagger: record.settings.stagger,
        guid: record.guid,
        run: record.residual.clone(),
        run_bits: record.residual_bits,
    })
}

/// The label's record, by its fields; `None` for a form the recorded
/// grammar does not map: an unknown class tag or property type, a
/// class tag or header word of another form, not exactly one label, a
/// nested label, a key block beyond the class's own keys, settings
/// whose key block is not the one reference key, or a record whose
/// close does not fit.
pub(super) fn label(data: &[u8], start: usize, end: usize) -> Option<SectionViewDepthLabel> {
    of_record(&labels::record_full(data, start, end)?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::classes::aec::civil::{
        LabelGroupLabel, LabelGroupRecord, LabelGroupSettings, LabelNode, LabelOverrideBlock, LabelProperty,
    };
    use crate::entities::{EntityType, ExtendedEntityData};

    /// The corpus's recorded form, as a typed label.
    fn corpus_form() -> SectionViewDepthLabel {
        SectionViewDepthLabel {
            offset_1: 76.495,
            elevation_1: 622.637_254_124_531_9,
            offset_2: 130.120_042_609_503_8,
            elevation_2: 649.449_775_429_282_5,
            overrides: vec![LabelOverride {
                blocks: vec![LabelOverrideBlock {
                    words: (0, 0),
                    bits: 0,
                    rc: 0x10,
                    properties: vec![
                        LabelProperty { id: 53, set: 100, value: crate::classes::aec::civil::LabelValue::Double(0.0) },
                        LabelProperty { id: 51, set: 100, value: crate::classes::aec::civil::LabelValue::Long(1) },
                    ],
                }],
            }],
            style_key: 0x0F00_B454,
            words: (124, 1),
            doubles: [0.0, 0.0, 1.0 / 12.0, 1.0 / 6.0],
            stagger: 0,
            guid: [0; 16],
            run: vec![0; 17],
            run_bits: 135,
        }
    }

    /// A record of the corpus's form.
    fn corpus_record() -> LabelGroupRecord {
        LabelGroupRecord {
            tag: 0b01_0010,
            tag_bits: None,
            guid: [0; 16],
            word: 0x00FF_FFFF,
            bits: 0b110,
            form_byte: None,
            class_word: 0x1002_5F04,
            labels: vec![LabelGroupLabel {
                node: LabelNode {
                    keys: vec![
                        (OFFSET_2, KeyValue::Double(130.120_042_609_503_8)),
                        (ELEVATION_1, KeyValue::Double(622.637_254_124_531_9)),
                        (ELEVATION_2, KeyValue::Double(649.449_775_429_282_5)),
                        (OFFSET_1, KeyValue::Double(76.495)),
                    ],
                    head: (0, 1, 0xA000),
                    ids: vec![OFFSET_1, ELEVATION_1, OFFSET_2, ELEVATION_2],
                    nested: Vec::new(),
                },
                overrides: vec![LabelOverride {
                    blocks: vec![LabelOverrideBlock {
                        words: (0, 0),
                        bits: 0,
                        rc: 0x10,
                        properties: vec![
                            LabelProperty { id: 53, set: 100, value: crate::classes::aec::civil::LabelValue::Double(0.0) },
                            LabelProperty { id: 51, set: 100, value: crate::classes::aec::civil::LabelValue::Long(1) },
                        ],
                    }],
                }],
            }],
            settings: LabelGroupSettings {
                keys: vec![(0x0F00_B454, KeyValue::None)],
                words: (124, 1),
                doubles: [0.0, 0.0, 1.0 / 12.0, 1.0 / 6.0],
                stagger: 0,
            },
            residual: vec![0; 17],
            residual_bits: 135,
            close: false,
        }
    }

    #[test]
    fn the_recorded_form_reads_by_its_fields() {
        let label = of_record(&corpus_record()).expect("the recorded form reads");
        assert_eq!(label, corpus_form());
    }

    #[test]
    fn unmapped_forms_are_not_read() {
        // no label and two labels: the corpus's records store one
        let mut none = corpus_record();
        none.labels.clear();
        assert_eq!(of_record(&none), None);
        let mut two = corpus_record();
        two.labels.push(two.labels[0].clone());
        assert_eq!(of_record(&two), None);
        // the offset elevation labels' trailing bits are not this
        // class's form
        let mut bits = corpus_record();
        bits.bits = 0b010;
        assert_eq!(of_record(&bits), None);
        // a node head of another form
        let mut head = corpus_record();
        head.labels[0].node.head = (0, 1, 1);
        assert_eq!(of_record(&head), None);
        // a key block beyond the class's own keys
        let mut keys = corpus_record();
        keys.labels[0].node.keys.insert(0, (0x0200_1026, KeyValue::Double(0.5)));
        assert_eq!(of_record(&keys), None);
        // a value key where the reference key sits
        let mut value = corpus_record();
        value.settings.keys = vec![(0x0101_5013, KeyValue::Long(1))];
        assert_eq!(of_record(&value), None);
    }

    /// The corpus's 3 records (Sections-Data-Band, the label census's
    /// file): all decode by their fields, every join verifies — the
    /// section view named soft in slot 2 and hard in slot 4 is an
    /// `AECC_GRAPH_SECTION_VIEW`, slot 3 its collector style — and
    /// every record re-encodes bit for bit at its recorded position
    /// through the shared grammar. Runs only with the corpus mounted
    /// (`ACADRUST_CIVIL_TUTORIALS_DIR`).
    #[test]
    fn the_corpus_records_decode_and_verify() {
        let Some(dir) = std::env::var_os("ACADRUST_CIVIL_TUTORIALS_DIR") else { return };
        let doc = crate::io::dwg::DwgReader::from_file(std::path::PathBuf::from(dir).join("Sections-Data-Band.dwg"))
            .unwrap()
            .read()
            .unwrap();
        let mut count = 0;
        for e in doc.entities() {
            let EntityType::Extended(x) = e else { continue };
            let ExtendedEntityData::Civil(a) = &x.data else { continue };
            if a.dxf_name != "AECC_SECTION_VIEW_DEPTH_LABEL" {
                continue;
            }
            let label = a.section_view_depth_label().expect("the record decodes");
            assert_eq!(label.style_key, 0x0F00_B454);
            assert_eq!(label.words, (124, 1));
            assert_eq!(label.doubles, [0.0, 0.0, 1.0 / 12.0, 1.0 / 6.0]);
            assert!([label.offset_1, label.elevation_1, label.offset_2, label.elevation_2]
                .iter()
                .all(|v| v.is_finite()));
            let handles = a.decode().handles;
            let view = crate::types::Handle::new(handles[2]);
            assert_eq!(handles[4], handles[2], "the section view soft and hard");
            match doc.get_entity(view) {
                Some(EntityType::Extended(vx)) => match &vx.data {
                    ExtendedEntityData::Civil(va) => {
                        assert_eq!(va.dxf_name, "AECC_GRAPH_SECTION_VIEW", "the join names a section view");
                    }
                    _ => panic!("the join is not an arch entity"),
                },
                _ => panic!("the section view the record names is not in the drawing"),
            }
            let Some((record, start, end)) = a.label_group_record_at() else {
                panic!("reads as a label record");
            };
            let out = record.encoded();
            let raw = a.raw_dwg_data.as_deref().expect("raw body");
            for i in 0..(end - start) {
                let got = (out[i / 8] >> (7 - (i % 8))) & 1;
                let at = start + i;
                let want = (raw[at / 8] >> (7 - (at % 8))) & 1;
                assert_eq!(got, want, "re-encode bit {i}");
            }
            count += 1;
        }
        assert_eq!(count, 3, "the corpus's 3 section view depth labels");
    }
}
