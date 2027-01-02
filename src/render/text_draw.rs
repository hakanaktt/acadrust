//! Place SHX strokes for a single-line label.
//!
//! A label is drawn as one string ([`ShapeFont::run`]): the pen is carried
//! from a character to the next, two bytes pair into one big font shape, and
//! a character no font of the style has is the font's question mark, or
//! what stands in for it ([`place_label_with`]: the compile's fallback font).
//!
//! # Text that runs down the page
//!
//! A text style flagged vertical whose SHX font has vertical forms draws its
//! TEXT, ATTRIB and ATTDEF one character under the other, as AutoCAD does.
//! The font places each character from its top centre and leaves the pen at
//! the top centre of the next, so the insertion point is the top centre of
//! the first character. The rotation of the entity is the direction the text
//! runs in, which is why AutoCAD gives vertical text 270 degrees: the
//! letters stand upright at that angle and lie on their backs at 0.
//! Justification works along the column: left starts at the point, centre
//! and middle centre the column on it, right ends there, and aligned and fit
//! text runs from the insertion point to the alignment point. The vertical
//! justification (baseline, bottom, middle, top) is not applied: the column
//! already passes through the point. Width factor widens the characters
//! about the column, oblique slants each character on its own baseline, and
//! `%%u`, `%%o` and `%%k` draw no line beside a column.

use crate::entities::mtext_format::{TextLine, TextLineKind};
use crate::types::{Matrix3, Vector2, Vector3};

use super::mtext_layout::{OVERLINE_Y, STRIKE_Y, UNDERLINE_Y};
use super::shx::{ShapeFont, StandIn};

#[derive(Clone, Copy)]
pub(crate) struct GlyphLabel<'a> {
    pub text: &'a str,
    pub shape_number: Option<u16>,
    pub insertion: Vector3,
    pub alignment: Vector3,
    pub use_alignment: bool,
    pub height: f64,
    pub rotation: f64,
    pub width_factor: f64,
    pub oblique: f64,
    pub horizontal: u8,
    pub vertical: u8,
    pub normal: Vector3,
    pub backward: bool,
    pub upside_down: bool,
    /// `%%u`, `%%o` and `%%k` lines, by character index into `text`.
    pub lines: &'a [TextLine],
}

/// Where the ink of a label lies, in the units its strokes are in.
#[derive(Clone, Copy, Default)]
pub(crate) struct Ink {
    /// Lowest and highest ink over the baseline; `None` without ink.
    pub span: Option<(f64, f64)>,
    /// How far the font's descenders reach under the baseline.
    pub below: f64,
}

/// The strokes of `label` in `font`. `down` asks for text running down the
/// page, which the font gives when it has vertical forms.
pub(crate) fn place_label(
    font: &ShapeFont,
    label: &GlyphLabel<'_>,
    down: bool,
) -> Vec<Vec<Vector3>> {
    place_label_with(font, label, down, &mut |_| None).strokes
}

/// A label placed with stand-ins for the characters its SHX fonts lack.
pub(crate) struct Placed {
    /// The strokes, a stand-in's included.
    pub strokes: Vec<Vec<Vector3>>,
    /// Where each run of TrueType stand-ins begins, in the order of the
    /// text.
    pub slots: Vec<Slot>,
    /// How the label was placed ([`fit_between`]): the direction of its
    /// baseline and the factors on its width and on its height, 1 unless it
    /// is aligned or fit text.
    pub fit: (f64, f64, f64),
    /// A character no font of the style has and nothing stood in for: the
    /// font's question mark drew it, or nothing did.
    pub missing: bool,
    /// A stand-in drew a character, as strokes or in a slot.
    pub stood_in: bool,
}

/// A run of TrueType stand-in characters in a placed label: the characters
/// and the point their baseline starts at, placed as the label's strokes are
/// (justified, fitted, slanted, mirrored). A glyph run anchored there by its
/// left end, on the label's axes and with its slant, mirroring and
/// [fit](Placed::fit), takes the room the stand-ins were given.
pub(crate) struct Slot {
    pub text: String,
    pub start: Vector3,
}

