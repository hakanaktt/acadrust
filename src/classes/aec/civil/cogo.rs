//! COGO points.
//!
//! A COGO point entity (`AECC_COGO_POINT`) is not an AEC entity: after the
//! common entity data its body is only
//!
//! ```text
//! BS 0x04BE, BL point number, 6 bits (001010)
//! ```
//!
//! with no references of its own; what it draws is its proxy graphics. The
//! drawing's point database (`AECC_POINT_NODE`) holds every point:
//!
//! ```text
//! BS 0x04BE, BL 34 (its key in the root tree node), BL 0, BL 0, 3 bits (010)
//! BL count, count × { BL 1, 3BD position, BL number, BS marker word }
//!   (`0x0420` for an unchanged point, with flags: see
//!   [`CogoPoint::marker_flags`])
//! BL n, n × BL number           points with their own point style
//! BL m, m × BL number           points with their own label style
//! BL jA, jA × { BL number, BL tag }     description formats: the format
//!   of the description key that matched each point's raw description
//! BL j, j × { BL number, BL name tag }          named points
//! BL j, j × { BL name tag, BL number }          the same, keyed by name
//! BL k, k × { BL number, BL description tag }
//! 13 × slot: BL e, e × { BL key | 0x40000000, BL c, c × { BL number, value } }
//!   except slots 1, 2, 3 and 11: BL e, e × { BL number, BD value }, the
//!   point's own marker X-Y scale, marker Z scale, marker rotation and
//!   label rotation (radians); a point at the default (scale 1, rotation
//!   0) is not listed
//!   slot 8: BL e, e × { BL number, BL k, k × { BL component, 3BD offset } },
//!   the point's dragged label: each offset is the label's from the point
//!   (component 63 in every sample)
//!   slot 9: BL e, e × { BL number, BL k, k × BL justification }, the
//!   point's label text component overrides (see
//!   [`CogoPoint::label_text_overrides`]); each takes one handle and one
//!   text
//!   slot 12: BL e, e × { BL number, BL attachment }, the point's own leader
//!   attachment (0 to the point)
//! handles: n × point style, m × label style, the AeccDbCogoPoint class node,
//!          then the overridden text component of each slot 9 override
//! strings: "", the description formats in list order, the names of
//!          the j points, the same names again, the raw description of each
//!          of the k points in order, then for each slot entry its
//!          property's key text and its text values, then the text of each
//!          slot 9 override
//! ```
//!
//! The description formats list holds only the points a description key
//! matched when they were made (`$*` the whole raw description, `$n` its
//! n-th word); the format is the point's, a later change of the key leaves
//! it as it was.
//!
//! The slots hold the values of user-defined properties by kind: slot 4
//! doubles (BD), 5 booleans (B; RC in the definitions), 6 texts (none inline: each text follows
//! the key text), 7 integers (BL); the others are empty in every sample.
//! `key` is the property's (see [`UserProperty`]).
//!
//! Records are in the database's own order, not by number. A point without
//! its own style draws with its point group's; the description tag
//! (`0x80000000 | n`) is the application's id for the description text and
//! equal texts share it. A tag without the top bit is one of the
//! application's built-in text ids: a text equal to one of its own words
//! is stored as that word's id and its text is not in the drawing (the
//! same id in every drawing; measured: "A" `0x0200D214`, "K" `0x0200D21D`,
//! "C" `0x101`, "Standard" `0x1E`, "Description" `0x04001005`). The texts
//! follow only the tags with the top bit, so such an entry is read without
//! a text (its id is kept, [`CogoPoint::builtin_description`]) and the
//! others keep theirs. The values given as constants are the same in
//! every sample.
//!
//! A point group (`AECC_POINT_PG`) lists the numbers of the points it holds:
//!
//! ```text
//! BS 0x04BE, BL id, BL n, n × BL, BL m, m × BL,
//! [BL 0 (as 2 bits), B 1, RC count, count × class key]   settings
//! BL flags, 5 bits, [flags < 4: 6 bits, BL serial], BL count, count × RL number
//! [flags < 4: 2 bits, BD, 3BD extents min, 3BD extents max,
//!   BD fixed elevation, BL raw description text id (0: none),
//!   BL classification (87 none, 0xEA7 all, a text id: the one named), the rest]
//! ```
//!
//! Groups made or edited by recent releases store flags below 4 (1 the
//! raw description overridden, 2 the elevation) and a serial, the
//! group's draw order (0 for the group listed last; a new group takes the
//! next one); the 5 bits are the label style overridden, the point
//! style overridden, two unset bits and locked. Older releases' groups
//! store other flags (0x48, 0x4A) and nothing before the count. The
//! override texts follow the group's own (name, description,
//! "AeccImpPG"): the raw description, then the classification name; the
//! overriding styles are the group's first two references. `id` is 33 for `_All Points` and the group name's tag
//! for the others; the point group node (`AECC_POINT_GROUP_NODE`) lists them
//! in draw order: `BS 0x04BE, BL 32 (its key in the root tree node), BL n,
//! n × BL id, BL 0, 3 bits (010)`,
//! handles `n × group, label style, point style`.

use super::alignment::key;
use super::bits::Bits;
use crate::types::Vector3;

/// One point of the drawing's point database.
#[derive(Debug, Clone, Default, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct CogoPoint {
    pub number: u32,
    /// Easting, northing and elevation.
    pub position: Vector3,
    /// The point's own point style (`AECC_POINT_STYLE`), 0 when it draws
    /// with its point group's.
    pub style: u64,
    /// The point's own label style (`AECC_LABEL_COLLECTOR_STYLE`), 0 when
    /// it uses its point group's.
    pub label_style: u64,
    /// Raw description, `None` when the point has none.
    pub description: Option<String>,
    /// Point name, `None` when the point has none.
    pub name: Option<String>,
    /// The description format of the description key that matched the
    /// point (its full description is the raw description so formatted),
    /// `None` when no key matched.
    pub description_format: Option<String>,
    /// Values of user-defined properties the point holds, by the
    /// property's key text ([`UserProperty::key`]).
    pub properties: Vec<(String, PropertyValue)>,
    /// A raw description that is one of the application's built-in words:
    /// its text id (the text is not in the drawing; `description` is
    /// `None`). Kept so the point keeps it when the database is rewritten.
    pub builtin_description: Option<u32>,
    /// The point's own marker and label settings.
    pub overrides: PointOverrides,
    /// The bits of the record's marker word that differ from an unchanged
    /// point's `0x0420`: `0x0010` locked, `0x0020` label hidden, `0x0400`
    /// tool tip off, `0x1000` leader hidden, `0x2000` leader tail hidden;
    /// `0x0001` the application sets on its points, `0x0200` points a
    /// survey created; `0x0800` label pinned.
    pub marker_flags: u16,
    /// A dragged label: (component, offset of the label from the point).
    /// For a pinned label (`marker_flags` `0x0800`) the three doubles are
    /// the label's location in the drawing, not an offset.
    pub label_offsets: Vec<(i32, Vector3)>,
    /// The point's own leader attachment (0 to the point), `None` when it
    /// takes its marker style's.
    pub leader_attachment: Option<i32>,
    /// The point's label text component overrides.
    pub label_text_overrides: Vec<LabelTextOverride>,
}

