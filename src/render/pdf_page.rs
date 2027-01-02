//! The vector content of one page of a PDF file, for a PDF underlay.
//!
//! The file is read as bytes. Objects are found by their `N G obj` headers
//! over the whole file (a later definition of a number replaces an earlier
//! one, as an incremental update means it to), so a damaged cross-reference
//! table does not matter and a cross-reference stream (PDF 1.5) is only read
//! for the document root it names; the objects kept in object streams
//! (`/ObjStm`) are unpacked. Pages are counted in the order of the page tree.
//!
//! Streams are decoded through `FlateDecode` (with PNG and TIFF predictors),
//! `LZWDecode`, `ASCII85Decode`, `ASCIIHexDecode` and `RunLengthDecode`.
//!
//! Of the content of a page the path operators are drawn (`m l c v y h re`,
//! painted by `S s f F f* B B* b b* n`) under the graphics state stack
//! (`q Q cm`), with stroke and fill colours of the device colour spaces
//! (`g G rg RG k K`, and `sc SC scn SCN` by their number of components),
//! line widths (`w`), clipping paths (`W W*`: a rectangle exactly, any other
//! path by the box around it), form XObjects (`Do`) and images, inline or
//! XObjects, that are JPEG (`DCTDecode`) or plain gray, RGB or CMYK samples
//! and stencil masks. A filled path is triangulated with its holes under the
//! even-odd or the non-zero winding rule.
//!
//! Text (`BT … ET`) is not drawn: placing it needs the fonts of the file.
//! The number of text-showing operators is returned so that the caller can
//! say the page is incomplete. Shadings, patterns, soft masks, `/Rotate` and
//! encrypted files are not handled either; an encrypted file is refused.
//!
//! With the `pdf-underlay` feature this reader still goes over every page
//! first, and the page is then drawn by an interpreter that does all of
//! that (`pdf_hayro`), unless this reader ended the page at one of its
//! limits or the interpreter does not open, finish or draw it: then what
//! this reader read is drawn.
//!
//! # Limits
//!
//! The work one page asks for is limited whatever the file says, and a page
//! that runs into a limit is returned as far as it got, marked
//! [`PdfVectors::truncated`]:
//!
//! - [`MAX_OBJECTS`] objects are indexed;
//! - one stream decodes to [`MAX_STREAM_BYTES`] at most, and a predictor
//!   never gives more bytes than it was given;
//! - the bytes parsed as objects, decoded from streams and read as content
//!   (a form each time it is drawn) add up to the size of the file plus
//!   [`MAX_WORK_BYTES`] at most;
//! - [`MAX_OPERATORS`] operators of the page and its forms are carried out,
//!   so forms that only draw forms end;
//! - [`MAX_POINTS`] points of paths, a move included, and of triangles are
//!   kept;
//! - the pictures placed hold [`MAX_IMAGE_PIXELS`] pixels together, a
//!   picture placed twice counting twice (each placement is a picture of
//!   its own in the scene) and a small one as [`MIN_PLACEMENT_PIXELS`]; an
//!   image XObject is decoded once and shared by its placements, and so is
//!   a form;
//! - arrays, dictionaries and references nest [`MAX_DEPTH`] deep, forms
//!   [`MAX_FORM_DEPTH`], the page tree has [`MAX_PAGE_NODES`] nodes.
//!
//! The end of a stream without a usable `Length` is looked up in a list of
//! the `endstream` keywords made once. No input makes the reader panic.

use std::borrow::Cow;
use std::cell::Cell;
use std::collections::{HashMap, HashSet};
use std::io::Read;
use std::rc::Rc;
use std::sync::Arc;


/// Most objects of a file that are indexed.
const MAX_OBJECTS: usize = 200_000;
/// Most bytes one stream decodes to.
const MAX_STREAM_BYTES: usize = 64 << 20;
/// Deepest nesting of arrays and dictionaries, of indirect references and
/// of the page tree.
const MAX_DEPTH: usize = 32;
/// Deepest nesting of form XObjects.
const MAX_FORM_DEPTH: usize = 8;
/// Most points of strokes and fills one page gives; the rest is dropped.
pub(super) const MAX_POINTS: usize = 2_000_000;
/// Most operators of a page and its forms that are carried out.
pub(super) const MAX_OPERATORS: usize = 8_000_000;
/// Most bytes, on top of the size of the file, that are parsed as objects,
/// decoded from streams and read as content.
pub(super) const MAX_WORK_BYTES: usize = 256 << 20;
/// Most pixels of the pictures placed on one page: four pictures of the
/// largest size that is read, 256 MiB as RGBA.
pub(super) const MAX_IMAGE_PIXELS: u64 = 4 * super::MAX_PIXELS;
/// What one placement of a picture counts at least against
/// [`MAX_IMAGE_PIXELS`], so that a page places 65,536 pictures at most.
pub(super) const MIN_PLACEMENT_PIXELS: u64 = 1024;

/// Most page tree nodes visited.
const MAX_PAGE_NODES: usize = 100_000;
/// Chords of one Bézier segment.
pub(super) const CURVE_STEPS: usize = 12;
/// Most rings of one filled path that are sorted into outlines and holes;
/// a path with more is filled ring by ring.
const MAX_NESTED_RINGS: usize = 512;

/// A stroked subpath, in page units.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct PdfStroke {
    pub points: Vec<(f64, f64)>,
    pub rgb: [u8; 3],
    /// Line width in page units (points); zero is a hairline.
    pub width: f64,
    /// The constant alpha it is painted with, 1 opaque.
    pub opacity: f32,
    /// Where it lies in the paint order of the page: what has a higher
    /// number is painted over what has a lower one, whatever the kind of
    /// the two. The built-in reader gives 0 to everything (a picture lies
    /// under the fills, the fills under the strokes).
    pub layer: u32,
}

/// A filled path as triangles (three points each), in page units.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct PdfFill {
    pub triangles: Vec<(f64, f64)>,
    pub rgb: [u8; 3],
    /// The constant alpha it is painted with, 1 opaque.
    pub opacity: f32,
    /// Where it lies in the paint order of the page: what has a higher
    /// number is painted over what has a lower one, whatever the kind of
    /// the two. The built-in reader gives 0 to everything (a picture lies
    /// under the fills, the fills under the strokes).
    pub layer: u32,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum PdfPicture {
    /// A whole image file (JPEG), still encoded.
    Encoded(Vec<u8>),
    Rgba {
        width: u32,
        height: u32,
        pixels: Vec<u8>,
    },
}

impl PdfPicture {
    /// The pixels of the picture as it reaches the scene. A JPEG is asked
    /// through its frame header, and counts as the largest picture that is
    /// read when it has none or says more: the decoder scales it down to
    /// that.
    fn pixels(&self) -> u64 {
        match self {
            Self::Rgba { width, height, .. } => u64::from(*width) * u64::from(*height),
            Self::Encoded(data) => jpeg_pixels(data)
                .filter(|pixels| *pixels > 0)
                .map_or(super::MAX_PIXELS, |pixels| {
                    pixels.min(super::MAX_PIXELS)
                }),
        }
    }
}

/// An image and where the corners of its unit square land on the page:
/// bottom left, bottom right, top right, top left of the picture.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct PdfImage {
    pub corners: [(f64, f64); 4],
    /// Shared by the placements of one image XObject.
    pub picture: Arc<PdfPicture>,
    /// The constant alpha it is painted with, 1 opaque.
    pub opacity: f32,
    /// The part of the picture a clip path leaves, as triangles in page
    /// units; `None` for all of it. Only the `pdf-underlay` reader clips
    /// pictures.
    pub region: Option<Vec<(f64, f64)>>,
    /// Where it lies in the paint order of the page: what has a higher
    /// number is painted over what has a lower one, whatever the kind of
    /// the two. The built-in reader gives 0 to everything (a picture lies
    /// under the fills, the fills under the strokes).
    pub layer: u32,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct PdfVectors {
    pub media_min: (f64, f64),
    pub media_max: (f64, f64),
    pub strokes: Vec<PdfStroke>,
    pub fills: Vec<PdfFill>,
    pub images: Vec<PdfImage>,
    /// Text-showing operators met: their text is not drawn.
    pub text_runs: usize,
    /// Images in a form that is not read (JPEG 2000, CCITT, JBIG2, indexed
    /// colours, more than 16 megapixels) and images past the pixel budget
    /// of the page.
    pub unsupported_images: usize,
    /// What was drawn as a stand-in: a shading or a pattern as one colour,
    /// a clip path by the box around it, a soft mask or a blend mode left
    /// out. Only the `pdf-underlay` reader counts any.
    pub approximations: usize,
    /// The page asked for more than one of the limits of the module allows:
    /// what came after was dropped.
    pub truncated: bool,
}

pub(crate) fn read_page(bytes: &[u8], page_number: usize) -> Result<PdfVectors, &'static str> {
    interpret(bytes, page_number).map(|(vectors, _)| vectors)
}

/// What a page spent of its budgets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Spent {
    operators: usize,
    points: usize,
    pixels: u64,
    /// Bytes parsed, decoded and read as content.
    bytes: usize,
    /// Form and image streams that were decoded.
    decoded_streams: usize,
}

fn interpret(bytes: &[u8], page_number: usize) -> Result<(PdfVectors, Spent), &'static str> {
    let document = Document::load(bytes)?;
    let page = document.page(page_number).ok_or("pdf page was not found")?;
    let (media_min, media_max) = page.media_box.unwrap_or(((0.0, 0.0), (612.0, 792.0)));
    let mut vectors = PdfVectors {
        media_min,
        media_max,
        strokes: Vec::new(),
        fills: Vec::new(),
        images: Vec::new(),
        text_runs: 0,
        unsupported_images: 0,
        approximations: 0,
        truncated: false,
    };
    let content = document.page_content(&page.dict);
    let mut interpreter = Interpreter {
        document: &document,
        out: &mut vectors,
        points: 0,
        operators: 0,
        pixels: 0,
        decoded_streams: 0,
        externals: HashMap::new(),
        pictures: HashMap::new(),
    };
    interpreter.run(&content, &page.resources, Graphics::new(), 0);
    let spent = Spent {
        operators: interpreter.operators,
        points: interpreter.points,
        pixels: interpreter.pixels,
        bytes: document.budget - document.left.get(),
        decoded_streams: interpreter.decoded_streams,
    };
    vectors.truncated |= document.exhausted.get();
    Ok((vectors, spent))
}

// ───────────────────────────── objects ─────────────────────────────

type Dict = Vec<(String, Obj)>;

#[derive(Debug, Clone, PartialEq)]
enum Obj {
    Null,
    Bool(bool),
    Num(f64),
    Name(String),
    /// A string: its bytes are not kept, text is not drawn.
    Str,
    Array(Vec<Obj>),
    Dict(Dict),
    Ref(u32),
    /// A stream: its dictionary and the range of its bytes in the file.
    Stream(Dict, usize, usize),
    /// A keyword: an operator of a content stream.
    Op(Vec<u8>),
}

impl Obj {
    fn num(&self) -> Option<f64> {
        match self {
            Obj::Num(value) if value.is_finite() => Some(*value),
            _ => None,
        }
    }

    fn name(&self) -> Option<&str> {
        match self {
            Obj::Name(name) => Some(name),
            _ => None,
        }
    }

    fn dict(&self) -> Option<&Dict> {
        match self {
            Obj::Dict(dict) | Obj::Stream(dict, _, _) => Some(dict),
            _ => None,
        }
    }
}

fn lookup<'d>(dict: &'d Dict, key: &str) -> Option<&'d Obj> {
    dict.iter()
        .find(|(name, _)| name == key)
        .map(|(_, value)| value)
}

fn is_space(byte: u8) -> bool {
    matches!(byte, 0 | 9 | 10 | 12 | 13 | 32)
}

fn is_delimiter(byte: u8) -> bool {
    matches!(
        byte,
        b'(' | b')' | b'<' | b'>' | b'[' | b']' | b'{' | b'}' | b'/' | b'%'
    )
}

