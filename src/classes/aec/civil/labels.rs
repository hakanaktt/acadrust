//! Labels and label groups, read by their fields.
//!
//! A single label and a label group share one record layout; a single
//! label is a group of one:
//!
//! ```text
//! BL 80, 0, 80, 80, 0, BL, 6-bit class tag    0b010010; 0b010110 adds 3 bits
//! 16 raw bytes                                 (a GUID; zero in most records)
//! BL 80, BL 80, BL 0x04BE0000, BL, 3 bits      (3 bits 0b001: one more byte,
//!                                             the surface contour class's
//!                                             second form — see
//!                                             [`LabelGroupRecord::form_byte`])
//! BL n, n x label
//! settings                                     (see [`settings`])
//! B, BS 0x04BE                                 closes the record
//! ```
//!
//! A label is a property set of the labeled feature with the overrides
//! the user gave the label:
//!
//! ```text
//! BL k, k x key                     (see alignment::read_key)
//! 2 bits, RC, BL
//! BL k, k x BL                      ids of the keys the label carries
//! BL n, n x nested label
//! BL m, m x override
//! nested label: the label's fields up to its nested labels, without
//!            overrides (BL k, k x key, 2 bits, RC, BL, BL k, k x BL,
//!            BL n, n x nested label)
//! override:  BL b, b x block
//! block:     BL, BL, 2 bits, RC (8 x the property count in all but one
//!            sample), properties up to the one marked last
//! property:  RC id, 16 bits (the property set), 7-bit type, value by
//!            type, 3 bits (010 after the last property, else 000)
//! values:    2 BD, 3 RC, 8 and 9 three BD (a point, an offset),
//!            13 BL, 16 none (the value is a reference), 24 BL byte
//!            count and UTF-16 text (a text override), 25 BL, 26 RC
//! ```
//!
//! The label text itself is generated from the label style; only a text
//! override (value type 24) is stored.

use super::alignment::{read_key, KeyValue};
use super::bits::Bits;

/// A label's station key.
const STATION: u32 = 0x0200_D020;

/// Keys a profile label names the labelled profile entity by: a tangent
/// (line labels), the tangent before and after a PVI (PVI labels, 0 at
/// the profile's ends) and a vertical curve (sag and crest curve labels).
const PROFILE_ENTITY_KEYS: [u32; 4] = [0x0100_FC31, 0x0100_FC32, 0x0100_FC33, 0x0100_FC34];

/// The key an alignment tangent or curve label names its alignment
/// element by: the element's id (the application's 1-based element
/// numbering, the geometry point groups' point-index key).
const ELEMENT_INDEX: u32 = 0x0100_D61E;

/// The key carrying an alignment tangent or curve label's anchor
/// position as a fraction of its element's length (the geometry point
/// groups' begin/end flag key; 0.0 an element's begin, 1.0 its end).
const ELEMENT_RATIO: u32 = 0x0200_D61D;

/// The carried long a spiral label keys beside its ratio and element
/// (the tangent and curve labels' -1 key; the spiral records carry 273
/// and 275 — its semantics are not proven from the records).
const PI_LONG: u32 = 0x0100_D621;

/// The label override property set (bytes C0 0C) and, in it, the dragged
/// offset property: a type 9 value whose X and Y are the offset from the
/// labelled point to the dragged label.
const OVERRIDE_SET: u16 = 0x0CC0;
const DRAGGED_OFFSET: u8 = 0x02;

/// One label of a label record.
struct Label {
    /// Keys with their values and the bit where each value starts.
    keys: Vec<(u32, KeyValue, usize)>,
    /// The overrides' properties: `(set, id, value)`, the value kept
    /// when it is a point or an offset.
    properties: Vec<(u16, u8, Option<[f64; 3]>)>,
}

/// How deep labels nest at most (a superelevation band's label holds the
/// critical point it labels, the point its alignment element); a deeper
/// record reads as None.
const NESTING: usize = 4;

/// A label record read up to its settings.
struct Record {
    labels: Vec<Label>,
    /// Where the settings start.
    settings: usize,
}

/// The record header (see the module docs).
fn header(bits: &mut Bits<'_>) -> Option<()> {
    match super::alignment::class_header(bits)? {
        0b01_0010 => {}
        0b01_0110 => {
            bits.bits_value(3)?;
        }
        _ => return None,
    }
    bits.skip(128)?;
    for want in [80, 80, 0x04BE_0000] {
        (bits.bit_long()? == want).then_some(())?;
    }
    bits.bit_long()?;
    bits.bits_value(3)?;
    Some(())
}

/// An override property: its set, its id and the point it holds (for
/// the kinds holding one).
type OverrideProperty = (u16, u8, Option<[f64; 3]>);

/// One property of an override block (see the module docs), and whether
/// it is the block's last.
fn property(bits: &mut Bits<'_>) -> Option<(OverrideProperty, bool)> {
    let id = bits.raw_short_byte()?;
    let set = u16::from_le_bytes([bits.raw_short_byte()?, bits.raw_short_byte()?]);
    let mut value = None;
    match bits.bits_value(7)? {
        2 => {
            bits.bit_double()?;
        }
        3 | 26 => {
            bits.raw_short_byte()?;
        }
        8 | 9 => value = Some([bits.bit_double()?, bits.bit_double()?, bits.bit_double()?]),
        13 | 25 => {
            bits.bit_long()?;
        }
        16 => {}
        24 => {
            let bytes = usize::try_from(bits.bit_long()?).ok().filter(|n| n * 8 <= bits.remaining())?;
            bits.skip(bytes * 8)?;
        }
        _ => return None,
    }
    let last = match bits.bits_value(3)? {
        0b010 => true,
        0b000 => false,
        _ => return None,
    };
    Some(((set, id, value), last))
}

/// A label's fields up to its overrides; nested labels end there.
fn node(bits: &mut Bits<'_>, depth: usize) -> Option<Label> {
    (depth < NESTING).then_some(())?;
    let mut keys = Vec::new();
    for _ in 0..bits.bit_long()? {
        // The value starts after the key's own BL.
        let key_at = bits.pos;
        bits.bit_long()?;
        let at = bits.pos;
        bits.pos = key_at;
        let (k, v) = read_key(bits)?;
        keys.push((k, v, at));
    }
    bits.bits_value(2)?;
    bits.raw_short_byte()?;
    bits.bit_long()?;
    for _ in 0..bits.bit_long()? {
        bits.bit_long()?;
    }
    for _ in 0..bits.bit_long()? {
        node(bits, depth + 1)?;
    }
    Some(Label { keys, properties: Vec::new() })
}

fn label(bits: &mut Bits<'_>) -> Option<Label> {
    let mut label = node(bits, 0)?;
    for _ in 0..bits.bit_long()? {
        for _ in 0..bits.bit_long()? {
            bits.bit_long()?;
            bits.bit_long()?;
            bits.bits_value(2)?;
            (bits.raw_short_byte()? != 0).then_some(())?;
            loop {
                let (property, last) = property(bits)?;
                label.properties.push(property);
                if last {
                    break;
                }
            }
        }
    }
    Some(label)
}

fn record(data: &[u8], start: usize, end: usize) -> Option<Record> {
    let mut bits = Bits::new(data, start, end);
    header(&mut bits)?;
    let n = bits.bit_long()?;
    let labels = (0..n).map(|_| label(&mut bits)).collect::<Option<Vec<_>>>()?;
    Some(Record { labels, settings: bits.pos })
}

/// The settings every label record holds after its labels, up to the
/// class's own:
///
/// ```text
/// BL k, k x key    (keys that take references)
/// BL
/// BL               default dimension anchor option (see [`LabelDimensionAnchor`])
/// BD               default dimension anchor value
/// BD               weeding
/// BL               label stagger: 0 none, 1 both sides, 2 right, 3 left
/// BD, BD           the second is the stagger line height
/// ```
fn settings(bits: &mut Bits<'_>) -> Option<LabelDimensionAnchor> {
    for _ in 0..bits.bit_long()? {
        read_key(bits)?;
    }
    bits.bit_long()?;
    let option = u32::try_from(bits.bit_long()?).ok()?;
    let value = bits.bit_double()?;
    bits.bit_double()?;
    bits.bit_long()?;
    bits.bit_double()?;
    bits.bit_double()?;
    Some(LabelDimensionAnchor { option, value })
}

/// Where a label record anchors its labels' dimension by default (profile
/// and section view labels): the option code (1 above the labelled point,
/// 2 below it) and the value (a plotted distance).
#[derive(Debug, Clone, Copy, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct LabelDimensionAnchor {
    pub option: u32,
    pub value: f64,
}

/// The default dimension anchor a label record's settings hold (see
/// [`settings`]).
pub(super) fn dimension_anchor(data: &[u8], start: usize, end: usize) -> Option<LabelDimensionAnchor> {
    let r = record(data, start, end)?;
    settings(&mut Bits::new(data, r.settings, end))
}

/// The settings of a label group along an alignment, after [`settings`]:
/// 3 bits, BD range start, BD range end.
fn range(bits: &mut Bits<'_>) -> Option<()> {
    bits.bits_value(3)?;
    bits.bit_double()?;
    bits.bit_double()?;
    Some(())
}

/// `B, BS 0x04BE` closing the record at its end.
fn close(bits: &mut Bits<'_>) -> Option<()> {
    bits.bit()?;
    (bits.bit_short()? == 0x04BE && bits.remaining() == 0).then_some(())
}

/// The record's labels, when its settings open with their key block.
fn labels(data: &[u8], start: usize, end: usize) -> Option<Vec<Label>> {
    let r = record(data, start, end)?;
    let mut bits = Bits::new(data, r.settings, end);
    for _ in 0..bits.bit_long()? {
        read_key(&mut bits)?;
    }
    Some(r.labels)
}

fn station(label: &Label) -> Option<f64> {
    label.keys.iter().find_map(|(k, v, _)| match (*k, v) {
        (STATION, KeyValue::Double(s)) => Some(*s),
        _ => None,
    })
}

/// Stations of the labels that carry one, in record order.
pub(super) fn stations(data: &[u8], start: usize, end: usize) -> Option<Vec<f64>> {
    Some(labels(data, start, end)?.iter().filter_map(station).collect())
}

/// Stations of a station or minor station label group: its labels'
/// stations (the first label, at the range start, carries none); the
/// group's settings are [`settings`], [`range`], BD increment.
pub(super) fn group_stations(data: &[u8], start: usize, end: usize) -> Option<Vec<f64>> {
    let r = record(data, start, end)?;
    let mut bits = Bits::new(data, r.settings, end);
    settings(&mut bits)?;
    range(&mut bits)?;
    bits.bit_double()?;
    close(&mut bits)?;
    Some(r.labels.iter().filter_map(station).collect())
}

/// Geometry point kinds a geometry point label group lists, from its
/// settings: [`settings`], [`range`], `BL count`, `count` x `BL` (the low
/// byte is the kind: 1 the alignment's beginning, 2 its end, 3 and up the
/// points between).
pub(super) fn group_point_kinds(data: &[u8], start: usize, end: usize) -> Option<Vec<u8>> {
    let r = record(data, start, end)?;
    let mut bits = Bits::new(data, r.settings, end);
    settings(&mut bits)?;
    range(&mut bits)?;
    let count = bits.bit_long()?;
    let kinds = (0..count).map(|_| bits.bit_long().map(|v| (v & 0xFF) as u8)).collect::<Option<Vec<_>>>()?;
    close(&mut bits)?;
    Some(kinds)
}

/// One geometry point reference of a geometry point label group's
/// labels.
#[derive(Debug, Clone, Copy, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct GeometryPointRef {
    /// The id of the parent alignment's element whose geometry point the
    /// label anchors (key `0x0100D61E`; the application's 1-based element
    /// ids — Profile-3A labels elements 1, 2, 4, 5 of L-C-L-C-L, and the
    /// label at the alignment's begin carries the id of the element that
    /// starts there, the label at its end the id of the element that
    /// ends there).
    pub index: i32,
    /// Which of that element's geometry points the label anchors (key
    /// `0x0100D068`): a line element's start `0x0200D004` or end
    /// `0x0200D005`, a curve element's start `0x0400D053` or end
    /// `0x0400D054`. The corpus carries only these four values.
    pub property: u32,
    /// 0 for the element's start point, 1 for its end (key `0x0200D61D`;
    /// perfectly correlated with [`GeometryPointRef::property`]).
    pub flag: f64,
}

/// The labels' geometry point references of a geometry point label
/// group, in record order (the point-index `0x0100D61E`, property-id
/// `0x0100D068` and flag `0x0200D61D` keys, the keys the #733 round left
/// unnamed; live-verified against the application's
/// `ProfileHorizontalGeometryPointLabelGroup` — each curve element gets
/// two labels, its begin and its end, the alignment's begin and end one
/// each, and the label stations land on the named elements' geometry
/// points). Labels that carry none of the keys are skipped.
pub(super) fn geometry_point_refs(data: &[u8], start: usize, end: usize) -> Option<Vec<GeometryPointRef>> {
    const POINT_INDEX: u32 = 0x0100_D61E;
    const PROPERTY_ID: u32 = 0x0100_D068;
    const FLAG: u32 = 0x0200_D61D;
    Some(
        labels(data, start, end)?
            .iter()
            .filter_map(|label| {
                let mut index = None;
                let mut property = None;
                let mut flag = 0.0;
                for (k, v, _) in &label.keys {
                    match (*k, v) {
                        (POINT_INDEX, KeyValue::Long(i)) => index = Some(*i),
                        (PROPERTY_ID, KeyValue::Long(p)) => property = Some(*p as u32),
                        (FLAG, KeyValue::Double(d)) => flag = *d,
                        _ => {}
                    }
                }
                Some(GeometryPointRef { index: index?, property: property?, flag })
            })
            .collect(),
    )
}

/// One alignment element an alignment tangent or curve label names.
#[derive(Debug, Clone, Copy, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct AlignmentElementLabel {
    /// The id of the parent alignment's element the label is on (key
    /// `0x0100D61E`; the application's 1-based element ids — a tangent
    /// label names a line element, a curve label an arc element).
    pub index: i32,
    /// The label's anchor position as a fraction of that element's
    /// length (key `0x0200D61D`; 0.0 the element's begin, 1.0 its end,
    /// 0.5 its middle).
    pub ratio: f64,
}

/// The alignment elements an alignment tangent or curve label's labels
/// name, in record order (the element-index `0x0100D61E` and anchor
/// ratio `0x0200D61D` keys; live-verified across the corpus — every
/// tangent label names a line element and every curve label an arc
/// element of the alignment the record references). Labels that carry
/// neither key are skipped.
pub(super) fn element_labels(data: &[u8], start: usize, end: usize) -> Option<Vec<AlignmentElementLabel>> {
    Some(
        labels(data, start, end)?
            .iter()
            .filter_map(|label| {
                let mut index = None;
                let mut ratio = 0.0;
                for (k, v, _) in &label.keys {
                    match (*k, v) {
                        (ELEMENT_INDEX, KeyValue::Long(i)) => index = Some(*i),
                        (ELEMENT_RATIO, KeyValue::Double(d)) => ratio = *d,
                        _ => {}
                    }
                }
                Some(AlignmentElementLabel { index: index?, ratio })
            })
            .collect(),
    )
}

/// The station offset key's point (the fixed-point anchor form: the
/// label carries the point it sits at, a type `0x06` point key).
const STAOFF_POINT: u32 = 0x0600_102B;
/// The station offset key (the anchored anchor form's station double).
const ANCHOR_STATION: u32 = 0x0200_D020;
/// The offset key (the anchored anchor form's offset double).
const ANCHOR_OFFSET: u32 = 0x0200_D022;

/// A station offset label's anchor form (the two forms the application
/// saves — the mcpthree `alsingle` series' records: the four created
/// labels sit at a fixed point, the user's own labels anchor to a
/// station and offset along the alignment).
#[derive(Debug, Clone, Copy, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum StationOffsetAnchor {
    /// The fixed-point form: the keyed point the label sits at (key
    /// `0x0600102B`, drawing coordinates).
    Fixed([f64; 2]),
    /// The anchored form: the station (key `0x0200D020`) and offset
    /// (key `0x0200D022`) doubles along the labelled alignment.
    Anchored { station: f64, offset: f64 },
}

/// A station offset label (`AECC_STATION_OFFSET_LABEL`) by its fields.
#[derive(Debug, Clone, Copy, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct StationOffsetLabel {
    /// The label's anchor form.
    pub anchor: StationOffsetAnchor,
    /// The dragged offset the record carries (the override property
    /// `0x02` in set `C0 0C`, a type 9 value), as the record keeps it.
    pub dragged: Option<[f64; 3]>,
}

/// The station offset labels of an `AECC_STATION_OFFSET_LABEL` record,
/// in record order (the point `0x0600102B` / station `0x0200D020` /
/// offset `0x0200D022` keys, the two anchor forms the application
/// saves; the mcpthree `alsingle` series, 2026-12-14). `None` when a
/// label carries neither form's keys.
pub(super) fn station_offset_labels(data: &[u8], start: usize, end: usize) -> Option<Vec<StationOffsetLabel>> {
    Some(
        labels(data, start, end)?
            .iter()
            .filter_map(|label| {
                let mut point = None;
                let mut station = None;
                let mut offset = None;
                for (k, v, _) in &label.keys {
                    match (*k, v) {
                        (STAOFF_POINT, KeyValue::Point(p)) => point = Some(*p),
                        (ANCHOR_STATION, KeyValue::Double(s)) => station = Some(*s),
                        (ANCHOR_OFFSET, KeyValue::Double(o)) => offset = Some(*o),
                        _ => {}
                    }
                }
                let anchor = match (point, station, offset) {
                    (Some([x, y]), _, _) => StationOffsetAnchor::Fixed([x, y]),
                    (_, Some(s), Some(o)) => StationOffsetAnchor::Anchored { station: s, offset: o },
                    _ => return None,
                };
                let dragged = label.properties.iter().find_map(|(set, id, value)| match (*set, *id, value) {
                    (OVERRIDE_SET, DRAGGED_OFFSET, Some(v)) => Some(*v),
                    _ => None,
                });
                Some(StationOffsetLabel { anchor, dragged })
            })
            .collect(),
    )
}

/// One alignment spiral label's typed keys.
#[derive(Debug, Clone, Copy, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct AlignmentSpiralLabel {
    /// The id of the parent alignment's spiral element the label is on
    /// (key `0x0100D61E`).
    pub index: i32,
    /// The label's anchor position as a fraction of that element's
    /// length (key `0x0200D61D`).
    pub ratio: f64,
    /// The carried anchor long (key `0x0100D621`; the series' records
    /// carry 273 and 275, the tangent and curve labels -1 — its
    /// semantics are not proven from the records).
    pub anchor_long: i32,
}

/// The alignment spiral labels an `AECC_ALIGNMENT_SPIRAL_LABEL` record
/// carries, in record order (the ratio `0x0200D61D`, carried long
/// `0x0100D621` and element `0x0100D61E` keys). Labels that carry no
/// element key are skipped.
pub(super) fn spiral_labels(data: &[u8], start: usize, end: usize) -> Option<Vec<AlignmentSpiralLabel>> {
    Some(
        labels(data, start, end)?
            .iter()
            .filter_map(|label| {
                let mut index = None;
                let mut ratio = 0.0;
                let mut anchor_long = 0;
                for (k, v, _) in &label.keys {
                    match (*k, v) {
                        (ELEMENT_INDEX, KeyValue::Long(i)) => index = Some(*i),
                        (ELEMENT_RATIO, KeyValue::Double(d)) => ratio = *d,
                        (PI_LONG, KeyValue::Long(l)) => anchor_long = *l,
                        _ => {}
                    }
                }
                Some(AlignmentSpiralLabel { index: index?, ratio, anchor_long })
            })
            .collect(),
    )
}

/// One alignment PI label's typed key (the tangent-intersect and
/// indexed point-of-intersection classes).
#[derive(Debug, Clone, Copy, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct AlignmentPiLabel {
    /// The carried index of the labelled PI (key `0x0100D61E`; the
    /// series' created records carry 4 and 5 — the record keeps the
    /// value as it is, what it counts is not proven here).
    pub index: i32,
}

/// The alignment PI labels an `AECC_ALIGNMENT_PI_LABEL` or
/// `AECC_ALIGNMENT_INDEXED_PI_LABEL` record carries, in record order
/// (the index key `0x0100D61E`). Labels that carry no index key are
/// skipped.
pub(super) fn pi_labels(data: &[u8], start: usize, end: usize) -> Option<Vec<AlignmentPiLabel>> {
    Some(
        labels(data, start, end)?
            .iter()
            .filter_map(|label| {
                let mut index = None;
                for (k, v, _) in &label.keys {
                    if let (ELEMENT_INDEX, KeyValue::Long(i)) = (*k, v) {
                        index = Some(*i);
                    }
                }
                Some(AlignmentPiLabel { index: index? })
            })
            .collect(),
    )
}

/// Where a single station elevation or profile projection label is
/// anchored, from its settings: [`settings`], BD x, BD y, 3 bits, then
/// (profile projection labels) BL 80, BL 80, BL 0x04BE0000.
pub(super) fn anchor(data: &[u8], start: usize, end: usize, projection: bool) -> Option<crate::types::Vector2> {
    let r = record(data, start, end)?;
    (r.labels.len() == 1).then_some(())?;
    let mut bits = Bits::new(data, r.settings, end);
    settings(&mut bits)?;
    let x = bits.bit_double()?;
    let y = bits.bit_double()?;
    bits.bits_value(3)?;
    if projection {
        for want in [80, 80, 0x04BE_0000] {
            (bits.bit_long()? == want).then_some(())?;
        }
    }
    close(&mut bits)?;
    Some(crate::types::Vector2::new(x, y))
}

/// Where the first dragged label of a record sits, from the point it
/// labels: its dragged offset override (a zero offset leaves the label in
/// place). `Some(None)` when no label is dragged.
pub(super) fn dragged_offset(data: &[u8], start: usize, end: usize) -> Option<Option<crate::types::Vector2>> {
    Some(dragged_offsets(data, start, end)?.into_iter().flatten().next())
}

/// Each label's dragged offset, in record order (the order the
/// application numbers a group's labels by); `None` for a label left in
/// place.
pub(super) fn dragged_offsets(data: &[u8], start: usize, end: usize) -> Option<Vec<Option<crate::types::Vector2>>> {
    Some(labels(data, start, end)?.iter().map(label_drag).collect())
}

fn label_drag(label: &Label) -> Option<crate::types::Vector2> {
    label.properties.iter().find_map(|(set, id, value)| match (*set, *id, value) {
        (OVERRIDE_SET, DRAGGED_OFFSET, Some([x, y, _])) if (*x, *y) != (0.0, 0.0) => Some(crate::types::Vector2::new(*x, *y)),
        _ => None,
    })
}

/// Every profile entity id a profile label group's labels name (see
/// [`PROFILE_ENTITY_KEYS`]), with the bit offset of its value from
/// `start`, in record order; 0 (no entity) is left out.
pub(super) fn entity_refs(data: &[u8], start: usize, end: usize) -> Option<Vec<(usize, i32)>> {
    let labels = labels(data, start, end)?;
    Some(
        labels
            .iter()
            .flat_map(|l| &l.keys)
            .filter_map(|(k, v, at)| match v {
                KeyValue::Long(id) if PROFILE_ENTITY_KEYS.contains(k) && *id != 0 => Some((at - start, *id)),
                _ => None,
            })
            .collect(),
    )
}

/// Ids of the profile entities a profile label group labels, in record
/// order (see [`entity_refs`]).
pub(super) fn labelled_entity_ids(data: &[u8], start: usize, end: usize) -> Option<Vec<i32>> {
    Some(entity_refs(data, start, end)?.into_iter().map(|(_, id)| id).collect())
}

/// One piece of a label text component's content.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum LabelPart {
    Text(String),
    /// `<[property(option|option|...)]>`: a property of the labeled object
    /// with its formatting options.
    Field { property: u32, options: Vec<u32> },
    /// `\P`
    NewLine,
}

/// Known label properties.
pub mod property {
    pub const STATION: u32 = 33_607_712;
    pub const GEOMETRY_POINT: u32 = 67_162_193;
    pub const TANGENT_GRADE: u32 = 33_616_640;
    pub const CURVE_LENGTH: u32 = 33_616_397;
    pub const BVC_STATION: u32 = 33_616_398;
    pub const EVC_STATION: u32 = 33_616_399;
    pub const BVC_ELEVATION: u32 = 33_616_400;
    pub const EVC_ELEVATION: u32 = 33_616_401;
    pub const HIGH_POINT_STATION: u32 = 33_616_905;
    pub const HIGH_POINT_ELEVATION: u32 = 33_616_906;
    pub const LOW_POINT_STATION: u32 = 33_616_907;
    pub const LOW_POINT_ELEVATION: u32 = 33_616_908;
    pub const PVI_STATION: u32 = 33_616_909;
    pub const PVI_ELEVATION: u32 = 33_616_910;
    pub const K_VALUE: u32 = 33_617_665;
    pub const SAMPLE_LINE_NAME: u32 = 67_280_896;
    pub const SAMPLE_LINE_STATION: u32 = 33_726_491;
    pub const POINT_ELEVATION: u32 = 33_574_914;
    pub const PROJECTION_STATION: u32 = 34_045_971;
    pub const PROJECTION_ELEVATION: u32 = 34_045_970;
    pub const ALIGNMENT_NAME: u32 = 167_825_414;
}

/// Formatting option codes.
mod option {
    /// Precision 0..=8 decimals: `PRECISION_0 + n`.
    pub const PRECISION_0: u32 = 2385;
    pub const PRECISION_MAX: u32 = 2393;
    /// Station format (`12+345.67`).
    pub const STATION: u32 = 2474;
    /// Grade shown as a percentage.
    pub const PERCENT: u32 = 2467;
    /// Station `+` after the hundreds (`12+34.56`); otherwise after the
    /// thousands.
    pub const STATION_PLUS_HUNDREDS: u32 = 2674;
    /// Station shown without its decimals.
    pub const STATION_WHOLE: u32 = 2705;
}

impl LabelPart {
    /// Text for a field's value with the field's options.
    pub fn format_value(options: &[u32], value: f64) -> String {
        let precision = options
            .iter()
            .find(|o| (option::PRECISION_0..=option::PRECISION_MAX).contains(*o))
            .map_or(2, |o| (o - option::PRECISION_0) as usize);
        if options.contains(&option::STATION) {
            let precision = if options.contains(&option::STATION_WHOLE) { 0 } else { precision };
            let digits = if options.contains(&option::STATION_PLUS_HUNDREDS) { 2 } else { 3 };
            let unit = 10f64.powi(digits as i32);
            // Round first so the minor part never shows as a whole unit.
            let scale = 10f64.powi(precision as i32);
            let rounded = (value.abs() * scale).round() / scale;
            let major = (rounded / unit).floor();
            let minor = rounded - major * unit;
            let sign = if value < 0.0 { "-" } else { "" };
            let width = if precision == 0 { digits } else { digits + 1 + precision };
            return format!("{sign}{}+{:0width$.precision$}", major as i64, minor, width = width, precision = precision);
        }
        if options.contains(&option::PERCENT) {
            return format!("{:.precision$}%", value * 100.0, precision = precision);
        }
        format!("{value:.precision$}")
    }
}

/// Split a label format string into text, fields and line breaks.
pub fn parse_format(format: &str) -> Vec<LabelPart> {
    let mut parts = Vec::new();
    let mut text = String::new();
    let mut rest = format;
    let flush = |text: &mut String, parts: &mut Vec<LabelPart>| {
        if !text.is_empty() {
            parts.push(LabelPart::Text(std::mem::take(text)));
        }
    };
    while !rest.is_empty() {
        if let Some(after) = rest.strip_prefix("\\P") {
            flush(&mut text, &mut parts);
            parts.push(LabelPart::NewLine);
            rest = after;
        } else if let Some(after) = rest.strip_prefix("<[") {
            if let Some((body, tail)) = after.split_once("]>") {
                let (id, options) = match body.split_once('(') {
                    Some((id, options)) => (id, options.trim_end_matches(')')),
                    None => (body, ""),
                };
                if let Ok(property) = id.trim().parse() {
                    flush(&mut text, &mut parts);
                    let options = options.split('|').filter_map(|o| o.trim().parse().ok()).collect();
                    parts.push(LabelPart::Field { property, options });
                    rest = tail;
                    continue;
                }
            }
            text.push_str("<[");
            rest = after;
        } else {
            let mut chars = rest.chars();
            text.extend(chars.next());
            rest = chars.as_str();
        }
    }
    flush(&mut text, &mut parts);
    parts
}

/// A label text component as plotted sizes in drawing units at 1:1
/// (multiply by the drawing scale).
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct LabelText {
    pub content: Vec<LabelPart>,
    pub height: Option<f64>,
    /// Offset of the text from its anchor, along and across the anchor's
    /// direction.
    pub x_offset: f64,
    pub y_offset: f64,
    /// Border gap: the clearance kept between the attachment point and the
    /// text.
    pub gap: f64,
    /// Angle of the text to the anchor's direction, radians.
    pub rotation: f64,
    /// Which point of the text sits at the anchor: 0 top left, 1 top
    /// centre, 2 top right, 3..5 middle, 6..8 bottom, left to right.
    pub attachment: u8,
    /// Which point of its anchor the text hangs from, for anchors with
    /// several (a data band: 0 top, 1 middle, 2 bottom).
    pub anchor_point: Option<u8>,
    /// `false` when the label style hides the component.
    pub visible: bool,
    /// Whether the x and y offsets are taken from the component this one
    /// copies (a style's dragged-state copy whose own x or y offset was
    /// never set); the offsets read above are then not the ones shown.
    pub inherits_offset: [bool; 2],
}

