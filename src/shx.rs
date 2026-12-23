//! Compiled AutoCAD shape, font and big font files (.shx).
//!
//! Pure parsing: bytes in, glyphs out as pen-up and pen-down strokes, with arcs kept as arcs.
//! Nothing here opens a file or looks for one; the caller decides which files a style names.
//!
//! # What is read
//!
//! `AutoCAD-86 shapes`, `unifont` and `bigfont` files, versions `1.0` and `1.1` of each. A
//! [ShxFont] keeps the whole file as one shared `Arc<[u8]>` and an index of its records; no
//! glyph is copied out of it, so a clone is two reference counts. A text style names a font and
//! maybe a big font: [ShxFace] holds the pair and says which of them draws a code, and an
//! [ShxPen] draws a string with it, since AutoCAD draws a string with one pen whose position,
//! scale and pushed positions carry from a glyph to the next.
//!
//! # Units
//!
//! [ShxFont::strokes] gives a single glyph in its font's own units, where
//! [ShxFont::above] is the height of a capital. An [ShxPen] gives every glyph of a string in
//! the units of the face's main font ([ShxFace::above] is the cap height, the baseline is at
//! y 0 and the string starts at the origin); a big font's glyphs are scaled to it. Nothing is
//! scaled by a text height: multiply by `height / above`.
//!
//! # What it is verified against
//!
//! The layouts and the drawing rules follow the format notes of `cadsmith/shxio`
//! (`docs/shx.md`, MIT), which were established from 1,479 shipped files and measured against
//! AutoCAD's own strokes, and its tests for the edge cases: the bigfont header and its hash
//! table of slots, records whose name has no terminator, the two ways a shapes file or a
//! bigfont and a unifont run a bad program, code 14, the arcs and extended bigfont references.
//! This reader was run over 560 real fonts (shapes 1.0 and 1.1, unifonts, bigfonts including
//! the extended ones): every file with one of the six headings and a whole index loads, every
//! glyph expands to finite strokes within the limits below, and strings of Latin, Czech,
//! Chinese, Japanese and Korean text were looked at, both ways up. No real font is shipped:
//! the tests build their files in memory with encoders of their own.
//!
//! A damaged file is read rather than refused: a record or an index entry that runs past the
//! end of the file is kept as far as it goes ([ShxFont::cut_records] counts them), and a
//! missing `EOF` trailer, repeated numbers and bytes after the last record are accepted. Only
//! a file that ends inside its header or index is [ShxErrorReason::Truncated].
//!
//! # Limits
//!
//! Hostile input ends in a typed [ShxError] or in a glyph that ends early
//! ([ShxStrokes::stopped]), never in a panic or unbounded work: 8 MiB a file, 65,536 records,
//! 65,536 commands and 65,536 strokes a glyph, 4,194,304 commands and 1,048,576 strokes a
//! pen, subshapes 64 deep, a scale of 16,777,216.
//!
//! Not known: what the first 16-bit field of a bigfont header means, and what makes a
//! compiler write version 1.1; neither changes how a file is read.

use std::borrow::Cow;
use std::sync::Arc;

/// Largest file accepted.
pub const MAX_FILE_BYTES: usize = 8 * 1024 * 1024;
/// Most records a file may hold.
pub const MAX_GLYPHS: usize = 65_536;
/// Deepest nesting of subshape calls.
pub const MAX_SUBSHAPE_DEPTH: usize = 64;
/// Most strokes one glyph may produce.
pub const MAX_STROKES: usize = 65_536;
/// Most commands one glyph may run, subshapes and the members of a series included.
pub const MAX_STEPS: usize = 65_536;
/// Most strokes one pen may produce over a whole string.
pub const MAX_RUN_STROKES: usize = 1 << 20;
/// Most commands one pen may run over a whole string.
pub const MAX_RUN_STEPS: usize = 1 << 22;
/// Positions codes 5 and 6 hold, as AutoCAD does.
pub const MAX_POSITION_STACK: usize = 4;
/// Largest scale code 4 may reach; no real font comes near it, and it keeps every coordinate
/// finite.
pub const MAX_SCALE: f64 = 16_777_216.0;

/// The height AutoCAD takes for a font whose header gives 0.
const DEFAULT_ABOVE: f64 = 8.0;
/// What an extended reference takes off the pen across, past the font's height.
const PRIMITIVE_ADVANCE: f64 = 3.0;
const QUESTION: u32 = 0x3F;
const SPACE: u32 = 0x20;

/// Which layout a file uses. `unifont 1.1` and `bigfont 1.1` are laid out as their 1.0 forms
/// and share their variants; [ShxFont::version] tells them apart.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShxKind {
    /// `AutoCAD-86 shapes 1.0`: shapes numbered by a byte code, or by more in some files.
    Shapes10,
    /// `AutoCAD-86 shapes 1.1`: the same layout, mostly with numbers above 255.
    Shapes11,
    /// `AutoCAD-86 unifont`: shapes numbered by Unicode code point.
    Unifont,
    /// `AutoCAD-86 bigfont`: shapes numbered by one byte or by a lead and a trail byte.
    Bigfont,
}

/// Why a file was refused, a glyph ended early, or a part of it was passed over.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShxErrorReason {
    /// The first bytes are not the heading of a shapes file, unifont or bigfont, 1.0 or 1.1.
    BadHeader,
    /// The file ends inside its header or its index.
    Truncated,
    /// More than 8 MiB.
    FileTooLarge,
    /// More than 65,536 records.
    TooManyGlyphs,
    /// Subshapes nested deeper than 64, a shape calling itself or one of its callers, or an
    /// extended reference inside another.
    SubshapeDepth,
    /// A subshape call names a shape no font of the face holds.
    SubshapeMissing,
    /// Code 15, a series passed over by code 14 in a shapes file or a bigfont, or a program
    /// that runs past the end of its record.
    BadCode,
    /// A pop with nothing pushed, a fifth push, a scale of 0 or one past [MAX_SCALE].
    BadState,
    /// More strokes than a glyph or a pen may produce.
    TooManyStrokes,
    /// More commands than a glyph or a pen may run.
    TooManySteps,
    /// The glyph the caller asked for is not in the file.
    NoSuchGlyph,
}

/// A refused file, or what went wrong in a glyph, with the byte offset in the file it was
/// found at (0 for [ShxErrorReason::NoSuchGlyph]).
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("shx: {reason:?} at byte {offset}")]
pub struct ShxError {
    /// What went wrong.
    pub reason: ShxErrorReason,
    /// Where in the file.
    pub offset: usize,
}

/// The font description: shape 0 of a file, as it is stored.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShxFontInfo {
    /// The description, bytes that are not UTF-8 replaced.
    pub name: String,
    /// Height of a capital letter, in font units. 0 stands for 8, see [ShxFont::above].
    pub above: u8,
    /// Depth of a descender, in font units.
    pub below: u8,
    /// 0 horizontal only, 2 dual orientation (a vertical form exists).
    pub modes: u8,
    /// Unifont only: 0 Unicode, 1 packed multibyte, 2 shape file.
    pub encoding: Option<u8>,
    /// Unifont only: the embedding flags.
    pub embedding: Option<u8>,
    /// Bigfont only: the character width an extended big font gives after its height, a zero
    /// and its modes; none when the header ends after the modes.
    pub width: Option<u8>,
}

