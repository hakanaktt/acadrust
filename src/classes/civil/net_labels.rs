//! The pipe network's label entities, read by their fields.
//!
//! Four classes share the one label-record grammar (see
//! [`super::labels::LabelGroupRecord`]) over the part each marks: a pipe
//! plan label (`AECC_PIPE_LABEL`, the application's `AeccDbPipeLabel`),
//! a structure plan label (`AECC_STRUCTURE_LABEL`,
//! `AeccDbStructureLabel`), a pipe profile label
//! (`AECC_PIPE_PROFILE_LABEL`, `AeccDbPipeProfileLabel`) and a spanning
//! pipe label (`AECC_SPANNING_PIPE_LABEL`, `AeccDbSpanningPipeLabel`).
//! Each stores exactly one label naming its part and the standard
//! settings with one reference key (the label set's):
//!
//! ```text
//! shared header (see create/section_grade_break.rs `header`)
//! BL 1, 1 x label        the label, no nested label
//! settings               one reference key, two words, four doubles,
//!                        the stagger
//! class run              the class's own bits, carried verbatim
//! B, BS 0x04BE           closes the record
//! ```
//!
//! The label's keys carry what the label marks. A pipe plan label and
//! a spanning pipe label store the class's part-item id
//! (`0x0D00B038`, the reference application's constant `0x0800B174`)
//! and the anchor as a fraction of the part's length (`0x02001026`,
//! `0.5` the part's middle); a pipe profile label adds the profile
//! view's edge flag (`0x1A001063`) and drags its one label (one
//! override block); a structure plan label sits on its structure, so
//! it carries the structure-relative anchor point (`0x09001055`, the
//! origin) and the fraction key at `0.0` — no item id key (the
//! structure is the entity's reference). The part or parts the label
//! marks, its label style and — a profile label — its profile view are
//! the entity's references (the handle stream), not stored fields.
//!
//! The corpus's records (the D013 tutorial drawings' Pipe Networks-3B
//! and -3C: 22 pipe, 24 structure, 4 pipe profile and 2 spanning pipe
//! labels) all store these forms; the reader refuses a record that
//! stores any other.

use super::alignment::KeyValue;
use super::labels::{self, LabelOverride};

/// The key storing the label's part-item id (the reference
/// application's constant `0x0800B174` in every corpus record; the
/// part the label marks is the entity's reference).
const PART_ID: u32 = 0x0D00_B038;

/// The key giving the label's anchor as a fraction of the part's length
/// (`0.5` the part's middle in the pipe-shaped records; a structure
/// label stores `0.0`).
const ANCHOR_RATIO: u32 = 0x0200_1026;

/// The key giving a structure label's anchor point relative to its
/// structure (the origin in every corpus record).
const STRUCTURE_ANCHOR: u32 = 0x0900_1055;

/// The key giving a pipe profile label's profile-view edge flag (`0` in
/// every corpus record).
const VIEW_FLAG: u32 = 0x1A00_1063;

/// Which network label class a record stores; the classes' typed key
/// sets and node heads differ (see the module docs).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum NetworkLabelKind {
    /// `AECC_PIPE_LABEL` / `AeccDbPipeLabel`.
    Pipe,
    /// `AECC_STRUCTURE_LABEL` / `AeccDbStructureLabel`.
    Structure,
    /// `AECC_PIPE_PROFILE_LABEL` / `AeccDbPipeProfileLabel`.
    PipeProfile,
    /// `AECC_SPANNING_PIPE_LABEL` / `AeccDbSpanningPipeLabel`.
    SpanningPipe,
}

impl NetworkLabelKind {
    /// The kind of a label entity's DXF name; `None` for every other
    /// class.
    pub fn of_dxf_name(dxf_name: &str) -> Option<Self> {
        Some(match dxf_name {
            "AECC_PIPE_LABEL" => Self::Pipe,
            "AECC_STRUCTURE_LABEL" => Self::Structure,
            "AECC_PIPE_PROFILE_LABEL" => Self::PipeProfile,
            "AECC_SPANNING_PIPE_LABEL" => Self::SpanningPipe,
            _ => return None,
        })
    }
}