/// [`place_label`], each character no SHX font of the style has drawn by
/// what `stand_in` gives for it ([`ShapeFont::run_with`]): an SHX stand-in
/// as strokes among the others, a TrueType one as a [`Slot`] the caller
/// fills with a glyph run. Middle text is centred on the ink of both. A
/// shape number and text that runs down the page take no stand-in.
pub(crate) fn place_label_with(
    font: &ShapeFont,
    label: &GlyphLabel<'_>,
    down: bool,
    stand_in: &mut dyn FnMut(char) -> Option<StandIn>,
) -> Placed {
    let width_factor = width_factor(label);
    let above = font.above();
    let mut local = Vec::new();
    let mut stops = Vec::new();
    // Each run of TrueType stand-ins: its text and where it starts and ends
    // along the baseline, in font units widened by the width factor.
    let mut slots: Vec<(String, f64, f64)> = Vec::new();
    let mut missing = false;
    let mut stood_in = false;
    // The lowest and highest ink of the stand-ins that have no strokes.
    let mut stood_ink = Vec::new();
    let cursor;
    if let Some(number) = label.shape_number {
        let (strokes, advance) = font
            .glyph_by_name(label.text)
            .filter(|_| !font.contains_number(number) && !label.text.is_empty())
            .unwrap_or_else(|| font.glyph(number));
        push_strokes(&mut local, &strokes, width_factor);
        cursor = advance * width_factor;
    } else {
        let down = down && font.has_vertical_forms();
        let run = font.run_with(label.text, down, stand_in);
        missing = run.glyphs.iter().any(|glyph| glyph.missing);
        stood_in = run.glyphs.iter().any(|glyph| glyph.stood_in);
        if down {
            return Placed {
                strokes: place_down(label, &run, above),
                slots: Vec::new(),
                fit: (label.rotation, 1.0, 1.0),
                missing,
                stood_in: false,
            };
        }
        for (glyph, ch) in run.glyphs.iter().zip(label.text.chars()) {
            stops.push(glyph.origin.x * width_factor);
            push_strokes(&mut local, &glyph.chains, width_factor);
            if let Some([_, bottom, _, top]) = glyph.ink {
                stood_ink.extend([bottom, top]);
            }
            if glyph.stood_in && glyph.chains.is_empty() {
                let start = glyph.origin.x * width_factor;
                let end = (glyph.origin.x + glyph.advance.x) * width_factor;
                match slots.last_mut() {
                    Some((text, _, last)) if (*last - start).abs() < 1e-9 => {
                        text.push(ch);
                        *last = end;
                    }
                    _ => slots.push((ch.to_string(), start, end)),
                }
            }
        }
        cursor = run.end.x * width_factor;
        stops.push(cursor);
    }
    let span =
        local
            .iter()
            .flatten()
            .map(|point| point.y)
            .chain(stood_ink)
            .fold(None, |span: Option<(f64, f64)>, y| {
                Some(span.map_or((y, y), |(low, high)| (low.min(y), high.max(y))))
            });
    push_lines(&mut local, label.lines, &stops, above);
    let below = if label.vertical == 1 {
        font.below()
    } else {
        0.0
    };
    // The start of each slot goes through the placement as a point after
    // the strokes, and comes back out of the end of what is placed.
    let strokes_count = local.len();
    for (_, start, _) in &slots {
        local.push(vec![Vector2::new(*start, 0.0)]);
    }
    let mut strokes = place_local(label, local, cursor, above, Ink { span, below });
    let marks = strokes.split_off(strokes_count);
    let slots = slots
        .into_iter()
        .zip(marks)
        .filter_map(|((text, _, _), mark)| {
            let start = mark.first().copied()?;
            Some(Slot { text, start })
        })
        .collect();
    Placed {
        strokes,
        slots,
        fit: fit_of(label, cursor, above),
        missing,
        stood_in,
    }
}

