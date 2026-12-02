//! Segment labels and the parcel segment table — the label-style records
//! the application hangs off parcel segments, survey figures, and feature
//! lines (`AECC_PARCEL_SEGMENT_LABEL`, `AECC_GENERAL_SEGMENT_LABEL`,
//! `AECC_PARCEL_SEGMENT_TABLE`; RX classes `AeccDbParcelSegmentLabel`,
//! `AeccDbGeneralLabel`, `AeccDbParcelSegmentTable`).
//!
//! These are the three label-record families the corpus census found with
//! no typed reader (the labeling round of 2026-11-29 recorded them as the
//! no-writer residue "PSL/PST/GSL"). All three share the parcel segments'
//! class stream: the head ([`super::parcel_segments::geometry`]'s gate)
//! and the lot lines' schema word, then a one-byte state word:
//!
//! ```text
//! BL 80, 0, 80, 80, 0, BL 0x10025F04, BS (one byte; a per-record state
//! word whose low bits vary — 0x64/0x65 on Assembly-1b's auto labels,
//! 0x20-0x2F on Survey-5B's placed labels; uninterpreted), ... (unmapped)
//! ```
//!
//! The record's meaning lives in the handle stream, in five (table) or
//! nine (label) slots:
//!
//! * a label stores the entity it labels in slot 2 — a
//!   `AECC_PARCEL_SEGMENT` in 631 of the corpus's 672 records, an
//!   `AECC_SVFIGURE` on Survey-4D/5B's figure labels, an
//!   `AECC_FEATURE_LINE` on the grading drawings' general labels — its
//!   own handle in slot 4 (every observed label stores itself there),
//!   and the drawing's `AECC_LABEL_COLLECTOR_STYLE` objects in slots 7
//!   and 8 (constant per drawing, a handful on the survey drawings);
//! * the table stores itself in slot 1, its `AECC_TABLE_STYLE` in
//!   slot 2 (null on Survey-5B's single table), the table it pairs
//!   with in slot 3 or 4 (the area table and the segment table point
//!   at each other; each observed pair has exactly one non-null link),
//!   and — when the table carries member rows, the one Survey-5B
//!   record — further references from slot 5 on.
//!
//! Everything after the state word in the class stream is unmapped in
//! general, but the general label's (`AECC_GENERAL_SEGMENT_LABEL`) body
//! decodes in its **attached** form (the 2026-12-01 six-state capture,
//! a Save-As chain over one feature line label): the fields are
//!
//! ```text
//! scaffold            269 bits (constant in the capture; carried, never
//!                     interpreted)
//! BD ratio            the 0-based segment index + fraction of the
//!                     segment's length (0.18, 0.91, 2.48 in the capture)
//! scaffold            81 bits
//! RC revision         a per-record counter (2 on every attached record;
//!                     +1 on a drag-off or a reverse — observed, not proven)
//! scaffold            64 bits
//! RC placement        0x05 attached; a dragged-off or reversed record
//!                     stores 0x00 and an inserted run follows
//! scaffold            27 bits
//! BD, BD              two anchor doubles (0.025, 0.05 in every record
//!                     of the capture; the corpus's other drawings store
//!                     different values — carried, not class constants)
//! BD dist             the distance along the labeled entity (the
//!                     station): SUM(prior segment lengths) +
//!                     fraction x this segment's length — verified to
//!                     the digits against the capture's feature line
//!                     (segments exactly 100, 150, 75, 100: ratio
//!                     0.18197... x 100 = 18.197... = dist; index 2's
//!                     0.48413... x 75 + 250 = 286.3098...)
//! scaffold            the last 112 bits
//! ```
//!
//! (bit offsets from the state word's end: the ratio word [269..335),
//! the revision byte [416..424), the placement byte [488..496), the
//! anchors [523..589) and [589..655), the distance [655..721), and the
//! tail [721..833) — the attached form's post-state body is exactly 833
//! bits, 911 with the head.) The scaffold runs are constant in every
//! record of the capture but not named by any oracle; they are carried
//! verbatim ([`GeneralSegmentScaffold`], the [`super::create`]
//! `ClassRun` rule: never invented, never interpreted), and — being
//! capture-extracted bytes — are not embedded as source constants (the
//! vendor-content ruling; the writer takes them from the record being
//! rebuilt). A dragged-off or reversed record inserts a bit run after
//! the placement byte (104 bits in the capture's drag-off, 146 in its
//! reverse; the runs do not decompose into civil forms) — the forms are
//! classified ([`GeneralSegmentBody::Inserted`], by the run widths the
//! capture's resync proofs fix), and the writer refuses them (see
//! [`super::create::general_segment_labels`]).
//!
//! The corpus's other general labels do not carry this form: the
//! Survey-4D/5B and Grading-7/8 records are 961-bit bodies (placement
//! 0x05, a ratio word at the same offset — with indices past the
//! figure's own stored vertex run — and different anchor doubles) that
//! store no distance word derivable from the target's geometry; their
//! layout past the placement byte is unmapped and they read as `None`
//! (the census in the writer's tests reports the split).
//!
//! Corpus (the 163-file D013 tutorial set, 2026-12-01 census): 672
//! records in 15 files — 581 `AECC_PARCEL_SEGMENT_LABEL` (Assembly-1b/1c
//! and Project Management-1: 182 each over 157 lot lines; Survey-5B: 35),
//! 80 `AECC_GENERAL_SEGMENT_LABEL` (Survey-4D: 36, Survey-5B: 38,
//! Grading-6/7/8: 2 each), 11 `AECC_PARCEL_SEGMENT_TABLE` (the five
//! Labels drawings: 2 each; Survey-5B: 1).
//!
//! The labeled reference reads as stored even when its target is erased:
//! two Survey-5B records point at an object the file no longer carries.