/// A pipe network label, by its fields.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct NetworkPartLabel {
    /// The class whose record the label was read from; the classes'
    /// key sets and node heads differ (see the module docs).
    pub kind: NetworkLabelKind,
    /// The part-item id the label's key stores (key `0x0D00B038`;
    /// `0x0800B174` in every corpus record that carries it — the
    /// reference application's constant for the class's part property,
    /// the same in every record). The part the label marks is the
    /// entity's reference, not this value. `None` where the record
    /// stores no such key (a structure label names its structure in
    /// the handle stream only).
    pub item_id: Option<i32>,
    /// The label's anchor as a fraction of the part's length (key
    /// `0x02001026`; `0.5` — the part's middle — in every pipe plan
    /// and spanning pipe record, the pipe profile labels' anchor along
    /// the profiled pipe, `0.0` in the structure records).
    pub anchor_ratio: f64,
    /// A structure label's anchor point relative to its structure (key
    /// `0x09001055`; the origin in every corpus record).
    pub structure_anchor: Option<[f64; 3]>,
    /// A pipe profile label's profile-view edge flag (key
    /// `0x1A001063`; `0` in every corpus record).
    pub view_flag: Option<u8>,
    /// The label's override blocks (a dragged or flipped label's state;
    /// the corpus's pipe profile labels carry one each, the other
    /// classes none).
    pub overrides: Vec<LabelOverride>,
    /// The settings' one reference key (the label set's; `0x0F00B43B`
    /// for the pipe-shaped classes, `0x0F00B43C` for the structure
    /// labels in the corpus — the type byte `0x0F` marks the reference,
    /// the handle it takes sits in the record's handle stream).
    pub style_key: u32,
    /// The settings' two words (71 and the default dimension anchor
    /// option 1 for the pipe-shaped classes, 77 and 1 for the structure
    /// labels in the corpus).
    pub words: (u32, u32),
    /// The settings' four doubles (the anchor value, the weeding and
    /// the two stagger line heights).
    pub doubles: [f64; 4],
    /// The label stagger (0 none in every corpus record).
    pub stagger: u32,
    /// The 16 bytes the record carries after its class tag. The
    /// application does not keep them — residual bytes the reader skips
    /// but carries, so a label rebuilt from a recorded drawing writes
    /// them back verbatim (the #688 `guid` precedent).
    #[cfg_attr(feature = "serde", serde(default))]
    pub guid: [u8; 16],
    /// The class's own run: the bits between the settings' end and the
    /// closing bit, byte-aligned from the section's start, carried
    /// verbatim (`run_bits` may be fewer than `run.len() * 8` — the
    /// last byte holds the run's final bits; the #688 `guid`
    /// precedent).
    pub run: Vec<u8>,
    /// The class run's bit count.
    pub run_bits: usize,
}

