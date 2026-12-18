//! Compiled AutoCAD shape, font and big font files (.shx).
//!
//! Pure parsing: bytes in, glyphs out as pen-up and pen-down strokes, with arcs kept as arcs.
//! Nothing here opens a file or looks for one; the caller decides which file a style names.
//!
//! Layouts handled: `AutoCAD-86 shapes 1.0`, `shapes 1.1`, `unifont 1.0` and `bigfont 1.0`.
//! Coordinates stay in font units: nothing is scaled by the text height, that is the caller's job
//! (use [ShxFontInfo::above] for the height of a capital).
//!
//! Limits (every one is a typed [ShxError]): 8 MiB a file, 65,536 glyphs, 4096 bytes of codes a
//! glyph, subshape depth 8, 65,536 strokes and 1,000,000 codes a glyph expansion.
//!
//! Not verified against an Autodesk file (none is shipped or available to the tests): the bigfont
//! layout (no glyph names, code 0 left raw) and the direction of fractional arcs drawn clockwise.
//! The subshape forms (unifont `7, hi, lo`; big font `7, n` and `7, 0, hi, lo, x, y, w, h`) follow
//! the reader Open CAD Studio renders real fonts with. The tests build their own files with an encoder
//! written from the published description of the format.

use std::collections::BTreeMap;

/// Largest file accepted.
pub const MAX_FILE_BYTES: usize = 8 * 1024 * 1024;
/// Most glyphs a file may declare.
pub const MAX_GLYPHS: usize = 65_536;
/// Most bytes of codes in one glyph.
pub const MAX_GLYPH_BYTES: usize = 4096;
/// Deepest nesting of subshape calls.
pub const MAX_SUBSHAPE_DEPTH: usize = 8;
/// Most strokes one glyph expansion may produce.
pub const MAX_STROKES: usize = 65_536;
/// Most codes one glyph expansion may execute, subshapes included.
pub const MAX_STEPS: usize = 1_000_000;
/// Deepest position stack (codes 5 and 6).
pub const MAX_POSITION_STACK: usize = 16;

/// Which of the four layouts a file uses.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShxKind {
    Shapes10,
    Shapes11,
    Unifont,
    Bigfont,
}

/// Why a file or a glyph was refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShxErrorReason {
    /// The first bytes are not one of the four known signatures.
    BadHeader,
    /// The file ends inside a header, table or glyph.
    Truncated,
    /// More than 8 MiB.
    FileTooLarge,
    /// More than 65,536 glyphs declared.
    TooManyGlyphs,
    /// A glyph holds more than 4096 bytes of codes.
    GlyphTooLong,
    /// A glyph name has no terminating zero inside its record.
    BadGlyphName,
    /// Subshapes nested deeper than 8.
    SubshapeDepth,
    /// A subshape call names a glyph the file does not hold.
    SubshapeMissing,
    /// A glyph code that is not defined, or one cut short of its operands.
    BadCode,
    /// A divide by zero scale, or a pop with nothing pushed, or a push past the stack limit.
    BadState,
    /// More than 65,536 strokes from one glyph.
    TooManyStrokes,
    /// More than 1,000,000 codes executed for one glyph.
    TooManySteps,
    /// The glyph the caller asked for is not in the file.
    NoSuchGlyph,
}

/// A refused file or glyph, with the byte offset it was found at (inside the file for a parse error,
/// inside the glyph's codes for an expansion error).
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("shx: {reason:?} at byte {offset}")]
pub struct ShxError {
    pub reason: ShxErrorReason,
    pub offset: usize,
}

/// The font description (shape 0 of a shapes or unifont file).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShxFontInfo {
    pub name: String,
    /// Height of a capital letter, in font units.
    pub above: u8,
    /// Depth of a descender, in font units.
    pub below: u8,
    /// 0 horizontal only, 2 dual orientation (a vertical form exists).
    pub modes: u8,
    /// Unifont only.
    pub encoding: Option<u8>,
    /// Unifont only.
    pub embedding: Option<u8>,
}

/// One glyph as stored: its name and its codes, not yet interpreted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShxGlyph {
    pub code: u32,
    /// Empty in a bigfont, which stores no names.
    pub name: String,
    /// The glyph's codes, terminating zero included when the file has one.
    pub definition: Vec<u8>,
}