struct Lexer<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> Lexer<'a> {
    fn new(data: &'a [u8], pos: usize) -> Self {
        Self { data, pos }
    }

    fn peek(&self) -> Option<u8> {
        self.data.get(self.pos).copied()
    }

    fn skip_space(&mut self) {
        while let Some(byte) = self.peek() {
            if is_space(byte) {
                self.pos += 1;
            } else if byte == b'%' {
                while self
                    .peek()
                    .is_some_and(|byte| byte != b'\n' && byte != b'\r')
                {
                    self.pos += 1;
                }
            } else {
                break;
            }
        }
    }

    /// The run of regular characters at the cursor.
    fn word(&mut self) -> &'a [u8] {
        let start = self.pos;
        while self
            .peek()
            .is_some_and(|byte| !is_space(byte) && !is_delimiter(byte))
        {
            self.pos += 1;
        }
        self.data.get(start..self.pos).unwrap_or_default()
    }

    fn name(&mut self) -> String {
        let raw = self.word();
        let mut bytes = Vec::with_capacity(raw.len());
        let mut index = 0;
        while index < raw.len() {
            let hex = |at: usize| (*raw.get(at)? as char).to_digit(16);
            match (raw[index], hex(index + 1), hex(index + 2)) {
                (b'#', Some(high), Some(low)) => {
                    bytes.push((high * 16 + low) as u8);
                    index += 3;
                }
                (byte, _, _) => {
                    bytes.push(byte);
                    index += 1;
                }
            }
        }
        String::from_utf8_lossy(&bytes).into_owned()
    }

    fn literal_string(&mut self) -> Vec<u8> {
        let mut out = Vec::new();
        let mut depth = 1usize;
        while let Some(byte) = self.peek() {
            self.pos += 1;
            match byte {
                b'(' => {
                    depth += 1;
                    out.push(byte);
                }
                b')' => {
                    depth -= 1;
                    if depth == 0 {
                        break;
                    }
                    out.push(byte);
                }
                b'\\' => {
                    let Some(escaped) = self.peek() else { break };
                    self.pos += 1;
                    match escaped {
                        b'n' => out.push(b'\n'),
                        b'r' => out.push(b'\r'),
                        b't' => out.push(b'\t'),
                        b'b' => out.push(8),
                        b'f' => out.push(12),
                        b'0'..=b'7' => {
                            let mut value = u32::from(escaped - b'0');
                            for _ in 0..2 {
                                match self.peek() {
                                    Some(digit @ b'0'..=b'7') => {
                                        value = value * 8 + u32::from(digit - b'0');
                                        self.pos += 1;
                                    }
                                    _ => break,
                                }
                            }
                            out.push(value as u8);
                        }
                        b'\r' => {
                            if self.peek() == Some(b'\n') {
                                self.pos += 1;
                            }
                        }
                        b'\n' => {}
                        other => out.push(other),
                    }
                }
                other => out.push(other),
            }
        }
        out
    }

    fn hex_string(&mut self) -> Vec<u8> {
        let mut digits = Vec::new();
        while let Some(byte) = self.peek() {
            self.pos += 1;
            if byte == b'>' {
                break;
            }
            if let Some(digit) = (byte as char).to_digit(16) {
                digits.push(digit as u8);
            }
        }
        if digits.len() % 2 == 1 {
            digits.push(0);
        }
        digits
            .as_chunks::<2>()
            .0
            .iter()
            .map(|pair| pair[0] * 16 + pair[1])
            .collect()
    }

    /// The next object or keyword. `None` at the end of the data and for a
    /// closing bracket (left unread) or a nesting that is too deep.
    fn object(&mut self, depth: usize) -> Option<Obj> {
        if depth > MAX_DEPTH {
            return None;
        }
        self.skip_space();
        let byte = self.peek()?;
        match byte {
            b'/' => {
                self.pos += 1;
                Some(Obj::Name(self.name()))
            }
            b'(' => {
                self.pos += 1;
                self.literal_string();
                Some(Obj::Str)
            }
            b'[' => {
                self.pos += 1;
                let mut items = Vec::new();
                loop {
                    self.skip_space();
                    match self.peek() {
                        None => break,
                        Some(b']') => {
                            self.pos += 1;
                            break;
                        }
                        Some(_) => match self.object(depth + 1) {
                            Some(item) => items.push(item),
                            None => {
                                // A stray closing bracket of another kind.
                                self.pos += 1;
                            }
                        },
                    }
                }
                Some(Obj::Array(items))
            }
            b'<' if self.data.get(self.pos + 1) == Some(&b'<') => {
                self.pos += 2;
                let mut dict = Dict::new();
                loop {
                    self.skip_space();
                    match self.peek() {
                        None => break,
                        Some(b'>') => {
                            self.pos += if self.data.get(self.pos + 1) == Some(&b'>') {
                                2
                            } else {
                                1
                            };
                            break;
                        }
                        Some(b'/') => {
                            self.pos += 1;
                            let key = self.name();
                            self.skip_space();
                            // A key without a value before the end.
                            if self.peek() == Some(b'>') {
                                continue;
                            }
                            match self.object(depth + 1) {
                                Some(value) => dict.push((key, value)),
                                None => self.pos += 1,
                            }
                        }
                        Some(_) => {
                            // Not a key: skip what is there.
                            if self.object(depth + 1).is_none() {
                                self.pos += 1;
                            }
                        }
                    }
                }
                Some(Obj::Dict(dict))
            }
            b'<' => {
                self.pos += 1;
                self.hex_string();
                Some(Obj::Str)
            }
            b']' | b'>' | b')' | b'}' => None,
            b'{' => {
                self.pos += 1;
                Some(Obj::Op(b"{".to_vec()))
            }
            _ => {
                let word = self.word();
                if word.is_empty() {
                    self.pos += 1;
                    return Some(Obj::Null);
                }
                if let Some(value) = number(word) {
                    // `N G R`: an indirect reference.
                    if value >= 0.0 && value.fract() == 0.0 && value < f64::from(u32::MAX) {
                        let after = self.pos;
                        self.skip_space();
                        let generation = self.word();
                        if !generation.is_empty() && generation.iter().all(u8::is_ascii_digit) {
                            self.skip_space();
                            if self.word() == b"R" {
                                return Some(Obj::Ref(value as u32));
                            }
                        }
                        self.pos = after;
                    }
                    return Some(Obj::Num(value));
                }
                Some(match word {
                    b"true" => Obj::Bool(true),
                    b"false" => Obj::Bool(false),
                    b"null" => Obj::Null,
                    other => Obj::Op(other.to_vec()),
                })
            }
        }
    }
}

fn number(word: &[u8]) -> Option<f64> {
    let first = *word.first()?;
    if !(first.is_ascii_digit() || matches!(first, b'+' | b'-' | b'.')) {
        return None;
    }
    if !word
        .iter()
        .all(|byte| byte.is_ascii_digit() || matches!(byte, b'+' | b'-' | b'.'))
    {
        return None;
    }
    let text = std::str::from_utf8(word).ok()?;
    text.parse::<f64>()
        .ok()
        // `4.` and `-.5` parse; `+5` does once the sign is taken off.
        .or_else(|| text.strip_prefix('+')?.parse().ok())
        .filter(|value| value.is_finite())
}

/// Where `needle` starts in `data`, each place in order.
fn occurrences(data: &[u8], needle: &[u8]) -> Vec<usize> {
    let mut found = Vec::new();
    let mut from = 0;
    while let Some(at) = find(data, from, needle) {
        found.push(at);
        from = at + needle.len();
    }
    found
}

fn find(data: &[u8], from: usize, needle: &[u8]) -> Option<usize> {
    let tail = data.get(from..)?;
    tail.windows(needle.len())
        .position(|window| window == needle)
        .map(|at| at + from)
}

fn rfind(data: &[u8], needle: &[u8]) -> Option<usize> {
    data.windows(needle.len())
        .rposition(|window| window == needle)
}

// ───────────────────────────── document ─────────────────────────────

enum Entry {
    /// Offset of the object's body in the file.
    At(usize),
    /// An object unpacked from an object stream, and the bytes it was
    /// parsed from: what handing out a copy of it is charged.
    Held(Obj, usize),
}

struct Document<'a> {
    data: &'a [u8],
    objects: HashMap<u32, Entry>,
    root: Option<Obj>,
    /// Where each `endstream` keyword of the file starts, in order.
    endstreams: Vec<usize>,
    /// The bytes that may be parsed, decoded and read as content.
    budget: usize,
    /// What is left of `budget`.
    left: Cell<usize>,
    /// The budget ran out: what was asked for after that was not done.
    exhausted: Cell<bool>,
}

struct Page {
    dict: Dict,
    media_box: Option<((f64, f64), (f64, f64))>,
    resources: Dict,
}

impl<'a> Document<'a> {
    fn load(data: &'a [u8]) -> Result<Self, &'static str> {
        let budget = data.len().saturating_add(MAX_WORK_BYTES);
        let mut document = Self {
            data,
            objects: HashMap::new(),
            root: None,
            endstreams: occurrences(data, b"endstream"),
            budget,
            left: Cell::new(budget),
            exhausted: Cell::new(false),
        };
        // Every `N G obj` header of the file, in order: a later one wins.
        let mut headers: Vec<(u32, usize)> = Vec::new();
        let mut at = 0;
        while let Some(found) = find(data, at, b"obj") {
            at = found + 3;
            if let Some(number) = header_before(data, found) {
                if headers.len() >= MAX_OBJECTS {
                    break;
                }
                headers.push((number, found + 3));
            }
        }
        for (number, offset) in &headers {
            document.objects.insert(*number, Entry::At(*offset));
        }
        let mut encrypted = false;
        let mut roots: Vec<Obj> = Vec::new();
        let mut catalog = None;
        let mut packed: Vec<(Dict, usize, usize)> = Vec::new();
        for (number, offset) in &headers {
            // Only the definition that won is looked at.
            if !matches!(document.objects.get(number), Some(Entry::At(at)) if at == offset) {
                continue;
            }
            let Some(object) = document.object_at(*offset) else {
                continue;
            };
            let Some(dict) = object.dict() else { continue };
            match lookup(dict, "Type").and_then(Obj::name) {
                Some("XRef") => {
                    encrypted |= lookup(dict, "Encrypt").is_some();
                    roots.extend(lookup(dict, "Root").cloned());
                }
                Some("Catalog") => catalog = Some(Obj::Ref(*number)),
                Some("ObjStm") => {
                    if let Obj::Stream(dict, start, end) = &object {
                        packed.push((dict.clone(), *start, *end));
                    }
                }
                _ => {}
            }
        }
        for (dict, start, end) in packed {
            document.unpack(&dict, start, end);
        }
        // The trailer of a classic file: the last one is the current one.
        if let Some(trailer) = rfind(data, b"trailer") {
            if let Some(Obj::Dict(dict)) = Lexer::new(data, trailer + 7).object(0) {
                encrypted |= lookup(&dict, "Encrypt").is_some();
                if let Some(root) = lookup(&dict, "Root") {
                    roots.push(root.clone());
                }
            }
        }
        if encrypted {
            return Err("pdf file is encrypted");
        }
        // A root that leads to a page tree; else the catalog that was met.
        document.root = roots.into_iter().rev().chain(catalog).find(|root| {
            document
                .resolve(root)
                .dict()
                .is_some_and(|dict| lookup(dict, "Pages").is_some())
        });
        if document.root.is_none() {
            return Err("pdf file has no page tree");
        }
        Ok(document)
    }

    /// Take `bytes` off the budget; `false` when it does not hold them, and
    /// from then on.
    fn spend(&self, bytes: usize) -> bool {
        let left = self.left.get();
        if self.exhausted.get() || bytes > left {
            self.left.set(0);
            self.exhausted.set(true);
            return false;
        }
        self.left.set(left - bytes);
        true
    }

    /// The first `endstream` keyword at or after `from`.
    fn endstream_from(&self, from: usize) -> Option<usize> {
        let at = self.endstreams.partition_point(|offset| *offset < from);
        self.endstreams.get(at).copied()
    }


    /// The object whose body starts at `offset`: a stream when the keyword
    /// follows its dictionary.
    fn object_at(&self, offset: usize) -> Option<Obj> {
        if self.exhausted.get() {
            return None;
        }
        let mut lexer = Lexer::new(self.data, offset);
        let object = lexer.object(0);
        if !self.spend(lexer.pos.saturating_sub(offset)) {
            return None;
        }
        let object = object?;
        let Obj::Dict(dict) = object else {
            return Some(object);
        };
        lexer.skip_space();
        if self.data.get(lexer.pos..lexer.pos + 6) != Some(b"stream".as_slice()) {
            return Some(Obj::Dict(dict));
        }
        let mut start = lexer.pos + 6;
        if self.data.get(start) == Some(&b'\r') {
            start += 1;
        }
        if self.data.get(start) == Some(&b'\n') {
            start += 1;
        }
        // The stated length when the keyword follows it, else up to the
        // keyword wherever it is.
        // A length kept in another object is read there as a bare number:
        // following it as an object could lead back here, and parsing
        // whatever else stands there is work for nothing.
        let stated = match lookup(&dict, "Length") {
            Some(Obj::Ref(target)) => match self.objects.get(target) {
                Some(Entry::At(at)) => {
                    let mut length = Lexer::new(self.data, *at);
                    length.skip_space();
                    number(length.word())
                }
                Some(Entry::Held(held, _)) => held.num(),
                None => None,
            },
            Some(length) => length.num(),
            None => None,
        };
        let stated = stated
            .filter(|length| *length >= 0.0)
            .map(|length| length as usize)
            .and_then(|length| start.checked_add(length))
            .filter(|end| {
                let mut tail = Lexer::new(self.data, *end);
                tail.skip_space();
                self.data.get(tail.pos..tail.pos + 9) == Some(b"endstream".as_slice())
            });
        let end = match stated {
            Some(end) => end,
            None => {
                let mut end = self.endstream_from(start).unwrap_or(self.data.len());
                if end > start && self.data.get(end - 1) == Some(&b'\n') {
                    end -= 1;
                }
                if end > start && self.data.get(end - 1) == Some(&b'\r') {
                    end -= 1;
                }
                end
            }
        };
        Some(Obj::Stream(dict, start, end.max(start)))
    }

    /// The objects of an object stream: `N` pairs of number and offset, then
    /// the objects from `First` on.
    fn unpack(&mut self, dict: &Dict, start: usize, end: usize) {
        let Some(raw) = self.data.get(start..end) else {
            return;
        };
        let decoded = self.decode(dict, raw);
        if decoded.pending.is_some() {
            return;
        }
        let count = lookup(dict, "N").and_then(Obj::num).unwrap_or(0.0).max(0.0) as usize;
        let first = lookup(dict, "First")
            .and_then(Obj::num)
            .unwrap_or(0.0)
            .max(0.0) as usize;
        let mut header = Lexer::new(&decoded.data, 0);
        let mut pairs = Vec::new();
        for _ in 0..count.min(MAX_OBJECTS) {
            let (Some(Obj::Num(number)), Some(Obj::Num(offset))) =
                (header.object(0), header.object(0))
            else {
                break;
            };
            if number < 0.0 || offset < 0.0 || number > f64::from(u32::MAX) {
                break;
            }
            pairs.push((number as u32, offset as usize));
        }
        for (number, offset) in pairs {
            if self.objects.len() >= MAX_OBJECTS {
                break;
            }
            let Some(at) = first
                .checked_add(offset)
                .filter(|at| *at < decoded.data.len())
            else {
                continue;
            };
            // An object of the file itself defined after the stream wins;
            // one defined before it is replaced.
            let newer = matches!(self.objects.get(&number), Some(Entry::At(at)) if *at > start);
            if newer {
                continue;
            }
            let mut lexer = Lexer::new(&decoded.data, at);
            let object = lexer.object(0);
            let parsed = lexer.pos.saturating_sub(at);
            if !self.spend(parsed) {
                break;
            }
            if let Some(object) = object {
                self.objects.insert(number, Entry::Held(object, parsed));
            }
        }
    }

    /// `object` itself, or the object a reference leads to.
    fn resolve(&self, object: &Obj) -> Obj {
        let mut current = object.clone();
        for _ in 0..MAX_DEPTH {
            let Obj::Ref(number) = current else {
                return current;
            };
            current = match self.objects.get(&number) {
                Some(Entry::At(offset)) => self.object_at(*offset).unwrap_or(Obj::Null),
                Some(Entry::Held(held, parsed)) if self.spend(*parsed) => held.clone(),
                Some(Entry::Held(..)) | None => Obj::Null,
            };
        }
        Obj::Null
    }

    fn entry(&self, dict: &Dict, key: &str) -> Obj {
        lookup(dict, key).map_or(Obj::Null, |value| self.resolve(value))
    }

    /// [`entry`](Self::entry) without a copy of a value the dictionary
    /// holds itself.
    fn entry_ref<'d>(&self, dict: &'d Dict, key: &str) -> Cow<'d, Obj> {
        match lookup(dict, key) {
            None => Cow::Owned(Obj::Null),
            Some(reference @ Obj::Ref(_)) => Cow::Owned(self.resolve(reference)),
            Some(value) => Cow::Borrowed(value),
        }
    }


    /// Page `number` (from 0) in the order of the page tree, with the
    /// `MediaBox` and `Resources` it inherits.
    fn page(&self, number: usize) -> Option<Page> {
        let root = self.resolve(self.root.as_ref()?);
        let pages = lookup(root.dict()?, "Pages")?.clone();
        let mut seen = HashSet::new();
        let mut visited = 0usize;
        let mut index = 0usize;
        self.walk(
            &pages,
            None,
            &Dict::new(),
            number,
            &mut index,
            &mut seen,
            &mut visited,
            0,
        )
    }

    #[expect(
        clippy::too_many_arguments,
        reason = "the state of one walk over the page tree"
    )]
    fn walk(
        &self,
        node: &Obj,
        media_box: Option<((f64, f64), (f64, f64))>,
        resources: &Dict,
        wanted: usize,
        index: &mut usize,
        seen: &mut HashSet<u32>,
        visited: &mut usize,
        depth: usize,
    ) -> Option<Page> {
        *visited += 1;
        if depth > MAX_DEPTH || *visited > MAX_PAGE_NODES {
            return None;
        }
        if let Obj::Ref(number) = node {
            if !seen.insert(*number) {
                return None;
            }
        }
        let resolved = self.resolve(node);
        let dict = resolved.dict()?;
        let media_box = self.media_box(dict).or(media_box);
        let own = self.entry(dict, "Resources");
        let resources = own.dict().unwrap_or(resources);
        let kids = self.entry(dict, "Kids");
        if let Obj::Array(kids) = kids {
            for kid in &kids {
                if let Some(page) = self.walk(
                    kid,
                    media_box,
                    resources,
                    wanted,
                    index,
                    seen,
                    visited,
                    depth + 1,
                ) {
                    return Some(page);
                }
                if *index > wanted {
                    return None;
                }
            }
            return None;
        }
        let found = *index == wanted;
        *index += 1;
        found.then(|| Page {
            dict: dict.clone(),
            media_box,
            resources: resources.clone(),
        })
    }

    fn media_box(&self, dict: &Dict) -> Option<((f64, f64), (f64, f64))> {
        let Obj::Array(values) = self.entry(dict, "MediaBox") else {
            return None;
        };
        let values: Vec<f64> = values
            .iter()
            .filter_map(|value| self.resolve(value).num())
            .collect();
        let &[x0, y0, x1, y1] = values.as_slice() else {
            return None;
        };
        ((x1 - x0).abs() > 1e-9 && (y1 - y0).abs() > 1e-9)
            .then(|| ((x0.min(x1), y0.min(y1)), (x0.max(x1), y0.max(y1))))
    }

    /// The decoded content streams of a page, one after the other.
    fn page_content(&self, page: &Dict) -> Vec<u8> {
        let contents = lookup(page, "Contents").cloned().unwrap_or(Obj::Null);
        let parts = match self.resolve(&contents) {
            Obj::Array(parts) => parts,
            _ => vec![contents],
        };
        let mut content = Vec::new();
        for part in parts.iter().take(MAX_OBJECTS) {
            if self.exhausted.get() {
                break;
            }
            if let Some(bytes) = self.stream_data(&self.resolve(part)) {
                if content.len() + bytes.len() > MAX_STREAM_BYTES {
                    break;
                }
                content.extend(bytes);
                content.push(b'\n');
            }
        }
        content
    }

    /// The fully decoded bytes of a stream object.
    fn stream_data(&self, stream: &Obj) -> Option<Vec<u8>> {
        let Obj::Stream(dict, start, end) = stream else {
            return None;
        };
        let decoded = self.decode(dict, self.data.get(*start..*end)?);
        decoded.pending.is_none().then_some(decoded.data)
    }

    /// Apply the filters of a stream to `raw`, up to the first one that is
    /// an image format of its own.
    fn decode(&self, dict: &Dict, raw: &[u8]) -> Decoded {
        let list = |key: &str, short: &str| -> Vec<Obj> {
            let value = match self.entry(dict, key) {
                Obj::Null => self.entry(dict, short),
                value => value,
            };
            match value {
                Obj::Array(items) => items.iter().map(|item| self.resolve(item)).collect(),
                Obj::Null => Vec::new(),
                single => vec![single],
            }
        };
        let filters = list("Filter", "F");
        let parms = list("DecodeParms", "DP");
        // Out of budget: nothing is decoded, and the stream reads as one in
        // a format that is not known.
        let refused = || Decoded {
            data: Vec::new(),
            pending: Some(String::new()),
        };
        if !self.spend(raw.len()) {
            return refused();
        }
        let mut data = raw.to_vec();
        for (index, filter) in filters.iter().enumerate().take(8) {
            let empty = Dict::new();
            let parms = parms.get(index).and_then(Obj::dict).unwrap_or(&empty);
            let name = filter.name().unwrap_or_default();
            // No step gives more than a stream may hold, nor more than the
            // budget has left.
            let limit = MAX_STREAM_BYTES.min(self.left.get());
            data = match name {
                "FlateDecode" | "Fl" => predict(inflate(&data, limit), parms),
                "LZWDecode" | "LZW" => {
                    let early = lookup(parms, "EarlyChange")
                        .and_then(Obj::num)
                        .is_none_or(|v| v != 0.0);
                    predict(lzw(&data, early, limit), parms)
                }
                "ASCII85Decode" | "A85" => ascii85(&data),
                "ASCIIHexDecode" | "AHx" => ascii_hex(&data),
                "RunLengthDecode" | "RL" => run_length(&data, limit),
                other => {
                    return Decoded {
                        data,
                        pending: Some(other.to_string()),
                    }
                }
            };
            // A step that stopped at what the budget had left was cut short.
            let cut = limit < MAX_STREAM_BYTES && data.len() >= limit;
            if !self.spend(data.len()) || cut {
                self.spend(usize::MAX);
                return refused();
            }
        }
        Decoded {
            data,
            pending: None,
        }
    }
}