/// A run drawn down the page, placed as the module's notes say: the font's
/// downward direction is the label's rotation.
fn place_down(label: &GlyphLabel<'_>, run: &super::shx::ShapeRun, above: f64) -> Vec<Vec<Vector3>> {
    let unit = if label.height > 0.0 {
        label.height / above
    } else {
        1.0
    };
    let width_factor = width_factor(label);
    let slant = label.oblique.tan();
    // How long the column is, and how far it is moved back up its own length.
    let length = -run.end.y;
    let fitted = label.use_alignment && matches!(label.horizontal, 3 | 5);
    let back = match label.horizontal {
        1 | 4 => length * 0.5,
        2 => length,
        _ => 0.0,
    };
    let span = label.alignment - label.insertion;
    let reach = span.x.hypot(span.y);
    let (turn, along, across) = if fitted && reach > 1e-9 && length * unit > 1e-12 {
        let stretch = reach / (length * unit);
        let across = if label.horizontal == 3 { stretch } else { 1.0 };
        (span.y.atan2(span.x), stretch, across)
    } else {
        (label.rotation, 1.0, 1.0)
    };
    let anchor = anchor_of(label);
    let basis = Matrix3::arbitrary_axis(label.normal);
    let rotation = Matrix3::rotation_z(turn + std::f64::consts::FRAC_PI_2);
    let mut placed = Vec::new();
    for glyph in &run.glyphs {
        // The baseline of a character is a capital's height under its top.
        let baseline = glyph.origin.y - above;
        for chain in &glyph.chains {
            placed.push(
                chain
                    .iter()
                    .map(|point| {
                        let mut x = (point.x + (point.y - baseline) * slant) * width_factor;
                        if label.backward {
                            x = -x;
                        }
                        let y = point.y + back;
                        let local = Vector3::new(x * unit * across, y * unit * along, 0.0);
                        anchor + basis * (rotation * local)
                    })
                    .collect(),
            );
        }
    }
    placed
}

/// The `%%u`, `%%o` and `%%k` lines of a TrueType label, placed like its
/// glyphs. `advances` holds each character's advance at a height of 1, `ink`
/// the ink of the glyphs in heights.
pub(crate) fn place_lines(label: &GlyphLabel<'_>, advances: &[f64], ink: Ink) -> Vec<Vec<Vector3>> {
    let width_factor = width_factor(label);
    let mut stops = Vec::with_capacity(advances.len() + 1);
    let mut cursor = 0.0;
    for advance in advances {
        stops.push(cursor);
        cursor += advance * width_factor;
    }
    stops.push(cursor);
    let mut local = Vec::new();
    push_lines(&mut local, label.lines, &stops, 1.0);
    place_local(label, local, cursor, 1.0, ink)
}

/// One horizontal stroke per line, from the cursor at its first character to
/// the cursor after its last. `stops` holds the cursor before each character,
/// then the end.
fn push_lines(out: &mut Vec<Vec<Vector2>>, lines: &[TextLine], stops: &[f64], above: f64) {
    for line in lines {
        let (Some(&start), Some(&end)) = (stops.get(line.chars.start), stops.get(line.chars.end))
        else {
            continue;
        };
        let y = above
            * match line.kind {
                TextLineKind::Underline => UNDERLINE_Y,
                TextLineKind::Overline => OVERLINE_Y,
                TextLineKind::Strikethrough => STRIKE_Y,
            };
        out.push(vec![Vector2::new(start, y), Vector2::new(end, y)]);
    }
}

/// The point a label is laid out from. Aligned and fit text (3 and 5) runs
/// from its insertion point to the alignment point, so it starts at the former.
fn anchor_of(label: &GlyphLabel<'_>) -> Vector3 {
    if label.use_alignment && !matches!(label.horizontal, 3 | 5) {
        label.alignment
    } else {
        label.insertion
    }
}

/// How aligned (3) and fit (5) text of the natural width `advance` is drawn
/// between its two points: the direction of the baseline, the factor on its
/// width and the factor on its height. Aligned text keeps its proportions,
/// so both grow together; fit text keeps its height. `None` for any other
/// justification, and for points too close to give a direction.
pub(crate) fn fit_between(label: &GlyphLabel<'_>, advance: f64) -> Option<(f64, f64, f64)> {
    if !label.use_alignment || !matches!(label.horizontal, 3 | 5) || label.vertical != 0 {
        return None;
    }
    let span = label.alignment - label.insertion;
    let length = span.x.hypot(span.y);
    if length <= 1e-9 || advance <= 1e-12 {
        return None;
    }
    let stretch = length / advance;
    let rotation = span.y.atan2(span.x);
    Some(if label.horizontal == 3 {
        (rotation, stretch, stretch)
    } else {
        (rotation, stretch, 1.0)
    })
}

