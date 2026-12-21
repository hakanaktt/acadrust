//! The section view's label groups a section view carries over its
//! section (`AECC_SECTION_OFFSET_LABEL_GROUP`,
//! `AECC_SECTION_MINOR_OFFSET_LABEL_GROUP`,
//! `AECC_SECTION_SEGMENT_LABEL_GROUP` and
//! `AECC_SECTION_CORRIDOR_POINT_LABEL_GROUP`): one record per labelled
//! section and view, naming the offset, minor offset, link and corridor
//! point labels the view shows.
//!
//! Each record stores the shared label-group grammar (see
//! [`super::labels::LabelGroupRecord`]) with the class's own run behind
//! the settings. The offset and minor offset groups store one label per
//! labelled offset; the segment group stores one label per labelled
//! link of the section; the corridor point group either stores no
//! labels (the application generates the corridor point labels from
//! the corridor's feature points, the section grade break groups'
//! precedent) or one label per labelled point of the corridor section
//! (the second capture's form, L3_section_labels_done2: 54 labels the
//! application wrote over the view's corridor section). A stored
//! corridor point label names its point by an index key (`0x0102C115`;
//! 0..26 in the capture's labels) and carries five zero keys beside it
//! (`0x0104A608`, `0x0104A609`, `0x0104A61D` longs, `0x0304D216` and
//! `0x1A02C10F` bytes) plus two keys whose values it does not store
//! (`0x0404D20A`, `0x0F04D215` — ids only). The record's texts are
//! the class text and four empty strings — the
//! labels' visible text comes from their label styles at layout time.
//! The section, the label style and the section view are the record's
//! references (the handle stream), not stored fields:
//!
//! ```text
//! references: soft 0, soft 0, the section (soft), the label style
//!   (hard), the section view (soft), and per stored label a
//!   (section hard, view soft) pair — a (subassembly soft, section
//!   hard, view soft) triple for a stored corridor point label, the
//!   subassembly the labelled point's shape belongs to; the minor
//!   offset group appends one more reference, the offset label group
//!   of the same view
//! ```
//!
//! The four classes' reference keys are the label set keys the label
//! style collections carry (`0x0F00B44F` offset, `0x0F00B450` minor
//! offset, `0x0F00B452` link, `0x0F00B599` corridor point — the grade
//! break groups' `0x0F00B451` between the first two). The capture's
//! records (L3_section_labels_done, the user's application-added
//! labels: one group of each class over one section and view) all read.

use super::KeyValue;
use super::labels::{self, LabelGroupRecord};

/// The offset labels' offset key (`0x0202C012`): the labelled offset.
const OFFSET_KEY: u32 = 0x0202_C012;
/// The offset labels' second double key (`0x0202C10A`); 100 in the
/// capture's labels.
const EXTRA_DOUBLE_KEY: u32 = 0x0202_C10A;
/// The minor offset labels' second double key (`0x0202C10B`); 50 in the
/// capture's labels.
const MINOR_DOUBLE_KEY: u32 = 0x0202_C10B;
/// The link labels' position key (`0x0202C10C`): where along the link
/// the label sits, as a fraction of the link.
const POSITION_KEY: u32 = 0x0202_C10C;
/// The link labels' link key (`0x0102C10D`): the labelled link's index.
const LINK_KEY: u32 = 0x0102_C10D;
/// The byte key every label of the four classes carries (`0x1A02C10F`);
/// 0 in the capture's labels.
const BYTE_KEY: u32 = 0x1A02_C10F;
/// The first of the two keys the offset labels list whose values they
/// do not store (`0x0302C108`).
const ELEVATION_ID_KEY: u32 = 0x0302_C108;
/// The second of the two keys the offset labels list whose values they
/// do not store (`0x0302C109`).
const GRADE_ID_KEY: u32 = 0x0302_C109;
/// The stored corridor point label's index key (`0x0102C115`): the
/// value that distinguishes the label (0..26 in the second capture's
/// labels; which point of the corridor section it names is not on
/// record beyond the values).
const POINT_INDEX_KEY: u32 = 0x0102_C115;
/// The first of the three zero long keys a stored corridor point label
/// carries (`0x0104A608`).
const POINT_LONG_KEY: u32 = 0x0104_A608;
/// The second of the three zero long keys (`0x0104A609`).
const POINT_LONG_KEY_2: u32 = 0x0104_A609;
/// The third of the three zero long keys (`0x0104A61D`).
const POINT_LONG_KEY_3: u32 = 0x0104_A61D;
/// The zero byte key a stored corridor point label carries
/// (`0x0304D216`).
const POINT_BYTE_KEY: u32 = 0x0304_D216;
/// The first of the two keys a stored corridor point label lists whose
/// values it does not store (`0x0404D20A`).
const POINT_NONE_KEY: u32 = 0x0404_D20A;
/// The second of the two (`0x0F04D215` — a reference key).
const POINT_REF_KEY: u32 = 0x0F04_D215;

/// The settings every one of the four classes' records carries after
/// its labels: the label set's reference key, the two words (69 and the
/// default dimension anchor option), the four doubles (the anchor
/// value, the weeding and the two stagger line heights) and the label
/// stagger.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct SectionLabelSettings {
    /// The settings' one reference key (the class's label set key,
    /// `0x0F00B44F`/`0x0F00B450`/`0x0F00B452`/`0x0F00B599` — the type
    /// byte `0x0F` marks the reference; the handle it takes sits in the
    /// record's handle stream, its label style).
    pub style_key: u32,
    /// The settings' two words: 69 and the default dimension anchor
    /// option (`69, 1` in the capture's records — option 1 anchors
    /// above the labelled point).
    pub words: (u32, u32),
    /// The settings' four doubles: the anchor value, the weeding and
    /// the two stagger line heights (`0.125, 0.0, 1/12, 1/6` in the
    /// capture's records — the anchor value the grade break groups'
    /// records carry as 0.0).
    pub doubles: [f64; 4],
    /// The label stagger (0 none, 1 both sides, 2 right, 3 left).
    pub stagger: u32,
}

