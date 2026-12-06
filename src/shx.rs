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
//! layout (no glyph names, code 0 left raw), the bigfont subshape placement bytes, and the
//! direction of fractional arcs drawn clockwise. The tests build their own files with an encoder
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

const NOT_YET: ShxError = ShxError { reason: ShxErrorReason::BadCode, offset: 0 };

impl ShxFont {
    /// Parses a compiled shape, font or big font file.
    pub fn parse(_bytes: &[u8]) -> Result<Self, ShxError> {
        Err(NOT_YET)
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
    pub fn is_lead_byte(&self, _byte: u8) -> bool {
        false
    }
    /// Expands a glyph into strokes.
    pub fn strokes(&self, _code: u32, _vertical: bool) -> Result<ShxStrokes, ShxError> {
        Err(NOT_YET)
    }
}
