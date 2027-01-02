//! SHX and SHP shape fonts.
//!
//! These are the stroke fonts TEXT, SHAPE, and complex linetypes reference.
//! A missing text file is drawn with [`super::stroke_font`] by the compiler.
//! This module does not synthesize glyphs of its own, and a missing shape
//! file stays missing so linetype shapes are not replaced with letters.
//!
//! Compiled files are read by [`crate::shx`]; shape source text is compiled
//! to a `shapes 1.0` file first, so both go through the same interpreter.
//!
//! # Which shape draws a character
//!
//! Text is Unicode by the time it is drawn, and a font is numbered in one of
//! three ways. A unifont is numbered by code point. A shapes file is numbered
//! by the bytes of a code page, the drawing's (`$DWGCODEPAGE`): `č` is shape
//! 0xE8 in a drawing of `ANSI_1250`. A big font is numbered by the two bytes
//! a character has in an East Asian page that the file does not name:
//! Autodesk's own big fonts are known by file name (`bigfont`, `extfont` and
//! `extfont2` are Shift-JIS, `chineset` Big5, `gbcbig` GBK, `whgtxt`,
//! `whgdtxt`, `whtgtxt` and `whtmtxt` Korean, `special`, `spec_bar` and
//! `spec_sl` the drawing's page), any other takes the drawing's page when
//! that is a double-byte one, and is else tried in GBK, Big5, Shift-JIS and
//! Korean in turn for the first in which the character is a pair the font
//! has. A character goes to the big font when a known page makes it such a
//! pair, to the main font otherwise, and to a big font of a guessed page
//! only when the main font lacks it. What no font has is the question mark
//! of the font, as in AutoCAD ([`crate::shx::ShxFace::missing`]), unless the
//! caller gives a stand-in for it ([`ShapeFont::run_with`]).

use std::collections::HashMap;
use std::sync::Arc;

use crate::io::dxf::code_page::{try_encoding_from_code_page, LegacyEncoding};
use crate::shx::{ShxFace, ShxFaceGlyph, ShxFont, ShxKind, ShxStroke};
use crate::types::Vector2;

/// Largest step an arc of a glyph is cut into: 15 degrees.
const ARC_STEP: f64 = std::f64::consts::PI / 12.0;

/// The classic numbers of the degree, plus-minus and diameter signs in a
/// font numbered by bytes, where `%%d`, `%%p` and `%%c` take them from.
const DEGREE: u32 = 127;
const PLUS_MINUS: u32 = 128;
const DIAMETER: u32 = 129;

/// The pages a big font of unknown origin is tried in, in this order.
const GUESSED_PAGES: [&str; 4] = ["ansi_936", "ansi_950", "ansi_932", "ansi_949"];

/// Which double-byte page the codes of a big font are in. The file does not
/// say, so AutoCAD goes by the names of its own big fonts and by the drawing.
#[derive(Clone, Copy, Debug)]
pub(crate) enum BigPage {
    /// Known from the file's name or from the drawing's code page.
    Known(LegacyEncoding),
    /// Not known: a character goes to the first of [`GUESSED_PAGES`] in which
    /// it is a pair the font has.
    Guessed,
}

impl BigPage {
    /// The page of the big font `file`, in a drawing whose `$DWGCODEPAGE` is
    /// `drawing`: Autodesk's own big fonts by name, any other by the drawing
    /// when its page is a double-byte one.
    pub(crate) fn of(file: &str, drawing: &str) -> Self {
        let name = file.rsplit(['/', '\\']).next().unwrap_or(file);
        let stem = name.to_lowercase();
        let stem = stem.strip_suffix(".shx").unwrap_or(&stem);
        let named = match stem {
            "bigfont" | "extfont" | "extfont2" => Some("ansi_932"),
            "chineset" => Some("ansi_950"),
            "gbcbig" => Some("ansi_936"),
            "whgtxt" | "whgdtxt" | "whtgtxt" | "whtmtxt" => Some("ansi_949"),
            _ => None,
        };
        let page = named.unwrap_or(drawing).to_ascii_lowercase();
        let double = matches!(
            page.as_str(),
            "ansi_932" | "dos932" | "ansi_936" | "gb2312" | "ansi_949" | "korean" | "ansi_950"
                | "big5" | "dos950" | "johab"
        );
        // special.shx and its kin are read in the drawing's page, whatever it is.
        let special = matches!(stem, "special" | "spec_bar" | "spec_sl");
        match try_encoding_from_code_page(&page) {
            Some(encoding) if double || special => BigPage::Known(encoding),
            _ => BigPage::Guessed,
        }
    }
}

/// How a character finds its shape.
#[derive(Clone, Copy, Debug)]
enum Codes {
    /// A shape file: shapes have numbers and no characters.
    Numbers,
    /// A text font. `page` is the drawing's code page when the font is
    /// numbered by its bytes, none when it is numbered by code point.
    Text {
        page: Option<LegacyEncoding>,
        big: BigPage,
    },
}

/// The SHX fonts of one text style, or one shape file.
#[derive(Clone, Debug)]
pub(crate) struct ShapeFont {
    face: ShxFace,
    above: f64,
    below: f64,
    names: Arc<HashMap<String, u16>>,
    codes: Codes,
    /// [`Self::file`].
    file: String,
}

/// One character of a [`ShapeRun`].
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct ShapeGlyph {
    /// Its strokes, where the run put them.
    pub chains: Vec<Vec<Vector2>>,
    /// Where the pen was when the glyph began.
    pub origin: Vector2,
    /// How far the glyph moved the pen.
    pub advance: Vector2,
    /// No font of the style has the character: the question mark stands in,
    /// or nothing when the fonts have none.
    pub missing: bool,
    /// No font of the style has the character and a [`StandIn`] took its
    /// place: its strokes, or for a TrueType stand-in none and the room it
    /// takes.
    pub stood_in: bool,
    /// Where the ink of a stand-in without strokes lies ([`StandIn::ink`]),
    /// from the start of the string.
    pub ink: Option<[f64; 4]>,
}

/// What draws a character no SHX font of a style has, in its place in the
/// string ([`ShapeFont::run_with`]): the fallback font's glyph.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct StandIn {
    /// Its strokes in the style's font units, from where the character
    /// begins; none for a TrueType glyph, which the compiler draws as a
    /// glyph run in the room [`Self::advance`] leaves.
    pub chains: Vec<Vec<Vector2>>,
    /// Where the ink of a glyph without strokes lies, in the style's font
    /// units from where the character begins on the baseline: left, bottom,
    /// right and top. `None` for strokes, which are their own ink, and for
    /// a glyph without ink.
    pub ink: Option<[f64; 4]>,
    /// How far it moves the rest of the string along the baseline, in the
    /// style's font units.
    pub advance: f64,
}