/// The key one offset label stores its position by: the offset key for
/// the labels that name an offset, or one of the two slot keys — the
/// elevation slot or the grade slot — with a byte in the offset key's
/// place. The application's own saved section-labels stages (the
/// appcheck3 P1/P2 drawings' offset groups, the s3fix14 lane's
/// md5-verified stages) store their first label with the elevation
/// slot and their last with the grade slot; every label between stores
/// the offset key.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum SectionOffsetPosition {
    /// The offset key (`0x0202C012`): the offset the label names, in
    /// the section's offset units (the capture's labels name
    /// -113.5258…, -100, 0, 100 and 130.1200…).
    Offset(f64),
    /// The elevation slot key (`0x0302C108`): a byte in the offset
    /// key's place (1 in the saved stages' first labels).
    Elevation(u8),
    /// The grade slot key (`0x0302C109`): a byte in the offset key's
    /// place (1 in the saved stages' last labels).
    Grade(u8),
}

/// One offset label of an offset label group: the key it stores its
/// position by, the two keys beside it and the label node's id list.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct SectionOffsetLabel {
    /// The label's position: the offset key for the labels that name
    /// an offset, or the elevation's or grade's slot with a byte in
    /// the offset key's place (see [`SectionOffsetPosition`]).
    pub position: SectionOffsetPosition,
    /// The label's byte key (`0x1A02C10F`; 0 in the capture's labels —
    /// the application's name for it is not on record; carried, not
    /// interpreted).
    pub unknown_byte: u8,
    /// The label's second double key (`0x0202C10A`; 100 in the
    /// capture's labels — not on record beyond the value).
    pub unknown_double: f64,
    /// The label node's id list, verbatim: the position key's id, the
    /// ids `0x0302C108`/`0x0302C109` of the elevation's and grade's
    /// slots (the section's elevation and grade at the offset, by the
    /// class text's property set — the values ride with the section,
    /// not the label; the app-saved stages' labels store a byte in one
    /// of the two slots in the offset key's place) and the byte key's.
    pub ids: Vec<u32>,
}

/// The section view's offset label group
/// (`AECC_SECTION_OFFSET_LABEL_GROUP`, the application's
/// `AeccDbSectionOffsetLabeling`): one label per offset the user picked
/// on the group's section.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct SectionOffsetLabelGroup {
    /// The settings (the label set's reference key, the two words, the
    /// four doubles, the stagger).
    pub settings: SectionLabelSettings,
    /// The labels, in stored order.
    pub labels: Vec<SectionOffsetLabel>,
    /// The 16 bytes the record carries after its class tag (zeros in
    /// the capture's records — residual bytes the reader carries, so a
    /// group rebuilt from a recorded drawing writes them back verbatim;
    /// the #688 `guid` precedent).
    pub guid: [u8; 16],
    /// The class's own run: the bits between the settings' end and the
    /// closing bit, byte-aligned from the section's start, carried
    /// verbatim (`run_bits` may be fewer than `run.len() * 8` — the
    /// last byte holds the run's final bits; the #688 `guid`
    /// precedent). 127 bits in the capture's record.
    pub run: Vec<u8>,
    /// The class run's bit count.
    pub run_bits: usize,
}

/// One minor offset label of a minor offset label group.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct SectionMinorOffsetLabel {
    /// The offset the label names, in the section's offset units (the
    /// capture's labels name -50 and 50).
    pub offset: f64,
    /// The label's second double key (`0x0202C10B`; 50 in the
    /// capture's labels — not on record beyond the value).
    pub unknown_double: f64,
    /// The label's byte key (`0x1A02C10F`; 0 in the capture's labels).
    pub unknown_byte: u8,
    /// The label's third double key (`0x0202C10A`; 100 in the
    /// capture's labels — the same key the offset labels carry).
    pub unknown_double_2: f64,
    /// The label's drag position, when the record stores the captured
    /// drag override: exactly one override of one block in the drag
    /// form (words (0, 0), 2 bits 00, RC 8, the property id 0x02, set
    /// `0x0CC0`, the position as the grammar's type-9 offset point —
    /// the captured form on the O0 pair's dragged minor offset label).
    /// `None` for a label without an override; any other override form
    /// leaves the whole group unread.
    pub override_position: Option<[f64; 3]>,
    /// The label node's id list, verbatim (the stored keys' ids).
    pub ids: Vec<u32>,
}

/// The section view's minor offset label group
/// (`AECC_SECTION_MINOR_OFFSET_LABEL_GROUP`, the application's
/// `AeccDbSectionMinorOffsetLabeling`): one label per minor offset
/// between the offsets the view's offset label group names. The
/// record's handle stream ends in one more reference than the other
/// classes': the offset label group of the same view.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct SectionMinorOffsetLabelGroup {
    /// The settings (the label set's reference key, the two words, the
    /// four doubles, the stagger).
    pub settings: SectionLabelSettings,
    /// The labels, in stored order.
    pub labels: Vec<SectionMinorOffsetLabel>,
    /// The record's 16 residual bytes after its class tag (see
    /// [`SectionOffsetLabelGroup::guid`]).
    pub guid: [u8; 16],
    /// The class's own run, carried verbatim; 127 bits in the capture's
    /// record.
    pub run: Vec<u8>,
    /// The class run's bit count.
    pub run_bits: usize,
}

/// One link label of a link label group: the link it sits on and where
/// along the link.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct SectionSegmentLabel {
    /// Where along the link the label sits, as a fraction of the link
    /// (0.5 — the link's middle — in the capture's labels).
    pub position: f64,
    /// The labelled link's index in the section (1-based; 1..=16 in the
    /// capture's record — one label per link of the section).
    pub link: u32,
    /// The label's byte key (`0x1A02C10F`; 0 in the capture's labels).
    pub unknown_byte: u8,
    /// The label node's id list, verbatim (the stored keys' ids).
    pub ids: Vec<u32>,
}

/// The section view's link label group
/// (`AECC_SECTION_SEGMENT_LABEL_GROUP`, the application's
/// `AeccDbSectionSegmentLabeling`): one label per link of the section
/// the view shows.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct SectionSegmentLabelGroup {
    /// The settings (the label set's reference key, the two words, the
    /// four doubles, the stagger).
    pub settings: SectionLabelSettings,
    /// The labels, in stored order.
    pub labels: Vec<SectionSegmentLabel>,
    /// The record's 16 residual bytes after its class tag (see
    /// [`SectionOffsetLabelGroup::guid`]).
    pub guid: [u8; 16],
    /// The class's own run, carried verbatim; 61 bits in the capture's
    /// record.
    pub run: Vec<u8>,
    /// The class run's bit count.
    pub run_bits: usize,
}