/// One overridden text component of a point's label.
#[derive(Debug, Clone, Default, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct LabelTextOverride {
    /// The label style's text component (`AECC_LABEL_TEXT_STYLE`).
    pub component: u64,
    /// The component's justification (Left 4, Center 5, Right 6), stored
    /// with a text override too.
    pub justification: i32,
    /// The override text; empty when only the justification is
    /// overridden.
    pub text: String,
}

/// A point's own marker scale and rotations; `None` takes the default
/// (scale 1, rotation 0).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct PointOverrides {
    pub xy_scale: Option<f64>,
    pub z_scale: Option<f64>,
    /// Marker rotation, radians.
    pub rotation: Option<f64>,
    /// Label rotation, radians.
    pub label_rotation: Option<f64>,
}

/// Slots of the database holding [`PointOverrides`], in its field order.
pub(super) const OVERRIDE_SLOTS: [usize; 4] = [1, 2, 3, 11];
/// Slots of the database holding [`CogoPoint::label_offsets`] and
/// [`CogoPoint::leader_attachment`].
pub(super) const LABEL_OFFSET_SLOT: usize = 8;
/// Slot of the database holding [`CogoPoint::label_text_overrides`].
pub(super) const LABEL_TEXT_SLOT: usize = 9;
pub(super) const LEADER_SLOT: usize = 12;

/// An unchanged point's marker word.
pub(super) const RECORD_MARKER: u16 = 0x0420;

impl PointOverrides {
    pub(super) fn get(&self, slot: usize) -> Option<f64> {
        match slot {
            1 => self.xy_scale,
            2 => self.z_scale,
            3 => self.rotation,
            11 => self.label_rotation,
            _ => None,
        }
    }

    fn set(&mut self, slot: usize, v: f64) {
        match slot {
            1 => self.xy_scale = Some(v),
            2 => self.z_scale = Some(v),
            3 => self.rotation = Some(v),
            11 => self.label_rotation = Some(v),
            _ => {}
        }
    }
}

impl CogoPoint {
    /// The full description: the raw description in the point's
    /// description format (`$*` the whole raw description, `$0`…`$9` its
    /// words, none past the last), else the raw description. "MH1" under
    /// "MANHOLE $1" reads "MANHOLE ", "TREE OAK" under "$0 KEY" reads
    /// "TREE KEY" (both as the application shows them).
    pub fn full_description(&self) -> Option<String> {
        let Some(format) = &self.description_format else { return self.description.clone() };
        let raw = self.description.as_deref().unwrap_or("");
        let words: Vec<&str> = raw.split(' ').filter(|w| !w.is_empty()).collect();
        let mut out = String::new();
        let mut chars = format.chars().peekable();
        while let Some(c) = chars.next() {
            match (c, chars.peek().copied()) {
                ('$', Some('*')) => {
                    chars.next();
                    out.push_str(raw);
                }
                ('$', Some(d)) if d.is_ascii_digit() => {
                    chars.next();
                    out.push_str(words.get(d as usize - '0' as usize).copied().unwrap_or(""));
                }
                _ => out.push(c),
            }
        }
        Some(out)
    }
}

/// Value of a user-defined property.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum PropertyValue {
    Integer(i32),
    Double(f64),
    Boolean(bool),
    Text(String),
    /// The index of one of an enumeration property's choices.
    Choice(u32),
}

impl PropertyValue {
    /// Kind code of the property keys (`0x80000000 | code << 24 | serial`).
    pub fn code(&self) -> u32 {
        match self {
            Self::Integer(_) => 1,
            Self::Double(_) => 2,
            Self::Boolean(_) => 3,
            Self::Text(_) => 4,
            Self::Choice(_) => 13,
        }
    }

    /// Slot of the point database holding values of kind `code`.
    pub(super) fn slot(code: u32) -> Option<usize> {
        match code {
            1 | 13 => Some(7),
            2 => Some(4),
            3 => Some(5),
            4 => Some(6),
            _ => None,
        }
    }

    /// Reads a value of kind `code`; a text value takes the next text.
    pub(super) fn read(bits: &mut Bits<'_>, code: u32, texts: &mut dyn Iterator<Item = String>) -> Option<Self> {
        Some(match code {
            1 => Self::Integer(bits.bit_long()?),
            2 => Self::Double(bits.bit_double()?),
            3 => Self::Boolean(bits.raw_short_byte()? != 0),
            4 => Self::Text(texts.next()?),
            13 => Self::Choice(u32::try_from(bits.bit_long()?).ok()?),
            _ => return None,
        })
    }
}

/// A user-defined property of COGO points (`AECC_USER_DEFINED_ATTRIBUTE`):
///
/// ```text
/// BS 0x04BE, BL key, BL 0, BL 0, 3 bits 010      (a tree node without children)
/// BL key, default (integer BL, double BD, boolean RC, text: none,
///   choice: BL index), BL key
/// B use default, B bounded,
/// [bounded: BL code << 24 | 0x400000 if inclusive, lower,
///           BL code << 24 | 0x400000 if inclusive, upper]
/// [enumeration: BL n choices]
/// BL 0x4000806B, 3 bits 010
/// handles: hard pointer to itself
/// strings: key, "", key, [text default], key, the type-info class name,
///          [the n choices], name, description, classification name
/// ```
///
/// `key` is `0x80000000 | code << 24 | serial` with the code of
/// [`PropertyValue::code`] and a serial counted per kind over the drawing;
/// its text is 32 hexadecimal digits of an identifier and the name. Whole
/// numbers, doubles and booleans are bounded (by default by their full
/// range, ±1e24 for doubles), texts are not.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct UserProperty {
    /// Key text: identifier digits and name.
    pub key: String,
    pub name: String,
    pub description: String,
    /// Name of the classification holding the property.
    pub classification: String,
    pub default: PropertyValue,
    pub use_default: bool,
    /// Lower and upper bound, each with whether it is inclusive.
    pub bounds: Option<((PropertyValue, bool), (PropertyValue, bool))>,
    /// An enumeration's choices, in order (empty for the other kinds).
    pub choices: Vec<String>,
}