/// The head every label style component's class data opens with (after
/// the style's component lists): `BL, 2 bits, BD height, BL, BL color, BL
/// tag, BL, BL, BL`. The tag's bits flag the properties set on the
/// component (in a dragged-state copy 0x40 the x offset, 0x80 the y
/// offset, 0x10000 the border gap) and its kind (see [`DRAGGED_COPY`]).
/// Returns the height, the tag and where the general block starts.
fn component_head(data: &[u8], start: usize, end: usize) -> Option<(f64, u32, usize)> {
    let mut bits = Bits::new(data, super::style::class_data(data, start, end)?, end);
    bits.bit_long()?;
    bits.bits_value(2)?;
    let height = bits.bit_double()?;
    let mut header = [0; 6];
    for v in &mut header {
        *v = bits.bit_long()?;
    }
    Some((height, header[2] as u32, bits.pos))
}

/// The general block up to its fields: 4 bits (the second is the
/// component's visibility), 8 flag bits, 32 bits more when flag 0x80 is
/// clear, then the anchor point (4 bits) and 20 bits; then the block's
/// fields open with `1000`. Returns the visibility and the anchor point.
fn general_head(bits: &mut Bits<'_>) -> Option<(bool, u8)> {
    let lead = bits.bits_value(4)?;
    if bits.bits_value(8)? & 0x80 == 0 {
        bits.skip(32)?;
    }
    let point = bits.bits_value(4)?;
    bits.skip(20)?;
    Some((lead & 0b0100 != 0, point))
}

/// Whether a label style component is shown, read from its general
/// block (see [`general_head`]); `None` when the component's class data
/// does not read that far.
pub(super) fn component_visible(data: &[u8], start: usize, end: usize) -> Option<bool> {
    let (_, _, at) = component_head(data, start, end)?;
    let mut bits = Bits::new(data, at, end);
    let (visible, _) = general_head(&mut bits)?;
    (bits.bits_value(4)? == 0b1000).then_some(visible)
}

/// The tag bit (see [`component_head`]; mask A of the label style
/// fields) of a style's dragged-state copy of a component: set in every
/// copy, in no other text, line, block or arrow component.
const DRAGGED_COPY: u32 = 0x0020_0000;

/// X offset, y offset and border gap read by their fields: the general
/// head (see [`general_head`]), `1000`, 5 BL, BD (the readable bias; 0, a
/// `BL`-sized `10`, except in dragged-state copies), B, BD x, BD, BD y,
/// BD, B, BD gap. Also returns the bit after the gap.
fn general_offsets(data: &[u8], at: usize, end: usize) -> Option<(f64, f64, f64, usize)> {
    let mut bits = Bits::new(data, at, end);
    general_head(&mut bits)?;
    (bits.bits_value(4)? == 0b1000).then_some(())?;
    for _ in 0..5 {
        bits.bit_long()?;
    }
    bits.bit_double()?;
    bits.bit()?;
    let x = bits.bit_double()?;
    bits.bit_double()?;
    let y = bits.bit_double()?;
    bits.bit_double()?;
    bits.bit()?;
    let gap = bits.bit_double()?;
    Some((x, y, gap, bits.pos))
}

/// A `CMC` color: BS, BL with the color method in its top byte, RC.
fn color(bits: &mut Bits<'_>) -> Option<()> {
    bits.bit_short()?;
    let rgb = bits.bit_long()? as u32;
    matches!(rgb >> 24, 0xC0..=0xC3 | 0xC8).then_some(())?;
    bits.raw_short_byte().map(|_| ())
}

/// Where the content string starts, read on from the gap: 4 bits, BD,
/// color, BL, color, BL, BL, color, BL, BL, BL, `BL n`, `n` BLs, BL, BL
/// (63, 0 in text components).
fn content_at(data: &[u8], pos: usize, end: usize) -> Option<usize> {
    let mut bits = Bits::new(data, pos, end);
    bits.skip(4)?;
    bits.bit_double()?;
    color(&mut bits)?;
    bits.bit_long()?;
    color(&mut bits)?;
    bits.bit_long()?;
    bits.bit_long()?;
    color(&mut bits)?;
    for _ in 0..3 {
        bits.bit_long()?;
    }
    let n = bits.bit_long()?;
    (0..=64).contains(&n).then_some(())?;
    for _ in 0..n + 2 {
        bits.bit_long()?;
    }
    Some(bits.pos)
}

/// The content string at `pos`: `BL byte length`, UTF-16 code units, the
/// last one 0. Returns the text and the bit after it.
fn content(data: &[u8], pos: usize, end: usize) -> Option<(String, usize)> {
    let mut bits = Bits::new(data, pos, end);
    let length = usize::try_from(bits.bit_long()?).ok()?;
    (length >= 2 && length % 2 == 0 && length * 8 <= bits.remaining()).then_some(())?;
    let mut units = Vec::with_capacity(length / 2);
    for _ in 0..length / 2 {
        units.push(u16::from_le_bytes([bits.raw_short_byte()?, bits.raw_short_byte()?]));
    }
    (units.pop() == Some(0)).then_some(())?;
    Some((String::from_utf16(&units).ok()?, bits.pos))
}

/// A label text component read by its fields: the component head (see
/// [`component_head`]; a height of 1.0, a drawing unit, is the unset
/// one), the general block and its offsets (see [`general_offsets`]), the
/// content (see [`content_at`]), then BD rotation, BD, BS attachment.
pub(super) fn text_component(data: &[u8], start: usize, end: usize) -> Option<LabelText> {
    let (height, tag, general) = component_head(data, start, end)?;
    let height = (0.0..1.0).contains(&height).then_some(height).filter(|v| *v > 0.0);
    let copy = tag & DRAGGED_COPY != 0;
    let (x_offset, y_offset, gap, after_gap) = general_offsets(data, general, end)?;
    let (content, after) = content(data, content_at(data, after_gap, end)?, end)?;
    let mut bits = Bits::new(data, after, end);
    let rotation = bits.bit_double()?;
    bits.bit_double()?;
    let attachment = u8::try_from(bits.bit_short()?).ok().filter(|v| *v <= 8)?;
    // The anchor point, when the component's settings block (opening
    // 1011) follows it.
    let mut bits = Bits::new(data, general, end);
    let (visible, point) = general_head(&mut bits)?;
    bits.pos -= 20;
    let anchor_point = (bits.bits_value(4)? == 0b1011).then_some(point);
    Some(LabelText {
        content: parse_format(&content),
        height,
        x_offset,
        y_offset,
        gap,
        rotation,
        attachment,
        anchor_point,
        visible,
        inherits_offset: [copy && tag & 0x40 == 0, copy && tag & 0x80 == 0],
    })
}


// ---- The lossless label-record model ----
//
// The accessors above read the grammar's fields they name and skip the
// rest; the model here keeps every stored field so a record decodes into
// [`LabelGroupRecord`] and encodes back bit for bit. Everything is
// structural: a field the grammar does not map (an unknown property type,
// an unknown class tag, text that is not UTF-16, a color key whose index
// word is not the codec's 0) refuses the record — `None`, never a guess
// (the #518 ground).

/// The stored value of a label override's property, by the property's
/// 7-bit type. Each variant maps back to the one type it was read from.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum LabelValue {
    /// Type 2: a BD.
    Double(f64),
    /// Type 3: one byte.
    Byte(u8),
    /// Type 8: three BD (a point).
    Point([f64; 3]),
    /// Type 9: three BD (a dragged offset).
    Offset([f64; 3]),
    /// Type 13: a BL.
    Long(u32),
    /// Type 24: a BL byte count and UTF-16 text.
    Text(String),
    /// Type 16: the property names a reference (in the handle stream); no
    /// stored value.
    Ref,
    /// Type 25: a BL (the long form of type 13).
    Long25(u32),
    /// Type 26: one byte (the long form of type 3).
    Byte26(u8),
}

impl LabelValue {
    /// The property's 7-bit type code.
    fn type_bits(&self) -> u32 {
        match self {
            Self::Double(_) => 2,
            Self::Byte(_) => 3,
            Self::Point(_) => 8,
            Self::Offset(_) => 9,
            Self::Long(_) => 13,
            Self::Text(_) => 24,
            Self::Ref => 16,
            Self::Long25(_) => 25,
            Self::Byte26(_) => 26,
        }
    }

    fn write(&self, w: &mut crate::io::dwg::dwg_stream_writers::merged_writer::DwgMergedWriter) {
        match self {
            Self::Double(v) => w.write_bit_double(*v),
            Self::Byte(v) | Self::Byte26(v) => w.write_byte(*v),
            Self::Point(v) | Self::Offset(v) => {
                for c in v {
                    w.write_bit_double(*c);
                }
            }
            Self::Long(v) | Self::Long25(v) => w.write_bit_long(*v as i32),
            Self::Text(text) => {
                let units: Vec<u16> = text.encode_utf16().collect();
                w.write_bit_long((units.len() * 2) as i32);
                for u in units {
                    w.write_byte(u as u8);
                    w.write_byte((u >> 8) as u8);
                }
            }
            Self::Ref => {}
        }
    }
}

/// One property of a label override block: the property's `id` in its
/// property `set` (bytes C0 0C for the label's own overrides), and the
/// typed value.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct LabelProperty {
    pub id: u8,
    pub set: u16,
    pub value: LabelValue,
}

/// One block of a label override: the block's two words, its 2 bits, the
/// RC byte (8 x the property count in all but one sample — carried, not
/// recomputed), and the block's properties in stored order (the last one
/// is marked by its trailing 3 bits `010`).
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct LabelOverrideBlock {
    pub words: (u32, u32),
    pub bits: u8,
    pub rc: u8,
    pub properties: Vec<LabelProperty>,
}

/// One override of a label: `BL b, b x block`.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct LabelOverride {
    pub blocks: Vec<LabelOverrideBlock>,
}

/// The fields a label shares with a nested label: its keys with their
/// values, in stored order, the node head (2 bits, the RC byte, the
/// label flag), the key ids it lists, and its nested labels.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct LabelNode {
    pub keys: Vec<(u32, KeyValue)>,
    /// The 2 bits, the RC byte and the flag long of the node head.
    pub head: (u8, u8, u32),
    pub ids: Vec<u32>,
    pub nested: Vec<LabelNode>,
}

/// One label of a label record: its [`LabelNode`] and, for a top-level
/// label, the overrides (one per dragged or flipped state; a nested label
/// carries none — the grammar ends it at its nested labels).
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct LabelGroupLabel {
    pub node: LabelNode,
    pub overrides: Vec<LabelOverride>,
}

/// The settings a label record holds after its labels (see
/// [`settings`]): the keys that take references, two words (the second is
/// the default dimension anchor option), four doubles (the anchor value,
/// the weeding, and the two stagger line heights) and the label stagger.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct LabelGroupSettings {
    pub keys: Vec<(u32, KeyValue)>,
    pub words: (u32, u32),
    pub doubles: [f64; 4],
    pub stagger: u32,
}

/// The range a label record's class run opens with, right after the
/// settings: the 3 flag bits, the range start, the range end (see
/// [`range`]). Every alignment station-family group's and sample line
/// label's corpus record opens its class run with this form — the empty
/// groups with flags `0b111` and a `0.0`/`0.0` range, the vertical
/// geometry point groups with labels with flags `0b100` and the
/// alignment's stationing range — and the station equation, design speed
/// and sample line runs end right there.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct LabelGroupRange {
    pub flags: u8,
    pub start: f64,
    pub end: f64,
}

/// A whole label record, lossless (see the module docs for the layout).
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct LabelGroupRecord {
    /// The shared class header's 6-bit class tag (`0b010010` in every
    /// corpus record so far).
    pub tag: u8,
    /// The 3 extra bits of the `0b010110` tag form, `None` for the plain
    /// `0b010010` form.
    pub tag_bits: Option<u8>,
    /// The 16 bytes the record carries after its class tag (the corpus's
    /// VALIGNMENT curve records carry UTF-16 string fragments and heap
    /// addresses — residual bytes, like the alignment groups').
    pub guid: [u8; 16],
    /// The long between the `0x04BE0000` word and the trailing 3 bits
    /// (`0x00FFFFFF` in the writers' form).
    pub word: u32,
    /// The 3 trailing bits of the header (`0b010` in the writers' form).
    pub bits: u8,
    /// An 8-bit field between the header and the label count, `Some`
    /// only in records whose trailing 3 bits are `0b001` — the surface
    /// contour class's second form carries it (`0b00000001` in every
    /// sample so far); `None` in the plain form and in every other
    /// label class so far.
    pub form_byte: Option<u8>,
    /// The shared class header's own long, between the fixed
    /// `80, 0, 80, 80, 0` words and the class tag (`0x10025F04` in the
    /// writers' form).
    pub class_word: u32,
    /// The labels, in stored order.
    pub labels: Vec<LabelGroupLabel>,
    pub settings: LabelGroupSettings,
    /// The class's own run: the bits between the settings' end and the
    /// closing bit — a class-specific section this crate does not map
    /// (the VALIGNMENT curve groups hold their cached per-curve label
    /// data here). Carried verbatim, byte-aligned from the section's
    /// start, so a record rebuilt from a decoded one writes it back
    /// exactly (the #688 guid precedent); `bits` may be fewer than
    /// `bytes.len() * 8` — the last byte holds the run's final bits.
    pub residual: Vec<u8>,
    pub residual_bits: usize,
    /// The record's closing bit (false in every record so far), before
    /// the closing `BS 0x04BE`.
    pub close: bool,
}

impl LabelGroupRecord {
    /// The record's own bits, re-encoded (the writer pads the stream to
    /// whole bytes; compare bit for bit against the source's class body).
    pub fn encoded(&self) -> Vec<u8> {
        let mut w = crate::io::dwg::dwg_stream_writers::merged_writer::DwgMergedWriter::new(
            crate::io::dwg::DwgVersion::AC24,
            crate::types::DxfVersion::AC1032,
        );
        write_record(&mut w, self);
        w.main().to_bytes_snapshot()
    }
}

/// One class key read exactly, with the stream bit its value starts
/// at — `bits`' position right after the key's own BL, so for a
/// Double key the first of the BD's two form bits (see
/// [`Bits::bit_double`]). The position is captured by the same read
/// that returns the value: the record's grammar, not a scan.
/// [`key_exact`] drops the position.
fn key_exact_at(bits: &mut Bits<'_>) -> Option<(u32, usize, KeyValue)> {
    let key = bits.bit_long()? as u32;
    let at = bits.pos;
    let count = |bits: &mut Bits<'_>| usize::try_from(bits.bit_long()?).ok().filter(|n| *n <= bits.remaining() / 2);
    let value = match key >> 24 {
        0x01 | 0x0A | 0x0D => KeyValue::Long(bits.bit_long()?),
        0x02 => KeyValue::Double(bits.bit_double()?),
        0x03 | 0x1A => KeyValue::Byte(bits.bits_value(8)?),
        0x04 | 0x0F | 0x10 | 0x12 => KeyValue::None,
        0x06 => KeyValue::Point([bits.raw_double()?, bits.raw_double()?]),
        0x09 => KeyValue::Vector([bits.bit_double()?, bits.bit_double()?, bits.bit_double()?]),
        0x0B | 0x19 => {
            let n = count(bits)?;
            KeyValue::Longs((0..n).map(|_| bits.bit_long()).collect::<Option<_>>()?)
        }
        0x0C => {
            let n = count(bits)?;
            KeyValue::Doubles((0..n).map(|_| bits.bit_double()).collect::<Option<_>>()?)
        }
        0x0E => {
            (bits.bit_short()? == 0).then_some(())?;
            let color = bits.bit_long()? as u32;
            // The CMC flags byte the writer writes as zero: a record carrying
            // another value is no lossless decode.
            (bits.bits_value(8)? == 0).then_some(())?;
            KeyValue::Color(color)
        }
        0x13 | 0x16 => {
            let low = bits.raw_long()? as u32;
            let high = bits.raw_long()? as u32;
            KeyValue::Raw(u64::from(high) << 32 | u64::from(low))
        }
        0x15 => {
            let mut value = 0u128;
            for i in 0..16 {
                value |= u128::from(bits.bits_value(8)?) << (8 * i);
            }
            KeyValue::Raw128(value)
        }
        0x18 => {
            let bytes = usize::try_from(bits.bit_long()?).ok().filter(|n| n % 2 == 0 && n * 8 <= bits.remaining())?;
            let units = (0..bytes / 2)
                .map(|_| {
                    let lo = bits.bits_value(8)?;
                    let hi = bits.bits_value(8)?;
                    String::from_utf16(&[u16::from_le_bytes([lo, hi])]).ok()
                })
                .collect::<Option<Vec<_>>>()?;
            KeyValue::Text(units.concat())
        }
        _ => return None,
    };
    Some((key, at, value))
}

/// One class key read exactly: [`super::alignment::read_key`] with the
/// text value required to be UTF-16 and the color key's index word
/// required to be 0 (the codec writes 0; the value word carries the
/// color).
fn key_exact(bits: &mut Bits<'_>) -> Option<(u32, KeyValue)> {
    let (key, _, value) = key_exact_at(bits)?;
    Some((key, value))
}

/// What [`header_full`] reads: the tag and its bits, the 16 residual
/// bytes, the long between the words, the trailing 3 bits and the class
/// word.
type RecordHeader = (u8, Option<u8>, [u8; 16], u32, u8, u32);

/// The record header, lossless (see the module docs): the shared class
/// header, the 16 residual bytes, the `80, 80, 0x04BE0000` words, the
/// long between them and the trailing 3 bits.
fn header_full(bits: &mut Bits<'_>) -> Option<RecordHeader> {
    for want in [80, 0, 80, 80, 0] {
        (bits.bit_long()? == want).then_some(())?;
    }
    let class_word = bits.bit_long()? as u32;
    let (tag, tag_bits) = match bits.bits_value(6)? {
        0b01_0010 => (0b01_0010, None),
        0b01_0110 => (0b01_0110, Some(bits.bits_value(3)?)),
        _ => return None,
    };
    let mut guid = [0u8; 16];
    for byte in &mut guid {
        *byte = bits.bits_value(8)?;
    }
    for want in [80, 80, 0x04BE_0000] {
        (bits.bit_long()? == want).then_some(())?;
    }
    let word = bits.bit_long()? as u32;
    let bits3 = bits.bits_value(3)?;
    Some((tag, tag_bits, guid, word, bits3, class_word))
}

/// A label node, lossless (see [`LabelNode`]); each of the node's own
/// keys' value positions is pushed to `keys_at` as the key is read
/// (nested nodes' keys are the caller's business — the callers pass a
/// fresh vector for them, so only top-level labels' keys are
/// reported).
fn node_full(bits: &mut Bits<'_>, depth: usize, keys_at: &mut Vec<(u32, usize)>) -> Option<LabelNode> {
    (depth < NESTING).then_some(())?;
    let mut keys = Vec::new();
    for _ in 0..bits.bit_long()? {
        let (key, at, value) = key_exact_at(bits)?;
        keys.push((key, value));
        keys_at.push((key, at));
    }
    let b2 = bits.bits_value(2)?;
    let rc = bits.raw_short_byte()?;
    let flag = bits.bit_long()? as u32;
    let ids = (0..bits.bit_long()?).map(|_| bits.bit_long().map(|v| v as u32)).collect::<Option<Vec<_>>>()?;
    let nested = (0..bits.bit_long()?)
        .map(|_| node_full(bits, depth + 1, &mut Vec::new()))
        .collect::<Option<Vec<_>>>()?;
    Some(LabelNode { keys, head: (b2, rc, flag), ids, nested })
}

/// One override block's properties, lossless (see [`LabelOverrideBlock`]).
fn property_full(bits: &mut Bits<'_>) -> Option<(LabelProperty, bool)> {
    let id = bits.raw_short_byte()?;
    let set = u16::from_le_bytes([bits.raw_short_byte()?, bits.raw_short_byte()?]);
    let value = match bits.bits_value(7)? {
        2 => LabelValue::Double(bits.bit_double()?),
        3 => LabelValue::Byte(bits.raw_short_byte()?),
        26 => LabelValue::Byte26(bits.raw_short_byte()?),
        8 => LabelValue::Point([bits.bit_double()?, bits.bit_double()?, bits.bit_double()?]),
        9 => LabelValue::Offset([bits.bit_double()?, bits.bit_double()?, bits.bit_double()?]),
        13 => LabelValue::Long(bits.bit_long()? as u32),
        25 => LabelValue::Long25(bits.bit_long()? as u32),
        16 => LabelValue::Ref,
        24 => {
            let bytes = usize::try_from(bits.bit_long()?).ok().filter(|n| n % 2 == 0 && n * 8 <= bits.remaining())?;
            let units = (0..bytes / 2)
                .map(|_| {
                    let lo = bits.bits_value(8)?;
                    let hi = bits.bits_value(8)?;
                    String::from_utf16(&[u16::from_le_bytes([lo, hi])]).ok()
                })
                .collect::<Option<Vec<_>>>()?;
            LabelValue::Text(units.concat())
        }
        _ => return None,
    };
    let last = match bits.bits_value(3)? {
        0b010 => true,
        0b000 => false,
        _ => return None,
    };
    Some((LabelProperty { id, set, value }, last))
}

/// A label with its overrides, lossless (see [`LabelGroupLabel`]);
/// the label's own node keys' value positions go to `keys_at`.
fn label_full(bits: &mut Bits<'_>, keys_at: &mut Vec<(u32, usize)>) -> Option<LabelGroupLabel> {
    let node = node_full(bits, 0, keys_at)?;
    let mut overrides = Vec::new();
    for _ in 0..bits.bit_long()? {
        let mut blocks = Vec::new();
        for _ in 0..bits.bit_long()? {
            let words = (bits.bit_long()? as u32, bits.bit_long()? as u32);
            let b2 = bits.bits_value(2)?;
            let rc = bits.raw_short_byte()?;
            (rc != 0).then_some(())?;
            let mut properties = Vec::new();
            loop {
                let (property, last) = property_full(bits)?;
                properties.push(property);
                if last {
                    break;
                }
            }
            blocks.push(LabelOverrideBlock { words, bits: b2, rc, properties });
        }
        overrides.push(LabelOverride { blocks });
    }
    Some(LabelGroupLabel { node, overrides })
}

/// The settings, lossless (see [`LabelGroupSettings`]).
fn settings_full(bits: &mut Bits<'_>) -> Option<LabelGroupSettings> {
    let mut keys = Vec::new();
    for _ in 0..bits.bit_long()? {
        keys.push(key_exact(bits)?);
    }
    let words = (bits.bit_long()? as u32, bits.bit_long()? as u32);
    let d0 = bits.bit_double()?;
    let d1 = bits.bit_double()?;
    let stagger = bits.bit_long()? as u32;
    let d2 = bits.bit_double()?;
    let d3 = bits.bit_double()?;
    Some(LabelGroupSettings { keys, words, doubles: [d0, d1, d2, d3], stagger })
}

/// A whole label record, lossless; `None` for any form the grammar does
/// not map (an unknown class tag or property type, non-UTF-16 text, a
/// color key with an index word, an over-deep nesting, trailing bits).
pub(super) fn record_full(data: &[u8], start: usize, end: usize) -> Option<LabelGroupRecord> {
    let mut bits = Bits::new(data, start, end);
    let (tag, tag_bits, guid, word, bits3, class_word) = header_full(&mut bits)?;
    let (labels, settings, residual, residual_bits, close) = record_tail(&mut bits, end, &mut Vec::new())?;
    Some(LabelGroupRecord {
        tag,
        tag_bits,
        guid,
        word,
        bits: bits3,
        form_byte: None,
        class_word,
        labels,
        settings,
        residual,
        residual_bits,
        close,
    })
}

/// The stored labels' key positions in the record at `[start, end)` —
/// the range a `label_group_record_at` read hands out: one entry per
/// stored label, in walk order, each its node's keys in stored order
/// as `(key id, the stream bit the value starts at)`. For a Double
/// key that bit is the first of the BD's two form bits (see
/// [`Bits::bit_double`]), so the BD's payload is read at that bit
/// plus two. The position is captured by the same lossless key read
/// that returns the value (`key_exact_at`) — the record's grammar,
/// never a scan for a value. Only the top-level labels' own node keys
/// are reported (nested nodes' keys are not). The walk is the grammar
/// alone — it gates no class word — so its `None` rule is
/// [`record_full`]'s: `None` exactly where
/// `record_full(data, start, end)` returns `None`.
pub(super) fn key_value_bits(data: &[u8], start: usize, end: usize) -> Option<Vec<Vec<(u32, usize)>>> {
    let mut bits = Bits::new(data, start, end);
    header_full(&mut bits)?;
    let mut keys_at = Vec::new();
    record_tail(&mut bits, end, &mut keys_at)?;
    Some(keys_at)
}

/// The surface contour class's record: the shared grammar plus the
/// 8-bit form field its `0b001` header form carries (see
/// [`LabelGroupRecord::form_byte`]).
pub(super) fn contour_record_full(data: &[u8], start: usize, end: usize) -> Option<LabelGroupRecord> {
    let mut bits = Bits::new(data, start, end);
    let (tag, tag_bits, guid, word, bits3, class_word) = header_full(&mut bits)?;
    let form_byte = if bits3 == 0b001 { Some(bits.bits_value(8)?) } else { None };
    let (labels, settings, residual, residual_bits, close) = record_tail(&mut bits, end, &mut Vec::new())?;
    Some(LabelGroupRecord {
        tag,
        tag_bits,
        guid,
        word,
        bits: bits3,
        form_byte,
        class_word,
        labels,
        settings,
        residual,
        residual_bits,
        close,
    })
}

/// What [`record_tail`] reads: the labels, the settings, the class's own
/// residual run (its bytes and bit count) and the closing bit.
type RecordTail = (Vec<LabelGroupLabel>, LabelGroupSettings, Vec<u8>, usize, bool);

/// A record's run after its header: the labels, the settings, the
/// class's own residual run and the close; the close must fit before
/// `end`.
fn record_tail(
    bits: &mut Bits<'_>,
    end: usize,
    keys_at: &mut Vec<Vec<(u32, usize)>>,
) -> Option<RecordTail> {
    let mut labels = Vec::new();
    for _ in 0..bits.bit_long()? {
        let mut at = Vec::new();
        labels.push(label_full(bits, &mut at)?);
        keys_at.push(at);
    }
    let settings = settings_full(bits)?;
    (end >= bits.pos + 19).then_some(())?; // the close (B + BS 0x04BE) must fit
    let residual_bits = end - bits.pos - 19;
    let mut residual = Vec::new();
    for _ in 0..residual_bits / 8 {
        residual.push(bits.bits_value(8)?);
    }
    let rem = residual_bits % 8;
    if rem > 0 {
        residual.push(bits.bits_value(rem)? << (8 - rem));
    }
    let close = bits.bit()?;
    (bits.bit_short()? == 0x04BE && bits.remaining() == 0).then_some(())?;
    Some((labels, settings, residual, residual_bits, close))
}

/// The opening range of a decoded record's class run
/// ([`LabelGroupRange`]); `None` when the run is shorter than the range.
pub(super) fn class_run_range(record: &LabelGroupRecord) -> Option<LabelGroupRange> {
    let mut bits = Bits::new(&record.residual, 0, record.residual_bits);
    Some(LabelGroupRange {
        flags: bits.bits_value(3)?,
        start: bits.bit_double()?,
        end: bits.bit_double()?,
    })
}

// ---- The encoder side of the shared label grammar ----

/// Writes the constant bit run `bits` ("0"/"1" characters).
fn bit_run(w: &mut crate::io::dwg::dwg_stream_writers::merged_writer::DwgMergedWriter, bits: &str) {
    for b in bits.bytes() {
        w.write_bit(b == b'1');
    }
}

/// Writes one class key and its value (see [`key_exact`]).
pub(super) fn write_key(w: &mut crate::io::dwg::dwg_stream_writers::merged_writer::DwgMergedWriter, key: u32, value: &KeyValue) {
    w.write_bit_long(key as i32);
    match value {
        KeyValue::None => {}
        KeyValue::Long(v) => w.write_bit_long(*v),
        KeyValue::Double(v) => w.write_bit_double(*v),
        KeyValue::Byte(v) => w.write_byte(*v),
        KeyValue::Point(p) => {
            w.write_raw_double(p[0]);
            w.write_raw_double(p[1]);
        }
        KeyValue::Vector(v) => {
            for c in v {
                w.write_bit_double(*c);
            }
        }
        KeyValue::Longs(list) => {
            w.write_bit_long(list.len() as i32);
            for v in list {
                w.write_bit_long(*v);
            }
        }
        KeyValue::Doubles(list) => {
            w.write_bit_long(list.len() as i32);
            for v in list {
                w.write_bit_double(*v);
            }
        }
        KeyValue::Color(color) => {
            w.write_bit_short(0);
            w.write_bit_long(*color as i32);
            bit_run(w, "00000000");
        }
        KeyValue::Raw(raw) => {
            w.write_raw_long(*raw as i32);
            w.write_raw_long((*raw >> 32) as i32);
        }
        KeyValue::Raw128(raw) => {
            for i in 0..16 {
                w.write_byte((raw >> (8 * i)) as u8);
            }
        }
        KeyValue::Text(text) => {
            let units: Vec<u16> = text.encode_utf16().collect();
            w.write_bit_long((units.len() * 2) as i32);
            for u in units {
                w.write_byte(u as u8);
                w.write_byte((u >> 8) as u8);
            }
        }
    }
}