/// One stored corridor point label: the index that distinguishes it,
/// the zero keys beside it and the label node's id list.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct SectionCorridorPointLabel {
    /// The label's index key (`0x0102C115`; 0..26 in the second
    /// capture's labels — which point of the corridor section it names
    /// is not on record beyond the values).
    pub index: u32,
    /// The label's first zero long key (`0x0104A608`; 0 in the
    /// capture's labels).
    pub unknown_long: u32,
    /// The label's second zero long key (`0x0104A609`; 0 in the
    /// capture's labels).
    pub unknown_long_2: u32,
    /// The label's third zero long key (`0x0104A61D`; 0 in the
    /// capture's labels).
    pub unknown_long_3: u32,
    /// The label's zero byte key (`0x0304D216`; 0 in the capture's
    /// labels).
    pub unknown_byte: u8,
    /// The label's zero byte key of the other classes (`0x1A02C10F`; 0
    /// in the capture's labels).
    pub unknown_byte_2: u8,
    /// The label node's id list, verbatim: the stored keys' ids and the
    /// ids `0x0404D20A`/`0x0F04D215` of keys whose values the label
    /// does not store.
    pub ids: Vec<u32>,
}

/// The section view's corridor point label group
/// (`AECC_SECTION_CORRIDOR_POINT_LABEL_GROUP`, the application's
/// `AeccDbSectionCorridorPointLabeling`): the group that names the
/// corridor point labels the view shows. The record either stores no
/// labels — the application generates them from the corridor's feature
/// points (the section grade break groups' precedent) — or one label
/// per labelled point of the corridor section (the second capture's
/// form), so the typed group is its settings, its labels and the
/// class's own run. A stored label's references are a (subassembly
/// soft, section hard, view soft) triple.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct SectionCorridorPointGroup {
    /// The settings (the label set's reference key, the two words, the
    /// four doubles, the stagger).
    pub settings: SectionLabelSettings,
    /// The stored labels, in stored order (empty in the first
    /// capture's record; 54 labels in the second capture's record).
    pub labels: Vec<SectionCorridorPointLabel>,
    /// The record's 16 residual bytes after its class tag (see
    /// [`SectionOffsetLabelGroup::guid`]).
    pub guid: [u8; 16],
    /// The class's own run, carried verbatim; 61 bits in the capture's
    /// record.
    pub run: Vec<u8>,
    /// The class run's bit count.
    pub run_bits: usize,
}

/// The shared header and settings of the four classes' records: `None`
/// when the record stores another header form (the writers' plain class
/// tag `0b010010`, the `0xFFFFFF` word, the 3 trailing bits `0b010`, not
/// closed early) or a settings key block that is not the one reference
/// key.
fn of_header(record: &LabelGroupRecord) -> Option<SectionLabelSettings> {
    if record.tag != 0b01_0010
        || record.tag_bits.is_some()
        || record.word != 0x00FF_FFFF
        || record.bits != 0b010
        || record.class_word != 0x1002_5F04
        || record.close
    {
        return None;
    }
    let [key] = record.settings.keys.as_slice() else { return None };
    if key.0 >> 24 != 0x0F || !matches!(key.1, KeyValue::None) {
        return None;
    }
    Some(SectionLabelSettings {
        style_key: key.0,
        words: record.settings.words,
        doubles: record.settings.doubles,
        stagger: record.settings.stagger,
    })
}

/// The label node's head and id list of the class's records: `None`
/// for a node head or id list of another form. The offset labels list
/// the two unstored keys' ids after the offset key's own id; the minor
/// offset and link labels list their stored keys' ids only.
fn checked_ids(node: &labels::LabelNode, head: (u8, u8, u32), ids: &[u32]) -> Option<()> {
    (node.head == head && node.ids == ids && node.nested.is_empty()).then_some(())
}

/// The typed offset label group over the shared grammar's fields;
/// `None` for a form the recorded grammar does not map: a label with a
/// nested label, an override block, a key block beyond the class's own
/// keys or with another value type (the position rides the offset key
/// as a double, or the elevation's or grade's slot as a byte — see
/// [`SectionOffsetPosition`]), a node head or id list of another form,
/// or a header or settings of another form (see [`of_header`]).
fn offset_of_record(record: &LabelGroupRecord) -> Option<SectionOffsetLabelGroup> {
    let settings = of_header(record)?;
    let mut labels_out = Vec::new();
    for label in &record.labels {
        let node = &label.node;
        checked_ids(node, (0, 1, 0x3000), &[OFFSET_KEY, ELEVATION_ID_KEY, GRADE_ID_KEY, BYTE_KEY])?;
        if !label.overrides.is_empty() {
            return None;
        }
        let mut position = None;
        let mut unknown_double = None;
        let mut unknown_byte = None;
        for (key, value) in &node.keys {
            match (*key, value) {
                (OFFSET_KEY, KeyValue::Double(d)) if position.is_none() => {
                    position = Some(SectionOffsetPosition::Offset(*d))
                }
                (ELEVATION_ID_KEY, KeyValue::Byte(b)) if position.is_none() => {
                    position = Some(SectionOffsetPosition::Elevation(*b))
                }
                (GRADE_ID_KEY, KeyValue::Byte(b)) if position.is_none() => {
                    position = Some(SectionOffsetPosition::Grade(*b))
                }
                (EXTRA_DOUBLE_KEY, KeyValue::Double(d)) if unknown_double.is_none() => unknown_double = Some(*d),
                (BYTE_KEY, KeyValue::Byte(b)) if unknown_byte.is_none() => unknown_byte = Some(*b),
                _ => return None,
            }
        }
        labels_out.push(SectionOffsetLabel {
            position: position?,
            unknown_byte: unknown_byte?,
            unknown_double: unknown_double?,
            ids: node.ids.clone(),
        });
    }
    Some(SectionOffsetLabelGroup {
        settings,
        labels: labels_out,
        guid: record.guid,
        run: record.residual.clone(),
        run_bits: record.residual_bits,
    })
}