/// An arc kept as an arc: angles in radians, sweep positive counter-clockwise.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ShxArc {
    pub center: [f64; 2],
    pub radius: f64,
    pub start_angle: f64,
    pub sweep: f64,
}

/// One pen movement. `arc` is set when the movement follows an arc rather than the chord.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ShxStroke {
    pub pen_down: bool,
    pub from: [f64; 2],
    pub to: [f64; 2],
    pub arc: Option<ShxArc>,
}

/// A glyph expanded into strokes, and where the pen ended (the advance for the next character).
#[derive(Debug, Clone, PartialEq)]
pub struct ShxStrokes {
    pub strokes: Vec<ShxStroke>,
    pub end: [f64; 2],
}

/// A parsed font.
#[derive(Debug, Clone, PartialEq)]
pub struct ShxFont {
    pub kind: ShxKind,
    pub info: Option<ShxFontInfo>,
    /// Bigfont lead-byte ranges (inclusive): a byte inside one starts a two byte character.
    pub escape_ranges: Vec<(u8, u8)>,
    glyphs: BTreeMap<u32, ShxGlyph>,
}

fn fail(reason: ShxErrorReason, offset: usize) -> ShxError {
    ShxError { reason, offset }
}

struct Cursor<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> Cursor<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8], ShxError> {
        let end = self.pos.checked_add(n).filter(|&e| e <= self.bytes.len());
        let end = end.ok_or_else(|| fail(ShxErrorReason::Truncated, self.pos))?;
        let slice = &self.bytes[self.pos..end];
        self.pos = end;
        Ok(slice)
    }
    fn u16(&mut self) -> Result<u16, ShxError> {
        let b = self.take(2)?;
        Ok(u16::from_le_bytes([b[0], b[1]]))
    }
    fn u32(&mut self) -> Result<u32, ShxError> {
        let b = self.take(4)?;
        Ok(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }
}

const SIGNATURES: [(&[u8], ShxKind); 4] = [
    (b"AutoCAD-86 shapes 1.0\r\n\x1a", ShxKind::Shapes10),
    (b"AutoCAD-86 shapes 1.1\r\n\x1a", ShxKind::Shapes11),
    (b"AutoCAD-86 unifont 1.0\r\n\x1a", ShxKind::Unifont),
    (b"AutoCAD-86 bigfont 1.0\r\n\x1a", ShxKind::Bigfont),
];

/// Splits a stored record into its zero-terminated name and the codes after it.
fn split_named(record: &[u8], at: usize) -> Result<(String, Vec<u8>), ShxError> {
    let end = record
        .iter()
        .position(|&b| b == 0)
        .ok_or_else(|| fail(ShxErrorReason::BadGlyphName, at))?;
    let name = String::from_utf8_lossy(&record[..end]).into_owned();
    Ok((name, record[end + 1..].to_vec()))
}

fn check_len(definition: &[u8], at: usize) -> Result<(), ShxError> {
    if definition.len() > MAX_GLYPH_BYTES {
        return Err(fail(ShxErrorReason::GlyphTooLong, at));
    }
    Ok(())
}

impl ShxFont {
    /// Parses a compiled shape, font or big font file.
    pub fn parse(bytes: &[u8]) -> Result<Self, ShxError> {
        if bytes.len() > MAX_FILE_BYTES {
            return Err(fail(ShxErrorReason::FileTooLarge, 0));
        }
        let (signature, kind) = SIGNATURES
            .iter()
            .find(|(s, _)| bytes.starts_with(s))
            .copied()
            .ok_or_else(|| fail(ShxErrorReason::BadHeader, 0))?;
        let mut cur = Cursor {
            bytes,
            pos: signature.len(),
        };
        let mut font = ShxFont {
            kind,
            info: None,
            escape_ranges: Vec::new(),
            glyphs: BTreeMap::new(),
        };
        match kind {
            ShxKind::Shapes10 | ShxKind::Shapes11 => font.parse_shapes(&mut cur)?,
            ShxKind::Unifont => font.parse_unifont(&mut cur)?,
            ShxKind::Bigfont => font.parse_bigfont(&mut cur)?,
        }
        Ok(font)
    }