use super::bits::Bits;
use super::create::ClassRun;

/// Which family a segment label belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum SegmentLabelKind {
    /// `AECC_PARCEL_SEGMENT_LABEL` (`AeccDbParcelSegmentLabel`) — the
    /// label the application hangs on a lot line or survey figure.
    ParcelSegment,
    /// `AECC_GENERAL_SEGMENT_LABEL` (`AeccDbGeneralLabel`) — the general
    /// note-style label of the survey and grading drawings.
    General,
}

/// What a segment label record maps.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct SegmentLabel {
    /// Which of the two label families the record belongs to.
    pub kind: SegmentLabelKind,
    /// The stored state word (the one-byte `BS` after the schema; its low
    /// bits vary per record, high bits per family — uninterpreted).
    pub state: u8,
    /// Handle of the entity the label labels (slot 2): the parcel
    /// segment, survey figure, or feature line it is attached to.
    pub labeled: u64,
    /// The label's own handle (slot 4): every observed label stores
    /// itself here.
    pub self_reference: u64,
    /// Handle of a `AECC_LABEL_COLLECTOR_STYLE` (slot 7).
    pub label_style: u64,
    /// Handle of a second `AECC_LABEL_COLLECTOR_STYLE` (slot 8).
    pub alt_label_style: u64,
}

/// What a parcel segment table record maps.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct SegmentTable {
    /// The stored state word (see [`SegmentLabel::state`]).
    pub state: u8,
    /// Handle of the record's `AECC_TABLE_STYLE`, `None` when null
    /// (Survey-5B's single table stores none).
    pub table_style: Option<u64>,
    /// Handle of the table this one pairs with, `None` when the record
    /// links none (the observed pairs store the link in slot 3 or 4,
    /// one direction per table).
    pub sibling: Option<u64>,
    /// Further references from slot 5 on, when the table carries member
    /// rows (the listed segments and labels; their kinds are unmapped).
    pub members: Vec<u64>,
}