/// One glyph as stored, borrowed from its font: its number, its name and its codes, not yet
/// interpreted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ShxGlyph<'a> {
    /// The shape number: a byte code, a code point, or `lead << 8 | trail`.
    pub code: u32,
    /// The name, in the bytes of whatever code page the font was written in. Fonts keep
    /// names of upper case only, so most glyphs of a text font have an empty one. A record
    /// without a name terminator has the bytes up to the next zero in the file.
    pub name: &'a [u8],
    /// The codes of the record after its name, the end code and what follows it included.
    /// The interpreter of a shapes file or a bigfont reads on past the record when its
    /// program does not end inside it, as AutoCAD does, so this is empty for a record whose
    /// name has no terminator while the glyph still draws.
    pub definition: &'a [u8],
}

impl<'a> ShxGlyph<'a> {
    /// The name as text, bytes that are not UTF-8 replaced.
    pub fn name_lossy(&self) -> Cow<'a, str> {
        String::from_utf8_lossy(self.name)
    }
}

/// An arc kept as an arc: angles in radians, sweep positive counter-clockwise.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ShxArc {
    /// The centre of the circle.
    pub center: [f64; 2],
    /// Its radius.
    pub radius: f64,
    /// The angle of the stroke's start seen from the centre.
    pub start_angle: f64,
    /// The signed angle to its end.
    pub sweep: f64,
}

/// One pen movement. `arc` is set when the movement follows an arc rather than the chord.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ShxStroke {
    /// False for a move with the pen up.
    pub pen_down: bool,
    /// Where it starts. Not always where the stroke before ended: a pop (code 6) and an
    /// extended reference of a big font move the pen without a stroke.
    pub from: [f64; 2],
    /// Where it ends.
    pub to: [f64; 2],
    /// The arc it follows, if it is not straight.
    pub arc: Option<ShxArc>,
}

/// A glyph expanded into strokes.
#[derive(Debug, Clone, PartialEq)]
pub struct ShxStrokes {
    /// The pen movements, in the order they were made.
    pub strokes: Vec<ShxStroke>,
    /// Where the pen was when the glyph began.
    pub start: [f64; 2],
    /// Where the pen ended: the start of the next character.
    pub end: [f64; 2],
    /// Why the glyph ended before its end code, if it did. What was drawn up to there is in
    /// `strokes`, as AutoCAD draws it.
    pub stopped: Option<ShxError>,
    /// The first fault the glyph was drawn past, if any: a subshape that is missing and was
    /// passed over or replaced by the question mark, a pop on nothing a unifont forgives, a
    /// scale of 0, a fault that ended only an extended reference's primitive, or a program
    /// running past its record.
    pub forgiven: Option<ShxError>,
}

/// What a string draws: the strokes of each of its glyphs, in the order given.
#[derive(Debug, Clone, PartialEq)]
pub struct ShxRun {
    /// One entry a glyph; a glyph that is none has no strokes and starts where it ends.
    pub glyphs: Vec<ShxStrokes>,
    /// Where the pen ended.
    pub end: [f64; 2],
}

fn fail(reason: ShxErrorReason, offset: usize) -> ShxError {
    ShxError { reason, offset }
}

/// A record's place in the file: its number, its name, where its program starts and where
/// the record ends.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Record {
    code: u16,
    name: u32,
    name_end: u32,
    program: u32,
    end: u32,
}

/// What the index of a file gives.
#[derive(Debug)]
struct Head {
    kind: ShxKind,
    version: (u8, u8),
    info: Option<ShxFontInfo>,
    above: f64,
    below: f64,
    width: f64,
    escape_ranges: Vec<(u16, u16)>,
    leads: [u64; 4],
    /// In the order of their numbers, shape 0 left out.
    records: Vec<Record>,
    cut_records: usize,
}

/// A parsed font: the file's bytes, shared, and an index of its records. Cloning one copies
/// no glyph.
#[derive(Clone)]
pub struct ShxFont {
    bytes: Arc<[u8]>,
    head: Arc<Head>,
}

impl std::fmt::Debug for ShxFont {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ShxFont")
            .field("kind", &self.head.kind)
            .field("version", &self.head.version)
            .field("info", &self.head.info)
            .field("glyphs", &self.head.records.len())
            .field("bytes", &self.bytes.len())
            .finish()
    }
}

/// Two fonts are equal when their files are: the index follows from the bytes.
impl PartialEq for ShxFont {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.bytes, &other.bytes) || self.bytes == other.bytes
    }
}

/// Reads bytes from `pos` up to `limit`. Past the limit every byte is 0, which ends a shape
/// as the zeros after a record do, so no read needs a check of its own.
struct Stream<'a> {
    bytes: &'a [u8],
    pos: usize,
    limit: usize,
    spent: bool,
}

impl<'a> Stream<'a> {
    fn new(bytes: &'a [u8], pos: usize, limit: usize) -> Self {
        Stream {
            bytes,
            pos,
            limit: limit.min(bytes.len()),
            spent: false,
        }
    }

    fn byte(&mut self) -> u8 {
        if self.pos >= self.limit {
            self.spent = true;
            return 0;
        }
        let value = self.bytes.get(self.pos).copied().unwrap_or(0);
        self.pos += 1;
        value
    }

    fn signed(&mut self) -> f64 {
        f64::from(self.byte() as i8)
    }

    fn pair(&mut self) -> [f64; 2] {
        let x = self.signed();
        [x, self.signed()]
    }

    fn little(&mut self) -> u16 {
        let low = self.byte();
        u16::from_le_bytes([low, self.byte()])
    }

    fn big(&mut self) -> u16 {
        let high = self.byte();
        u16::from_be_bytes([high, self.byte()])
    }

    fn word(&mut self) -> u32 {
        let low = u32::from(self.little());
        low | u32::from(self.little()) << 16
    }

    fn skip(&mut self, count: usize) {
        if count > self.limit.saturating_sub(self.pos) {
            self.spent = true;
            self.pos = self.limit;
        } else {
            self.pos += count;
        }
    }

    fn left(&self) -> usize {
        self.limit.saturating_sub(self.pos)
    }
}

const HEADINGS: [(&[u8], ShxKind, (u8, u8)); 6] = [
    (b"AutoCAD-86 shapes 1.0\r\n\x1a", ShxKind::Shapes10, (1, 0)),
    (b"AutoCAD-86 shapes 1.1\r\n\x1a", ShxKind::Shapes11, (1, 1)),
    (b"AutoCAD-86 unifont 1.0\r\n\x1a", ShxKind::Unifont, (1, 0)),
    (b"AutoCAD-86 unifont 1.1\r\n\x1a", ShxKind::Unifont, (1, 1)),
    (b"AutoCAD-86 bigfont 1.0\r\n\x1a", ShxKind::Bigfont, (1, 0)),
    (b"AutoCAD-86 bigfont 1.1\r\n\x1a", ShxKind::Bigfont, (1, 1)),
];

/// A record as an index gives it, before its name is found.
struct Slot {
    code: u16,
    start: usize,
    end: usize,
}