    fn parse_shapes(&mut self, cur: &mut Cursor<'_>) -> Result<(), ShxError> {
        let _first = cur.u16()?;
        let _last = cur.u16()?;
        let count = cur.u16()? as usize;
        if count > MAX_GLYPHS {
            return Err(fail(ShxErrorReason::TooManyGlyphs, cur.pos));
        }
        let mut table = Vec::with_capacity(count.min(4096));
        for _ in 0..count {
            table.push((cur.u16()?, cur.u16()? as usize));
        }
        for (number, length) in table {
            let at = cur.pos;
            let record = cur.take(length)?;
            let (name, definition) = split_named(record, at)?;
            check_len(&definition, at)?;
            if number == 0 {
                self.info = Some(font_info(name, &definition, false));
            } else {
                self.glyphs.entry(number as u32).or_insert(ShxGlyph {
                    code: number as u32,
                    name,
                    definition,
                });
            }
        }
        Ok(())
    }

    fn parse_unifont(&mut self, cur: &mut Cursor<'_>) -> Result<(), ShxError> {
        let count = cur.u32()? as usize;
        if count > MAX_GLYPHS {
            return Err(fail(ShxErrorReason::TooManyGlyphs, cur.pos));
        }
        let info_len = cur.u16()? as usize;
        let at = cur.pos;
        let record = cur.take(info_len)?;
        let (name, rest) = split_named(record, at)?;
        self.info = Some(font_info(name, &rest, true));
        // The count may or may not include the description, so stop at the end of the data
        // when it falls between two glyphs, and refuse only a file cut inside one.
        let mut read = 0;
        while read <= count && cur.bytes.len() - cur.pos >= 4 {
            let code = cur.u16()? as u32;
            let length = cur.u16()? as usize;
            let at = cur.pos;
            let (name, definition) = split_named(cur.take(length)?, at)?;
            check_len(&definition, at)?;
            self.glyphs.entry(code).or_insert(ShxGlyph {
                code,
                name,
                definition,
            });
            read += 1;
        }
        Ok(())
    }

    fn parse_bigfont(&mut self, cur: &mut Cursor<'_>) -> Result<(), ShxError> {
        let count = cur.u16()? as usize;
        let ranges = cur.u16()? as usize;
        if count > MAX_GLYPHS {
            return Err(fail(ShxErrorReason::TooManyGlyphs, cur.pos));
        }
        for _ in 0..ranges {
            let pair = cur.take(2)?;
            self.escape_ranges.push((pair[0], pair[1]));
        }
        let mut table = Vec::with_capacity(count.min(4096));
        for _ in 0..count {
            table.push((cur.u16()? as u32, cur.u16()? as usize, cur.u32()? as usize));
        }
        for (code, length, offset) in table {
            let end = offset.checked_add(length).filter(|&e| e <= cur.bytes.len());
            let end = end.ok_or_else(|| fail(ShxErrorReason::Truncated, offset))?;
            let definition = cur.bytes[offset..end].to_vec();
            check_len(&definition, offset)?;
            self.glyphs.entry(code).or_insert(ShxGlyph {
                code,
                name: String::new(),
                definition,
            });
        }
        Ok(())
    }

    /// The stored glyph for a code, if the file has it.
    pub fn glyph(&self, code: u32) -> Option<&ShxGlyph> {
        self.glyphs.get(&code)
    }

    /// Every stored glyph in code order.
    pub fn glyphs(&self) -> impl Iterator<Item = &ShxGlyph> {
        self.glyphs.values()
    }

    /// True when `byte` is the first byte of a two byte character (inside an escape range).
    pub fn is_lead_byte(&self, byte: u8) -> bool {
        self.escape_ranges
            .iter()
            .any(|&(a, b)| byte >= a && byte <= b)
    }

    /// Expands a glyph into strokes. `vertical` is true for vertical text: code 14 then keeps
    /// the command after it, otherwise it skips that command.
    pub fn strokes(&self, code: u32, vertical: bool) -> Result<ShxStrokes, ShxError> {
        let glyph = self
            .glyph(code)
            .ok_or_else(|| fail(ShxErrorReason::NoSuchGlyph, 0))?;
        let mut run = Run {
            font: self,
            vertical,
            strokes: Vec::new(),
            steps: 0,
            pos: [0.0, 0.0],
            scale: 1.0,
            pen: true,
            stack: Vec::new(),
        };
        run.run(&glyph.definition, 0)?;
        Ok(ShxStrokes {
            strokes: run.strokes,
            end: run.pos,
        })
    }
}

