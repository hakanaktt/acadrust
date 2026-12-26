//! The section view grade label groups (`AECC_SECTION_GRADEBREAK_LABEL_GROUP`,
//! the application's `AeccDbSectionGradeBreakLabeling`): one record per
//! section view, naming the grade-break labels the view shows where its
//! section's elevations break grade.
//!
//! A record stores the shared label-group grammar (see
//! [`super::labels::LabelGroupRecord`]) with the class's own run behind the
//! settings. Two recorded forms exist. All 265 records of the reference
//! corpus's five drawings (53 per drawing) store **no stored labels** (the
//! application generates the labels from the section when it lays the view
//! out — a record carries none), the standard settings with one reference
//! key naming the group's label set (`0x0F00B451`), and a 61-bit class run
//! that is byte-identical in every record of the corpus (residual bytes
//! the reader carries, the #688 `guid` precedent). The application's own
//! saved section-labels stages (the appcheck3 P1/P2 drawings, the s3fix14
//! lane's md5-verified stages) store the same settings and run and **five
//! stored labels** of one form — each label's node lists the long key
//! `0x0102C10E` and the byte key `0x1A02C10F` and carries the long and the
//! byte, no offsets and no styles. The group's section, label style and
//! section view are the record's references (the handle stream), not its
//! class body.

use super::labels::{self, LabelDimensionAnchor};

/// The stored grade-break label's long key (`0x0102C10E` — the
/// application's name for it is not on record; the value rides with the
/// label).
pub(super) const LABEL_LONG_KEY: u32 = 0x0102_C10E;
/// The stored grade-break label's byte key (`0x1A02C10F` — the same key
/// the offset labels carry).
pub(super) const LABEL_BYTE_KEY: u32 = 0x1A02_C10F;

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
    /// The labels the record stores, in stored order: none in the
    /// corpus's records (the application generates the grade-break
    /// labels from the section), five of the app-saved form in the
    /// application's own saved stages' records (see
    /// [`SectionGradeBreakLabel`]).
    #[cfg_attr(feature = "serde", serde(default))]
    pub labels: Vec<SectionGradeBreakLabel>,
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

/// One label a grade label group record stores (the app-saved stages'
/// form — the corpus's records store none): the label node's two keys,
/// carried not interpreted. The node's head is `(0, 1, 0x3002)` and its
/// id list is the long key's and the byte key's; the label names no
/// offset, no style and no section point beyond the two values.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct SectionGradeBreakLabel {
    /// The label's long key (`0x0102C10E`; 5, 9, 10, 5 and 0 in the
    /// app-saved stages' five labels — not on record beyond the
    /// values).
    pub unknown_long: i32,
    /// The label's byte key (`0x1A02C10F`; 0 in the app-saved stages'
    /// labels — the same key the offset labels carry).
    pub unknown_byte: u8,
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
/// the recorded grammar does not map: a stored label of another form
/// than the app-saved stages' (head, id list, keys or value types —
/// see [`SectionGradeBreakLabel`]) or settings whose key block is not
/// the one reference key.
fn of_record(record: &labels::LabelGroupRecord) -> Option<SectionGradeBreakGroup> {
    let [key] = record.settings.keys.as_slice() else { return None };
    if key.0 >> 24 != 0x0F || !matches!(key.1, super::alignment::KeyValue::None) {
        return None;
    }
    let mut labels_out = Vec::new();
    for label in &record.labels {
        let node = &label.node;
        if node.head != (0, 1, 0x3002)
            || node.ids != [LABEL_LONG_KEY, LABEL_BYTE_KEY]
            || !node.nested.is_empty()
            || !label.overrides.is_empty()
        {
            return None;
        }
        let mut unknown_long = None;
        let mut unknown_byte = None;
        for (key, value) in &node.keys {
            match (*key, value) {
                (LABEL_LONG_KEY, super::alignment::KeyValue::Long(l)) if unknown_long.is_none() => {
                    unknown_long = Some(*l)
                }
                (LABEL_BYTE_KEY, super::alignment::KeyValue::Byte(b)) if unknown_byte.is_none() => {
                    unknown_byte = Some(*b)
                }
                _ => return None,
            }
        }
        labels_out.push(SectionGradeBreakLabel {
            unknown_long: unknown_long?,
            unknown_byte: unknown_byte?,
        });
    }
    Some(SectionGradeBreakGroup {
        style_key: key.0,
        words: record.settings.words,
        doubles: record.settings.doubles,
        stagger: record.settings.stagger,
        labels: labels_out,
        guid: record.guid,
        run: record.residual.clone(),
        run_bits: record.residual_bits,
    })
}