fn write_node(w: &mut crate::io::dwg::dwg_stream_writers::merged_writer::DwgMergedWriter, node: &LabelNode) {
    w.write_bit_long(node.keys.len() as i32);
    for (k, v) in &node.keys {
        write_key(w, *k, v);
    }
    let (b2, rc, flag) = node.head;
    bit_run(w, &format!("{b2:02b}"));
    w.write_byte(rc);
    w.write_bit_long(flag as i32);
    w.write_bit_long(node.ids.len() as i32);
    for id in &node.ids {
        w.write_bit_long(*id as i32);
    }
    w.write_bit_long(node.nested.len() as i32);
    for nested in &node.nested {
        write_node(w, nested);
    }
}

fn write_label(w: &mut crate::io::dwg::dwg_stream_writers::merged_writer::DwgMergedWriter, label: &LabelGroupLabel) {
    write_node(w, &label.node);
    w.write_bit_long(label.overrides.len() as i32);
    for override_ in &label.overrides {
        w.write_bit_long(override_.blocks.len() as i32);
        for block in &override_.blocks {
            w.write_bit_long(block.words.0 as i32);
            w.write_bit_long(block.words.1 as i32);
            bit_run(w, &format!("{:02b}", block.bits));
            w.write_byte(block.rc);
            for (i, p) in block.properties.iter().enumerate() {
                w.write_byte(p.id);
                let set = p.set.to_le_bytes();
                w.write_byte(set[0]);
                w.write_byte(set[1]);
                bit_run(w, &format!("{:07b}", p.value.type_bits()));
                p.value.write(w);
                bit_run(w, if i + 1 == block.properties.len() { "010" } else { "000" });
            }
        }
    }
}

/// Writes a whole label record (see [`record_full`]); the stream holds
/// exactly the record's bits when it closes (the writer pads to whole
/// bytes outside this call).
pub(super) fn write_record(w: &mut crate::io::dwg::dwg_stream_writers::merged_writer::DwgMergedWriter, record: &LabelGroupRecord) {
    for v in [80u32, 0, 80, 80, 0] {
        w.write_bit_long(v as i32);
    }
    w.write_bit_long(record.class_word as i32);
    bit_run(w, &format!("{:06b}", record.tag));
    if let Some(extra) = record.tag_bits {
        bit_run(w, &format!("{:03b}", extra));
    }
    w.write_bytes(&record.guid);
    for v in [80u32, 80, 0x04BE_0000] {
        w.write_bit_long(v as i32);
    }
    w.write_bit_long(record.word as i32);
    bit_run(w, &format!("{:03b}", record.bits));
    if let Some(form) = record.form_byte {
        w.write_byte(form);
    }
    w.write_bit_long(record.labels.len() as i32);
    for label in &record.labels {
        write_label(w, label);
    }
    let settings = &record.settings;
    w.write_bit_long(settings.keys.len() as i32);
    for (k, v) in &settings.keys {
        write_key(w, *k, v);
    }
    w.write_bit_long(settings.words.0 as i32);
    w.write_bit_long(settings.words.1 as i32);
    w.write_bit_double(settings.doubles[0]);
    w.write_bit_double(settings.doubles[1]);
    w.write_bit_long(settings.stagger as i32);
    w.write_bit_double(settings.doubles[2]);
    w.write_bit_double(settings.doubles[3]);
    // The class's own run, verbatim (whole bytes, then the run's final
    // partial byte bit by bit — the byte may hold padding bits beyond
    // `residual_bits`).
    let whole = record.residual_bits / 8;
    let rem = record.residual_bits % 8;
    for byte in &record.residual[..whole] {
        w.write_byte(*byte);
    }
    if rem > 0 {
        let last = record.residual[whole];
        for i in 0..rem {
            w.write_bit((last >> (7 - i)) & 1 == 1);
        }
    }
    w.write_bit(record.close);
    w.write_bit_short(0x04BE);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Bits as written, padded to whole bytes.
    fn bytes(bits: &str) -> Vec<u8> {
        let mut bits = bits.to_string();
        while !bits.len().is_multiple_of(8) {
            bits.push('0');
        }
        bits.as_bytes()
            .chunks(8)
            .map(|c| u8::from_str_radix(std::str::from_utf8(c).unwrap(), 2).unwrap())
            .collect()
    }

    fn raw(le: &[u8]) -> String {
        le.iter().map(|b| format!("{b:08b}")).collect()
    }

    fn rc(v: u8) -> String {
        format!("{v:08b}")
    }

    fn bl(v: u32) -> String {
        match v {
            0 => "10".into(),
            1..=255 => format!("01{}", rc(v as u8)),
            _ => format!("00{}", raw(&v.to_le_bytes())),
        }
    }

    fn bd(v: f64) -> String {
        format!("00{}", raw(&v.to_le_bytes()))
    }

    fn header() -> String {
        let mut s: String = [80, 0, 80, 80, 0, 7].into_iter().map(bl).collect();
        s += "010010";
        s += &"0".repeat(128);
        [s, bl(80), bl(80), bl(0x04BE_0000), bl(3), "000".into()].concat()
    }

    /// A label at `station` naming profile entity `entity`, dragged by
    /// `drag`.
    fn label(station: f64, entity: u32, drag: Option<(f64, f64)>) -> String {
        nesting(station, entity, drag, &[])
    }

    /// A nested label: one key, the 2 bits, RC, BL, its key ids and its
    /// own nested labels; nested labels carry no overrides.
    fn nested(inner: &[String]) -> String {
        let s = [
            bl(1),
            bl(0x0200_D61D),
            bd(1.0),
            "00".into(),
            rc(1),
            bl(0x1001),
            bl(1),
            bl(0x0200_D61D),
        ]
        .concat();
        [s, bl(inner.len() as u32), inner.concat()].concat()
    }

    /// [`label`] holding the `inner` nested labels.
    fn nesting(station: f64, entity: u32, drag: Option<(f64, f64)>, inner: &[String]) -> String {
        let mut s = [bl(2), bl(STATION), bd(station), bl(0x0100_FC31), bl(entity)].concat();
        s += &["00".to_owned(), rc(0), bl(0)].concat();
        s += &[bl(1), bl(5)].concat();
        s += &[bl(inner.len() as u32), inner.concat()].concat();
        match drag {
            None => s += &bl(0),
            Some((x, y)) => {
                s += &[bl(1), bl(1), bl(0), bl(0), "00".into(), rc(8)].concat();
                s += &[rc(DRAGGED_OFFSET), rc(0xC0), rc(0x0C), "0001001".into()].concat();
                s += &[bd(x), bd(y), bd(0.0), "010".into()].concat();
            }
        }
        s
    }

    fn settings() -> String {
        [
            bl(0),
            bl(69),
            bl(1),
            bd(0.0),
            bd(0.0),
            bl(0),
            bd(0.025),
            bd(0.05),
        ]
        .concat()
    }

    fn close() -> String {
        format!("000{}", raw(&0x04BEu16.to_le_bytes()))
    }

    fn record(labels: &[String], tail: &str) -> (Vec<u8>, usize) {
        let s = [
            header(),
            bl(labels.len() as u32),
            labels.concat(),
            settings(),
            tail.to_owned(),
            close(),
        ]
        .concat();
        (bytes(&s), s.len())
    }

    #[test]
    fn station_group_reads_its_labels_stations() {
        let tail = ["000".to_owned(), bd(0.0), bd(60.0), bd(20.0)].concat();
        let (data, end) = record(&[label(20.0, 0, None), label(40.0, 0, None)], &tail);
        assert_eq!(group_stations(&data, 0, end), Some(vec![20.0, 40.0]));
        assert_eq!(stations(&data, 0, end), Some(vec![20.0, 40.0]));
        // A record that does not close where the settings say is not read.
        assert_eq!(group_stations(&data, 0, end - 1), None);
    }

    #[test]
    fn geometry_point_kinds_are_low_bytes() {
        let tail = [
            "000".to_owned(),
            bd(0.0),
            bd(60.0),
            bl(2),
            bl(0x0101),
            bl(3),
        ]
        .concat();
        let (data, end) = record(&[label(0.0, 0, None)], &tail);
        assert_eq!(group_point_kinds(&data, 0, end), Some(vec![1, 3]));
    }

    #[test]
    fn single_labels_are_anchored_by_their_settings() {
        let tail = [bd(12.5), bd(-4.0), "000".into()].concat();
        let (data, end) = record(&[label(5.0, 0, None)], &tail);
        let a = anchor(&data, 0, end, false).unwrap();
        assert_eq!((a.x, a.y), (12.5, -4.0));
        assert_eq!(anchor(&data, 0, end, true), None);
        let tail = [
            bd(1.0),
            bd(2.0),
            "000".into(),
            bl(80),
            bl(80),
            bl(0x04BE_0000),
        ]
        .concat();
        let (data, end) = record(&[label(5.0, 0, None)], &tail);
        let a = anchor(&data, 0, end, true).unwrap();
        assert_eq!((a.x, a.y), (1.0, 2.0));
    }

    #[test]
    fn dragged_offset_is_the_first_nonzero_override() {
        let (data, end) = record(&[label(0.0, 0, Some((0.0, 0.0))), label(1.0, 0, Some((3.0, -2.0)))], "");
        let d = dragged_offset(&data, 0, end).unwrap().unwrap();
        assert_eq!((d.x, d.y), (3.0, -2.0));
        let (data, end) = record(&[label(0.0, 0, None)], "");
        assert_eq!(dragged_offset(&data, 0, end), Some(None));
    }

    #[test]
    fn entity_ids_point_at_their_values() {
        let (data, end) = record(&[label(0.0, 0x1234, None), label(1.0, 0, None), label(2.0, 7, None)], "");
        let refs = entity_refs(&data, 0, end).unwrap();
        assert_eq!(refs.iter().map(|r| r.1).collect::<Vec<_>>(), vec![0x1234, 7]);
        for (at, id) in refs {
            assert_eq!(Bits::new(&data, at, end).bit_long(), Some(id));
        }
    }

    /// A tangent or curve label on element `index` at fraction `ratio`
    /// (the corpus's label form: the ratio key, the -1 key, the
    /// element-index key, the ids listing the three keys, head flag
    /// 0x1001, no nested labels, no overrides).
    fn element_label(index: u32, ratio: f64) -> String {
        let mut s = [
            bl(3),
            bl(ELEMENT_RATIO),
            bd(ratio),
            bl(0x0100_D621),
            bl(0xFFFF_FFFF),
            bl(ELEMENT_INDEX),
            bl(index),
        ]
        .concat();
        s += &["00".to_owned(), rc(1), bl(0x1001)].concat();
        s += &[bl(3), bl(ELEMENT_INDEX), bl(0x0100_D621), bl(ELEMENT_RATIO)].concat();
        s += &[bl(0), bl(0)].concat();
        s
    }

    #[test]
    fn element_labels_read_their_index_and_ratio() {
        let (data, end) = record(&[element_label(3, 0.5), element_label(7, 0.25)], "");
        assert_eq!(
            element_labels(&data, 0, end),
            Some(vec![
                AlignmentElementLabel { index: 3, ratio: 0.5 },
                AlignmentElementLabel { index: 7, ratio: 0.25 },
            ])
        );
        // A label that carries neither key reads as nothing, not an error.
        let (data, end) = record(&[label(20.0, 0, None)], "");
        assert_eq!(element_labels(&data, 0, end), Some(Vec::new()));
    }

    #[test]
    fn nested_labels_are_read_past() {
        // A superelevation band label: its critical point, the point's two
        // element ends.
        let point = nested(&[nested(&[]), nested(&[])]);
        let (data, end) = record(&[nesting(25.0, 0, None, &[point]), nesting(50.0, 0, Some((1.5, -2.0)), &[nested(&[])])], "");
        assert_eq!(stations(&data, 0, end), Some(vec![25.0, 50.0]));
        let drags = dragged_offsets(&data, 0, end).unwrap();
        assert_eq!(drags.len(), 2);
        assert!(drags[0].is_none());
        assert_eq!(drags[1].map(|d| (d.x, d.y)), Some((1.5, -2.0)));
        // Deeper nesting than any record holds is not read.
        let mut deep = nested(&[]);
        for _ in 0..NESTING {
            deep = nested(&[deep]);
        }
        let (data, end) = record(&[nesting(25.0, 0, None, &[deep])], "");
        assert_eq!(stations(&data, 0, end), None);
    }

    #[test]
    fn override_blocks_end_at_their_last_property() {
        let prop = |id: u8, ty: &str, value: &str, last: bool| {
            format!(
                "{}{}{}{ty}{value}{}",
                rc(id),
                rc(0xC0),
                rc(0x0C),
                if last { "010" } else { "000" }
            )
        };
        let text: String = "<[1]>"
            .encode_utf16()
            .flat_map(|u| u.to_le_bytes())
            .map(rc)
            .collect();
        let mut s = [
            bl(1),
            bl(STATION),
            bd(10.0),
            "00".into(),
            rc(1),
            bl(0x1003),
            bl(0),
            bl(0),
        ]
        .concat();
        // One override of two blocks: a reset flag and the drag (RC 16
        // over three properties, as one application drawing holds), then
        // a text override.
        s += &[bl(1), bl(2)].concat();
        s += &[bl(0), bl(0), "00".into(), rc(16)].concat();
        s += &prop(0x5A, "0011001", &bl(1), false);
        s += &prop(0x04, "0000011", &rc(0), false);
        s += &prop(
            DRAGGED_OFFSET,
            "0001001",
            &[bd(4.0), bd(-1.0), bd(0.0)].concat(),
            true,
        );
        s += &[bl(0), bl(0), "00".into(), rc(8)].concat();
        s += &prop(0x2C, "0011000", &[bl(10), text].concat(), true);
        let (data, end) = record(&[s], "");
        assert_eq!(stations(&data, 0, end), Some(vec![10.0]));
        let d = dragged_offset(&data, 0, end).unwrap().unwrap();
        assert_eq!((d.x, d.y), (4.0, -1.0));
    }

    #[test]
    fn settings_hold_the_dimension_anchor_weeding_and_stagger() {
        // BL 69, BL 2 (below), BD 0.0625, BD weeding 12.5, BL stagger 2,
        // BD, BD; then a station group's range and increment.
        let settings = [
            bl(0),
            bl(69),
            bl(2),
            bd(0.0625),
            bd(12.5),
            bl(2),
            bd(0.025),
            bd(0.005),
        ]
        .concat();
        let tail = ["000".to_owned(), bd(0.0), bd(60.0), bd(20.0)].concat();
        let s = [
            header(),
            bl(1),
            label(20.0, 0, None),
            settings,
            tail,
            close(),
        ]
        .concat();
        let data = bytes(&s);
        assert_eq!(dimension_anchor(&data, 0, s.len()), Some(LabelDimensionAnchor { option: 2, value: 0.0625 }));
        assert_eq!(group_stations(&data, 0, s.len()), Some(vec![20.0]));
    }

    #[test]
    fn a_128_bit_key_is_read_past() {
        // Sectional data band labels open with keys of type 0x15.
        let mut s = [
            bl(3),
            bl(0x1501_7822),
            "0".repeat(128),
            bl(0x0F01_7824),
            bl(STATION),
            bd(329.5),
        ]
        .concat();
        s += &["00".to_owned(), rc(1), bl(0x9001), bl(0), bl(0), bl(0)].concat();
        let (data, end) = record(&[s], "");
        assert_eq!(stations(&data, 0, end), Some(vec![329.5]));
    }

    #[test]
    fn general_head_reads_visibility_and_anchor_point() {
        let s = [
            "0100".to_owned(),
            "10000000".into(),
            "1011".into(),
            "0".repeat(20),
            "1000".into(),
        ]
        .concat();
        let data = bytes(&s);
        let mut bits = Bits::new(&data, 0, s.len());
        assert_eq!(general_head(&mut bits), Some((true, 0b1011)));
        assert_eq!(bits.bits_value(4), Some(0b1000));
        let s = [
            "0000".to_owned(),
            "00000000".into(),
            "1".repeat(32),
            "0010".into(),
            "0".repeat(20),
        ]
        .concat();
        let data = bytes(&s);
        assert_eq!(general_head(&mut Bits::new(&data, 0, s.len())), Some((false, 0b0010)));
    }

    #[test]
    fn offsets_follow_the_readable_bias() {
        let head = [
            "0100".to_owned(),
            "10000000".into(),
            "0000".into(),
            "0".repeat(20),
            "1000".into(),
        ]
        .concat();
        let block = [
            "0".to_owned(),
            bd(0.125),
            bd(0.0),
            bd(-0.0625),
            bd(0.0),
            "0".into(),
            bd(0.03125),
        ]
        .concat();
        let normal = [
            head.clone(),
            bl(0).repeat(3),
            bl(1),
            bl(0),
            bl(0),
            block.clone(),
        ]
        .concat();
        let data = bytes(&normal);
        assert_eq!(general_offsets(&data, 0, normal.len()), Some((0.125, -0.0625, 0.03125, normal.len())));
        // A dragged-state copy writes its readable bias in full.
        let turned = [
            head,
            bl(0).repeat(3),
            bl(1),
            bl(1),
            bd(1.919_862_177_193_762_5),
            block,
        ]
        .concat();
        let data = bytes(&turned);
        assert_eq!(general_offsets(&data, 0, turned.len()), Some((0.125, -0.0625, 0.03125, turned.len())));
    }

    #[test]
    fn content_is_a_terminated_utf16_string() {
        let units: String = "A\nb\0".encode_utf16().flat_map(|u| u.to_le_bytes()).map(rc).collect();
        let s = [bl(8), units].concat();
        let data = bytes(&s);
        assert_eq!(content(&data, 0, s.len()), Some(("A\nb".to_string(), s.len())));
        let s = [bl(2), rc(b'x'), rc(0)].concat();
        assert_eq!(content(&bytes(&s), 0, s.len()), None);
    }

    /// The bytes of a hex literal.
    fn hex_bytes(hex: &str) -> Vec<u8> {
        (0..hex.len() / 2)
            .map(|i| u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).expect("hex"))
            .collect()
    }

    /// The oracle record's lossless decode re-encodes bit for bit (the
    /// encoder side of the shared label grammar, pinned on the capture).
    #[test]
    fn oracle_curve_label_groups_round_trip_bit_exact() {
        for cap in CURVE_CAPTURES {
            let data = hex_bytes(cap.raw);
            let record = record_full(&data, cap.start, cap.end).expect("the capture decodes");
            let mut w = crate::io::dwg::dwg_stream_writers::merged_writer::DwgMergedWriter::new(
                crate::io::dwg::DwgVersion::AC24,
                crate::types::DxfVersion::AC1032,
            );
            write_record(&mut w, &record);
            let out = w.main().to_bytes_snapshot();
            let nbits = cap.end - cap.start;
            assert!(out.len() * 8 >= nbits, "re-encode too short");
            for i in 0..nbits {
                let got = (out[i / 8] >> (7 - (i % 8))) & 1;
                let want = (data[(cap.start + i) / 8] >> (7 - ((cap.start + i) % 8))) & 1;
                assert_eq!(got, want, "bit {i} of the {} run for profile {:X}", cap.kind, cap.profile);
            }
            // The decoded fields: the group form (no labels; the settings
            // carry the label set reference and the recorded words and
            // doubles), and the class run's two recorded lengths.
            assert!(record.labels.is_empty(), "the group form carries no labels");
            assert_eq!(record.settings.words, (69, 1));
            assert_eq!(record.settings.doubles, [0.125, 0.0, 0.083_333_333_333_333_33, 0.166_666_666_666_666_66]);
            assert_eq!(record.settings.stagger, 0);
            assert_eq!(record.settings.keys.len(), 1);
            assert_eq!(record.settings.keys[0].0, 0x0F00_B413, "the profile label set key");
            assert_eq!(record.tag, 0b01_0010);
            assert_eq!(record.class_word, 0x1002_5F04);
            let run_bits = record.residual_bits;
            let expected = if nbits == 769 { 189 } else { 125 };
            assert_eq!(run_bits, expected, "the class run length of the {} record", cap.kind);
        }
    }

    /// The record grammar refuses a truncated class run (the close must
    /// fit) — the decoder's graceful None, never a guess.
    #[test]
    fn a_record_without_room_for_its_close_is_refused() {
        let cap = &CURVE_CAPTURES[0];
        let mut data = hex_bytes(cap.raw);
        let end = cap.end - 10;
        // Trim the stream so the close cannot fit: the reader must refuse.
        let trimmed = cap.end - 10;
        while data.len() * 8 > trimmed {
            data.pop();
        }
        assert_eq!(record_full(&data, cap.start, end), None);
    }

    /// One oracle record's capture (Sections-Project-Objects.dwg): the
    /// entity's DWG body bytes (hex), the class body's bit range, and the
    /// group's references (profile, label style, view) as recorded.
    struct CurveCapture {
        kind: &'static str,
        profile: u64,
        #[expect(dead_code, reason = "recorded with the capture; the tests read its class body only")]
        style: u64,
        #[expect(dead_code, reason = "recorded with the capture; the tests read its class body only")]
        view: u64,
        start: usize,
        end: usize,
        raw: &'static str,
    }

    /// The drawing's 8 standalone VALIGNMENT curve label groups
    /// (AeccDbVAlignmentSagCurveLabeling x4, CrestCurveLabeling x4), as
    /// captured from the drawing.
    const CURVE_CAPTURES: &[CurveCapture] = &[
        CurveCapture { kind: "sag", profile: 0x639F, style: 0x49BE, view: 0x63A1, start: 2885, end: 3654, raw: concat!(
            "80010098ed6a5c015c01000003000000c8000000240000009a9999999999b93f",
            "9a9999999999b93f000000000000000000000000000000000000000000000000",
            "000000000000f03f000000000000f03f00000000000000000000000000000000",
            "9a9999999999c93f000000000000f03f00000000000000004100650063006300",
            "44006200560041006c00690067006e006d0065006e0074005300610067004300",
            "75007200760065004c006100620065006c0069006e0067002000280041006500",
            "630063004c0061006e0064003100330030002900000000008400000006000000",
            "0500000000000000000000000000000000000000000000000000000000000000",
            "0000f03f00000000000000000000000000000000000000000000f03f9a999999",
            "9999d93f000000000000000000000000000000009a9999999999d93f00000000",
            "0000000000000000000000000000000000000000000000000000000008000000",
            "15000000ab400010eaa12a0a84022f81082468006c005c00660070004e005800",
            "7000a82a000005f021fffffe00a40413b4000f51501000000000000300fe8555",
            "555555555b53f155555555555714ff80000000000a0867a6866e24a898dcda02",
            "a0a8000017c082f81121410065006300630049006d007000560041006c006900",
            "67006e006d0065006e007400530061006700430075007200760065004c006100",
            "620065006c0069006e006700aa2202a88820202131cfa924df2131d0ff",
        ) },
        CurveCapture { kind: "crest", profile: 0x639F, style: 0x49BE, view: 0x63A1, start: 2917, end: 3686, raw: concat!(
            "80410098edaa60016001000003000000cc000000240000009a9999999999b93f",
            "9a9999999999b93f000000000000000000000000000000000000000000000000",
            "000000000000f03f000000000000f03f00000000000000000000000000000000",
            "9a9999999999c93f000000000000f03f00000000000000004100650063006300",
            "44006200560041006c00690067006e006d0065006e0074004300720065007300",
            "7400430075007200760065004c006100620065006c0069006e00670020002800",
            "41006500630063004c0061006e00640031003300300029000000000084000000",
            "0600000005000000000000000000000000000000000000000000000000000000",
            "000000000000f03f00000000000000000000000000000000000000000000f03f",
            "9a9999999999d93f000000000000000000000000000000009a9999999999d93f",
            "0000000000000000000000000000000000000000000000000000000000000000",
            "0800000015000000ab400010eaa12a0a84022f8108246e006e005c006c006c00",
            "4e0058007000a82a000005f021fffffe00a40413b4000f515010000000000003",
            "00fe8555555555555b53f155555555555714ff80000000000a0867a6866e24a8",
            "98dcda02a0a8000017c082f81123410065006300630049006d00700056004100",
            "6c00690067006e006d0065006e00740043007200650073007400430075007200",
            "760065004c006100620065006c0069006e006700aa4202a88820202131cfa924",
            "df2131d0ff",
        ) },
        CurveCapture { kind: "sag", profile: 0x63A0, style: 0x49BE, view: 0x63A1, start: 2885, end: 3590, raw: concat!(
            "80010098edea5c015c01000003000000c8000000240000009a9999999999b93f",
            "9a9999999999b93f000000000000000000000000000000000000000000000000",
            "000000000000f03f000000000000f03f00000000000000000000000000000000",
            "9a9999999999c93f000000000000f03f00000000000000004100650063006300",
            "44006200560041006c00690067006e006d0065006e0074005300610067004300",
            "75007200760065004c006100620065006c0069006e0067002000280041006500",
            "630063004c0061006e0064003100330030002900000000008400000006000000",
            "0500000000000000000000000000000000000000000000000000000000000000",
            "0000f03f00000000000000000000000000000000000000000000f03f9a999999",
            "9999d93f000000000000000000000000000000009a9999999999d93f00000000",
            "0000000000000000000000000000000000000000000000000000000008000000",
            "15000000ab400010eaa12a0a84022f8108240000000000000000000000000000",
            "0000a82a000005f021fffffe00a40413b4000f51501000000000000300fe8555",
            "555555555b53f155555555555714ffc04559ade98824da02a0a8000017c082f8",
            "1121410065006300630049006d007000560041006c00690067006e006d006500",
            "6e007400530061006700430075007200760065004c006100620065006c006900",
            "6e006700aa2202a88820202131d02924df2131d0ff",
        ) },
        CurveCapture { kind: "crest", profile: 0x63A0, style: 0x49BE, view: 0x63A1, start: 2917, end: 3622, raw: concat!(
            "80410098ee2a60016001000003000000cc000000240000009a9999999999b93f",
            "9a9999999999b93f000000000000000000000000000000000000000000000000",
            "000000000000f03f000000000000f03f00000000000000000000000000000000",
            "9a9999999999c93f000000000000f03f00000000000000004100650063006300",
            "44006200560041006c00690067006e006d0065006e0074004300720065007300",
            "7400430075007200760065004c006100620065006c0069006e00670020002800",
            "41006500630063004c0061006e00640031003300300029000000000084000000",
            "0600000005000000000000000000000000000000000000000000000000000000",
            "000000000000f03f00000000000000000000000000000000000000000000f03f",
            "9a9999999999d93f000000000000000000000000000000009a9999999999d93f",
            "0000000000000000000000000000000000000000000000000000000000000000",
            "0800000015000000ab400010eaa12a0a84022f810824000000000000e8000000",
            "000000000000a82a000005f021fffffe00a40413b4000f515010000000000003",
            "00fe8555555555555b53f155555555555714ffc04559ade98824da02a0a80000",
            "17c082f81123410065006300630049006d007000560041006c00690067006e00",
            "6d0065006e00740043007200650073007400430075007200760065004c006100",
            "620065006c0069006e006700aa4202a88820202131d02924df2131d0ff",
        ) },
        CurveCapture { kind: "sag", profile: 0x63A7, style: 0x49BE, view: 0x63A9, start: 2885, end: 3590, raw: concat!(
            "80010098ee6a5c015c01000003000000c8000000240000009a9999999999b93f",
            "9a9999999999b93f000000000000000000000000000000000000000000000000",
            "000000000000f03f000000000000f03f00000000000000000000000000000000",
            "9a9999999999c93f000000000000f03f00000000000000004100650063006300",
            "44006200560041006c00690067006e006d0065006e0074005300610067004300",
            "75007200760065004c006100620065006c0069006e0067002000280041006500",
            "630063004c0061006e0064003100330030002900000000008400000006000000",
            "0500000000000000000000000000000000000000000000000000000000000000",
            "0000f03f00000000000000000000000000000000000000000000f03f9a999999",
            "9999d93f000000000000000000000000000000009a9999999999d93f00000000",
            "0000000000000000000000000000000000000000000000000000000008000000",
            "15000000ab400010eaa12a0a84022f81082440008800c200e800c200b8008200",
            "ea00a82a000005f021fffffe00a40413b4000f51501000000000000300fe8555",
            "555555555b53f155555555555714ffc3d94815ef6764da02a0a8000017c082f8",
            "1121410065006300630049006d007000560041006c00690067006e006d006500",
            "6e007400530061006700430075007200760065004c006100620065006c006900",
            "6e006700aa2202a88820202131d3a924df2131d4ff",
        ) },
        CurveCapture { kind: "crest", profile: 0x63A7, style: 0x49BE, view: 0x63A9, start: 2917, end: 3622, raw: concat!(
            "80410098eeaa60016001000003000000cc000000240000009a9999999999b93f",
            "9a9999999999b93f000000000000000000000000000000000000000000000000",
            "000000000000f03f000000000000f03f00000000000000000000000000000000",
            "9a9999999999c93f000000000000f03f00000000000000004100650063006300",
            "44006200560041006c00690067006e006d0065006e0074004300720065007300",
            "7400430075007200760065004c006100620065006c0069006e00670020002800",
            "41006500630063004c0061006e00640031003300300029000000000084000000",
            "0600000005000000000000000000000000000000000000000000000000000000",
            "000000000000f03f00000000000000000000000000000000000000000000f03f",
            "9a9999999999d93f000000000000000000000000000000009a9999999999d93f",
            "0000000000000000000000000000000000000000000000000000000000000000",
            "0800000015000000ab400010eaa12a0a84022f810825f800018606000187f800",
            "01860e000186a82a000005f021fffffe00a40413b4000f515010000000000003",
            "00fe8555555555555b53f155555555555714ffc3d94815ef6764da02a0a80000",
            "17c082f81123410065006300630049006d007000560041006c00690067006e00",
            "6d0065006e00740043007200650073007400430075007200760065004c006100",
            "620065006c0069006e006700aa4202a88820202131d3a924df2131d4ff",
        ) },
        CurveCapture { kind: "sag", profile: 0x63A8, style: 0x49BE, view: 0x63A9, start: 2885, end: 3654, raw: concat!(
            "80010098eeea5c015c01000003000000c8000000240000009a9999999999b93f",
            "9a9999999999b93f000000000000000000000000000000000000000000000000",
            "000000000000f03f000000000000f03f00000000000000000000000000000000",
            "9a9999999999c93f000000000000f03f00000000000000004100650063006300",
            "44006200560041006c00690067006e006d0065006e0074005300610067004300",
            "75007200760065004c006100620065006c0069006e0067002000280041006500",
            "630063004c0061006e0064003100330030002900000000008400000006000000",
            "0500000000000000000000000000000000000000000000000000000000000000",
            "0000f03f00000000000000000000000000000000000000000000f03f9a999999",
            "9999d93f000000000000000000000000000000009a9999999999d93f00000000",
            "0000000000000000000000000000000000000000000000000000000008000000",
            "15000000ab400010eaa12a0a84022f8108242e00000030000000320000003400",
            "0000a82a000005f021fffffe00a40413b4000f51501000000000000300fe8555",
            "555555555b53f155555555555714ff8000000000110aa7a527d00def6764da02",
            "a0a8000017c082f81121410065006300630049006d007000560041006c006900",
            "67006e006d0065006e007400530061006700430075007200760065004c006100",
            "620065006c0069006e006700aa2202a88820202131d42924df2131d4ff",
        ) },
        CurveCapture { kind: "crest", profile: 0x63A8, style: 0x49BE, view: 0x63A9, start: 2917, end: 3686, raw: concat!(
            "80410098ef2a60016001000003000000cc000000240000009a9999999999b93f",
            "9a9999999999b93f000000000000000000000000000000000000000000000000",
            "000000000000f03f000000000000f03f00000000000000000000000000000000",
            "9a9999999999c93f000000000000f03f00000000000000004100650063006300",
            "44006200560041006c00690067006e006d0065006e0074004300720065007300",
            "7400430075007200760065004c006100620065006c0069006e00670020002800",
            "41006500630063004c0061006e00640031003300300029000000000084000000",
            "0600000005000000000000000000000000000000000000000000000000000000",
            "000000000000f03f00000000000000000000000000000000000000000000f03f",
            "9a9999999999d93f000000000000000000000000000000009a9999999999d93f",
            "0000000000000000000000000000000000000000000000000000000000000000",
            "0800000015000000ab400010eaa12a0a84022f810825f800018606000187f800",
            "01860e000186a82a000005f021fffffe00a40413b4000f515010000000000003",
            "00fe8555555555555b53f155555555555714ff8000000000110aa7a527d00def",
            "6764da02a0a8000017c082f81123410065006300630049006d00700056004100",
            "6c00690067006e006d0065006e00740043007200650073007400430075007200",
            "760065004c006100620065006c0069006e006700aa4202a88820202131d42924",
            "df2131d4ff",
        ) },
    ];

    // ---- The station-type records (the 60 the class-table gap refused;
    // ---- the classes are registered in `mod.rs`'s ENTITY_CLASSES) ----