/// Inclusive flag of a bound word.
pub(super) const INCLUSIVE: u32 = 0x0040_0000;

/// Kind code of a property key.
pub(super) fn key_code(key: i32) -> u32 {
    (key as u32 >> 24) & 0x3F
}

pub(super) fn user_property(data: &[u8], start: usize, end: usize, strings: &[String]) -> Option<UserProperty> {
    let mut bits = Bits::new(data, start, end);
    (bits.bit_short()? == 0x04BE).then_some(())?;
    let key = bits.bit_long()?;
    (bits.bit_long()? == 0 && bits.bit_long()? == 0 && bits.bits_value(3)? == 0b010).then_some(())?;
    let code = key_code(key);
    (bits.bit_long()? == key).then_some(())?;
    // Texts: key, "", key, [text default], key, class name, name, description, classification.
    let mut texts = strings.iter().skip(3).cloned();
    let default = PropertyValue::read(&mut bits, code, &mut texts)?;
    (bits.bit_long()? == key).then_some(())?;
    let use_default = bits.bit()?;
    let bounds = if bits.bit()? {
        let mut bound = || -> Option<(PropertyValue, bool)> {
            let word = bits.bit_long()? as u32;
            (word & !INCLUSIVE == code << 24).then_some(())?;
            Some((PropertyValue::read(&mut bits, code, &mut std::iter::empty())?, word & INCLUSIVE != 0))
        };
        let lower = bound()?;
        Some((lower, bound()?))
    } else {
        None
    };
    let count = if code == 13 { usize::try_from(bits.bit_long()?).ok()? } else { 0 };
    bits.bit_long()?;
    (bits.bits_value(3)? == 0b010).then_some(())?;
    let rest: Vec<String> = texts.collect();
    let (choices, rest) = (rest.get(2..2 + count)?.to_vec(), [&rest[..2], &rest[2 + count..]].concat());
    let [_, _class, name, description, classification] = rest.as_slice() else {
        return None;
    };
    Some(UserProperty {
        key: strings.first()?.clone(),
        name: name.clone(),
        description: description.clone(),
        classification: classification.clone(),
        default,
        use_default,
        bounds,
        choices,
    })
}

/// Point number a COGO point entity refers to.
pub(super) fn entity_number(data: &[u8], start: usize, end: usize) -> Option<u32> {
    let mut bits = Bits::new(data, start, end);
    (bits.bit_short()? == 0x04BE).then_some(())?;
    u32::try_from(bits.bit_long()?).ok().filter(|n| *n > 0)
}

/// The marker word bits seen (see [`CogoPoint::marker_flags`]); the
/// record's layout does not change with them.
const RECORD_MARKER_BITS: u16 = 0x3E31;

/// Number, position and marker flags of a point record.
fn record(bits: &mut Bits<'_>) -> Option<(u32, Vector3, u16)> {
    (bits.bit_long()? == 1).then_some(())?;
    let position = Vector3::new(bits.bit_double()?, bits.bit_double()?, bits.bit_double()?);
    let number = u32::try_from(bits.bit_long()?).ok().filter(|n| *n > 0)?;
    let word = bits.bit_short()? as u16;
    (word & !RECORD_MARKER_BITS == 0).then_some(())?;
    Some((number, position, word ^ RECORD_MARKER))
}

fn numbers(bits: &mut Bits<'_>) -> Option<Vec<u32>> {
    let n = usize::try_from(bits.bit_long()?).ok().filter(|n| *n <= bits.remaining() / 2)?;
    (0..n).map(|_| u32::try_from(bits.bit_long()?).ok()).collect()
}

/// A property's values by point number (text values `None`).
type ValuesByNumber = Vec<(u32, Option<PropertyValue>)>;

/// The fields of a point database (see the module docs).
struct PointDatabase {
    records: Vec<(u32, Vector3, u16)>,
    styled: Vec<u32>,
    labelled: Vec<u32>,
    /// Points with a description format (their texts precede the names).
    tagged_leading: Vec<(u32, i32)>,
    named: Vec<(u32, i32)>,
    /// The text ids of the list after the names (the same names keyed by
    /// text).
    again: Vec<i32>,
    described: Vec<(u32, i32)>,
    /// Property values: (key, values by number; text values `None`).
    values: Vec<(i32, ValuesByNumber)>,
    /// Override slots: (slot, number, value).
    overrides: Vec<(usize, u32, f64)>,
    /// Slot 8: (number, dragged label components).
    label_offsets: Vec<(u32, Vec<(i32, Vector3)>)>,
    /// Slot 12: (number, leader attachment).
    leaders: Vec<(u32, i32)>,
    /// Slot 9: (number, justification of each overridden component).
    label_texts: Vec<(u32, Vec<i32>)>,
}

/// `BL k, k × { BL number, BL text tag }`: the numbers and tags.
fn tagged(bits: &mut Bits<'_>) -> Option<Vec<(u32, i32)>> {
    let k = usize::try_from(bits.bit_long()?).ok().filter(|n| *n <= bits.remaining() / 4)?;
    (0..k)
        .map(|_| {
            let number = u32::try_from(bits.bit_long()?).ok()?;
            Some((number, bits.bit_long()?))
        })
        .collect()
}

/// Whether a tag is a text id whose text the point database keeps: ids
/// with the top bit (`0x80000000 | n`). Other tags (seen: `0x0200D214` on a
/// point whose description the record holds no text for) have no text in
/// this record.
fn own_text(tag: i32) -> bool {
    tag as u32 & 0x8000_0000 != 0
}

/// The texts a tagged list holds: one per entry with its own text.
fn texts_in(list: &[(u32, i32)]) -> usize {
    list.iter().filter(|e| own_text(e.1)).count()
}

/// Index among `list`'s texts of `number`'s text, when it has one.
fn text_of(list: &[(u32, i32)], number: u32) -> Option<usize> {
    let i = list.iter().position(|e| e.0 == number)?;
    own_text(list[i].1).then(|| texts_in(&list[..i]))
}