/// How far a label moves from its point for its justification, along and
/// across the baseline, in the units `cursor`, `above` and `ink` are in.
/// Middle (4) centres the ink between its lowest and highest point, where
/// middle centre (vertical 2) centres the capitals; bottom (vertical 1)
/// stands the descenders on the point, baseline (0) the letters.
pub(crate) fn justify(label: &GlyphLabel<'_>, cursor: f64, above: f64, ink: Ink) -> (f64, f64) {
    let shift_x = match label.horizontal {
        1 | 4 => -cursor * 0.5,
        2 => -cursor,
        _ => 0.0,
    };
    let shift_y = if label.horizontal == 4 {
        ink.span
            .map_or(-above * 0.5, |(low, high)| -(low + high) * 0.5)
    } else {
        match label.vertical {
            1 => ink.below,
            2 => -above * 0.5,
            3 => -above,
            _ => 0.0,
        }
    };
    (shift_x, shift_y)
}

/// [`fit_between`] for a run `cursor` long in font units whose cap height is
/// `above`: the label's own rotation and no stretch unless it is aligned or
/// fit text.
fn fit_of(label: &GlyphLabel<'_>, cursor: f64, above: f64) -> (f64, f64, f64) {
    let unit = if label.height > 0.0 {
        label.height / above
    } else {
        1.0
    };
    fit_between(label, cursor * unit).unwrap_or((label.rotation, 1.0, 1.0))
}

/// Justify `local`, strokes in font units on a run `cursor` long whose cap
/// height is `above`, and map them through the label's placement.
fn place_local(
    label: &GlyphLabel<'_>,
    local: Vec<Vec<Vector2>>,
    cursor: f64,
    above: f64,
    ink: Ink,
) -> Vec<Vec<Vector3>> {
    let unit = if label.height > 0.0 {
        label.height / above
    } else {
        1.0
    };
    let (mut shift_x, shift_y) = justify(label, cursor, above, ink);
    if label.backward {
        shift_x = -shift_x;
    }
    let (turn, stretch, grow) = fit_of(label, cursor, above);
    let anchor = anchor_of(label);
    let basis = Matrix3::arbitrary_axis(label.normal);
    let rotation = Matrix3::rotation_z(turn);
    let oblique = label.oblique.tan();
    local
        .into_iter()
        .map(|stroke| {
            stroke
                .into_iter()
                .map(|point| {
                    let mut x = point.x + shift_x;
                    let mut y = point.y + shift_y;
                    if label.backward {
                        x = -x;
                    }
                    if label.upside_down {
                        y = -y;
                    }
                    x += y * oblique;
                    let placed = Vector3::new(x * unit * stretch, y * unit * grow, 0.0);
                    anchor + basis * (rotation * placed)
                })
                .collect()
        })
        .collect()
}

fn width_factor(label: &GlyphLabel<'_>) -> f64 {
    if label.width_factor == 0.0 {
        1.0
    } else {
        label.width_factor
    }
}

/// Adds `strokes`, widened by the label's width factor about the start of
/// its baseline.
fn push_strokes(out: &mut Vec<Vec<Vector2>>, strokes: &[Vec<Vector2>], width_factor: f64) {
    for stroke in strokes {
        out.push(
            stroke
                .iter()
                .map(|point| Vector2::new(point.x * width_factor, point.y))
                .collect(),
        );
    }
}

pub(crate) fn quick_box(label: &GlyphLabel<'_>) -> Vec<Vector3> {
    let count = label.text.chars().count().max(1) as f64;
    let width = label.height * 0.6 * count * label.width_factor.abs().max(1.0);
    let height = label.height;
    let local = [
        Vector3::new(0.0, 0.0, 0.0),
        Vector3::new(width, 0.0, 0.0),
        Vector3::new(width, height, 0.0),
        Vector3::new(0.0, height, 0.0),
        Vector3::new(0.0, 0.0, 0.0),
    ];
    let basis = Matrix3::arbitrary_axis(label.normal);
    let rotation = Matrix3::rotation_z(label.rotation);
    let anchor = anchor_of(label);
    local
        .into_iter()
        .map(|point| anchor + basis * (rotation * point))
        .collect()
}

