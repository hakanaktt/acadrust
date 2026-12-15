//! The offset elevation labels (`AECC_OFFSET_ELEVATION_LABEL`, the
//! application's `AeccDbOffsetElevLabel`): one record per label a
//! section view carries marking an offset/elevation point of its
//! section — the label type of the plan production section sheets.
//!
//! A record stores the shared label-group grammar (see
//! [`super::labels::LabelGroupRecord`]) with exactly one stored label
//! and the standard settings with one reference key:
//!
//! ```text
//! shared header (see create/section_grade_break.rs `header`)
//! BL 1, 1 x label        the label, no nested label
//! settings               one reference key, two words, four doubles,
//!                        the stagger
//! class run              the class's own bits, carried verbatim
//! ```
//!
//! The stored label's keys carry what the label marks: the offset
//! along the section view's section (`0x0201D009`) and the elevation
//! at it (`0x0201D00A`) — the section view's own coordinate pair, the
//! offsets negative left and positive right of the centerline in the
//! corpus's records. One override block (a property reference the
//! label re-states; identical in the corpus's records) rides behind
//! the node. The section view the label sits on (soft in slot 2, hard
//! in slot 4), its collector style (slot 3) and the label style (slot
//! 7) are the entity's references, not stored fields.
//!
//! The corpus's records (the D013 tutorial set's
//! Plan Production-Section Sheets-Create.dwg: 12 records, two per each
//! of six section views — three views labelled on the negative side,
//! three on the positive) all store these forms; the reader refuses a
//! record that stores any other.

use super::alignment::KeyValue;
use super::labels::{self, LabelOverride};

/// The key storing the label's offset along the section (negative
/// left, positive right of the centerline in the corpus's records).
pub(super) const OFFSET: u32 = 0x0201_D009;

/// The key storing the elevation at the label's offset.
pub(super) const ELEVATION: u32 = 0x0201_D00A;