fn database(bits: &mut Bits<'_>) -> Option<PointDatabase> {
    (bits.bit_short()? == 0x04BE).then_some(())?;
    (bits.bit_long()? == 34 && bits.bit_long()? == 0 && bits.bit_long()? == 0).then_some(())?;
    bits.skip(3)?;
    let count = usize::try_from(bits.bit_long()?).ok().filter(|n| n * 44 <= bits.remaining())?;
    let records = (0..count).map(|_| record(bits)).collect::<Option<Vec<_>>>()?;
    let styled = numbers(bits)?;
    let labelled = numbers(bits)?;
    let tagged_leading = tagged(bits)?;
    let named = tagged(bits)?;
    // The same names keyed by text: { BL tag, BL number }.
    let k = usize::try_from(bits.bit_long()?).ok().filter(|n| *n <= bits.remaining() / 4)?;
    let mut again = Vec::with_capacity(k);
    for _ in 0..k {
        again.push(bits.bit_long()?);
        bits.bit_long()?;
    }
    let described = tagged(bits)?;
    let mut values = Vec::new();
    let mut overrides = Vec::new();
    let mut label_offsets = Vec::new();
    let mut leaders = Vec::new();
    let mut label_texts = Vec::new();
    for slot in 0..13 {
        if slot == LABEL_OFFSET_SLOT {
            for _ in 0..bits.bit_long()? {
                let number = u32::try_from(bits.bit_long()?).ok()?;
                let k = usize::try_from(bits.bit_long()?).ok().filter(|k| *k <= bits.remaining() / 8)?;
                let list = (0..k)
                    .map(|_| Some((bits.bit_long()?, Vector3::new(bits.bit_double()?, bits.bit_double()?, bits.bit_double()?))))
                    .collect::<Option<Vec<_>>>()?;
                label_offsets.push((number, list));
            }
            continue;
        }
        if slot == LABEL_TEXT_SLOT {
            for _ in 0..bits.bit_long()? {
                let number = u32::try_from(bits.bit_long()?).ok()?;
                let k = usize::try_from(bits.bit_long()?).ok().filter(|k| *k <= bits.remaining() / 2)?;
                let list = (0..k).map(|_| bits.bit_long()).collect::<Option<Vec<_>>>()?;
                label_texts.push((number, list));
            }
            continue;
        }
        if slot == LEADER_SLOT {
            for _ in 0..bits.bit_long()? {
                let number = u32::try_from(bits.bit_long()?).ok()?;
                leaders.push((number, bits.bit_long()?));
            }
            continue;
        }
        if OVERRIDE_SLOTS.contains(&slot) {
            for _ in 0..bits.bit_long()? {
                let number = u32::try_from(bits.bit_long()?).ok()?;
                overrides.push((slot, number, bits.bit_double()?));
            }
            continue;
        }
        for _ in 0..bits.bit_long()? {
            let key = bits.bit_long()? & !0x4000_0000;
            let code = key_code(key);
            (PropertyValue::slot(code) == Some(slot)).then_some(())?;
            let count = bits.bit_long()?;
            let list = (0..count)
                .map(|_| {
                    let number = u32::try_from(bits.bit_long()?).ok()?;
                    let value = match code {
                        3 => Some(PropertyValue::Boolean(bits.bit()?)),
                        4 => None,
                        _ => Some(PropertyValue::read(bits, code, &mut std::iter::empty())?),
                    };
                    Some((number, value))
                })
                .collect::<Option<Vec<_>>>()?;
            values.push((key, list));
        }
    }
    Some(PointDatabase { records, styled, labelled, tagged_leading, named, again, described, values, overrides, label_offsets, leaders, label_texts })
}

/// Every point of a point database, in record order. `handles` and
/// `strings` are the record's references and texts in stream order.
pub(super) fn points(data: &[u8], start: usize, end: usize, handles: &[u64], strings: &[String]) -> Vec<CogoPoint> {
    let Some(db) = database(&mut Bits::new(data, start, end)) else {
        return Vec::new();
    };
    // Each value entry: its key text, then its text values.
    let formats = texts_in(&db.tagged_leading);
    let names = texts_in(&db.named);
    let again = db.again.iter().filter(|t| own_text(**t)).count();
    let text_base = 1 + formats + names + again + texts_in(&db.described);
    let mut texts = strings.iter().skip(text_base).cloned();
    let mut values: Vec<(String, Vec<(u32, PropertyValue)>)> = Vec::new();
    for (_, list) in &db.values {
        let Some(key) = texts.next() else { return Vec::new() };
        let mut entry = Vec::new();
        for (number, value) in list {
            match value.clone().or_else(|| texts.next().map(PropertyValue::Text)) {
                Some(v) => entry.push((*number, v)),
                None => return Vec::new(),
            }
        }
        values.push((key, entry));
    }
    // Slot 9: each override's component (after the class node) and text.
    let mut components = handles.iter().skip(db.styled.len() + db.labelled.len() + 1);
    let mut label_texts: Vec<(u32, Vec<LabelTextOverride>)> = Vec::new();
    for (number, justifications) in &db.label_texts {
        let mut list = Vec::new();
        for &justification in justifications {
            let (Some(&component), Some(text)) = (components.next(), texts.next()) else { return Vec::new() };
            list.push(LabelTextOverride { component, justification, text });
        }
        label_texts.push((*number, list));
    }
    let described_base = 1 + formats + names + again;
    let handle = |list: &[u32], offset: usize, number: u32| {
        list.iter().position(|n| *n == number).and_then(|i| handles.get(offset + i)).copied().unwrap_or(0)
    };
    db.records
        .iter()
        .map(|&(number, position, marker_flags)| CogoPoint {
            number,
            position,
            style: handle(&db.styled, 0, number),
            label_style: handle(&db.labelled, db.styled.len(), number),
            description: text_of(&db.described, number).and_then(|i| strings.get(described_base + i)).cloned(),
            name: text_of(&db.named, number).and_then(|i| strings.get(1 + formats + i)).cloned(),
            description_format: text_of(&db.tagged_leading, number).and_then(|i| strings.get(1 + i)).cloned(),
            properties: values
                .iter()
                .filter_map(|(key, list)| list.iter().find(|(n, _)| *n == number).map(|(_, v)| (key.clone(), v.clone())))
                .collect(),
            builtin_description: db.described.iter().find(|e| e.0 == number && !own_text(e.1)).map(|e| e.1 as u32),
            overrides: db.overrides.iter().filter(|o| o.1 == number).fold(PointOverrides::default(), |mut o, &(slot, _, v)| {
                o.set(slot, v);
                o
            }),
            marker_flags,
            label_offsets: db.label_offsets.iter().find(|e| e.0 == number).map(|e| e.1.clone()).unwrap_or_default(),
            leader_attachment: db.leaders.iter().find(|e| e.0 == number).map(|e| e.1),
            label_text_overrides: label_texts.iter().find(|e| e.0 == number).map(|e| e.1.clone()).unwrap_or_default(),
        })
        .collect()
}