/// The slots of an index and how many of its records the file does not hold whole.
struct Slots {
    slots: Vec<Slot>,
    cut: usize,
    escape_ranges: Vec<(u16, u16)>,
}

impl Slots {
    fn new() -> Self {
        Slots {
            slots: Vec::new(),
            cut: 0,
            escape_ranges: Vec::new(),
        }
    }

    /// Keeps a record of `length` bytes at `start` as far as the file holds it.
    fn keep(&mut self, code: u16, start: usize, length: usize, size: usize) {
        let end = start.saturating_add(length);
        if end > size {
            self.cut += 1;
        }
        if start < size {
            self.slots.push(Slot {
                code,
                start,
                end: end.min(size),
            });
        }
    }
}

/// The index of a shapes file: two hints, a count, a table of numbers and lengths, then the
/// records one after another.
fn read_shapes(bytes: &[u8], at: usize) -> Result<Slots, ShxError> {
    let mut file = Stream::new(bytes, at, bytes.len());
    file.skip(4);
    let count = usize::from(file.little());
    if file.spent || count * 4 > file.left() {
        return Err(fail(ShxErrorReason::Truncated, file.pos));
    }
    let mut start = file.pos + count * 4;
    let mut found = Slots::new();
    for _ in 0..count {
        let code = file.little();
        let length = usize::from(file.little());
        found.keep(code, start, length, bytes.len());
        start = start.saturating_add(length);
    }
    Ok(found)
}

/// The records of a unifont: a count, then a number, a length and a record, to the end of
/// the file. The count is a hint: one real file declares a record fewer than it holds, and
/// others carry a vendor's text after their last record, which is not one.
fn read_unifont(bytes: &[u8], at: usize) -> Result<Slots, ShxError> {
    let mut file = Stream::new(bytes, at, bytes.len());
    let count = usize::from(file.little());
    if file.spent {
        return Err(fail(ShxErrorReason::Truncated, file.pos));
    }
    let mut found = Slots::new();
    let mut read = 0;
    while file.left() >= 4 {
        let code = file.little();
        let length = usize::from(file.little());
        if length > file.left() {
            // Past the count this is what follows the records, not a record cut short.
            if read < count {
                found.keep(code, file.pos, length, bytes.len());
                read += 1;
            }
            break;
        }
        if read >= MAX_GLYPHS {
            return Err(fail(ShxErrorReason::TooManyGlyphs, file.pos));
        }
        found.keep(code, file.pos, length, bytes.len());
        read += 1;
        file.skip(length);
    }
    found.cut += count.saturating_sub(read);
    Ok(found)
}

/// The index of a bigfont: a field of unknown meaning, the number of slots, the number of
/// lead byte ranges, the ranges, then the slots of an open addressing hash table, each a
/// number, a length and an offset. An unused slot is all zero.
fn read_bigfont(bytes: &[u8], at: usize) -> Result<Slots, ShxError> {
    let mut file = Stream::new(bytes, at, bytes.len());
    file.skip(2);
    let count = usize::from(file.little());
    let ranges = usize::from(file.little());
    if file.spent || ranges * 4 + count * 8 > file.left() {
        return Err(fail(ShxErrorReason::Truncated, file.pos));
    }
    let mut found = Slots::new();
    for _ in 0..ranges {
        let low = file.little();
        found.escape_ranges.push((low, file.little()));
    }
    for _ in 0..count {
        let code = file.little();
        let length = usize::from(file.little());
        let start = file.word() as usize;
        if length != 0 || start != 0 {
            found.keep(code, start, length, bytes.len());
        }
    }
    Ok(found)
}

/// Finds each record's name and program. A name runs to the first zero byte from the
/// record's start, however far that is in a shapes file or a bigfont, and to the record's
/// end at most in a unifont, whose records stand apart. The slots are walked in file order
/// so that a file without zeros costs its length once. Of records with the same number the
/// first in the file is kept.
fn index(bytes: &[u8], mut slots: Vec<Slot>, apart: bool) -> Vec<Record> {
    slots.sort_by_key(|slot| slot.start);
    let mut zero: Option<usize> = None;
    let mut records: Vec<Record> = Vec::with_capacity(slots.len());
    for slot in &slots {
        let known = zero.filter(|&z| z >= slot.start);
        let z = known.unwrap_or_else(|| {
            let rest = bytes.get(slot.start..).unwrap_or(&[]);
            let found = rest.iter().position(|&b| b == 0);
            found.map_or(bytes.len(), |p| slot.start + p)
        });
        zero = Some(z);
        let limit = if apart { slot.end } else { bytes.len() };
        let program = (z + 1).min(limit);
        records.push(Record {
            code: slot.code,
            name: slot.start as u32,
            name_end: z.min(limit) as u32,
            program: program as u32,
            end: slot.end.max(program) as u32,
        });
    }
    records.sort_by_key(|record| record.code);
    records.dedup_by_key(|record| record.code);
    records
}

impl ShxFont {
    /// Parses a compiled shape, font or big font file, copying its bytes once.
    pub fn parse(bytes: &[u8]) -> Result<Self, ShxError> {
        if bytes.len() > MAX_FILE_BYTES {
            return Err(fail(ShxErrorReason::FileTooLarge, 0));
        }
        Self::from_shared(Arc::from(bytes))
    }

    /// Parses a compiled shape, font or big font file the caller already holds, without
    /// copying it: the font keeps `bytes` itself.
    pub fn from_shared(bytes: Arc<[u8]>) -> Result<Self, ShxError> {
        if bytes.len() > MAX_FILE_BYTES {
            return Err(fail(ShxErrorReason::FileTooLarge, 0));
        }
        let (heading, kind, version) = HEADINGS
            .iter()
            .find(|(heading, _, _)| bytes.starts_with(heading))
            .copied()
            .ok_or_else(|| fail(ShxErrorReason::BadHeader, 0))?;
        let found = match kind {
            ShxKind::Shapes10 | ShxKind::Shapes11 => read_shapes(&bytes, heading.len())?,
            ShxKind::Unifont => read_unifont(&bytes, heading.len())?,
            ShxKind::Bigfont => read_bigfont(&bytes, heading.len())?,
        };
        let unified = kind == ShxKind::Unifont;
        let mut records = index(&bytes, found.slots, unified);
        let mut leads = [0u64; 4];
        for &(low, high) in &found.escape_ranges {
            for lead in low..=high.min(255) {
                leads[usize::from(lead >> 6)] |= 1 << (lead & 63);
            }
        }
        // Shape 0 is the header in every kind: its name the description, its bytes the sizes.
        let header = records.first().copied().filter(|record| record.code == 0);
        if header.is_some() {
            records.remove(0);
        }
        let info = header.map(|record| {
            let limit = if unified {
                record.end as usize
            } else {
                bytes.len()
            };
            let mut head = Stream::new(&bytes, record.program as usize, limit);
            let (above, below, modes) = (head.byte(), head.byte(), head.byte());
            let (fourth, fifth) = (head.byte(), head.byte());
            let name = bytes.get(record.name as usize..record.name_end as usize);
            ShxFontInfo {
                name: String::from_utf8_lossy(name.unwrap_or(&[])).into_owned(),
                above,
                below,
                modes,
                encoding: unified.then_some(fourth),
                embedding: unified.then_some(fifth),
                width: Some(fourth).filter(|&w| kind == ShxKind::Bigfont && w != 0),
            }
        });
        let above = info
            .as_ref()
            .map(|info| f64::from(info.above))
            .filter(|&above| above != 0.0)
            .unwrap_or(DEFAULT_ABOVE);
        let head = Head {
            kind,
            version,
            above,
            below: info.as_ref().map_or(0.0, |info| f64::from(info.below)),
            width: info
                .as_ref()
                .and_then(|info| info.width)
                .map_or(above, f64::from),
            info,
            escape_ranges: found.escape_ranges,
            leads,
            records,
            cut_records: found.cut,
        };
        Ok(ShxFont {
            bytes,
            head: Arc::new(head),
        })
    }

