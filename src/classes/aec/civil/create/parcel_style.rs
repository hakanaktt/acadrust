//! A parcel style's Design, Section and Display settings
//! (`AECC_PARCEL_STYLE`: settings keys, then component lists — plan,
//! model, profile, section, then four hatch lists — then class data; see
//! [`crate::classes::aec::civil::style`]).
//!
//! Keys (measured): 0x0300900D observe fill distance (byte), 0x0200900E
//! fill distance, 0x0400900A the parcel name template (a text), 0x1000900F
//! the section's parcel segments marker style (a reference). Components:
//! parcel segments and parcel area fill in plan and model, parcel segments
//! in section, then the area fill's hatch in plan and model.

use super::support::*;
use crate::classes::aec::civil::alignment::KeyValue;
use crate::classes::aec::civil::style::spans;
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

pub(super) fn reference_index(keys: &[(u32, KeyValue, usize, usize)], header: usize, key: u32) -> Option<usize> {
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
pub(super) fn color_word(c: Color) -> u32 {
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
#[derive(Clone, Copy)]
pub(super) enum Piece {
    Bits(usize, usize),
    Bit(bool),
    Long(i32),
    Short(i16),
    Double(f64),
    Byte(u8),
}

/// Writes `settings` to the parcel style `style` (the components it
/// names: as many, in the same lists, as the style has), the last
/// modifier `user` at `now` (UTC seconds since 1970). Proven against
/// application-saved single edits (Civil 3D 2027: the fill distance,
/// observe fill, name template, a plan component's color and a hatch
/// scale, each the application's own typed edit saved by the
/// application) — the edit's bits are the application's, the record's
/// other contents stand.
pub fn set_parcel_style_settings(doc: &mut CadDocument, style: Handle, settings: &ParcelStyleSettings, user: &str, now: f64) -> Result<(), DxfError> {
    if object(doc, style).map(|o| o.dxf_name.as_str()) != Some("AECC_PARCEL_STYLE") {
        return Err(invalid("not a parcel style this crate writes"));
    }
    write_style(doc, style, settings, None, &[], user, now)
}

/// A key's new value: a field, or a reference (`Ref`).
#[derive(Clone, Copy)]
pub(super) enum KeyEdit {
    Field(Piece),
    Ref(Handle),
}

/// Writes a style's components and keys (and, for a marker style, its
/// marker after the component lists); `extra` are other keys' new values
/// (those the record has).
pub(super) fn write_style(doc: &mut CadDocument, style: Handle, settings: &ParcelStyleSettings, marker: Option<&MarkerShape>, extra: &[(u32, KeyEdit)], user: &str, now: f64) -> Result<(), DxfError> {
    let bad = || invalid("not a parcel style this crate writes");
    let o = object(doc, style).ok_or_else(bad)?;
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
            k => match extra.iter().find(|e| e.0 == k) {
                Some((_, KeyEdit::Field(p))) => *p,
                _ => continue,
            },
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
    if let Some(m) = marker {
        // After the lists: BS kind, BD rotation, BD size, RC size type,
        // RC marker type, 3BD fixed scale, RC, BD, RC orientation.
        let mut b = super::super::bits::Bits::new(data, s.end, end);
        copy_to(&mut pieces, s.end, &mut at);
        pieces.push(Piece::Short(m.kind as i16));
        pieces.push(Piece::Double(m.rotation));
        pieces.push(Piece::Double(m.size));
        pieces.push(Piece::Byte(m.size_type));
        pieces.push(Piece::Byte(m.marker_type));
        m.fixed_scale.iter().for_each(|v| pieces.push(Piece::Double(*v)));
        b.bit_short().ok_or_else(bad)?;
        b.bit_double().ok_or_else(bad)?;
        b.bit_double().ok_or_else(bad)?;
        b.raw_short_byte().ok_or_else(bad)?;
        b.raw_short_byte().ok_or_else(bad)?;
        for _ in 0..3 {
            b.bit_double().ok_or_else(bad)?;
        }
        at = b.pos;
        b.raw_short_byte().ok_or_else(bad)?;
        b.bit_double().ok_or_else(bad)?;
        copy_to(&mut pieces, b.pos, &mut at);
        pieces.push(Piece::Byte(m.orientation));
        b.raw_short_byte().ok_or_else(bad)?;
        at = b.pos;
        if let Some(last) = refs.last_mut() {
            last.1 = m.symbol.value();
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
    for (key, edit) in extra {
        if let (KeyEdit::Ref(h), Some(i)) = (edit, reference_index(&s.keys, s.header, *key)) {
            refs.get_mut(i).ok_or_else(bad)?.1 = h.value();
        }
    }
    if let Some(i) = text_index(&s.keys, NAME_TEMPLATE) {
        *strings.get_mut(i).ok_or_else(bad)? = settings.name_template.clone();
    }
    if let Some(i) = text_index(&s.keys, 0x0400_1010) {
        *strings.get_mut(i).ok_or_else(bad)? = user.to_string();
    }
    // Two texts per component end the texts; a hatch component names its
    // pattern in the one that is not empty, the first when both are
    // (measured: the plan fill in the first, the model fill in the second).
    // Checked only when a pattern is written, so a style with no hatch
    // pattern saves as before.
    let texts = strings.len().checked_sub(2 * flat.len());
    for (k, (_, hatch)) in flat.iter().enumerate() {
        if let Some(h) = hatch.as_ref().filter(|h| !h.pattern.is_empty()) {
            let at = texts.ok_or_else(bad)? + 2 * k;
            let slot = if strings[at].is_empty() && !strings[at + 1].is_empty() { at + 1 } else { at };
            strings[slot] = h.pattern.clone();
        }
    }
    let raw: Vec<bool> = (0..end).map(|p| data[p / 8] >> (7 - p % 8) & 1 == 1).collect();
    let ft = file_time_at(now);
    let modified = s.keys.iter().find(|k| k.0 == 0x1600_101F).map(|k| (k.2, k.3));
    // The marker's "Leader stops at marker" byte, where the style has it.
    let leader = marker.and_then(|m| s.keys.iter().find(|k| k.0 == LEADER_STOPS && matches!(k.1, KeyValue::Byte(_)) && k.3 == k.2 + 8).map(|k| (k.2, u8::from(m.leader_stops))));
    rewrite_object(doc, style, |w| {
        for p in &pieces {
            match *p {
                Piece::Bits(a, b) => {
                    #[expect(clippy::needless_range_loop, reason = "`q` is a bit position matched against the modified and leader ranges; it indexes `raw` only outside them, and the pieces' bounds are not checked against its length")]
                    for q in a..b {
                        match modified {
                            Some((ms, _)) if (ms..ms + 64).contains(&q) => w.write_bit(ft >> ((7 - (q - ms) % 8) + 8 * ((q - ms) / 8)) & 1 == 1),
                            _ => match leader {
                                Some((ls, v)) if (ls..ls + 8).contains(&q) => w.write_bit(v >> (7 - (q - ls)) & 1 == 1),
                                _ => w.write_bit(raw[q]),
                            },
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

/// How a marker style draws its marker (its Marker page; measured with
/// the API's MarkerStyle on records the application wrote):
/// `kind` the custom marker (0 dot, 1 blank, 2 plus, 3 x, 4 vertical line)
/// plus 32 for a circle and 64 for a square around it; `size_type` 0
/// drawing scale, 1 relative to the screen, 2 absolute units, 3 fixed
/// scale; `marker_type` 0 a point, 1 the custom marker, 2 a block
/// (`symbol`, a block record), 3 a vertical line; `orientation` 0 the
/// object, 1 world coordinates, 2 the view. `leader_stops` is the
/// Summary page's "Leader stops at marker" (the style's key 0x0300520F, a
/// byte: measured 0 for No, 1 for Yes; a style without the key reads No).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MarkerShape {
    pub kind: u32,
    pub rotation: f64,
    pub size: f64,
    pub size_type: u8,
    pub marker_type: u8,
    pub fixed_scale: [f64; 3],
    pub orientation: u8,
    pub symbol: Handle,
    pub leader_stops: bool,
}

/// The marker style key "Leader stops at marker".
const LEADER_STOPS: u32 = 0x0300_520F;

/// A marker style's settings: its marker and its Marker component in
/// plan, model, profile and section.
#[derive(Debug, Clone, PartialEq)]
pub struct MarkerStyleSettings {
    pub marker: MarkerShape,
    pub lists: Vec<Vec<ParcelStyleComponent>>,
}

/// The settings of the marker style `style` (`AECC_ROADWAYMARKER_STYLE`).
pub fn marker_style_settings(doc: &CadDocument, style: Handle) -> Option<MarkerStyleSettings> {
    let o = object(doc, style).filter(|o| o.dxf_name == "AECC_ROADWAYMARKER_STYLE")?;
    let (data, start, end) = o.main_stream()?;
    let s = spans(data, start, end)?;
    let d = o.decode();
    let mut lists = vec![Vec::new(); 4];
    for (k, c) in s.components.iter().enumerate() {
        let t = d.handles.get(s.refs + 3 * k..s.refs + 3 * k + 3)?;
        lists.get_mut(c.list)?.push(ParcelStyleComponent { visible: c.visible, color: c.color, layer: Handle::new(t[0]), linetype: Handle::new(t[1]), lineweight: c.lineweight, linetype_scale: c.linetype_scale });
    }
    let mut b = super::super::bits::Bits::new(data, s.end, end);
    let kind = u32::try_from(b.bit_short()?).ok()?;
    let rotation = b.bit_double()?;
    let size = b.bit_double()?;
    let size_type = b.raw_short_byte()?;
    let marker_type = b.raw_short_byte()?;
    let fixed_scale = [b.bit_double()?, b.bit_double()?, b.bit_double()?];
    b.raw_short_byte()?;
    b.bit_double()?;
    let orientation = b.raw_short_byte()?;
    let symbol = Handle::new(d.handles.last().copied().unwrap_or(0));
    let leader_stops = matches!(s.keys.iter().find(|k| k.0 == LEADER_STOPS).map(|k| &k.1), Some(KeyValue::Byte(b)) if *b != 0);
    Some(MarkerStyleSettings { marker: MarkerShape { kind, rotation, size, size_type, marker_type, fixed_scale, orientation, symbol, leader_stops }, lists })
}

/// Writes `settings` to the marker style `style` (as many components, in
/// the same lists, as it has), the last modifier `user` at `now`.
pub fn set_marker_style_settings(doc: &mut CadDocument, style: Handle, settings: &MarkerStyleSettings, user: &str, now: f64) -> Result<(), DxfError> {
    if object(doc, style).map(|o| o.dxf_name.as_str()) != Some("AECC_ROADWAYMARKER_STYLE") {
        return Err(invalid("not a marker style this crate writes"));
    }
    if !(settings.marker.size.is_finite() && settings.marker.size > 0.0 && settings.marker.rotation.is_finite() && settings.marker.fixed_scale.iter().all(|v| v.is_finite())) {
        return Err(invalid("marker values must be numbers (size above 0)"));
    }
    let st = ParcelStyleSettings {
        observe_fill: false,
        fill_distance: 0.0,
        name_template: String::new(),
        marker_style: Handle::new(0),
        lists: settings.lists.iter().map(|l| l.iter().map(|c| (*c, None)).collect()).collect(),
    };
    write_style(doc, style, &st, Some(&settings.marker), &[], user, now)
}

/// A marker style made new (Create New) in the collection of `source`:
/// the settings a new style starts from (measured with the API's
/// MarkerStyles.Add) — a blank custom marker in a circle at 0.00254 by
/// drawing scale, no rotation, fixed scale 1, oriented to world
/// coordinates, shown in magenta on layer 0 by layer in every view —
/// made and last changed by `user` at `now`.
pub fn add_new_marker_style(doc: &mut CadDocument, source: Handle, name: &str, user: &str, now: f64) -> Result<Handle, DxfError> {
    let style = super::site::add_parcel_style(doc, source, name, "", user, user, now)?;
    let mut st = marker_style_settings(doc, style).ok_or_else(|| invalid("not a marker style this crate writes"))?;
    let zero = doc.layers.get("0").map_or(Handle::new(0), |l| l.handle);
    let by_layer = doc.line_types.get("ByLayer").map_or(Handle::new(0), |l| l.handle);
    st.marker = MarkerShape { kind: 33, rotation: 0.0, size: 0.00254, size_type: 0, marker_type: 1, fixed_scale: [1.0; 3], orientation: 1, symbol: Handle::new(0), leader_stops: false };
    for c in st.lists.iter_mut().flatten() {
        *c = ParcelStyleComponent { visible: true, color: Color::from_index(6), layer: zero, linetype: by_layer, lineweight: -1, linetype_scale: 1.0 };
    }
    set_marker_style_settings(doc, style, &st, user, now)?;
    Ok(style)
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

#[cfg(test)]
mod marker_tests {
    use super::*;
    use crate::types::DxfVersion;

    #[test]
    fn marker_style_settings_write_and_read_back() {
        let mut doc = CadDocument::new();
        doc.version = DxfVersion::AC1032;
        super::super::default_styles::ensure_site_styles(&mut doc).unwrap();
        let source = doc
            .objects
            .iter()
            .find_map(|(h, o)| match o {
                crate::objects::ObjectType::Civil(a) if a.dxf_name == "AECC_ROADWAYMARKER_STYLE" && marker_style_settings(&doc, *h).is_some() => Some(*h),
                _ => None,
            })
            .unwrap();
        let new = add_new_marker_style(&mut doc, source, "M", "u", 1.8e9).unwrap();
        let mut st = marker_style_settings(&doc, new).unwrap();
        assert_eq!((st.marker.kind, st.marker.size, st.marker.size_type, st.marker.marker_type, st.marker.orientation), (33, 0.00254, 0, 1, 1));
        assert!(st.lists.iter().flatten().all(|c| c.visible && c.color == Color::from_index(6)));
        st.marker = MarkerShape { kind: 67, rotation: 0.5, size: 2.0, size_type: 3, marker_type: 2, fixed_scale: [2.0, 3.0, 4.0], orientation: 2, symbol: Handle::new(0), leader_stops: false };
        st.lists[0][0].visible = false;
        set_marker_style_settings(&mut doc, new, &st, "u", 1.8e9).unwrap();
        assert_eq!(marker_style_settings(&doc, new).unwrap(), st);
    }
}

#[cfg(test)]
mod capture_tests {
    //! The captured application stages (Civil 3D 2027, 2026-12-12: single
    //! typed edits of the parcel style "Phase 1" on scratch copies of the
    //! tutorial corpus's Labels-Parcels.dwg, each saved by the
    //! application; see the lane's CAPTURE.md). The drawings stay on the
    //! capture host: no capture byte ships in the tree, the tests return
    //! without `PARCELSTYLE_CAP_DIR`.

    use super::*;
    use crate::classes::aec::civil::parcel_style_info;
    use crate::io::dwg::{DwgReader, DwgWriter};
    use crate::objects::ObjectType;
    use crate::types::DxfVersion;
    use std::path::Path;

    const USER: &str = "u";

    fn open(dir: &Path, name: &str) -> CadDocument {
        DwgReader::from_file(dir.join(format!("{name}.dwg"))).unwrap().read().unwrap()
    }

    fn phase_one(doc: &CadDocument) -> Handle {
        doc.objects
            .iter()
            .find_map(|(h, o)| match o {
                ObjectType::Civil(a) if a.dxf_name == "AECC_PARCEL_STYLE" && a.decode().strings.first().map(String::as_str) == Some("Phase 1") => Some(*h),
                _ => None,
            })
            .expect("the capture holds the parcel style Phase 1")
    }

    /// The style record: its field bits, its references (kind, handle)
    /// and its texts.
    fn record(doc: &CadDocument, style: Handle) -> (Vec<bool>, Vec<(u8, u64)>, Vec<String>) {
        let o = object(doc, style).unwrap();
        let (data, _start, _end) = o.main_stream().unwrap();
        let (_, fs, fe) = fields_of(o).unwrap();
        let bits: Vec<bool> = (fs..fe).map(|p| data[p / 8] >> (7 - p % 8) & 1 == 1).collect();
        let refs: Vec<(u8, u64)> = refs_of(o).unwrap().iter().map(|r| (r.0 as u8, r.1)).collect();
        (bits, refs, o.decode().strings)
    }

    /// The runs of bits two records differ in.
    fn runs(a: &[bool], b: &[bool]) -> Vec<(usize, usize)> {
        let mut runs = Vec::new();
        for (i, (x, y)) in a.iter().zip(b.iter()).enumerate() {
            if x != y {
                match runs.last_mut() {
                    Some((_, e)) if *e == i => *e = i + 1,
                    _ => runs.push((i, i + 1)),
                }
            }
        }
        runs
    }

    /// The modified/created stamp words of a style record (their field
    /// spans, in field coordinates).
    fn stamps(doc: &CadDocument, style: Handle) -> Vec<(usize, usize)> {
        let o = object(doc, style).unwrap();
        let (data, start, end) = o.main_stream().unwrap();
        let (_, fs, _) = fields_of(o).unwrap();
        spans(data, start, end)
            .unwrap()
            .keys
            .iter()
            .filter(|k| k.0 >> 24 == 0x16)
            .map(|k| (k.2.saturating_sub(fs), k.3.saturating_sub(fs)))
            .collect()
    }

    fn dir() -> Option<std::path::PathBuf> {
        std::env::var_os("PARCELSTYLE_CAP_DIR").map(std::path::PathBuf::from)
    }

    /// Every stage decodes, and the reader reads the value the
    /// application's typed edit set (and nothing else of the settings).
    #[test]
    fn parcelstyle_the_captured_stages_read_back() {
        let Some(dir) = dir() else { return };
        for stage in ["FILL", "OBSERVE", "TEMPLATE", "DISP", "HATCH"] {
            let doc = open(&dir, stage);
            let h = phase_one(&doc);
            let after = parcel_style_settings(&doc, h).unwrap();
            match stage {
                "FILL" => assert_eq!(after.fill_distance, 7.5),
                "OBSERVE" => assert!(after.observe_fill),
                "TEMPLATE" => assert_eq!(after.name_template, "ZZ <[16809985]> "),
                "DISP" => assert_eq!(after.lists[0][0].0.color, Color::from_index(30)),
                _ => assert_eq!(after.lists.iter().flatten().find(|(_, h)| h.is_some()).unwrap().1.as_ref().unwrap().scale, 2.0),
            }
            // The information (name, description, stamps) stands.
            assert_eq!(parcel_style_info(&doc, h).unwrap().name, "Phase 1");
        }
    }

    /// The writer's one-edit update of the application's baseline equals
    /// the application's edited record where the edit lives: the same
    /// changed bit runs with the same values, every other bit, reference
    /// and text carried. The style's stamp words and its last-modifier
    /// text are the writer's own values (the application's typed edit
    /// leaves its stamps and carries its stored modifier).
    #[test]
    fn parcelstyle_the_writer_edit_matches_the_application_edit() {
        let Some(dir) = dir() else { return };
        let base = open(&dir, "BASE");
        let hb = phase_one(&base);
        let base_bits = record(&base, hb).0;
        let base_strings = record(&base, hb).2;
        let windows = stamps(&base, hb);
        // The last-modifier text (key 04001010) among the record's texts.
        let (data, start, end) = object(&base, hb).unwrap().main_stream().unwrap();
        let keys = spans(data, start, end).unwrap().keys;
        let modifier = text_index(&keys, 0x0400_1010).expect("the record carries the modifier text");
        for stage in ["FILL", "OBSERVE", "TEMPLATE", "DISP", "HATCH"] {
            let mut doc = open(&dir, "BASE");
            doc.version = DxfVersion::AC1032;
            let h = phase_one(&doc);
            let mut settings = parcel_style_settings(&doc, h).unwrap();
            match stage {
                "FILL" => settings.fill_distance = 7.5,
                "OBSERVE" => settings.observe_fill = true,
                "TEMPLATE" => settings.name_template = "ZZ <[16809985]> ".into(),
                "DISP" => settings.lists[0][0].0.color = Color::from_index(30),
                _ => {
                    let (_, hatch) = settings.lists.iter_mut().flatten().find(|(_, h)| h.is_some()).unwrap();
                    hatch.as_mut().unwrap().scale = 2.0;
                }
            }
            set_parcel_style_settings(&mut doc, h, &settings, USER, 1.8e9).unwrap();
            let stage_doc = open(&dir, stage);
            let hs = phase_one(&stage_doc);
            let ours = record(&doc, h);
            let app = record(&stage_doc, hs);
            assert_eq!(ours.1, app.1, "{stage}: references");
            // Texts: the last modifier is the writer's own value.
            assert_eq!(ours.2[modifier], USER, "{stage}: the writer's own modifier");
            assert_eq!(app.2[modifier], base_strings[modifier], "{stage}: the application carries its modifier");
            for (i, (a, b)) in ours.2.iter().zip(app.2.iter()).enumerate() {
                if i != modifier {
                    assert_eq!(a, b, "{stage}: text {i}");
                }
            }
            // Bits: the application's changed runs, with the same values,
            // and nothing beside them but the stamp word the writer
            // re-times.
            let app_runs = runs(&base_bits, &app.0);
            let our_runs = runs(&base_bits, &ours.0);
            let timed = |r: &(usize, usize)| windows.iter().any(|(a, b)| r.0 >= *a && r.1 <= *b);
            for r in &app_runs {
                assert!(our_runs.contains(r), "{stage}: the application's run {r:?} is not among ours {our_runs:?}");
                assert!(!timed(r), "{stage}: the application's run {r:?} sits in a stamp word");
                for i in r.0..r.1 {
                    assert_eq!(ours.0[i], app.0[i], "{stage}: run {r:?} bit {i}");
                }
            }
            for r in &our_runs {
                assert!(app_runs.contains(r) || timed(r), "{stage}: our run {r:?} is neither the application's edit nor a stamp");
            }
        }
    }

    /// The written file re-opens with the written values.
    #[test]
    fn parcelstyle_the_written_edit_survives_a_file_roundtrip() {
        let Some(dir) = dir() else { return };
        let mut doc = open(&dir, "BASE");
        doc.version = DxfVersion::AC1032;
        let h = phase_one(&doc);
        let mut settings = parcel_style_settings(&doc, h).unwrap();
        settings.fill_distance = 7.5;
        set_parcel_style_settings(&mut doc, h, &settings, USER, 1.8e9).unwrap();
        let path = std::env::temp_dir().join(format!("parcelstyle-roundtrip-{}.dwg", std::process::id()));
        DwgWriter::write_to_file(&path, &doc).unwrap();
        let back = DwgReader::from_file(&path).unwrap().read().unwrap();
        std::fs::remove_file(&path).unwrap();
        let after = parcel_style_settings(&back, h).unwrap();
        assert_eq!(after.fill_distance, 7.5);
        assert_eq!(after.name_template, settings.name_template);
    }
}

#[cfg(test)]
mod marker_capture_tests {
    //! The captured application stage (Civil 3D 2027, 2026-12-12: the
    //! marker style "Basic"'s `MarkerSize` 0.1 → 0.03 on a scratch copy
    //! of the tutorial corpus's Labels-Parcels.dwg, saved by the
    //! application; see the lane's CAPTURE.md). No capture byte ships in
    //! the tree: the test returns without `MARKERSTYLE_CAP_DIR`.

    use super::*;
    use crate::io::dwg::{DwgReader, DwgWriter};
    use crate::objects::ObjectType;
    use crate::types::DxfVersion;
    use std::path::Path;

    fn open(dir: &Path, name: &str) -> CadDocument {
        DwgReader::from_file(dir.join(format!("{name}.dwg"))).unwrap().read().unwrap()
    }

    fn basic(doc: &CadDocument) -> Handle {
        doc.objects
            .iter()
            .find_map(|(h, o)| match o {
                ObjectType::Civil(a) if a.dxf_name == "AECC_ROADWAYMARKER_STYLE" && a.decode().strings.first().map(String::as_str) == Some("Basic") => Some(*h),
                _ => None,
            })
            .expect("the capture holds the marker style Basic")
    }

    fn record(doc: &CadDocument, style: Handle) -> (Vec<bool>, Vec<(u8, u64)>, Vec<String>) {
        let o = object(doc, style).unwrap();
        let (data, ..) = o.main_stream().unwrap();
        let (_, fs, fe) = fields_of(o).unwrap();
        let bits: Vec<bool> = (fs..fe).map(|p| data[p / 8] >> (7 - p % 8) & 1 == 1).collect();
        let refs: Vec<(u8, u64)> = refs_of(o).unwrap().iter().map(|r| (r.0 as u8, r.1)).collect();
        (bits, refs, o.decode().strings)
    }

    fn runs(a: &[bool], b: &[bool]) -> Vec<(usize, usize)> {
        let mut runs = Vec::new();
        for (i, (x, y)) in a.iter().zip(b.iter()).enumerate() {
            if x != y {
                match runs.last_mut() {
                    Some((_, e)) if *e == i => *e = i + 1,
                    _ => runs.push((i, i + 1)),
                }
            }
        }
        runs
    }

    /// The stage's value reads back, and the writer's one-edit update of
    /// the application's baseline equals the application's edited record:
    /// the same changed bit runs with the same values, every other bit,
    /// reference and text carried (the stamp words and the last-modifier
    /// text are the writer's own slots, as in the parcel style's proof),
    /// and the written file re-opens with the written value.
    #[test]
    fn markerstyle_the_writer_edit_matches_the_application_edit() {
        let Some(dir) = std::env::var_os("MARKERSTYLE_CAP_DIR").map(std::path::PathBuf::from) else { return };
        let base = open(&dir, "BASE");
        let hb = basic(&base);
        let before = marker_style_settings(&base, hb).unwrap();
        assert_eq!(before.marker.size, 0.1);
        let stage = open(&dir, "MARK");
        let hs = basic(&stage);
        assert_eq!(marker_style_settings(&stage, hs).unwrap().marker.size, 0.03);
        let base_rec = record(&base, hb);
        let app = record(&stage, hs);
        let mut doc = open(&dir, "BASE");
        doc.version = DxfVersion::AC1032;
        let h = basic(&doc);
        let mut settings = marker_style_settings(&doc, h).unwrap();
        settings.marker.size = 0.03;
        set_marker_style_settings(&mut doc, h, &settings, "u", 1.8e9).unwrap();
        let ours = record(&doc, h);
        assert_eq!(ours.1, app.1, "references");
        // The last modifier (key 04001010) is the writer's own value; the
        // application's typed edit carries its stored modifier.
        let (data, start, end) = object(&base, hb).unwrap().main_stream().unwrap();
        let keys = spans(data, start, end).unwrap().keys;
        let modifier = text_index(&keys, 0x0400_1010).expect("the record carries the modifier text");
        assert_eq!(ours.2[modifier], "u", "the writer's own modifier");
        assert_eq!(app.2[modifier], base_rec.2[modifier], "the application carries its modifier");
        for (i, (a, b)) in ours.2.iter().zip(app.2.iter()).enumerate() {
            if i != modifier {
                assert_eq!(a, b, "text {i}");
            }
        }
        let app_runs = runs(&base_rec.0, &app.0);
        let our_runs = runs(&base_rec.0, &ours.0);
        let o = object(&base, hb).unwrap();
        let (data, start, end) = o.main_stream().unwrap();
        let (_, fs, _) = fields_of(o).unwrap();
        let windows: Vec<(usize, usize)> = spans(data, start, end)
            .unwrap()
            .keys
            .iter()
            .filter(|k| k.0 >> 24 == 0x16)
            .map(|k| (k.2.saturating_sub(fs), k.3.saturating_sub(fs)))
            .collect();
        let timed = |r: &(usize, usize)| windows.iter().any(|(a, b)| r.0 >= *a && r.1 <= *b);
        for r in &app_runs {
            assert!(our_runs.contains(r), "the application's run {r:?} is not among ours {our_runs:?}");
            assert!(!timed(r), "the application's run {r:?} sits in a stamp word");
            for i in r.0..r.1 {
                assert_eq!(ours.0[i], app.0[i], "run {r:?} bit {i}");
            }
        }
        for r in &our_runs {
            assert!(app_runs.contains(r) || timed(r), "our run {r:?} is neither the application's edit nor a stamp");
        }
        // The written file re-opens with the written value.
        let path = std::env::temp_dir().join(format!("markerstyle-roundtrip-{}.dwg", std::process::id()));
        DwgWriter::write_to_file(&path, &doc).unwrap();
        let back = DwgReader::from_file(&path).unwrap().read().unwrap();
        std::fs::remove_file(&path).unwrap();
        assert_eq!(marker_style_settings(&back, h).unwrap().marker.size, 0.03);
    }
}
