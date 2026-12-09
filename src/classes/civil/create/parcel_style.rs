//! A parcel style's Design, Section and Display settings
//! (`AECC_PARCEL_STYLE`: settings keys, then component lists — plan,
//! model, profile, section, then four hatch lists — then class data; see
//! [`crate::classes::civil::style`]).
//!
//! Keys (measured): 0x0300900D observe fill distance (byte), 0x0200900E
//! fill distance, 0x0400900A the parcel name template (a text), 0x1000900F
//! the section's parcel segments marker style (a reference). Components:
//! parcel segments and parcel area fill in plan and model, parcel segments
//! in section, then the area fill's hatch in plan and model.

use super::support::*;
use crate::classes::civil::alignment::KeyValue;
use crate::classes::civil::style::spans;
use crate::error::DxfError;
use crate::types::{Color, Handle};
use crate::CadDocument;

const OBSERVE_FILL: u32 = 0x0300_900D;
const FILL_DISTANCE: u32 = 0x0200_900E;
const NAME_TEMPLATE: u32 = 0x0400_900A;
const MARKER_STYLE: u32 = 0x1000_900F;

/// The name template a style made new takes (measured).
pub const NEW_PARCEL_NAME_TEMPLATE: &str = "<[167804933(2449)]> : <[16809985(2593|2803|2817)]>";

/// How a parcel style draws one component in one view direction.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ParcelStyleComponent {
    pub visible: bool,
    pub color: Color,
    pub layer: Handle,
    pub linetype: Handle,
    /// Lineweight in 0.01 mm; -1 ByLayer, -2 ByBlock, -3 default.
    pub lineweight: i16,
    pub linetype_scale: f64,
}

/// A hatch component's block: pattern type, scale, angle in radians, the
/// spacing of a user-defined pattern's lines, and its pattern's name.
#[derive(Debug, Clone, PartialEq)]
pub struct ParcelStyleHatch {
    pub kind: i32,
    pub scale: f64,
    pub angle: f64,
    pub spacing: f64,
    pub pattern: String,
}

/// A parcel style's settings outside its Information.
#[derive(Debug, Clone, PartialEq)]
pub struct ParcelStyleSettings {
    pub observe_fill: bool,
    pub fill_distance: f64,
    pub name_template: String,
    /// The section's parcel segments marker style (0: none).
    pub marker_style: Handle,
    /// Components by list: 0 plan, 1 model, 2 profile, 3 section, 4-7
    /// hatch lists (with their hatch block).
    pub lists: Vec<Vec<(ParcelStyleComponent, Option<ParcelStyleHatch>)>>,
}

/// Index of a key's text among the record's texts: the name and the
/// description, then the key texts (type 4) in key order.
fn text_index(keys: &[(u32, KeyValue, usize, usize)], key: u32) -> Option<usize> {
    keys.iter().filter(|k| k.0 >> 24 == 0x04).position(|k| k.0 == key).map(|i| 2 + i)
}

fn reference_index(keys: &[(u32, KeyValue, usize, usize)], header: usize, key: u32) -> Option<usize> {
    keys.iter().filter(|k| KeyValue::has_reference(k.0)).position(|k| k.0 == key).map(|i| header + i)
}

