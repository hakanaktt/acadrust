//! The catchment area labels (`AECC_CATCHMENTAREA_LABEL`, the
//! application's `AeccDbCatchmentAreaLabel`): one record per label a
//! catchment carries naming the catchment in the drawing — the label
//! the application's Annotate catchment command adds over a catchment.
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
//! The stored label carries no keys and no ids — the label's text is
//! generated from its label style (the catchment's name, the style's
//! `Name` property); only a text override (value type 24) would be
//! stored, and the application-added record carries none. The
//! settings' one reference key (`0x0F00B590` in the record the
//! application saved) is the catchment label set's id; the labelled
//! catchment (soft and hard in the handle stream) and the label's
//! collector style (hard) are the entity's references, not stored
//! fields. The class's own 135-bit run rides behind the settings and
//! is carried verbatim (the #688 `guid` precedent).
//!
//! The reader refuses a record that stores any other form: not exactly
//! one label, a key or id in the label's node (the catchment label
//! names nothing but its catchment), a nested label, or a settings key
//! block that is not the one reference key.

use super::alignment::KeyValue;
use super::labels::{self, LabelOverride};

/// The node head the class's record stores: the plain 2 bits, RC 1 and
/// the flag long `0x14000` (the offset elevation labels' `1` in the
/// same slot; the long is the class's own node flag form).
const NODE_HEAD: (u8, u8, u32) = (0, 1, 0x14000);

/// What a catchment area label record maps, by its fields.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct CatchmentAreaLabel {
    /// The label's overrides (typed; the application-added record
    /// carries none — the label's text is the style's).
    pub overrides: Vec<LabelOverride>,
    /// The settings' one reference key (the catchment label set's;
    /// `0x0F00B590` in the application-added record — the type byte
    /// `0x0F` marks the reference; the handle it takes sits in the
    /// record's handle stream).
    pub style_key: u32,
    /// The settings' two words (69 and the default dimension anchor
    /// option 1).
    pub words: (u32, u32),
    /// The settings' four doubles (the anchor value, the weeding and
    /// the two stagger line heights; `0.0, 0.0, 1/12, 1/6`).
    pub doubles: [f64; 4],
    /// The label stagger (0 none).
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
    /// last byte holds the run's final bits).
    pub run: Vec<u8>,
    /// The class run's bit count (135 in the application-added record).
    pub run_bits: usize,
}