/// Point numbers a point group holds, in record order.
pub(super) fn group_numbers(data: &[u8], start: usize, end: usize) -> Option<Vec<u32>> {
    group_record(data, start, end).map(|g| g.numbers)
}

/// How a point group applies the point property classifications.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum PointGroupClassification {
    None,
    All,
    /// The classification of this name.
    Custom(String),
}

/// What a point group overrides in the points it holds.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct PointGroupOverrides {
    /// The overriding point style (`AECC_POINT_STYLE`) when overridden.
    pub point_style: Option<u64>,
    /// The overriding point label style when overridden.
    pub label_style: Option<u64>,
    /// The fixed elevation when the elevation is overridden.
    pub elevation: Option<f64>,
    /// The raw description when it is overridden.
    pub raw_description: Option<String>,
    /// Whether the group's points are locked.
    pub locked: bool,
    pub classification: PointGroupClassification,
}

/// Classification word of a point group that applies none / all.
pub(super) const CLASSIFICATION_NONE: i32 = 87;
pub(super) const CLASSIFICATION_ALL: i32 = 0xEA7;

/// The fields of a point group record (see the module docs); the tail
/// fields only for the recent form.
pub(super) struct GroupRecord {
    pub flags: u8,
    pub run: u8,
    pub serial: Option<i32>,
    /// Bit span of the serial's `BL` in the record data.
    pub serial_span: Option<(usize, usize)>,
    pub numbers: Vec<u32>,
    pub tail: Option<GroupTail>,
}

pub(super) struct GroupTail {
    pub extents: (Vector3, Vector3),
    pub elevation: f64,
    pub raw_tag: i32,
    pub classification: i32,
    /// Position of the bits after the classification word.
    pub rest: usize,
}

pub(super) fn group_record(data: &[u8], start: usize, end: usize) -> Option<GroupRecord> {
    let mut bits = Bits::new(data, start, end);
    (bits.bit_short()? == 0x04BE).then_some(())?;
    bits.bit_long()?;
    for _ in 0..2 {
        let n = usize::try_from(bits.bit_long()?).ok().filter(|n| *n <= bits.remaining() / 2)?;
        for _ in 0..n {
            bits.bit_long()?;
        }
    }
    // The settings' BL 0 is the 2-bit form; `a` is written with its byte.
    let mut probe = Bits::new(data, bits.pos, end);
    if probe.bits_value(3)? == 0b101 {
        for _ in 0..probe.bits_value(8)? {
            key(&mut probe)?;
        }
        bits = probe;
    }
    let flags = u8::try_from(bits.bit_long()?).ok()?;
    let run = bits.bits_value(5)?;
    let recent = flags & !3 == 0;
    let (serial, serial_span) = if recent {
        bits.skip(6)?;
        let from = bits.pos;
        let serial = bits.bit_long()?;
        (Some(serial), Some((from, bits.pos)))
    } else {
        (None, None)
    };
    let n = usize::try_from(bits.bit_long()?).ok().filter(|n| n * 32 <= bits.remaining())?;
    let numbers = (0..n).map(|_| u32::try_from(bits.raw_long()?).ok()).collect::<Option<Vec<_>>>()?;
    let tail = recent
        .then(|| -> Option<GroupTail> {
            bits.skip(2)?;
            bits.bit_double()?;
            let mut v = || Some(Vector3::new(bits.bit_double()?, bits.bit_double()?, bits.bit_double()?));
            let extents = (v()?, v()?);
            Some(GroupTail { extents, elevation: bits.bit_double()?, raw_tag: bits.bit_long()?, classification: bits.bit_long()?, rest: bits.pos })
        })
        .flatten();
    Some(GroupRecord { flags, run, serial, serial_span, numbers, tail })
}

/// The overrides of a recent point group record; `handles` and `strings`
/// are the record's.
pub(super) fn group_overrides(data: &[u8], start: usize, end: usize, handles: &[u64], strings: &[String]) -> Option<PointGroupOverrides> {
    let g = group_record(data, start, end)?;
    let t = g.tail?;
    // name, description, "AeccImpPG" ("", "AeccImpAllPointsPG" for _All Points)
    let own = strings.iter().position(|s| s == "AeccImpPG" || s == "AeccImpAllPointsPG")? + 1;
    let mut texts = strings.iter().skip(own).cloned();
    let raw_text = if t.raw_tag != 0 { Some(texts.next()?) } else { None };
    let classification = match t.classification {
        CLASSIFICATION_NONE => PointGroupClassification::None,
        CLASSIFICATION_ALL => PointGroupClassification::All,
        k if k as u32 & 0x8000_0000 != 0 => PointGroupClassification::Custom(texts.next()?),
        _ => return None,
    };
    Some(PointGroupOverrides {
        point_style: (g.run & 0b01000 != 0).then(|| handles.get(1).copied()).flatten(),
        label_style: (g.run & 0b10000 != 0).then(|| handles.first().copied()).flatten(),
        elevation: (g.flags & 2 != 0).then_some(t.elevation),
        raw_description: raw_text.filter(|_| g.flags & 1 != 0),
        locked: g.run & 1 != 0,
        classification,
    })
}


#[cfg(test)]
mod tests {
    use super::*;

    fn bits_of(s: &str) -> Vec<u8> {
        let s: Vec<u8> = s.bytes().filter(|b| *b == b'0' || *b == b'1').collect();
        s.chunks(8).map(|c| c.iter().enumerate().fold(0u8, |a, (i, b)| a | ((b - b'0') << (7 - i)))).collect()
    }

    fn bl(v: u32) -> String {
        match v {
            0 => "10".into(),
            1..=255 => format!("01{v:08b}"),
            _ => format!(
                "00{}",
                v.to_le_bytes()
                    .iter()
                    .map(|b| format!("{b:08b}"))
                    .collect::<String>()
            ),
        }
    }

    fn bd(v: f64) -> String {
        format!("00{}", v.to_le_bytes().iter().map(|b| format!("{b:08b}")).collect::<String>())
    }