    /// The file the font was parsed from, shared with it.
    pub fn bytes(&self) -> &Arc<[u8]> {
        &self.bytes
    }

    /// Which layout the file uses.
    pub fn kind(&self) -> ShxKind {
        self.head.kind
    }

    /// The version its heading gives: `(1, 0)` or `(1, 1)`.
    pub fn version(&self) -> (u8, u8) {
        self.head.version
    }

    /// The font description, shape 0. A file of shapes for linetypes or SHAPE entities has
    /// none.
    pub fn info(&self) -> Option<&ShxFontInfo> {
        self.head.info.as_ref()
    }

    /// Font units in the height of a capital: never 0, since AutoCAD takes 8 for a header
    /// that gives 0 and for a file without one.
    pub fn above(&self) -> f64 {
        self.head.above
    }

    /// Font units under the baseline.
    pub fn below(&self) -> f64 {
        self.head.below
    }

    /// The character width an extended big font gives, in font units; [ShxFont::above] for
    /// any other font.
    pub fn width(&self) -> f64 {
        self.head.width
    }

    /// Bigfont lead ranges as the file stores them (inclusive): a byte inside one starts a
    /// two byte character.
    pub fn escape_ranges(&self) -> &[(u16, u16)] {
        &self.head.escape_ranges
    }

    /// How many records the index names that the file does not hold whole: such a file is a
    /// truncated copy. A record cut short reads as zeros past the end of the file, one that
    /// starts past it is not in the font.
    pub fn cut_records(&self) -> usize {
        self.head.cut_records
    }

    fn record(&self, code: u32) -> Option<Record> {
        let code = u16::try_from(code).ok()?;
        let records = &self.head.records;
        let at = records.binary_search_by_key(&code, |record| record.code);
        at.ok().and_then(|at| records.get(at)).copied()
    }

    fn view(&self, record: &Record) -> ShxGlyph<'_> {
        let slice = |from: u32, to: u32| {
            let range = from as usize..to.max(from) as usize;
            self.bytes.get(range).unwrap_or(&[])
        };
        ShxGlyph {
            code: u32::from(record.code),
            name: slice(record.name, record.name_end),
            definition: slice(record.program, record.end),
        }
    }

    /// The stored glyph for a code, if the file has it. Shape 0 is the font's header, not a
    /// glyph: see [ShxFont::info].
    pub fn glyph(&self, code: u32) -> Option<ShxGlyph<'_>> {
        self.record(code).map(|record| self.view(&record))
    }

    /// Every stored glyph in code order, shape 0 left out.
    pub fn glyphs(&self) -> impl ExactSizeIterator<Item = ShxGlyph<'_>> + '_ {
        self.head.records.iter().map(|record| self.view(record))
    }

    fn record_named(&self, name: &str) -> Option<Record> {
        if name.is_empty() {
            return None;
        }
        let records = &self.head.records;
        let named = |record: &&Record| self.view(record).name.eq_ignore_ascii_case(name.as_bytes());
        records.iter().find(named).copied()
    }

    /// The glyph called `name`, whatever its case, as a SHAPE entity or a complex linetype
    /// names one; the first by number when several share a name. Looks through every record.
    pub fn glyph_named(&self, name: &str) -> Option<ShxGlyph<'_>> {
        self.record_named(name).map(|record| self.view(&record))
    }

    /// True when `byte` is the first byte of a two byte character (inside an escape range).
    pub fn is_lead_byte(&self, byte: u8) -> bool {
        self.head.leads[usize::from(byte >> 6)] >> (byte & 63) & 1 == 1
    }

    fn fonts(&self) -> Fonts<'_> {
        Fonts {
            main: self,
            big: None,
        }
    }

    /// Expands one glyph into strokes with a fresh pen, in this font's units. `vertical` is
    /// true for vertical text: code 14 then keeps the command after it.
    ///
    /// The only error is a glyph the file does not hold. A bad program is drawn up to where
    /// it goes wrong, as AutoCAD draws it, and [ShxStrokes::stopped] says why it ended.
    pub fn strokes(&self, code: u32, vertical: bool) -> Result<ShxStrokes, ShxError> {
        let record = self
            .record(code)
            .ok_or_else(|| fail(ShxErrorReason::NoSuchGlyph, 0))?;
        let mut pen = ShxPen::with(self.fonts(), vertical);
        Ok(pen.draw(Some(ShxFaceGlyph { font: self, record })))
    }
}

/// The fonts of a face, borrowed.
#[derive(Clone, Copy)]
struct Fonts<'a> {
    main: &'a ShxFont,
    big: Option<&'a ShxFont>,
}

impl<'a> Fonts<'a> {
    fn find(font: Option<&'a ShxFont>, code: u32) -> Option<ShxFaceGlyph<'a>> {
        let font = font?;
        let record = font.record(code)?;
        Some(ShxFaceGlyph { font, record })
    }

    fn unified(self) -> bool {
        self.main.kind() == ShxKind::Unifont
    }

    fn single(self, code: u32) -> Option<ShxFaceGlyph<'a>> {
        if code == 0 {
            return None;
        }
        let spaced = (self.unified() && code == SPACE).then_some(self.big);
        Self::find(spaced.flatten(), code)
            .or_else(|| Self::find(Some(self.main), code))
            .or_else(|| Self::find(self.big.filter(|_| !self.unified()), code))
            .or_else(|| self.missing())
    }

    fn pair(self, code: u32) -> Option<ShxFaceGlyph<'a>> {
        if code == 0 {
            return None;
        }
        Self::find(self.big, code).or_else(|| self.missing())
    }

    fn missing(self) -> Option<ShxFaceGlyph<'a>> {
        let (first, second) = if self.unified() {
            (self.big, Some(self.main))
        } else {
            (Some(self.main), self.big)
        };
        Self::find(first, QUESTION).or_else(|| Self::find(second, QUESTION))
    }
}

/// A glyph picked to draw and the font it is in: what the lookups of an [ShxFace] give and
/// an [ShxPen] draws.
#[derive(Debug, Clone, Copy)]
pub struct ShxFaceGlyph<'a> {
    font: &'a ShxFont,
    record: Record,
}

impl<'a> ShxFaceGlyph<'a> {
    /// The font the glyph is in: the face's main font or its big font.
    pub fn font(&self) -> &'a ShxFont {
        self.font
    }

    /// The number the glyph is stored under, which is not the code asked for when the
    /// question mark stands in.
    pub fn code(&self) -> u32 {
        u32::from(self.record.code)
    }

    /// The glyph as stored.
    pub fn glyph(&self) -> ShxGlyph<'a> {
        self.font.view(&self.record)
    }
}