/// The typed label over the shared grammar's fields; `None` for a form
/// the recorded grammar does not map: an unknown class tag or header
/// form, not exactly one label, a nested label, a node head of another
/// form, a key or id in the label's node (the catchment label carries
/// none), or a settings key block that is not the one reference key.
fn of_record(record: &labels::LabelGroupRecord) -> Option<CatchmentAreaLabel> {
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
    // The node head the class's records carry, over no keys: the
    // label's text is the style's.
    let node = &record.labels[0].node;
    if node.head != NODE_HEAD || !node.keys.is_empty() || !node.ids.is_empty() || !node.nested.is_empty() {
        return None;
    }
    let [key] = record.settings.keys.as_slice() else { return None };
    if key.0 >> 24 != 0x0F || !matches!(key.1, KeyValue::None) {
        return None;
    }
    Some(CatchmentAreaLabel {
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
/// grammar does not map (see [`of_record`]).
pub(super) fn label(data: &[u8], start: usize, end: usize) -> Option<CatchmentAreaLabel> {
    of_record(&labels::record_full(data, start, end)?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::entities::{EntityType, ExtendedEntityData};

    /// The capture pair under `CATCHMENTLABELS_CAP_DIR` (the user's
    /// Grading-3 round: the drawing before and after the application's
    /// own catchment commands saved the catchment and its labels).
    fn done_drawing() -> Option<crate::CadDocument> {
        let dir = std::env::var_os("CATCHMENTLABELS_CAP_DIR")?;
        let path = std::path::Path::new(&dir).join("L5_catchment_labels_done.dwg");
        if !path.exists() {
            return None;
        }
        Some(crate::io::dwg::DwgReader::from_file(&path).unwrap().read().unwrap())
    }

    /// The application-added catchment area label record decodes by its
    /// fields, its class body re-encodes bit for bit at its recorded
    /// position, and its references are the record's: the labelled
    /// catchment soft and hard, the collector style hard.
    #[test]
    fn the_application_label_record_decodes_and_reencodes() {
        let Some(doc) = done_drawing() else { return };
        let mut count = 0;
        for e in doc.entities() {
            let EntityType::Extended(x) = e else { continue };
            let ExtendedEntityData::Civil(a) = &x.data else { continue };
            if a.dxf_name != "AECC_CATCHMENTAREA_LABEL" {
                continue;
            }
            let label = a.catchment_area_label().expect("the record decodes");
            assert_eq!(label.words, (69, 1));
            assert_eq!(label.doubles, [0.0, 0.0, 1.0 / 12.0, 1.0 / 6.0]);
            assert_eq!(label.stagger, 0);
            assert_eq!(label.run_bits, 135);
            assert!(label.overrides.is_empty(), "no text override is stored");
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
            // The references: the labelled catchment soft and hard, the
            // collector style hard between them (soft pointer 4, hard
            // pointer 5; the record stores 0x0F00B590 as its set key).
            let refs = a.typed_handles();
            assert_eq!(refs.len(), 5);
            assert_eq!((refs[0].0, refs[0].1), (0, 4));
            assert_eq!((refs[1].0, refs[1].1), (0, 4));
            assert_eq!(refs[2].1, 4, "the catchment soft");
            assert_eq!(refs[3].1, 5, "the collector style hard");
            assert_eq!(refs[4].0, refs[2].0, "the catchment soft and hard");
            let catchment = crate::types::Handle::new(refs[2].0);
            match doc.get_entity(catchment) {
                Some(EntityType::Extended(cx)) => match &cx.data {
                    ExtendedEntityData::Civil(ca) => assert_eq!(ca.dxf_name, "AECC_CATCHMENT", "the join names the catchment"),
                    _ => panic!("the join is not an arch entity"),
                },
                _ => panic!("the catchment the record names is not in the drawing"),
            }
            assert_eq!(a.decode().strings.first().map(String::as_str), Some("AeccImpCatchmentAreaLabel"));
            count += 1;
        }
        assert_eq!(count, 1, "the capture's one catchment area label");
    }

    /// Forms the class does not store are refused with `None`: a node
    /// key (a flow path label's form), a node head of another form, two
    /// labels, a settings key block of another shape, and a value key
    /// where the reference key sits.
    #[test]
    fn unmapped_forms_are_not_read() {
        use crate::classes::aec::civil::{LabelGroupLabel, LabelGroupRecord, LabelGroupSettings, LabelNode};
        fn record() -> LabelGroupRecord {
            LabelGroupRecord {
                tag: 0b01_0010,
                tag_bits: None,
                guid: [0; 16],
                word: 0x00FF_FFFF,
                bits: 0b010,
                form_byte: None,
                class_word: 0x1002_5F04,
                labels: vec![LabelGroupLabel {
                    node: LabelNode { keys: Vec::new(), head: NODE_HEAD, ids: Vec::new(), nested: Vec::new() },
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
            }
        }
        // the recorded form reads
        assert!(matches!(of_record(&record()), Some(_)));
        // a node key where the class stores none (the flow path label's
        // keyed form)
        let mut keyed = record();
        keyed.labels[0].node.keys.push((0x0107_4038, KeyValue::Long(0)));
        assert_eq!(of_record(&keyed), None);
        // a node head of another form (the offset elevation labels' 1)
        let mut head = record();
        head.labels[0].node.head = (0, 1, 1);
        assert_eq!(of_record(&head), None);
        // two labels: refused
        let mut two = record();
        two.labels.push(two.labels[0].clone());
        assert_eq!(of_record(&two), None);
        // no settings key: refused
        let mut nokey = record();
        nokey.settings.keys.clear();
        assert_eq!(of_record(&nokey), None);
        // a value key where the reference key sits
        let mut value = record();
        value.settings.keys = vec![(0x0101_5013, KeyValue::Long(1))];
        assert_eq!(of_record(&value), None);
    }
}