/// True for a letter of the Hebrew block or of its presentation forms.
pub(crate) fn is_hebrew(ch: char) -> bool {
    matches!(ch, '\u{0590}'..='\u{05FF}' | '\u{FB1D}'..='\u{FB4F}')
}

/// The bracket that faces the other way, for one that is drawn in a part of
/// the text that runs from right to left.
fn mirrored(ch: char) -> char {
    match ch {
        '(' => ')',
        ')' => '(',
        '[' => ']',
        ']' => '[',
        '{' => '}',
        '}' => '{',
        '<' => '>',
        '>' => '<',
        other => other,
    }
}

/// Reverses `chars[from..to]` and mirrors its brackets.
fn turn(chars: &mut [char], from: usize, to: usize) {
    let part = &mut chars[from..to];
    part.reverse();
    for ch in part {
        *ch = mirrored(*ch);
    }
}

/// `text`, which a drawing stores in the order it is read, in the order it
/// is drawn from left to right.
///
/// Only Hebrew is reordered, which needs no shaping. A text whose first
/// letter is Hebrew runs from right to left: it is reversed whole, and its
/// numbers and Latin words are put back in their own order. In any other
/// text each run of Hebrew words is reversed where it stands. Arabic is left
/// as it is stored: its letters would also need their contextual forms.
pub(crate) fn display_order(text: &str) -> std::borrow::Cow<'_, str> {
    if !text.chars().any(is_hebrew) {
        return std::borrow::Cow::Borrowed(text);
    }
    let mut chars: Vec<char> = text.chars().collect();
    let count = chars.len();
    // A number or a Latin word, with what joins its parts.
    let forward = |ch: char| ch.is_alphanumeric() && !is_hebrew(ch);
    let joins = |ch: char| matches!(ch, '.' | ',' | ':' | '/' | '-' | '+' | '%');
    // The ends of the parts for which `inner` holds, spaces and joining
    // marks between two of them included.
    let parts = |chars: &[char], inner: &dyn Fn(char) -> bool, joined: &dyn Fn(char) -> bool| {
        let mut found = Vec::new();
        let mut at = 0;
        while at < count {
            if !inner(chars[at]) {
                at += 1;
                continue;
            }
            let (from, mut to) = (at, at + 1);
            let mut ahead = to;
            while ahead < count && (inner(chars[ahead]) || joined(chars[ahead])) {
                ahead += 1;
                if inner(chars[ahead - 1]) {
                    to = ahead;
                }
            }
            found.push((from, to));
            at = to;
        }
        found
    };
    let first_letter = chars.iter().copied().find(|ch| ch.is_alphabetic());
    if first_letter.is_some_and(is_hebrew) {
        turn(&mut chars, 0, count);
        for (from, to) in parts(&chars, &forward, &|ch| joins(ch) || ch == ' ') {
            turn(&mut chars, from, to);
        }
    } else {
        let between = |ch: char| !ch.is_alphanumeric();
        for (from, to) in parts(&chars, &is_hebrew, &between) {
            turn(&mut chars, from, to);
        }
    }
    std::borrow::Cow::Owned(chars.into_iter().collect())
}

#[cfg(test)]
mod tests {
    use super::display_order;

    #[test]
    fn hebrew_is_turned_and_numbers_and_latin_words_keep_their_order() {
        for (stored, shown) in [
            ("ABC 12", "ABC 12"),
            ("אבג", "גבא"),
            ("אב גד", "דג בא"),
            ("אב 12.5 גד", "דג 12.5 בא"),
            ("אב (גד) 3/4", "3/4 (דג) בא"),
            ("אב DN 100 גד", "דג DN 100 בא"),
            ("AB אב גד CD", "AB דג בא CD"),
            ("12 אב", "בא 12"),
        ] {
            assert_eq!(display_order(stored), shown, "{stored}");
        }
        // Arabic is not reordered: it would need shaping as well.
        assert_eq!(display_order("سلام"), "سلام");
    }
}