/// A string drawn with one pen, as AutoCAD draws it.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct ShapeRun {
    /// One entry a character of the text, in its order.
    pub glyphs: Vec<ShapeGlyph>,
    /// Where the pen ended.
    pub end: Vector2,
}

impl ShapeFont {
    #[cfg(test)]
    pub(crate) fn load_bytes(bytes: &[u8]) -> Option<Self> {
        font_of(Arc::from(bytes)).map(Self::by_number)
    }

    /// A font whose characters are looked up by their own number, as a
    /// unifont and the built-in stroke font are. A big font stands alone.
    pub(crate) fn by_number(font: ShxFont) -> Self {
        let big = (font.kind() == ShxKind::Bigfont).then(|| font.clone());
        Self::new(
            font,
            big,
            Codes::Text {
                page: None,
                big: BigPage::Guessed,
            },
        )
    }

    /// A shape file: numbered shapes for SHAPE entities and linetypes.
    pub(crate) fn shapes(font: ShxFont) -> Self {
        Self::new(font, None, Codes::Numbers)
    }

    /// The font of a text style in a drawing whose code page is `drawing`.
    /// `file` is the name the font was found under, which tells the page of
    /// a `main` that is itself a big font.
    pub(crate) fn text(main: ShxFont, file: &str, drawing: &str) -> Self {
        let by_bytes = match main.kind() {
            ShxKind::Shapes10 | ShxKind::Shapes11 | ShxKind::Bigfont => true,
            // A unifont of numbered shapes, used as a font.
            ShxKind::Unifont => main.info().and_then(|info| info.encoding) == Some(2),
        };
        let drawn_in = || try_encoding_from_code_page(drawing);
        if main.kind() != ShxKind::Bigfont {
            let codes = Codes::Text {
                page: by_bytes.then(drawn_in).flatten(),
                big: BigPage::Guessed,
            };
            return ShapeFont {
                file: file.to_string(),
                ..Self::new(main, None, codes)
            };
        }
        let big = BigPage::of(file, drawing);
        let page = match big {
            BigPage::Known(page) => Some(page),
            BigPage::Guessed => drawn_in(),
        };
        ShapeFont {
            file: file.to_string(),
            ..Self::new(main.clone(), Some(main), Codes::Text { page, big })
        }
    }

    /// The name the font of a text style was found under ([`Self::text`]);
    /// empty for a shape file, a font read by number and the built-in
    /// stroke font.
    pub(crate) fn file(&self) -> &str {
        &self.file
    }

    /// The same font beside the big font `big` of its style, found under the
    /// name `file`. A file that is not a big font, and a shape file, leave
    /// the font as it is.
    pub(crate) fn with_big(self, big: ShxFont, file: &str, drawing: &str) -> Self {
        let Codes::Text { page, .. } = self.codes else {
            return self;
        };
        if big.kind() != ShxKind::Bigfont {
            return self;
        }
        let codes = Codes::Text {
            page,
            big: BigPage::of(file, drawing),
        };
        ShapeFont {
            face: ShxFace::new(self.face.main().clone(), Some(big)),
            codes,
            ..self
        }
    }

    fn new(main: ShxFont, big: Option<ShxFont>, codes: Codes) -> Self {
        let above = main.info().map_or(0.0, |_| main.above());
        let below = main.info().map_or(0.0, |_| main.below());
        let names = main
            .glyphs()
            .filter(|glyph| !glyph.name.is_empty() && glyph.code <= u32::from(u16::MAX))
            .map(|glyph| (glyph.name_lossy().to_ascii_uppercase(), glyph.code as u16))
            .collect();
        ShapeFont {
            face: ShxFace::new(main, big),
            above,
            below,
            names: Arc::new(names),
            codes,
            file: String::new(),
        }
    }

    /// Font units in the height of a capital. A file without a header (shapes
    /// for SHAPE entities and linetypes) is drawn at one drawing unit a font
    /// unit, so this is 1 for it.
    pub(crate) fn above(&self) -> f64 {
        if self.above > 0.0 {
            self.above
        } else {
            1.0
        }
    }

    /// Font units the font says its descenders reach under the baseline: what
    /// bottom-justified text stands on, as in AutoCAD. 0 for a file without a
    /// header.
    pub(crate) fn below(&self) -> f64 {
        self.below.max(0.0)
    }

    /// True when the font has shape `number`, or, for a text font, a shape
    /// for the character with that code point ([`Self::has_char`]).
    pub(crate) fn contains_number(&self, number: u16) -> bool {
        if self.face.main().glyph(u32::from(number)).is_some() {
            return true;
        }
        matches!(self.codes, Codes::Text { .. })
            && char::from_u32(u32::from(number)).is_some_and(|ch| self.has_char(ch))
    }

    /// True when a font of the style has a shape for `ch`, so that the
    /// question mark does not stand in for it.
    pub(crate) fn has_char(&self, ch: char) -> bool {
        self.pick(ch).1
    }

    /// Strokes of shape `number` in font units, and the pen advance.
    pub(crate) fn glyph(&self, number: u16) -> (Vec<Vec<Vector2>>, f64) {
        let Ok(expanded) = self.face.main().strokes(u32::from(number), false) else {
            return (Vec::new(), self.above() * 0.6);
        };
        (chains_of(&expanded.strokes), expanded.end[0])
    }

    /// Strokes of the glyph that draws `ch`, in font units from the glyph's
    /// own origin, and how far it moves the pen along the baseline.
    ///
    /// The glyph is drawn alone with a fresh pen, for a symbol that stands on
    /// its own (a geometric tolerance sign). Text is drawn with [`Self::run`],
    /// a whole string with one pen as AutoCAD draws it; the two agree for
    /// every font whose glyphs end on the baseline at the scale they began
    /// with, which is all but a few. This one cannot pair two characters into
    /// one big font code, nor run down the page.
    pub(crate) fn glyph_for_char(&self, ch: char) -> (Vec<Vec<Vector2>>, f64) {
        let (glyph, _) = self.pick(ch);
        if glyph.is_none() && ch.is_whitespace() {
            // A font without a space still separates its words.
            return (Vec::new(), self.above() * 0.6);
        }
        let mut pen = self.face.pen(false);
        let drawn = pen.draw(glyph);
        (chains_of(&drawn.strokes), drawn.end[0])
    }