/// Two picks are equal when they are the same record of the same font.
impl PartialEq for ShxFaceGlyph<'_> {
    fn eq(&self, other: &Self) -> bool {
        std::ptr::eq(self.font, other.font) && self.record == other.record
    }
}

/// The fonts a text style names: its font and, when it names one, its big font. It says
/// which of them draws a code. Both are shared, so a face is cheap to build, clone and keep
/// for a style.
#[derive(Debug, Clone, PartialEq)]
pub struct ShxFace {
    main: ShxFont,
    big: Option<ShxFont>,
}

impl ShxFace {
    /// A face of `main` and, when the style names one, the big font `big`.
    pub fn new(main: ShxFont, big: Option<ShxFont>) -> Self {
        ShxFace { main, big }
    }

    fn fonts(&self) -> Fonts<'_> {
        Fonts {
            main: &self.main,
            big: self.big.as_ref(),
        }
    }

    /// The style's font.
    pub fn main(&self) -> &ShxFont {
        &self.main
    }

    /// The style's big font, if it names one.
    pub fn big(&self) -> Option<&ShxFont> {
        self.big.as_ref()
    }

    /// The cap height in the units an [ShxPen] of this face draws in: the main font's
    /// [ShxFont::above].
    pub fn above(&self) -> f64 {
        self.main.above()
    }

    /// The glyph for a code standing alone, a byte or a code point: the main font's, then
    /// the big font's, then the question mark. A unifont does not fall back on its big font,
    /// and takes a space from it first. Code 0 is a font's header and gives none, which
    /// draws nothing and does not advance.
    pub fn single(&self, code: u32) -> Option<ShxFaceGlyph<'_>> {
        self.fonts().single(code)
    }

    /// The glyph for a lead and a trail byte, stored as `lead << 8 | trail`: the big font's,
    /// or the question mark.
    pub fn pair(&self, lead: u8, trail: u8) -> Option<ShxFaceGlyph<'_>> {
        self.fonts().pair(u32::from(lead) << 8 | u32::from(trail))
    }

    /// The glyph for a code a text gives as a number (`%%nnn`): as [ShxFace::single], but a
    /// unifont keeps it from its big font, space and question mark included.
    pub fn typed(&self, code: u32) -> Option<ShxFaceGlyph<'_>> {
        let fonts = self.fonts();
        if code == 0 || !fonts.unified() {
            return fonts.single(code);
        }
        let main = Some(fonts.main);
        Fonts::find(main, code).or_else(|| Fonts::find(main, QUESTION))
    }

    /// The glyph called `name` in the main font, whatever its case, as a SHAPE entity or a
    /// complex linetype names one.
    pub fn named(&self, name: &str) -> Option<ShxFaceGlyph<'_>> {
        let record = self.main.record_named(name)?;
        Some(ShxFaceGlyph {
            font: &self.main,
            record,
        })
    }

    /// What stands for a code no font has: the question mark of the main font, then the big
    /// font's; a unifont has them the other way round. None when neither has one.
    pub fn missing(&self) -> Option<ShxFaceGlyph<'_>> {
        self.fonts().missing()
    }

    /// True when `byte` starts a two byte character of the big font.
    pub fn is_lead_byte(&self, byte: u8) -> bool {
        self.big.as_ref().is_some_and(|big| big.is_lead_byte(byte))
    }

    /// The glyphs of a string of bytes in the style's code page: a lead byte of the big font
    /// and the byte after it are one glyph ([ShxFace::pair]), any other byte one of its own
    /// ([ShxFace::single]).
    pub fn glyphs_of_bytes(&self, text: &[u8]) -> Vec<Option<ShxFaceGlyph<'_>>> {
        let mut glyphs = Vec::with_capacity(text.len());
        let mut bytes = text.iter().copied();
        while let Some(byte) = bytes.next() {
            let trail = self.is_lead_byte(byte).then(|| bytes.next()).flatten();
            glyphs.push(match trail {
                Some(trail) => self.pair(byte, trail),
                None => self.single(u32::from(byte)),
            });
        }
        glyphs
    }

    /// A pen at the origin for a string of this face. `vertical` is true for text running
    /// down the page: code 14 then keeps the command after it.
    pub fn pen(&self, vertical: bool) -> ShxPen<'_> {
        ShxPen::with(self.fonts(), vertical)
    }

    /// Draws `glyphs` one after another with one pen and gives the strokes of each, in the
    /// main font's units.
    pub fn run(&self, glyphs: &[Option<ShxFaceGlyph<'_>>], vertical: bool) -> ShxRun {
        let mut pen = self.pen(vertical);
        let glyphs = glyphs.iter().map(|&glyph| pen.draw(glyph)).collect();
        ShxRun {
            glyphs,
            end: pen.position(),
        }
    }
}

/// The state AutoCAD draws a string with, carried from a glyph to the next: where the pen
/// is, its scale, the positions pushed and, in a shapes file or a bigfont, whether code 14
/// waits for a command. The pen comes down at the start of every glyph.
///
/// Coordinates are in the units of the face's main font: the baseline at y 0, the string
/// starting at the origin and [ShxFace::above] the height of a capital.
#[derive(Clone)]
pub struct ShxPen<'a> {
    fonts: Fonts<'a>,
    vertical: bool,
    at: [f64; 2],
    scale: f64,
    down: bool,
    passing: bool,
    closed: bool,
    pushed: [[f64; 2]; MAX_POSITION_STACK],
    depth: usize,
    steps: usize,
    strokes: usize,
}

impl std::fmt::Debug for ShxPen<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ShxPen")
            .field("vertical", &self.vertical)
            .field("position", &self.at)
            .field("scale", &self.scale)
            .field("closed", &self.closed)
            .finish_non_exhaustive()
    }
}

impl<'a> ShxPen<'a> {
    fn with(fonts: Fonts<'a>, vertical: bool) -> Self {
        ShxPen {
            fonts,
            vertical,
            at: [0.0, 0.0],
            scale: 1.0,
            down: true,
            passing: false,
            closed: false,
            pushed: [[0.0, 0.0]; MAX_POSITION_STACK],
            depth: 0,
            steps: 0,
            strokes: 0,
        }
    }

    /// Where the pen is: where the next glyph starts.
    pub fn position(&self) -> [f64; 2] {
        self.at
    }

    /// The scale codes 3 and 4 have left, which holds for the next glyph.
    pub fn scale(&self) -> f64 {
        self.scale
    }

    /// True once the string was ended, by code 15 or a fifth push in a unifont or by the
    /// pen's budget: no glyph after that draws or moves the pen.
    pub fn is_closed(&self) -> bool {
        self.closed
    }