/// The typed label over the shared grammar's fields; `None` for a form
/// the recorded grammar does not map: an unknown class tag or header
/// form, not exactly one label, a nested label, a key block beyond the
/// class's own keys or with another value type, a node head or id list
/// of another form, or a settings key block that is not the one
/// reference key.
fn of_record(kind: NetworkLabelKind, record: &labels::LabelGroupRecord) -> Option<NetworkPartLabel> {
    if record.labels.len() != 1 {
        return None;
    }
    // The shared header's recorded forms: the plain class tag and the
    // 3 trailing bits 0b010, not closed early; the long between the
    // 0x04BE0000 word and the trailing bits is the pipe-shaped
    // classes' `0x0800B174`, the structure labels' `0x00FFFFFF`.
    if record.tag != 0b01_0010
        || record.tag_bits.is_some()
        || record.bits != 0b010
        || record.close
        || record.word != match kind {
            NetworkLabelKind::Structure => 0x00FF_FFFF,
            _ => 0x0800_B174,
        }
    {
        return None;
    }
    // The node head and the id list the class's records carry.
    let node = &record.labels[0].node;
    let (node_head, ids) = match kind {
        NetworkLabelKind::Pipe | NetworkLabelKind::SpanningPipe => ((0, 1, 0x5000), vec![ANCHOR_RATIO]),
        NetworkLabelKind::Structure => ((0, 1, 0x6000), vec![ANCHOR_RATIO, STRUCTURE_ANCHOR]),
        NetworkLabelKind::PipeProfile => ((0, 1, 0x7000), vec![ANCHOR_RATIO, VIEW_FLAG]),
    };
    if node.head != node_head || node.ids != ids || !node.nested.is_empty() {
        return None;
    }
    // The class's keys, in stored order, with their value types.
    let mut item_id = None;
    let mut anchor_ratio = None;
    let mut structure_anchor = None;
    let mut view_flag = None;
    for (key, value) in &node.keys {
        match (*key, value) {
            (PART_ID, KeyValue::Long(id)) if item_id.is_none() => item_id = Some(*id),
            (ANCHOR_RATIO, KeyValue::Double(d)) if anchor_ratio.is_none() => anchor_ratio = Some(*d),
            (STRUCTURE_ANCHOR, KeyValue::Vector(p)) if structure_anchor.is_none() => structure_anchor = Some(*p),
            (VIEW_FLAG, KeyValue::Byte(b)) if view_flag.is_none() => view_flag = Some(*b),
            _ => return None,
        }
    }
    match kind {
        NetworkLabelKind::Pipe | NetworkLabelKind::SpanningPipe => {
            if item_id.is_none() || structure_anchor.is_some() || view_flag.is_some() {
                return None;
            }
        }
        NetworkLabelKind::Structure => {
            if item_id.is_some() || view_flag.is_some() || structure_anchor.is_none() {
                return None;
            }
        }
        NetworkLabelKind::PipeProfile => {
            if item_id.is_none() || structure_anchor.is_some() || view_flag.is_none() {
                return None;
            }
        }
    }
    let [key] = record.settings.keys.as_slice() else { return None };
    if key.0 >> 24 != 0x0F || !matches!(key.1, KeyValue::None) {
        return None;
    }
    Some(NetworkPartLabel {
        kind,
        item_id,
        anchor_ratio: anchor_ratio?,
        structure_anchor,
        view_flag,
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

/// The shared record form of the four network label classes, by its
/// fields (see the module docs for the per-class key sets); `None` for
/// a form the recorded grammar does not map (see [`of_record`]).
pub(super) fn group(kind: NetworkLabelKind, data: &[u8], start: usize, end: usize) -> Option<NetworkPartLabel> {
    let record = labels::record_full(data, start, end)?;
    of_record(kind, &record)
}


#[cfg(test)]
mod tests {
    use super::*;
    use crate::classes::civil::{LabelGroupLabel, LabelGroupRecord, LabelGroupSettings, LabelNode};

    /// A pipe plan label of the corpus's form, as a typed record.
    fn corpus_record(kind: NetworkLabelKind) -> LabelGroupRecord {
        type Keys = Vec<(u32, KeyValue)>;
        let (keys, head, ids, overrides): (Keys, (u8, u8, u32), Vec<u32>, Vec<LabelOverride>) = match kind {
            NetworkLabelKind::Structure => (
                vec![(STRUCTURE_ANCHOR, KeyValue::Vector([0.0; 3])), (ANCHOR_RATIO, KeyValue::Double(0.0))],
                (0, 1, 0x6000),
                vec![ANCHOR_RATIO, STRUCTURE_ANCHOR],
                Vec::new(),
            ),
            NetworkLabelKind::PipeProfile => (
                vec![(VIEW_FLAG, KeyValue::Byte(0)), (PART_ID, KeyValue::Long(0x0800_B174)), (ANCHOR_RATIO, KeyValue::Double(0.5))],
                (0, 1, 0x7000),
                vec![ANCHOR_RATIO, VIEW_FLAG],
                vec![LabelOverride { blocks: Vec::new() }],
            ),
            _ => (
                vec![(PART_ID, KeyValue::Long(0x0800_B174)), (ANCHOR_RATIO, KeyValue::Double(0.5))],
                (0, 1, 0x5000),
                vec![ANCHOR_RATIO],
                Vec::new(),
            ),
        };
        LabelGroupRecord {
            tag: 0b01_0010,
            tag_bits: None,
            guid: [0; 16],
            word: match kind {
                NetworkLabelKind::Structure => 0x00FF_FFFF,
                _ => 0x0800_B174,
            },
            bits: 0b010,
            form_byte: None,
            class_word: 0x1002_5F04,
            labels: vec![LabelGroupLabel {
                node: LabelNode { keys, head, ids, nested: Vec::new() },
                overrides,
            }],
            settings: LabelGroupSettings {
                keys: vec![(0x0F00_B43C, KeyValue::None)],
                words: (71, 1),
                doubles: [0.0, 0.0, 1.0 / 12.0, 1.0 / 6.0],
                stagger: 0,
            },
            residual: vec![0x08, 0x38, 0xB0, 0x00, 0x02, 0x0E],
            residual_bits: 45,
            close: false,
        }
    }

    #[test]
    fn the_recorded_forms_read_by_their_fields() {
        // A pipe plan label: the part-item id, the middle anchor, the
        // pipe label set's key.
        let mut pipe = corpus_record(NetworkLabelKind::Pipe);
        pipe.settings.keys[0].0 = 0x0F00_B43B;
        let g = of_record(NetworkLabelKind::Pipe, &pipe).expect("the recorded pipe form reads");
        assert_eq!(g.item_id, Some(0x0800_B174));
        assert_eq!(g.anchor_ratio, 0.5);
        assert_eq!(g.structure_anchor, None);
        assert_eq!(g.view_flag, None);
        assert!(g.overrides.is_empty());
        assert_eq!(g.style_key, 0x0F00_B43B);
        // A structure plan label: no item id, the origin anchor.
        let structure = corpus_record(NetworkLabelKind::Structure);
        let g = of_record(NetworkLabelKind::Structure, &structure).expect("the recorded structure form reads");
        assert_eq!(g.item_id, None);
        assert_eq!(g.structure_anchor, Some([0.0; 3]));
        assert_eq!(g.anchor_ratio, 0.0);
        // A spanning pipe label reads as its class.
        let spanning = corpus_record(NetworkLabelKind::SpanningPipe);
        assert!(of_record(NetworkLabelKind::SpanningPipe, &spanning).is_some());
        // A pipe profile label: the view flag and its one override.
        let profile = corpus_record(NetworkLabelKind::PipeProfile);
        let g = of_record(NetworkLabelKind::PipeProfile, &profile).expect("the recorded profile form reads");
        assert_eq!(g.view_flag, Some(0));
        assert_eq!(g.overrides.len(), 1);
    }

    #[test]
    fn unmapped_forms_are_not_read() {
        // A form is read only as its own class: a pipe record as a
        // structure label is not the structure form (the item id key
        // and the node head differ).
        let pipe = corpus_record(NetworkLabelKind::Pipe);
        assert_eq!(of_record(NetworkLabelKind::Structure, &pipe), None);
        // Two labels (the corpus stores one), a nested label, a
        // settings key block beyond the one reference key and a value
        // key where the reference key sits are all refused.
        let mut two = corpus_record(NetworkLabelKind::Pipe);
        two.labels.push(two.labels[0].clone());
        assert_eq!(of_record(NetworkLabelKind::Pipe, &two), None);
        let mut nested = corpus_record(NetworkLabelKind::Pipe);
        nested.labels[0].node.nested.push(LabelNode { keys: Vec::new(), head: (0, 1, 0x5000), ids: Vec::new(), nested: Vec::new() });
        assert_eq!(of_record(NetworkLabelKind::Pipe, &nested), None);
        let mut no_key = corpus_record(NetworkLabelKind::Pipe);
        no_key.settings.keys.clear();
        assert_eq!(of_record(NetworkLabelKind::Pipe, &no_key), None);
        let mut value_key = corpus_record(NetworkLabelKind::Pipe);
        value_key.settings.keys[0].1 = KeyValue::Long(1);
        assert_eq!(of_record(NetworkLabelKind::Pipe, &value_key), None);
        // The header's long is the class's own: the structure record's
        // 0x00FFFFFF on a pipe record is not the pipe form.
        let mut word = corpus_record(NetworkLabelKind::Pipe);
        word.word = 0x00FF_FFFF;
        assert_eq!(of_record(NetworkLabelKind::Pipe, &word), None);
        // A pipe label with an override (a dragged plan label) reads,
        // the override carried as the typed value it is.
        let mut dragged = corpus_record(NetworkLabelKind::Pipe);
        dragged.labels[0].overrides.push(LabelOverride { blocks: Vec::new() });
        assert_eq!(
            of_record(NetworkLabelKind::Pipe, &dragged).map(|g| g.overrides.len()),
            Some(1)
        );
    }
}