    pub(crate) fn glyph_by_name(&self, name: &str) -> Option<(Vec<Vec<Vector2>>, f64)> {
        let number = self.names.get(&name.to_ascii_uppercase()).copied()?;
        Some(self.glyph(number))
    }

    /// The glyph that draws `ch`, and whether a font has the character: when
    /// none has, the glyph is the question mark, or none for white space the
    /// font has no shape for and for a control character.
    fn pick(&self, ch: char) -> (Option<ShxFaceGlyph<'_>>, bool) {
        let main = self.face.main();
        let scalar = u32::from(ch);
        let Codes::Text { page, big } = self.codes else {
            let found = main.glyph(scalar).is_some();
            return (self.face.single(scalar).filter(|_| found), found);
        };
        if let BigPage::Known(known) = big {
            if let Some(pair) = self.pair_in(ch, known) {
                return (Some(pair), true);
            }
        }
        // A font numbered by bytes takes a single byte it lacks from its big
        // font, as bigfont.shx holds the half-width katakana.
        let beside = self
            .face
            .big()
            .filter(|_| page.is_some() && main.kind() != ShxKind::Unifont);
        for code in main_codes(ch, page).into_iter().flatten() {
            let in_big = code < 256 && beside.is_some_and(|big| big.glyph(code).is_some());
            if main.glyph(code).is_some() || in_big {
                return (self.face.single(code), true);
            }
        }
        if matches!(big, BigPage::Guessed) && self.face.big().is_some() {
            let guessed = GUESSED_PAGES
                .iter()
                .filter_map(|name| try_encoding_from_code_page(name))
                .find_map(|guess| self.pair_in(ch, guess));
            if let Some(pair) = guessed {
                return (Some(pair), true);
            }
        }
        if ch.is_control() {
            return (None, false);
        }
        if ch.is_whitespace() {
            let space = main.glyph(0x20).and_then(|_| self.face.single(0x20));
            return (space, false);
        }
        (self.face.missing(), false)
    }

    /// The big font glyph of `ch` when `page` makes it a lead byte the font
    /// declares and a trail byte, and the font has the pair.
    fn pair_in(&self, ch: char, page: LegacyEncoding) -> Option<ShxFaceGlyph<'_>> {
        let big = self.face.big()?;
        if ch.is_ascii() {
            return None;
        }
        let bytes = encode(page, ch)?;
        let [lead, trail] = bytes.as_slice() else {
            return None;
        };
        if !big.is_lead_byte(*lead) {
            return None;
        }
        big.glyph(u32::from(*lead) << 8 | u32::from(*trail))?;
        self.face.pair(*lead, *trail)
    }
}

/// Whole strings: what the text code draws and measures with.
impl ShapeFont {
    /// True for a font whose glyphs have a form for text that runs down the
    /// page (`modes` 2 in its header).
    pub(crate) fn has_vertical_forms(&self) -> bool {
        let modes = |font: &ShxFont| font.info().is_some_and(|info| info.modes == 2);
        modes(self.face.main())
    }

    /// True when `text` has a character, other than white space, that no font
    /// of the style has a shape for.
    pub(crate) fn lacks_glyphs(&self, text: &str) -> bool {
        text.chars()
            .any(|ch| !ch.is_whitespace() && !self.has_char(ch))
    }

    /// Draws `text` with one pen: its position, its scale and the positions it
    /// pushed carry from a glyph to the next, so a font whose glyphs do not
    /// come back to the baseline drifts as it does in AutoCAD.
    ///
    /// Coordinates are in font units: the string starts at the origin on the
    /// baseline and [`Self::above`] is the height of a capital. `vertical`
    /// asks for text running down the page, which a font gives only when it
    /// has vertical forms ([`Self::has_vertical_forms`]); any other font
    /// draws the run along the baseline. The run has one glyph a character
    /// of `text`: a character that is the second byte of a big font pair
    /// started by the one before it has an empty one. A blank the fonts
    /// have no shape for still separates its words: it moves the rest of
    /// the string by six tenths of a capital's height along the baseline, or
    /// by a capital's height down the page.
    pub(crate) fn run(&self, text: &str, vertical: bool) -> ShapeRun {
        self.run_with(text, vertical, &mut |_| None)
    }

    /// [`Self::run`], a character no font of the style has drawn by what
    /// `stand_in` gives for it instead of the question mark: the pen is not
    /// moved for it, the rest of the string is moved by the stand-in's
    /// advance, as a blank without a shape moves it. A character `stand_in`
    /// gives nothing for is the question mark, and so is every one of text
    /// that runs down the page.
    pub(crate) fn run_with(
        &self,
        text: &str,
        vertical: bool,
        stand_in: &mut dyn FnMut(char) -> Option<StandIn>,
    ) -> ShapeRun {
        let vertical = vertical && self.has_vertical_forms();
        let mut pen = self.face.pen(vertical);
        let blank = if vertical {
            Vector2::new(0.0, -self.above())
        } else {
            Vector2::new(self.above() * 0.6, 0.0)
        };
        // How far such blanks have moved the string from where the pen is.
        let mut moved = Vector2::new(0.0, 0.0);
        let mut glyphs = Vec::new();
        let mut chars = text.chars().peekable();
        while let Some(ch) = chars.next() {
            let escaped = chars.peek().and_then(|&next| self.escape_pair(ch, next));
            let (glyph, found) = match escaped {
                Some(pair) => (Some(pair), true),
                None => self.pick(ch),
            };
            let lacking = !found && !ch.is_whitespace() && !ch.is_control();
            if let Some(stood) = (lacking && !vertical).then(|| stand_in(ch)).flatten() {
                let at = pen.position();
                let origin = Vector2::new(at[0], at[1]) + moved;
                let chains = stood
                    .chains
                    .into_iter()
                    .map(|chain| chain.into_iter().map(|point| point + origin).collect())
                    .collect();
                let advance = Vector2::new(stood.advance, 0.0);
                moved = moved + advance;
                glyphs.push(ShapeGlyph {
                    chains,
                    origin,
                    advance,
                    missing: false,
                    stood_in: true,
                    ink: stood.ink.map(|[left, bottom, right, top]| {
                        [left + origin.x, bottom + origin.y, right + origin.x, top + origin.y]
                    }),
                });
                continue;
            }
            let shapeless = glyph.is_none() && ch.is_whitespace();
            let drawn = pen.draw(glyph);
            let origin = Vector2::new(drawn.start[0], drawn.start[1]) + moved;
            let mut chains = chains_of(&drawn.strokes);
            if moved != Vector2::new(0.0, 0.0) {
                for point in chains.iter_mut().flatten() {
                    *point = *point + moved;
                }
            }
            if shapeless {
                moved = moved + blank;
            }
            let end = Vector2::new(drawn.end[0], drawn.end[1]) + moved;
            glyphs.push(ShapeGlyph {
                chains,
                origin,
                advance: end - origin,
                missing: lacking,
                stood_in: false,
                ink: None,
            });
            if escaped.is_some() {
                chars.next();
                glyphs.push(ShapeGlyph {
                    chains: Vec::new(),
                    origin: end,
                    advance: Vector2::new(0.0, 0.0),
                    missing: false,
                    stood_in: false,
                    ink: None,
                });
            }
        }
        let end = pen.position();
        ShapeRun {
            glyphs,
            end: Vector2::new(end[0], end[1]) + moved,
        }
    }