struct Decoded {
    data: Vec<u8>,
    /// The first filter that was not applied: the format of an image.
    pending: Option<String>,
}

/// The object number of the header `N G obj` whose keyword is at `at`.
fn header_before(data: &[u8], at: usize) -> Option<u32> {
    // The keyword stands alone: `endobj` and names that end in "obj" do not.
    if data
        .get(at + 3)
        .is_some_and(|byte| !is_space(*byte) && !is_delimiter(*byte))
    {
        return None;
    }
    let mut pos = at;
    let back_over = |pos: &mut usize, wanted: fn(u8) -> bool| -> usize {
        let end = *pos;
        while *pos > 0 && data.get(*pos - 1).is_some_and(|byte| wanted(*byte)) {
            *pos -= 1;
        }
        end - *pos
    };
    if back_over(&mut pos, is_space) == 0 {
        return None;
    }
    let generation = back_over(&mut pos, |byte| byte.is_ascii_digit());
    if generation == 0 || generation > 5 || back_over(&mut pos, is_space) == 0 {
        return None;
    }
    let end = pos;
    let digits = back_over(&mut pos, |byte| byte.is_ascii_digit());
    if digits == 0 || digits > 10 {
        return None;
    }
    if pos > 0 && data.get(pos - 1).is_some_and(|byte| !is_space(*byte)) {
        return None;
    }
    std::str::from_utf8(data.get(pos..end)?).ok()?.parse().ok()
}

// ───────────────────────────── filters ─────────────────────────────

/// The inflated bytes of `data`, `limit` of them at most.
fn inflate(data: &[u8], limit: usize) -> Vec<u8> {
    let mut out = Vec::new();
    // A stream cut short still gives what it held: the error is not one.
    let mut reader = flate2::read::ZlibDecoder::new(data).take(limit as u64);
    if let Err(_truncated) = reader.read_to_end(&mut out) {
        if out.is_empty() {
            // Some writers leave the zlib header out.
            let mut raw = flate2::read::DeflateDecoder::new(data).take(limit as u64);
            if let Err(_not_deflate) = raw.read_to_end(&mut out) {
                return out;
            }
        }
    }
    out
}

/// Undo the predictor of a Flate or LZW stream: PNG filters per row
/// (`Predictor` 10 to 15) or the TIFF horizontal difference (2).
///
/// The result is never longer than `data`: a row the dictionary makes
/// longer than the data leaves the data as it is, and a last row that is
/// cut short gives the bytes it holds.
fn predict(data: Vec<u8>, parms: &Dict) -> Vec<u8> {
    let value = |key: &str, default: f64| lookup(parms, key).and_then(Obj::num).unwrap_or(default);
    let predictor = value("Predictor", 1.0) as i64;
    if predictor < 2 {
        return data;
    }
    let colors = (value("Colors", 1.0).clamp(1.0, 32.0)) as usize;
    let bits = (value("BitsPerComponent", 8.0).clamp(1.0, 16.0)) as usize;
    let columns = (value("Columns", 1.0).clamp(1.0, 1e7)) as usize;
    let pixel = (colors * bits).div_ceil(8).max(1);
    let Some(row) = (columns.checked_mul(colors * bits))
        .map(|bits| bits.div_ceil(8))
        .filter(|row| *row > 0 && *row <= data.len())
    else {
        return data;
    };
    if predictor == 2 {
        let mut out = data;
        if bits == 8 {
            for line in out.chunks_mut(row) {
                for index in pixel..line.len() {
                    line[index] = line[index].wrapping_add(line[index - pixel]);
                }
            }
        }
        return out;
    }
    let mut out: Vec<u8> = Vec::with_capacity(data.len());
    let mut previous = vec![0u8; row];
    for line in data.chunks(row + 1) {
        let (Some(&kind), body) = (line.first(), line.get(1..).unwrap_or_default()) else {
            break;
        };
        // `body` is a row at most: the chunks are a row and its tag long.
        let mut current = vec![0u8; body.len()];
        for index in 0..body.len() {
            let left = if index >= pixel {
                current[index - pixel]
            } else {
                0
            };
            let up = previous.get(index).copied().unwrap_or(0);
            let corner = if index >= pixel {
                previous.get(index - pixel).copied().unwrap_or(0)
            } else {
                0
            };
            let predicted = match kind {
                1 => left,
                2 => up,
                3 => ((u16::from(left) + u16::from(up)) / 2) as u8,
                4 => {
                    let estimate = i32::from(left) + i32::from(up) - i32::from(corner);
                    let distance = |value: u8| (estimate - i32::from(value)).abs();
                    if distance(left) <= distance(up) && distance(left) <= distance(corner) {
                        left
                    } else if distance(up) <= distance(corner) {
                        up
                    } else {
                        corner
                    }
                }
                _ => 0,
            };
            current[index] = body[index].wrapping_add(predicted);
        }
        out.extend_from_slice(&current);
        previous = current;
    }
    out
}

fn ascii_hex(data: &[u8]) -> Vec<u8> {
    let mut digits = Vec::new();
    for byte in data {
        if *byte == b'>' {
            break;
        }
        if let Some(digit) = (*byte as char).to_digit(16) {
            digits.push(digit as u8);
        }
    }
    if digits.len() % 2 == 1 {
        digits.push(0);
    }
    digits
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| pair[0] * 16 + pair[1])
        .collect()
}

fn ascii85(data: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut group = [0u32; 5];
    let mut held = 0;
    let data = data.strip_prefix(b"<~").unwrap_or(data);
    for byte in data {
        match *byte {
            b'~' => break,
            b'z' if held == 0 => out.extend([0, 0, 0, 0]),
            b'!'..=b'u' => {
                group[held] = u32::from(*byte - b'!');
                held += 1;
                if held == 5 {
                    let value = group
                        .iter()
                        .fold(0u32, |sum, digit| sum.wrapping_mul(85).wrapping_add(*digit));
                    out.extend(value.to_be_bytes());
                    held = 0;
                }
            }
            _ => {}
        }
    }
    if held > 1 {
        for slot in group.iter_mut().skip(held) {
            *slot = 84;
        }
        let value = group
            .iter()
            .fold(0u32, |sum, digit| sum.wrapping_mul(85).wrapping_add(*digit));
        out.extend(&value.to_be_bytes()[..held - 1]);
    }
    out
}

fn run_length(data: &[u8], limit: usize) -> Vec<u8> {
    let mut out = Vec::new();
    let mut at = 0;
    while let Some(&length) = data.get(at) {
        at += 1;
        if length == 128 || out.len() > limit {
            break;
        }
        if length < 128 {
            let count = usize::from(length) + 1;
            out.extend_from_slice(
                data.get(at..(at + count).min(data.len()))
                    .unwrap_or_default(),
            );
            at += count;
        } else if let Some(&byte) = data.get(at) {
            out.extend(std::iter::repeat_n(byte, 257 - usize::from(length)));
            at += 1;
        }
    }
    out
}