/// A parcel style's settings (see [`ParcelStyleSettings`]).
pub fn parcel_style_settings(doc: &CadDocument, style: Handle) -> Option<ParcelStyleSettings> {
    let o = object(doc, style).filter(|o| o.dxf_name == "AECC_PARCEL_STYLE")?;
    let (data, start, end) = o.main_stream()?;
    let s = spans(data, start, end)?;
    let d = o.decode();
    let key = |k: u32| s.keys.iter().find(|x| x.0 == k).map(|x| &x.1);
    let observe_fill = matches!(key(OBSERVE_FILL), Some(KeyValue::Byte(1)));
    let fill_distance = match key(FILL_DISTANCE) {
        Some(KeyValue::Double(v)) => *v,
        _ => 0.0,
    };
    let name_template = text_index(&s.keys, NAME_TEMPLATE).and_then(|i| d.strings.get(i)).cloned().unwrap_or_default();
    let marker_style = reference_index(&s.keys, s.header, MARKER_STYLE).and_then(|i| d.handles.get(i)).map_or(Handle::new(0), |h| Handle::new(*h));
    // Two texts per component at the end of the texts; a hatch component
    // names its pattern in one of them.
    let count = s.components.len();
    let texts = d.strings.len().checked_sub(2 * count)?;
    let mut lists = vec![Vec::new(); 8];
    for (k, c) in s.components.iter().enumerate() {
        let t = d.handles.get(s.refs + 3 * k..s.refs + 3 * k + 3)?;
        let pattern = [texts + 2 * k, texts + 2 * k + 1].iter().filter_map(|i| d.strings.get(*i)).find(|t| !t.is_empty()).cloned().unwrap_or_default();
        lists[c.list].push((
            ParcelStyleComponent { visible: c.visible, color: c.color, layer: Handle::new(t[0]), linetype: Handle::new(t[1]), lineweight: c.lineweight, linetype_scale: c.linetype_scale },
            c.hatch.map(|h| ParcelStyleHatch { kind: h.0, scale: h.1, angle: h.2, spacing: h.3, pattern }),
        ));
    }
    Some(ParcelStyleSettings { observe_fill, fill_distance, name_template, marker_style, lists })
}

/// The CMC color word of a component record.
fn color_word(c: Color) -> u32 {
    match c {
        Color::ByLayer => 0xC000_0000,
        Color::ByBlock => 0xC100_0000,
        Color::None => 0xC800_0000,
        other => match other.index() {
            Some(i) => 0xC300_0000 | u32::from(i),
            None => {
                let (r, g, b) = other.rgb().unwrap_or((255, 255, 255));
                0xC200_0000 | u32::from(r) << 16 | u32::from(g) << 8 | u32::from(b)
            }
        },
    }
}

/// A run of the rewritten record: original bits or a new field.
enum Piece {
    Bits(usize, usize),
    Bit(bool),
    Long(i32),
    Short(i16),
    Double(f64),
    Byte(u8),
}