    /// The big font glyph two characters of one byte each make, when the
    /// first is a lead byte of the big font: how `special.shx` and its kin
    /// are addressed.
    fn escape_pair(&self, lead: char, trail: char) -> Option<ShxFaceGlyph<'_>> {
        let big = self.face.big()?;
        let lead = self.byte_of(lead).filter(|&byte| big.is_lead_byte(byte))?;
        let trail = self.byte_of(trail)?;
        big.glyph(u32::from(lead) << 8 | u32::from(trail))?;
        self.face.pair(lead, trail)
    }

    /// The byte `ch` is in the drawing's code page, when it is a single one.
    fn byte_of(&self, ch: char) -> Option<u8> {
        if ch.is_ascii() {
            return u8::try_from(u32::from(ch)).ok();
        }
        let Codes::Text {
            page: Some(page), ..
        } = self.codes
        else {
            return None;
        };
        match encode(page, ch)?.as_slice() {
            [byte] => Some(*byte),
            _ => None,
        }
    }
}

/// The bytes of `ch` in `page`, none when the page does not hold it.
fn encode(page: LegacyEncoding, ch: char) -> Option<Vec<u8>> {
    let mut buffer = [0u8; 4];
    let (bytes, _, unmappable) = page.encode(ch.encode_utf8(&mut buffer));
    (!unmappable).then(|| bytes.into_owned())
}

/// The numbers `ch` may have in the main font, in the order they are tried.
///
/// A font numbered by code point takes the character's own, and the letter
/// `Ø` and the diameter signs stand for each other, since `%%c` reaches the
/// renderer as the letter. A font numbered by bytes takes, in order: the
/// classic 127, 128 and 129 for the degree, plus-minus and diameter signs,
/// which is where AutoCAD takes `%%d`, `%%p` and `%%c` from; the byte the
/// character is in the drawing's code page; and the code point itself, which
/// is what `%%nnn` gave when the page does not hold it, and the number of a
/// shapes file numbered by code point.
fn main_codes(ch: char, page: Option<LegacyEncoding>) -> [Option<u32>; 3] {
    let scalar = u32::from(ch);
    let diameter = matches!(ch, 'Ø' | '\u{2205}' | '\u{2300}');
    let Some(page) = page else {
        let other = match ch {
            'Ø' => [Some(0x2205), Some(0x2300)],
            '\u{2205}' => [Some(0x2300), Some(0xD8)],
            '\u{2300}' => [Some(0x2205), Some(0xD8)],
            _ => [None, None],
        };
        return [Some(scalar), other[0], other[1]];
    };
    if ch.is_ascii() {
        return [Some(scalar), None, None];
    }
    let classic = match ch {
        '°' => Some(DEGREE),
        '±' => Some(PLUS_MINUS),
        _ if diameter => Some(DIAMETER),
        _ => None,
    };
    let byte = match encode(page, ch).as_deref() {
        Some([byte]) => Some(u32::from(*byte)),
        _ => None,
    };
    // A diameter sign the page does not hold is not the letter at 0xD8 of
    // another page.
    let own = (byte.is_some() || !diameter).then_some(scalar);
    [classic, byte, own.filter(|own| Some(*own) != byte)]
}

/// The strokes of a glyph as polylines: pen-down movements that follow one
/// another are one chain, and an arc is cut into steps of 15 degrees at
/// most, two at least.
fn chains_of(strokes: &[ShxStroke]) -> Vec<Vec<Vector2>> {
    let mut chains: Vec<Vec<Vector2>> = Vec::new();
    let mut current: Vec<Vector2> = Vec::new();
    for stroke in strokes {
        let from = Vector2::new(stroke.from[0], stroke.from[1]);
        if !stroke.pen_down || current.last() != Some(&from) {
            finish(&mut current, &mut chains);
        }
        if !stroke.pen_down {
            continue;
        }
        if current.is_empty() {
            current.push(from);
        }
        if let Some(arc) = stroke.arc {
            let steps = ((arc.sweep.abs() / ARC_STEP).ceil() as usize).max(2);
            for k in 1..steps {
                let angle = arc.start_angle + arc.sweep * k as f64 / steps as f64;
                current.push(Vector2::new(
                    arc.center[0] + arc.radius * angle.cos(),
                    arc.center[1] + arc.radius * angle.sin(),
                ));
            }
        }
        current.push(Vector2::new(stroke.to[0], stroke.to[1]));
    }
    finish(&mut current, &mut chains);
    chains
}

fn finish(current: &mut Vec<Vector2>, chains: &mut Vec<Vec<Vector2>>) {
    if current.len() >= 2 {
        chains.push(std::mem::take(current));
    } else {
        current.clear();
    }
}

/// A compiled shape, font or big font file, or shape source text, which is
/// compiled first. The font keeps `bytes` itself when they are a compiled
/// file.
pub(crate) fn font_of(bytes: Arc<[u8]>) -> Option<ShxFont> {
    if let Ok(font) = ShxFont::from_shared(Arc::clone(&bytes)) {
        return Some(font);
    }
    let text = std::str::from_utf8(&bytes).ok()?;
    ShxFont::from_shared(Arc::from(compile_shp(text)?)).ok()
}

/// A compiled file as a font whose characters are looked up by number.
pub(super) fn parse_shx(data: &[u8]) -> Option<ShapeFont> {
    ShxFont::parse(data).ok().map(ShapeFont::by_number)
}