/// LZW as PDF and TIFF use it: codes of 9 to 12 bits, most significant bit
/// first, 256 clears the table and 257 ends the data.
fn lzw(data: &[u8], early_change: bool, limit: usize) -> Vec<u8> {
    let mut out: Vec<u8> = Vec::new();
    // Each entry is its prefix entry and its last byte.
    let mut table: Vec<(u16, u8)> = Vec::with_capacity(4096);
    let entry = |table: &[(u16, u8)], wanted: u16, out: &mut Vec<u8>| -> Option<u8> {
        let start = out.len();
        let mut code = wanted;
        loop {
            if code < 256 {
                out.push(code as u8);
                break;
            }
            let (prefix, last) = *table.get(usize::from(code) - 258)?;
            out.push(last);
            code = prefix;
            if out.len() - start > 4096 {
                return None;
            }
        }
        out[start..].reverse();
        out.get(start).copied()
    };
    let (mut bits, mut held, mut width) = (0u32, 0u32, 9u32);
    let mut previous: Option<u16> = None;
    for byte in data {
        bits = (bits << 8) | u32::from(*byte);
        held += 8;
        while held >= width {
            let code = ((bits >> (held - width)) & ((1 << width) - 1)) as u16;
            held -= width;
            if code == 256 {
                table.clear();
                width = 9;
                previous = None;
                continue;
            }
            if code == 257 || out.len() > limit {
                return out;
            }
            let next = 258 + table.len();
            let first = if usize::from(code) < next {
                entry(&table, code, &mut out)
            } else if let Some(before) = previous {
                // The code being defined right now: its own first byte ends it.
                let first = entry(&table, before, &mut out);
                if let Some(first) = first {
                    out.push(first);
                }
                first
            } else {
                None
            };
            let Some(first) = first else {
                return out;
            };
            if let Some(before) = previous {
                if table.len() < 4096 - 258 {
                    table.push((before, first));
                }
            }
            previous = Some(code);
            let size = 258 + table.len() + usize::from(early_change);
            width = match size {
                0..=511 => 9,
                512..=1023 => 10,
                1024..=2047 => 11,
                _ => 12,
            };
        }
    }
    out
}

// ───────────────────────────── content ─────────────────────────────

/// `[a b c d e f]`: x' = a x + c y + e, y' = b x + d y + f.
type Matrix = [f64; 6];

const IDENTITY: Matrix = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];

fn apply(matrix: &Matrix, point: (f64, f64)) -> (f64, f64) {
    (
        matrix[0] * point.0 + matrix[2] * point.1 + matrix[4],
        matrix[1] * point.0 + matrix[3] * point.1 + matrix[5],
    )
}

/// The matrix that applies `first`, then `second`.
fn concat(first: &Matrix, second: &Matrix) -> Matrix {
    [
        first[0] * second[0] + first[1] * second[2],
        first[0] * second[1] + first[1] * second[3],
        first[2] * second[0] + first[3] * second[2],
        first[2] * second[1] + first[3] * second[3],
        first[4] * second[0] + first[5] * second[2] + second[4],
        first[4] * second[1] + first[5] * second[3] + second[5],
    ]
}

#[derive(Clone)]
struct Graphics {
    ctm: Matrix,
    fill: [u8; 3],
    stroke: [u8; 3],
    width: f64,
    /// The clip as a box `[x0, y0, x1, y1]` on the page.
    clip: Option<[f64; 4]>,
}

impl Graphics {
    fn new() -> Self {
        Self {
            ctm: IDENTITY,
            fill: [0, 0, 0],
            stroke: [0, 0, 0],
            width: 1.0,
            clip: None,
        }
    }
}

fn channel(value: f64) -> u8 {
    (value.clamp(0.0, 1.0) * 255.0).round() as u8
}

/// A device colour from its components: one is gray, three are red, green
/// and blue, four are cyan, magenta, yellow and black.
fn color(components: &[f64]) -> Option<[u8; 3]> {
    match *components {
        [gray] => Some([channel(gray); 3]),
        [r, g, b] => Some([channel(r), channel(g), channel(b)]),
        [c, m, y, k] => Some([
            channel((1.0 - c) * (1.0 - k)),
            channel((1.0 - m) * (1.0 - k)),
            channel((1.0 - y) * (1.0 - k)),
        ]),
        _ => None,
    }
}

#[derive(Default)]
struct Path {
    subpaths: Vec<Vec<(f64, f64)>>,
    /// The current point in user space, for `v`.
    cursor: (f64, f64),
    /// Closing a subpath puts the cursor back at its start. A following
    /// line or curve starts a fresh subpath from that point.
    start: (f64, f64),
    closed: bool,
    /// A clip the next painting operator sets: `true` for even-odd.
    clip: Option<bool>,
}

impl Path {
    fn current(&mut self) -> Option<&mut Vec<(f64, f64)>> {
        if self.closed {
            let first = *self.subpaths.last()?.first()?;
            self.subpaths.push(vec![first]);
            self.closed = false;
        }
        self.subpaths.last_mut()
    }
}

/// A form XObject, read once: its decoded content, its matrix and the
/// resources of its own.
struct Form {
    content: Vec<u8>,
    matrix: Option<Matrix>,
    resources: Option<Dict>,
}

/// What an XObject name of a page leads to.
enum External {
    Form(Form),
    /// An image: its dictionary and the range of its bytes in the file.
    Image(Dict, usize, usize),
    Other,
}

/// What tells one decoded image XObject from another: its object number
/// and, for a stencil mask, the colour it was painted in.
type PictureKey = (u32, Option<[u8; 3]>);

struct Interpreter<'d, 'a> {
    document: &'d Document<'a>,
    out: &'d mut PdfVectors,
    points: usize,
    operators: usize,
    /// Pixels of the pictures placed so far.
    pixels: u64,
    /// Form and image streams decoded so far.
    decoded_streams: usize,
    /// The XObjects met, by object number.
    externals: HashMap<u32, Rc<External>>,
    /// The decoded image XObjects; `None` for one that is not read.
    pictures: HashMap<PictureKey, Option<Arc<PdfPicture>>>,
}

impl Interpreter<'_, '_> {
    fn run(&mut self, content: &[u8], resources: &Dict, start: Graphics, depth: usize) {
        // Reading content is work, each time a form is drawn.
        if !self.document.spend(content.len()) {
            self.out.truncated = true;
            return;
        }
        let mut lexer = Lexer::new(content, 0);
        let mut operands: Vec<Obj> = Vec::new();
        let mut state = start;
        let mut saved: Vec<Graphics> = Vec::new();
        let mut path = Path::default();
        let mut in_text = false;
        loop {
            if self.points > MAX_POINTS
                || self.operators > MAX_OPERATORS
                || self.document.exhausted.get()
            {
                self.out.truncated = true;
                return;
            }
            lexer.skip_space();
            if lexer.peek().is_none() {
                return;
            }
            let Some(token) = lexer.object(0) else {
                // A closing bracket without its opening one.
                lexer.pos += 1;
                continue;
            };
            let Obj::Op(operator) = token else {
                if operands.len() < 64 {
                    operands.push(token);
                }
                continue;
            };
            self.operators += 1;
            let numbers: Vec<f64> = operands.iter().filter_map(Obj::num).collect();
            let take = |count: usize| -> Option<&[f64]> {
                (numbers.len() >= count && numbers.len() == operands.len())
                    .then(|| &numbers[numbers.len() - count..])
            };
            match operator.as_slice() {
                b"q" => {
                    if saved.len() < 256 {
                        saved.push(state.clone());
                    }
                }
                b"Q" => {
                    if let Some(previous) = saved.pop() {
                        state = previous;
                    }
                }
                b"cm" => {
                    if let Some(&[a, b, c, d, e, f]) = take(6) {
                        state.ctm = concat(&[a, b, c, d, e, f], &state.ctm);
                    }
                }
                b"w" => {
                    if let Some(&[width]) = take(1) {
                        state.width = width.abs();
                    }
                }
                b"m" => {
                    if let Some(&[x, y]) = take(2) {
                        path.subpaths.push(vec![apply(&state.ctm, (x, y))]);
                        path.cursor = (x, y);
                        path.start = path.cursor;
                        path.closed = false;
                        self.points += 1;
                    }
                }
                b"l" => {
                    if let Some(&[x, y]) = take(2) {
                        let point = apply(&state.ctm, (x, y));
                        match path.current() {
                            Some(subpath) => subpath.push(point),
                            None => path.subpaths.push(vec![point]),
                        }
                        path.cursor = (x, y);
                        self.points += 1;
                    }
                }
                b"c" | b"v" | b"y" => {
                    let controls = match (operator.as_slice(), take(6), take(4)) {
                        (b"c", Some(&[x1, y1, x2, y2, x3, y3]), _) => {
                            Some([(x1, y1), (x2, y2), (x3, y3)])
                        }
                        // `v`: the first control point is the current point.
                        (b"v", _, Some(&[x2, y2, x3, y3])) => {
                            Some([path.cursor, (x2, y2), (x3, y3)])
                        }
                        // `y`: the second control point is the end point.
                        (b"y", _, Some(&[x1, y1, x3, y3])) => Some([(x1, y1), (x3, y3), (x3, y3)]),
                        _ => None,
                    };
                    if let Some([first, second, end]) = controls {
                        let from = apply(&state.ctm, path.cursor);
                        let (first, second, to) = (
                            apply(&state.ctm, first),
                            apply(&state.ctm, second),
                            apply(&state.ctm, end),
                        );
                        if path.subpaths.is_empty() {
                            path.subpaths.push(vec![from]);
                        }
                        if let Some(subpath) = path.current() {
                            for step in 1..=CURVE_STEPS {
                                subpath.push(cubic(
                                    from,
                                    first,
                                    second,
                                    to,
                                    step as f64 / CURVE_STEPS as f64,
                                ));
                            }
                        }
                        path.cursor = end;
                        self.points += CURVE_STEPS;
                    }
                }
                b"h" => close(&mut path),
                b"re" => {
                    if let Some(&[x, y, width, height]) = take(4) {
                        let corner = |dx: f64, dy: f64| apply(&state.ctm, (x + dx, y + dy));
                        path.subpaths.push(vec![
                            corner(0.0, 0.0),
                            corner(width, 0.0),
                            corner(width, height),
                            corner(0.0, height),
                            corner(0.0, 0.0),
                        ]);
                        path.cursor = (x, y);
                        path.start = path.cursor;
                        path.closed = true;
                        self.points += 4;
                    }
                }
                b"W" => path.clip = Some(false),
                b"W*" => path.clip = Some(true),
                b"S" | b"s" | b"f" | b"F" | b"f*" | b"B" | b"B*" | b"b" | b"b*" | b"n" => {
                    let name = operator.as_slice();
                    if matches!(name, b"s" | b"b" | b"b*") {
                        close(&mut path);
                    }
                    if matches!(name, b"f" | b"F" | b"f*" | b"B" | b"B*" | b"b" | b"b*") {
                        let even_odd = matches!(name, b"f*" | b"B*" | b"b*");
                        self.fill(&path, &state, even_odd);
                    }
                    if matches!(name, b"S" | b"s" | b"B" | b"B*" | b"b" | b"b*") {
                        self.stroke(&path, &state);
                    }
                    if path.clip.take().is_some() {
                        state.clip = intersect(state.clip, clip_box(&path));
                    }
                    path = Path::default();
                }
                b"g" | b"rg" | b"k" | b"sc" | b"scn" => {
                    if let Some(rgb) = color(&numbers) {
                        state.fill = rgb;
                    }
                }
                b"G" | b"RG" | b"K" | b"SC" | b"SCN" => {
                    if let Some(rgb) = color(&numbers) {
                        state.stroke = rgb;
                    }
                }
                b"cs" | b"CS" => {
                    // A new colour space starts at its first colour: black
                    // for the device spaces.
                    if operator.as_slice() == b"cs" {
                        state.fill = [0, 0, 0];
                    } else {
                        state.stroke = [0, 0, 0];
                    }
                }
                b"Do" => {
                    if let Some(Obj::Name(name)) = operands.last() {
                        self.external(name, resources, &state, depth);
                    }
                }
                b"BI" => self.inline_image(&mut lexer, &state),
                b"BT" => in_text = true,
                b"ET" => in_text = false,
                b"Tj" | b"TJ" | b"'" | b"\"" if in_text => self.out.text_runs += 1,
                _ => {}
            }
            operands.clear();
        }
    }

    fn stroke(&mut self, path: &Path, state: &Graphics) {
        // A width follows the scale of the matrix it was set under.
        let scale = (state.ctm[0] * state.ctm[3] - state.ctm[1] * state.ctm[2])
            .abs()
            .sqrt();
        let width = if scale.is_finite() {
            state.width * scale
        } else {
            0.0
        };
        for subpath in &path.subpaths {
            if subpath.len() < 2
                || !subpath
                    .iter()
                    .all(|point| point.0.is_finite() && point.1.is_finite())
            {
                continue;
            }
            let pieces = match state.clip {
                Some(clip) => clip_polyline(subpath, clip),
                None => vec![subpath.clone()],
            };
            for points in pieces {
                self.out.strokes.push(PdfStroke {
                    points,
                    rgb: state.stroke,
                    width,
                    opacity: 1.0,
                    layer: 0,
                });
            }
        }
    }

    fn fill(&mut self, path: &Path, state: &Graphics, even_odd: bool) {
        let mut rings: Vec<Vec<(f64, f64)>> = Vec::new();
        for subpath in &path.subpaths {
            let mut ring = subpath.clone();
            ring.dedup();
            if ring.len() > 1 && ring.first() == ring.last() {
                ring.pop();
            }
            if !ring
                .iter()
                .all(|point| point.0.is_finite() && point.1.is_finite())
            {
                continue;
            }
            if let Some(clip) = state.clip {
                ring = clip_ring(&ring, clip);
            }
            if ring.len() >= 3 && ring_area(&ring).abs() > 1e-12 {
                rings.push(ring);
            }
        }
        let triangles = triangulate(&rings, even_odd);
        if triangles.len() >= 3 {
            self.points += triangles.len();
            self.out.fills.push(PdfFill {
                triangles,
                rgb: state.fill,
                opacity: 1.0,
                layer: 0,
            });
        }
    }