    #[test]
    fn point_database_maps_styles_and_descriptions_by_number() {
        // Two points; only point 7 has its own styles and a description.
        let bs_04be = "00 10111110 00000100";
        let bs_0420 = "00 00100000 00000100";
        let record = |p: [f64; 3], n: u32| format!("{} {}{}{} {} {bs_0420}", bl(1), bd(p[0]), bd(p[1]), bd(p[2]), bl(n));
        let s = [
            format!("{bs_04be} {}{}{} 010", bl(34), bl(0), bl(0)),
            format!("{} {} {}", bl(2), record([1.0, 2.0, 3.0], 9), record([100.0, 200.0, 10.0], 7)),
            format!("{}{} {}{}", bl(1), bl(7), bl(1), bl(7)),
            format!("{}{}{}", bl(0), bl(0), bl(0)),
            format!("{}{}{}", bl(1), bl(7), bl(0x8000_0001)),
            bl(0).repeat(13),
        ]
        .concat();
        let b = bits_of(&s);
        let len = s.bytes().filter(|c| *c == b'0' || *c == b'1').count();
        let points = points(&b, 0, len, &[0x68D, 0x690, 0x185], &["".into(), "TEST".into()]);
        assert_eq!(points.len(), 2);
        assert_eq!((points[0].number, points[0].style, points[0].label_style, points[0].description.as_deref()), (9, 0, 0, None));
        assert_eq!(points[1].position, Vector3::new(100.0, 200.0, 10.0));
        assert_eq!((points[1].style, points[1].label_style, points[1].description.as_deref()), (0x68D, 0x690, Some("TEST")));
    }

    #[test]
    fn a_description_tag_without_a_text_shifts_no_other_description() {
        // Measured: point 1's tag 0x0200D214 has no text in the record; the
        // texts that follow belong to points 2 and 3.
        let bs_04be = "00 10111110 00000100";
        let bs_0420 = "00 00100000 00000100";
        let record = |n: u32| format!("{} {}{}{} {} {bs_0420}", bl(1), bd(1.0), bd(2.0), bd(3.0), bl(n));
        let s = [
            format!("{bs_04be} {}{}{} 010", bl(34), bl(0), bl(0)),
            format!("{} {}{}{}", bl(3), record(1), record(2), record(3)),
            format!("{}{}{}{}{}", bl(0), bl(0), bl(0), bl(0), bl(0)),
            format!("{} {}{} {}{} {}{}", bl(3), bl(1), bl(0x0200_D214), bl(2), bl(0x8000_0B0A), bl(3), bl(0x8000_0B0B)),
            bl(0).repeat(13),
        ]
        .concat();
        let b = bits_of(&s);
        let len = s.bytes().filter(|c| *c == b'0' || *c == b'1').count();
        let points = points(&b, 0, len, &[0x185], &["".into(), "G1".into(), "G2".into()]);
        let descriptions: Vec<Option<&str>> = points.iter().map(|p| p.description.as_deref()).collect();
        assert_eq!(descriptions, [None, Some("G1"), Some("G2")]);
    }

    #[test]
    fn marker_and_label_overrides_and_builtin_ids_are_read() {
        // Measured: point 1 has scales 2 and 3 and rotations 30 and 45
        // degrees, point 2 a marker rotation of 1 radian; point 1's raw
        // description "A" is the built-in id 0x0200D214.
        let bs_04be = "00 10111110 00000100";
        let bs_0420 = "00 00100000 00000100";
        let record = |n: u32| format!("{} {}{}{} {} {bs_0420}", bl(1), bd(1.0), bd(2.0), bd(3.0), bl(n));
        let slot = |e: &[(u32, f64)]| format!("{}{}", bl(e.len() as u32), e.iter().map(|(n, v)| format!("{}{}", bl(*n), bd(*v))).collect::<String>());
        let (r30, r45) = (std::f64::consts::FRAC_PI_6, std::f64::consts::FRAC_PI_4);
        let s = [
            format!("{bs_04be} {}{}{} 010", bl(34), bl(0), bl(0)),
            format!("{} {}{}", bl(2), record(1), record(2)),
            format!("{}{}{}{}{}", bl(0), bl(0), bl(0), bl(0), bl(0)),
            format!("{} {}{} {}{}", bl(2), bl(1), bl(0x0200_D214), bl(2), bl(0x8000_0B09)),
            format!("{}{}{}{}", bl(0), slot(&[(1, 2.0)]), slot(&[(1, 3.0)]), slot(&[(1, r30), (2, 1.0)])),
            bl(0).repeat(7),
            format!("{}{}", slot(&[(1, r45)]), bl(0)),
        ]
        .concat();
        let b = bits_of(&s);
        let len = s.bytes().filter(|c| *c == b'0' || *c == b'1').count();
        let points = points(&b, 0, len, &[0x185], &["".into(), "B".into()]);
        assert_eq!(points[0].builtin_description, Some(0x0200_D214));
        assert_eq!(points[1].description.as_deref(), Some("B"));
        assert_eq!(points[0].overrides, PointOverrides { xy_scale: Some(2.0), z_scale: Some(3.0), rotation: Some(r30), label_rotation: Some(r45) });
        assert_eq!(points[1].overrides, PointOverrides { rotation: Some(1.0), ..Default::default() });
    }

    #[test]
    fn group_overrides_read_flags_and_tail() {
        // id 0x21, no lists; flags 3 (raw description and elevation), run
        // label + locked, 6 bits, serial 2, no numbers; 2 bits, BD 0,
        // extents, elevation 5, raw description tag, classification all.
        let s = [
            format!("00 10111110 00000100 {} {}{} 01 00000011 10001 100000 {} {}", bl(0x21), bl(0), bl(0), bl(2), bl(0)),
            format!("00 {} {}{}{}{}{}{}", bd(0.0), bd(1.0), bd(1.0), bd(1.0), bd(2.0), bd(2.0), bd(2.0)),
            format!("{} {} {}", bd(5.0), bl(0x8004_0001), bl(0xEA7)),
        ]
        .concat();
        let b = bits_of(&s);
        let len = s.bytes().filter(|c| *c == b'0' || *c == b'1').count();
        let strings: Vec<String> = ["G", "", "AeccImpPG", "XY"].map(String::from).to_vec();
        let o = group_overrides(&b, 0, len, &[0x690, 0x68D], &strings).unwrap();
        assert_eq!((o.label_style, o.point_style, o.elevation, o.raw_description.as_deref(), o.locked), (Some(0x690), None, Some(5.0), Some("XY"), true));
        assert_eq!(o.classification, PointGroupClassification::All);
        assert_eq!(group_record(&b, 0, len).unwrap().serial, Some(2));
    }