/// Writes records as a compiled `shapes 1.0` file: first and last number,
/// count, the index of numbers and lengths, then each name and its codes.
pub(super) fn write_shapes10(records: &[(u16, String, Vec<u8>)]) -> Vec<u8> {
    let mut out = b"AutoCAD-86 shapes 1.0\r\n\x1a".to_vec();
    let first = records.iter().map(|r| r.0).min().unwrap_or(0);
    let last = records.iter().map(|r| r.0).max().unwrap_or(0);
    for value in [first, last, records.len() as u16] {
        out.extend_from_slice(&value.to_le_bytes());
    }
    for (number, name, codes) in records {
        out.extend_from_slice(&number.to_le_bytes());
        out.extend_from_slice(&((name.len() + 1 + codes.len()) as u16).to_le_bytes());
    }
    for (_, name, codes) in records {
        out.extend_from_slice(name.as_bytes());
        out.push(0);
        out.extend_from_slice(codes);
    }
    out
}

/// Compiles shape source text (`*number,length,name` lines followed by codes)
/// into a `shapes 1.0` file.
fn compile_shp(text: &str) -> Option<Vec<u8>> {
    let mut records: Vec<(u16, String, Vec<i32>)> = Vec::new();
    for line in text.lines() {
        let line = line.split(';').next().unwrap_or("").trim();
        if line.is_empty() {
            continue;
        }
        if let Some(rest) = line.strip_prefix('*') {
            let mut parts = rest.splitn(3, ',');
            let number = shp_number(parts.next()?)? as u16;
            let _length = parts.next();
            let name = parts.next().unwrap_or("").trim().to_string();
            records.push((number, name, Vec::new()));
        } else if let Some(record) = records.last_mut() {
            record.2.extend(
                line.replace(['(', ')'], ",")
                    .split(',')
                    .filter(|token| !token.trim().is_empty())
                    .filter_map(shp_number),
            );
        }
    }
    if records.is_empty() {
        return None;
    }
    let records: Vec<_> = records
        .into_iter()
        .map(|(number, name, codes)| {
            let codes = if number == 0 {
                codes.iter().map(|&v| v as u8).collect()
            } else {
                encode_shp_codes(&codes)
            };
            (number, name, codes)
        })
        .collect();
    Some(write_shapes10(&records))
}

/// A shape-source number: decimal, or hexadecimal when it has a leading zero.
fn shp_number(token: &str) -> Option<i32> {
    let token = token.trim();
    let (negative, digits) = match token.strip_prefix('-') {
        Some(rest) => (true, rest.trim()),
        None => (false, token.strip_prefix('+').unwrap_or(token).trim()),
    };
    let value = match digits.strip_prefix('0') {
        Some(hex) if !hex.is_empty() => i32::from_str_radix(hex, 16).ok()?,
        _ => digits.parse().ok()?,
    };
    Some(if negative { -value } else { value })
}