    /// `Do`: a form (its content under its matrix) or an image.
    fn external(&mut self, name: &str, resources: &Dict, state: &Graphics, depth: usize) {
        let xobjects = self.document.entry_ref(resources, "XObject");
        // A stream is an object of its own: the name leads to a reference.
        let Some(&Obj::Ref(number)) = xobjects.dict().and_then(|dict| lookup(dict, name)) else {
            return;
        };
        let external = match self.externals.get(&number) {
            Some(known) => Rc::clone(known),
            None => {
                let loaded = Rc::new(self.load_external(number));
                self.externals.insert(number, Rc::clone(&loaded));
                loaded
            }
        };
        match &*external {
            External::Form(form) if depth < MAX_FORM_DEPTH => {
                let mut inner = state.clone();
                if let Some(matrix) = &form.matrix {
                    inner.ctm = concat(matrix, &state.ctm);
                }
                let resources = form.resources.as_ref().unwrap_or(resources);
                self.run(&form.content, resources, inner, depth + 1);
            }
            External::Image(dict, start, end) => {
                let Some(corners) = unit_square(&state.ctm) else {
                    return;
                };
                if self.out_of_pixels() {
                    return;
                }
                // A stencil mask is a picture of its own in each colour.
                let mask = matches!(
                    *self.document.entry_ref(dict, "ImageMask"),
                    Obj::Bool(true)
                );
                let key = (number, mask.then_some(state.fill));
                let picture = match self.pictures.get(&key) {
                    Some(known) => known.clone(),
                    None => {
                        let picture = self
                            .document
                            .data
                            .get(*start..*end)
                            .and_then(|raw| {
                                self.decoded_streams += 1;
                                let decoded = self.document.decode(dict, raw);
                                self.picture(dict, decoded, state.fill)
                            })
                            .map(Arc::new);
                        self.pictures.insert(key, picture.clone());
                        picture
                    }
                };
                self.place(picture, corners);
            }
            External::Form(_) | External::Other => {}
        }
    }

    /// The XObject that is object `number`, its content decoded when it is
    /// a form.
    fn load_external(&mut self, number: u32) -> External {
        let object = self.document.resolve(&Obj::Ref(number));
        let Obj::Stream(dict, start, end) = &object else {
            return External::Other;
        };
        match lookup(dict, "Subtype").and_then(Obj::name) {
            Some("Form") => {
                let Some(content) = self.document.stream_data(&object) else {
                    return External::Other;
                };
                self.decoded_streams += 1;
                let matrix = match self.document.entry(dict, "Matrix") {
                    Obj::Array(values) => {
                        let numbers: Vec<f64> = values.iter().filter_map(Obj::num).collect();
                        Matrix::try_from(numbers).ok()
                    }
                    _ => None,
                };
                let resources = self.document.entry(dict, "Resources").dict().cloned();
                External::Form(Form {
                    content,
                    matrix,
                    resources,
                })
            }
            Some("Image") => External::Image(dict.clone(), *start, *end),
            _ => External::Other,
        }
    }

    /// `BI … ID … EI`: the dictionary in its short keys, then the samples.
    fn inline_image(&mut self, lexer: &mut Lexer<'_>, state: &Graphics) {
        let mut dict = Dict::new();
        loop {
            lexer.skip_space();
            match lexer.object(0) {
                Some(Obj::Name(key)) => {
                    let Some(value) = lexer.object(0) else { return };
                    let long = match key.as_str() {
                        "W" => "Width",
                        "H" => "Height",
                        "BPC" => "BitsPerComponent",
                        "CS" => "ColorSpace",
                        "F" => "Filter",
                        "DP" => "DecodeParms",
                        "IM" => "ImageMask",
                        "D" => "Decode",
                        other => other,
                    };
                    dict.push((long.to_string(), value));
                }
                Some(Obj::Op(keyword)) if keyword == b"ID" => break,
                Some(_) => {}
                None => return,
            }
        }
        // One white-space byte follows `ID`.
        let start = lexer.pos + 1;
        let data = lexer.data;
        // The end: `EI` between white space. Samples that are not filtered
        // have a known length, which is where the search starts.
        let known = (lookup(&dict, "Filter").is_none())
            .then(|| image_layout(&dict))
            .flatten()
            .map(|layout| layout.bytes());
        let mut search = known
            .and_then(|bytes| start.checked_add(bytes))
            .unwrap_or(start);
        let end = loop {
            let Some(found) = find(data, search, b"EI") else {
                lexer.pos = data.len();
                return;
            };
            let before = found == 0 || data.get(found - 1).is_some_and(|byte| is_space(*byte));
            let after = data.get(found + 2).is_none_or(|byte| is_space(*byte));
            if before && after && found >= start {
                break found;
            }
            search = found + 2;
        };
        lexer.pos = end + 2;
        let raw = data.get(start..end.max(start)).unwrap_or_default();
        let Some(corners) = unit_square(&state.ctm) else {
            return;
        };
        if self.out_of_pixels() {
            return;
        }
        let decoded = self.document.decode(&dict, raw);
        let picture = self.picture(&dict, decoded, state.fill).map(Arc::new);
        self.place(picture, corners);
    }

    /// Whether the pixel budget of the page is spent: an image met after
    /// that is counted and not read.
    fn out_of_pixels(&mut self) -> bool {
        let spent = self.pixels >= MAX_IMAGE_PIXELS;
        if spent {
            self.out.unsupported_images += 1;
            self.out.truncated = true;
        }
        spent
    }

    /// The picture of an image from its decoded stream: a JPEG as it is,
    /// plain samples as RGBA, `None` for a format that is not read.
    fn picture(&self, dict: &Dict, decoded: Decoded, fill: [u8; 3]) -> Option<PdfPicture> {
        match decoded.pending.as_deref() {
            Some("DCTDecode" | "DCT") => Some(PdfPicture::Encoded(decoded.data)),
            Some(_) => None,
            None => self.samples(dict, &decoded.data, fill),
        }
    }

    /// Put a picture on the page when the pixel budget holds it.
    fn place(&mut self, picture: Option<Arc<PdfPicture>>, corners: [(f64, f64); 4]) {
        let Some(picture) = picture else {
            self.out.unsupported_images += 1;
            return;
        };
        let pixels = picture.pixels().max(MIN_PLACEMENT_PIXELS);
        if self.pixels.saturating_add(pixels) > MAX_IMAGE_PIXELS {
            self.out.unsupported_images += 1;
            self.out.truncated = true;
            return;
        }
        self.pixels += pixels;
        self.out.images.push(PdfImage {
            corners,
            picture,
            opacity: 1.0,
            region: None,
            layer: 0,
        });
    }

    /// Plain samples as RGBA: gray, RGB or CMYK of 8 bits, gray of 1 bit,
    /// or a stencil mask painted in the fill colour.
    fn samples(&self, dict: &Dict, data: &[u8], fill: [u8; 3]) -> Option<PdfPicture> {
        let layout = self.layout(dict)?;
        if data.len() < layout.bytes() {
            return None;
        }
        let (width, height) = (layout.width, layout.height);
        let mut pixels = Vec::with_capacity(width * height * 4);
        let row_bytes = layout.row_bytes();
        for row in 0..height {
            let line = data.get(row * row_bytes..(row + 1) * row_bytes)?;
            for column in 0..width {
                let rgba = match (layout.mask, layout.components, layout.bits) {
                    (true, _, _) => {
                        // A sample of 0 is painted, unless `Decode` turns it.
                        let set = line[column / 8] >> (7 - column % 8) & 1 == 1;
                        let painted = set == layout.inverted;
                        [fill[0], fill[1], fill[2], if painted { 255 } else { 0 }]
                    }
                    (false, 1, 1) => {
                        let set = line[column / 8] >> (7 - column % 8) & 1 == 1;
                        let value = if set != layout.inverted { 255 } else { 0 };
                        [value, value, value, 255]
                    }
                    (false, 1, 8) => [line[column], line[column], line[column], 255],
                    (false, 3, 8) => [
                        line[column * 3],
                        line[column * 3 + 1],
                        line[column * 3 + 2],
                        255,
                    ],
                    (false, 4, 8) => {
                        let at = column * 4;
                        let part = |index: usize| {
                            (u16::from(255 - line[at + index]) * u16::from(255 - line[at + 3])
                                / 255) as u8
                        };
                        [part(0), part(1), part(2), 255]
                    }
                    _ => return None,
                };
                pixels.extend_from_slice(&rgba);
            }
        }
        Some(PdfPicture::Rgba {
            width: u32::try_from(width).ok()?,
            height: u32::try_from(height).ok()?,
            pixels,
        })
    }

    fn layout(&self, dict: &Dict) -> Option<ImageLayout> {
        let mut resolved = dict.clone();
        for (_, value) in &mut resolved {
            *value = self.document.resolve(value);
        }
        // An ICC profile says how many components it has.
        if let Some(Obj::Array(space)) = lookup(&resolved, "ColorSpace") {
            if space.first().and_then(Obj::name) == Some("ICCBased") {
                let components = space.get(1).and_then(|profile| {
                    let profile = self.document.resolve(profile);
                    lookup(profile.dict()?, "N")?.num()
                });
                let name = match components.map(|count| count as i64) {
                    Some(1) => "DeviceGray",
                    Some(3) => "DeviceRGB",
                    Some(4) => "DeviceCMYK",
                    _ => return None,
                };
                for (key, value) in &mut resolved {
                    if key == "ColorSpace" {
                        *value = Obj::Name(name.to_string());
                    }
                }
            }
        }
        image_layout(&resolved)
    }
}

/// Where the corners of the unit square land under `ctm`; `None` when one
/// of them is not a point.
fn unit_square(ctm: &Matrix) -> Option<[(f64, f64); 4]> {
    let corners = [
        apply(ctm, (0.0, 0.0)),
        apply(ctm, (1.0, 0.0)),
        apply(ctm, (1.0, 1.0)),
        apply(ctm, (0.0, 1.0)),
    ];
    corners
        .iter()
        .all(|point| point.0.is_finite() && point.1.is_finite())
        .then_some(corners)
}

/// The pixels a JPEG says it has, from its frame header.
fn jpeg_pixels(data: &[u8]) -> Option<u64> {
    let mut at = 2;
    loop {
        // A marker: 0xFF, its code, and for most a length that counts
        // itself.
        while *data.get(at)? != 0xFF {
            at += 1;
        }
        let code = *data.get(at + 1)?;
        at += 2;
        match code {
            // Padding, and markers that stand alone.
            0xFF => at -= 1,
            0x00 | 0x01 | 0xD0..=0xD8 => {}
            // The scan or the end before any frame.
            0xD9 | 0xDA => return None,
            // A frame header: precision, then height and width.
            0xC0..=0xCF if !matches!(code, 0xC4 | 0xC8 | 0xCC) => {
                let side = |from: usize| {
                    Some(u64::from(u16::from_be_bytes([
                        *data.get(from)?,
                        *data.get(from + 1)?,
                    ])))
                };
                return Some(side(at + 3)? * side(at + 5)?);
            }
            _ => {
                let length = u16::from_be_bytes([*data.get(at)?, *data.get(at + 1)?]);
                at += usize::from(length).max(2);
            }
        }
    }
}

struct ImageLayout {
    width: usize,
    height: usize,
    components: usize,
    bits: usize,
    mask: bool,
    /// `Decode [1 0]`: the samples are turned over.
    inverted: bool,
}

impl ImageLayout {
    fn row_bytes(&self) -> usize {
        (self.width * self.components * self.bits).div_ceil(8)
    }

    fn bytes(&self) -> usize {
        self.row_bytes() * self.height
    }
}

fn image_layout(dict: &Dict) -> Option<ImageLayout> {
    let size = |key: &str| {
        lookup(dict, key)
            .and_then(Obj::num)
            .filter(|value| *value >= 1.0 && *value <= 65_536.0)
            .map(|value| value as usize)
    };
    let (width, height) = (size("Width")?, size("Height")?);
    if (width as u64) * (height as u64) > super::MAX_PIXELS {
        return None;
    }
    let mask = matches!(lookup(dict, "ImageMask"), Some(Obj::Bool(true)));
    let inverted = match lookup(dict, "Decode") {
        Some(Obj::Array(values)) => values
            .first()
            .and_then(Obj::num)
            .is_some_and(|first| first > 0.5),
        _ => false,
    };
    let components = match lookup(dict, "ColorSpace").and_then(Obj::name) {
        _ if mask => 1,
        Some("DeviceGray" | "G" | "CalGray") => 1,
        Some("DeviceRGB" | "RGB" | "CalRGB") => 3,
        Some("DeviceCMYK" | "CMYK") => 4,
        _ => return None,
    };
    let bits = if mask { 1 } else { size("BitsPerComponent")? };
    matches!((components, bits), (1, 1) | (_, 8)).then_some(ImageLayout {
        width,
        height,
        components,
        bits,
        mask,
        inverted,
    })
}

fn close(path: &mut Path) {
    if let Some(subpath) = path.subpaths.last_mut() {
        if let Some(first) = subpath.first().copied() {
            if subpath.last() != Some(&first) {
                subpath.push(first);
            }
            path.cursor = path.start;
            path.closed = true;
        }
    }
}

fn cubic(p0: (f64, f64), p1: (f64, f64), p2: (f64, f64), p3: (f64, f64), t: f64) -> (f64, f64) {
    let u = 1.0 - t;
    let weights = [u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t];
    (
        weights[0] * p0.0 + weights[1] * p1.0 + weights[2] * p2.0 + weights[3] * p3.0,
        weights[0] * p0.1 + weights[1] * p1.1 + weights[2] * p2.1 + weights[3] * p3.1,
    )
}

// ───────────────────────────── clipping ─────────────────────────────

/// The box around the path: exact for a rectangle along the axes, the
/// usual clip of a page or a viewport; a superset for any other shape.
fn clip_box(path: &Path) -> Option<[f64; 4]> {
    let mut bounds = [f64::MAX, f64::MAX, f64::MIN, f64::MIN];
    for point in path.subpaths.iter().flatten() {
        if !(point.0.is_finite() && point.1.is_finite()) {
            continue;
        }
        bounds = [
            bounds[0].min(point.0),
            bounds[1].min(point.1),
            bounds[2].max(point.0),
            bounds[3].max(point.1),
        ];
    }
    (bounds[0] <= bounds[2]).then_some(bounds)
}