/// The class stream's shared opening: the head, the schema word, and the
/// one-byte state word. Returns the state byte.
fn head(data: &[u8], start: usize, end: usize) -> Option<u8> {
    let mut bits = Bits::new(data, start, end);
    for want in [80, 0, 80, 80, 0] {
        (bits.bit_long()? == want).then_some(())?;
    }
    (bits.bit_long()? as u32 == super::parcel_segments::SCHEMA).then_some(())?;
    // the state word: a one-byte `BS` (form code 01) in every observed
    // record; the 16-bit and 256 forms are not a segment label's.
    let at = bits.pos;
    let bit = |p: usize| (data[p / 8] >> (7 - p % 8)) & 1;
    (bits.remaining() >= 10 && bit(at) == 0 && bit(at + 1) == 1).then_some(())?;
    let mut byte = 0u8;
    for i in 0..8 {
        byte = (byte << 1) | bit(at + 2 + i);
    }
    Some(byte)
}

/// Reads a segment label record: `data`/`start`/`end` is its class
/// stream, `handles` its class-body references in stream order, `kind`
/// the family the entity's DXF name selects.
pub(super) fn label(
    kind: SegmentLabelKind,
    data: &[u8],
    start: usize,
    end: usize,
    handles: &[u64],
) -> Option<SegmentLabel> {
    let state = head(data, start, end)?;
    if handles.len() != 9 {
        return None;
    }
    let nz = |handle: u64| (handle != 0).then_some(handle);
    let labeled = nz(handles[2])?;
    let self_reference = nz(handles[4])?;
    let label_style = nz(handles[7])?;
    let alt_label_style = nz(handles[8])?;
    Some(SegmentLabel {
        kind,
        state,
        labeled,
        self_reference,
        label_style,
        alt_label_style,
    })
}

/// Reads a parcel segment table record (see [`label`]).
pub(super) fn table(data: &[u8], start: usize, end: usize, handles: &[u64]) -> Option<SegmentTable> {
    let state = head(data, start, end)?;
    if handles.len() < 5 {
        return None;
    }
    let nz = |handle: u64| (handle != 0).then_some(handle);
    Some(SegmentTable {
        state,
        table_style: nz(handles[2]),
        sibling: [handles[3], handles[4]].into_iter().find(|handle| *handle != 0),
        members: handles[5..].to_vec(),
    })
}

/// The scaffold runs of a general segment label's attached-form body,
/// carried verbatim (the `ClassRun` rule: never invented, never
/// interpreted). The runs are constant in the six-state capture's seven
/// records, their interiors are unmapped, and — being capture-extracted
/// bits — they are not embedded as source constants (the vendor-content
/// ruling): a record rebuilt through the writer carries the scaffold of
/// the drawing's own records.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct GeneralSegmentScaffold {
    /// The run before the ratio word ([0..269) of the post-state body).
    pub head: ClassRun,
    /// The run between the ratio word and the revision byte
    /// ([335..416)).
    pub mid: ClassRun,
    /// The run between the revision byte and the placement byte
    /// ([424..488)).
    pub block: ClassRun,
    /// The run between the placement byte and the anchor doubles
    /// ([496..523)).
    pub gap: ClassRun,
    /// The run after the distance word (the post-state body's last 112
    /// bits, [721..833)).
    pub tail: ClassRun,
}

/// A general segment label's attached-form body, by its fields (see the
/// [module](self) notes).
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct GeneralSegmentAttached {
    /// The 0-based segment index plus the fraction of that segment's
    /// length the label sits at (the RATIO word).
    pub ratio: f64,
    /// The distance along the labeled entity — the sum of the segments
    /// before the label's plus the fraction times this segment's length
    /// (the DIST word; the verification math).
    pub dist: f64,
    /// The revision counter byte (2 on every attached record of the
    /// capture; observed to step on a drag-off or a reverse).
    pub revision: u8,
    /// The two anchor doubles (0.025, 0.05 in every record of the
    /// capture; other drawings' records carry other values — carried,
    /// not class constants).
    pub anchors: [f64; 2],
    /// The record's scaffold runs, carried verbatim.
    pub scaffold: GeneralSegmentScaffold,
}