/// Writes `settings` to the parcel style `style` (the components it
/// names: as many, in the same lists, as the style has), the last
/// modifier `user` at `now` (UTC seconds since 1970).
pub fn set_parcel_style_settings(doc: &mut CadDocument, style: Handle, settings: &ParcelStyleSettings, user: &str, now: f64) -> Result<(), DxfError> {
    let bad = || invalid("not a parcel style this crate writes");
    let o = object(doc, style).filter(|o| o.dxf_name == "AECC_PARCEL_STYLE").ok_or_else(bad)?;
    let (data, start, end) = o.main_stream().ok_or_else(bad)?;
    let (_, fstart, _) = fields_of(o).ok_or_else(bad)?;
    let s = spans(data, start, end).ok_or_else(bad)?;
    if !(settings.fill_distance.is_finite() && settings.fill_distance >= 0.0) {
        return Err(invalid("the fill distance must be a number from 0"));
    }
    let mut refs = refs_of(o).ok_or_else(bad)?;
    let mut strings = o.decode().strings;
    let flat: Vec<&(ParcelStyleComponent, Option<ParcelStyleHatch>)> = settings.lists.iter().flatten().collect();
    if flat.len() != s.components.len() || s.components.iter().zip(&flat).any(|(c, n)| c.hatch.is_some() != n.1.is_some()) {
        return Err(invalid("the components do not match the style's"));
    }
    let mut pieces: Vec<Piece> = Vec::new();
    let mut at = fstart;
    let copy_to = |pieces: &mut Vec<Piece>, to: usize, at: &mut usize| {
        pieces.push(Piece::Bits(*at, to));
        *at = to;
    };
    for (key, _, vs, ve) in &s.keys {
        let value = match *key {
            OBSERVE_FILL => Piece::Byte(u8::from(settings.observe_fill)),
            FILL_DISTANCE => Piece::Double(settings.fill_distance),
            _ => continue,
        };
        copy_to(&mut pieces, *vs, &mut at);
        pieces.push(value);
        at = *ve;
    }
    for (c, (n, hatch)) in s.components.iter().zip(&flat) {
        // index BL, tag 4 x BS, B visible, BS, BL color, RC, BS lineweight,
        // BD linetype scale, 4 x BL.
        let mut b = super::super::bits::Bits::new(data, c.start, end);
        b.bit_long().ok_or_else(bad)?;
        for _ in 0..4 {
            b.bit_short().ok_or_else(bad)?;
        }
        copy_to(&mut pieces, b.pos, &mut at);
        pieces.push(Piece::Bit(n.visible));
        b.bit().ok_or_else(bad)?;
        at = b.pos;
        b.bit_short().ok_or_else(bad)?;
        copy_to(&mut pieces, b.pos, &mut at);
        pieces.push(Piece::Long(color_word(n.color) as i32));
        b.bit_long().ok_or_else(bad)?;
        at = b.pos;
        b.raw_short_byte().ok_or_else(bad)?;
        copy_to(&mut pieces, b.pos, &mut at);
        pieces.push(Piece::Short(n.lineweight));
        pieces.push(Piece::Double(n.linetype_scale));
        b.bit_short().ok_or_else(bad)?;
        b.bit_double().ok_or_else(bad)?;
        at = b.pos;
        if let (Some(h), Some((_, _, _, _, hs, _))) = (hatch, c.hatch) {
            // The hatch block: BL 80, BL type, BD scale, BD angle, B, BD
            // spacing, 10 bits.
            let mut b = super::super::bits::Bits::new(data, hs, end);
            b.bit_long().ok_or_else(bad)?;
            copy_to(&mut pieces, b.pos, &mut at);
            pieces.push(Piece::Long(h.kind));
            pieces.push(Piece::Double(h.scale));
            pieces.push(Piece::Double(h.angle));
            b.bit_long().ok_or_else(bad)?;
            b.bit_double().ok_or_else(bad)?;
            b.bit_double().ok_or_else(bad)?;
            at = b.pos;
            b.bit().ok_or_else(bad)?;
            copy_to(&mut pieces, b.pos, &mut at);
            pieces.push(Piece::Double(h.spacing));
            b.bit_double().ok_or_else(bad)?;
            at = b.pos;
        }
    }
    copy_to(&mut pieces, end, &mut at);
    for (k, (n, _)) in flat.iter().enumerate() {
        let i = s.refs + 3 * k;
        let r = refs.get_mut(i..i + 2).ok_or_else(bad)?;
        r[0].1 = n.layer.value();
        r[1].1 = n.linetype.value();
    }
    if let Some(i) = reference_index(&s.keys, s.header, MARKER_STYLE) {
        refs.get_mut(i).ok_or_else(bad)?.1 = settings.marker_style.value();
    }
    if let Some(i) = text_index(&s.keys, NAME_TEMPLATE) {
        *strings.get_mut(i).ok_or_else(bad)? = settings.name_template.clone();
    }
    if let Some(i) = text_index(&s.keys, 0x0400_1010) {
        *strings.get_mut(i).ok_or_else(bad)? = user.to_string();
    }
    let raw: Vec<bool> = (0..end).map(|p| data[p / 8] >> (7 - p % 8) & 1 == 1).collect();
    let ft = file_time_at(now);
    let modified = s.keys.iter().find(|k| k.0 == 0x1600_101F).map(|k| (k.2, k.3));
    rewrite_object(doc, style, |w| {
        for p in &pieces {
            match *p {
                Piece::Bits(a, b) => {
                    for q in a..b {
                        match modified {
                            Some((ms, _)) if (ms..ms + 64).contains(&q) => w.write_bit(ft >> ((7 - (q - ms) % 8) + 8 * ((q - ms) / 8)) & 1 == 1),
                            _ => w.write_bit(raw[q]),
                        }
                    }
                }
                Piece::Bit(v) => w.write_bit(v),
                Piece::Long(v) => w.write_bit_long(v),
                Piece::Short(v) => w.write_bit_short(v),
                Piece::Double(v) => w.write_bit_double(v),
                Piece::Byte(v) => bits(w, &format!("{v:08b}")),
            }
        }
    }, Body { refs, strings })
}