fn intersect(current: Option<[f64; 4]>, new: Option<[f64; 4]>) -> Option<[f64; 4]> {
    match (current, new) {
        (Some(a), Some(b)) => Some([
            a[0].max(b[0]),
            a[1].max(b[1]),
            a[2].min(b[2]),
            a[3].min(b[3]),
        ]),
        // A clip path without a point lets nothing through.
        (_, None) => Some([0.0, 0.0, -1.0, -1.0]),
        (None, new) => new,
    }
}

/// The parts of a polyline inside a box (Liang-Barsky per segment).
fn clip_polyline(points: &[(f64, f64)], clip: [f64; 4]) -> Vec<Vec<(f64, f64)>> {
    let mut pieces: Vec<Vec<(f64, f64)>> = Vec::new();
    let mut open: Vec<(f64, f64)> = Vec::new();
    for pair in points.windows(2) {
        let (a, b) = (pair[0], pair[1]);
        let (dx, dy) = (b.0 - a.0, b.1 - a.1);
        let (mut enter, mut leave) = (0.0_f64, 1.0_f64);
        let mut inside = true;
        for (delta, near, far) in [
            (dx, clip[0] - a.0, clip[2] - a.0),
            (dy, clip[1] - a.1, clip[3] - a.1),
        ] {
            if delta.abs() < 1e-300 {
                inside &= near <= 0.0 && far >= 0.0;
            } else {
                let (first, second) = (near / delta, far / delta);
                enter = enter.max(first.min(second));
                leave = leave.min(first.max(second));
            }
        }
        if !inside || enter > leave {
            if open.len() >= 2 {
                pieces.push(std::mem::take(&mut open));
            }
            open.clear();
            continue;
        }
        let (from, to) = (
            (a.0 + dx * enter, a.1 + dy * enter),
            (a.0 + dx * leave, a.1 + dy * leave),
        );
        if open.last() != Some(&from) {
            if open.len() >= 2 {
                pieces.push(std::mem::take(&mut open));
            }
            open.clear();
            open.push(from);
        }
        open.push(to);
        if leave < 1.0 {
            pieces.push(std::mem::take(&mut open));
        }
    }
    if open.len() >= 2 {
        pieces.push(open);
    }
    pieces
}

/// A ring cut to a box (Sutherland-Hodgman, one side after the other).
fn clip_ring(ring: &[(f64, f64)], clip: [f64; 4]) -> Vec<(f64, f64)> {
    let mut current = ring.to_vec();
    for (axis, limit, keep_above) in [
        (0, clip[0], true),
        (0, clip[2], false),
        (1, clip[1], true),
        (1, clip[3], false),
    ] {
        let value = |point: (f64, f64)| if axis == 0 { point.0 } else { point.1 };
        let inside = |point: (f64, f64)| {
            if keep_above {
                value(point) >= limit
            } else {
                value(point) <= limit
            }
        };
        let mut next = Vec::with_capacity(current.len() + 4);
        for (index, &point) in current.iter().enumerate() {
            let following = current[(index + 1) % current.len()];
            if inside(point) {
                next.push(point);
            }
            if inside(point) != inside(following) {
                let t = (limit - value(point)) / (value(following) - value(point));
                next.push((
                    point.0 + (following.0 - point.0) * t,
                    point.1 + (following.1 - point.1) * t,
                ));
            }
        }
        current = next;
        if current.len() < 3 {
            return Vec::new();
        }
    }
    current
}

// ───────────────────────────── filling ─────────────────────────────

pub(super) fn ring_area(ring: &[(f64, f64)]) -> f64 {
    let mut doubled = 0.0;
    for (index, point) in ring.iter().enumerate() {
        let next = ring[(index + 1) % ring.len()];
        doubled += point.0 * next.1 - next.0 * point.1;
    }
    doubled / 2.0
}

fn contains(ring: &[(f64, f64)], point: (f64, f64)) -> bool {
    let mut inside = false;
    let mut previous = ring.len() - 1;
    for current in 0..ring.len() {
        let (a, b) = (ring[current], ring[previous]);
        if (a.1 > point.1) != (b.1 > point.1)
            && point.0 < (b.0 - a.0) * (point.1 - a.1) / (b.1 - a.1) + a.0
        {
            inside = !inside;
        }
        previous = current;
    }
    inside
}

/// A point just inside `ring`: off the middle of its first edge of some
/// length, to the side the ring's turn says is in.
fn inner_point(ring: &[(f64, f64)]) -> (f64, f64) {
    let turn = ring_area(ring).signum();
    for (index, a) in ring.iter().enumerate() {
        let b = ring[(index + 1) % ring.len()];
        let (dx, dy) = (b.0 - a.0, b.1 - a.1);
        let length = dx.hypot(dy);
        if length > 1e-12 {
            let step = length * 1e-6;
            return (
                (a.0 + b.0) / 2.0 - dy / length * step * turn,
                (a.1 + b.1) / 2.0 + dx / length * step * turn,
            );
        }
    }
    ring[0]
}