    #[test]
    fn user_property_and_point_values_read_by_kind() {
        let bs_04be = "00 10111110 00000100";
        let key = 0x8200_0001;
        let s = [
            format!("{bs_04be} {}{}{} 010 {}{}{}", bl(key), bl(0), bl(0), bl(key), bd(1.5), bl(key)),
            format!("1 1 {}{} {}{}", bl(0x0200_0000), bd(0.0), bl(0x0240_0000), bd(10.0)),
            format!("{} 010", bl(0x4000_806B)),
        ]
        .concat();
        let b = bits_of(&s);
        let len = s.bytes().filter(|c| *c == b'0' || *c == b'1').count();
        let t: Vec<String> = ["kP1", "", "kP1", "kP1", "AeccAttributeTypeInfoDouble", "P1", "d", "C1"].map(String::from).to_vec();
        let p = user_property(&b, 0, len, &t).unwrap();
        assert_eq!((p.key.as_str(), p.name.as_str(), p.description.as_str(), p.classification.as_str()), ("kP1", "P1", "d", "C1"));
        assert_eq!(p.default, PropertyValue::Double(1.5));
        assert_eq!(p.bounds, Some(((PropertyValue::Double(0.0), false), (PropertyValue::Double(10.0), true))));
        // One point (5) holding a boolean (slot 5, one bit) and a text (slot 6).
        let record = format!("{} {} {}{}{}{} 00 00100000 00000100", bl(1), bl(1), bd(1.0), bd(2.0), bd(3.0), bl(5));
        let s = [
            format!("{bs_04be} {}{}{} 010 {record}", bl(34), bl(0), bl(0)),
            bl(0).repeat(6),
            bl(0).repeat(5),
            format!("{} {} {} {} 1", bl(1), bl(0xC300_0001), bl(1), bl(5)),
            format!("{} {} {} {}", bl(1), bl(0xC400_0001), bl(1), bl(5)),
            bl(0).repeat(6),
        ]
        .concat();
        let b = bits_of(&s);
        let len = s.bytes().filter(|c| *c == b'0' || *c == b'1').count();
        let points = points(&b, 0, len, &[0x185], &["".into(), "kB1".into(), "kS1".into(), "xy".into()]);
        assert_eq!(points[0].properties, vec![("kB1".into(), PropertyValue::Boolean(true)), ("kS1".into(), PropertyValue::Text("xy".into()))]);
    }

    #[test]
    fn choice_properties_read_their_choices() {
        let key = 0x8D00_0001;
        let s = format!("00 10111110 00000100 {}{}{} 010 {}{}{} 1 0 {} {} 010", bl(key), bl(0), bl(0), bl(key), bl(1), bl(key), bl(3), bl(0x4000_806B));
        let b = bits_of(&s);
        let len = s.bytes().filter(|c| *c == b'0' || *c == b'1').count();
        let t: Vec<String> = ["kE1", "", "kE1", "kE1", "AeccAttributeTypeInfoUserDefinedEnum", "A", "B", "C", "E1", "", "C1"].map(String::from).to_vec();
        let p = user_property(&b, 0, len, &t).unwrap();
        assert_eq!((p.default, p.choices, p.name.as_str(), p.bounds), (PropertyValue::Choice(1), vec!["A".to_string(), "B".into(), "C".into()], "E1", None));
        // Choices share the whole numbers' slot.
        assert_eq!(PropertyValue::slot(13), PropertyValue::slot(1));
    }

    #[test]
    fn group_numbers_follow_the_serial() {
        // Head without lists or settings, a = 0 (byte form), 5 + 6 bits,
        // serial 1, two numbers: 5 and 7.
        let s = "00 10111110 00000100 10 10 10 01 00000000 00000 100000 0100000001 0100000010
                 00000101 00000000 00000000 00000000 00000111 00000000 00000000 00000000";
        let b = bits_of(s);
        let len = s.bytes().filter(|c| *c == b'0' || *c == b'1').count();
        assert_eq!(group_numbers(&b, 0, len), Some(vec![5, 7]));
    }