    /// Draws one glyph where the pen is and gives its strokes. No glyph (a code no font has
    /// and no question mark to stand for it) draws nothing and does not advance.
    pub fn draw(&mut self, glyph: Option<ShxFaceGlyph<'a>>) -> ShxStrokes {
        let start = self.at;
        let Some(glyph) = glyph.filter(|_| !self.closed) else {
            return ShxStrokes {
                strokes: Vec::new(),
                start,
                end: start,
                stopped: None,
                forgiven: None,
            };
        };
        let unit = self.fonts.main.above() / glyph.font.above();
        let mut walk = Walk {
            pen: self,
            font: glyph.font,
            unit,
            frame: None,
            running: Vec::new(),
            steps: 0,
            exhausted: false,
            strokes: Vec::new(),
            first_fault: None,
            last_fault: None,
            faults: 0,
        };
        let going = walk.walk(glyph, unit);
        let stopped = !going || walk.exhausted;
        let Walk {
            strokes,
            first_fault,
            last_fault,
            faults,
            ..
        } = walk;
        // Code 14 left at the end of a glyph passes the next glyph's first command, but not
        // out of a unifont.
        self.passing = self.passing && glyph.font.kind() != ShxKind::Unifont;
        let ended = last_fault.or_else(|| Some(fail(ShxErrorReason::BadCode, 0)));
        ShxStrokes {
            strokes,
            start,
            end: self.at,
            stopped: if stopped { ended } else { None },
            forgiven: first_fault.filter(|_| !stopped || faults > 1),
        }
    }
}

/// The frame an extended reference draws its primitive in: the primitive's own units from
/// `origin`, scaled across and upward apart.
#[derive(Clone, Copy)]
struct Frame {
    origin: [f64; 2],
    across: f64,
    upward: f64,
}

/// The shape code 7 asks for. An extended reference, which only a bigfont has, also gives
/// where the primitive's box goes and its size, in font units.
struct Reference {
    number: u16,
    base: Option<[f64; 2]>,
    width: f64,
    height: f64,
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

/// The unit vector at a whole number of degrees, exact on the axes so that a whole turn
/// ends where it began.
fn direction(degrees: i32) -> [f64; 2] {
    match degrees.rem_euclid(360) {
        0 => [1.0, 0.0],
        90 => [0.0, 1.0],
        180 => [-1.0, 0.0],
        270 => [0.0, -1.0],
        _ => {
            let angle = f64::from(degrees).to_radians();
            [angle.cos(), angle.sin()]
        }
    }
}

/// The arc from `from` to `to` whose bulge is the tangent of a quarter of its angle,
/// negative for clockwise; none for a straight line or no chord, which has no arc through it.
fn arc_through(from: [f64; 2], to: [f64; 2], bulge: f64) -> Option<ShxArc> {
    let (dx, dy) = (to[0] - from[0], to[1] - from[1]);
    let chord = dx.hypot(dy);
    if bulge == 0.0 || chord == 0.0 {
        return None;
    }
    let middle = [from[0] + dx / 2.0, from[1] + dy / 2.0];
    // the centre sits on the left of the chord for a counter-clockwise arc
    let offset = chord * (1.0 - bulge * bulge) / (4.0 * bulge);
    let center = [
        middle[0] - dy / chord * offset,
        middle[1] + dx / chord * offset,
    ];
    Some(ShxArc {
        center,
        radius: chord * (1.0 + bulge * bulge) / (4.0 * bulge.abs()),
        start_angle: (from[1] - center[1]).atan2(from[0] - center[0]),
        sweep: 4.0 * bulge.atan(),
    })
}

/// An offset of code 11 in whole degrees: 256ths of an octant, rounded half up.
fn whole_degrees(offset: u8) -> i32 {
    (i32::from(offset) * 45 + 128) / 256
}

/// One glyph being drawn: the pen, the font whose program runs, and what the glyph has
/// spent and produced.
struct Walk<'p, 'a> {
    pen: &'p mut ShxPen<'a>,
    font: &'a ShxFont,
    /// Main font units in one unit of the program that runs.
    unit: f64,
    frame: Option<Frame>,
    running: Vec<(&'a ShxFont, u16)>,
    steps: usize,
    exhausted: bool,
    strokes: Vec<ShxStroke>,
    first_fault: Option<ShxError>,
    last_fault: Option<ShxError>,
    faults: usize,
}

impl<'a> Walk<'_, 'a> {
    fn fault(&mut self, reason: ShxErrorReason, at: usize) {
        let error = fail(reason, at);
        if self.first_fault.is_none() {
            self.first_fault = Some(error.clone());
        }
        self.last_fault = Some(error);
        self.faults += 1;
    }

    /// Spends a step, of a command or of a member of a series; false when the glyph or the
    /// pen has spent all it may.
    fn tick(&mut self, at: usize) -> bool {
        if self.exhausted {
            return false;
        }
        self.steps += 1;
        self.pen.steps += 1;
        if self.steps > MAX_STEPS || self.pen.steps > MAX_RUN_STEPS {
            self.exhausted = true;
            self.pen.closed |= self.pen.steps > MAX_RUN_STEPS;
            self.fault(ShxErrorReason::TooManySteps, at);
            return false;
        }
        true
    }

    fn unified(&self) -> bool {
        self.font.kind() == ShxKind::Unifont
    }

    fn free(&self, glyph: &ShxFaceGlyph<'a>) -> bool {
        let same = |&(font, code): &(&ShxFont, u16)| {
            std::ptr::eq(font, glyph.font) && code == glyph.record.code
        };
        self.running.len() < MAX_SUBSHAPE_DEPTH && !self.running.iter().any(same)
    }

    /// Runs the program of `glyph` where the pen is; false when something ended it before
    /// its end code, which ends its caller too.
    fn walk(&mut self, glyph: ShxFaceGlyph<'a>, unit: f64) -> bool {
        let record = glyph.record;
        if !self.free(&glyph) {
            self.fault(ShxErrorReason::SubshapeDepth, record.program as usize);
            return false;
        }
        self.running.push((glyph.font, record.code));
        self.pen.down = true;
        let caller = std::mem::replace(&mut self.font, glyph.font);
        let outer = std::mem::replace(&mut self.unit, unit);
        // A unifont's records stand apart; a shapes file or a bigfont is read straight on.
        let bytes: &'a [u8] = &glyph.font.bytes;
        let limit = if self.unified() {
            record.end as usize
        } else {
            bytes.len()
        };
        let mut stream = Stream::new(bytes, record.program as usize, limit);
        let mut going = true;
        while going {
            let at = stream.pos;
            let code = stream.byte();
            if code == 0 {
                break;
            }
            going = self.tick(at) && self.obey(&mut stream, code, at);
        }
        if going && (stream.spent || stream.pos > record.end as usize) {
            self.fault(ShxErrorReason::BadCode, record.end as usize);
        }
        self.font = caller;
        self.unit = outer;
        self.running.pop();
        going
    }

    fn place(&self, point: [f64; 2]) -> [f64; 2] {
        match self.frame {
            None => point,
            Some(frame) => [
                frame.origin[0] + point[0] * frame.across,
                frame.origin[1] + point[1] * frame.upward,
            ],
        }
    }

    /// Adds a stroke between two points on the page; false when the glyph or the pen has no
    /// stroke left, which ends the glyph.
    fn record(&mut self, from: [f64; 2], to: [f64; 2], arc: Option<ShxArc>, at: usize) -> bool {
        if self.exhausted {
            return false;
        }
        if self.strokes.len() >= MAX_STROKES || self.pen.strokes >= MAX_RUN_STROKES {
            self.exhausted = true;
            self.pen.closed |= self.pen.strokes >= MAX_RUN_STROKES;
            self.fault(ShxErrorReason::TooManyStrokes, at);
            return false;
        }
        self.pen.strokes += 1;
        self.strokes.push(ShxStroke {
            pen_down: self.pen.down,
            from,
            to,
            arc,
        });
        true
    }