/// What a general segment label's class body carries (see the
/// [module](self) notes).
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum GeneralSegmentBody {
    /// The attached form: placement byte 0x05, the post-state body
    /// exactly 833 bits, every field at its mapped offset.
    Attached(GeneralSegmentAttached),
    /// A dragged-off or reversed record: the placement byte stores 0x00
    /// and an inserted bit run (the capture's drag-off 104 bits, its
    /// reverse 146; the runs do not decompose into civil forms) shifts
    /// the record's tail. The ratio word sits before the run and
    /// decodes; everything behind it stays unmapped.
    Inserted {
        /// The RATIO word (mapped in both forms).
        ratio: f64,
        /// The inserted run's width in bits.
        run_bits: usize,
    },
}

/// The bit at `p` of `data` (the stream is MSB-first).
fn bit_at(data: &[u8], p: usize) -> u8 {
    (data[p / 8] >> (7 - p % 8)) & 1
}

/// `count` bits from `from`, MSB-first into bytes (a final partial byte
/// high-aligned, the `ClassRun` packing).
fn bit_bytes(data: &[u8], from: usize, count: usize) -> Vec<u8> {
    let mut bytes = vec![0u8; count.div_ceil(8)];
    for i in 0..count {
        bytes[i / 8] |= bit_at(data, from + i) << (7 - i % 8);
    }
    bytes
}

/// A raw little-endian f64 at a bit offset.
fn bit_f64(data: &[u8], from: usize) -> f64 {
    f64::from_le_bytes(bit_bytes(data, from, 64).try_into().unwrap())
}

/// The post-state bit position: past the shared opening (the head's six
/// words and the one-byte state word; see [`head`]).
fn post_state(data: &[u8], start: usize, end: usize) -> Option<usize> {
    let mut bits = Bits::new(data, start, end);
    for want in [80, 0, 80, 80, 0] {
        (bits.bit_long()? == want).then_some(())?;
    }
    (bits.bit_long()? as u32 == super::parcel_segments::SCHEMA).then_some(())?;
    // the state word's one-byte form, as [`head`] requires
    let at = bits.pos;
    (bits.remaining() >= 10 && bit_at(data, at) == 0 && bit_at(data, at + 1) == 1).then_some(())?;
    Some(at + 10)
}

