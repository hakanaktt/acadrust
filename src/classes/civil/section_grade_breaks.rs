//! The section view grade label groups (`AECC_SECTION_GRADEBREAK_LABEL_GROUP`,
//! the application's `AeccDbSectionGradeBreakLabeling`): one record per
//! section view, naming the grade-break labels the view shows where its
//! section's elevations break grade.
//!
//! A record stores the shared label-group grammar (see
//! [`super::labels::LabelGroupRecord`]) with the class's own run behind the
//! settings. All 265 records of the reference corpus's five drawings (53 per
//! drawing) store one form: **no stored labels** (the application generates
//! the labels from the section when it lays the view out — a record carries
//! none), the standard settings with one reference key naming the group's
//! label set (`0x0F00B451`), and a 61-bit class run that is byte-identical
//! in every record of the corpus (residual bytes the reader carries, the
//! #688 `guid` precedent). The group's section, label style and section
//! view are the record's references (the handle stream), not its class body.

use super::labels::{self, LabelDimensionAnchor};

/// The settings a section view grade label group carries after its (empty)
/// label list: the label set's reference key, the two words (69 and the
/// default dimension anchor option), the four doubles (the anchor value,
/// the weeding and the two stagger line heights) and the label stagger.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct SectionGradeBreakGroup {
    /// The settings' one reference key (`0x0F00B451` in the corpus's
    /// records — the type byte `0x0F` marks the reference; the handle it
    /// takes sits in the record's handle stream, its label style).
    pub style_key: u32,
    /// The settings' two words: 69 and the default dimension anchor
    /// option (`69, 1` in every corpus record — option 1 anchors above
    /// the labelled point; see [`LabelDimensionAnchor`]).
    pub words: (u32, u32),
    /// The settings' four doubles: the anchor value, the weeding and the
    /// two stagger line heights (`0.0, 5.0, 1/12, 1/6` in every corpus
    /// record).
    pub doubles: [f64; 4],
    /// The label stagger (0 none, 1 both sides, 2 right, 3 left).
    pub stagger: u32,
    /// The 16 bytes the record carries after its class tag. The
    /// application does not keep them: across the corpus they are zeros
    /// and heap addresses — residual bytes the reader skips but carries,
    /// so a group rebuilt from a recorded drawing writes them back
    /// verbatim (the section data band's `guid` precedent).
    #[cfg_attr(feature = "serde", serde(default))]
    pub guid: [u8; 16],
    /// The class's own run: the bits between the settings' end and the
    /// closing bit, byte-aligned from the section's start. The corpus's
    /// 265 records carry the same 61 bits; the reader carries whatever
    /// the record stores, so a group rebuilt from a recorded drawing
    /// writes it back exactly (the #688 `guid` precedent); `run_bits`
    /// may be fewer than `run.len() * 8` — the last byte holds the
    /// run's final bits.
    pub run: Vec<u8>,
    /// The class run's bit count (61 in every corpus record).
    pub run_bits: usize,
}

impl SectionGradeBreakGroup {
    /// The default dimension anchor the group's settings hold (see
    /// [`LabelDimensionAnchor`]): the anchor option word and the anchor
    /// value (option 1 above the labelled point, 2 below it; the value a
    /// plotted distance).
    pub fn dimension_anchor(&self) -> LabelDimensionAnchor {
        LabelDimensionAnchor { option: self.words.1, value: self.doubles[0] }
    }
}

/// The typed group over the shared grammar's fields; `None` for a form
/// the recorded grammar does not map: a record that stores labels (the
/// corpus's records store none — the application generates them from
/// the section) or settings whose key block is not the one reference
/// key.
fn of_record(record: &labels::LabelGroupRecord) -> Option<SectionGradeBreakGroup> {
    if !record.labels.is_empty() {
        return None;
    }
    let [key] = record.settings.keys.as_slice() else { return None };
    if key.0 >> 24 != 0x0F || !matches!(key.1, super::alignment::KeyValue::None) {
        return None;
    }
    Some(SectionGradeBreakGroup {
        style_key: key.0,
        words: record.settings.words,
        doubles: record.settings.doubles,
        stagger: record.settings.stagger,
        guid: record.guid,
        run: record.residual.clone(),
        run_bits: record.residual_bits,
    })
}