/// The captured drag override's position: `Some(None)` for a label
/// without an override, `Some(Some(position))` for exactly one
/// override of the drag form (words (0, 0), 2 bits 00, RC 8, one
/// property of the id/set/value the application's drags carry), and
/// `None` — the group unread — for any other override form.
fn drag_override(overrides: &[labels::LabelOverride]) -> Option<Option<[f64; 3]>> {
    match overrides {
        [] => Some(None),
        [o] => match o.blocks.as_slice() {
            [b] if b.words == (0, 0) && b.bits == 0b00 && b.rc == 8 => match b.properties.as_slice() {
                [p] if p.id == 2 && p.set == 0x0CC0 => match p.value {
                    labels::LabelValue::Offset(pos) => Some(Some(pos)),
                    _ => None,
                },
                _ => None,
            },
            _ => None,
        },
        [..] => None,
    }
}

/// The typed minor offset label group over the shared grammar's fields;
/// `None` for a form the recorded grammar does not map (see
/// [`offset_of_record`]).
fn minor_offset_of_record(record: &LabelGroupRecord) -> Option<SectionMinorOffsetLabelGroup> {
    let settings = of_header(record)?;
    let mut labels_out = Vec::new();
    for label in &record.labels {
        let node = &label.node;
        checked_ids(node, (0, 1, 0x3000), &[OFFSET_KEY, BYTE_KEY])?;
        let override_position = drag_override(&label.overrides)?;
        let mut offset = None;
        let mut unknown_double = None;
        let mut unknown_byte = None;
        let mut unknown_double_2 = None;
        for (key, value) in &node.keys {
            match (*key, value) {
                (OFFSET_KEY, KeyValue::Double(d)) if offset.is_none() => offset = Some(*d),
                (MINOR_DOUBLE_KEY, KeyValue::Double(d)) if unknown_double.is_none() => unknown_double = Some(*d),
                (BYTE_KEY, KeyValue::Byte(b)) if unknown_byte.is_none() => unknown_byte = Some(*b),
                (EXTRA_DOUBLE_KEY, KeyValue::Double(d)) if unknown_double_2.is_none() => unknown_double_2 = Some(*d),
                _ => return None,
            }
        }
        labels_out.push(SectionMinorOffsetLabel {
            offset: offset?,
            unknown_double: unknown_double?,
            unknown_byte: unknown_byte?,
            unknown_double_2: unknown_double_2?,
            override_position,
            ids: node.ids.clone(),
        });
    }
    Some(SectionMinorOffsetLabelGroup {
        settings,
        labels: labels_out,
        guid: record.guid,
        run: record.residual.clone(),
        run_bits: record.residual_bits,
    })
}

/// The typed link label group over the shared grammar's fields; `None`
/// for a form the recorded grammar does not map (see
/// [`offset_of_record`]).
fn segment_of_record(record: &LabelGroupRecord) -> Option<SectionSegmentLabelGroup> {
    let settings = of_header(record)?;
    let mut labels_out = Vec::new();
    for label in &record.labels {
        let node = &label.node;
        checked_ids(node, (0, 1, 0x3001), &[LINK_KEY, BYTE_KEY])?;
        if !label.overrides.is_empty() {
            return None;
        }
        let mut position = None;
        let mut link = None;
        let mut unknown_byte = None;
        for (key, value) in &node.keys {
            match (*key, value) {
                (POSITION_KEY, KeyValue::Double(d)) if position.is_none() => position = Some(*d),
                (LINK_KEY, KeyValue::Long(l)) if link.is_none() => link = Some(u32::try_from(*l).ok()?),
                (BYTE_KEY, KeyValue::Byte(b)) if unknown_byte.is_none() => unknown_byte = Some(*b),
                _ => return None,
            }
        }
        labels_out.push(SectionSegmentLabel {
            position: position?,
            link: link?,
            unknown_byte: unknown_byte?,
            ids: node.ids.clone(),
        });
    }
    Some(SectionSegmentLabelGroup {
        settings,
        labels: labels_out,
        guid: record.guid,
        run: record.residual.clone(),
        run_bits: record.residual_bits,
    })
}

/// The typed stored corridor point label over the label node's keys;
/// `None` for a label with a nested label, an override block, a key
/// block beyond the class's own keys or with another value type, or a
/// node head or id list of another form.
fn corridor_point_label_of(node: &labels::LabelNode) -> Option<SectionCorridorPointLabel> {
    checked_ids(
        node,
        (0, 1, 0x3003),
        &[
            POINT_INDEX_KEY,
            POINT_LONG_KEY,
            POINT_LONG_KEY_2,
            POINT_LONG_KEY_3,
            POINT_BYTE_KEY,
            POINT_NONE_KEY,
            POINT_REF_KEY,
            BYTE_KEY,
        ],
    )?;
    let mut index = None;
    let mut unknown_long = None;
    let mut unknown_long_2 = None;
    let mut unknown_long_3 = None;
    let mut unknown_byte = None;
    let mut unknown_byte_2 = None;
    for (key, value) in &node.keys {
        match (*key, value) {
            (POINT_INDEX_KEY, KeyValue::Long(l)) if index.is_none() => index = Some(u32::try_from(*l).ok()?),
            (POINT_LONG_KEY, KeyValue::Long(l)) if unknown_long.is_none() => unknown_long = Some(u32::try_from(*l).ok()?),
            (POINT_LONG_KEY_2, KeyValue::Long(l)) if unknown_long_2.is_none() => unknown_long_2 = Some(u32::try_from(*l).ok()?),
            (POINT_LONG_KEY_3, KeyValue::Long(l)) if unknown_long_3.is_none() => unknown_long_3 = Some(u32::try_from(*l).ok()?),
            (POINT_BYTE_KEY, KeyValue::Byte(b)) if unknown_byte.is_none() => unknown_byte = Some(*b),
            (BYTE_KEY, KeyValue::Byte(b)) if unknown_byte_2.is_none() => unknown_byte_2 = Some(*b),
            // The two keys whose values the label does not store; they
            // ride in the key list valueless and in the id list.
            (POINT_NONE_KEY, KeyValue::None) | (POINT_REF_KEY, KeyValue::None) => {}
            _ => return None,
        }
    }
    Some(SectionCorridorPointLabel {
        index: index?,
        unknown_long: unknown_long?,
        unknown_long_2: unknown_long_2?,
        unknown_long_3: unknown_long_3?,
        unknown_byte: unknown_byte?,
        unknown_byte_2: unknown_byte_2?,
        ids: node.ids.clone(),
    })
}