fn font_info(name: String, rest: &[u8], unifont: bool) -> ShxFontInfo {
    let byte = |i: usize| rest.get(i).copied().unwrap_or(0);
    ShxFontInfo {
        name,
        above: byte(0),
        below: byte(1),
        modes: byte(2),
        encoding: unifont.then(|| byte(3)),
        embedding: unifont.then(|| byte(4)),
    }
}

enum Cmd {
    End,
    Down,
    Up,
    Mul(u8),
    Div(u8),
    Push,
    Pop,
    Sub(u32),
    Step(i8, i8),
    Steps(Vec<(i8, i8)>),
    Octant {
        radius: u8,
        flags: u8,
    },
    Fractional {
        start: u8,
        end: u8,
        radius: u16,
        flags: u8,
    },
    Bulge(i8, i8, i8),
    Bulges(Vec<(i8, i8, i8)>),
    Vertical,
    Vector {
        length: u8,
        direction: u8,
    },
}

const DIRECTIONS: [(f64, f64); 16] = [
    (1.0, 0.0),
    (1.0, 0.5),
    (1.0, 1.0),
    (0.5, 1.0),
    (0.0, 1.0),
    (-0.5, 1.0),
    (-1.0, 1.0),
    (-1.0, 0.5),
    (-1.0, 0.0),
    (-1.0, -0.5),
    (-1.0, -1.0),
    (-0.5, -1.0),
    (0.0, -1.0),
    (0.5, -1.0),
    (1.0, -1.0),
    (1.0, -0.5),
];

struct Run<'a> {
    font: &'a ShxFont,
    vertical: bool,
    strokes: Vec<ShxStroke>,
    steps: usize,
    pos: [f64; 2],
    scale: f64,
    pen: bool,
    stack: Vec<[f64; 2]>,
}