/// The group's record, by its fields; `None` for a form the recorded
/// grammar does not map: an unknown class tag or property type, a class
/// tag or header word of another form, a stored label of another form
/// than the app-saved stages', settings whose key block is not the one
/// reference key, or a record whose close does not fit.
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
    use crate::classes::aec::civil::{KeyValue, LabelGroupLabel, LabelGroupRecord, LabelGroupSettings, LabelNode};

    /// The corpus's recorded form, as a typed group.
    fn corpus_form() -> SectionGradeBreakGroup {
        SectionGradeBreakGroup {
            style_key: 0x0F00_B451,
            words: (69, 1),
            doubles: [0.0, 5.0, 1.0 / 12.0, 1.0 / 6.0],
            stagger: 0,
            labels: Vec::new(),
            guid: [0; 16],
            run: vec![0xF4, 0xA8, 0x2A, 0x00, 0x00, 0x05, 0xF0, 0x20],
            run_bits: 61,
        }
    }

    /// The app-saved stages' recorded form, as a typed group: the
    /// corpus's settings with the weeding double 100.0 and the five
    /// stored labels (longs 5, 9, 10, 5, 0; byte 0).
    fn app_saved_form() -> SectionGradeBreakGroup {
        let longs = [5, 9, 10, 5, 0];
        SectionGradeBreakGroup {
            doubles: [0.0, 100.0, 1.0 / 12.0, 1.0 / 6.0],
            labels: longs.iter().map(|l| SectionGradeBreakLabel { unknown_long: *l, unknown_byte: 0 }).collect(),
            ..corpus_form()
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

    /// An empty label (a label node with nothing in it) — not the
    /// app-saved form, whose node lists the two keys.
    fn empty_label() -> LabelGroupLabel {
        LabelGroupLabel {
            node: LabelNode { keys: Vec::new(), head: (0, 0, 0), ids: Vec::new(), nested: Vec::new() },
            overrides: Vec::new(),
        }
    }

    /// A stored label of the app-saved stages' form: the head
    /// `(0, 1, 0x3002)`, the long key's and the byte key's ids, and
    /// the two keys.
    fn app_saved_label(unknown_long: i32) -> LabelGroupLabel {
        LabelGroupLabel {
            node: LabelNode {
                keys: vec![(LABEL_BYTE_KEY, KeyValue::Byte(0)), (LABEL_LONG_KEY, KeyValue::Long(unknown_long))],
                head: (0, 1, 0x3002),
                ids: vec![LABEL_LONG_KEY, LABEL_BYTE_KEY],
                nested: Vec::new(),
            },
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

    /// The app-saved stages' stored labels read: five labels of the
    /// one form (longs 5, 9, 10, 5, 0; byte 0), the settings' weeding
    /// double 100.0 where the corpus's records carry 5.0.
    #[test]
    fn the_app_saved_stored_labels_read_by_their_fields() {
        let with_labels = LabelGroupRecord {
            labels: [5, 9, 10, 5, 0].iter().map(|l| app_saved_label(*l)).collect(),
            settings: LabelGroupSettings { doubles: [0.0, 100.0, 1.0 / 12.0, 1.0 / 6.0], ..corpus_record().settings },
            ..corpus_record()
        };
        assert_eq!(of_record(&with_labels), Some(app_saved_form()));
    }

    #[test]
    fn unmapped_forms_are_not_read() {
        // A stored label of another form is not read: an empty label
        // node (the application's corpus records store no labels at
        // all, so an empty node is not the app-saved form either).
        let with_labels = LabelGroupRecord {
            labels: vec![empty_label()],
            ..corpus_record()
        };
        assert_eq!(of_record(&with_labels), None);
        // The app-saved label form with another head is not read.
        let other_head = LabelGroupLabel {
            node: LabelNode { head: (0, 1, 0x3000), ..app_saved_label(5).node },
            overrides: Vec::new(),
        };
        let other_head_record = LabelGroupRecord { labels: vec![other_head], ..corpus_record() };
        assert_eq!(of_record(&other_head_record), None);
        // A value key of another type in the app-saved label (a double
        // where the long key sits) is not read.
        let other_value = LabelGroupLabel {
            node: LabelNode {
                keys: vec![(LABEL_BYTE_KEY, KeyValue::Byte(0)), (LABEL_LONG_KEY, KeyValue::Double(5.0))],
                ..app_saved_label(5).node
            },
            overrides: Vec::new(),
        };
        let other_value_record = LabelGroupRecord { labels: vec![other_value], ..corpus_record() };
        assert_eq!(of_record(&other_value_record), None);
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