    /// Moves by `by`, in font units under the scale, along an arc of `bulge` when that is
    /// not 0.
    fn step(&mut self, by: [f64; 2], bulge: f64, at: usize) {
        let size = self.pen.scale * self.unit;
        let from = self.pen.at;
        let to = [from[0] + by[0] * size, from[1] + by[1] * size];
        let (start, end) = (self.place(from), self.place(to));
        if self.record(start, end, arc_through(start, end, bulge), at) {
            self.pen.at = to;
        }
    }

    /// Moves round a circle of `radius` font units, the pen standing on it at `start`
    /// degrees, by `sweep` degrees. No radius or no sweep draws nothing.
    fn turn(&mut self, radius: f64, start: i32, sweep: i32, at: usize) {
        let size = radius * self.pen.scale * self.unit;
        if size == 0.0 || sweep == 0 {
            return;
        }
        let from = self.pen.at;
        let toward = direction(start);
        let center = [from[0] - toward[0] * size, from[1] - toward[1] * size];
        let on = |degrees: f64| {
            let angle = degrees.to_radians();
            [
                center[0] + angle.cos() * size,
                center[1] + angle.sin() * size,
            ]
        };
        let to = if sweep % 360 == 0 {
            from
        } else {
            let toward = direction(start + sweep);
            [center[0] + toward[0] * size, center[1] + toward[1] * size]
        };
        let even = match self.frame {
            None => Some(1.0),
            Some(frame) if frame.across == frame.upward && frame.across > 0.0 => Some(frame.across),
            Some(_) => None,
        };
        if let Some(factor) = even {
            let arc = ShxArc {
                center: self.place(center),
                radius: size * factor,
                start_angle: f64::from(start.rem_euclid(360)).to_radians(),
                sweep: f64::from(sweep).to_radians(),
            };
            if self.record(self.place(from), self.place(to), Some(arc), at) {
                self.pen.at = to;
            }
            return;
        }
        // Under an uneven frame the ends are mapped and the bulge is kept, so an arc stays an
        // arc, as AutoCAD has it; in pieces of a half turn at most, which a bulge can say.
        let parts = (sweep.abs() + 179) / 180;
        let piece = f64::from(sweep) / f64::from(parts);
        let bulge = (piece.to_radians() / 4.0).tan();
        let mut last = from;
        for part in 1..=parts {
            let next = if part == parts {
                to
            } else {
                on(f64::from(start) + piece * f64::from(part))
            };
            let (a, b) = (self.place(last), self.place(next));
            if !self.record(a, b, arc_through(a, b, bulge), at) {
                return;
            }
            self.pen.at = next;
            last = next;
        }
    }

    fn divide(&mut self, by: u8, at: usize) {
        if by == 0 {
            // AutoCAD goes on with a scale of 0: nothing moves from here to the string's end.
            self.fault(ShxErrorReason::BadState, at);
            self.pen.scale = 0.0;
        } else {
            self.pen.scale /= f64::from(by);
        }
    }

    fn multiply(&mut self, by: u8, at: usize) -> bool {
        let scaled = self.pen.scale * f64::from(by);
        if scaled > MAX_SCALE {
            self.exhausted = true;
            self.fault(ShxErrorReason::BadState, at);
            return false;
        }
        if by == 0 {
            self.fault(ShxErrorReason::BadState, at);
        }
        self.pen.scale = scaled;
        true
    }

    /// Code 5: holds the pen's place on the page.
    fn push(&mut self, at: usize) -> bool {
        if self.pen.depth == MAX_POSITION_STACK {
            self.fault(ShxErrorReason::BadState, at);
            return false;
        }
        self.pen.pushed[self.pen.depth] = self.place(self.pen.at);
        self.pen.depth += 1;
        true
    }

    /// Code 6: returns to the last place pushed, drawing nothing. Inside an extended
    /// reference's frame an axis the frame collapses keeps the pen's place on it.
    fn pop(&mut self, at: usize) -> bool {
        if self.pen.depth == 0 {
            self.fault(ShxErrorReason::BadState, at);
            return false;
        }
        self.pen.depth -= 1;
        let place = self.pen.pushed[self.pen.depth];
        if let Some(frame) = self.frame {
            if frame.across != 0.0 {
                self.pen.at[0] = (place[0] - frame.origin[0]) / frame.across;
            }
            if frame.upward != 0.0 {
                self.pen.at[1] = (place[1] - frame.origin[1]) / frame.upward;
            }
        } else {
            self.pen.at = place;
        }
        true
    }

    /// What code 7's operands ask for: a byte in a shapes file, two bytes, high first, in a
    /// unifont, and in a bigfont a byte or, after a zero, an extended reference.
    fn operand(&self, stream: &mut Stream<'_>) -> Reference {
        let plain = |number: u16| Reference {
            number,
            base: None,
            width: 0.0,
            height: 0.0,
        };
        match self.font.kind() {
            ShxKind::Shapes10 | ShxKind::Shapes11 => plain(u16::from(stream.byte())),
            ShxKind::Unifont => plain(stream.big()),
            ShxKind::Bigfont => match stream.byte() {
                0 => Reference {
                    number: stream.big(),
                    base: Some(stream.pair()),
                    width: f64::from(stream.byte()),
                    height: f64::from(stream.byte()),
                },
                number => plain(u16::from(number)),
            },
        }
    }

    /// Code 7: draws the shape asked for, in place with this pen. A subshape the font lacks
    /// is the main font's, at that font's size, and else the question mark.
    fn call(&mut self, asked: &Reference, at: usize) -> bool {
        let found = Fonts::find(Some(self.font), u32::from(asked.number));
        if let Some(base) = asked.base {
            let missing = found.is_none() && asked.number != 0;
            if missing {
                self.fault(ShxErrorReason::SubshapeMissing, at);
            }
            let stand_in = self.pen.fonts.missing().filter(|_| missing);
            return self.refer(asked, base, found.or(stand_in), at);
        }
        if asked.number == 0 {
            self.fault(ShxErrorReason::SubshapeMissing, at);
            return false;
        }
        if let Some(found) = found {
            return self.walk(found, self.unit);
        }
        let below = Fonts::find(Some(self.pen.fonts.main), u32::from(asked.number));
        if below.is_none() {
            self.fault(ShxErrorReason::SubshapeMissing, at);
        }
        let Some(stand_in) = below.or_else(|| self.pen.fonts.missing()) else {
            return false;
        };
        let unit = if self.frame.is_some() {
            1.0
        } else {
            self.pen.fonts.main.above() / stand_in.font.above()
        };
        self.walk(stand_in, unit)
    }