impl Run<'_> {
    fn operand(&self, def: &[u8], i: &mut usize) -> Result<u8, ShxError> {
        let b = *def
            .get(*i)
            .ok_or_else(|| fail(ShxErrorReason::BadCode, *i))?;
        *i += 1;
        Ok(b)
    }

    fn next_cmd(&self, def: &[u8], i: &mut usize) -> Result<Cmd, ShxError> {
        let at = *i;
        let code = self.operand(def, i)?;
        Ok(match code {
            0 => Cmd::End,
            1 => Cmd::Down,
            2 => Cmd::Up,
            3 => Cmd::Div(self.operand(def, i)?),
            4 => Cmd::Mul(self.operand(def, i)?),
            5 => Cmd::Push,
            6 => Cmd::Pop,
            7 => match self.font.kind {
                ShxKind::Shapes10 | ShxKind::Shapes11 => Cmd::Sub(self.operand(def, i)? as u32),
                // A unifont names its subshape by a two-byte code, high byte first.
                ShxKind::Unifont => {
                    let hi = self.operand(def, i)? as u32;
                    Cmd::Sub(hi << 8 | self.operand(def, i)? as u32)
                }
                // A big font names it in one byte; `7, 0` is the extended form: a
                // two-byte code (high byte first), then origin x, origin y, width and
                // height. This reader places the subshape at the pen and does not use them.
                ShxKind::Bigfont => match self.operand(def, i)? {
                    0 => {
                        let hi = self.operand(def, i)? as u32;
                        let number = hi << 8 | self.operand(def, i)? as u32;
                        for _ in 0..4 {
                            self.operand(def, i)?;
                        }
                        Cmd::Sub(number)
                    }
                    number => Cmd::Sub(number as u32),
                },
            },
            8 => Cmd::Step(self.operand(def, i)? as i8, self.operand(def, i)? as i8),
            9 => {
                let mut pairs = Vec::new();
                loop {
                    let (x, y) = (self.operand(def, i)? as i8, self.operand(def, i)? as i8);
                    if x == 0 && y == 0 {
                        break;
                    }
                    pairs.push((x, y));
                    if pairs.len() > MAX_GLYPH_BYTES {
                        return Err(fail(ShxErrorReason::BadCode, *i));
                    }
                }
                Cmd::Steps(pairs)
            }
            0x0A => Cmd::Octant {
                radius: self.operand(def, i)?,
                flags: self.operand(def, i)?,
            },
            0x0B => {
                let start = self.operand(def, i)?;
                let end = self.operand(def, i)?;
                let high = self.operand(def, i)? as u16;
                let low = self.operand(def, i)? as u16;
                Cmd::Fractional {
                    start,
                    end,
                    radius: high << 8 | low,
                    flags: self.operand(def, i)?,
                }
            }
            0x0C => Cmd::Bulge(
                self.operand(def, i)? as i8,
                self.operand(def, i)? as i8,
                self.operand(def, i)? as i8,
            ),
            0x0D => {
                let mut triples = Vec::new();
                loop {
                    let (x, y) = (self.operand(def, i)? as i8, self.operand(def, i)? as i8);
                    if x == 0 && y == 0 {
                        break;
                    }
                    triples.push((x, y, self.operand(def, i)? as i8));
                    if triples.len() > MAX_GLYPH_BYTES {
                        return Err(fail(ShxErrorReason::BadCode, *i));
                    }
                }
                Cmd::Bulges(triples)
            }
            0x0E => Cmd::Vertical,
            0x0F => return Err(fail(ShxErrorReason::BadCode, at)),
            b => Cmd::Vector {
                length: b >> 4,
                direction: b & 15,
            },
        })
    }

    fn line_to(&mut self, to: [f64; 2], arc: Option<ShxArc>) -> Result<(), ShxError> {
        if self.strokes.len() >= MAX_STROKES {
            return Err(fail(ShxErrorReason::TooManyStrokes, 0));
        }
        self.strokes.push(ShxStroke {
            pen_down: self.pen,
            from: self.pos,
            to,
            arc,
        });
        self.pos = to;
        Ok(())
    }

    fn step(&mut self, dx: f64, dy: f64) -> Result<(), ShxError> {
        let to = [self.pos[0] + dx * self.scale, self.pos[1] + dy * self.scale];
        self.line_to(to, None)
    }

    fn arc(
        &mut self,
        center: [f64; 2],
        radius: f64,
        start: f64,
        sweep: f64,
    ) -> Result<(), ShxError> {
        let end = start + sweep;
        let to = [
            center[0] + radius * end.cos(),
            center[1] + radius * end.sin(),
        ];
        self.line_to(
            to,
            Some(ShxArc {
                center,
                radius,
                start_angle: start,
                sweep,
            }),
        )
    }

    /// An arc from the pen that starts at `start` radians on a circle of `radius`.
    fn arc_from_pen(&mut self, radius: f64, start: f64, sweep: f64) -> Result<(), ShxError> {
        let center = [
            self.pos[0] - radius * start.cos(),
            self.pos[1] - radius * start.sin(),
        ];
        self.arc(center, radius, start, sweep)
    }

    fn bulge(&mut self, dx: i8, dy: i8, bulge: i8) -> Result<(), ShxError> {
        let (cx, cy) = (dx as f64 * self.scale, dy as f64 * self.scale);
        let b = bulge as f64 / 127.0;
        let chord = (cx * cx + cy * cy).sqrt();
        // A zero chord has no arc through it (the centre would be NaN).
        if b == 0.0 || chord == 0.0 {
            return self.step(dx as f64, dy as f64);
        }
        let mid = [self.pos[0] + cx / 2.0, self.pos[1] + cy / 2.0];
        // the centre sits on the left of the chord for a counter-clockwise arc
        let offset = chord * (1.0 - b * b) / (4.0 * b);
        let center = [mid[0] - cy / chord * offset, mid[1] + cx / chord * offset];
        let radius = chord * (1.0 + b * b) / (4.0 * b.abs());
        let start = (self.pos[1] - center[1]).atan2(self.pos[0] - center[0]);
        let sweep = 4.0 * b.atan();
        let to = [self.pos[0] + cx, self.pos[1] + cy];
        if self.strokes.len() >= MAX_STROKES {
            return Err(fail(ShxErrorReason::TooManyStrokes, 0));
        }
        self.strokes.push(ShxStroke {
            pen_down: self.pen,
            from: self.pos,
            to,
            arc: Some(ShxArc {
                center,
                radius,
                start_angle: start,
                sweep,
            }),
        });
        self.pos = to;
        Ok(())
    }

    fn run(&mut self, def: &[u8], depth: usize) -> Result<(), ShxError> {
        use std::f64::consts::FRAC_PI_4 as OCTANT;
        let mut i = 0;
        while i < def.len() {
            self.steps += 1;
            if self.steps > MAX_STEPS {
                return Err(fail(ShxErrorReason::TooManySteps, i));
            }
            let at = i;
            match self.next_cmd(def, &mut i)? {
                Cmd::End => return Ok(()),
                Cmd::Down => self.pen = true,
                Cmd::Up => self.pen = false,
                Cmd::Mul(m) => self.scale *= m as f64,
                Cmd::Div(0) => return Err(fail(ShxErrorReason::BadState, at)),
                Cmd::Div(d) => self.scale /= d as f64,
                Cmd::Push => {
                    if self.stack.len() >= MAX_POSITION_STACK {
                        return Err(fail(ShxErrorReason::BadState, at));
                    }
                    self.stack.push(self.pos);
                }
                Cmd::Pop => {
                    self.pos = self
                        .stack
                        .pop()
                        .ok_or_else(|| fail(ShxErrorReason::BadState, at))?;
                }
                Cmd::Sub(code) => {
                    if depth >= MAX_SUBSHAPE_DEPTH {
                        return Err(fail(ShxErrorReason::SubshapeDepth, at));
                    }
                    let glyph = self
                        .font
                        .glyph(code)
                        .ok_or_else(|| fail(ShxErrorReason::SubshapeMissing, at))?;
                    let scale = self.scale;
                    self.run(&glyph.definition, depth + 1)?;
                    self.scale = scale;
                }
                Cmd::Step(x, y) => self.step(x as f64, y as f64)?,
                Cmd::Steps(pairs) => {
                    for (x, y) in pairs {
                        self.step(x as f64, y as f64)?;
                    }
                }
                Cmd::Vector { length, direction } => {
                    let (dx, dy) = DIRECTIONS[direction as usize];
                    self.step(dx * length as f64, dy * length as f64)?;
                }
                Cmd::Octant { radius, flags } => {
                    let clockwise = flags & 0x80 != 0;
                    let start = ((flags >> 4) & 7) as f64 * OCTANT;
                    let span = if flags & 7 == 0 { 8 } else { flags & 7 } as f64 * OCTANT;
                    let sweep = if clockwise { -span } else { span };
                    self.arc_from_pen(radius as f64 * self.scale, start, sweep)?;
                }
                Cmd::Fractional {
                    start,
                    end,
                    radius,
                    flags,
                } => {
                    let clockwise = flags & 0x80 != 0;
                    let octant = ((flags >> 4) & 7) as f64;
                    let count = if flags & 7 == 0 {
                        8.0
                    } else {
                        (flags & 7) as f64
                    };
                    let unit = OCTANT / 256.0;
                    let (a, b) = if clockwise {
                        (
                            octant * OCTANT - start as f64 * unit,
                            (octant - count) * OCTANT + end as f64 * unit,
                        )
                    } else {
                        let last = if end == 0 { count } else { count - 1.0 };
                        (
                            octant * OCTANT + start as f64 * unit,
                            (octant + last) * OCTANT + end as f64 * unit,
                        )
                    };
                    let mut sweep = b - a;
                    if !clockwise && sweep <= 0.0 {
                        sweep += 2.0 * std::f64::consts::PI;
                    }
                    if clockwise && sweep >= 0.0 {
                        sweep -= 2.0 * std::f64::consts::PI;
                    }
                    self.arc_from_pen(radius as f64 * self.scale, a, sweep)?;
                }
                Cmd::Bulge(x, y, b) => self.bulge(x, y, b)?,
                Cmd::Bulges(triples) => {
                    for (x, y, b) in triples {
                        self.bulge(x, y, b)?;
                    }
                }
                Cmd::Vertical => {
                    if !self.vertical {
                        // skip the command after it, operands included
                        self.next_cmd(def, &mut i)?;
                    }
                }
            }
        }
        Ok(())
    }
}