/// The typed corridor point group over the shared grammar's fields;
/// `None` for a form the recorded grammar does not map: a stored label
/// of another form (see [`corridor_point_label_of`]) or a header or
/// settings of another form (see [`of_header`]).
fn corridor_point_of_record(record: &LabelGroupRecord) -> Option<SectionCorridorPointGroup> {
    let mut labels_out = Vec::new();
    for label in &record.labels {
        if !label.overrides.is_empty() {
            return None;
        }
        labels_out.push(corridor_point_label_of(&label.node)?);
    }
    Some(SectionCorridorPointGroup {
        settings: of_header(record)?,
        labels: labels_out,
        guid: record.guid,
        run: record.residual.clone(),
        run_bits: record.residual_bits,
    })
}

/// The offset label group's record, by its fields; `None` for a form
/// the recorded grammar does not map (see [`offset_of_record`]).
pub(super) fn offset_group(data: &[u8], start: usize, end: usize) -> Option<SectionOffsetLabelGroup> {
    offset_of_record(&labels::record_full(data, start, end)?)
}

/// The minor offset label group's record, by its fields; `None` for a
/// form the recorded grammar does not map (see [`offset_of_record`]).
pub(super) fn minor_offset_group(data: &[u8], start: usize, end: usize) -> Option<SectionMinorOffsetLabelGroup> {
    minor_offset_of_record(&labels::record_full(data, start, end)?)
}

/// The link label group's record, by its fields; `None` for a form the
/// recorded grammar does not map (see [`offset_of_record`]).
pub(super) fn segment_group(data: &[u8], start: usize, end: usize) -> Option<SectionSegmentLabelGroup> {
    segment_of_record(&labels::record_full(data, start, end)?)
}

/// The corridor point group's record, by its fields; `None` for a form
/// the recorded grammar does not map (see
/// [`corridor_point_of_record`]).
pub(super) fn corridor_point_group(data: &[u8], start: usize, end: usize) -> Option<SectionCorridorPointGroup> {
    corridor_point_of_record(&labels::record_full(data, start, end)?)
}

#[cfg(test)]
mod tests {
    use crate::classes::civil::create::label_style;
    use crate::classes::civil::{kind_of, CivilKind, SectionOffsetPosition};
    use crate::entities::extended_entity::ExtendedEntityData;
    use crate::entities::EntityType;
    use crate::types::Handle;

    /// The capture drawing under `SECTIONLABELS_CAP_DIR`, opened.
    fn cap(name: &str) -> Option<crate::CadDocument> {
        let dir = std::env::var_os("SECTIONLABELS_CAP_DIR").map(std::path::PathBuf::from)?;
        Some(crate::io::dwg::DwgReader::from_file(dir.join(name)).unwrap().read().unwrap())
    }