/// The group's record, by its fields; `None` for a form the recorded
/// grammar does not map: an unknown class tag or property type, a class
/// tag or header word of another form, a record that stores labels,
/// settings whose key block is not the one reference key, or a record
/// whose close does not fit.
pub(super) fn group(data: &[u8], start: usize, end: usize) -> Option<SectionGradeBreakGroup> {
    let record = labels::record_full(data, start, end)?;
    // The shared header's recorded form (the writers' form): the plain
    // class tag, the 0xFFFFFF word and the 3 trailing bits 0b010, not
    // closed early.
    if record.tag != 0b01_0010
        || record.tag_bits.is_some()
        || record.word != 0x00FF_FFFF
        || record.bits != 0b010
        || record.close
    {
        return None;
    }
    of_record(&record)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::classes::civil::{KeyValue, LabelGroupLabel, LabelGroupRecord, LabelGroupSettings, LabelNode};

    /// The corpus's recorded form, as a typed group.
    fn corpus_form() -> SectionGradeBreakGroup {
        SectionGradeBreakGroup {
            style_key: 0x0F00_B451,
            words: (69, 1),
            doubles: [0.0, 5.0, 1.0 / 12.0, 1.0 / 6.0],
            stagger: 0,
            guid: [0; 16],
            run: vec![0xF4, 0xA8, 0x2A, 0x00, 0x00, 0x05, 0xF0, 0x20],
            run_bits: 61,
        }
    }

    /// A record of the corpus's form: the plain class tag, the writers'
    /// header words, no stored labels, the one reference key and the
    /// 61-bit class run.
    fn corpus_record() -> LabelGroupRecord {
        LabelGroupRecord {
            tag: 0b01_0010,
            tag_bits: None,
            guid: [0; 16],
            word: 0x00FF_FFFF,
            bits: 0b010,
            form_byte: None,
            class_word: 0x1002_5F04,
            labels: Vec::new(),
            settings: LabelGroupSettings {
                keys: vec![(0x0F00_B451, KeyValue::None)],
                words: (69, 1),
                doubles: [0.0, 5.0, 1.0 / 12.0, 1.0 / 6.0],
                stagger: 0,
            },
            residual: vec![0xF4, 0xA8, 0x2A, 0x00, 0x00, 0x05, 0xF0, 0x20],
            residual_bits: 61,
            close: false,
        }
    }

    /// An empty label (a label node with nothing in it), for the
    /// stored-label refusal.
    fn empty_label() -> LabelGroupLabel {
        LabelGroupLabel {
            node: LabelNode { keys: Vec::new(), head: (0, 0, 0), ids: Vec::new(), nested: Vec::new() },
            overrides: Vec::new(),
        }
    }

    #[test]
    fn the_recorded_form_reads_by_its_fields() {
        let g = of_record(&corpus_record()).expect("the recorded form reads");
        assert_eq!(g, corpus_form());
        // The anchor the settings hold: option 1 (above the labelled
        // point) at value 0.
        assert_eq!(g.dimension_anchor(), LabelDimensionAnchor { option: 1, value: 0.0 });
    }

    #[test]
    fn unmapped_forms_are_not_read() {
        // A record that stores labels is not the recorded form: the
        // application generates the labels, a record carries none.
        let with_labels = LabelGroupRecord {
            labels: vec![empty_label()],
            ..corpus_record()
        };
        assert_eq!(of_record(&with_labels), None);
        // A settings key block that is not the one reference key (here:
        // no key) is not read.
        let no_key = LabelGroupRecord {
            settings: LabelGroupSettings { keys: Vec::new(), ..corpus_record().settings },
            ..corpus_record()
        };
        assert_eq!(of_record(&no_key), None);
        // A value key where the reference key sits is not read.
        let value_key = LabelGroupRecord {
            settings: LabelGroupSettings {
                keys: vec![(0x0101_5013, KeyValue::Long(1))],
                ..corpus_record().settings
            },
            ..corpus_record()
        };
        assert_eq!(of_record(&value_key), None);
    }
}