/// What an offset elevation label record maps, by its fields.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct OffsetElevationLabel {
    /// The label's offset along its section view's section (key
    /// `0x0201D009`; negative left, positive right of the centerline
    /// in the corpus's records).
    pub offset: f64,
    /// The elevation at the label's offset (key `0x0201D00A`).
    pub elevation: f64,
    /// The label's override blocks (the corpus's records carry one
    /// each: a property reference the label re-states).
    pub overrides: Vec<LabelOverride>,
    /// The settings' one reference key (the label set's; `0x0F00B433`
    /// in the corpus's records — the type byte `0x0F` marks the
    /// reference; the handle it takes sits in the record's handle
    /// stream).
    pub style_key: u32,
    /// The settings' two words (77 and the default dimension anchor
    /// option 1 in the corpus's records).
    pub words: (u32, u32),
    /// The settings' four doubles (the anchor value, the weeding and
    /// the two stagger line heights; `0.0, 0.0, 1/12, 1/6` in the
    /// corpus's records).
    pub doubles: [f64; 4],
    /// The label stagger (0 none in every corpus record).
    pub stagger: u32,
    /// The 16 bytes the record carries after its class tag. The
    /// application does not keep them — residual bytes the reader
    /// skips but carries, so a label rebuilt from a recorded drawing
    /// writes them back verbatim (the #688 `guid` precedent).
    #[cfg_attr(feature = "serde", serde(default))]
    pub guid: [u8; 16],
    /// The class's own run: the bits between the settings' end and the
    /// closing bit, byte-aligned from the section's start, carried
    /// verbatim (`run_bits` may be fewer than `run.len() * 8` — the
    /// last byte holds the run's final bits; the #688 `guid`
    /// precedent).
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
fn of_record(record: &labels::LabelGroupRecord) -> Option<OffsetElevationLabel> {
    if record.labels.len() != 1 {
        return None;
    }
    // The shared header's recorded form: the plain class tag, the
    // 0xFFFFFF word and the 3 trailing bits 0b010, not closed early.
    if record.tag != 0b01_0010
        || record.tag_bits.is_some()
        || record.word != 0x00FF_FFFF
        || record.bits != 0b010
        || record.close
    {
        return None;
    }
    // The node head and id list the class's records carry.
    let node = &record.labels[0].node;
    if node.head != (0, 1, 1) || node.ids != [OFFSET, ELEVATION] || !node.nested.is_empty() {
        return None;
    }
    // The class's keys, in stored order, with their value types.
    let mut offset = None;
    let mut elevation = None;
    for (key, value) in &node.keys {
        match (*key, value) {
            (OFFSET, KeyValue::Double(d)) if offset.is_none() => offset = Some(*d),
            (ELEVATION, KeyValue::Double(d)) if elevation.is_none() => elevation = Some(*d),
            _ => return None,
        }
    }
    let [key] = record.settings.keys.as_slice() else { return None };
    if key.0 >> 24 != 0x0F || !matches!(key.1, super::alignment::KeyValue::None) {
        return None;
    }
    Some(OffsetElevationLabel {
        offset: offset?,
        elevation: elevation?,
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
pub(super) fn label(data: &[u8], start: usize, end: usize) -> Option<OffsetElevationLabel> {
    of_record(&labels::record_full(data, start, end)?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::entities::{EntityType, ExtendedEntityData};
    use crate::classes::civil::{
        LabelGroupLabel, LabelGroupRecord, LabelGroupSettings, LabelNode, LabelOverrideBlock, LabelProperty,
    };

    /// The corpus's recorded form, as a typed label.
    fn corpus_form() -> OffsetElevationLabel {
        OffsetElevationLabel {
            offset: -110.369_207_114_059_46,
            elevation: 629.991_429_440_953_2,
            overrides: vec![LabelOverride {
                blocks: vec![LabelOverrideBlock {
                    words: (0, 0),
                    bits: 0,
                    rc: 8,
                    properties: vec![LabelProperty { id: 28, set: 3264, value: crate::classes::civil::LabelValue::Ref }],
                }],
            }],
            style_key: 0x0F00_B453,
            words: (77, 1),
            doubles: [0.0, 0.0, 1.0 / 12.0, 1.0 / 6.0],
            stagger: 0,
            guid: [0; 16],
            run: vec![0; 17],
            run_bits: 135,
        }
    }

    /// A record of the corpus's form: the plain class tag, the writers'
    /// header words, exactly one label over the class's two keys, the
    /// one reference key and the 135-bit class run.
    fn corpus_record() -> LabelGroupRecord {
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
                    keys: vec![(ELEVATION, KeyValue::Double(629.991_429_440_953_2)), (OFFSET, KeyValue::Double(-110.369_207_114_059_46))],
                    head: (0, 1, 1),
                    ids: vec![OFFSET, ELEVATION],
                    nested: Vec::new(),
                },
                overrides: vec![LabelOverride {
                    blocks: vec![LabelOverrideBlock {
                        words: (0, 0),
                        bits: 0,
                        rc: 8,
                        properties: vec![LabelProperty { id: 28, set: 3264, value: crate::classes::civil::LabelValue::Ref }],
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

    #[test]
    fn the_recorded_form_reads_by_its_fields() {
        let label = of_record(&corpus_record()).expect("the recorded form reads");
        assert_eq!(label, corpus_form());
        assert_eq!(label.offset, -110.369_207_114_059_46);
        assert_eq!(label.elevation, 629.991_429_440_953_2);
    }

    #[test]
    fn unmapped_forms_are_not_read() {
        // no label: the corpus's records store exactly one
        let mut none = corpus_record();
        none.labels.clear();
        assert_eq!(of_record(&none), None);
        // two labels: refused
        let mut two = corpus_record();
        two.labels.push(two.labels[0].clone());
        assert_eq!(of_record(&two), None);
        // a node head of another form
        let mut head = corpus_record();
        head.labels[0].node.head = (0, 1, 0x5000);
        assert_eq!(of_record(&head), None);
        // a key block beyond the class's own keys (here: an anchor
        // fraction key the pipe labels carry)
        let mut keys = corpus_record();
        keys.labels[0].node.keys.insert(0, (0x0200_1026, KeyValue::Double(0.5)));
        assert_eq!(of_record(&keys), None);
        // a value key where the reference key sits
        let mut value = corpus_record();
        value.settings.keys = vec![(0x0101_5013, KeyValue::Long(1))];
        assert_eq!(of_record(&value), None);
        // a header word of another form (the net labels' key word)
        let mut word = corpus_record();
        word.word = 0x0800_B174;
        assert_eq!(of_record(&word), None);
    }

    /// The corpus's 12 records (Plan Production-Section Sheets-Create,
    /// the label census's file): all decode by their fields, every
    /// offset/elevation pair resolves (finite), every record's join
    /// verifies — the section view named soft in slot 2 and hard in
    /// slot 4 is an `AECC_GRAPH_SECTION_VIEW`, slot 3 its collector
    /// style — and every record re-encodes bit for bit at its recorded
    /// position through the shared grammar. Runs only with the corpus
    /// mounted (`ACADRUST_CIVIL_TUTORIALS_DIR`).
    #[test]
    fn the_corpus_records_decode_and_verify() {
        let Some(dir) = std::env::var_os("ACADRUST_CIVIL_TUTORIALS_DIR") else { return };
        let doc = crate::io::dwg::DwgReader::from_file(std::path::PathBuf::from(dir).join("Plan Production-Section Sheets-Create.dwg"))
            .unwrap()
            .read()
            .unwrap();
        let mut count = 0;
        for e in doc.entities() {
            let EntityType::Extended(x) = e else { continue };
            let ExtendedEntityData::Arch(a) = &x.data else { continue };
            if a.dxf_name != "AECC_OFFSET_ELEVATION_LABEL" {
                continue;
            }
            let label = a.offset_elevation_label().expect("the record decodes");
            assert_eq!(label.style_key, 0x0F00_B453);
            assert_eq!(label.words, (77, 1));
            assert_eq!(label.doubles, [0.0, 0.0, 1.0 / 12.0, 1.0 / 6.0]);
            assert!(label.offset.is_finite() && label.elevation.is_finite());
            let handles = a.decode().handles;
            let view = crate::types::Handle::new(handles[2]);
            assert_eq!(handles[4], handles[2], "the section view soft and hard");
            match doc.get_entity(view) {
                Some(EntityType::Extended(vx)) => match &vx.data {
                    ExtendedEntityData::Arch(va) => {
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
        assert_eq!(count, 12, "the corpus's 12 offset elevation labels");
    }
}