    /// The arch entities of `doc` of one dxf name.
    fn arch_of<'a>(doc: &'a crate::CadDocument, dxf: &str) -> Vec<&'a crate::classes::arch::ArchEntityData> {
        doc.entities()
            .filter_map(|e| match e {
                EntityType::Extended(x) => match &x.data {
                    ExtendedEntityData::Arch(a) if a.dxf_name == dxf => Some(a),
                    _ => None,
                },
                _ => None,
            })
            .collect()
    }

    /// The dxf name of the object at `handle`, when it is an arch
    /// object (a label style's kind).
    fn object_name(doc: &crate::CadDocument, handle: u64) -> Option<String> {
        match doc.objects.get(&Handle::new(handle)) {
            Some(crate::objects::ObjectType::Arch(a)) => Some(a.dxf_name.clone()),
            _ => None,
        }
    }

    /// The dxf name of the entity at `handle`, when it is an arch
    /// entity.
    fn entity_name(doc: &crate::CadDocument, handle: u64) -> Option<String> {
        match doc.get_entity(Handle::new(handle)) {
            Some(EntityType::Extended(x)) => match &x.data {
                ExtendedEntityData::Arch(a) => Some(a.dxf_name.clone()),
                _ => None,
            },
            _ => None,
        }
    }

    /// The class census: before the user's add the drawing holds no
    /// group of the four classes; after it holds exactly one of each
    /// (and one grade break group more). The classes are registered
    /// kinds, and the C++ class names are the ones the drawing's class
    /// table carries.
    #[test]
    fn the_capture_holds_one_group_of_each_new_class() {
        let Some(before) = cap("L3_section_labels.dwg") else { return };
        let Some(after) = cap("L3_section_labels_done.dwg") else { return };
        for dxf in [
            "AECC_SECTION_OFFSET_LABEL_GROUP",
            "AECC_SECTION_MINOR_OFFSET_LABEL_GROUP",
            "AECC_SECTION_SEGMENT_LABEL_GROUP",
            "AECC_SECTION_CORRIDOR_POINT_LABEL_GROUP",
        ] {
            assert_eq!(arch_of(&before, dxf).len(), 0, "{dxf} before the add");
            assert_eq!(arch_of(&after, dxf).len(), 1, "{dxf} after the add");
            assert_eq!(kind_of(dxf), Some(CivilKind::Label), "{dxf} registers as a label");
        }
        assert_eq!(arch_of(&before, "AECC_SECTION_GRADEBREAK_LABEL_GROUP").len(), 53);
        assert_eq!(arch_of(&after, "AECC_SECTION_GRADEBREAK_LABEL_GROUP").len(), 54);
        for (dxf, cpp) in [
            ("AECC_SECTION_OFFSET_LABEL_GROUP", "AeccDbSectionOffsetLabeling"),
            ("AECC_SECTION_MINOR_OFFSET_LABEL_GROUP", "AeccDbSectionMinorOffsetLabeling"),
            ("AECC_SECTION_SEGMENT_LABEL_GROUP", "AeccDbSectionSegmentLabeling"),
            ("AECC_SECTION_CORRIDOR_POINT_LABEL_GROUP", "AeccDbSectionCorridorPointLabeling"),
        ] {
            assert_eq!(crate::classes::civil::cpp_class_name(dxf), Some(cpp), "{dxf}'s C++ class");
        }
    }

    /// The capture's offset label group decodes by its fields: the
    /// settings' reference key, the five labels and their offsets, the
    /// keys beside them and the class run.
    #[test]
    fn the_capture_offset_group_decodes() {
        let Some(doc) = cap("L3_section_labels_done.dwg") else { return };
        let a = arch_of(&doc, "AECC_SECTION_OFFSET_LABEL_GROUP")[0];
        let g = a.section_offset_label_group().expect("the record decodes");
        assert_eq!(g.settings.style_key, 0x0F00_B44F);
        assert_eq!(g.settings.words, (69, 1));
        assert_eq!(g.settings.doubles, [0.125, 0.0, 1.0 / 12.0, 1.0 / 6.0]);
        assert_eq!(g.settings.stagger, 0);
        assert_eq!(g.guid, [0; 16]);
        assert_eq!(g.run.len(), 16);
        assert_eq!(g.run_bits, 127);
        let mut offsets: Vec<f64> = g
            .labels
            .iter()
            .map(|l| match l.position {
                SectionOffsetPosition::Offset(d) => d,
                SectionOffsetPosition::Elevation(_) | SectionOffsetPosition::Grade(_) => {
                    panic!("the capture's labels all store the offset key")
                }
            })
            .collect();
        offsets.sort_by(|a, b| a.partial_cmp(b).unwrap());
        assert_eq!(offsets, [-113.5258327403292, -100.0, 0.0, 100.0, 130.1200426095031]);
        for l in &g.labels {
            assert_eq!(l.unknown_byte, 0, "the byte key");
            assert_eq!(l.unknown_double, 100.0, "the second double key");
            assert_eq!(l.ids, [0x0202_C012, 0x0302_C108, 0x0302_C109, 0x1A02_C10F], "the id list");
        }
    }

    /// The app-saved stage drawing under `S3FIX14_CAP_DIR` (the lane's
    /// guarded stages folder, holding `appcheck3/` and `sectionedit/`),
    /// opened.
    fn acap(name: &str) -> Option<crate::CadDocument> {
        let dir = std::env::var_os("S3FIX14_CAP_DIR").map(std::path::PathBuf::from)?;
        Some(crate::io::dwg::DwgReader::from_file(dir.join(name)).unwrap().read().unwrap())
    }

    /// The application's own saved offset label groups decode with
    /// their slot labels: the P1/P2 stages' records (the ones the
    /// capture-form reader refused — the s3fix14 lane's S3 gap) store
    /// 13 labels whose first carries a byte in the elevation's slot
    /// key and whose last carries a byte in the grade's slot key, in
    /// the offset key's place, and every label between stores the
    /// offset key (the offsets -125 to 125 in steps of 25).
    #[test]
    fn the_app_saved_offset_groups_decode_with_their_slot_labels() {
        for name in ["appcheck3/P1_seclabels_1.dwg", "appcheck3/P2_seclabels_2.dwg"] {
            let Some(doc) = acap(name) else { return };
            let a = &arch_of(&doc, "AECC_SECTION_OFFSET_LABEL_GROUP")[0];
            let g = a.section_offset_label_group().expect("the app-saved record decodes");
            assert_eq!(g.settings.style_key, 0x0F00_B44F);
            assert_eq!(g.settings.words, (69, 1));
            assert_eq!(g.settings.doubles, [0.0, 0.0, 1.0 / 12.0, 1.0 / 6.0]);
            assert_eq!(g.settings.stagger, 0);
            assert_eq!(g.guid, [0; 16]);
            assert_eq!(g.run.len(), 16);
            assert_eq!(g.run_bits, 127);
            assert_eq!(g.labels.len(), 13);
            assert_eq!(g.labels[0].position, SectionOffsetPosition::Elevation(1), "{name}'s first label");
            assert_eq!(g.labels[12].position, SectionOffsetPosition::Grade(1), "{name}'s last label");
            let mut offsets: Vec<f64> = Vec::new();
            for (n, l) in g.labels.iter().enumerate() {
                match l.position {
                    SectionOffsetPosition::Offset(d) => offsets.push(d),
                    SectionOffsetPosition::Elevation(b) | SectionOffsetPosition::Grade(b) => {
                        assert_eq!(b, 1, "label {n}'s slot byte");
                        assert!(n == 0 || n == 12, "label {n} carries no slot key");
                    }
                }
                assert_eq!(l.unknown_byte, 0, "label {n}'s byte key");
                assert_eq!(l.unknown_double, 25.0, "label {n}'s second double key");
                assert_eq!(l.ids, [0x0202_C012, 0x0302_C108, 0x0302_C109, 0x1A02_C10F], "label {n}'s id list");
            }
            offsets.sort_by(|a, b| a.partial_cmp(b).unwrap());
            assert_eq!(offsets, [-125.0, -100.0, -75.0, -50.0, -25.0, 0.0, 25.0, 50.0, 75.0, 100.0, 125.0]);
        }
    }

    /// The capture's minor offset label group decodes by its fields.
    #[test]
    fn the_capture_minor_offset_group_decodes() {
        let Some(doc) = cap("L3_section_labels_done.dwg") else { return };
        let a = arch_of(&doc, "AECC_SECTION_MINOR_OFFSET_LABEL_GROUP")[0];
        let g = a.section_minor_offset_label_group().expect("the record decodes");
        assert_eq!(g.settings.style_key, 0x0F00_B450);
        assert_eq!(g.settings.words, (69, 1));
        assert_eq!(g.settings.doubles, [0.125, 0.0, 1.0 / 12.0, 1.0 / 6.0]);
        assert_eq!(g.run.len(), 16);
        assert_eq!(g.run_bits, 127);
        let mut offsets: Vec<f64> = g.labels.iter().map(|l| l.offset).collect();
        offsets.sort_by(|a, b| a.partial_cmp(b).unwrap());
        assert_eq!(offsets, [-50.0, 50.0]);
        for l in &g.labels {
            assert_eq!(l.unknown_double, 50.0, "the second double key");
            assert_eq!(l.unknown_byte, 0, "the byte key");
            assert_eq!(l.unknown_double_2, 100.0, "the third double key");
            assert_eq!(l.ids, [0x0202_C012, 0x1A02_C10F], "the id list");
        }
    }

    /// The capture drawing under `MINOFFSET_CAP_DIR`, opened.
    fn ocap(name: &str) -> Option<crate::CadDocument> {
        let dir = std::env::var_os("MINOFFSET_CAP_DIR").map(std::path::PathBuf::from)?;
        Some(crate::io::dwg::DwgReader::from_file(dir.join(name)).unwrap().read().unwrap())
    }

    /// The captured drag override reads on the minor offset label: the
    /// dragged label (the one whose references the application saved
    /// the null anchor pair beside) carries its drag position, the
    /// other label reads without one, and both labels' stored keys
    /// carry. Without the drag override carried (the reader before it),
    /// this record returned `None`.
    #[test]
    fn the_dragged_minor_offset_label_reads_with_its_override() {
        let Some(doc) = ocap("O0_offset_elev_1.dwg") else { return };
        let mut groups = arch_of(&doc, "AECC_SECTION_MINOR_OFFSET_LABEL_GROUP");
        groups.retain(|a| {
            a.section_minor_offset_label_group()
                .is_some_and(|g| g.labels.iter().any(|l| l.override_position.is_some()))
        });
        assert_eq!(groups.len(), 1, "one dragged minor offset group");
        let g = groups[0].section_minor_offset_label_group().expect("the dragged record decodes");
        assert_eq!(g.labels.len(), 2);
        let dragged: Vec<&crate::classes::civil::SectionMinorOffsetLabel> =
            g.labels.iter().filter(|l| l.override_position.is_some()).collect();
        assert_eq!(dragged.len(), 1, "one dragged label");
        assert_eq!(dragged[0].offset, -50.0, "the dragged label is the record's first (offset -50)");
        assert_eq!(dragged[0].unknown_double, 50.0, "the dragged label's stored keys carry");
        assert_eq!(dragged[0].ids, [0x0202_C012, 0x1A02_C10F], "the dragged label's id list");
        assert!(dragged[0].override_position.unwrap().iter().all(|d| d.is_finite()));
        assert_eq!(g.labels[1].override_position, None, "the other label carries no override");
        // The unchanged stage's same group reads with both labels
        // override-free.
        let Some(before) = ocap("O0_offset_elev_0.dwg") else { return };
        let mut plain = arch_of(&before, "AECC_SECTION_MINOR_OFFSET_LABEL_GROUP");
        plain.retain(|a| a.section_minor_offset_label_group().is_some_and(|g| g.labels.len() == 2));
        let g0 = plain
            .iter()
            .find_map(|a| a.section_minor_offset_label_group())
            .expect("the unchanged record decodes");
        assert!(g0.labels.iter().all(|l| l.override_position.is_none()));
    }

    /// The capture's link label group decodes by its fields: one label
    /// per link of the section, each at the link's middle.
    #[test]
    fn the_capture_segment_group_decodes() {
        let Some(doc) = cap("L3_section_labels_done.dwg") else { return };
        let a = arch_of(&doc, "AECC_SECTION_SEGMENT_LABEL_GROUP")[0];
        let g = a.section_segment_label_group().expect("the record decodes");
        assert_eq!(g.settings.style_key, 0x0F00_B452);
        assert_eq!(g.settings.words, (69, 1));
        assert_eq!(g.settings.doubles, [0.125, 0.0, 1.0 / 12.0, 1.0 / 6.0]);
        assert_eq!(g.run.len(), 8);
        assert_eq!(g.run_bits, 61);
        assert_eq!(g.labels.len(), 16);
        for (n, l) in g.labels.iter().enumerate() {
            assert_eq!(l.link, n as u32 + 1, "the links, in stored order");
            assert_eq!(l.position, 0.5, "link {}'s label position", n + 1);
            assert_eq!(l.unknown_byte, 0, "the byte key");
            assert_eq!(l.ids, [0x0102_C10D, 0x1A02_C10F], "the id list");
        }
    }

    /// The capture's corridor point group decodes by its fields: the
    /// settings and the class run only (the application generates the
    /// corridor point labels from the corridor's feature points).
    #[test]
    fn the_capture_corridor_point_group_decodes() {
        let Some(doc) = cap("L3_section_labels_done.dwg") else { return };
        let a = arch_of(&doc, "AECC_SECTION_CORRIDOR_POINT_LABEL_GROUP")[0];
        let g = a.section_corridor_point_group().expect("the record decodes");
        assert_eq!(g.settings.style_key, 0x0F00_B599);
        assert_eq!(g.settings.words, (69, 1));
        assert_eq!(g.settings.doubles, [0.125, 0.0, 1.0 / 12.0, 1.0 / 6.0]);
        assert_eq!(g.settings.stagger, 0);
        assert!(g.labels.is_empty(), "the first capture's record stores no labels");
        assert_eq!(g.guid, [0; 16]);
        assert_eq!(g.run.len(), 8);
        assert_eq!(g.run_bits, 61);
    }

    /// The second capture (L3_section_labels_done2, the user labelling
    /// the corridor section of the same view): no new class exists —
    /// the class table and the section entity set are the first
    /// capture's — but a second group set sits over the view's corridor
    /// section: one empty group of the offset, minor offset and link
    /// classes, and a corridor point group that stores 54 labels. No
    /// Section Shape label record and no Section Code label record
    /// exist in the drawing.
    #[test]
    fn the_second_capture_adds_a_second_group_set_over_the_corridor_section() {
        let Some(doc) = cap("L3_section_labels_done2.dwg") else { return };
        for dxf in [
            "AECC_SECTION_OFFSET_LABEL_GROUP",
            "AECC_SECTION_MINOR_OFFSET_LABEL_GROUP",
            "AECC_SECTION_SEGMENT_LABEL_GROUP",
            "AECC_SECTION_CORRIDOR_POINT_LABEL_GROUP",
        ] {
            assert_eq!(arch_of(&doc, dxf).len(), 2, "{dxf} after the second add");
        }
        for dxf in ["AECC_SECTION_SHAPE_LABEL_GROUP", "AECC_SECTION_CODE_LABEL_GROUP"] {
            assert_eq!(arch_of(&doc, dxf).len(), 0, "{dxf} does not exist");
        }
        let groups = arch_of(&doc, "AECC_SECTION_CORRIDOR_POINT_LABEL_GROUP");
        let stored = groups
            .iter()
            .filter_map(|a| a.section_corridor_point_group())
            .find(|g| !g.labels.is_empty())
            .expect("one corridor point group stores labels");
        assert_eq!(stored.labels.len(), 54, "the stored labels");
        assert_eq!(stored.settings.style_key, 0x0F00_B599);
        let indices: Vec<u32> = stored.labels.iter().map(|l| l.index).collect();
        assert_eq!(
            indices,
            [
                1, 2, 3, 4, 5, 6, 12, 15, 18, 21, 24, 26, 0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 1, 3, 6, 10, 12, 5, 6, 6, 6,
                7, 7, 0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 1, 3, 6, 10, 12, 5, 6, 6, 6, 7, 7
            ],
            "the labels' index keys, in stored order"
        );
        for l in &stored.labels {
            assert_eq!(l.unknown_long, 0, "the first zero long key");
            assert_eq!(l.unknown_long_2, 0, "the second zero long key");
            assert_eq!(l.unknown_long_3, 0, "the third zero long key");
            assert_eq!(l.unknown_byte, 0, "the zero byte key");
            assert_eq!(l.unknown_byte_2, 0, "the shared byte key");
            assert_eq!(
                l.ids,
                [
                    0x0102_C115, 0x0104_A608, 0x0104_A609, 0x0104_A61D, 0x0304_D216, 0x0404_D20A, 0x0F04_D215,
                    0x1A02_C10F
                ],
                "the id list"
            );
        }
        // The stored group's references: the leading five of the other
        // classes, then a (subassembly soft, section hard, view soft)
        // triple per stored label, over the corridor section.
        let a = groups
            .iter()
            .find(|a| a.section_corridor_point_group().is_some_and(|g| !g.labels.is_empty()))
            .unwrap();        let refs: Vec<(u64, u8)> = a.typed_handles().iter().map(|r| (r.0, r.1)).collect();
        assert_eq!(refs.len(), 5 + 3 * 54, "the reference slots");
        assert_eq!(entity_name(&doc, refs[2].0).as_deref(), Some("AECC_SECTION_CORRIDOR"), "the corridor section");
        assert_eq!(refs[2].1, 4, "the section slot is soft");
        assert_eq!(refs[4].1, 4, "the view slot is soft");
        for triple in refs[5..].chunks(3) {
            assert_eq!(entity_name(&doc, triple[0].0).as_deref(), Some("AECC_SUBASSEMBLY"), "the subassembly");
            assert_eq!(triple[0].1, 4, "the subassembly slot is soft");
            assert_eq!(triple[1], (refs[2].0, 5), "the section slot is hard");
            assert_eq!(triple[2], (refs[4].0, 4), "the view slot is soft");
        }
    }

    /// Every capture group's references: the section (soft, slot 2),
    /// the label style (hard, slot 3 — a collector style the style
    /// reader reads), the section view (hard, slot 4), then a (section,
    /// view) pair per stored label; the minor offset group ends in the
    /// offset label group of the same view. The four groups sit over
    /// one section and one section view.
    #[test]
    fn the_capture_groups_reference_their_section_style_and_view() {
        let Some(doc) = cap("L3_section_labels_done.dwg") else { return };
        let groups = [
            ("AECC_SECTION_OFFSET_LABEL_GROUP", 5usize),
            ("AECC_SECTION_MINOR_OFFSET_LABEL_GROUP", 2),
            ("AECC_SECTION_SEGMENT_LABEL_GROUP", 16),
            ("AECC_SECTION_CORRIDOR_POINT_LABEL_GROUP", 0),
        ];
        let mut first_section = None;
        let mut first_view = None;
        for (dxf, label_count) in groups {
            let a = arch_of(&doc, dxf)[0];
            let refs: Vec<(u64, u8)> = a.typed_handles().iter().map(|r| (r.0, r.1)).collect();
            let expected = 5 + 2 * label_count + usize::from(dxf == "AECC_SECTION_MINOR_OFFSET_LABEL_GROUP");
            assert_eq!(refs.len(), expected, "{dxf}'s reference slots");
            assert_eq!(refs[..2], [(0, 4), (0, 4)], "{dxf}'s leading soft zeros");
            assert_eq!(refs[2].1, 4, "{dxf}'s section slot is soft");
            assert_eq!(refs[3].1, 5, "{dxf}'s style slot is hard");
            assert_eq!(refs[4].1, 4, "{dxf}'s view slot is soft");
            let sec = entity_name(&doc, refs[2].0).expect("the section is in the drawing");
            assert!(
                sec == "AECC_SECTION" || sec == "AECC_SECTION_CORRIDOR",
                "{dxf}'s section is a section"
            );
            let sty = object_name(&doc, refs[3].0);
            assert_eq!(sty, Some("AECC_LABEL_COLLECTOR_STYLE".into()), "{dxf}'s style is a collector style");
            assert!(label_style(&doc, Handle::new(refs[3].0)).is_some(), "{dxf}'s style reads");
            let vw = entity_name(&doc, refs[4].0).expect("the view is in the drawing");
            assert_eq!(vw, "AECC_GRAPH_SECTION_VIEW", "{dxf}'s view");
            if let Some(first) = first_section {
                assert_eq!(refs[2].0, first, "{dxf} sits over the first group's section");
                assert_eq!(refs[4].0, first_view.unwrap(), "{dxf} sits over the first group's view");
            }
            first_section = Some(refs[2].0);
            first_view = Some(refs[4].0);
            for pair in refs[5..5 + 2 * label_count].chunks(2) {
                assert_eq!(pair[0], (refs[2].0, 5), "{dxf}'s per-label section slot is hard");
                assert_eq!(pair[1], (refs[4].0, 4), "{dxf}'s per-label view slot is soft");
            }
        }
        // The minor offset group's trailing reference: the offset group.
        let a = arch_of(&doc, "AECC_SECTION_MINOR_OFFSET_LABEL_GROUP")[0];
        let refs: Vec<(u64, u8)> = a.typed_handles().iter().map(|r| (r.0, r.1)).collect();
        assert_eq!(entity_name(&doc, refs[9].0).as_deref(), Some("AECC_SECTION_OFFSET_LABEL_GROUP"));
        assert_eq!(refs[9].1, 5, "the trailing reference's kind");
    }
}