/// Reads a general segment label's class body (see the [module](self)
/// notes and [`GeneralSegmentBody`]). `data`/`start`/`end` is the
/// record's class stream.
pub(super) fn general_body(data: &[u8], start: usize, end: usize) -> Option<GeneralSegmentBody> {
    const ATTACHED_BITS: usize = 833;
    const RATIO: usize = 269;
    const REVISION: usize = 416;
    const PLACEMENT: usize = 488;
    const ANCHOR_1: usize = 523;
    const ANCHOR_2: usize = 589;
    const DIST: usize = 655;
    let post = post_state(data, start, end)?;
    let total = end.checked_sub(post)?;
    (total >= ATTACHED_BITS).then_some(())?;
    let ratio_form_ok = |p: usize| bit_at(data, post + p) == 0 && bit_at(data, post + p + 1) == 0;
    let ratio = bit_f64(data, post + RATIO + 2);
    let placement = bit_bytes(data, post + PLACEMENT, 8)[0];
    if placement == 0x00 {
        // a dragged-off or reversed record: the placement byte stores 0
        // and an inserted run shifts the tail. The run widths are the
        // capture's resync-proved two (104 drag-off, 146 reverse); a
        // body of another size is not classified.
        let run_bits = total - ATTACHED_BITS;
        (matches!(run_bits, 104 | 146) && ratio_form_ok(RATIO)).then_some(())?;
        return Some(GeneralSegmentBody::Inserted { ratio, run_bits });
    }
    (total == ATTACHED_BITS && placement == 0x05).then_some(())?;
    for p in [RATIO, ANCHOR_1, ANCHOR_2, DIST] {
        ratio_form_ok(p).then_some(())?;
    }
    let run = |p: usize, bits: usize| ClassRun { bytes: bit_bytes(data, post + p, bits), bits };
    Some(GeneralSegmentBody::Attached(GeneralSegmentAttached {
        ratio,
        dist: bit_f64(data, post + DIST + 2),
        revision: bit_bytes(data, post + REVISION, 8)[0],
        anchors: [bit_f64(data, post + ANCHOR_1 + 2), bit_f64(data, post + ANCHOR_2 + 2)],
        scaffold: GeneralSegmentScaffold {
            head: run(0, RATIO),
            mid: run(RATIO + 66, REVISION - RATIO - 66),
            block: run(REVISION + 8, PLACEMENT - REVISION - 8),
            gap: run(PLACEMENT + 8, ANCHOR_1 - PLACEMENT - 8),
            tail: run(DIST + 66, ATTACHED_BITS - DIST - 66),
        },
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The class stream opening shared by the three families: the head,
    /// the schema word, and a one-byte state word.
    fn class_stream(state: u8) -> Vec<u8> {
        let mut bits = String::new();
        let bl = |v: u32, bits: &mut String| match v {
            0 => bits.push_str("10"),
            v if v < 256 => bits.push_str(&format!("01{v:08b}")),
            v => {
                bits.push_str("00");
                for b in v.to_le_bytes() {
                    bits.push_str(&format!("{b:08b}"));
                }
            }
        };
        for v in [80, 0, 80, 80, 0, super::super::parcel_segments::SCHEMA] {
            bl(v, &mut bits);
        }
        bits.push_str(&format!("01{state:08b}"));
        while bits.len() % 8 != 0 {
            bits.push('0');
        }
        bits.as_bytes()
            .chunks(8)
            .map(|c| u8::from_str_radix(std::str::from_utf8(c).unwrap(), 2).unwrap())
            .collect()
    }

    /// The nine handle slots of Assembly-1b.dwg's first label (0x4E5F):
    /// it labels lot line 0x4D91, stores itself in slot 4, and points at
    /// the drawing's two label collector styles.
    fn label_handles() -> Vec<u64> {
        vec![0, 0, 0x4d91, 0, 0x4e5f, 0, 0, 0x299b, 0x294c]
    }

    #[test]
    fn reads_a_parcel_segment_label() {
        let class = class_stream(0x64);
        let read = label(
            SegmentLabelKind::ParcelSegment,
            &class,
            0,
            class.len() * 8,
            &label_handles(),
        )
        .expect("label decodes");
        assert_eq!(read.kind, SegmentLabelKind::ParcelSegment);
        assert_eq!(read.state, 0x64);
        assert_eq!(read.labeled, 0x4d91);
        assert_eq!(read.self_reference, 0x4e5f);
        assert_eq!(read.label_style, 0x299b);
        assert_eq!(read.alt_label_style, 0x294c);
    }

    #[test]
    fn reads_a_general_label_by_its_family() {
        // Grading-6.dwg's pair: state word 0x20, slot 2 a feature line,
        // slots 7/8 the drawing's collector styles.
        let class = class_stream(0x20);
        let handles = vec![0, 0, 0xe97, 0, 0x3822, 0, 0, 0xe9a, 0xe90];
        let read = label(
            SegmentLabelKind::General,
            &class,
            0,
            class.len() * 8,
            &handles,
        )
        .expect("label decodes");
        assert_eq!(read.kind, SegmentLabelKind::General);
        assert_eq!(read.labeled, 0xe97);
    }

    #[test]
    fn a_label_with_missing_references_decodes_to_none() {
        let class = class_stream(0x64);
        let mut handles = label_handles();
        handles[2] = 0;
        assert_eq!(
            label(SegmentLabelKind::ParcelSegment, &class, 0, class.len() * 8, &handles),
            None
        );
        // slot 4 (the self reference) null: no observed record does this
        let mut handles = label_handles();
        handles[4] = 0;
        assert_eq!(
            label(SegmentLabelKind::ParcelSegment, &class, 0, class.len() * 8, &handles),
            None
        );
    }

    #[test]
    fn nine_handle_slots_are_a_label() {
        let class = class_stream(0x64);
        let mut handles = label_handles();
        handles.pop();
        assert_eq!(
            label(SegmentLabelKind::ParcelSegment, &class, 0, class.len() * 8, &handles),
            None
        );
    }

    #[test]
    fn another_schema_word_is_not_a_segment_label() {
        let mut bits = String::new();
        for v in [80u32, 0, 80, 80, 0, 0x1002_0004] {
            bits.push_str("00");
            for b in v.to_le_bytes() {
                bits.push_str(&format!("{b:08b}"));
            }
        }
        while bits.len() % 8 != 0 {
            bits.push('0');
        }
        let data: Vec<u8> = bits
            .as_bytes()
            .chunks(8)
            .map(|c| u8::from_str_radix(std::str::from_utf8(c).unwrap(), 2).unwrap())
            .collect();
        assert_eq!(
            label(
                SegmentLabelKind::ParcelSegment,
                &data,
                0,
                data.len() * 8,
                &label_handles()
            ),
            None
        );
    }

    #[test]
    fn a_wide_state_word_is_not_a_segment_label() {
        // the state word's 16-bit form (code 00): none of the corpus's
        // 672 records stores it
        let mut bits = String::new();
        let bl = |v: u32, bits: &mut String| match v {
            0 => bits.push_str("10"),
            v if v < 256 => bits.push_str(&format!("01{v:08b}")),
            v => {
                bits.push_str("00");
                for b in v.to_le_bytes() {
                    bits.push_str(&format!("{b:08b}"));
                }
            }
        };
        for v in [80, 0, 80, 80, 0, super::super::parcel_segments::SCHEMA] {
            bl(v, &mut bits);
        }
        bits.push_str("00");
        for b in 0x64u16.to_le_bytes() {
            bits.push_str(&format!("{b:08b}"));
        }
        while bits.len() % 8 != 0 {
            bits.push('0');
        }
        let data: Vec<u8> = bits
            .as_bytes()
            .chunks(8)
            .map(|c| u8::from_str_radix(std::str::from_utf8(c).unwrap(), 2).unwrap())
            .collect();
        assert_eq!(
            label(
                SegmentLabelKind::ParcelSegment,
                &data,
                0,
                data.len() * 8,
                &label_handles()
            ),
            None
        );
    }

    #[test]
    fn reads_the_tables_pair() {
        // Labels-4b.dwg: 0x5658 (the area table) pairs with 0x565B and
        // stores the drawing's schedule table style; 0x565B pairs back
        // with no style stored.
        let class = class_stream(0x27);
        let read = table(&class, 0, class.len() * 8, &[0, 0x5658, 0x2a2b, 0x565b, 0])
            .expect("table decodes");
        assert_eq!(read.state, 0x27);
        assert_eq!(read.table_style, Some(0x2a2b));
        assert_eq!(read.sibling, Some(0x565b));
        assert!(read.members.is_empty());
        let read = table(&class, 0, class.len() * 8, &[0, 0x565b, 0, 0, 0x5658])
            .expect("table decodes");
        assert_eq!(read.table_style, None);
        assert_eq!(read.sibling, Some(0x5658));
    }

    #[test]
    fn reads_a_tables_member_rows() {
        // Survey-5B.dwg's single table: it stores no style and no
        // sibling, and lists its member segments and labels from slot 5.
        let class = class_stream(0x20);
        let handles: Vec<u64> = vec![
            0, 0x3b49, 0, 0, 0, 0x3945, 0x394f, 0x3950, 0x3951, 0x3968, 0x3970, 0x3962, 0x395e,
        ];
        let read = table(&class, 0, class.len() * 8, &handles).expect("table decodes");
        assert_eq!(read.table_style, None);
        assert_eq!(read.sibling, None);
        assert_eq!(read.members.len(), 8);
        assert_eq!(read.members[0], 0x3945);
    }

    #[test]
    fn a_table_needs_its_five_slots() {
        let class = class_stream(0x27);
        assert_eq!(table(&class, 0, class.len() * 8, &[0, 0x5658, 0x2a2b, 0]), None);
    }
}