/// One oracle record's capture: the class-body bytes from the byte
/// holding the body's first bit, the body's bit offset in that byte,
/// its bit length, its label count, its labels' stations, the
/// settings' dimension anchor (option, value), the class run's bit
/// count and the settings' reference key (the corpus's 60
/// station-type records: Assembly-2a/2b/2c, Mass Haul-1/2, Pipe
/// Networks-1B/1C/2/2B/3/3B/3C, Profile-3A/3B/5A/5B/5D/6A/6B/6C).
struct StationCapture {
    file: &'static str,
    handle: &'static str,
    dxf: &'static str,
    raw: &'static str,
    offset: usize,
    bits: usize,
    labels: usize,
    stations: &'static [f64],
    anchor: (u32, f64),
    run_bits: usize,
    settings_key: u32,
}

const STATION_CAPTURES: &[StationCapture] = &[
    StationCapture { file: "Assembly-2a.dwg", handle: "0x1043", dxf: "AECC_VALIGNMENT_STATION_LABEL_GROUP", raw: "eaa12a0a84022f81082c800000000000000000000000000000001505400000be043fffffc0122481845ac0006020feb00010000000000000b2800d7f800d000020010000020810680001045ac000611eb0001831fe001f48183fac00040000000000002ca0035fe003400106800010000000000000b2800080040000082041a00004116b0001847ac00060c7f8007d2060feb00010000000000000b2800d7f800d00041a0000400000000000034a00020010000020810680001045ac000611eb0001831fe001f48183fac00040000000000002ca0035fe003400106800010000000000180e4800080040000082041a00004116b0001847ac00060c7f8007d2060feb00010000000000000b2800d7f800d00041a000040000000000003ca00020010000020810680001045ac000611eb0001831fe001f48183fac00040000000000002ca0035fe003400106800010000000000080fe800080040000082041a00004116b0001847ac00060c7f8007d2060feb00010000000000000b2800d7f800d00041a0000400000000006041200020010000020810680001045ac000611eb0001831fe001f48183fac00040000000000002ca0035fe0034001068000100000000001c10a800080040000082041a00004116b0001847ac00060c7f8007d2060feb00010000000000000b2800d7f800d00041a0000400000000000044a00020010000020810680001045ac000611eb0001831fe001f48183fac00040000000000002ca0035fe00340010680001000000000004118800080040000082041a00004116b0001847ac00060c7f8007d2060feb00010000000000000b2800d7f800d00041a0000400000000002047a00020010000020810680001045ac000611eb0001831fe001f48183fac00040000000000002ca0035fe00340010680001000000000006122800080040000082041a00004116b0001847ac00060c7f8007d2060feb00010000000000000b2800d7f800d00041a0000400000000006049200020010000020810680001045ac000611eb0001831fe001f48183fac00040000000000002ca0035fe0034001068000100000000000a128800080040000082041a00004116b0001847ac00060c7f8007d2060feb00010000000000000b2800d7f800d00041a000040000000000704aa00020010000020810680001045ac000611eb0001831fe001f48183fac00040000000000002ca0035fe0034001068000100000000000e12e800080040000082041a00004116b0001847ac00060c7f8007d2060feb00010000000000000b2800d7f800d00041a000040000000000004ca00020010000020810680001045ac000611eb0001831fe001f48183fac00040000000000002ca0035fe00340011eb0001808020010000020810680001045ac000611eb0001831fe001f48081b68001ea2a02000000000000601fd0aaaaaaaaaaab6a7e2aaaaaaaaaaae29ff80068304081ea99405415000002f810000000000000594017c089", offset: 5, bits: 8694, labels: 18, stations: &[100.0, 200.0, 300.0, 400.0, 500.0, 600.0, 700.0, 800.0, 900.0, 1000.0, 1100.0, 1200.0, 1300.0, 1400.0, 1500.0, 1600.0], anchor: (1, 0.125), run_bits: 191, settings_key: 0xf00b40d },
    StationCapture { file: "Assembly-2a.dwg", handle: "0x1044", dxf: "AECC_VALIGNMENT_MINOR_STATION_LABEL_GROUP", raw: "eaa12a0a84022f81082c800000000000000000000000000000001505400000be043fffffc012228203fac00040000000000002ca0035fe003400106b00010000000000000928010680001000000000000092800080040000081041a000040c7f8007d2080feb00010000000000000b2800d7f800d00041ac000400000000000024a0041a0000400000000006031200020010000020410680001031fe001f48203fac00040000000000002ca0035fe003400106b000100000000000009280106800010000000000080de800080040000081041a000040c7f8007d2080feb00010000000000000b2800d7f800d00041ac000400000000000024a0041a000040000000000703aa00020010000020410680001031fe001f48203fac00040000000000002ca0035fe003400106b000100000000000009280106800010000000000040f8800080040000081041a000040c7f8007d2080feb00010000000000000b2800d7f800d00041ac000400000000000024a0041a0000400000000001840a00020010000020410680001031fe001f48203fac00040000000000002ca0035fe003400106b0001000000000000092801068000100000000000a108800080040000081041a000040c7f8007d2080feb00010000000000000b2800d7f800d00041ac000400000000000024a0041a0000400000000003843a00020010000020410680001031fe001f48203fac00040000000000002ca0035fe003400106b00010000000000000928010680001000000000012114800080040000081041a000040c7f8007d2080feb00010000000000000b2800d7f800d00041ac000400000000000024a0041a0000400000000005846a00020010000020410680001031fe001f48203fac00040000000000002ca0035fe003400106b0001000000000000092801068000100000000000d120800080040000081041a000040c7f8007d2080feb00010000000000000b2800d7f800d00041ac000400000000000024a0041a0000400000000007c48a00020010000020410680001031fe001f48203fac00040000000000002ca0035fe003400106b00010000000000000928010680001000000000011126800080040000081041a000040c7f8007d2080feb00010000000000000b2800d7f800d00041ac000400000000000024a0041a0000400000000000c4aa00020010000020410680001031fe001f48203fac00040000000000002ca0035fe003400106b0001000000000000092801068000100000000001512c800080040000081041a000040c7f8007d2080feb00010000000000000b2800d7f800d00041ac000400000000000024a0041a0000400000000001c4c200020010000020410680001031fe001f48203fac00040000000000002ca0035fe003400106b00010000000000000928010680001000000000019132800080040000081041a000040c7f8007d202015a0007a8a80d42aaaaaaaaaaada9f8aaaaaaaaaaab8a7fe9505400000be04000000000000125005f0224", offset: 5, bits: 8780, labels: 17, stations: &[50.0, 150.0, 250.0, 350.0, 450.0, 550.0, 650.0, 750.0, 850.0, 950.0, 1050.0, 1150.0, 1250.0, 1350.0, 1450.0, 1550.0, 1650.0], anchor: (1, 0.0), run_bits: 127, settings_key: 0xf00b402 },
    StationCapture { file: "Assembly-2a.dwg", handle: "0x1045", dxf: "AECC_VALIGNMENT_HAGEOMPOINT_LABEL_GROUP", raw: "eaa12a0a84022f81082c800000000000000000000000000000001505400000be043fffffc0120c82035fe0034000eeb00014346800008a7a000080f6b0000a0400802400000828d1a000020f6b0000843ac00020eeb0001031fe001f482035fe0034000eeb00012346800008a9a000080f6b0000a0400802400000828d1a000020f6b0000843ac00020eeb0001031fe001f482035fe0034000eeb00014346800008a7a000080f6b0000a0800802400000828d1a000020f6b0000843ac00020eeb0001031fe001f482035fe0034000eeb00012346800008a9a000080f6b0000a0800802400000828d1a000020f6b0000843ac00020eeb0001031fe001f482035fe0034000eeb0001434680000809a000040f6b0000a0a00802400000828d1a000020f6b0000843ac00020eeb0001035fe0035482035fe0034000eeb000123468000080ba000040f6b0000a0200802400000828d1a000020f6b0000843ac00020eeb0001035fe003548081f68001ea2a0350aaaaaaaaaaab6a7e2aaaaaaaaaaae29ff80068304081ea99405415000002f8110d0040400000201000000c040000040100000140400000601000001c040000080100000240400000a01000002c0400000c0100000340400005f022", offset: 5, bits: 3672, labels: 6, stations: &[], anchor: (1, 0.0), run_bits: 577, settings_key: 0xf00b40f },
    StationCapture { file: "Assembly-2b.dwg", handle: "0x1043", dxf: "AECC_VALIGNMENT_STATION_LABEL_GROUP", raw: "eaa12a0a84022f81082c800000000000000000000000000000001505400000be043fffffc0122481845ac0006020d7f800d0003fac00040000000000002ca00020010000020810680001045ac000611eb0001831fe001f48183fac00040000000000002ca0035fe003400106800010000000000000b2800080040000082041a00004116b0001847ac00060c7f8007d2060d7f800d0003fac00040000000000002ca0041a0000400000000000034a00020010000020810680001045ac000611eb0001831fe001f48183fac00040000000000002ca0035fe003400106800010000000000180e4800080040000082041a00004116b0001847ac00060c7f8007d2060d7f800d0003fac00040000000000002ca0041a000040000000000003ca00020010000020810680001045ac000611eb0001831fe001f481835fe0034000feb00010000000000000b280106800010000000000080fe800080040000082041a00004116b0001847ac00060c7f8007d2060feb00010000000000000b2800d7f800d00041a0000400000000006041200020010000020810680001045ac000611eb0001831fe001f48183fac00040000000000002ca0035fe0034001068000100000000001c10a800080040000082041a00004116b0001847ac00060c7f8007d2060feb00010000000000000b2800d7f800d00041a0000400000000000044a00020010000020810680001045ac000611eb0001831fe001f481835fe0034000feb00010000000000000b28010680001000000000004118800080040000082041a00004116b0001847ac00060c7f8007d2060d7f800d0003fac00040000000000002ca0041a0000400000000002047a00020010000020810680001045ac000611eb0001831fe001f481835fe0034000feb00010000000000000b28010680001000000000006122800080040000082041a00004116b0001847ac00060c7f8007d2060d7f800d0003fac00040000000000002ca0041a0000400000000006049200020010000020810680001045ac000611eb0001831fe001f48183fac00040000000000002ca0035fe0034001068000100000000000a128800080040000082041a00004116b0001847ac00060c7f8007d2060feb00010000000000000b2800d7f800d00041a000040000000000704aa00020010000020810680001045ac000611eb0001831fe001f48183fac00040000000000002ca0035fe0034001068000100000000000e12e800080040000082041a00004116b0001847ac00060c7f8007d2060feb00010000000000000b2800d7f800d00041a000040000000000004ca00020010000020810680001045ac000611eb0001831fe001f48183fac00040000000000002ca0035fe00340011eb0001808020010000020810680001045ac000611eb0001831fe001f48081b68001ea2a02000000000000601fd0aaaaaaaaaaab6a7e2aaaaaaaaaaae29ff80068304081ea99405415000002f810000000000000594017c089", offset: 5, bits: 8694, labels: 18, stations: &[100.0, 200.0, 300.0, 400.0, 500.0, 600.0, 700.0, 800.0, 900.0, 1000.0, 1100.0, 1200.0, 1300.0, 1400.0, 1500.0, 1600.0], anchor: (1, 0.125), run_bits: 191, settings_key: 0xf00b40d },
    StationCapture { file: "Assembly-2b.dwg", handle: "0x1044", dxf: "AECC_VALIGNMENT_MINOR_STATION_LABEL_GROUP", raw: "eaa12a0a84022f81082c800000000000000000000000000000001505400000be043fffffc0122282035fe0034000feb00010000000000000b280106b00010000000000000928010680001000000000000092800080040000081041a000040c7f8007d2080feb00010000000000000b2800d7f800d00041ac000400000000000024a0041a0000400000000006031200020010000020410680001031fe001f482035fe0034000feb00010000000000000b280106b000100000000000009280106800010000000000080de800080040000081041a000040c7f8007d2080feb00010000000000000b2800d7f800d00041ac000400000000000024a0041a000040000000000703aa00020010000020410680001031fe001f482035fe0034000feb00010000000000000b280106b000100000000000009280106800010000000000040f8800080040000081041a000040c7f8007d2080d7f800d0003fac00040000000000002ca0041ac000400000000000024a0041a0000400000000001840a00020010000020410680001031fe001f48203fac00040000000000002ca0035fe003400106b0001000000000000092801068000100000000000a108800080040000081041a000040c7f8007d2080feb00010000000000000b2800d7f800d00041ac000400000000000024a0041a0000400000000003843a00020010000020410680001031fe001f48203fac00040000000000002ca0035fe003400106b00010000000000000928010680001000000000012114800080040000081041a000040c7f8007d2080d7f800d0003fac00040000000000002ca0041ac000400000000000024a0041a0000400000000005846a00020010000020410680001031fe001f482035fe0034000feb00010000000000000b280106b0001000000000000092801068000100000000000d120800080040000081041a000040c7f8007d2080d7f800d0003fac00040000000000002ca0041ac000400000000000024a0041a0000400000000007c48a00020010000020410680001031fe001f482035fe0034000feb00010000000000000b280106b00010000000000000928010680001000000000011126800080040000081041a000040c7f8007d2080feb00010000000000000b2800d7f800d00041ac000400000000000024a0041a0000400000000000c4aa00020010000020410680001031fe001f48203fac00040000000000002ca0035fe003400106b0001000000000000092801068000100000000001512c800080040000081041a000040c7f8007d2080feb00010000000000000b2800d7f800d00041ac000400000000000024a0041a0000400000000001c4c200020010000020410680001031fe001f48203fac00040000000000002ca0035fe003400106b00010000000000000928010680001000000000019132800080040000081041a000040c7f8007d202015a0007a8a80d42aaaaaaaaaaada9f8aaaaaaaaaaab8a7fe9505400000be04000000000000125005f0224", offset: 5, bits: 8780, labels: 17, stations: &[50.0, 150.0, 250.0, 350.0, 450.0, 550.0, 650.0, 750.0, 850.0, 950.0, 1050.0, 1150.0, 1250.0, 1350.0, 1450.0, 1550.0, 1650.0], anchor: (1, 0.0), run_bits: 127, settings_key: 0xf00b402 },
    StationCapture { file: "Assembly-2b.dwg", handle: "0x1045", dxf: "AECC_VALIGNMENT_HAGEOMPOINT_LABEL_GROUP", raw: "eaa12a0a84022f81082c800000000000000000000000000000001505400000be043fffffc0120c82035fe0034000eeb00014346800008a7a000080f6b0000a0400802400000828d1a000020f6b0000843ac00020eeb0001031fe001f482035fe0034000eeb000120f6b0000a04346800008a9a0000800802400000828d1a000020f6b0000843ac00020eeb0001031fe001f482035fe0034000eeb00014346800008a7a000080f6b0000a0800802400000828d1a000020f6b0000843ac00020eeb0001031fe001f482035fe0034000eeb000120f6b0000a08346800008a9a0000800802400000828d1a000020f6b0000843ac00020eeb0001031fe001f482035fe0034000eeb0001434680000809a000040f6b0000a0a00802400000828d1a000020f6b0000843ac00020eeb0001035fe0035482035fe0034000eeb000123468000080ba000040f6b0000a0200802400000828d1a000020f6b0000843ac00020eeb0001035fe003548081f68001ea2a0350aaaaaaaaaaab6a7e2aaaaaaaaaaae29ff80068304081ea99405415000002f8110d0040400000201000000c040000040100000140400000601000001c040000080100000240400000a01000002c0400000c0100000340400005f022", offset: 5, bits: 3672, labels: 6, stations: &[], anchor: (1, 0.0), run_bits: 577, settings_key: 0xf00b40f },
    StationCapture { file: "Assembly-2c.dwg", handle: "0x1043", dxf: "AECC_VALIGNMENT_STATION_LABEL_GROUP", raw: "eaa12a0a84022f81082c800000000000000000000000000000001505400000be043fffffc0122481845ac0006020d7f800d0003fac00040000000000002ca00020010000020810680001045ac000611eb0001831fe001f48183fac00040000000000002ca0035fe003400106800010000000000000b2800080040000082041a00004116b0001847ac00060c7f8007d2060d7f800d0003fac00040000000000002ca0041a0000400000000000034a00020010000020810680001045ac000611eb0001831fe001f48183fac00040000000000002ca0035fe003400106800010000000000180e4800080040000082041a00004116b0001847ac00060c7f8007d2060d7f800d0003fac00040000000000002ca0041a000040000000000003ca00020010000020810680001045ac000611eb0001831fe001f481835fe0034000feb00010000000000000b280106800010000000000080fe800080040000082041a00004116b0001847ac00060c7f8007d2060feb00010000000000000b2800d7f800d00041a0000400000000006041200020010000020810680001045ac000611eb0001831fe001f48183fac00040000000000002ca0035fe0034001068000100000000001c10a800080040000082041a00004116b0001847ac00060c7f8007d2060feb00010000000000000b2800d7f800d00041a0000400000000000044a00020010000020810680001045ac000611eb0001831fe001f481835fe0034000feb00010000000000000b28010680001000000000004118800080040000082041a00004116b0001847ac00060c7f8007d2060d7f800d0003fac00040000000000002ca0041a0000400000000002047a00020010000020810680001045ac000611eb0001831fe001f481835fe0034000feb00010000000000000b28010680001000000000006122800080040000082041a00004116b0001847ac00060c7f8007d2060d7f800d0003fac00040000000000002ca0041a0000400000000006049200020010000020810680001045ac000611eb0001831fe001f48183fac00040000000000002ca0035fe0034001068000100000000000a128800080040000082041a00004116b0001847ac00060c7f8007d2060feb00010000000000000b2800d7f800d00041a000040000000000704aa00020010000020810680001045ac000611eb0001831fe001f48183fac00040000000000002ca0035fe0034001068000100000000000e12e800080040000082041a00004116b0001847ac00060c7f8007d2060feb00010000000000000b2800d7f800d00041a000040000000000004ca00020010000020810680001045ac000611eb0001831fe001f48183fac00040000000000002ca0035fe00340011eb0001808020010000020810680001045ac000611eb0001831fe001f48081b68001ea2a02000000000000601fd0aaaaaaaaaaab6a7e2aaaaaaaaaaae29ff80068304081ea99405415000002f810000000000000594017c089", offset: 5, bits: 8694, labels: 18, stations: &[100.0, 200.0, 300.0, 400.0, 500.0, 600.0, 700.0, 800.0, 900.0, 1000.0, 1100.0, 1200.0, 1300.0, 1400.0, 1500.0, 1600.0], anchor: (1, 0.125), run_bits: 191, settings_key: 0xf00b40d },
    StationCapture { file: "Assembly-2c.dwg", handle: "0x1044", dxf: "AECC_VALIGNMENT_MINOR_STATION_LABEL_GROUP", raw: "eaa12a0a84022f81082c800000000000000000000000000000001505400000be043fffffc0122282035fe0034000feb00010000000000000b280106b00010000000000000928010680001000000000000092800080040000081041a000040c7f8007d2080feb00010000000000000b2800d7f800d00041ac000400000000000024a0041a0000400000000006031200020010000020410680001031fe001f482035fe0034000feb00010000000000000b280106b000100000000000009280106800010000000000080de800080040000081041a000040c7f8007d2080feb00010000000000000b2800d7f800d00041ac000400000000000024a0041a000040000000000703aa00020010000020410680001031fe001f482035fe0034000feb00010000000000000b280106b000100000000000009280106800010000000000040f8800080040000081041a000040c7f8007d2080d7f800d0003fac00040000000000002ca0041ac000400000000000024a0041a0000400000000001840a00020010000020410680001031fe001f48203fac00040000000000002ca0035fe003400106b0001000000000000092801068000100000000000a108800080040000081041a000040c7f8007d2080feb00010000000000000b2800d7f800d00041ac000400000000000024a0041a0000400000000003843a00020010000020410680001031fe001f48203fac00040000000000002ca0035fe003400106b00010000000000000928010680001000000000012114800080040000081041a000040c7f8007d2080d7f800d0003fac00040000000000002ca0041ac000400000000000024a0041a0000400000000005846a00020010000020410680001031fe001f482035fe0034000feb00010000000000000b280106b0001000000000000092801068000100000000000d120800080040000081041a000040c7f8007d2080d7f800d0003fac00040000000000002ca0041ac000400000000000024a0041a0000400000000007c48a00020010000020410680001031fe001f482035fe0034000feb00010000000000000b280106b00010000000000000928010680001000000000011126800080040000081041a000040c7f8007d2080feb00010000000000000b2800d7f800d00041ac000400000000000024a0041a0000400000000000c4aa00020010000020410680001031fe001f48203fac00040000000000002ca0035fe003400106b0001000000000000092801068000100000000001512c800080040000081041a000040c7f8007d2080feb00010000000000000b2800d7f800d00041ac000400000000000024a0041a0000400000000001c4c200020010000020410680001031fe001f48203fac00040000000000002ca0035fe003400106b00010000000000000928010680001000000000019132800080040000081041a000040c7f8007d202015a0007a8a80d42aaaaaaaaaaada9f8aaaaaaaaaaab8a7fe9505400000be04000000000000125005f0224", offset: 5, bits: 8780, labels: 17, stations: &[50.0, 150.0, 250.0, 350.0, 450.0, 550.0, 650.0, 750.0, 850.0, 950.0, 1050.0, 1150.0, 1250.0, 1350.0, 1450.0, 1550.0, 1650.0], anchor: (1, 0.0), run_bits: 127, settings_key: 0xf00b402 },
    StationCapture { file: "Assembly-2c.dwg", handle: "0x1045", dxf: "AECC_VALIGNMENT_HAGEOMPOINT_LABEL_GROUP", raw: "eaa12a0a84022f81082c800000000000000000000000000000001505400000be043fffffc0120c82035fe0034000eeb00014346800008a7a000080f6b0000a0400802400000828d1a000020f6b0000843ac00020eeb0001031fe001f482035fe0034000eeb000120f6b0000a04346800008a9a0000800802400000828d1a000020f6b0000843ac00020eeb0001031fe001f482035fe0034000eeb00014346800008a7a000080f6b0000a0800802400000828d1a000020f6b0000843ac00020eeb0001031fe001f482035fe0034000eeb000120f6b0000a08346800008a9a0000800802400000828d1a000020f6b0000843ac00020eeb0001031fe001f482035fe0034000eeb0001434680000809a000040f6b0000a0a00802400000828d1a000020f6b0000843ac00020eeb0001035fe0035482035fe0034000eeb000123468000080ba000040f6b0000a0200802400000828d1a000020f6b0000843ac00020eeb0001035fe003548081f68001ea2a0350aaaaaaaaaaab6a7e2aaaaaaaaaaae29ff80068304081ea99405415000002f8110d0040400000201000000c040000040100000140400000601000001c040000080100000240400000a01000002c0400000c0100000340400005f022", offset: 5, bits: 3672, labels: 6, stations: &[], anchor: (1, 0.0), run_bits: 577, settings_key: 0xf00b40f },
    StationCapture { file: "Mass Haul-1.dwg", handle: "0x1043", dxf: "AECC_VALIGNMENT_STATION_LABEL_GROUP", raw: "eaa12a0a84022f81082400000000000000000000000000000000a82a000005f021fffffe0091140c22d600030106bfc0068001fd6000200000000000016500010008000010408340000822d6000308f58000c18ff000fa40c1fd60002000000000000165001aff001a0008340000800000000000059400040020000041020d0000208b58000c23d60003063fc003e90306bfc0068001fd600020000000000001650020d000020000000000001a500010008000010408340000822d6000308f58000c18ff000fa40c1fd60002000000000000165001aff001a000834000080000000000c072400040020000041020d0000208b58000c23d60003063fc003e90306bfc0068001fd600020000000000001650020d000020000000000001e500010008000010408340000822d6000308f58000c18ff000fa40c1aff001a0007f58000800000000000059400834000080000000000407f400040020000041020d0000208b58000c23d60003063fc003e90307f580008000000000000594006bfc00680020d0000200000000003020900010008000010408340000822d6000308f58000c18ff000fa40c1fd60002000000000000165001aff001a000834000080000000000e085400040020000041020d0000208b58000c23d60003063fc003e90307f580008000000000000594006bfc00680020d0000200000000000022500010008000010408340000822d6000308f58000c18ff000fa40c1aff001a0007f58000800000000000059400834000080000000000208c400040020000041020d0000208b58000c23d60003063fc003e90306bfc0068001fd600020000000000001650020d0000200000000001023d00010008000010408340000822d6000308f58000c18ff000fa40c1aff001a0007f580008000000000000594008340000800000000003091400040020000041020d0000208b58000c23d60003063fc003e90306bfc0068001fd600020000000000001650020d0000200000000003024900010008000010408340000822d6000308f58000c18ff000fa40c1fd60002000000000000165001aff001a0008340000800000000005094400040020000041020d0000208b58000c23d60003063fc003e90307f580008000000000000594006bfc00680020d0000200000000003825500010008000010408340000822d6000308f58000c18ff000fa40c1fd60002000000000000165001aff001a0008340000800000000007097400040020000041020d0000208b58000c23d60003063fc003e90307f580008000000000000594006bfc00680020d0000200000000000026500010008000010408340000822d6000308f58000c18ff000fa4040db4000f51501000000000000300fe8555555555555b53f155555555555714fe40034182040f54ca02a0a8000017c080000000000002ca00be044", offset: 5, bits: 8303, labels: 17, stations: &[100.0, 200.0, 300.0, 400.0, 500.0, 600.0, 700.0, 800.0, 900.0, 1000.0, 1100.0, 1200.0, 1300.0, 1400.0, 1500.0, 1600.0], anchor: (1, 0.125), run_bits: 191, settings_key: 0xf00b40d },
    StationCapture { file: "Mass Haul-1.dwg", handle: "0x1044", dxf: "AECC_VALIGNMENT_MINOR_STATION_LABEL_GROUP", raw: "eaa12a0a84022f81082400000000000000000000000000000000a82a000005f021fffffe009114101aff001a0007f5800080000000000005940083580008000000000000494008340000800000000000049400040020000040820d00002063fc003e90407f580008000000000000594006bfc00680020d600020000000000001250020d0000200000000003018900010008000010208340000818ff000fa4101aff001a0007f580008000000000000594008358000800000000000049400834000080000000000406f400040020000040820d00002063fc003e90407f580008000000000000594006bfc00680020d600020000000000001250020d000020000000000381d500010008000010208340000818ff000fa4101aff001a0007f580008000000000000594008358000800000000000049400834000080000000000207c400040020000040820d00002063fc003e90406bfc0068001fd600020000000000001650020d600020000000000001250020d0000200000000000c20500010008000010208340000818ff000fa4101fd60002000000000000165001aff001a00083580008000000000000494008340000800000000005084400040020000040820d00002063fc003e90407f580008000000000000594006bfc00680020d600020000000000001250020d0000200000000001c21d00010008000010208340000818ff000fa4101fd60002000000000000165001aff001a0008358000800000000000049400834000080000000000908a400040020000040820d00002063fc003e90406bfc0068001fd600020000000000001650020d600020000000000001250020d0000200000000002c23500010008000010208340000818ff000fa4101aff001a0007f5800080000000000005940083580008000000000000494008340000800000000006890400040020000040820d00002063fc003e90406bfc0068001fd600020000000000001650020d600020000000000001250020d0000200000000003e24500010008000010208340000818ff000fa4101aff001a0007f5800080000000000005940083580008000000000000494008340000800000000008893400040020000040820d00002063fc003e90407f580008000000000000594006bfc00680020d600020000000000001250020d0000200000000000625500010008000010208340000818ff000fa4101fd60002000000000000165001aff001a0008358000800000000000049400834000080000000000a896400040020000040820d00002063fc003e90407f580008000000000000594006bfc00680020d600020000000000001250020d0000200000000000e26100010008000010208340000818ff000fa4101fd60002000000000000165001aff001a0008358000800000000000049400834000080000000000c899400040020000040820d00002063fc003e90100ad0003d45406a1555555555556d4fc555555555555c53ff4a82a000005f02000000000000092802f811", offset: 5, bits: 8777, labels: 17, stations: &[50.0, 150.0, 250.0, 350.0, 450.0, 550.0, 650.0, 750.0, 850.0, 950.0, 1050.0, 1150.0, 1250.0, 1350.0, 1450.0, 1550.0, 1650.0], anchor: (1, 0.0), run_bits: 127, settings_key: 0xf00b402 },
    StationCapture { file: "Mass Haul-1.dwg", handle: "0x1045", dxf: "AECC_VALIGNMENT_HAGEOMPOINT_LABEL_GROUP", raw: "eaa12a0a84022f81082400000000000000000000000000000000a82a000005f021fffffe009064101aff001a0007758000a1a340000404d0000207b580005010040120000041468d0000107b58000421d6000107758000818ff000fa4101aff001a0007758000a07b580005021a340000453d000040040120000041468d0000107b58000421d6000107758000818ff000fa4101aff001a000775800091a340000454d0000407b580005020040120000041468d0000107b58000421d6000107758000818ff000fa4101aff001a0007758000a07b580005041a340000453d000040040120000041468d0000107b58000421d6000107758000818ff000fa4101aff001a000775800091a340000454d0000407b580005040040120000041468d0000107b58000421d6000107758000818ff000fa4101aff001a000775800091a340000405d0000207b580005050040120000041468d0000107b58000421d6000107758000818ff000fa4040fb4000f51501a8555555555555b53f155555555555714ffc0034182040f54ca02a0a8000017c0886802020000010080000060200000200800000a0200000300800000e02000004008000012020000050080000160200000600800001a0200002f8112", offset: 5, bits: 3669, labels: 6, stations: &[], anchor: (1, 0.0), run_bits: 577, settings_key: 0xf00b40f },
    StationCapture { file: "Mass Haul-2.dwg", handle: "0x1043", dxf: "AECC_VALIGNMENT_STATION_LABEL_GROUP", raw: "eaa12a0a84022f81082400000000000000000000000000000000a82a000005f021fffffe0091140c22d600030106bfc0068001fd6000200000000000016500010008000010408340000822d6000308f58000c18ff000fa40c1fd60002000000000000165001aff001a0008340000800000000000059400040020000041020d0000208b58000c23d60003063fc003e90306bfc0068001fd600020000000000001650020d000020000000000001a500010008000010408340000822d6000308f58000c18ff000fa40c1fd60002000000000000165001aff001a000834000080000000000c072400040020000041020d0000208b58000c23d60003063fc003e90306bfc0068001fd600020000000000001650020d000020000000000001e500010008000010408340000822d6000308f58000c18ff000fa40c1aff001a0007f58000800000000000059400834000080000000000407f400040020000041020d0000208b58000c23d60003063fc003e90307f580008000000000000594006bfc00680020d0000200000000003020900010008000010408340000822d6000308f58000c18ff000fa40c1fd60002000000000000165001aff001a000834000080000000000e085400040020000041020d0000208b58000c23d60003063fc003e90307f580008000000000000594006bfc00680020d0000200000000000022500010008000010408340000822d6000308f58000c18ff000fa40c1aff001a0007f58000800000000000059400834000080000000000208c400040020000041020d0000208b58000c23d60003063fc003e90306bfc0068001fd600020000000000001650020d0000200000000001023d00010008000010408340000822d6000308f58000c18ff000fa40c1aff001a0007f580008000000000000594008340000800000000003091400040020000041020d0000208b58000c23d60003063fc003e90306bfc0068001fd600020000000000001650020d0000200000000003024900010008000010408340000822d6000308f58000c18ff000fa40c1fd60002000000000000165001aff001a0008340000800000000005094400040020000041020d0000208b58000c23d60003063fc003e90307f580008000000000000594006bfc00680020d0000200000000003825500010008000010408340000822d6000308f58000c18ff000fa40c1fd60002000000000000165001aff001a0008340000800000000007097400040020000041020d0000208b58000c23d60003063fc003e90307f580008000000000000594006bfc00680020d0000200000000000026500010008000010408340000822d6000308f58000c18ff000fa4040db4000f51501000000000000300fe8555555555555b53f155555555555714fe40034182040f54ca02a0a8000017c080000000000002ca00be044", offset: 5, bits: 8303, labels: 17, stations: &[100.0, 200.0, 300.0, 400.0, 500.0, 600.0, 700.0, 800.0, 900.0, 1000.0, 1100.0, 1200.0, 1300.0, 1400.0, 1500.0, 1600.0], anchor: (1, 0.125), run_bits: 191, settings_key: 0xf00b40d },
    StationCapture { file: "Mass Haul-2.dwg", handle: "0x1044", dxf: "AECC_VALIGNMENT_MINOR_STATION_LABEL_GROUP", raw: "eaa12a0a84022f81082400000000000000000000000000000000a82a000005f021fffffe009114101aff001a0007f5800080000000000005940083580008000000000000494008340000800000000000049400040020000040820d00002063fc003e90407f580008000000000000594006bfc00680020d600020000000000001250020d0000200000000003018900010008000010208340000818ff000fa4101aff001a0007f580008000000000000594008358000800000000000049400834000080000000000406f400040020000040820d00002063fc003e90407f580008000000000000594006bfc00680020d600020000000000001250020d000020000000000381d500010008000010208340000818ff000fa4101aff001a0007f580008000000000000594008358000800000000000049400834000080000000000207c400040020000040820d00002063fc003e90406bfc0068001fd600020000000000001650020d600020000000000001250020d0000200000000000c20500010008000010208340000818ff000fa4101fd60002000000000000165001aff001a00083580008000000000000494008340000800000000005084400040020000040820d00002063fc003e90407f580008000000000000594006bfc00680020d600020000000000001250020d0000200000000001c21d00010008000010208340000818ff000fa4101fd60002000000000000165001aff001a0008358000800000000000049400834000080000000000908a400040020000040820d00002063fc003e90406bfc0068001fd600020000000000001650020d600020000000000001250020d0000200000000002c23500010008000010208340000818ff000fa4101aff001a0007f5800080000000000005940083580008000000000000494008340000800000000006890400040020000040820d00002063fc003e90406bfc0068001fd600020000000000001650020d600020000000000001250020d0000200000000003e24500010008000010208340000818ff000fa4101aff001a0007f5800080000000000005940083580008000000000000494008340000800000000008893400040020000040820d00002063fc003e90407f580008000000000000594006bfc00680020d600020000000000001250020d0000200000000000625500010008000010208340000818ff000fa4101fd60002000000000000165001aff001a0008358000800000000000049400834000080000000000a896400040020000040820d00002063fc003e90407f580008000000000000594006bfc00680020d600020000000000001250020d0000200000000000e26100010008000010208340000818ff000fa4101fd60002000000000000165001aff001a0008358000800000000000049400834000080000000000c899400040020000040820d00002063fc003e90100ad0003d45406a1555555555556d4fc555555555555c53ff4a82a000005f02000000000000092802f811", offset: 5, bits: 8777, labels: 17, stations: &[50.0, 150.0, 250.0, 350.0, 450.0, 550.0, 650.0, 750.0, 850.0, 950.0, 1050.0, 1150.0, 1250.0, 1350.0, 1450.0, 1550.0, 1650.0], anchor: (1, 0.0), run_bits: 127, settings_key: 0xf00b402 },
    StationCapture { file: "Mass Haul-2.dwg", handle: "0x1045", dxf: "AECC_VALIGNMENT_HAGEOMPOINT_LABEL_GROUP", raw: "eaa12a0a84022f81082400000000000000000000000000000000a82a000005f021fffffe009064101aff001a0007758000a1a340000404d0000207b580005010040120000041468d0000107b58000421d6000107758000818ff000fa4101aff001a0007758000a07b580005021a340000453d000040040120000041468d0000107b58000421d6000107758000818ff000fa4101aff001a000775800091a340000454d0000407b580005020040120000041468d0000107b58000421d6000107758000818ff000fa4101aff001a0007758000a07b580005041a340000453d000040040120000041468d0000107b58000421d6000107758000818ff000fa4101aff001a000775800091a340000454d0000407b580005040040120000041468d0000107b58000421d6000107758000818ff000fa4101aff001a000775800091a340000405d0000207b580005050040120000041468d0000107b58000421d6000107758000818ff000fa4040fb4000f51501a8555555555555b53f155555555555714ffc0034182040f54ca02a0a8000017c0886802020000010080000060200000200800000a0200000300800000e02000004008000012020000050080000160200000600800001a0200002f8112", offset: 5, bits: 3669, labels: 6, stations: &[], anchor: (1, 0.0), run_bits: 577, settings_key: 0xf00b40f },
    StationCapture { file: "Pipe Networks-1B.dwg", handle: "0x79f", dxf: "AECC_VALIGNMENT_STATION_LABEL_GROUP", raw: "eaa12a0a84022f81082460007200f80064006c006a006e00f800a82a000005f021fffffe0092940c22d600030107f580008000000000000494006bfc006800010008000010408340000822d6000308f58000c1aff001aa40c1aff001a0007f580008000000000000494008340000a0040020000041020d0000208b58000c23d6000306bfc006a90307f580008000000000000494006bfc00680020d0000200000000000012500010008000010408340000822d6000308f58000c1aff001aa40c1aff001a0007f580008000000000000494008340000800000000000059400040020000041020d0000208b58000c23d6000306bfc006a90307f580008000000000000494006bfc00680020d0000200000000003018900010008000010408340000822d6000308f58000c1aff001aa40c1fd60002000000000000125001aff001a0008340000800000000000069400040020000041020d0000208b58000c23d6000306bfc006a90306bfc0068001fd600020000000000001250020d000020000000000101bd00010008000010408340000822d6000308f58000c1aff001aa40c1aff001a0007f58000800000000000049400834000080000000000c072400040020000041020d0000208b58000c23d6000306bfc006a90306bfc0068001fd600020000000000001250020d000020000000000381d500010008000010408340000822d6000308f58000c1aff001aa40c1fd60002000000000000125001aff001a0008340000800000000000079400040020000041020d0000208b58000c23d6000306bfc006a90307f580008000000000000494006bfc00680020d000020000000000081f100010008000010408340000822d6000308f58000c1aff001aa40c1fd60002000000000000125001aff001a000834000080000000000407f400040020000041020d0000208b58000c23d6000306bfc006a90307f580008000000000000494006bfc00680020d0000200000000000c20500010008000010408340000822d6000308f58000c1aff001aa40c1aff001a0007f58000800000000000049400834000080000000000c082400040020000041020d0000208b58000c23d6000306bfc006a90306bfc0068001fd600020000000000001250020d0000200000000001421100010008000010408340000822d6000308f58000c1aff001aa40c1aff001a0007f58000800000000000049400834000080000000000e085400040020000041020d0000208b58000c23d6000306bfc006a90306bfc0068001fd600020000000000001250020d0000200000000001c21d00010008000010408340000822d6000308f58000c1aff001aa40c1aff001a0007f580008000000000000494008340000800000000000089400040020000041020d0000208b58000c23d6000306bfc006a90306bfc0068001fd600020000000000001250020d0000200000000002422900010008000010408340000822d6000308f58000c1aff001aa40c1fd60002000000000000125001aff001a000834000080000000000208c400040020000041020d0000208b58000c23d6000306bfc006a90307f580008000000000000494006bfc00680020d0000200000000002c23500010008000010408340000822d6000308f58000c1aff001aa40c1fd60002000000000000125001aff001a000834000080000000000408f400040020000041020d0000208b58000c23d6000306bfc006a90307f580008000000000000494006bfc00680020d0000200000000001a24100010008000010408340000822d6000308f58000c1aff001aa40c1fd60002000000000000125001aff001a0008340000800000000003091400040020000041020d0000208b58000c23d6000306bfc006a90307f580008000000000000494006bfc00680020d0000200000000003e24500010008000010408340000822d6000308f58000c1aff001aa40c1fd60002000000000000125001aff001a000834000080000000000c092400040020000041020d0000208b58000c23d6000306bfc006a90307f580008000000000000494006bfc00680020d0000200000000002224d00010008000010408340000822d6000308f58000c1aff001aa40c1fd60002000000000000125001aff001a0008340000800000000005094400040020000041020d0000208b58000c23d6000306bfc006a90306bfc0068001fd600020000000000001250020d0000200000000000625500010008000010408340000822d6000308f58000c1aff001aa40c1aff001a0007f58000800000000000049400834000080000000000e095400040020000041020d0000208b58000c23d6000306bfc006a90306bfc0068001fd600020000000000001250020d0000200000000002a25900010008000010408340000822d6000308f58000c1aff001aa40c1aff001a0007f580008000000000000494008340000800000000007097400040020000041020d0000208b58000c23d6000306bfc006a90306bfc0068001fd600020000000000001250020d0000200000000000e26100010008000010408340000822d6000308f58000c1aff001aa40c1aff001a0007f580008000000000000494008340000800000000000099400040020000041020d0000208b58000c23d6000306bfc006a90306bfc0068001fd600020000000000001250020d0000200000000003226500010008000010408340000822d6000308f58000c1aff001aa40c1aff001a0007f58000800000000000049400834000080000000000909a400040020000041020d0000208b58000c23d6000306bfc006a90306bfc0068001fd600020000000000001250020d0000200000000001626d00010008000010408340000822d6000308f58000c1aff001aa40c1aff001a0007f58000800000000000049400834000080000000000209c400040020000041020d0000208b58000c23d6000306bfc006a90306bfc0068001fd600020000000000001250020d000021e8e50e542b1e7100010008000010408340000822d6000308f58000c1aff001aa40c1aff001a0007f58000800000000000049400834000080000000000e89c400040020000041020d0000208b58000c23d6000306bfc006a90306bfc0068001fd600020000000000001250020d0000200000000002c27500010008000010408340000822d6000308f58000c1aff001aa4040db4000f51501a8555555555555b53f155555555555714ff8e43114869e1bef7e763ad22ec0e84ea02a0a8000017c0800000000000024a00be044", offset: 5, bits: 18943, labels: 41, stations: &[0.0, 50.0, 100.0, 150.0, 200.0, 250.0, 300.0, 350.0, 400.0, 450.0, 500.0, 550.0, 600.0, 650.0, 700.0, 750.0, 800.0, 850.0, 900.0, 950.0, 1000.0, 1050.0, 1100.0, 1150.0, 1200.0, 1250.0, 1300.0, 1350.0, 1400.0, 1450.0, 1500.0, 1550.0, 1600.0, 1650.0, 1700.0, 1750.0, 1800.0, 1841.760335016616, 1850.0, 1900.0], anchor: (1, 0.0), run_bits: 255, settings_key: 0xf00b40d },
    StationCapture { file: "Pipe Networks-1C.dwg", handle: "0x79f", dxf: "AECC_VALIGNMENT_STATION_LABEL_GROUP", raw: "eaa12a0a84022f81082460007200f80064006c006a006e00f800a82a000005f021fffffe0092940c22d600030106bfc0068001fd6000200000000000012500010008000010408340000822d6000308f58000c1aff001aa40c1aff001a0007f580008000000000000494008340000a0040020000041020d0000208b58000c23d6000306bfc006a90306bfc0068001fd600020000000000001250020d0000200000000000012500010008000010408340000822d6000308f58000c1aff001aa40c1aff001a0007f580008000000000000494008340000800000000000059400040020000041020d0000208b58000c23d6000306bfc006a90306bfc0068001fd600020000000000001250020d0000200000000003018900010008000010408340000822d6000308f58000c1aff001aa40c1aff001a0007f580008000000000000494008340000800000000000069400040020000041020d0000208b58000c23d6000306bfc006a90306bfc0068001fd600020000000000001250020d000020000000000101bd00010008000010408340000822d6000308f58000c1aff001aa40c1aff001a0007f58000800000000000049400834000080000000000c072400040020000041020d0000208b58000c23d6000306bfc006a90306bfc0068001fd600020000000000001250020d000020000000000381d500010008000010408340000822d6000308f58000c1aff001aa40c1aff001a0007f580008000000000000494008340000800000000000079400040020000041020d0000208b58000c23d6000306bfc006a90306bfc0068001fd600020000000000001250020d000020000000000081f100010008000010408340000822d6000308f58000c1aff001aa40c1aff001a0007f58000800000000000049400834000080000000000407f400040020000041020d0000208b58000c23d6000306bfc006a90306bfc0068001fd600020000000000001250020d0000200000000000c20500010008000010408340000822d6000308f58000c1aff001aa40c1aff001a0007f58000800000000000049400834000080000000000c082400040020000041020d0000208b58000c23d6000306bfc006a90306bfc0068001fd600020000000000001250020d0000200000000001421100010008000010408340000822d6000308f58000c1aff001aa40c1aff001a0007f58000800000000000049400834000080000000000e085400040020000041020d0000208b58000c23d6000306bfc006a90306bfc0068001fd600020000000000001250020d0000200000000001c21d00010008000010408340000822d6000308f58000c1aff001aa40c1aff001a0007f580008000000000000494008340000800000000000089400040020000041020d0000208b58000c23d6000306bfc006a90306bfc0068001fd600020000000000001250020d0000200000000002422900010008000010408340000822d6000308f58000c1aff001aa40c1aff001a0007f58000800000000000049400834000080000000000208c400040020000041020d0000208b58000c23d6000306bfc006a90306bfc0068001fd600020000000000001250020d0000200000000002c23500010008000010408340000822d6000308f58000c1aff001aa40c1aff001a0007f58000800000000000049400834000080000000000408f400040020000041020d0000208b58000c23d6000306bfc006a90306bfc0068001fd600020000000000001250020d0000200000000001a24100010008000010408340000822d6000308f58000c1aff001aa40c1aff001a0007f580008000000000000494008340000800000000003091400040020000041020d0000208b58000c23d6000306bfc006a90306bfc0068001fd600020000000000001250020d0000200000000003e24500010008000010408340000822d6000308f58000c1aff001aa40c1aff001a0007f58000800000000000049400834000080000000000c092400040020000041020d0000208b58000c23d6000306bfc006a90306bfc0068001fd600020000000000001250020d0000200000000002224d00010008000010408340000822d6000308f58000c1aff001aa40c1aff001a0007f580008000000000000494008340000800000000005094400040020000041020d0000208b58000c23d6000306bfc006a90306bfc0068001fd600020000000000001250020d0000200000000000625500010008000010408340000822d6000308f58000c1aff001aa40c1aff001a0007f58000800000000000049400834000080000000000e095400040020000041020d0000208b58000c23d6000306bfc006a90306bfc0068001fd600020000000000001250020d0000200000000002a25900010008000010408340000822d6000308f58000c1aff001aa40c1aff001a0007f580008000000000000494008340000800000000007097400040020000041020d0000208b58000c23d6000306bfc006a90306bfc0068001fd600020000000000001250020d0000200000000000e26100010008000010408340000822d6000308f58000c1aff001aa40c1aff001a0007f580008000000000000494008340000800000000000099400040020000041020d0000208b58000c23d6000306bfc006a90306bfc0068001fd600020000000000001250020d0000200000000003226500010008000010408340000822d6000308f58000c1aff001aa40c1aff001a0007f58000800000000000049400834000080000000000909a400040020000041020d0000208b58000c23d6000306bfc006a90306bfc0068001fd600020000000000001250020d0000200000000001626d00010008000010408340000822d6000308f58000c1aff001aa40c1aff001a0007f58000800000000000049400834000080000000000209c400040020000041020d0000208b58000c23d6000306bfc006a90306bfc0068001fd600020000000000001250020d000021e8e50e542b1e7100010008000010408340000822d6000308f58000c1aff001aa40c1aff001a0007f58000800000000000049400834000080000000000e89c400040020000041020d0000208b58000c23d6000306bfc006a90306bfc0068001fd600020000000000001250020d0000200000000002c27500010008000010408340000822d6000308f58000c1aff001aa4040db4000f51501a8555555555555b53f155555555555714ff8e43114869e1bef7e763ad22ec0e84ea02a0a8000017c0800000000000024a00be044", offset: 5, bits: 18943, labels: 41, stations: &[0.0, 50.0, 100.0, 150.0, 200.0, 250.0, 300.0, 350.0, 400.0, 450.0, 500.0, 550.0, 600.0, 650.0, 700.0, 750.0, 800.0, 850.0, 900.0, 950.0, 1000.0, 1050.0, 1100.0, 1150.0, 1200.0, 1250.0, 1300.0, 1350.0, 1400.0, 1450.0, 1500.0, 1550.0, 1600.0, 1650.0, 1700.0, 1750.0, 1800.0, 1841.760335016616, 1850.0, 1900.0], anchor: (1, 0.0), run_bits: 255, settings_key: 0xf00b40d },
    StationCapture { file: "Pipe Networks-2.dwg", handle: "0x79f", dxf: "AECC_VALIGNMENT_STATION_LABEL_GROUP", raw: "eaa12a0a84022f81082460007200f80064006c006a006e00f800a82a000005f021fffffe0092940c22d600030106bfc0068001fd6000200000000000012500010008000010408340000822d6000308f58000c1aff001aa40c1aff001a0007f580008000000000000494008340000a0040020000041020d0000208b58000c23d6000306bfc006a90306bfc0068001fd600020000000000001250020d0000200000000000012500010008000010408340000822d6000308f58000c1aff001aa40c1aff001a0007f580008000000000000494008340000800000000000059400040020000041020d0000208b58000c23d6000306bfc006a90306bfc0068001fd600020000000000001250020d0000200000000003018900010008000010408340000822d6000308f58000c1aff001aa40c1aff001a0007f580008000000000000494008340000800000000000069400040020000041020d0000208b58000c23d6000306bfc006a90306bfc0068001fd600020000000000001250020d000020000000000101bd00010008000010408340000822d6000308f58000c1aff001aa40c1aff001a0007f58000800000000000049400834000080000000000c072400040020000041020d0000208b58000c23d6000306bfc006a90306bfc0068001fd600020000000000001250020d000020000000000381d500010008000010408340000822d6000308f58000c1aff001aa40c1aff001a0007f580008000000000000494008340000800000000000079400040020000041020d0000208b58000c23d6000306bfc006a90306bfc0068001fd600020000000000001250020d000020000000000081f100010008000010408340000822d6000308f58000c1aff001aa40c1aff001a0007f58000800000000000049400834000080000000000407f400040020000041020d0000208b58000c23d6000306bfc006a90306bfc0068001fd600020000000000001250020d0000200000000000c20500010008000010408340000822d6000308f58000c1aff001aa40c1aff001a0007f58000800000000000049400834000080000000000c082400040020000041020d0000208b58000c23d6000306bfc006a90306bfc0068001fd600020000000000001250020d0000200000000001421100010008000010408340000822d6000308f58000c1aff001aa40c1aff001a0007f58000800000000000049400834000080000000000e085400040020000041020d0000208b58000c23d6000306bfc006a90306bfc0068001fd600020000000000001250020d0000200000000001c21d00010008000010408340000822d6000308f58000c1aff001aa40c1aff001a0007f580008000000000000494008340000800000000000089400040020000041020d0000208b58000c23d6000306bfc006a90306bfc0068001fd600020000000000001250020d0000200000000002422900010008000010408340000822d6000308f58000c1aff001aa40c1aff001a0007f58000800000000000049400834000080000000000208c400040020000041020d0000208b58000c23d6000306bfc006a90306bfc0068001fd600020000000000001250020d0000200000000002c23500010008000010408340000822d6000308f58000c1aff001aa40c1aff001a0007f58000800000000000049400834000080000000000408f400040020000041020d0000208b58000c23d6000306bfc006a90306bfc0068001fd600020000000000001250020d0000200000000001a24100010008000010408340000822d6000308f58000c1aff001aa40c1aff001a0007f580008000000000000494008340000800000000003091400040020000041020d0000208b58000c23d6000306bfc006a90306bfc0068001fd600020000000000001250020d0000200000000003e24500010008000010408340000822d6000308f58000c1aff001aa40c1aff001a0007f58000800000000000049400834000080000000000c092400040020000041020d0000208b58000c23d6000306bfc006a90306bfc0068001fd600020000000000001250020d0000200000000002224d00010008000010408340000822d6000308f58000c1aff001aa40c1aff001a0007f580008000000000000494008340000800000000005094400040020000041020d0000208b58000c23d6000306bfc006a90306bfc0068001fd600020000000000001250020d0000200000000000625500010008000010408340000822d6000308f58000c1aff001aa40c1aff001a0007f58000800000000000049400834000080000000000e095400040020000041020d0000208b58000c23d6000306bfc006a90306bfc0068001fd600020000000000001250020d0000200000000002a25900010008000010408340000822d6000308f58000c1aff001aa40c1aff001a0007f580008000000000000494008340000800000000007097400040020000041020d0000208b58000c23d6000306bfc006a90306bfc0068001fd600020000000000001250020d0000200000000000e26100010008000010408340000822d6000308f58000c1aff001aa40c1aff001a0007f580008000000000000494008340000800000000000099400040020000041020d0000208b58000c23d6000306bfc006a90306bfc0068001fd600020000000000001250020d0000200000000003226500010008000010408340000822d6000308f58000c1aff001aa40c1aff001a0007f58000800000000000049400834000080000000000909a400040020000041020d0000208b58000c23d6000306bfc006a90306bfc0068001fd600020000000000001250020d0000200000000001626d00010008000010408340000822d6000308f58000c1aff001aa40c1aff001a0007f58000800000000000049400834000080000000000209c400040020000041020d0000208b58000c23d6000306bfc006a90306bfc0068001fd600020000000000001250020d000021e8e50e542b1e7100010008000010408340000822d6000308f58000c1aff001aa40c1aff001a0007f58000800000000000049400834000080000000000e89c400040020000041020d0000208b58000c23d6000306bfc006a90306bfc0068001fd600020000000000001250020d0000200000000002c27500010008000010408340000822d6000308f58000c1aff001aa4040db4000f51501a8555555555555b53f155555555555714ff8e43114869e1bef7e763ad22ec0e84ea02a0a8000017c0800000000000024a00be044", offset: 5, bits: 18943, labels: 41, stations: &[0.0, 50.0, 100.0, 150.0, 200.0, 250.0, 300.0, 350.0, 400.0, 450.0, 500.0, 550.0, 600.0, 650.0, 700.0, 750.0, 800.0, 850.0, 900.0, 950.0, 1000.0, 1050.0, 1100.0, 1150.0, 1200.0, 1250.0, 1300.0, 1350.0, 1400.0, 1450.0, 1500.0, 1550.0, 1600.0, 1650.0, 1700.0, 1750.0, 1800.0, 1841.760335016616, 1850.0, 1900.0], anchor: (1, 0.0), run_bits: 255, settings_key: 0xf00b40d },
    StationCapture { file: "Pipe Networks-2B.dwg", handle: "0x79f", dxf: "AECC_VALIGNMENT_STATION_LABEL_GROUP", raw: "eaa12a0a84022f81082460007200f80064006c006a006e00f800a82a000005f021fffffe0092940c22d600030107f580008000000000000494006bfc006800010008000010408340000822d6000308f58000c1aff001aa40c1aff001a0007f580008000000000000494008340000a0040020000041020d0000208b58000c23d6000306bfc006a90307f580008000000000000494006bfc00680020d0000200000000000012500010008000010408340000822d6000308f58000c1aff001aa40c1aff001a0007f580008000000000000494008340000800000000000059400040020000041020d0000208b58000c23d6000306bfc006a90307f580008000000000000494006bfc00680020d0000200000000003018900010008000010408340000822d6000308f58000c1aff001aa40c1fd60002000000000000125001aff001a0008340000800000000000069400040020000041020d0000208b58000c23d6000306bfc006a90306bfc0068001fd600020000000000001250020d000020000000000101bd00010008000010408340000822d6000308f58000c1aff001aa40c1aff001a0007f58000800000000000049400834000080000000000c072400040020000041020d0000208b58000c23d6000306bfc006a90306bfc0068001fd600020000000000001250020d000020000000000381d500010008000010408340000822d6000308f58000c1aff001aa40c1fd60002000000000000125001aff001a0008340000800000000000079400040020000041020d0000208b58000c23d6000306bfc006a90307f580008000000000000494006bfc00680020d000020000000000081f100010008000010408340000822d6000308f58000c1aff001aa40c1fd60002000000000000125001aff001a000834000080000000000407f400040020000041020d0000208b58000c23d6000306bfc006a90307f580008000000000000494006bfc00680020d0000200000000000c20500010008000010408340000822d6000308f58000c1aff001aa40c1aff001a0007f58000800000000000049400834000080000000000c082400040020000041020d0000208b58000c23d6000306bfc006a90306bfc0068001fd600020000000000001250020d0000200000000001421100010008000010408340000822d6000308f58000c1aff001aa40c1aff001a0007f58000800000000000049400834000080000000000e085400040020000041020d0000208b58000c23d6000306bfc006a90306bfc0068001fd600020000000000001250020d0000200000000001c21d00010008000010408340000822d6000308f58000c1aff001aa40c1aff001a0007f580008000000000000494008340000800000000000089400040020000041020d0000208b58000c23d6000306bfc006a90306bfc0068001fd600020000000000001250020d0000200000000002422900010008000010408340000822d6000308f58000c1aff001aa40c1fd60002000000000000125001aff001a000834000080000000000208c400040020000041020d0000208b58000c23d6000306bfc006a90307f580008000000000000494006bfc00680020d0000200000000002c23500010008000010408340000822d6000308f58000c1aff001aa40c1fd60002000000000000125001aff001a000834000080000000000408f400040020000041020d0000208b58000c23d6000306bfc006a90307f580008000000000000494006bfc00680020d0000200000000001a24100010008000010408340000822d6000308f58000c1aff001aa40c1fd60002000000000000125001aff001a0008340000800000000003091400040020000041020d0000208b58000c23d6000306bfc006a90307f580008000000000000494006bfc00680020d0000200000000003e24500010008000010408340000822d6000308f58000c1aff001aa40c1fd60002000000000000125001aff001a000834000080000000000c092400040020000041020d0000208b58000c23d6000306bfc006a90307f580008000000000000494006bfc00680020d0000200000000002224d00010008000010408340000822d6000308f58000c1aff001aa40c1fd60002000000000000125001aff001a0008340000800000000005094400040020000041020d0000208b58000c23d6000306bfc006a90306bfc0068001fd600020000000000001250020d0000200000000000625500010008000010408340000822d6000308f58000c1aff001aa40c1aff001a0007f58000800000000000049400834000080000000000e095400040020000041020d0000208b58000c23d6000306bfc006a90306bfc0068001fd600020000000000001250020d0000200000000002a25900010008000010408340000822d6000308f58000c1aff001aa40c1aff001a0007f580008000000000000494008340000800000000007097400040020000041020d0000208b58000c23d6000306bfc006a90306bfc0068001fd600020000000000001250020d0000200000000000e26100010008000010408340000822d6000308f58000c1aff001aa40c1aff001a0007f580008000000000000494008340000800000000000099400040020000041020d0000208b58000c23d6000306bfc006a90306bfc0068001fd600020000000000001250020d0000200000000003226500010008000010408340000822d6000308f58000c1aff001aa40c1aff001a0007f58000800000000000049400834000080000000000909a400040020000041020d0000208b58000c23d6000306bfc006a90306bfc0068001fd600020000000000001250020d0000200000000001626d00010008000010408340000822d6000308f58000c1aff001aa40c1aff001a0007f58000800000000000049400834000080000000000209c400040020000041020d0000208b58000c23d6000306bfc006a90306bfc0068001fd600020000000000001250020d000021e8e50e542b1e7100010008000010408340000822d6000308f58000c1aff001aa40c1aff001a0007f58000800000000000049400834000080000000000e89c400040020000041020d0000208b58000c23d6000306bfc006a90306bfc0068001fd600020000000000001250020d0000200000000002c27500010008000010408340000822d6000308f58000c1aff001aa4040db4000f51501a8555555555555b53f155555555555714ff8e43114869e1bef7e763ad22ec0e84ea02a0a8000017c0800000000000024a00be044", offset: 5, bits: 18943, labels: 41, stations: &[0.0, 50.0, 100.0, 150.0, 200.0, 250.0, 300.0, 350.0, 400.0, 450.0, 500.0, 550.0, 600.0, 650.0, 700.0, 750.0, 800.0, 850.0, 900.0, 950.0, 1000.0, 1050.0, 1100.0, 1150.0, 1200.0, 1250.0, 1300.0, 1350.0, 1400.0, 1450.0, 1500.0, 1550.0, 1600.0, 1650.0, 1700.0, 1750.0, 1800.0, 1841.760335016616, 1850.0, 1900.0], anchor: (1, 0.0), run_bits: 255, settings_key: 0xf00b40d },
    StationCapture { file: "Pipe Networks-3.dwg", handle: "0x79f", dxf: "AECC_VALIGNMENT_STATION_LABEL_GROUP", raw: "eaa12a0a84022f81082460007200f80064006c006a006e00f800a82a000005f021fffffe0092940c22d600030107f580008000000000000494006bfc006800010008000010408340000822d6000308f58000c1aff001aa40c1aff001a0007f580008000000000000494008340000a0040020000041020d0000208b58000c23d6000306bfc006a90307f580008000000000000494006bfc00680020d0000200000000000012500010008000010408340000822d6000308f58000c1aff001aa40c1aff001a0007f580008000000000000494008340000800000000000059400040020000041020d0000208b58000c23d6000306bfc006a90307f580008000000000000494006bfc00680020d0000200000000003018900010008000010408340000822d6000308f58000c1aff001aa40c1fd60002000000000000125001aff001a0008340000800000000000069400040020000041020d0000208b58000c23d6000306bfc006a90306bfc0068001fd600020000000000001250020d000020000000000101bd00010008000010408340000822d6000308f58000c1aff001aa40c1aff001a0007f58000800000000000049400834000080000000000c072400040020000041020d0000208b58000c23d6000306bfc006a90306bfc0068001fd600020000000000001250020d000020000000000381d500010008000010408340000822d6000308f58000c1aff001aa40c1fd60002000000000000125001aff001a0008340000800000000000079400040020000041020d0000208b58000c23d6000306bfc006a90307f580008000000000000494006bfc00680020d000020000000000081f100010008000010408340000822d6000308f58000c1aff001aa40c1fd60002000000000000125001aff001a000834000080000000000407f400040020000041020d0000208b58000c23d6000306bfc006a90307f580008000000000000494006bfc00680020d0000200000000000c20500010008000010408340000822d6000308f58000c1aff001aa40c1aff001a0007f58000800000000000049400834000080000000000c082400040020000041020d0000208b58000c23d6000306bfc006a90306bfc0068001fd600020000000000001250020d0000200000000001421100010008000010408340000822d6000308f58000c1aff001aa40c1aff001a0007f58000800000000000049400834000080000000000e085400040020000041020d0000208b58000c23d6000306bfc006a90306bfc0068001fd600020000000000001250020d0000200000000001c21d00010008000010408340000822d6000308f58000c1aff001aa40c1aff001a0007f580008000000000000494008340000800000000000089400040020000041020d0000208b58000c23d6000306bfc006a90306bfc0068001fd600020000000000001250020d0000200000000002422900010008000010408340000822d6000308f58000c1aff001aa40c1fd60002000000000000125001aff001a000834000080000000000208c400040020000041020d0000208b58000c23d6000306bfc006a90307f580008000000000000494006bfc00680020d0000200000000002c23500010008000010408340000822d6000308f58000c1aff001aa40c1fd60002000000000000125001aff001a000834000080000000000408f400040020000041020d0000208b58000c23d6000306bfc006a90307f580008000000000000494006bfc00680020d0000200000000001a24100010008000010408340000822d6000308f58000c1aff001aa40c1fd60002000000000000125001aff001a0008340000800000000003091400040020000041020d0000208b58000c23d6000306bfc006a90307f580008000000000000494006bfc00680020d0000200000000003e24500010008000010408340000822d6000308f58000c1aff001aa40c1fd60002000000000000125001aff001a000834000080000000000c092400040020000041020d0000208b58000c23d6000306bfc006a90307f580008000000000000494006bfc00680020d0000200000000002224d00010008000010408340000822d6000308f58000c1aff001aa40c1fd60002000000000000125001aff001a0008340000800000000005094400040020000041020d0000208b58000c23d6000306bfc006a90306bfc0068001fd600020000000000001250020d0000200000000000625500010008000010408340000822d6000308f58000c1aff001aa40c1aff001a0007f58000800000000000049400834000080000000000e095400040020000041020d0000208b58000c23d6000306bfc006a90306bfc0068001fd600020000000000001250020d0000200000000002a25900010008000010408340000822d6000308f58000c1aff001aa40c1aff001a0007f580008000000000000494008340000800000000007097400040020000041020d0000208b58000c23d6000306bfc006a90306bfc0068001fd600020000000000001250020d0000200000000000e26100010008000010408340000822d6000308f58000c1aff001aa40c1aff001a0007f580008000000000000494008340000800000000000099400040020000041020d0000208b58000c23d6000306bfc006a90306bfc0068001fd600020000000000001250020d0000200000000003226500010008000010408340000822d6000308f58000c1aff001aa40c1aff001a0007f58000800000000000049400834000080000000000909a400040020000041020d0000208b58000c23d6000306bfc006a90306bfc0068001fd600020000000000001250020d0000200000000001626d00010008000010408340000822d6000308f58000c1aff001aa40c1aff001a0007f58000800000000000049400834000080000000000209c400040020000041020d0000208b58000c23d6000306bfc006a90306bfc0068001fd600020000000000001250020d000021e8e50e542b1e7100010008000010408340000822d6000308f58000c1aff001aa40c1aff001a0007f58000800000000000049400834000080000000000e89c400040020000041020d0000208b58000c23d6000306bfc006a90306bfc0068001fd600020000000000001250020d0000200000000002c27500010008000010408340000822d6000308f58000c1aff001aa4040db4000f51501a8555555555555b53f155555555555714ff8e43114869e1bef7e763ad22ec0e84ea02a0a8000017c0800000000000024a00be044", offset: 5, bits: 18943, labels: 41, stations: &[0.0, 50.0, 100.0, 150.0, 200.0, 250.0, 300.0, 350.0, 400.0, 450.0, 500.0, 550.0, 600.0, 650.0, 700.0, 750.0, 800.0, 850.0, 900.0, 950.0, 1000.0, 1050.0, 1100.0, 1150.0, 1200.0, 1250.0, 1300.0, 1350.0, 1400.0, 1450.0, 1500.0, 1550.0, 1600.0, 1650.0, 1700.0, 1750.0, 1800.0, 1841.760335016616, 1850.0, 1900.0], anchor: (1, 0.0), run_bits: 255, settings_key: 0xf00b40d },
    StationCapture { file: "Pipe Networks-3B.dwg", handle: "0x79f", dxf: "AECC_VALIGNMENT_STATION_LABEL_GROUP", raw: "eaa12a0a84022f81082460007200f80064006c006a006e00f800a82a000005f021fffffe0092940c22d600030107f580008000000000000494006bfc006800010008000010408340000822d6000308f58000c1aff001aa40c1aff001a0007f580008000000000000494008340000a0040020000041020d0000208b58000c23d6000306bfc006a90307f580008000000000000494006bfc00680020d0000200000000000012500010008000010408340000822d6000308f58000c1aff001aa40c1aff001a0007f580008000000000000494008340000800000000000059400040020000041020d0000208b58000c23d6000306bfc006a90307f580008000000000000494006bfc00680020d0000200000000003018900010008000010408340000822d6000308f58000c1aff001aa40c1fd60002000000000000125001aff001a0008340000800000000000069400040020000041020d0000208b58000c23d6000306bfc006a90306bfc0068001fd600020000000000001250020d000020000000000101bd00010008000010408340000822d6000308f58000c1aff001aa40c1aff001a0007f58000800000000000049400834000080000000000c072400040020000041020d0000208b58000c23d6000306bfc006a90306bfc0068001fd600020000000000001250020d000020000000000381d500010008000010408340000822d6000308f58000c1aff001aa40c1fd60002000000000000125001aff001a0008340000800000000000079400040020000041020d0000208b58000c23d6000306bfc006a90307f580008000000000000494006bfc00680020d000020000000000081f100010008000010408340000822d6000308f58000c1aff001aa40c1fd60002000000000000125001aff001a000834000080000000000407f400040020000041020d0000208b58000c23d6000306bfc006a90307f580008000000000000494006bfc00680020d0000200000000000c20500010008000010408340000822d6000308f58000c1aff001aa40c1aff001a0007f58000800000000000049400834000080000000000c082400040020000041020d0000208b58000c23d6000306bfc006a90306bfc0068001fd600020000000000001250020d0000200000000001421100010008000010408340000822d6000308f58000c1aff001aa40c1aff001a0007f58000800000000000049400834000080000000000e085400040020000041020d0000208b58000c23d6000306bfc006a90306bfc0068001fd600020000000000001250020d0000200000000001c21d00010008000010408340000822d6000308f58000c1aff001aa40c1aff001a0007f580008000000000000494008340000800000000000089400040020000041020d0000208b58000c23d6000306bfc006a90306bfc0068001fd600020000000000001250020d0000200000000002422900010008000010408340000822d6000308f58000c1aff001aa40c1fd60002000000000000125001aff001a000834000080000000000208c400040020000041020d0000208b58000c23d6000306bfc006a90307f580008000000000000494006bfc00680020d0000200000000002c23500010008000010408340000822d6000308f58000c1aff001aa40c1fd60002000000000000125001aff001a000834000080000000000408f400040020000041020d0000208b58000c23d6000306bfc006a90307f580008000000000000494006bfc00680020d0000200000000001a24100010008000010408340000822d6000308f58000c1aff001aa40c1fd60002000000000000125001aff001a0008340000800000000003091400040020000041020d0000208b58000c23d6000306bfc006a90307f580008000000000000494006bfc00680020d0000200000000003e24500010008000010408340000822d6000308f58000c1aff001aa40c1fd60002000000000000125001aff001a000834000080000000000c092400040020000041020d0000208b58000c23d6000306bfc006a90307f580008000000000000494006bfc00680020d0000200000000002224d00010008000010408340000822d6000308f58000c1aff001aa40c1fd60002000000000000125001aff001a0008340000800000000005094400040020000041020d0000208b58000c23d6000306bfc006a90306bfc0068001fd600020000000000001250020d0000200000000000625500010008000010408340000822d6000308f58000c1aff001aa40c1aff001a0007f58000800000000000049400834000080000000000e095400040020000041020d0000208b58000c23d6000306bfc006a90306bfc0068001fd600020000000000001250020d0000200000000002a25900010008000010408340000822d6000308f58000c1aff001aa40c1aff001a0007f580008000000000000494008340000800000000007097400040020000041020d0000208b58000c23d6000306bfc006a90306bfc0068001fd600020000000000001250020d0000200000000000e26100010008000010408340000822d6000308f58000c1aff001aa40c1aff001a0007f580008000000000000494008340000800000000000099400040020000041020d0000208b58000c23d6000306bfc006a90306bfc0068001fd600020000000000001250020d0000200000000003226500010008000010408340000822d6000308f58000c1aff001aa40c1aff001a0007f58000800000000000049400834000080000000000909a400040020000041020d0000208b58000c23d6000306bfc006a90306bfc0068001fd600020000000000001250020d0000200000000001626d00010008000010408340000822d6000308f58000c1aff001aa40c1aff001a0007f58000800000000000049400834000080000000000209c400040020000041020d0000208b58000c23d6000306bfc006a90306bfc0068001fd600020000000000001250020d000021e8e50e542b1e7100010008000010408340000822d6000308f58000c1aff001aa40c1aff001a0007f58000800000000000049400834000080000000000e89c400040020000041020d0000208b58000c23d6000306bfc006a90306bfc0068001fd600020000000000001250020d0000200000000002c27500010008000010408340000822d6000308f58000c1aff001aa4040db4000f51501a8555555555555b53f155555555555714ff8e43114869e1bef7e763ad22ec0e84ea02a0a8000017c0800000000000024a00be044", offset: 5, bits: 18943, labels: 41, stations: &[0.0, 50.0, 100.0, 150.0, 200.0, 250.0, 300.0, 350.0, 400.0, 450.0, 500.0, 550.0, 600.0, 650.0, 700.0, 750.0, 800.0, 850.0, 900.0, 950.0, 1000.0, 1050.0, 1100.0, 1150.0, 1200.0, 1250.0, 1300.0, 1350.0, 1400.0, 1450.0, 1500.0, 1550.0, 1600.0, 1650.0, 1700.0, 1750.0, 1800.0, 1841.760335016616, 1850.0, 1900.0], anchor: (1, 0.0), run_bits: 255, settings_key: 0xf00b40d },
    StationCapture { file: "Pipe Networks-3C.dwg", handle: "0x79f", dxf: "AECC_VALIGNMENT_STATION_LABEL_GROUP", raw: "eaa12a0a84022f81082460007200f80064006c006a006e00f800a82a000005f021fffffe0092940c22d600030107f580008000000000000494006bfc006800010008000010408340000822d6000308f58000c1aff001aa40c1aff001a0007f580008000000000000494008340000a0040020000041020d0000208b58000c23d6000306bfc006a90307f580008000000000000494006bfc00680020d0000200000000000012500010008000010408340000822d6000308f58000c1aff001aa40c1aff001a0007f580008000000000000494008340000800000000000059400040020000041020d0000208b58000c23d6000306bfc006a90307f580008000000000000494006bfc00680020d0000200000000003018900010008000010408340000822d6000308f58000c1aff001aa40c1fd60002000000000000125001aff001a0008340000800000000000069400040020000041020d0000208b58000c23d6000306bfc006a90306bfc0068001fd600020000000000001250020d000020000000000101bd00010008000010408340000822d6000308f58000c1aff001aa40c1aff001a0007f58000800000000000049400834000080000000000c072400040020000041020d0000208b58000c23d6000306bfc006a90306bfc0068001fd600020000000000001250020d000020000000000381d500010008000010408340000822d6000308f58000c1aff001aa40c1fd60002000000000000125001aff001a0008340000800000000000079400040020000041020d0000208b58000c23d6000306bfc006a90307f580008000000000000494006bfc00680020d000020000000000081f100010008000010408340000822d6000308f58000c1aff001aa40c1fd60002000000000000125001aff001a000834000080000000000407f400040020000041020d0000208b58000c23d6000306bfc006a90307f580008000000000000494006bfc00680020d0000200000000000c20500010008000010408340000822d6000308f58000c1aff001aa40c1aff001a0007f58000800000000000049400834000080000000000c082400040020000041020d0000208b58000c23d6000306bfc006a90306bfc0068001fd600020000000000001250020d0000200000000001421100010008000010408340000822d6000308f58000c1aff001aa40c1aff001a0007f58000800000000000049400834000080000000000e085400040020000041020d0000208b58000c23d6000306bfc006a90306bfc0068001fd600020000000000001250020d0000200000000001c21d00010008000010408340000822d6000308f58000c1aff001aa40c1aff001a0007f580008000000000000494008340000800000000000089400040020000041020d0000208b58000c23d6000306bfc006a90306bfc0068001fd600020000000000001250020d0000200000000002422900010008000010408340000822d6000308f58000c1aff001aa40c1fd60002000000000000125001aff001a000834000080000000000208c400040020000041020d0000208b58000c23d6000306bfc006a90307f580008000000000000494006bfc00680020d0000200000000002c23500010008000010408340000822d6000308f58000c1aff001aa40c1fd60002000000000000125001aff001a000834000080000000000408f400040020000041020d0000208b58000c23d6000306bfc006a90307f580008000000000000494006bfc00680020d0000200000000001a24100010008000010408340000822d6000308f58000c1aff001aa40c1fd60002000000000000125001aff001a0008340000800000000003091400040020000041020d0000208b58000c23d6000306bfc006a90307f580008000000000000494006bfc00680020d0000200000000003e24500010008000010408340000822d6000308f58000c1aff001aa40c1fd60002000000000000125001aff001a000834000080000000000c092400040020000041020d0000208b58000c23d6000306bfc006a90307f580008000000000000494006bfc00680020d0000200000000002224d00010008000010408340000822d6000308f58000c1aff001aa40c1fd60002000000000000125001aff001a0008340000800000000005094400040020000041020d0000208b58000c23d6000306bfc006a90306bfc0068001fd600020000000000001250020d0000200000000000625500010008000010408340000822d6000308f58000c1aff001aa40c1aff001a0007f58000800000000000049400834000080000000000e095400040020000041020d0000208b58000c23d6000306bfc006a90306bfc0068001fd600020000000000001250020d0000200000000002a25900010008000010408340000822d6000308f58000c1aff001aa40c1aff001a0007f580008000000000000494008340000800000000007097400040020000041020d0000208b58000c23d6000306bfc006a90306bfc0068001fd600020000000000001250020d0000200000000000e26100010008000010408340000822d6000308f58000c1aff001aa40c1aff001a0007f580008000000000000494008340000800000000000099400040020000041020d0000208b58000c23d6000306bfc006a90306bfc0068001fd600020000000000001250020d0000200000000003226500010008000010408340000822d6000308f58000c1aff001aa40c1aff001a0007f58000800000000000049400834000080000000000909a400040020000041020d0000208b58000c23d6000306bfc006a90306bfc0068001fd600020000000000001250020d0000200000000001626d00010008000010408340000822d6000308f58000c1aff001aa40c1aff001a0007f58000800000000000049400834000080000000000209c400040020000041020d0000208b58000c23d6000306bfc006a90306bfc0068001fd600020000000000001250020d000021e8e50e542b1e7100010008000010408340000822d6000308f58000c1aff001aa40c1aff001a0007f58000800000000000049400834000080000000000e89c400040020000041020d0000208b58000c23d6000306bfc006a90306bfc0068001fd600020000000000001250020d0000200000000002c27500010008000010408340000822d6000308f58000c1aff001aa4040db4000f51501a8555555555555b53f155555555555714ff8e43114869e1bef7e763ad22ec0e84ea02a0a8000017c0800000000000024a00be044", offset: 5, bits: 18943, labels: 41, stations: &[0.0, 50.0, 100.0, 150.0, 200.0, 250.0, 300.0, 350.0, 400.0, 450.0, 500.0, 550.0, 600.0, 650.0, 700.0, 750.0, 800.0, 850.0, 900.0, 950.0, 1000.0, 1050.0, 1100.0, 1150.0, 1200.0, 1250.0, 1300.0, 1350.0, 1400.0, 1450.0, 1500.0, 1550.0, 1600.0, 1650.0, 1700.0, 1750.0, 1800.0, 1841.760335016616, 1850.0, 1900.0], anchor: (1, 0.0), run_bits: 255, settings_key: 0xf00b40d },
    StationCapture { file: "Profile-3A.dwg", handle: "0x1df0", dxf: "AECC_VALIGNMENT_HAGEOMPOINT_LABEL_GROUP", raw: "eaa12a0a84022f810824e600a800de00de00d800a800d200e000a82a000005f021fffffe009064101aff001a0007758000a1a340000404d0000207b580005010040120000041468d0000107b58000421d600010775800081aff001aa4101aff001a0007758000a07b580005021a340000453d000040040120000041468d0000107b58000421d600010775800081aff001aa4101aff001a000775800091a340000454d0000407b580005020040120000041468d0000107b58000421d600010775800081aff001aa4101aff001a0007758000a07b580005041a340000453d000040040120000041468d0000107b58000421d600010775800081aff001aa4101aff001a000775800091a340000454d0000407b580005040040120000041468d0000107b58000421d600010775800081aff001aa4101aff001a000775800091a340000405d0000207b580005050040120000041468d0000107b58000421d600010775800081aff001aa4040fb4000f51501000000000000300fe8555555555555b53f155555555555714ffd2a0a8000017c0886802020000010080000060200000200800000a0200000300800000e02000004008000012020000050080000160200000600800001a0200002f8112", offset: 5, bits: 3669, labels: 6, stations: &[], anchor: (1, 0.125), run_bits: 513, settings_key: 0xf00b40f },
    StationCapture { file: "Profile-3A.dwg", handle: "0x1df3", dxf: "AECC_VALIGNMENT_HAGEOMPOINT_LABEL_GROUP", raw: "eaa12a0a84022f8108240000000000000000f8baa2b8514a605aa82a000005f021fffffe009064101aff001a0007758000a1a340000404d0000207b580005010040120000041468d0000107b58000421d600010775800081aff001aa4101aff001a0007758000a07b580005021a340000453d000040040120000041468d0000107b58000421d600010775800081aff001aa4101aff001a000775800091a340000454d0000407b580005020040120000041468d0000107b58000421d600010775800081aff001aa4101aff001a0007758000a07b580005041a340000453d000040040120000041468d0000107b58000421d600010775800081aff001aa4101aff001a000775800091a340000454d0000407b580005040040120000041468d0000107b58000421d600010775800081aff001aa4101aff001a000775800091a340000405d0000207b580005050040120000041468d0000107b58000421d600010775800081aff001aa4040fb4000f51501000000000000300fe8555555555555b53f155555555555714ffd2a0a8000017c0886802020000010080000060200000200800000a0200000300800000e02000004008000012020000050080000160200000600800001a0200002f8112", offset: 5, bits: 3669, labels: 6, stations: &[], anchor: (1, 0.125), run_bits: 513, settings_key: 0xf00b40f },
    StationCapture { file: "Profile-3B.dwg", handle: "0x1df0", dxf: "AECC_VALIGNMENT_HAGEOMPOINT_LABEL_GROUP", raw: "eaa12a0a84022f810824e600a800de00de00d800a800d200e000a82a000005f021fffffe009064101aff001a0007758000a1a340000404d0000207b580005010040120000041468d0000107b58000421d600010775800081aff001aa4101aff001a0007758000a07b580005021a340000453d000040040120000041468d0000107b58000421d600010775800081aff001aa4101aff001a000775800091a340000454d0000407b580005020040120000041468d0000107b58000421d600010775800081aff001aa4101aff001a0007758000a07b580005041a340000453d000040040120000041468d0000107b58000421d600010775800081aff001aa4101aff001a000775800091a340000454d0000407b580005040040120000041468d0000107b58000421d600010775800081aff001aa4101aff001a000775800091a340000405d0000207b580005050040120000041468d0000107b58000421d600010775800081aff001aa4040fb4000f51501000000000000300fe8555555555555b53f155555555555714ffd2a0a8000017c0886802020000010080000060200000200800000a0200000300800000e02000004008000012020000050080000160200000600800001a0200002f8112", offset: 5, bits: 3669, labels: 6, stations: &[], anchor: (1, 0.125), run_bits: 513, settings_key: 0xf00b40f },
    StationCapture { file: "Profile-3B.dwg", handle: "0x1df3", dxf: "AECC_VALIGNMENT_HAGEOMPOINT_LABEL_GROUP", raw: "eaa12a0a84022f8108240000000000000000f8baa2b8514a605aa82a000005f021fffffe009064101aff001a0007758000a1a340000404d0000207b580005010040120000041468d0000107b58000421d600010775800081aff001aa4101aff001a0007758000a07b580005021a340000453d000040040120000041468d0000107b58000421d600010775800081aff001aa4101aff001a000775800091a340000454d0000407b580005020040120000041468d0000107b58000421d600010775800081aff001aa4101aff001a0007758000a07b580005041a340000453d000040040120000041468d0000107b58000421d600010775800081aff001aa4101aff001a000775800091a340000454d0000407b580005040040120000041468d0000107b58000421d600010775800081aff001aa4101aff001a000775800091a340000405d0000207b580005050040120000041468d0000107b58000421d600010775800081aff001aa4040fb4000f51501000000000000300fe8555555555555b53f155555555555714ffd2a0a8000017c0886802020000010080000060200000200800000a0200000300800000e02000004008000012020000050080000160200000600800001a0200002f8112", offset: 5, bits: 3669, labels: 6, stations: &[], anchor: (1, 0.125), run_bits: 513, settings_key: 0xf00b40f },
    StationCapture { file: "Profile-5A.dwg", handle: "0x1df0", dxf: "AECC_VALIGNMENT_HAGEOMPOINT_LABEL_GROUP", raw: "eaa12a0a84022f810824e600a800de00de00d800a800d200e000a82a000005f021fffffe009064101aff001a0007758000a1a340000404d0000207b580005010040120000041468d0000107b58000421d600010775800081aff001aa4101aff001a0007758000a07b580005021a340000453d000040040120000041468d0000107b58000421d600010775800081aff001aa4101aff001a000775800091a340000454d0000407b580005020040120000041468d0000107b58000421d600010775800081aff001aa4101aff001a0007758000a07b580005041a340000453d000040040120000041468d0000107b58000421d600010775800081aff001aa4101aff001a000775800091a340000454d0000407b580005040040120000041468d0000107b58000421d600010775800081aff001aa4101aff001a000775800091a340000405d0000207b580005050040120000041468d0000107b58000421d600010775800081aff001aa4040fb4000f51501000000000000300fe8555555555555b53f155555555555714ffd2a0a8000017c0886802020000010080000060200000200800000a0200000300800000e02000004008000012020000050080000160200000600800001a0200002f8112", offset: 5, bits: 3669, labels: 6, stations: &[], anchor: (1, 0.125), run_bits: 513, settings_key: 0xf00b40f },
    StationCapture { file: "Profile-5A.dwg", handle: "0x1df3", dxf: "AECC_VALIGNMENT_HAGEOMPOINT_LABEL_GROUP", raw: "eaa12a0a84022f8108240000000000000000f8baa2b8514a605aa82a000005f021fffffe009064101aff001a0007758000a1a340000404d0000207b580005010040120000041468d0000107b58000421d600010775800081aff001aa4101aff001a0007758000a07b580005021a340000453d000040040120000041468d0000107b58000421d600010775800081aff001aa4101aff001a000775800091a340000454d0000407b580005020040120000041468d0000107b58000421d600010775800081aff001aa4101aff001a0007758000a07b580005041a340000453d000040040120000041468d0000107b58000421d600010775800081aff001aa4101aff001a000775800091a340000454d0000407b580005040040120000041468d0000107b58000421d600010775800081aff001aa4101aff001a000775800091a340000405d0000207b580005050040120000041468d0000107b58000421d600010775800081aff001aa4040fb4000f51501000000000000300fe8555555555555b53f155555555555714ffd2a0a8000017c0886802020000010080000060200000200800000a0200000300800000e02000004008000012020000050080000160200000600800001a0200002f8112", offset: 5, bits: 3669, labels: 6, stations: &[], anchor: (1, 0.125), run_bits: 513, settings_key: 0xf00b40f },
    StationCapture { file: "Profile-5B.dwg", handle: "0x1df0", dxf: "AECC_VALIGNMENT_HAGEOMPOINT_LABEL_GROUP", raw: "eaa12a0a84022f810824e600a800de00de00d800a800d200e000a82a000005f021fffffe009064101aff001a0007758000a1a340000404d0000207b580005010040120000041468d0000107b58000421d600010775800081aff001aa4101aff001a0007758000a07b580005021a340000453d000040040120000041468d0000107b58000421d600010775800081aff001aa4101aff001a000775800091a340000454d0000407b580005020040120000041468d0000107b58000421d600010775800081aff001aa4101aff001a0007758000a07b580005041a340000453d000040040120000041468d0000107b58000421d600010775800081aff001aa4101aff001a000775800091a340000454d0000407b580005040040120000041468d0000107b58000421d600010775800081aff001aa4101aff001a000775800091a340000405d0000207b580005050040120000041468d0000107b58000421d600010775800081aff001aa4040fb4000f51501000000000000300fe8555555555555b53f155555555555714ffd2a0a8000017c0886802020000010080000060200000200800000a0200000300800000e02000004008000012020000050080000160200000600800001a0200002f8112", offset: 5, bits: 3669, labels: 6, stations: &[], anchor: (1, 0.125), run_bits: 513, settings_key: 0xf00b40f },
    StationCapture { file: "Profile-5B.dwg", handle: "0x1df3", dxf: "AECC_VALIGNMENT_HAGEOMPOINT_LABEL_GROUP", raw: "eaa12a0a84022f8108240000000000000000f8baa2b8514a605aa82a000005f021fffffe009064101aff001a0007758000a1a340000404d0000207b580005010040120000041468d0000107b58000421d600010775800081aff001aa4101aff001a0007758000a07b580005021a340000453d000040040120000041468d0000107b58000421d600010775800081aff001aa4101aff001a000775800091a340000454d0000407b580005020040120000041468d0000107b58000421d600010775800081aff001aa4101aff001a0007758000a07b580005041a340000453d000040040120000041468d0000107b58000421d600010775800081aff001aa4101aff001a000775800091a340000454d0000407b580005040040120000041468d0000107b58000421d600010775800081aff001aa4101aff001a000775800091a340000405d0000207b580005050040120000041468d0000107b58000421d600010775800081aff001aa4040fb4000f51501000000000000300fe8555555555555b53f155555555555714ffd2a0a8000017c0886802020000010080000060200000200800000a0200000300800000e02000004008000012020000050080000160200000600800001a0200002f8112", offset: 5, bits: 3669, labels: 6, stations: &[], anchor: (1, 0.125), run_bits: 513, settings_key: 0xf00b40f },
    StationCapture { file: "Profile-5B.dwg", handle: "0x1e53", dxf: "AECC_VALIGNMENT_HAGEOMPOINT_LABEL_GROUP", raw: "eaa12a0a84022f8108240400000121fd702c000000000180a480a82a000005f021fffffe009064101aff001a0007758000a1a340000404d0000207b580005010040120000041468d0000107b58000421d600010775800081aff001aa4101aff001a0007758000a07b580005021a340000453d000040040120000041468d0000107b58000421d600010775800081aff001aa4101aff001a000775800091a340000454d0000407b580005020040120000041468d0000107b58000421d600010775800081aff001aa4101aff001a0007758000a07b580005041a340000453d000040040120000041468d0000107b58000421d600010775800081aff001aa4101aff001a000775800091a340000454d0000407b580005040040120000041468d0000107b58000421d600010775800081aff001aa4101aff001a000775800091a340000405d0000207b580005050040120000041468d0000107b58000421d600010775800081aff001aa4040fb4000f51501000000000000300fe8555555555555b53f155555555555714ffd2a0a8000017c0886802020000010080000060200000200800000a0200000300800000e02000004008000012020000050080000160200000600800001a0200002f8112", offset: 5, bits: 3669, labels: 6, stations: &[], anchor: (1, 0.125), run_bits: 513, settings_key: 0xf00b40f },
    StationCapture { file: "Profile-5B.dwg", handle: "0x1e56", dxf: "AECC_VALIGNMENT_HAGEOMPOINT_LABEL_GROUP", raw: "eaa12a0a84022f81082400000000000000000000000000000000a82a000005f021fffffe009064101aff001a0007758000a1a340000404d0000207b580005010040120000041468d0000107b58000421d600010775800081aff001aa4101aff001a0007758000a07b580005021a340000453d000040040120000041468d0000107b58000421d600010775800081aff001aa4101aff001a000775800091a340000454d0000407b580005020040120000041468d0000107b58000421d600010775800081aff001aa4101aff001a0007758000a07b580005041a340000453d000040040120000041468d0000107b58000421d600010775800081aff001aa4101aff001a000775800091a340000454d0000407b580005040040120000041468d0000107b58000421d600010775800081aff001aa4101aff001a000775800091a340000405d0000207b580005050040120000041468d0000107b58000421d600010775800081aff001aa4040fb4000f51501000000000000300fe8555555555555b53f155555555555714ffd2a0a8000017c0886802020000010080000060200000200800000a0200000300800000e02000004008000012020000050080000160200000600800001a0200002f8112", offset: 5, bits: 3669, labels: 6, stations: &[], anchor: (1, 0.125), run_bits: 513, settings_key: 0xf00b40f },
    StationCapture { file: "Profile-5B.dwg", handle: "0x1e59", dxf: "AECC_VALIGNMENT_HAGEOMPOINT_LABEL_GROUP", raw: "eaa12a0a84022f81082400000001c004a81a0000000000000000a82a000005f021fffffe009064101aff001a0007758000a1a340000404d0000207b580005010040120000041468d0000107b58000421d600010775800081aff001aa4101aff001a0007758000a07b580005021a340000453d000040040120000041468d0000107b58000421d600010775800081aff001aa4101aff001a000775800091a340000454d0000407b580005020040120000041468d0000107b58000421d600010775800081aff001aa4101aff001a0007758000a07b580005041a340000453d000040040120000041468d0000107b58000421d600010775800081aff001aa4101aff001a000775800091a340000454d0000407b580005040040120000041468d0000107b58000421d600010775800081aff001aa4101aff001a000775800091a340000405d0000207b580005050040120000041468d0000107b58000421d600010775800081aff001aa4040fb4000f51501000000000000300fe8555555555555b53f155555555555714ffd2a0a8000017c0886802020000010080000060200000200800000a0200000300800000e02000004008000012020000050080000160200000600800001a0200002f8112", offset: 5, bits: 3669, labels: 6, stations: &[], anchor: (1, 0.125), run_bits: 513, settings_key: 0xf00b40f },
    StationCapture { file: "Profile-5B.dwg", handle: "0x1e5c", dxf: "AECC_VALIGNMENT_HAGEOMPOINT_LABEL_GROUP", raw: "eaa12a0a84022f8108240000000000000000000000014012a81aa82a000005f021fffffe009064101aff001a0007758000a1a340000404d0000207b580005010040120000041468d0000107b58000421d600010775800081aff001aa4101aff001a0007758000a07b580005021a340000453d000040040120000041468d0000107b58000421d600010775800081aff001aa4101aff001a000775800091a340000454d0000407b580005020040120000041468d0000107b58000421d600010775800081aff001aa4101aff001a0007758000a07b580005041a340000453d000040040120000041468d0000107b58000421d600010775800081aff001aa4101aff001a000775800091a340000454d0000407b580005040040120000041468d0000107b58000421d600010775800081aff001aa4101aff001a000775800091a340000405d0000207b580005050040120000041468d0000107b58000421d600010775800081aff001aa4040fb4000f51501000000000000300fe8555555555555b53f155555555555714ffd2a0a8000017c0886802020000010080000060200000200800000a0200000300800000e02000004008000012020000050080000160200000600800001a0200002f8112", offset: 5, bits: 3669, labels: 6, stations: &[], anchor: (1, 0.125), run_bits: 513, settings_key: 0xf00b40f },
    StationCapture { file: "Profile-5B.dwg", handle: "0x1e5f", dxf: "AECC_VALIGNMENT_HAGEOMPOINT_LABEL_GROUP", raw: "eaa12a0a84022f810824c1b23c9050f6d47435503a90cc6cd474a82a000005f021fffffe009064101aff001a0007758000a1a340000404d0000207b580005010040120000041468d0000107b58000421d600010775800081aff001aa4101aff001a0007758000a07b580005021a340000453d000040040120000041468d0000107b58000421d600010775800081aff001aa4101aff001a000775800091a340000454d0000407b580005020040120000041468d0000107b58000421d600010775800081aff001aa4101aff001a0007758000a07b580005041a340000453d000040040120000041468d0000107b58000421d600010775800081aff001aa4101aff001a000775800091a340000454d0000407b580005040040120000041468d0000107b58000421d600010775800081aff001aa4101aff001a000775800091a340000405d0000207b580005050040120000041468d0000107b58000421d600010775800081aff001aa4040fb4000f51501000000000000300fe8555555555555b53f155555555555714ffd2a0a8000017c0886802020000010080000060200000200800000a0200000300800000e02000004008000012020000050080000160200000600800001a0200002f8112", offset: 5, bits: 3669, labels: 6, stations: &[], anchor: (1, 0.125), run_bits: 513, settings_key: 0xf00b40f },
    StationCapture { file: "Profile-5D.dwg", handle: "0x1df0", dxf: "AECC_VALIGNMENT_HAGEOMPOINT_LABEL_GROUP", raw: "eaa12a0a84022f810824e600a800de00de00d800a800d200e000a82a000005f021fffffe009064101aff001a0007758000a1a340000404d0000207b580005010040120000041468d0000107b58000421d600010775800081aff001aa4101aff001a0007758000a07b580005021a340000453d000040040120000041468d0000107b58000421d600010775800081aff001aa4101aff001a000775800091a340000454d0000407b580005020040120000041468d0000107b58000421d600010775800081aff001aa4101aff001a0007758000a07b580005041a340000453d000040040120000041468d0000107b58000421d600010775800081aff001aa4101aff001a000775800091a340000454d0000407b580005040040120000041468d0000107b58000421d600010775800081aff001aa4101aff001a000775800091a340000405d0000207b580005050040120000041468d0000107b58000421d600010775800081aff001aa4040fb4000f51501000000000000300fe8555555555555b53f155555555555714ffd2a0a8000017c0886802020000010080000060200000200800000a0200000300800000e02000004008000012020000050080000160200000600800001a0200002f8112", offset: 5, bits: 3669, labels: 6, stations: &[], anchor: (1, 0.125), run_bits: 513, settings_key: 0xf00b40f },
    StationCapture { file: "Profile-5D.dwg", handle: "0x1df3", dxf: "AECC_VALIGNMENT_HAGEOMPOINT_LABEL_GROUP", raw: "eaa12a0a84022f8108240000000000000000f8baa2b8514a605aa82a000005f021fffffe009064101aff001a0007758000a1a340000404d0000207b580005010040120000041468d0000107b58000421d600010775800081aff001aa4101aff001a0007758000a07b580005021a340000453d000040040120000041468d0000107b58000421d600010775800081aff001aa4101aff001a000775800091a340000454d0000407b580005020040120000041468d0000107b58000421d600010775800081aff001aa4101aff001a0007758000a07b580005041a340000453d000040040120000041468d0000107b58000421d600010775800081aff001aa4101aff001a000775800091a340000454d0000407b580005040040120000041468d0000107b58000421d600010775800081aff001aa4101aff001a000775800091a340000405d0000207b580005050040120000041468d0000107b58000421d600010775800081aff001aa4040fb4000f51501000000000000300fe8555555555555b53f155555555555714ffd2a0a8000017c0886802020000010080000060200000200800000a0200000300800000e02000004008000012020000050080000160200000600800001a0200002f8112", offset: 5, bits: 3669, labels: 6, stations: &[], anchor: (1, 0.125), run_bits: 513, settings_key: 0xf00b40f },
    StationCapture { file: "Profile-5D.dwg", handle: "0x1e53", dxf: "AECC_VALIGNMENT_HAGEOMPOINT_LABEL_GROUP", raw: "eaa12a0a84022f8108240400000121fd702c000000000180a480a82a000005f021fffffe009064101aff001a0007758000a1a340000404d0000207b580005010040120000041468d0000107b58000421d600010775800081aff001aa4101aff001a0007758000a07b580005021a340000453d000040040120000041468d0000107b58000421d600010775800081aff001aa4101aff001a000775800091a340000454d0000407b580005020040120000041468d0000107b58000421d600010775800081aff001aa4101aff001a0007758000a07b580005041a340000453d000040040120000041468d0000107b58000421d600010775800081aff001aa4101aff001a000775800091a340000454d0000407b580005040040120000041468d0000107b58000421d600010775800081aff001aa4101aff001a000775800091a340000405d0000207b580005050040120000041468d0000107b58000421d600010775800081aff001aa4040fb4000f51501000000000000300fe8555555555555b53f155555555555714ffd2a0a8000017c0886802020000010080000060200000200800000a0200000300800000e02000004008000012020000050080000160200000600800001a0200002f8112", offset: 5, bits: 3669, labels: 6, stations: &[], anchor: (1, 0.125), run_bits: 513, settings_key: 0xf00b40f },
    StationCapture { file: "Profile-5D.dwg", handle: "0x1e56", dxf: "AECC_VALIGNMENT_HAGEOMPOINT_LABEL_GROUP", raw: "eaa12a0a84022f81082400000000000000000000000000000000a82a000005f021fffffe009064101aff001a0007758000a1a340000404d0000207b580005010040120000041468d0000107b58000421d600010775800081aff001aa4101aff001a0007758000a07b580005021a340000453d000040040120000041468d0000107b58000421d600010775800081aff001aa4101aff001a000775800091a340000454d0000407b580005020040120000041468d0000107b58000421d600010775800081aff001aa4101aff001a0007758000a07b580005041a340000453d000040040120000041468d0000107b58000421d600010775800081aff001aa4101aff001a000775800091a340000454d0000407b580005040040120000041468d0000107b58000421d600010775800081aff001aa4101aff001a000775800091a340000405d0000207b580005050040120000041468d0000107b58000421d600010775800081aff001aa4040fb4000f51501000000000000300fe8555555555555b53f155555555555714ffd2a0a8000017c0886802020000010080000060200000200800000a0200000300800000e02000004008000012020000050080000160200000600800001a0200002f8112", offset: 5, bits: 3669, labels: 6, stations: &[], anchor: (1, 0.125), run_bits: 513, settings_key: 0xf00b40f },
    StationCapture { file: "Profile-5D.dwg", handle: "0x1e59", dxf: "AECC_VALIGNMENT_HAGEOMPOINT_LABEL_GROUP", raw: "eaa12a0a84022f81082400000001c004a81a0000000000000000a82a000005f021fffffe009064101aff001a0007758000a1a340000404d0000207b580005010040120000041468d0000107b58000421d600010775800081aff001aa4101aff001a0007758000a07b580005021a340000453d000040040120000041468d0000107b58000421d600010775800081aff001aa4101aff001a000775800091a340000454d0000407b580005020040120000041468d0000107b58000421d600010775800081aff001aa4101aff001a0007758000a07b580005041a340000453d000040040120000041468d0000107b58000421d600010775800081aff001aa4101aff001a000775800091a340000454d0000407b580005040040120000041468d0000107b58000421d600010775800081aff001aa4101aff001a000775800091a340000405d0000207b580005050040120000041468d0000107b58000421d600010775800081aff001aa4040fb4000f51501000000000000300fe8555555555555b53f155555555555714ffd2a0a8000017c0886802020000010080000060200000200800000a0200000300800000e02000004008000012020000050080000160200000600800001a0200002f8112", offset: 5, bits: 3669, labels: 6, stations: &[], anchor: (1, 0.125), run_bits: 513, settings_key: 0xf00b40f },
    StationCapture { file: "Profile-5D.dwg", handle: "0x1e5c", dxf: "AECC_VALIGNMENT_HAGEOMPOINT_LABEL_GROUP", raw: "eaa12a0a84022f8108240000000000000000000000014012a81aa82a000005f021fffffe009064101aff001a0007758000a1a340000404d0000207b580005010040120000041468d0000107b58000421d600010775800081aff001aa4101aff001a0007758000a07b580005021a340000453d000040040120000041468d0000107b58000421d600010775800081aff001aa4101aff001a000775800091a340000454d0000407b580005020040120000041468d0000107b58000421d600010775800081aff001aa4101aff001a0007758000a07b580005041a340000453d000040040120000041468d0000107b58000421d600010775800081aff001aa4101aff001a000775800091a340000454d0000407b580005040040120000041468d0000107b58000421d600010775800081aff001aa4101aff001a000775800091a340000405d0000207b580005050040120000041468d0000107b58000421d600010775800081aff001aa4040fb4000f51501000000000000300fe8555555555555b53f155555555555714ffd2a0a8000017c0886802020000010080000060200000200800000a0200000300800000e02000004008000012020000050080000160200000600800001a0200002f8112", offset: 5, bits: 3669, labels: 6, stations: &[], anchor: (1, 0.125), run_bits: 513, settings_key: 0xf00b40f },
    StationCapture { file: "Profile-5D.dwg", handle: "0x1e5f", dxf: "AECC_VALIGNMENT_HAGEOMPOINT_LABEL_GROUP", raw: "eaa12a0a84022f810824c1b23c9050f6d47435503a90cc6cd474a82a000005f021fffffe009064101aff001a0007758000a1a340000404d0000207b580005010040120000041468d0000107b58000421d600010775800081aff001aa4101aff001a0007758000a07b580005021a340000453d000040040120000041468d0000107b58000421d600010775800081aff001aa4101aff001a000775800091a340000454d0000407b580005020040120000041468d0000107b58000421d600010775800081aff001aa4101aff001a0007758000a07b580005041a340000453d000040040120000041468d0000107b58000421d600010775800081aff001aa4101aff001a000775800091a340000454d0000407b580005040040120000041468d0000107b58000421d600010775800081aff001aa4101aff001a000775800091a340000405d0000207b580005050040120000041468d0000107b58000421d600010775800081aff001aa4040fb4000f51501000000000000300fe8555555555555b53f155555555555714ffd2a0a8000017c0886802020000010080000060200000200800000a0200000300800000e02000004008000012020000050080000160200000600800001a0200002f8112", offset: 5, bits: 3669, labels: 6, stations: &[], anchor: (1, 0.125), run_bits: 513, settings_key: 0xf00b40f },
    StationCapture { file: "Profile-6A.dwg", handle: "0x1df0", dxf: "AECC_VALIGNMENT_HAGEOMPOINT_LABEL_GROUP", raw: "eaa12a0a84022f810824e600a800de00de00d800a800d200e000a82a000005f021fffffe009064101aff001a0007758000a1a340000404d0000207b580005010040120000041468d0000107b58000421d600010775800081aff001aa4101aff001a0007758000a07b580005021a340000453d000040040120000041468d0000107b58000421d600010775800081aff001aa4101aff001a000775800091a340000454d0000407b580005020040120000041468d0000107b58000421d600010775800081aff001aa4101aff001a0007758000a07b580005041a340000453d000040040120000041468d0000107b58000421d600010775800081aff001aa4101aff001a000775800091a340000454d0000407b580005040040120000041468d0000107b58000421d600010775800081aff001aa4101aff001a000775800091a340000405d0000207b580005050040120000041468d0000107b58000421d600010775800081aff001aa4040fb4000f51501000000000000300fe8555555555555b53f155555555555714ffd2a0a8000017c0886802020000010080000060200000200800000a0200000300800000e02000004008000012020000050080000160200000600800001a0200002f8112", offset: 5, bits: 3669, labels: 6, stations: &[], anchor: (1, 0.125), run_bits: 513, settings_key: 0xf00b40f },
    StationCapture { file: "Profile-6A.dwg", handle: "0x1df3", dxf: "AECC_VALIGNMENT_HAGEOMPOINT_LABEL_GROUP", raw: "eaa12a0a84022f8108240000000000000000f8baa2b8514a605aa82a000005f021fffffe009064101aff001a0007758000a1a340000404d0000207b580005010040120000041468d0000107b58000421d600010775800081aff001aa4101aff001a0007758000a07b580005021a340000453d000040040120000041468d0000107b58000421d600010775800081aff001aa4101aff001a000775800091a340000454d0000407b580005020040120000041468d0000107b58000421d600010775800081aff001aa4101aff001a0007758000a07b580005041a340000453d000040040120000041468d0000107b58000421d600010775800081aff001aa4101aff001a000775800091a340000454d0000407b580005040040120000041468d0000107b58000421d600010775800081aff001aa4101aff001a000775800091a340000405d0000207b580005050040120000041468d0000107b58000421d600010775800081aff001aa4040fb4000f51501000000000000300fe8555555555555b53f155555555555714ffd2a0a8000017c0886802020000010080000060200000200800000a0200000300800000e02000004008000012020000050080000160200000600800001a0200002f8112", offset: 5, bits: 3669, labels: 6, stations: &[], anchor: (1, 0.125), run_bits: 513, settings_key: 0xf00b40f },
    StationCapture { file: "Profile-6A.dwg", handle: "0x1f87", dxf: "AECC_VALIGNMENT_HAGEOMPOINT_LABEL_GROUP", raw: "eaa12a0a84022f81082404000001613cf068000000000180a480a82a000005f021fffffe00a4040fb4000f51501000000000000300fe8555555555555b53f155555555555714ffd2a0a8000017c0886802020000010080000060200000200800000a0200000300800000e02000004008000012020000050080000160200000600800001a0200002f8112", offset: 5, bits: 1093, labels: 0, stations: &[], anchor: (1, 0.125), run_bits: 513, settings_key: 0xf00b40f },
    StationCapture { file: "Profile-6A.dwg", handle: "0x1f8a", dxf: "AECC_VALIGNMENT_HAGEOMPOINT_LABEL_GROUP", raw: "eaa12a0a84022f8108255cccaa85d5ed18895a66aa84978d1a88a82a000005f021fffffe00a4040fb4000f51501000000000000300fe8555555555555b53f155555555555714ffd2a0a8000017c0886802020000010080000060200000200800000a0200000300800000e02000004008000012020000050080000160200000600800001a0200002f8112", offset: 5, bits: 1093, labels: 0, stations: &[], anchor: (1, 0.125), run_bits: 513, settings_key: 0xf00b40f },
    StationCapture { file: "Profile-6A.dwg", handle: "0x1f8d", dxf: "AECC_VALIGNMENT_HAGEOMPOINT_LABEL_GROUP", raw: "eaa12a0a84022f810824840f8287a0d5767683a98087e35f7676a82a000005f021fffffe009064101aff001a0007758000a1a340000404d0000207b580005010040120000041468d0000107b58000421d600010775800081aff001aa4101aff001a0007758000a07b580005021a340000453d000040040120000041468d0000107b58000421d600010775800081aff001aa4101aff001a000775800091a340000454d0000407b580005020040120000041468d0000107b58000421d600010775800081aff001aa4101aff001a0007758000a07b580005041a340000453d000040040120000041468d0000107b58000421d600010775800081aff001aa4101aff001a000775800091a340000454d0000407b580005040040120000041468d0000107b58000421d600010775800081aff001aa4101aff001a000775800091a340000405d0000207b580005050040120000041468d0000107b58000421d600010775800081aff001aa4040fb4000f51501000000000000300fe8555555555555b53f155555555555714ffd2a0a8000017c0886802020000010080000060200000200800000a0200000300800000e02000004008000012020000050080000160200000600800001a0200002f8112", offset: 5, bits: 3669, labels: 6, stations: &[], anchor: (1, 0.125), run_bits: 513, settings_key: 0xf00b40f },
    StationCapture { file: "Profile-6A.dwg", handle: "0x1f90", dxf: "AECC_VALIGNMENT_HAGEOMPOINT_LABEL_GROUP", raw: "eaa12a0a84022f8108242c855887e35f76762c1f588662757876a82a000005f021fffffe00a4040fb4000f51501000000000000300fe8555555555555b53f155555555555714ffd2a0a8000017c0886802020000010080000060200000200800000a0200000300800000e02000004008000012020000050080000160200000600800001a0200002f8112", offset: 5, bits: 1093, labels: 0, stations: &[], anchor: (1, 0.125), run_bits: 513, settings_key: 0xf00b40f },
    StationCapture { file: "Profile-6B.dwg", handle: "0x1df0", dxf: "AECC_VALIGNMENT_HAGEOMPOINT_LABEL_GROUP", raw: "eaa12a0a84022f810824e600a800de00de00d800a800d200e000a82a000005f021fffffe009064101aff001a0007758000a1a340000404d0000207b580005010040120000041468d0000107b58000421d600010775800081aff001aa4101aff001a0007758000a07b580005021a340000453d000040040120000041468d0000107b58000421d600010775800081aff001aa4101aff001a000775800091a340000454d0000407b580005020040120000041468d0000107b58000421d600010775800081aff001aa4101aff001a0007758000a07b580005041a340000453d000040040120000041468d0000107b58000421d600010775800081aff001aa4101aff001a000775800091a340000454d0000407b580005040040120000041468d0000107b58000421d600010775800081aff001aa4101aff001a000775800091a340000405d0000207b580005050040120000041468d0000107b58000421d600010775800081aff001aa4040fb4000f51501000000000000300fe8555555555555b53f155555555555714ffd2a0a8000017c0886802020000010080000060200000200800000a0200000300800000e02000004008000012020000050080000160200000600800001a0200002f8112", offset: 5, bits: 3669, labels: 6, stations: &[], anchor: (1, 0.125), run_bits: 513, settings_key: 0xf00b40f },
    StationCapture { file: "Profile-6B.dwg", handle: "0x1df3", dxf: "AECC_VALIGNMENT_HAGEOMPOINT_LABEL_GROUP", raw: "eaa12a0a84022f8108240000000000000000f8baa2b8514a605aa82a000005f021fffffe009064101aff001a0007758000a1a340000404d0000207b580005010040120000041468d0000107b58000421d600010775800081aff001aa4101aff001a0007758000a07b580005021a340000453d000040040120000041468d0000107b58000421d600010775800081aff001aa4101aff001a000775800091a340000454d0000407b580005020040120000041468d0000107b58000421d600010775800081aff001aa4101aff001a0007758000a07b580005041a340000453d000040040120000041468d0000107b58000421d600010775800081aff001aa4101aff001a000775800091a340000454d0000407b580005040040120000041468d0000107b58000421d600010775800081aff001aa4101aff001a000775800091a340000405d0000207b580005050040120000041468d0000107b58000421d600010775800081aff001aa4040fb4000f51501000000000000300fe8555555555555b53f155555555555714ffd2a0a8000017c0886802020000010080000060200000200800000a0200000300800000e02000004008000012020000050080000160200000600800001a0200002f8112", offset: 5, bits: 3669, labels: 6, stations: &[], anchor: (1, 0.125), run_bits: 513, settings_key: 0xf00b40f },
    StationCapture { file: "Profile-6B.dwg", handle: "0x1f87", dxf: "AECC_VALIGNMENT_HAGEOMPOINT_LABEL_GROUP", raw: "eaa12a0a84022f81082404000001613cf068000000000180a480a82a000005f021fffffe00a4040fb4000f51501000000000000300fe8555555555555b53f155555555555714ffd2a0a8000017c0886802020000010080000060200000200800000a0200000300800000e02000004008000012020000050080000160200000600800001a0200002f8112", offset: 5, bits: 1093, labels: 0, stations: &[], anchor: (1, 0.125), run_bits: 513, settings_key: 0xf00b40f },
    StationCapture { file: "Profile-6B.dwg", handle: "0x1f8a", dxf: "AECC_VALIGNMENT_HAGEOMPOINT_LABEL_GROUP", raw: "eaa12a0a84022f8108255cccaa85d5ed18895a66aa84978d1a88a82a000005f021fffffe00a4040fb4000f51501000000000000300fe8555555555555b53f155555555555714ffd2a0a8000017c0886802020000010080000060200000200800000a0200000300800000e02000004008000012020000050080000160200000600800001a0200002f8112", offset: 5, bits: 1093, labels: 0, stations: &[], anchor: (1, 0.125), run_bits: 513, settings_key: 0xf00b40f },
    StationCapture { file: "Profile-6B.dwg", handle: "0x1f8d", dxf: "AECC_VALIGNMENT_HAGEOMPOINT_LABEL_GROUP", raw: "eaa12a0a84022f810824840f8287a0d5767683a98087e35f7676a82a000005f021fffffe009064101aff001a0007758000a1a340000404d0000207b580005010040120000041468d0000107b58000421d600010775800081aff001aa4101aff001a0007758000a07b580005021a340000453d000040040120000041468d0000107b58000421d600010775800081aff001aa4101aff001a000775800091a340000454d0000407b580005020040120000041468d0000107b58000421d600010775800081aff001aa4101aff001a0007758000a07b580005041a340000453d000040040120000041468d0000107b58000421d600010775800081aff001aa4101aff001a000775800091a340000454d0000407b580005040040120000041468d0000107b58000421d600010775800081aff001aa4101aff001a000775800091a340000405d0000207b580005050040120000041468d0000107b58000421d600010775800081aff001aa4040fb4000f51501000000000000300fe8555555555555b53f155555555555714ffd2a0a8000017c0886802020000010080000060200000200800000a0200000300800000e02000004008000012020000050080000160200000600800001a0200002f8112", offset: 5, bits: 3669, labels: 6, stations: &[], anchor: (1, 0.125), run_bits: 513, settings_key: 0xf00b40f },
    StationCapture { file: "Profile-6B.dwg", handle: "0x1f90", dxf: "AECC_VALIGNMENT_HAGEOMPOINT_LABEL_GROUP", raw: "eaa12a0a84022f8108242c855887e35f76762c1f588662757876a82a000005f021fffffe00a4040fb4000f51501000000000000300fe8555555555555b53f155555555555714ffd2a0a8000017c0886802020000010080000060200000200800000a0200000300800000e02000004008000012020000050080000160200000600800001a0200002f8112", offset: 5, bits: 1093, labels: 0, stations: &[], anchor: (1, 0.125), run_bits: 513, settings_key: 0xf00b40f },
    StationCapture { file: "Profile-6C.dwg", handle: "0x1df0", dxf: "AECC_VALIGNMENT_HAGEOMPOINT_LABEL_GROUP", raw: "eaa12a0a84022f810824e600a800de00de00d800a800d200e000a82a000005f021fffffe009064101aff001a0007758000a1a340000404d0000207b580005010040120000041468d0000107b58000421d600010775800081aff001aa4101aff001a0007758000a07b580005021a340000453d000040040120000041468d0000107b58000421d600010775800081aff001aa4101aff001a000775800091a340000454d0000407b580005020040120000041468d0000107b58000421d600010775800081aff001aa4101aff001a0007758000a07b580005041a340000453d000040040120000041468d0000107b58000421d600010775800081aff001aa4101aff001a000775800091a340000454d0000407b580005040040120000041468d0000107b58000421d600010775800081aff001aa4101aff001a000775800091a340000405d0000207b580005050040120000041468d0000107b58000421d600010775800081aff001aa4040fb4000f51501000000000000300fe8555555555555b53f155555555555714ffd2a0a8000017c0886802020000010080000060200000200800000a0200000300800000e02000004008000012020000050080000160200000600800001a0200002f8112", offset: 5, bits: 3669, labels: 6, stations: &[], anchor: (1, 0.125), run_bits: 513, settings_key: 0xf00b40f },
    StationCapture { file: "Profile-6C.dwg", handle: "0x1df3", dxf: "AECC_VALIGNMENT_HAGEOMPOINT_LABEL_GROUP", raw: "eaa12a0a84022f8108240000000000000000f8baa2b8514a605aa82a000005f021fffffe009064101aff001a0007758000a1a340000404d0000207b580005010040120000041468d0000107b58000421d600010775800081aff001aa4101aff001a0007758000a07b580005021a340000453d000040040120000041468d0000107b58000421d600010775800081aff001aa4101aff001a000775800091a340000454d0000407b580005020040120000041468d0000107b58000421d600010775800081aff001aa4101aff001a0007758000a07b580005041a340000453d000040040120000041468d0000107b58000421d600010775800081aff001aa4101aff001a000775800091a340000454d0000407b580005040040120000041468d0000107b58000421d600010775800081aff001aa4101aff001a000775800091a340000405d0000207b580005050040120000041468d0000107b58000421d600010775800081aff001aa4040fb4000f51501000000000000300fe8555555555555b53f155555555555714ffd2a0a8000017c0886802020000010080000060200000200800000a0200000300800000e02000004008000012020000050080000160200000600800001a0200002f8112", offset: 5, bits: 3669, labels: 6, stations: &[], anchor: (1, 0.125), run_bits: 513, settings_key: 0xf00b40f },
    StationCapture { file: "Profile-6C.dwg", handle: "0x1f87", dxf: "AECC_VALIGNMENT_HAGEOMPOINT_LABEL_GROUP", raw: "eaa12a0a84022f81082404000001613cf068000000000180a480a82a000005f021fffffe00a4040fb4000f51501000000000000300fe8555555555555b53f155555555555714ffd2a0a8000017c0886802020000010080000060200000200800000a0200000300800000e02000004008000012020000050080000160200000600800001a0200002f8112", offset: 5, bits: 1093, labels: 0, stations: &[], anchor: (1, 0.125), run_bits: 513, settings_key: 0xf00b40f },
    StationCapture { file: "Profile-6C.dwg", handle: "0x1f8a", dxf: "AECC_VALIGNMENT_HAGEOMPOINT_LABEL_GROUP", raw: "eaa12a0a84022f8108255cccaa85d5ed18895a66aa84978d1a88a82a000005f021fffffe00a4040fb4000f51501000000000000300fe8555555555555b53f155555555555714ffd2a0a8000017c0886802020000010080000060200000200800000a0200000300800000e02000004008000012020000050080000160200000600800001a0200002f8112", offset: 5, bits: 1093, labels: 0, stations: &[], anchor: (1, 0.125), run_bits: 513, settings_key: 0xf00b40f },
    StationCapture { file: "Profile-6C.dwg", handle: "0x1f8d", dxf: "AECC_VALIGNMENT_HAGEOMPOINT_LABEL_GROUP", raw: "eaa12a0a84022f810824840f8287a0d5767683a98087e35f7676a82a000005f021fffffe009064101aff001a0007758000a1a340000404d0000207b580005010040120000041468d0000107b58000421d600010775800081aff001aa4101aff001a0007758000a07b580005021a340000453d000040040120000041468d0000107b58000421d600010775800081aff001aa4101aff001a000775800091a340000454d0000407b580005020040120000041468d0000107b58000421d600010775800081aff001aa4101aff001a0007758000a07b580005041a340000453d000040040120000041468d0000107b58000421d600010775800081aff001aa4101aff001a000775800091a340000454d0000407b580005040040120000041468d0000107b58000421d600010775800081aff001aa4101aff001a000775800091a340000405d0000207b580005050040120000041468d0000107b58000421d600010775800081aff001aa4040fb4000f51501000000000000300fe8555555555555b53f155555555555714ffd2a0a8000017c0886802020000010080000060200000200800000a0200000300800000e02000004008000012020000050080000160200000600800001a0200002f8112", offset: 5, bits: 3669, labels: 6, stations: &[], anchor: (1, 0.125), run_bits: 513, settings_key: 0xf00b40f },
    StationCapture { file: "Profile-6C.dwg", handle: "0x1f90", dxf: "AECC_VALIGNMENT_HAGEOMPOINT_LABEL_GROUP", raw: "eaa12a0a84022f8108242c855887e35f76762c1f588662757876a82a000005f021fffffe00a4040fb4000f51501000000000000300fe8555555555555b53f155555555555714ffd2a0a8000017c0886802020000010080000060200000200800000a0200000300800000e02000004008000012020000050080000160200000600800001a0200002f8112", offset: 5, bits: 1093, labels: 0, stations: &[], anchor: (1, 0.125), run_bits: 513, settings_key: 0xf00b40f },
];


    /// Every station-type record re-encodes bit for bit through the
    /// station writer's typed fields (the whole record — header, labels,
    /// settings, class run — round-trips from its decoded values).
    #[test]
    fn oracle_station_type_label_groups_round_trip_bit_exact_through_the_writer() {
        use crate::classes::aec::civil::{ClassRun, StationLabelGroup, StationLabelGroupKind};
        assert_eq!(STATION_CAPTURES.len(), 60);
        for cap in STATION_CAPTURES {
            let data = hex_bytes(cap.raw);
            let (start, end) = (cap.offset, cap.offset + cap.bits);
            let record = record_full(&data, start, end)
                .unwrap_or_else(|| panic!("{} {} {}: does not read", cap.file, cap.handle, cap.dxf));
            let kind = match cap.dxf {
                "AECC_VALIGNMENT_STATION_LABEL_GROUP" => StationLabelGroupKind::Station,
                "AECC_VALIGNMENT_MINOR_STATION_LABEL_GROUP" => StationLabelGroupKind::MinorStation,
                "AECC_VALIGNMENT_HAGEOMPOINT_LABEL_GROUP" => StationLabelGroupKind::HAGeomPoint,
                other => panic!("unexpected dxf {other}"),
            };
            let group = StationLabelGroup {
                kind,
                tag: record.tag,
                tag_bits: record.tag_bits,
                guid: record.guid,
                word: record.word,
                bits: record.bits,
                class_word: record.class_word,
                labels: record.labels.clone(),
                keys: record.settings.keys.clone(),
                words: record.settings.words,
                doubles: record.settings.doubles,
                stagger: record.settings.stagger,
                class_run: ClassRun { bytes: record.residual.clone(), bits: record.residual_bits },
            };
            let out = group.encoded();
            let nbits = end - start;
            assert!(out.len() * 8 >= nbits, "{} {}: re-encode too short", cap.file, cap.handle);
            for i in 0..nbits {
                let got = (out[i / 8] >> (7 - (i % 8))) & 1;
                let want = (data[(start + i) / 8] >> (7 - ((start + i) % 8))) & 1;
                assert_eq!(got, want, "bit {i} of {} {}", cap.file, cap.handle);
            }
        }
    }

    /// A station-type record written through the entity writer from its
    /// decoded values decodes again as the same record (one minimal-form
    /// capture per class; the created entity's class body equals the
    /// capture's bit for bit).
    #[test]
    fn a_written_station_type_group_decodes_as_its_record() {
        use crate::classes::aec::civil::{add_profile, add_profile_view, ensure_civil, ClassRun, StationLabelGroup, StationLabelGroupKind};
        use crate::io::dwg::{DwgReader, DwgWriter};
        use crate::types::{DxfVersion, Vector2};
        use crate::CadDocument;
        for (file, handle, kind) in [
            ("Assembly-2a.dwg", "0x1043", StationLabelGroupKind::Station),
            ("Assembly-2a.dwg", "0x1044", StationLabelGroupKind::MinorStation),
            ("Profile-6A.dwg", "0x1f87", StationLabelGroupKind::HAGeomPoint),
        ] {
            let cap = STATION_CAPTURES
                .iter()
                .find(|c| c.file == file && c.handle == handle)
                .unwrap_or_else(|| panic!("{file} {handle}: no capture"));
            let data = hex_bytes(cap.raw);
            let (start, end) = (cap.offset, cap.offset + cap.bits);
            let record = record_full(&data, start, end).expect("the capture decodes");
            let kind_of_dxf = match cap.dxf {
                "AECC_VALIGNMENT_STATION_LABEL_GROUP" => StationLabelGroupKind::Station,
                "AECC_VALIGNMENT_MINOR_STATION_LABEL_GROUP" => StationLabelGroupKind::MinorStation,
                _ => StationLabelGroupKind::HAGeomPoint,
            };
            assert_eq!(kind, kind_of_dxf);
            let group = StationLabelGroup {
                kind,
                tag: record.tag,
                tag_bits: record.tag_bits,
                guid: record.guid,
                word: record.word,
                bits: record.bits,
                class_word: record.class_word,
                labels: record.labels.clone(),
                keys: record.settings.keys.clone(),
                words: record.settings.words,
                doubles: record.settings.doubles,
                stagger: record.settings.stagger,
                class_run: ClassRun { bytes: record.residual.clone(), bits: record.residual_bits },
            };
            let mut doc = CadDocument::new();
            doc.version = DxfVersion::AC1032;
            ensure_civil(&mut doc).unwrap();
            let al = crate::classes::aec::civil::add_alignment(&mut doc, "AL-P", &[Vector2::new(0.0, 0.0), Vector2::new(2000.0, 0.0)], None).unwrap();
            let prof = add_profile(&mut doc, al, "PF-P", &[Vector2::new(0.0, 600.0), Vector2::new(200.0, 640.0), Vector2::new(2000.0, 636.0)], &[0.0], None).unwrap();
            let view = add_profile_view(&mut doc, al, "PV-P", Vector2::new(0.0, 0.0), None).unwrap();
            let style = crate::classes::aec::civil::add_point_label_style(&mut doc, "STATION LABEL", |_| {}).unwrap();
            crate::classes::aec::civil::add_valignment_station_label_group(&mut doc, prof, style, view, None, &group).expect("the group writes");
            let path = std::env::temp_dir().join(format!("rt_station_pin_{:?}_{}.dwg", kind, std::process::id()));
            DwgWriter::write_to_file(&path, &doc).unwrap();
            let back = DwgReader::from_file(&path).unwrap().read().unwrap();
            std::fs::remove_file(&path).unwrap();
            let written = back
                .entities()
                .find_map(|e| match e {
                    crate::entities::EntityType::Extended(x) => match &x.data {
                        crate::entities::ExtendedEntityData::Civil(a) => (a.dxf_name == cap.dxf).then(|| a.clone()),
                        _ => None,
                    },
                    _ => None,
                })
                .unwrap_or_else(|| panic!("{:?}: the written group is missing", kind));
            assert_eq!(written.decode().strings[0], kind.class_text());
            let back_record = written.label_group_record()
                .unwrap_or_else(|| panic!("{:?}: the written group does not decode", kind));
            assert_eq!(back_record, record, "{file} {handle}: the written record differs");
        }
    }

    /// Every station-type record the corpus carries (the #724 sweep's 60
    /// refusals) reads by the shared label grammar: header, keyed labels
    /// with their overrides, settings, the class's own run carried
    /// verbatim, and the `B, BS 0x04BE` close; the station and minor
    /// station groups' labels carry their ascending stations.
    #[test]
    fn station_type_records_decode_by_the_shared_grammar() {
        assert_eq!(STATION_CAPTURES.len(), 60);
        for cap in STATION_CAPTURES {
            let data = hex_bytes(cap.raw);
            let (start, end) = (cap.offset, cap.offset + cap.bits);
            let r = super::record(&data, start, end)
                .unwrap_or_else(|| panic!("{} {} {}: does not read", cap.file, cap.handle, cap.dxf));
            assert_eq!(r.labels.len(), cap.labels, "{} {}", cap.file, cap.handle);
            // The settings: the pinned reference key, the (69, 1) words,
            // the dimension anchor, then the class run (carried, not
            // mapped) and the close.
            let anchor = dimension_anchor(&data, start, end)
                .unwrap_or_else(|| panic!("{} {}: no settings", cap.file, cap.handle));
            assert_eq!((anchor.option, anchor.value), cap.anchor, "{} {}", cap.file, cap.handle);
            let mut bits = Bits::new(&data, r.settings, end);
            let keys = bits.bit_long().expect("key count");
            assert_eq!(keys, 1, "{} {}", cap.file, cap.handle);
            assert_eq!(bits.bit_long().map(|k| k as u32), Some(cap.settings_key), "{} {}", cap.file, cap.handle);
            // The settings keys take their values from the handle stream
            // (type 0x0F — no payload bits).
            bits.bit_long().expect("word");
            assert_eq!(u32::try_from(bits.bit_long().expect("option")).ok(), Some(anchor.option));
            bits.bit_double().expect("value");
            bits.bit_double().expect("weeding");
            assert_eq!(bits.bit_long(), Some(0), "{} {}: stagger", cap.file, cap.handle);
            bits.bit_double().expect("stagger height a");
            bits.bit_double().expect("stagger height b");
            let run_bits = bits.remaining() - 19;
            assert_eq!(run_bits, cap.run_bits, "{} {}: class run", cap.file, cap.handle);
            bits.skip(run_bits).expect("run");
            assert_eq!(super::close(&mut bits), Some(()), "{} {}: close", cap.file, cap.handle);
            // The labels' stations: pinned for every record (empty for the
            // geometry point group, whose labels carry no station key).
            assert_eq!(
                stations(&data, start, end).as_deref(),
                Some(cap.stations),
                "{} {} {}",
                cap.file,
                cap.handle,
                cap.dxf
            );
            // The stations ascend when the group carries any.
            let mut sorted = cap.stations.to_vec();
            sorted.sort_by(|a, b| a.partial_cmp(b).unwrap());
            assert_eq!(sorted, cap.stations, "{} {}", cap.file, cap.handle);
        }
    }

    /// The geometry point group's labels name geometry points, not
    /// stations: their point-index and property-id keys read as keyed
    /// values and the entity ids (the profile element keys the curve
    /// groups carry) stay empty.
    #[test]
    fn geometry_point_records_carry_point_keys_not_entity_keys() {
        for cap in STATION_CAPTURES.iter().filter(|c| c.dxf == "AECC_VALIGNMENT_HAGEOMPOINT_LABEL_GROUP") {
            let data = hex_bytes(cap.raw);
            let (start, end) = (cap.offset, cap.offset + cap.bits);
            let r = super::record(&data, start, end).expect("reads");
            // A group with every label at its default carries no
            // per-label records (9 of the 43).
            for label in &r.labels {
                let ids: Vec<u32> = label.keys.iter().map(|(k, _, _)| *k).collect();
                assert!(!ids.iter().any(|k| PROFILE_ENTITY_KEYS.contains(k)), "{} {}", cap.file, cap.handle);
            }
            assert_eq!(labelled_entity_ids(&data, start, end), Some(Vec::new()));
        }
    }

    /// The geometry point references the labels carry, pinned across the
    /// corpus: every six-label group matches one of the two signatures —
    /// the same semantic set either way (two curves' begin and end plus
    /// the alignment's begin and end). The 31 standard records label
    /// elements 1, 2, 2, 4, 4, 5 (L-C-L-C-L, begin on 1, end on 5);
    /// Assembly-2a/2b/2c's alignment numbers its elements the other way
    /// round, so the begin label carries element 5 and the end label
    /// element 1. The zero-label groups carry no labels.
    #[test]
    fn geometry_point_label_refs_pin() {
        const CURVE: [(i32, u32, f64); 4] = [
            (2, 0x0400_D053, 0.0),
            (2, 0x0400_D054, 1.0),
            (4, 0x0400_D053, 0.0),
            (4, 0x0400_D054, 1.0),
        ];
        const ENDS: [(i32, u32, f64); 2] = [(1, 0x0200_D004, 0.0), (5, 0x0200_D005, 1.0)];
        // the swapped form: the alignment numbers its elements the other
        // way round, so its begin sits on element 5 and its end on
        // element 1 (each property id keeps its flag).
        const ENDS_SWAPPED: [(i32, u32, f64); 2] = [(1, 0x0200_D005, 1.0), (5, 0x0200_D004, 0.0)];
        let mut standard = 0;
        let mut swapped = 0;
        let mut empty = 0;
        for cap in STATION_CAPTURES.iter().filter(|c| c.dxf == "AECC_VALIGNMENT_HAGEOMPOINT_LABEL_GROUP") {
            let data = hex_bytes(cap.raw);
            let (start, end) = (cap.offset, cap.offset + cap.bits);
            let mut refs: Vec<(i32, u32, f64)> = geometry_point_refs(&data, start, end)
                .expect("reads")
                .into_iter()
                .map(|r| (r.index, r.property, r.flag))
                .collect();
            refs.sort_by(|a, b| (a.0, a.1, a.2.total_cmp(&b.2)).cmp(&(b.0, b.1, b.2.total_cmp(&a.2))));
            if refs.is_empty() {
                empty += 1;
                assert_eq!(cap.labels, 0, "{} {}", cap.file, cap.handle);
                continue;
            }
            let mut expected: Vec<(i32, u32, f64)> = Vec::new();
            let swapped_file = cap.file.starts_with("Assembly-2");
            expected.extend_from_slice(&CURVE);
            expected.extend_from_slice(if swapped_file { &ENDS_SWAPPED } else { &ENDS });
            expected.sort_by(|a, b| (a.0, a.1, a.2.total_cmp(&b.2)).cmp(&(b.0, b.1, b.2.total_cmp(&a.2))));

            assert_eq!(refs, expected, "{} {}", cap.file, cap.handle);
            if swapped_file {
                swapped += 1;
            } else {
                standard += 1;
            }
        }
        assert_eq!((standard, swapped, empty), (31, 3, 9));
    }

    /// The class run's opening range reads by its fields, and a run too
    /// short for the range reads as none.
    #[test]
    fn class_run_range_reads_the_range_and_rejects_a_short_run() {
        let record = LabelGroupRecord {
            tag: 0b010010,
            tag_bits: None,
            guid: [0; 16],
            word: 0x00FF_FFFF,
            bits: 0b010,
            class_word: 0x1002_5F04,
            labels: Vec::new(),
            settings: LabelGroupSettings { keys: Vec::new(), words: (69, 1), doubles: [0.0; 4], stagger: 0 },
            residual: bytes("11101010"),
            residual_bits: 7,
            form_byte: None,
            close: false,
        };
        // 3 flag bits, BD 1.0, BD 1.0 — the writers' range form
        assert_eq!(class_run_range(&record), Some(LabelGroupRange { flags: 0b111, start: 1.0, end: 1.0 }));
        // an empty class run has no range
        let empty = LabelGroupRecord { residual: Vec::new(), residual_bits: 0, ..record };
        assert_eq!(class_run_range(&empty), None);
    }

    /// The five label classes the application saves as groups — the
    /// alignment's station equations, design speeds, superelevation
    /// critical points and vertical geometry points, and the sample
    /// line's labels — decode by the shared grammar from every corpus
    /// record, re-encode bit for bit at their recorded positions, and
    /// open their class run with the same range. Runs only with the
    /// corpus mounted (`ACADRUST_CIVIL_TUTORIALS_DIR`).
    #[test]
    fn the_application_saved_label_groups_decode_and_verify() {
        use crate::entities::{EntityType, ExtendedEntityData};

        // class: (DXF name, the settings' key block, the settings doubles
        // the corpus carries — the vertical geometry point records carry
        // either default, the metric one or the foot one)
        const FORMS: [(&str, u32, &[&[f64; 4]]); 5] = [
            ("AECC_ALIGNMENT_STAEQU_LABEL_GROUP", 0x0F00_B404, &[&[0.0, 0.0, 0.025, 0.05]]),
            ("AECC_ALIGNMENT_DESIGNSPEED_LABEL_GROUP", 0x0F00_B405, &[&[0.0, 0.0, 0.025, 0.05]]),
            ("AECC_ALIGNMENT_SUPERELEVATION_LABEL_GROUP", 0x0F00_B40B, &[&[0.0, 0.0, 0.025, 0.05]]),
            (
                "AECC_ALIGNMENT_VAGEOMPOINT_LABELING",
                0x0F00_B600,
                &[&[0.0, 0.0, 0.025, 0.05], &[0.0, 0.0, 1.0 / 12.0, 1.0 / 6.0]],
            ),
            ("AECC_SAMPLELINE_LABELING", 0x1002_A00F, &[&[0.0, 0.0, 1.0 / 12.0, 1.0 / 6.0]]),
        ];
        let Some(dir) = std::env::var_os("ACADRUST_CIVIL_TUTORIALS_DIR") else { return };
        let mut files = Vec::new();
        collect_dwgs(std::path::Path::new(&dir), &mut files);
        files.sort();
        let mut histograms: [std::collections::BTreeMap<usize, usize>; 5] = Default::default();
        for file in &files {
            let Ok(mut reader) = crate::io::dwg::DwgReader::from_file(file) else { continue };
            let Ok(doc) = reader.read() else { continue };
            for e in doc.entities() {
                let EntityType::Extended(x) = e else { continue };
                let ExtendedEntityData::Civil(a) = &x.data else { continue };
                let Some(slot) = FORMS.iter().position(|(name, _, _)| a.dxf_name == *name) else { continue };
                let (_, key, allowed_doubles) = FORMS[slot];
                let record = match slot {
                    0 => a.sta_equation_label_record(),
                    1 => a.design_speed_label_record(),
                    2 => a.superelevation_label_record(),
                    3 => a.va_geom_point_label_record(),
                    _ => a.sample_line_label_record(),
                }
                .expect("the record decodes");
                assert_eq!(record.settings.keys, vec![(key, KeyValue::None)], "{}: the class's settings key", a.dxf_name);
                assert_eq!(record.settings.words, (69u32, 1), "{}: the settings words", a.dxf_name);
                assert_eq!(record.settings.stagger, 0, "{}: the settings stagger", a.dxf_name);
                assert!(
                    allowed_doubles.contains(&&record.settings.doubles),
                    "{}: the settings doubles {:?}",
                    a.dxf_name,
                    record.settings.doubles
                );
                assert_eq!(record.class_word, 0x1002_5F04, "{}: the class header's word", a.dxf_name);
                assert_eq!(record.word, 0x00FF_FFFF, "{}: the header's word", a.dxf_name);
                assert_eq!(
                    a.label_group_range(),
                    Some(if slot == 3 && !record.labels.is_empty() {
                        // the vertical geometry point groups with labels
                        // carry the alignment's stationing range; the
                        // corpus's three such class runs are identical
                        LabelGroupRange { flags: 0b100, start: 0.0, end: 1_462.331_274_150_979_7 }
                    } else {
                        LabelGroupRange { flags: 0b111, start: 0.0, end: 0.0 }
                    }),
                    "{}: the class run's range",
                    a.dxf_name
                );
                *histograms[slot].entry(record.labels.len()).or_insert(0) += 1;
                // the record re-encodes bit for bit at its recorded position
                let Some((decoded, start, end)) = a.label_group_record_at() else {
                    panic!("{}: reads at a position", a.dxf_name);
                };
                let out = decoded.encoded();
                let raw = a.raw_dwg_data.as_deref().expect("raw body");
                for i in 0..(end - start) {
                    let got = (out[i / 8] >> (7 - (i % 8))) & 1;
                    let at = start + i;
                    let want = (raw[at / 8] >> (7 - (at % 8))) & 1;
                    assert_eq!(got, want, "{}: re-encode bit {i}", a.dxf_name);
                }
            }
        }
        // the corpus's records per class, by their label counts
        let expected: [&[(usize, usize)]; 5] = [
            &[(0, 25)],
            &[(0, 20), (1, 5)],
            &[(0, 1), (42, 4)],
            &[(0, 36), (12, 3)],
            &[(0, 1), (19, 1), (32, 2), (91, 6), (132, 2)],
        ];
        for (slot, want) in expected.iter().enumerate() {
            let got: Vec<(usize, usize)> = histograms[slot].iter().map(|(labels, count)| (*labels, *count)).collect();
            assert_eq!(got, *want, "{}: the corpus's label counts", FORMS[slot].0);
        }
    }

    /// The corpus's drawings: every `.dwg` under the mounted directory.
    fn collect_dwgs(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
        let Ok(entries) = std::fs::read_dir(dir) else { return };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                collect_dwgs(&path, out);
            } else if path.extension().and_then(|e| e.to_str()).is_some_and(|e| e.eq_ignore_ascii_case("dwg")) {
                out.push(path);
            }
        }
    }
}