    #[test]
    fn marker_flags_dragged_labels_and_leader_attachments_are_read() {
        // A Civil 3D 2026 point node (AC1032): 17 points, each with one
        // change (its raw description names it).
        let hex = [
        "9c01009c3f2a2f81122a488a0200000000004c53a000000000000815e8000000000004828a0202100220200000000006",
        "053a000000000000815e8000000000005028a0204100220200000000007453a000000000000815e8000000000005828a",
        "02061002202000000000008542000000000000815e8000000000006028a0208100220200000000001c54200000000000",
        "0815e8000000000006828a020a1002202000000000030542000000000000815e8000000000007028a020c101a2020000",
        "00000044542000000000000815e8000000000007828a020e1002202000000000058542000000000000815e8000000000",
        "00002920210000220200000000006c542000000000000815e800000000000082920212180220200000000000054a0000",
        "00000000815e800000000000102920214100220200000000001454a000000000000815e8000000000001829202161002",
        "20200000000002854a000000000000815e800000000000202920218101220200000000003c54a000000000000815e800",
        "00000000028292021a100a20200000000005054a000000000000815e80000000000030292021c1002202000000000064",
        "54a000000000000815e80000000000038292021e100220200000000007854a000000000000815e800000000000402920",
        "220100220200000000000c552000000000000815e8000000000004829202229022280a0481a0882a0c83a1084a1485a1",
        "886a1c87a2088a2280a0481a0882a0c83a1084a1485a1886a1c87a2088d488a021d0580402041d8580402061e0580402",
        "081e85804020a1f05804020c1f85804020e2005804021020858040212210580402142185804021622058040218228580",
        "4021a2305804021c2385804021e240580402202485804022225058040480a1e000000000000022020288000000000000",
        "0088080a1c000000000000701fd520a812029f800000000000028800000000000000220481a029f80000000000003d80",
        "0000000000007a1fc822029f800000000000048800000000000000a60482a029f8000000000000288000000000000002",
        "204832029f800000000000028800000000000000220548120a000000000000701fa14000000000000701fa0483485d20",
        "e86009e009c00a800a4009e00980082a200290020802380188020a8800a40082008e00640082a2002900208023801980",
        "20a8800a40082008e00680082a2002900208023801a8021ea00074009200e6009800c200c400ca00d800a000d200dc00",
        "dc00ca00c8008828001d0024803980260030803100328036002b00348039803480310036003280214a00074009200e60",
        "09800de00c600d600ca00c80087a8001d0026003080310032803600290037803a0030803a00348037803700224a00074",
        "009800ca00c200c800ca00e4008200e800e800c200c600d000da00ca00dc00e8008b28001d0026003280308032003280",
        "39002a003080348036002b0034803980348031003480360034803a003c80224a00074009800ca00c200c800ca00e400a",
        "c00d200e600d200c400d200d800d200e800f2008828001d00268030803900358032803900290037803a0030803a00348",
        "037803700212a0007400a600c600c200d800ca00b000b2008428001d00298031803080360032802d0021aa0007400a60",
        "0d000de00ee00a800de00de00d800a800d200e0015819418b52248052248052248052248052248052248052248052248",
        "05224805224805224805224805224805224805224805224805224805224b95224b95224b95224b95224b95224b95224b",
        "95224b95224b95224b95224b95224b95224b95224b95224b95224b95224b9420c0af",
        ]
        .concat();
        let mut node = crate::classes::ToolsetObject::new("AECC_POINT_NODE", crate::types::Handle::new(0x2A0), crate::types::Handle::new(0x1));
        node.raw_dwg_data = Some((0..hex.len() / 2).map(|i| u8::from_str_radix(&hex[i * 2..i * 2 + 2], 16).unwrap()).collect());
        node.raw_dwg_handle_bits = 860;
        node.raw_dwg_version = Some(crate::types::DxfVersion::AC1032);
        let points = node.cogo_points();
        assert_eq!(points.len(), 17);
        let p = |n: u32| points.iter().find(|p| p.number == n).unwrap();
        assert_eq!(p(1).description.as_deref(), Some("CONTROL"));
        assert_eq!(p(17).description.as_deref(), Some("P:ShowToolTip"));
        assert_eq!(p(9).position, Vector3::new(3180.0, 4000.0, 72.25));
        let flags: Vec<u16> = [1, 6, 8, 9, 12, 13, 17].map(|n| p(n).marker_flags & !0x0001).to_vec();
        assert_eq!(flags, [0, 0x3000, 0x0020, 0x0010, 0x2000, 0x1000, 0x0400]);
        let offsets: Vec<Vec<(i32, Vector3)>> = (2..=6).map(|n| p(n).label_offsets.clone()).collect();
        let v = |x, y| vec![(63, Vector3::new(x, y, 0.0))];
        assert_eq!(offsets, [v(5.0, 2.5), v(-7.5, 1.25), v(10.0, -5.0), v(5.0, 2.5), v(5.0, 2.5)]);
        assert!(p(1).label_offsets.is_empty());
        assert_eq!((p(6).leader_attachment, p(11).leader_attachment, p(1).leader_attachment), (Some(0), Some(0), None));
        assert_eq!(p(10).overrides.label_rotation, Some(0.5));
    }

    fn node(hex: &str, handle_bits: i64) -> crate::classes::ToolsetObject {
        let mut node = crate::classes::ToolsetObject::new("AECC_POINT_NODE", crate::types::Handle::new(0x2A0), crate::types::Handle::new(0x1));
        node.raw_dwg_data = Some((0..hex.len() / 2).map(|i| u8::from_str_radix(&hex[i * 2..i * 2 + 2], 16).unwrap()).collect());
        node.raw_dwg_handle_bits = handle_bits;
        node.raw_dwg_version = Some(crate::types::DxfVersion::AC1032);
        node
    }

    #[test]
    fn pinned_labels_and_label_text_overrides_are_read() {
        // Civil 3D 2026 point nodes (AC1032, issue #1036): point 3's label
        // is pinned; point 2's "Point Description" component (24BA) has its
        // text, then only its justification (Right), overridden.
        let pinned = [
            "9c01009c382a2f81122a48220200000000004c53a000000000000815e8000000000004828a0202100220200000000006",
            "053a000000000000815e8000000000005028a0204100220200000000007453a000000000000815e8000000000005828a",
            "02061006202000000000008542000000000000815e8000000000006028a0208100220880a0481a088220281206825482",
            "202498580402044a0580402064a8580402084b0580405555204812029f800000000000028800000000000000220481a0",
            "29f80000000001e54e80000000000022d7a00000000000160a2815520e86009e009c00a800a4009e00980083a2002900",
            "2080238023802280220020ca00092009c009c008a008800892800248027002700228022001680270027802a001680220",
            "029002080238023802280220045015062d4892014892014892014892014892e54892e54892e54892e508302b",
        ]
        .concat();
        let points = node(&pinned, 234).cogo_points();
        assert_eq!(points.iter().map(|p| p.number).collect::<Vec<_>>(), [1, 2, 3, 4]);
        let p = |n: u32| points.iter().find(|p| p.number == n).unwrap();
        assert_eq!(p(3).marker_flags & !0x0001, 0x0800);
        assert_eq!(p(3).label_offsets, vec![(63, Vector3::new(3065.0, 4002.5, 70.75))]);
        assert_eq!(p(2).label_offsets, vec![(63, Vector3::new(5.0, 2.5, 0.0))]);
        assert_eq!(p(4).marker_flags & !0x0001, 0);
        let text = [
            "9c01009c382a2f81122a48120200000000004c53a000000000000815e8000000000004828a0202100220200000000006",
            "053a000000000000815e8000000000005028a0204100220480a048120281548120249858040204528580405555480a04",
            "80a095483a180278027002a002900278026002149800820084008a0098005a00a8008a00b000a8008227802b0029001c",
            "003800d062d4892014892014892e54892e50830290892ebf",
        ]
        .concat();
        let justification = [
            "9c01009c382a2f81122a48120200000000004c53a000000000000815e8000000000004828a0202100220200000000006",
            "053a000000000000815e8000000000005028a0204100220480a048120281548120249858040204530580405555480a04",
            "80a0d5483a180278027002a002900278026002269800820084008a0098005a009400aa00a600a80092008c0092008600",
            "8200a80092009e009c015c00d062d4892014892014892e54892e50830290892ebf",
        ]
        .concat();
        for (hex, expected) in [(text, (4, "OVR8")), (justification, (6, ""))] {
            let points = node(&hex, 166).cogo_points();
            assert_eq!(points.len(), 2);
            let p = |n: u32| points.iter().find(|p| p.number == n).unwrap();
            assert!(p(1).label_text_overrides.is_empty());
            assert_eq!(p(2).label_text_overrides, vec![LabelTextOverride { component: 0x24BA, justification: expected.0, text: expected.1.into() }]);
        }
    }
}