    /// An extended reference of a bigfont: the primitive drawn in a box of the width and
    /// height asked, from the base point. With `W` the font's width, the primitive runs at
    /// `width / above * (W + 1) / W` across and `height / above` upward; afterwards the pen
    /// stays where the primitive took it, less `above + 3` across.
    fn refer(
        &mut self,
        asked: &Reference,
        base: [f64; 2],
        primitive: Option<ShxFaceGlyph<'a>>,
        at: usize,
    ) -> bool {
        let refused = match &primitive {
            Some(primitive) => !self.free(primitive),
            None => asked.number != 0,
        };
        if self.frame.is_some() || refused {
            // Ends the glyph, and its callers with it.
            self.exhausted = true;
            if self.frame.is_some() || primitive.is_some() {
                self.fault(ShxErrorReason::SubshapeDepth, at);
            }
            return false;
        }
        let above = self.font.above();
        let wide = self.font.width();
        let across = self.unit * asked.width / above * (wide + 1.0) / wide;
        let upward = self.unit * asked.height / above;
        let advance = (above + PRIMITIVE_ADVANCE) * self.pen.scale;
        let size = self.pen.scale * self.unit;
        let was = self.pen.at;
        self.frame = Some(Frame {
            origin: [was[0] + base[0] * size, was[1] + base[1] * size],
            across,
            upward,
        });
        self.pen.at = [0.0, 0.0];
        if let Some(primitive) = primitive {
            // What ends a primitive ends it alone.
            self.walk(primitive, 1.0);
        }
        self.frame = None;
        self.pen.at = [
            was[0] + (self.pen.at[0] - advance) * across,
            was[1] + self.pen.at[1] * upward,
        ];
        !self.pen.closed
    }

    /// Codes 9 and 13: moves until a displacement of 0,0, each with a bulge when `bulged`.
    fn series(&mut self, stream: &mut Stream<'_>, bulged: bool, at: usize) -> bool {
        loop {
            let by = stream.pair();
            if by == [0.0, 0.0] {
                return true;
            }
            if !self.tick(at) {
                return false;
            }
            let bulge = if bulged { stream.signed() / 127.0 } else { 0.0 };
            self.step(by, bulge, at);
        }
    }

    /// Goes past a series as a unifont does when code 14 passes it.
    fn pass_series(&mut self, stream: &mut Stream<'_>, bulged: bool, at: usize) -> bool {
        loop {
            if stream.pair() == [0.0, 0.0] {
                return true;
            }
            if !self.tick(at) {
                return false;
            }
            if bulged {
                stream.skip(1);
            }
        }
    }

    /// The last byte of codes 10 and 11: the sign of the sweep, the octant it starts on and
    /// how many it takes. A count of 0 is 8; a shapes file or a bigfont reads the count from
    /// the low nibble, so that an 8 there takes none.
    fn octants(&self, byte: u8) -> (i32, i32, i32) {
        let sign = if byte & 0x80 == 0 { 1 } else { -1 };
        let start = i32::from((byte >> 4) & 7);
        let count = match byte & 7 {
            0 if !self.unified() && byte & 0x0F == 8 => 0,
            0 => 8,
            count => i32::from(count),
        };
        (sign, start, count)
    }

    /// Code 10: an arc of whole octants from the pen, which stands on the circle at the
    /// starting octant.
    fn octant_arc(&mut self, stream: &mut Stream<'_>, at: usize) {
        let radius = f64::from(stream.byte());
        let (sign, start, count) = self.octants(stream.byte());
        self.turn(radius, start * 45, sign * count * 45, at);
    }

    /// Code 11: an arc that starts and ends inside an octant. The offsets are whole degrees
    /// in the direction of the sweep, the start from the first octant's boundary and the end
    /// from the boundary of the last octant the arc touches, or that octant's far boundary
    /// when the end offset is 0. An end behind the start goes the long way round.
    fn fractional_arc(&mut self, stream: &mut Stream<'_>, at: usize) {
        let (from, to) = (stream.byte(), stream.byte());
        let radius = f64::from(stream.big());
        let (sign, octant, count) = self.octants(stream.byte());
        let start = octant * 45 + sign * whole_degrees(from);
        let end = if to == 0 {
            (octant + sign * count) * 45
        } else {
            (octant + sign * (count - 1)) * 45 + sign * whole_degrees(to)
        };
        let mut sweep = end - start;
        if sweep * sign < 0 {
            sweep += sign * 360;
        }
        if sweep % 360 == 0 {
            sweep = sweep.signum() * 360;
        } else {
            sweep %= 360;
        }
        self.turn(radius, start, sweep, at);
    }

    /// Runs one command, or passes it when code 14 said so and the text is not vertical;
    /// false ends the glyph where it stands. A shapes file and a bigfont agree on what a
    /// command does when passed and on what a bad one does, a unifont differs: it passes a
    /// command whole, forgives a pop on nothing and a missing subshape, and ends the whole
    /// string at code 15 or a fifth push.
    fn obey(&mut self, stream: &mut Stream<'_>, code: u8, at: usize) -> bool {
        let passing = std::mem::take(&mut self.pen.passing);
        let unified = self.unified();
        if code >= 0x10 {
            if !passing {
                let (x, y) = DIRECTIONS[usize::from(code & 15)];
                let length = f64::from(code >> 4);
                self.step([x * length, y * length], 0.0, at);
            }
            return true;
        }
        match (code, passing) {
            (1, false) => self.pen.down = true,
            (2, false) => self.pen.down = false,
            (1 | 2 | 5 | 6, true) => {}
            (3, false) => {
                let by = stream.byte();
                self.divide(by, at);
            }
            (4, false) => return self.multiply(stream.byte(), at),
            // A shapes file passes the code alone: its operand then runs as a command.
            (3 | 4, true) => stream.skip(usize::from(unified)),
            (5, false) => {
                let pushed = self.push(at);
                self.pen.closed |= unified && !pushed;
                return pushed;
            }
            (6, false) => return self.pop(at) || unified,
            (7, false) => {
                let asked = self.operand(stream);
                let done = self.call(&asked, at);
                return if unified { !self.pen.closed } else { done };
            }
            (7, true) => {
                self.operand(stream);
            }
            (8, false) => {
                let by = stream.pair();
                self.step(by, 0.0, at);
            }
            (8, true) => stream.skip(2),
            (9, false) => return self.series(stream, false, at),
            (9, true) if unified => return self.pass_series(stream, false, at),
            // Arcs are not passed in a shapes file or a bigfont: they draw all the same.
            (10, true) if unified => stream.skip(2),
            (10, _) => self.octant_arc(stream, at),
            (11, true) if unified => stream.skip(5),
            (11, _) => self.fractional_arc(stream, at),
            (12, true) if unified => stream.skip(3),
            (12, _) => {
                let by = stream.pair();
                // With no chord a shapes file reads no bulge.
                if unified || by != [0.0, 0.0] {
                    let bulge = stream.signed() / 127.0;
                    self.step(by, bulge, at);
                }
            }
            (13, false) => return self.series(stream, true, at),
            (13, true) => {
                // Passed, a unifont goes past the series and a shapes file draws it; both
                // then take one byte more.
                let going = if unified {
                    self.pass_series(stream, true, at)
                } else {
                    self.series(stream, true, at)
                };
                stream.skip(1);
                return going;
            }
            (14, _) => self.pen.passing = !self.pen.vertical,
            // Code 15, and code 9 passed in a shapes file or a bigfont.
            _ => {
                self.fault(ShxErrorReason::BadCode, at);
                self.pen.closed |= unified && code == 15;
                return false;
            }
        }
        true
    }
}