/// Turns signed source values into bytes. Displacements and bulges are two's
/// complement; the direction of an octant or fractional arc is sign and
/// magnitude (`0x80` set for clockwise).
fn encode_shp_codes(codes: &[i32]) -> Vec<u8> {
    let byte = |v: i32| v as i8 as u8;
    let spec = |v: i32| if v < 0 { 0x80 | (-v) as u8 } else { v as u8 };
    let mut out = Vec::with_capacity(codes.len());
    let mut i = 0;
    let take = |i: &mut usize| {
        let v = codes.get(*i).copied().unwrap_or(0);
        *i += 1;
        v
    };
    while i < codes.len() {
        let code = take(&mut i);
        out.push(byte(code));
        match code {
            3 | 4 | 7 => out.push(byte(take(&mut i))),
            8 => {
                out.push(byte(take(&mut i)));
                out.push(byte(take(&mut i)));
            }
            9 | 13 => loop {
                let (x, y) = (take(&mut i), take(&mut i));
                out.extend([byte(x), byte(y)]);
                if (x == 0 && y == 0) || i >= codes.len() {
                    break;
                }
                if code == 13 {
                    out.push(byte(take(&mut i)));
                }
            },
            10 => {
                out.push(byte(take(&mut i)));
                out.push(spec(take(&mut i)));
            }
            11 => {
                for _ in 0..4 {
                    out.push(byte(take(&mut i)));
                }
                out.push(spec(take(&mut i)));
            }
            12 => {
                for _ in 0..3 {
                    out.push(byte(take(&mut i)));
                }
            }
            _ => {}
        }
    }
    out
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;

    const UNIFONT: &[u8] = b"AutoCAD-86 unifont 1.0\r\n\x1a";
    const BIGFONT: &[u8] = b"AutoCAD-86 bigfont 1.0\r\n\x1a";

    /// Pen down, `length` units to the right, end.
    fn bar(length: u8) -> Vec<u8> {
        vec![1, length << 4, 0]
    }

    /// A shapes file of a font `above` high with these programs.
    fn shapes_file(above: u8, modes: u8, glyphs: &[(u16, Vec<u8>)]) -> ShxFont {
        let mut records = vec![(0, "TEST".to_string(), vec![above, 2, modes, 0])];
        records.extend(
            glyphs
                .iter()
                .map(|(code, program)| (*code, String::new(), program.clone())),
        );
        ShxFont::parse(&write_shapes10(&records)).unwrap()
    }

    /// A unifont 6 high with these programs.
    fn unifont_file(glyphs: &[(u16, Vec<u8>)]) -> ShxFont {
        let mut out = UNIFONT.to_vec();
        out.extend_from_slice(&(glyphs.len() as u16 + 1).to_le_bytes());
        let header = (0, b"TEST\0\x06\x02\0\0\0\0".to_vec());
        for (code, record) in std::iter::once(header).chain(
            glyphs
                .iter()
                .map(|(code, program)| (*code, [&[0][..], program].concat())),
        ) {
            out.extend_from_slice(&code.to_le_bytes());
            out.extend_from_slice(&(record.len() as u16).to_le_bytes());
            out.extend_from_slice(&record);
        }
        ShxFont::parse(&out).unwrap()
    }

    /// A big font `above` high whose lead bytes are `leads`, with these
    /// programs: the counts, the lead ranges, a slot a record, the records.
    fn bigfont_file(above: u8, leads: (u16, u16), glyphs: &[(u16, Vec<u8>)]) -> ShxFont {
        ShxFont::parse(&bigfont_bytes(above, leads, glyphs)).unwrap()
    }

    /// The file of [`bigfont_file`].
    pub(crate) fn bigfont_bytes(above: u8, leads: (u16, u16), glyphs: &[(u16, Vec<u8>)]) -> Vec<u8> {
        let mut records = vec![(0u16, [&b"TEST\0"[..], &[above, 2, 0, 0]].concat())];
        records.extend(
            glyphs
                .iter()
                .map(|(code, program)| (*code, [&[0][..], program].concat())),
        );
        let mut out = BIGFONT.to_vec();
        for value in [8, records.len() as u16, 1, leads.0, leads.1] {
            out.extend_from_slice(&value.to_le_bytes());
        }
        let mut offset = out.len() + records.len() * 8;
        for (code, record) in &records {
            out.extend_from_slice(&code.to_le_bytes());
            out.extend_from_slice(&(record.len() as u16).to_le_bytes());
            out.extend_from_slice(&(offset as u32).to_le_bytes());
            offset += record.len();
        }
        for (_, record) in &records {
            out.extend_from_slice(record);
        }
        out
    }

    fn advances(run: &ShapeRun) -> Vec<f64> {
        run.glyphs.iter().map(|glyph| glyph.advance.x).collect()
    }

    #[test]
    fn a_shapes_font_draws_a_letter_by_its_byte_in_the_drawings_code_page() {
        // Windows-1250 has č at 0xE8; the font has it there and nowhere else.
        let file = shapes_file(6, 0, &[(0x3F, bar(2)), (0x41, bar(4)), (0xE8, bar(6))]);
        let central = ShapeFont::text(file.clone(), "cz.shx", "ANSI_1250");
        assert!(central.has_char('č') && central.contains_number(0x010D));
        assert_eq!(central.glyph_for_char('č').1, 6.0);
        assert!(!central.lacks_glyphs("Ač A"));
        // In a western drawing 0xE8 is è and the page has no č: the question mark.
        let western = ShapeFont::text(file.clone(), "cz.shx", "ANSI_1252");
        assert!(western.has_char('è') && !western.has_char('č'));
        assert!(!western.contains_number(0x010D));
        assert_eq!(western.glyph_for_char('č'), western.glyph_for_char('?'));
        assert!(western.lacks_glyphs("Ač"));
        let run = western.run("Ač", false);
        assert_eq!(advances(&run), [4.0, 2.0]);
        assert_eq!(
            run.glyphs.iter().map(|glyph| glyph.missing).collect::<Vec<_>>(),
            [false, true]
        );
        // A font numbered by code point is asked by code point.
        let numbered = ShapeFont::by_number(file);
        assert!(numbered.has_char('è') && !numbered.has_char('č'));
        let unifont = ShapeFont::text(unifont_file(&[(0x010D, bar(5))]), "u.shx", "ANSI_1250");
        assert_eq!(unifont.glyph_for_char('č').1, 5.0);
        assert!(!unifont.has_char('è'));
    }

    #[test]
    fn the_degree_plus_minus_and_diameter_signs_are_shapes_127_to_129() {
        let classic = shapes_file(
            6,
            0,
            &[
                (0x3F, bar(8)),
                (127, bar(1)),
                (128, bar(2)),
                (129, bar(3)),
                (0xB0, bar(5)),
                (0xD8, bar(7)),
            ],
        );
        let font = ShapeFont::text(classic, "classic.shx", "ANSI_1252");
        assert_eq!(font.glyph_for_char('°').1, 1.0);
        assert_eq!(font.glyph_for_char('±').1, 2.0);
        for diameter in ['Ø', '\u{2205}', '\u{2300}'] {
            assert_eq!(font.glyph_for_char(diameter).1, 3.0, "{diameter}");
        }
        // A font without them has the signs where the code page has them.
        let paged = shapes_file(6, 0, &[(0x3F, bar(8)), (0xB0, bar(5)), (0xD8, bar(7))]);
        let western = ShapeFont::text(paged.clone(), "paged.shx", "ANSI_1252");
        assert_eq!(western.glyph_for_char('°').1, 5.0);
        assert_eq!(western.glyph_for_char('Ø').1, 7.0);
        // 0xD8 of Windows-1250 is Ř, which is not what `%%c` asks for.
        let central = ShapeFont::text(paged, "paged.shx", "ANSI_1250");
        assert_eq!(central.glyph_for_char('Ř').1, 7.0);
        assert!(!central.has_char('Ø'));
        assert_eq!(central.glyph_for_char('Ø').1, 8.0);
        // A unifont has them at their code points; `%%c` arrives as the letter.
        let unifont = ShapeFont::by_number(unifont_file(&[(0xB0, bar(5)), (0x2205, bar(3))]));
        assert_eq!(unifont.glyph_for_char('°').1, 5.0);
        assert_eq!(unifont.glyph_for_char('Ø').1, 3.0);
    }

    #[test]
    fn a_literal_sign_the_page_lacks_is_the_classic_shape_when_the_font_has_it() {
        // A DWG text holds the signs as characters (`%%c` read as U+2205, or
        // typed so). No single-byte page has U+2205 or U+2300, the Thai page
        // has neither the degree nor the plus-minus sign, and the central
        // European one has no Ø: the font's classic shapes draw them.
        let classic = shapes_file(
            6,
            0,
            &[
                (0x3F, bar(8)),
                (0x35, bar(4)),
                (127, bar(1)),
                (128, bar(2)),
                (129, bar(3)),
            ],
        );
        for page in ["ANSI_1250", "ANSI_874", "ANSI_1252"] {
            let font = ShapeFont::text(classic.clone(), "classic.shx", page);
            for diameter in ['\u{2205}', '\u{2300}', 'Ø'] {
                assert!(font.has_char(diameter), "{page}: {diameter}");
                assert_eq!(font.glyph_for_char(diameter).1, 3.0, "{page}: {diameter}");
            }
            assert_eq!(font.glyph_for_char('°').1, 1.0, "{page}: degree");
            assert_eq!(font.glyph_for_char('±').1, 2.0, "{page}: plus-minus");
            let run = font.run("\u{2205}5\u{b0}", false);
            assert!(run.glyphs.iter().all(|glyph| !glyph.missing), "{page}");
            assert_eq!(advances(&run), [3.0, 4.0, 1.0], "{page}");
        }
        // A font with neither the classic shape nor a shape at the page's
        // byte has nothing to draw the sign with: its question mark.
        let bare = shapes_file(6, 0, &[(0x3F, bar(8)), (0x35, bar(4))]);
        let font = ShapeFont::text(bare, "bare.shx", "ANSI_1250");
        for sign in ['\u{2205}', '\u{2300}', 'Ø'] {
            assert!(!font.has_char(sign), "{sign}");
            assert_eq!(font.glyph_for_char(sign), font.glyph_for_char('?'), "{sign}");
        }
        let run = font.run("\u{2205}5", false);
        assert_eq!(advances(&run), [8.0, 4.0]);
        assert_eq!(
            run.glyphs.iter().map(|glyph| glyph.missing).collect::<Vec<_>>(),
            [true, false]
        );
    }

    #[test]
    fn a_number_the_page_does_not_hold_is_the_shape_of_that_number() {
        // `%%130` reaches the font as U+0082, `%%232` as U+00E8.
        let file = shapes_file(6, 0, &[(0x3F, bar(8)), (130, bar(1)), (232, bar(2))]);
        let font = ShapeFont::text(file, "old.shx", "ANSI_1250");
        assert_eq!(font.glyph_for_char('\u{82}').1, 1.0);
        assert_eq!(font.glyph_for_char('\u{e8}').1, 2.0);
    }

    #[test]
    fn a_big_font_draws_the_characters_of_its_double_byte_page() {
        let main = shapes_file(6, 0, &[(0x3F, bar(2)), (0x41, bar(4))]);
        // 中 is D6 D0 in GBK.
        let big = bigfont_file(12, (0xD6, 0xD6), &[(0xD6D0, bar(12))]);
        let style = |file: &str, drawing: &str| {
            ShapeFont::text(main.clone(), "txt.shx", drawing).with_big(big.clone(), file, drawing)
        };
        let font = style("hz.shx", "ANSI_936");
        assert!(font.has_char('中') && font.contains_number(0x4E2D));
        // The big font's 12 units are the main font's 6.
        assert_eq!(font.glyph_for_char('中').1, 6.0);
        // 文 is CE C4, which the font neither leads with nor has.
        assert!(!font.has_char('文'));
        assert_eq!(font.glyph_for_char('文'), font.glyph_for_char('?'));
        let run = font.run("A中文", false);
        assert_eq!(advances(&run), [4.0, 6.0, 2.0]);
        assert_eq!(run.end, Vector2::new(12.0, 0.0));
        assert!(run.glyphs[2].missing && !run.glyphs[1].missing);
        assert!(font.lacks_glyphs("中文") && !font.lacks_glyphs("A 中"));
        // Autodesk's own big fonts are known by name, whatever the drawing says.
        assert!(style("GBCBIG.SHX", "ANSI_1252").has_char('中'));
        assert!(!style("chineset.shx", "ANSI_936").has_char('中'));
        // Any other takes the drawing's double-byte page, or is tried in each.
        assert!(!style("hz.shx", "ANSI_950").has_char('中'));
        assert!(style("hz.shx", "ANSI_1252").has_char('中'));
        // A style whose font is the big font itself.
        let alone = ShapeFont::text(big.clone(), "gbcbig.shx", "ANSI_1252");
        assert_eq!(alone.glyph_for_char('中').1, 12.0);
        assert!(!alone.has_char('A'));
    }

    #[test]
    fn the_page_of_a_big_font_is_told_by_its_name_or_by_the_drawing() {
        let page = |file: &str, drawing: &str| match BigPage::of(file, drawing) {
            BigPage::Known(page) => page.name(),
            BigPage::Guessed => "guessed",
        };
        for japanese in ["bigfont.shx", "EXTFONT.SHX", r"C:\acad\fonts\extfont2.shx"] {
            assert_eq!(page(japanese, "ANSI_1252"), "Shift_JIS", "{japanese}");
        }
        assert_eq!(page("chineset.shx", "ANSI_936"), "Big5");
        assert_eq!(page("gbcbig", "ANSI_950"), "GBK");
        for korean in ["whgtxt.shx", "whgdtxt.shx", "whtgtxt.shx", "whtmtxt.shx"] {
            assert_eq!(page(korean, "ANSI_932"), "EUC-KR", "{korean}");
        }
        assert_eq!(page("special.shx", "ANSI_1250"), "windows-1250");
        assert_eq!(page("hztxt.shx", "ANSI_936"), "GBK");
        assert_eq!(page("hztxt.shx", "ANSI_932"), "Shift_JIS");
        assert_eq!(page("hztxt.shx", "ANSI_1252"), "guessed");
        assert_eq!(page("hztxt.shx", ""), "guessed");
    }

    #[test]
    fn two_bytes_of_one_character_each_make_a_pair_when_the_first_leads() {
        // special.shx is addressed by `~` and a letter.
        let main = shapes_file(6, 0, &[(0x41, bar(4)), (0x7E, bar(1))]);
        let big = bigfont_file(6, (0x7E, 0x7E), &[(0x7E41, bar(9))]);
        let font = ShapeFont::text(main, "txt.shx", "ANSI_1252").with_big(
            big,
            "special.shx",
            "ANSI_1252",
        );
        let run = font.run("A~A~", false);
        assert_eq!(advances(&run), [4.0, 9.0, 0.0, 1.0]);
        assert_eq!(run.glyphs.len(), 4);
    }

    #[test]
    fn a_run_is_drawn_with_one_pen() {
        // `a` doubles the scale and does not put it back.
        let file = shapes_file(6, 0, &[(0x61, vec![4, 2, 1, 0x10, 0]), (0x62, bar(1))]);
        let font = ShapeFont::text(file, "odd.shx", "ANSI_1252");
        assert_eq!(font.glyph_for_char('b').1, 1.0);
        let run = font.run("ab", false);
        assert_eq!(advances(&run), [2.0, 2.0]);
        assert_eq!(run.glyphs[1].origin, Vector2::new(2.0, 0.0));
        assert_eq!(
            run.glyphs[1].chains,
            [vec![Vector2::new(2.0, 0.0), Vector2::new(4.0, 0.0)]]
        );
        assert_eq!(run.end, Vector2::new(4.0, 0.0));
    }

    #[test]
    fn a_vertical_run_uses_the_vertical_forms_and_goes_down() {
        // Across by 4; for vertical text only, back by 4 and down by 6.
        let glyph = vec![1, 0x40, 2, 14, 8, 0xFC, 0xFA, 0];
        let dual = ShapeFont::text(
            shapes_file(6, 2, &[(0x41, glyph.clone())]),
            "dual.shx",
            "ANSI_1252",
        );
        assert!(dual.has_vertical_forms());
        let down = dual.run("AA", true);
        assert_eq!(down.glyphs[0].advance, Vector2::new(0.0, -6.0));
        assert_eq!(down.glyphs[1].origin, Vector2::new(0.0, -6.0));
        assert_eq!(down.end, Vector2::new(0.0, -12.0));
        assert_eq!(dual.run("AA", false).end, Vector2::new(8.0, 0.0));
        // A font without vertical forms runs across whatever the style says.
        let plain = ShapeFont::text(shapes_file(6, 0, &[(0x41, glyph)]), "p.shx", "ANSI_1252");
        assert!(!plain.has_vertical_forms());
        assert_eq!(plain.run("AA", true).end, Vector2::new(8.0, 0.0));
    }

    #[test]
    fn arcs_are_cut_every_fifteen_degrees_at_most_and_in_two_at_least() {
        let file = shapes_file(
            6,
            0,
            &[
                // A whole circle of radius 4, an octant of it, and a flat bulge.
                (0x41, vec![1, 10, 4, 0x00, 0]),
                (0x42, vec![1, 10, 4, 0x01, 0]),
                (0x43, vec![1, 12, 4, 0, 5, 0]),
            ],
        );
        let font = ShapeFont::shapes(file);
        let points = |number: u16| font.glyph(number).0[0].len();
        assert_eq!(points(0x41), 25);
        assert_eq!(points(0x42), 4);
        assert_eq!(points(0x43), 3);
        // Every point of the circle is on it: centre (-4, 0), radius 4.
        for point in &font.glyph(0x41).0[0] {
            assert!(((point.x + 4.0).hypot(point.y) - 4.0).abs() < 1e-9, "{point:?}");
        }
    }

    #[test]
    fn a_file_without_a_header_is_one_drawing_unit_a_font_unit() {
        let symbols = write_shapes10(&[(130, "CIRC1".to_string(), vec![1, 10, 1, 0x00, 0])]);
        let font = ShapeFont::shapes(ShxFont::parse(&symbols).unwrap());
        assert_eq!(font.above(), 1.0);
        assert!(font.contains_number(130) && !font.contains_number(65));
        assert!(font.glyph_by_name("circ1").is_some());
        // A header that gives no height is 8 high, as AutoCAD takes it.
        assert_eq!(ShapeFont::shapes(shapes_file(0, 0, &[])).above(), 8.0);
    }

    #[test]
    fn shp_letter_advances_and_strokes() {
        let font = ShapeFont::load_bytes(
            b"*0,4,TEST\n6,2,0,0\n*65,12,A\n1,8,(4,6),8,(4,-6),2,8,(2,0),0\n",
        )
        .unwrap();
        assert!((font.above() - 6.0).abs() < 1e-9);
        let (strokes, advance) = font.glyph_for_char('A');
        assert!((advance - 10.0).abs() < 1e-6);
        assert_eq!(strokes.len(), 1);
        assert!(strokes[0].iter().any(|point| (point.y - 6.0).abs() < 1e-6));
    }

    #[test]
    fn binary_shx_reads_sequential_shape_records() {
        let mut data = b"AutoCAD-86 unifont 1.0\r\n".to_vec();
        data.push(0x1a);
        data.extend_from_slice(&2_u16.to_le_bytes());
        // Shape 0 carries the font name in its payload.
        data.extend_from_slice(&0_u16.to_le_bytes());
        data.extend_from_slice(&4_u16.to_le_bytes());
        data.extend_from_slice(b"TXT\0");
        // Shape 65 (A): pen down, one unit to the right, end.
        data.extend_from_slice(&65_u16.to_le_bytes());
        data.extend_from_slice(&4_u16.to_le_bytes());
        data.extend_from_slice(&[0, 1, 0x10, 0]);

        let font = parse_shx(&data).expect("valid sequential SHX records");
        let (strokes, advance) = font.glyph_for_char('A');
        assert_eq!(strokes.len(), 1);
        assert!((advance - 1.0).abs() < 1e-6);
        assert_eq!(strokes[0][0], Vector2::new(0.0, 0.0));
        assert_eq!(strokes[0][1], Vector2::new(1.0, 0.0));
    }

    #[test]
    fn classic_shapes_file_with_arcs_and_half_step_vectors() {
        // Shape 0 first (first number 0), as real fonts are laid out.
        // 65: pen down, length 2 in direction 1 (half a step up), then a
        // clockwise half circle of radius 1 starting at octant 4 (0x80 | 0x44).
        let file = write_shapes10(&[
            (0, "XARAB".to_string(), vec![8, 2, 0, 0]),
            (65, String::new(), vec![1, 0x21, 10, 1, 0xC4, 0]),
        ]);
        let font = parse_shx(&file).expect("shapes 1.0 starting at shape 0");
        assert!((font.above() - 8.0).abs() < 1e-9);
        let (strokes, advance) = font.glyph_for_char('A');
        let last = *strokes[0].last().unwrap();
        assert_eq!(strokes[0][1], Vector2::new(2.0, 1.0));
        // Clockwise from the left of the circle (centre one unit to the right) over the top.
        assert!((last.x - 4.0).abs() < 1e-9 && (last.y - 1.0).abs() < 1e-9, "{last:?}");
        assert!(strokes[0].iter().any(|p| p.y > 1.9), "arc goes over the top");
        assert!((advance - 4.0).abs() < 1e-9);
        // The same glyph from shape source: -044 is hexadecimal and clockwise.
        let shp = ShapeFont::load_bytes(b"*0,4,XARAB\n8,2,0,0\n*65,6,A\n1,021,10,(1,-044),0\n").unwrap();
        assert_eq!(shp.glyph_for_char('A'), (strokes, advance));
    }

    #[test]
    fn header_height_of_zero_and_a_faulty_glyph() {
        // A header that gives a height of 0 stands for 8, as AutoCAD takes it.
        // 65: two units right, then a pop with nothing pushed, which ends the glyph.
        let file = write_shapes10(&[
            (0, "ZERO".to_string(), vec![0, 2, 0, 0]),
            (65, String::new(), vec![1, 0x20, 6, 0x24, 0]),
        ]);
        let font = parse_shx(&file).expect("shapes 1.0");
        assert!((font.above() - 8.0).abs() < 1e-9);
        // The glyph is drawn up to the fault, not dropped.
        let (strokes, advance) = font.glyph_for_char('A');
        assert_eq!(strokes, vec![vec![Vector2::new(0.0, 0.0), Vector2::new(2.0, 0.0)]]);
        assert!((advance - 2.0).abs() < 1e-9);
        // A file of shapes has no header: its units are the drawing's.
        let shapes = write_shapes10(&[(130, "BOX".to_string(), vec![1, 0x10, 0])]);
        assert!((parse_shx(&shapes).expect("shapes").above() - 1.0).abs() < 1e-9);
    }
}