/// The triangles of the area the rings fill under the even-odd or the
/// non-zero winding rule. Rings that cross each other are not untangled.
pub(super) fn triangulate(rings: &[Vec<(f64, f64)>], even_odd: bool) -> Vec<(f64, f64)> {
    let mut triangles = Vec::new();
    let mut emit = |outer: &[(f64, f64)], holes: &[&Vec<(f64, f64)>]| {
        let mut flat = Vec::with_capacity(
            (outer.len() + holes.iter().map(|hole| hole.len()).sum::<usize>()) * 2,
        );
        let mut starts = Vec::new();
        for point in outer {
            flat.extend([point.0, point.1]);
        }
        for hole in holes {
            starts.push(flat.len() / 2);
            for point in *hole {
                flat.extend([point.0, point.1]);
            }
        }
        for index in crate::render::earcut(&flat, &starts) {
            if let (Some(x), Some(y)) = (flat.get(index * 2), flat.get(index * 2 + 1)) {
                triangles.push((*x, *y));
            }
        }
    };
    if rings.len() == 1 || rings.len() > MAX_NESTED_RINGS {
        for ring in rings {
            emit(ring, &[]);
        }
        return triangles;
    }
    // For each ring: the rings around it, and what the rule says of the
    // area just inside it and just outside it.
    let probes: Vec<(f64, f64)> = rings.iter().map(|ring| inner_point(ring)).collect();
    let turns: Vec<i32> = rings
        .iter()
        .map(|ring| if ring_area(ring) > 0.0 { 1 } else { -1 })
        .collect();
    let around = |index: usize| -> Vec<usize> {
        (0..rings.len())
            .filter(|other| *other != index && contains(&rings[*other], probes[index]))
            .collect()
    };
    let filled = |winding: i32, depth: usize| {
        if even_odd {
            depth % 2 == 1
        } else {
            winding != 0
        }
    };
    let mut outlines = Vec::new();
    let mut holes = Vec::new();
    for index in 0..rings.len() {
        let parents = around(index);
        let outside: i32 = parents.iter().map(|parent| turns[*parent]).sum();
        let inside_filled = filled(outside + turns[index], parents.len() + 1);
        let outside_filled = filled(outside, parents.len());
        match (inside_filled, outside_filled) {
            (true, false) => outlines.push(index),
            (false, true) => holes.push((index, parents)),
            _ => {}
        }
    }
    // A hole belongs to the smallest outline around it.
    let mut held: Vec<Vec<&Vec<(f64, f64)>>> = vec![Vec::new(); outlines.len()];
    for (hole, parents) in &holes {
        let owner = outlines
            .iter()
            .enumerate()
            .filter(|(_, outline)| parents.contains(outline))
            .min_by(|a, b| {
                ring_area(&rings[*a.1])
                    .abs()
                    .total_cmp(&ring_area(&rings[*b.1]).abs())
            });
        if let Some((slot, _)) = owner {
            held[slot].push(&rings[*hole]);
        }
    }
    for (slot, outline) in outlines.iter().enumerate() {
        emit(&rings[*outline], &held[slot]);
    }
    triangles
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A tiny PDF writer: objects are numbered from 1 as they are added, the
    /// first is the catalog. Offsets and lengths are computed here.
    pub(crate) struct PdfWriter {
        objects: Vec<Vec<u8>>,
    }

    impl PdfWriter {
        pub(crate) fn new() -> Self {
            Self {
                objects: Vec::new(),
            }
        }

        /// Add an object body and return its number.
        pub(crate) fn object(&mut self, body: &[u8]) -> usize {
            self.objects.push(body.to_vec());
            self.objects.len()
        }

        /// Add a stream with extra dictionary entries and return its number.
        pub(crate) fn stream(&mut self, entries: &str, data: &[u8]) -> usize {
            let mut body = format!("<< {entries} /Length {} >>\nstream\n", data.len()).into_bytes();
            body.extend_from_slice(data);
            body.extend_from_slice(b"\nendstream");
            self.object(&body)
        }

        /// The file with a classic cross-reference table and trailer.
        pub(crate) fn finish(&self) -> Vec<u8> {
            let mut file = b"%PDF-1.4\n%\xE2\xE3\xCF\xD3\n".to_vec();
            let mut offsets = Vec::new();
            for (index, body) in self.objects.iter().enumerate() {
                offsets.push(file.len());
                file.extend(format!("{} 0 obj\n", index + 1).into_bytes());
                file.extend_from_slice(body);
                file.extend_from_slice(b"\nendobj\n");
            }
            let xref = file.len();
            file.extend(
                format!("xref\n0 {}\n0000000000 65535 f \n", self.objects.len() + 1).into_bytes(),
            );
            for offset in offsets {
                file.extend(format!("{offset:010} 00000 n \n").into_bytes());
            }
            file.extend(
                format!(
                    "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n",
                    self.objects.len() + 1
                )
                .into_bytes(),
            );
            file
        }
    }

    /// A one-page file, 200 by 100, with `content` (and `resources`).
    pub(crate) fn one_page(
        content: &[u8],
        resources: &str,
        extra: impl FnOnce(&mut PdfWriter),
    ) -> Vec<u8> {
        let mut writer = PdfWriter::new();
        writer.object(b"<< /Type /Catalog /Pages 2 0 R >>");
        writer.object(b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>");
        writer.object(
            format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 100] /Contents 4 0 R /Resources << {resources} >> >>")
                .as_bytes(),
        );
        writer.stream("", content);
        extra(&mut writer);
        writer.finish()
    }

    fn page(content: &[u8]) -> PdfVectors {
        read_page(&one_page(content, "", |_| {}), 0).unwrap()
    }

    fn zlib(data: &[u8]) -> Vec<u8> {
        use std::io::Write;
        let mut encoder =
            flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
        encoder.write_all(data).unwrap();
        encoder.finish().unwrap()
    }

    fn area(fill: &PdfFill) -> f64 {
        fill.triangles
            .as_chunks::<3>()
            .0
            .iter()
            .map(|t| {
                ((t[1].0 - t[0].0) * (t[2].1 - t[0].1) - (t[2].0 - t[0].0) * (t[1].1 - t[0].1))
                    .abs()
                    / 2.0
            })
            .sum()
    }

    #[test]
    fn a_page_line_and_rectangle_keep_their_page_coordinates() {
        let vectors = page(b"10 10 m 40 10 l S\n5 5 20 10 re f\n");
        assert_eq!(vectors.media_max, (200.0, 100.0));
        assert_eq!(vectors.strokes.len(), 1);
        assert_eq!(vectors.strokes[0].points, vec![(10.0, 10.0), (40.0, 10.0)]);
        assert_eq!(vectors.fills.len(), 1);
        assert!((area(&vectors.fills[0]) - 200.0).abs() < 1e-9);
    }

    #[test]
    fn binary_flate_content_is_read_as_bytes() {
        // Deflated data holds bytes that are no UTF-8: read as text it was
        // damaged before it reached the inflater.
        let content: Vec<u8> = (0..400)
            .flat_map(|i| format!("{} {} m {} 90 l S\n", i % 190, i % 7, i % 13).into_bytes())
            .collect();
        let packed = zlib(&content);
        std::str::from_utf8(&packed).unwrap_err();
        let mut writer = PdfWriter::new();
        writer.object(b"<< /Type /Catalog /Pages 2 0 R >>");
        writer.object(b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>");
        writer.object(b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 100] /Contents 4 0 R >>");
        writer.stream("/Filter /FlateDecode", &packed);
        let vectors = read_page(&writer.finish(), 0).unwrap();
        assert_eq!(vectors.strokes.len(), 400);
    }

    #[test]
    fn graphics_state_matrix_colours_and_widths() {
        let vectors = page(
            b"1 0 0 RG 3 w 0 0 m 10 0 l S\n\
              q 2 0 0 2 100 50 cm 0 0 1 rg 0.5 G 0 0 m 10 0 l S 0 0 5 5 re f Q\n\
              0 0 m 0 10 l S\n\
              0 1 1 0 k 0 0 1 1 re f 0.2 0.4 0.6 scn 0 0 1 1 re f\n",
        );
        assert_eq!(vectors.strokes[0].rgb, [255, 0, 0]);
        assert!((vectors.strokes[0].width - 3.0).abs() < 1e-9);
        // Inside q … Q: scaled and moved, gray stroke, twice the width.
        assert_eq!(
            vectors.strokes[1].points,
            vec![(100.0, 50.0), (120.0, 50.0)]
        );
        assert_eq!(vectors.strokes[1].rgb, [128, 128, 128]);
        assert!((vectors.strokes[1].width - 6.0).abs() < 1e-9);
        assert_eq!(vectors.fills[0].rgb, [0, 0, 255]);
        assert!((area(&vectors.fills[0]) - 100.0).abs() < 1e-9);
        // After Q the state before q is back.
        assert_eq!(vectors.strokes[2].rgb, [255, 0, 0]);
        assert_eq!(vectors.strokes[2].points, vec![(0.0, 0.0), (0.0, 10.0)]);
        // CMYK and the generic operator by its three components.
        assert_eq!(vectors.fills[1].rgb, [255, 0, 0]);
        assert_eq!(vectors.fills[2].rgb, [51, 102, 153]);
    }

    #[test]
    fn curves_start_at_the_transformed_current_point() {
        // After a `c` under a matrix the next curve must leave from where
        // the first one ended on the page, not from its user-space point.
        let vectors = page(b"q 1 0 0 1 50 0 cm 0 0 m 0 10 10 20 20 20 c 30 20 40 10 40 0 c S Q\n0 0 m 10 0 l 20 0 20 10 v 20 20 y S\n");
        let curve = &vectors.strokes[0].points;
        assert_eq!(curve.len(), 1 + 2 * CURVE_STEPS);
        assert_eq!(curve[0], (50.0, 0.0));
        assert!(
            (curve[CURVE_STEPS].0 - 70.0).abs() < 1e-9
                && (curve[CURVE_STEPS].1 - 20.0).abs() < 1e-9
        );
        assert!((curve[2 * CURVE_STEPS].0 - 90.0).abs() < 1e-9);
        for pair in curve.windows(2) {
            assert!(
                (pair[1].0 - pair[0].0).hypot(pair[1].1 - pair[0].1) < 6.0,
                "a jump in the curve: {pair:?}"
            );
        }
        let short = &vectors.strokes[1].points;
        assert_eq!(
            short.len(),
            2 + CURVE_STEPS,
            "`v` adds a curve, `y` without its numbers none"
        );
        assert!(
            (short[1 + CURVE_STEPS].0 - 20.0).abs() < 1e-9
                && (short[1 + CURVE_STEPS].1 - 10.0).abs() < 1e-9
        );
    }

    #[test]
    fn fills_with_holes_follow_the_winding_rules() {
        // A square with a square inside it, turning the same way.
        let same = b"0 0 m 30 0 l 30 30 l 0 30 l h 10 10 m 20 10 l 20 20 l 10 20 l h";
        let both = |operator: &str| {
            let mut content = same.to_vec();
            content.extend(format!(" {operator}\n").bytes());
            area(&page(&content).fills[0])
        };
        assert!(
            (both("f*") - 800.0).abs() < 1e-9,
            "even-odd leaves the inner square out"
        );
        assert!(
            (both("f") - 900.0).abs() < 1e-9,
            "non-zero fills it when it turns the same way"
        );
        // Turning the other way it is a hole under both rules.
        let other = b"0 0 m 30 0 l 30 30 l 0 30 l h 10 10 m 10 20 l 20 20 l 20 10 l h f\n";
        assert!((area(&page(other).fills[0]) - 800.0).abs() < 1e-9);
        // An L shape is filled as it is, not as a fan over its corner.
        let concave = b"0 0 m 30 0 l 30 10 l 10 10 l 10 30 l 0 30 l h f\n";
        assert!((area(&page(concave).fills[0]) - 500.0).abs() < 1e-9);
    }

    #[test]
    fn a_rectangular_clip_cuts_strokes_and_fills() {
        let vectors =
            page(b"q 10 10 20 20 re W n 0 15 m 100 15 l S 0 0 100 100 re f Q 0 50 m 100 50 l S\n");
        assert_eq!(vectors.strokes[0].points, vec![(10.0, 15.0), (30.0, 15.0)]);
        assert!((area(&vectors.fills[0]) - 400.0).abs() < 1e-9);
        assert_eq!(
            vectors.strokes[1].points,
            vec![(0.0, 50.0), (100.0, 50.0)],
            "Q lifts the clip"
        );
    }

    #[test]
    fn pages_are_counted_in_tree_order_and_inherit_their_box() {
        // The second page of the tree has the lower object number.
        let mut writer = PdfWriter::new();
        writer.object(b"<< /Type /Catalog /Pages 2 0 R >>");
        writer.object(b"<< /Type /Pages /Kids [5 0 R 3 0 R] /Count 2 /MediaBox [0 0 300 150] >>");
        writer.object(b"<< /Type /Page /Parent 2 0 R /Contents 4 0 R >>");
        writer.stream("", b"0 0 m 2 2 l S");
        writer.object(b"<< /Type /Pages /Parent 2 0 R /Kids [6 0 R] /Count 1 >>");
        writer.object(
            b"<< /Type /Page /Parent 5 0 R /MediaBox [0 0 50 60] /Contents [7 0 R 8 0 R] >>",
        );
        writer.stream("", b"0 0 m 1 1 l");
        writer.stream("", b"S 5 5 m 6 6 l S");
        let file = writer.finish();
        let first = read_page(&file, 0).unwrap();
        assert_eq!(first.media_max, (50.0, 60.0));
        assert_eq!(
            first.strokes.len(),
            2,
            "the content streams of a page are one stream"
        );
        let second = read_page(&file, 1).unwrap();
        assert_eq!(second.media_max, (300.0, 150.0), "inherited from the tree");
        assert_eq!(second.strokes[0].points, vec![(0.0, 0.0), (2.0, 2.0)]);
        assert_eq!(read_page(&file, 2), Err("pdf page was not found"));
    }

    #[test]
    fn object_streams_and_cross_reference_streams_are_read() {
        // PDF 1.5: the catalog, the tree and the page live in an object
        // stream, the root is named by a cross-reference stream and there is
        // no trailer keyword.
        let packed_objects: [&[u8]; 3] = [
            b"<< /Type /Catalog /Pages 2 0 R >>",
            b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
            b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 80 40] /Contents 4 0 R >>",
        ];
        let mut header = String::new();
        let mut body = Vec::new();
        for (index, object) in packed_objects.iter().enumerate() {
            header.push_str(&(index + 1).to_string());
            header.push(' ');
            header.push_str(&body.len().to_string());
            header.push(' ');
            body.extend_from_slice(object);
            body.push(b' ');
        }
        let mut stream = header.clone().into_bytes();
        stream.extend_from_slice(&body);
        let packed = zlib(&stream);
        let content = zlib(b"1 1 m 9 9 l S");
        let mut file = b"%PDF-1.5\n".to_vec();
        let mut add = |number: usize, entries: String, data: &[u8]| {
            file.extend(
                format!(
                    "{number} 0 obj\n<< {entries} /Length {} >>\nstream\n",
                    data.len()
                )
                .into_bytes(),
            );
            file.extend_from_slice(data);
            file.extend_from_slice(b"\nendstream\nendobj\n");
        };
        add(4, "/Filter /FlateDecode".to_string(), &content);
        add(
            5,
            format!(
                "/Type /ObjStm /N 3 /First {} /Filter /FlateDecode",
                header.len()
            ),
            &packed,
        );
        add(
            6,
            "/Type /XRef /Size 7 /W [1 2 1] /Root 1 0 R".to_string(),
            &[0u8; 28],
        );
        file.extend_from_slice(b"startxref\n0\n%%EOF\n");
        let vectors = read_page(&file, 0).unwrap();
        assert_eq!(vectors.media_max, (80.0, 40.0));
        assert_eq!(vectors.strokes[0].points, vec![(1.0, 1.0), (9.0, 9.0)]);
    }

    #[test]
    fn filters_decode() {
        assert_eq!(ascii_hex(b"48 65 6C6c 6F>"), b"Hello");
        assert_eq!(ascii85(b"<~87cURD]i,\"Ebo80~>"), b"Hello World!");
        assert_eq!(ascii85(b"z~>"), [0, 0, 0, 0]);
        assert_eq!(
            run_length(&[2, b'a', b'b', b'c', 254, b'x', 128], MAX_STREAM_BYTES),
            b"abcxxx"
        );
        // "-----A---B" with the codes of the PDF reference's example.
        let packed = [0x80, 0x0B, 0x60, 0x50, 0x22, 0x0C, 0x0C, 0x85, 0x01];
        assert_eq!(
            lzw(&packed, true, MAX_STREAM_BYTES),
            [45, 45, 45, 45, 45, 65, 45, 45, 45, 66]
        );
        // PNG "up" rows: each row adds the one above.
        let parms: Dict = vec![
            ("Predictor".to_string(), Obj::Num(12.0)),
            ("Columns".to_string(), Obj::Num(3.0)),
        ];
        assert_eq!(
            predict(vec![2, 1, 2, 3, 2, 1, 1, 1], &parms),
            [1, 2, 3, 2, 3, 4]
        );
        // PNG "sub" and the TIFF difference add the byte to the left.
        assert_eq!(predict(vec![1, 5, 1, 1], &parms), [5, 6, 7]);
        let tiff: Dict = vec![
            ("Predictor".to_string(), Obj::Num(2.0)),
            ("Columns".to_string(), Obj::Num(3.0)),
        ];
        assert_eq!(predict(vec![5, 1, 1], &tiff), [5, 6, 7]);
    }

    #[test]
    fn filtered_content_streams_are_decoded_in_order() {
        // ASCII85 over Flate, as a file made for seven-bit transport has it.
        let packed = zlib(b"3 3 m 4 4 l S");
        let mut encoded = Vec::new();
        for chunk in packed.chunks(4) {
            let mut word = [0u8; 4];
            word[..chunk.len()].copy_from_slice(chunk);
            let mut value = u32::from_be_bytes(word);
            let mut digits = [0u8; 5];
            for digit in digits.iter_mut().rev() {
                *digit = (value % 85) as u8 + b'!';
                value /= 85;
            }
            encoded.extend_from_slice(&digits[..chunk.len() + 1]);
        }
        encoded.extend_from_slice(b"~>");
        let mut writer = PdfWriter::new();
        writer.object(b"<< /Type /Catalog /Pages 2 0 R >>");
        writer.object(b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>");
        writer.object(b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 100] /Contents 4 0 R >>");
        writer.stream("/Filter [/ASCII85Decode /FlateDecode]", &encoded);
        let vectors = read_page(&writer.finish(), 0).unwrap();
        assert_eq!(vectors.strokes[0].points, vec![(3.0, 3.0), (4.0, 4.0)]);
    }

    #[test]
    fn forms_and_images_are_placed_by_the_matrix() {
        let file = one_page(
            b"q 1 0 0 1 100 0 cm /F1 Do Q q 40 0 0 20 10 10 cm /I1 Do Q\n\
              q 8 0 0 8 0 0 cm BI /W 2 /H 1 /BPC 8 /CS /RGB ID \xFF\x00\x00\x00\x00\xFF EI Q\n\
              BT /F0 12 Tf (not drawn) Tj [(nor) -20 (this)] TJ ET 0 0 m 1 0 l S\n",
            "/XObject << /F1 5 0 R /I1 6 0 R >>",
            |writer| {
                writer.stream(
                    "/Type /XObject /Subtype /Form /BBox [0 0 10 10] /Matrix [2 0 0 2 0 0]",
                    b"0 0 m 5 5 l S",
                );
                writer.stream(
                    "/Type /XObject /Subtype /Image /Width 1 /Height 2 /BitsPerComponent 8 /ColorSpace /DeviceGray",
                    &[0, 255],
                );
            },
        );
        let vectors = read_page(&file, 0).unwrap();
        // The form: its own matrix first, then the one it is placed under.
        assert_eq!(vectors.strokes[0].points, vec![(100.0, 0.0), (110.0, 10.0)]);
        assert_eq!(vectors.images.len(), 2);
        assert_eq!(
            vectors.images[0].corners,
            [(10.0, 10.0), (50.0, 10.0), (50.0, 30.0), (10.0, 30.0)]
        );
        assert_eq!(
            *vectors.images[0].picture,
            PdfPicture::Rgba {
                width: 1,
                height: 2,
                pixels: vec![0, 0, 0, 255, 255, 255, 255, 255]
            }
        );
        assert_eq!(
            *vectors.images[1].picture,
            PdfPicture::Rgba {
                width: 2,
                height: 1,
                pixels: vec![255, 0, 0, 255, 0, 0, 255, 255]
            }
        );
        assert_eq!(vectors.text_runs, 2, "text is counted, not drawn");
        assert_eq!(
            vectors.strokes.len(),
            2,
            "what follows an inline image and a text is still read"
        );
    }

    #[test]
    fn jpeg_images_stay_encoded_and_unknown_ones_are_counted() {
        let file = one_page(
            b"/J Do /X Do",
            "/XObject << /J 5 0 R /X 6 0 R >>",
            |writer| {
                writer.stream(
                "/Subtype /Image /Width 1 /Height 1 /BitsPerComponent 8 /ColorSpace /DeviceRGB /Filter /DCTDecode",
                &[0xFF, 0xD8, 0xFF, 0xD9],
            );
                writer.stream(
                "/Subtype /Image /Width 1 /Height 1 /BitsPerComponent 8 /ColorSpace /DeviceRGB /Filter /JPXDecode",
                &[0, 0],
            );
            },
        );
        let vectors = read_page(&file, 0).unwrap();
        assert_eq!(vectors.images.len(), 1);
        assert_eq!(
            *vectors.images[0].picture,
            PdfPicture::Encoded(vec![0xFF, 0xD8, 0xFF, 0xD9])
        );
        assert_eq!(vectors.unsupported_images, 1);
    }

    #[test]
    fn an_encrypted_or_pageless_file_is_refused() {
        let mut writer = PdfWriter::new();
        writer.object(b"<< /Type /Catalog /Pages 2 0 R >>");
        writer.object(b"<< /Type /Pages /Kids [] /Count 0 >>");
        let mut file = writer.finish();
        assert_eq!(read_page(&file, 0), Err("pdf page was not found"));
        let at = find(&file, 0, b"/Root").unwrap();
        file.splice(at..at, b"/Encrypt 9 0 R ".iter().copied());
        assert_eq!(read_page(&file, 0), Err("pdf file is encrypted"));
        assert_eq!(read_page(b"not a pdf", 0), Err("pdf file has no page tree"));
    }

    #[test]
    fn cycles_and_deep_nesting_end() {
        // A page tree that names itself, a form that draws itself and a
        // length that refers to itself.
        let file = one_page(
            b"/F Do 0 0 m 1 1 l S",
            "/XObject << /F 5 0 R >>",
            |writer| {
                writer.stream(
                    "/Subtype /Form /Resources << /XObject << /F 5 0 R >> >>",
                    b"/F Do 0 0 m 2 2 l S",
                );
            },
        );
        let vectors = read_page(&file, 0).unwrap();
        assert_eq!(vectors.strokes.len(), MAX_FORM_DEPTH + 1);
        let mut writer = PdfWriter::new();
        writer.object(b"<< /Type /Catalog /Pages 2 0 R >>");
        writer.object(b"<< /Type /Pages /Kids [2 0 R 2 0 R] /Count 1 >>");
        assert_eq!(
            read_page(&writer.finish(), 0),
            Err("pdf page was not found")
        );
        let deep = [b"[".repeat(5000), b"<<".repeat(5000)].concat();
        let file = one_page(&deep, "", |_| {});
        read_page(&file, 0).unwrap();
        let looped = b"%PDF-1.4\n1 0 obj << /Type /Catalog /Pages 2 0 R >> endobj\n2 0 obj << /Kids [3 0 R] >> endobj\n\
            3 0 obj << /Contents 4 0 R >> endobj\n4 0 obj << /Length 4 0 R >> stream\n0 0 m 1 1 l S\nendstream endobj\n";
        assert_eq!(read_page(looped, 0).unwrap().strokes.len(), 1);
    }

    /// Eight forms, each drawing the next one a thousand times and nothing
    /// else, under a page that draws the first a thousand times.
    fn form_bomb() -> Vec<u8> {
        let names: String = (0..8)
            .map(|index| format!("/F{index} {} 0 R ", index + 5))
            .collect();
        let resources = format!("/XObject << {names} >>");
        one_page(&b"/F0 Do ".repeat(1000), &resources, |writer| {
            for index in 0..8 {
                let next = (index + 1).min(7);
                writer.stream(
                    "/Subtype /Form /Filter /FlateDecode",
                    &zlib(&format!("/F{next} Do ").repeat(1000).into_bytes()),
                );
            }
        })
    }

    #[test]
    fn forms_that_only_draw_forms_end_at_the_operator_budget() {
        let file = form_bomb();
        assert!(file.len() < 64 << 10, "a small file: {}", file.len());
        let (vectors, spent) = interpret(&file, 0).unwrap();
        assert!(vectors.truncated);
        assert!(vectors.strokes.is_empty());
        // The budget is what ended it, and each form was inflated once
        // however often it was drawn.
        assert_eq!(spent.operators, MAX_OPERATORS + 1);
        assert_eq!(spent.decoded_streams, 8);
        assert!(spent.bytes <= file.len() + MAX_WORK_BYTES);
    }

    #[test]
    fn content_read_again_and_again_ends_at_the_byte_budget() {
        // A form of a megabyte of white space, drawn three hundred times:
        // nothing to carry out, 300 MiB to read.
        let file = one_page(&b"/F Do ".repeat(300), "/XObject << /F 5 0 R >>", |writer| {
            writer.stream(
                "/Subtype /Form /Filter /FlateDecode",
                &zlib(&vec![b' '; 1 << 20]),
            );
        });
        let (vectors, spent) = interpret(&file, 0).unwrap();
        assert!(vectors.truncated);
        assert!(spent.operators < 300, "{} operators", spent.operators);
        assert_eq!(spent.bytes, file.len() + MAX_WORK_BYTES);
        assert_eq!(spent.decoded_streams, 1);
    }

    #[test]
    fn a_stream_without_its_length_ends_at_the_next_keyword() {
        // Three thousand streams whose length is wrong: each end is looked
        // up in the list of the keywords, which is made once.
        let mut file = b"%PDF-1.4\n1 0 obj << /Type /Catalog /Pages 2 0 R >> endobj\n\
            2 0 obj << /Kids [3 0 R] >> endobj\n3 0 obj << /Contents 4 0 R /MediaBox [0 0 9 9] >> endobj\n"
            .to_vec();
        for number in 4..3004 {
            file.extend(
                format!("{number} 0 obj << /Length 99999999 >> stream\n{number} 0 m 1 1 l S\nendstream endobj\n")
                    .into_bytes(),
            );
        }
        let document = Document::load(&file).unwrap();
        assert_eq!(document.endstreams.len(), 3000);
        assert!(document.endstreams.is_sorted());
        for number in [4u32, 1500, 3003] {
            let Obj::Stream(_, start, end) = document.resolve(&Obj::Ref(number)) else {
                panic!("object {number} is no stream");
            };
            assert_eq!(&file[start..end], format!("{number} 0 m 1 1 l S").as_bytes());
        }
        assert_eq!(document.endstream_from(file.len()), None);
        assert_eq!(read_page(&file, 0).unwrap().strokes[0].points[0], (4.0, 0.0));
    }

    #[test]
    fn a_length_kept_in_another_object_is_read_as_a_number_only() {
        // The length of the content is "object 5", which is an array of a
        // megabyte: it is not parsed, and the keyword ends the stream.
        let mut file = b"%PDF-1.4\n1 0 obj << /Type /Catalog /Pages 2 0 R >> endobj\n\
            2 0 obj << /Kids [3 0 R] >> endobj\n3 0 obj << /Contents 4 0 R >> endobj\n\
            4 0 obj << /Length 5 0 R >> stream\n0 0 m 1 1 l S\nendstream endobj\n5 0 obj ["
            .to_vec();
        file.extend(b"0 ".repeat(1 << 19));
        file.extend(b"] endobj\n");
        let document = Document::load(&file).unwrap();
        let before = document.left.get();
        let Obj::Stream(_, start, end) = document.resolve(&Obj::Ref(4)) else {
            panic!("object 4 is no stream");
        };
        assert_eq!(&file[start..end], b"0 0 m 1 1 l S");
        assert!(before - document.left.get() < 100, "the array was parsed");
    }

    #[test]
    fn an_image_placed_many_times_is_read_once_and_budgeted() {
        // Four megapixels, placed forty times: 640 MiB as separate pictures.
        let side = 2048usize;
        let file = one_page(&b"/I Do ".repeat(40), "/XObject << /I 5 0 R >>", |writer| {
            writer.stream(
                &format!("/Subtype /Image /Width {side} /Height {side} /BitsPerComponent 8 /ColorSpace /DeviceGray /Filter /FlateDecode"),
                &zlib(&vec![7u8; side * side]),
            );
        });
        let vectors = read_page(&file, 0).unwrap();
        let placed: u64 = vectors
            .images
            .iter()
            .map(|image| match &*image.picture {
                PdfPicture::Rgba { width, height, .. } => u64::from(*width) * u64::from(*height),
                PdfPicture::Encoded(_) => 0,
            })
            .sum();
        assert!(placed <= 64 << 20, "{placed} pixels placed");
        assert!(vectors.truncated);
        assert_eq!(vectors.images.len() + vectors.unsupported_images, 40);
        // One picture, shared by its placements.
        assert_eq!(vectors.images.len(), 16);
        assert!(vectors
            .images
            .iter()
            .all(|image| Arc::ptr_eq(&image.picture, &vectors.images[0].picture)));
        let (_, spent) = interpret(&file, 0).unwrap();
        assert_eq!(spent.decoded_streams, 1);
        assert_eq!(spent.pixels, MAX_IMAGE_PIXELS);
    }

    #[test]
    fn inline_images_and_stencils_count_against_the_pixel_budget() {
        // An inline image is a picture of its own each time, and a small
        // one counts as a thousand pixels: 65,536 fit on a page.
        let content = b"BI /W 1 /H 1 /BPC 8 /CS /G ID x EI\n".repeat(70_000);
        let (vectors, spent) = interpret(&one_page(&content, "", |_| {}), 0).unwrap();
        assert_eq!(vectors.images.len(), 65_536);
        assert_eq!(vectors.unsupported_images, 70_000 - 65_536);
        assert!(vectors.truncated);
        assert_eq!(spent.pixels, MAX_IMAGE_PIXELS);
        // A stencil mask is a picture per colour, read once for each.
        let file = one_page(
            b"1 0 0 rg /M Do /M Do 0 0 1 rg /M Do",
            "/XObject << /M 5 0 R >>",
            |writer| {
                writer.stream("/Subtype /Image /Width 8 /Height 1 /ImageMask true", &[0x0F]);
            },
        );
        let (vectors, spent) = interpret(&file, 0).unwrap();
        assert_eq!(spent.decoded_streams, 2);
        assert!(Arc::ptr_eq(&vectors.images[0].picture, &vectors.images[1].picture));
        assert!(!Arc::ptr_eq(&vectors.images[0].picture, &vectors.images[2].picture));
        assert!(!vectors.truncated);
    }

    #[test]
    fn a_jpeg_is_counted_by_its_frame_header() {
        // SOI, an APP0 segment, a baseline frame of 300 by 200, EOI.
        let jpeg = [
            0xFF, 0xD8, 0xFF, 0xE0, 0x00, 0x04, 0x4A, 0x46, 0xFF, 0xC0, 0x00, 0x0B, 0x08, 0x00,
            0xC8, 0x01, 0x2C, 0x01, 0x01, 0x11, 0x00, 0xFF, 0xD9,
        ];
        assert_eq!(jpeg_pixels(&jpeg), Some(60_000));
        assert_eq!(PdfPicture::Encoded(jpeg.to_vec()).pixels(), 60_000);
        // Without a frame it counts as the largest picture that is read.
        assert_eq!(jpeg_pixels(&[0xFF, 0xD8, 0xFF, 0xD9]), None);
        assert_eq!(jpeg_pixels(&[]), None);
        assert_eq!(
            PdfPicture::Encoded(vec![0xFF, 0xD8, 0xFF, 0xD9]).pixels(),
            crate::render::MAX_PIXELS
        );
    }

    #[test]
    fn a_predictor_row_is_sized_by_the_data_not_by_the_dictionary() {
        // A row of four megabytes for a stream of two bytes.
        let huge: Dict = vec![
            ("Predictor".to_string(), Obj::Num(12.0)),
            ("Columns".to_string(), Obj::Num(1e6)),
            ("Colors".to_string(), Obj::Num(4.0)),
        ];
        assert_eq!(predict(vec![2, 9], &huge), [2, 9]);
        // A last row cut short gives the bytes it holds, no padding.
        let parms: Dict = vec![
            ("Predictor".to_string(), Obj::Num(12.0)),
            ("Columns".to_string(), Obj::Num(3.0)),
        ];
        assert_eq!(predict(vec![2, 1, 2, 3, 2, 1], &parms), [1, 2, 3, 2]);
        // The same for the TIFF difference, which has no row tags.
        let tiff: Dict = vec![
            ("Predictor".to_string(), Obj::Num(2.0)),
            ("Columns".to_string(), Obj::Num(1e7)),
        ];
        assert_eq!(predict(vec![5, 1], &tiff), [5, 1]);
    }

    #[test]
    fn a_stream_that_inflates_past_the_budget_is_not_read() {
        // Five streams of 60 MiB of zeros, 60 kB each in the file.
        let bomb = zlib(&vec![b' '; 60 << 20]);
        let mut writer = PdfWriter::new();
        writer.object(b"<< /Type /Catalog /Pages 2 0 R >>");
        writer.object(b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>");
        writer.object(
            b"<< /Type /Page /Parent 2 0 R /Contents 4 0 R /Resources << /XObject << /A 5 0 R /B 6 0 R /C 7 0 R /D 8 0 R /E 9 0 R >> >> >>",
        );
        writer.stream("", b"/A Do /B Do /C Do /D Do /E Do 0 0 m 1 1 l S");
        for _ in 0..5 {
            writer.stream("/Subtype /Form /Filter /FlateDecode", &bomb);
        }
        let file = writer.finish();
        let (vectors, spent) = interpret(&file, 0).unwrap();
        assert!(vectors.truncated);
        assert!(vectors.strokes.is_empty(), "what came after was dropped");
        assert_eq!(spent.bytes, file.len() + MAX_WORK_BYTES);
    }

    #[test]
    fn a_move_counts_against_the_point_budget() {
        let content = b"0 0 m\n".repeat(MAX_POINTS + 1000);
        let (vectors, spent) = interpret(&one_page(&content, "", |_| {}), 0).unwrap();
        assert!(vectors.truncated);
        assert_eq!(spent.points, MAX_POINTS + 1);
    }

    /// The strokes of a content stream.
    fn strokes(stream: &str) -> Vec<Vec<(f64, f64)>> {
        page(stream.as_bytes()).strokes.into_iter().map(|stroke| stroke.points).collect()
    }

    #[test]
    fn a_line_after_a_rectangle_or_a_closed_path_starts_where_that_began() {
        let after_rectangle = strokes("5 5 10 10 re 0 0 l S");
        assert_eq!(after_rectangle.len(), 2);
        assert_eq!(after_rectangle[1], [(5.0, 5.0), (0.0, 0.0)]);
        let after_close = strokes("1 1 m 4 1 l 4 4 l h 0 0 l S");
        assert_eq!(after_close, [vec![(1.0, 1.0), (4.0, 1.0), (4.0, 4.0), (1.0, 1.0)], vec![(1.0, 1.0), (0.0, 0.0)]]);
        // The point of an `m` nothing was drawn from is dropped.
        assert_eq!(strokes("9 9 m 5 5 10 10 re 0 0 l S")[1], [(5.0, 5.0), (0.0, 0.0)]);
    }

    #[test]
    fn a_curve_goes_on_from_the_placed_end_of_the_one_before_it() {
        // Two straight curves in a row under a doubling, moving matrix.
        let drawn = strokes("2 0 0 2 100 0 cm 0 0 m 1 0 2 0 3 0 c 4 0 5 0 6 0 c S");
        let [curve] = &drawn[..] else { panic!("{drawn:?}") };
        assert_eq!((curve[CURVE_STEPS], curve[2 * CURVE_STEPS]), ((106.0, 0.0), (112.0, 0.0)));
        assert!(curve.windows(2).all(|p| p[0].0 < p[1].0), "{curve:?}");
    }

    #[test]
    fn curves_with_one_control_point_left_out_are_read() {
        let full = strokes("0 0 m 0 0 2 4 6 0 c S");
        assert_eq!(strokes("0 0 m 2 4 6 0 v S"), full);
        let full = strokes("0 0 m 2 4 6 0 6 0 c S");
        assert_eq!(strokes("0 0 m 2 4 6 0 y S"), full);
    }
}