/// `secs` (UTC seconds since 1970) as a FILETIME.
fn file_time_at(secs: f64) -> u64 {
    ((secs + 11_644_473_600.0) * 1e7).round() as u64
}

/// A parcel style made new (Create New) in the collection of `source`,
/// the style selected when it is made: the settings a new style starts
/// from (measured) — fill distance observed at 5, the name template
/// [`NEW_PARCEL_NAME_TEMPLATE`], no section marker style, parcel segments
/// shown and the area fill hidden on layer 0 by layer with a by-block
/// linetype in plan and model, the segments by block with a by-layer
/// linetype in section — made and last changed by `user` at `now`; its
/// reference template is `source`.
pub fn add_new_parcel_style(doc: &mut CadDocument, source: Handle, name: &str, user: &str, now: f64) -> Result<Handle, DxfError> {
    let style = super::site::add_parcel_style(doc, source, name, "", user, user, now)?;
    let mut st = parcel_style_settings(doc, style).ok_or_else(|| invalid("not a parcel style this crate writes"))?;
    let zero = doc.layers.get("0").map_or(Handle::new(0), |l| l.handle);
    let lt = |n: &str| doc.line_types.get(n).map_or(Handle::new(0), |l| l.handle);
    let (by_block, by_layer) = (lt("ByBlock"), lt("ByLayer"));
    st.observe_fill = true;
    st.fill_distance = 5.0;
    st.name_template = NEW_PARCEL_NAME_TEMPLATE.to_string();
    st.marker_style = Handle::new(0);
    for (list, comps) in st.lists.iter_mut().enumerate() {
        for (k, (c, hatch)) in comps.iter_mut().enumerate() {
            *c = match (list, hatch.is_some()) {
                (_, true) => ParcelStyleComponent { visible: true, color: Color::ByBlock, layer: zero, linetype: by_block, lineweight: -2, linetype_scale: 1.0 },
                (3, _) => ParcelStyleComponent { visible: true, color: Color::ByBlock, layer: zero, linetype: by_layer, lineweight: -1, linetype_scale: 1.0 },
                _ => ParcelStyleComponent { visible: k == 0, color: Color::ByLayer, layer: zero, linetype: by_block, lineweight: -1, linetype_scale: 1.0 },
            };
        }
    }
    set_parcel_style_settings(doc, style, &st, user, now)?;
    // The reference template: the style selected when it was made.
    let o = object(doc, style).ok_or_else(|| invalid("parcel style lost"))?;
    let (data, start, end) = o.main_stream().ok_or_else(|| invalid("parcel style record cannot be read"))?;
    let own = spans(data, start, end).ok_or_else(|| invalid("parcel style record cannot be read"))?.refs - 1;
    let mut refs = refs_of(o).ok_or_else(|| invalid("parcel style references cannot be read"))?;
    let strings = o.decode().strings;
    let (_, fstart, fend) = fields_of(o).ok_or_else(|| invalid("parcel style record cannot be read"))?;
    let raw: Vec<bool> = (fstart..fend).map(|p| data[p / 8] >> (7 - p % 8) & 1 == 1).collect();
    refs.get_mut(own).ok_or_else(|| invalid("parcel style references cannot be read"))?.1 = source.value();
    rewrite_object(doc, style, |w| raw.iter().for_each(|b| w.write_bit(*b)), Body { refs, strings })?;
    Ok(style)
}
