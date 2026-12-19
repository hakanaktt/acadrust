//! One page of a PDF file through the `hayro-interpret` interpreter, for a
//! PDF underlay (the `pdf-underlay` feature).
//!
//! The interpreter reads the file and carries out the page; this module is
//! the device it draws on, which fills the same [`PdfVectors`] the built-in
//! reader ([`pdf_page`](super::pdf_page)) fills:
//!
//! - text is geometry: the outline of each glyph, flattened and
//!   triangulated once and placed where the text matrix puts it, as fills
//!   (render modes 0, 2, 4, 6), as stroked outlines (1, 2, 5, 6) or not at
//!   all (3, 7); modes 4 to 7 add the outlines to the clip path. A Type 3
//!   glyph is the paths and stencils of its procedure;
//! - paths are filled under their rule and stroked with their width, their
//!   dash pattern cut into dashes, in the colour the interpreter converts
//!   to sRGB and with their constant alpha;
//! - clip paths cut what is drawn: a path is triangulated under its rule
//!   and strokes, fills and pictures are clipped to the triangles with the
//!   convex clipper of the insert boundaries ([`clip`](super::clip));
//! - images of every filter the interpreter decodes (JPEG, JPEG 2000,
//!   JBIG2, CCITT, indexed and ICC colours), with their masks and soft
//!   masks as alpha, and stencil masks in their colour;
//! - shadings and tiling patterns paint one colour: the average of the
//!   shading over what it paints, the average ink of a pattern cell at the
//!   share of the cell it covers;
//! - the page is the crop box (inside the media box), turned by `/Rotate`
//!   and scaled by `/UserUnit`, with its lower left corner at the origin:
//!   an unrotated page without a crop box lies where the built-in reader
//!   puts it;
//! - optional content is shown as the default configuration of the file
//!   says: an underlay stores no layer overrides.
//!
//! A soft mask of the graphics state and a blend mode are left out, the
//! group of a transparency group gives its alpha to each thing in it, and
//! annotations are not drawn. Each stand-in is counted in
//! [`PdfVectors::approximations`].
//!
//! # Fonts
//!
//! The 14 standard fonts come from the substitutes the interpreter embeds
//! (about 240 KB: metric-compatible Type 1 fonts under a permissive
//! licence), so a page looks the same on every machine. For a simple font
//! that is neither embedded nor standard the interpreter (0.10) picks one
//! of the 14 itself, by the name and the flags of the font, and asks for
//! that. Only a composite font that is not embedded is asked for by its
//! name: it is looked up by its family in the [`FontLibrary`] of the
//! compile, then among the families with the same advances, and the
//! embedded substitute of its kind stands in when the library holds
//! neither. A font the interpreter cannot load is counted in
//! [`PdfVectors::text_runs`].
//!
//! # Limits
//!
//! The interpreter has a nesting limit of 50 for forms, patterns and Type 3
//! glyphs and no other: it has no budget of operators, of decoded bytes or
//! of time, no limit on the size a stream decodes to, and no way to be told
//! to stop. So a page passes three gates:
//!
//! 1. The built-in reader goes over the page first, under its own limits.
//!    A page it ends at one of them is drawn as it left it and never
//!    reaches the interpreter ([`improve`]).
//! 2. The bytes the interpreter would decode and read are added up
//!    beforehand ([`audit`]) with the interpreter's own parser, so that the
//!    two cannot read a file differently: the content of the page, a form
//!    each time a `Do` names it (the interpreter decodes it also where it
//!    then draws nothing: under hidden optional content and past its
//!    nesting limit), the group of a soft mask each time it is set, a
//!    pattern cell each time it becomes the colour, the largest procedure
//!    of a Type 3 font for each character shown in it. A page over the size
//!    of the file plus [`MAX_WORK_BYTES`] is refused.
//! 3. The device counts what the interpreter asks of it and ends the page
//!    by unwinding when a count runs out: [`MAX_OPERATORS`] calls,
//!    [`MAX_POINTS`] points of strokes and of triangles, [`MAX_EFFORT`]
//!    steps of flattening and clipping, and [`MAX_TIME`] as a last resort.
//!    Pictures are counted as the built-in reader counts them
//!    ([`MAX_IMAGE_PIXELS`] together, each placement at least
//!    [`MIN_PLACEMENT_PIXELS`]); a picture of more pixels than the largest
//!    raster that is read is not decoded, and one is decoded once. A clip
//!    path of more than [`MAX_CLIP_POINTS`] points or [`MAX_CLIP_PIECES`]
//!    triangles clips by the box around it, and rectangles clipped in
//!    rectangles stay one level deep.
//!
//! A page that is refused, that the device ends, that the interpreter does
//! not open or leaves blank is drawn by the built-in reader, whole and
//! without its text; the scene says so. A panic of the interpreter is
//! caught with the unwinding and ends the same way. That is why the module
//! is only built where a panic unwinds: not under `panic = "abort"`, so not
//! for `wasm32-unknown-unknown`.
//!
//! What stays open: a single stream decodes to whatever size its filters
//! give, inside the interpreter and inside the audit (which decodes with
//! the interpreter's decoder). A content stream packed to expand a
//! millionfold is seen by the built-in reader, which stops at 64 MiB and
//! ends the page; but a stream that reader does not open as the
//! interpreter does (a font program, a colour profile, the data of an
//! image whose dictionary states a small size, an object stream or a
//! cross-reference stream read while the file is opened, or any stream of a
//! file whose cross-reference table names other objects than its object
//! headers do) is decoded in full, and can exhaust the memory of the
//! process. The clock is only read when the device is called.

use std::any::Any;
use std::collections::HashMap;
use std::panic::{catch_unwind, resume_unwind, AssertUnwindSafe};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

use hayro_interpret::font::{FallbackFontQuery, FontData, FontQuery, Glyph, GlyphRun};
use hayro_interpret::hayro_syntax::content::ops::TypedInstruction;
use hayro_interpret::hayro_syntax::content::TypedIter;
use hayro_interpret::hayro_syntax::object::{Dict, Name, Object, Stream};
use hayro_interpret::hayro_syntax::page::{Page, Resources, Rotation};
use hayro_interpret::hayro_syntax::{LoadPdfError, Pdf};
use hayro_interpret::kurbo::{Affine, BezPath, PathEl, Point, Rect};
use hayro_interpret::pattern::Pattern;
use hayro_interpret::{
    interpret_page, BlendMode, CacheKey, ClipPath, Context, Device, DrawMode, DrawProps, FillRule,
    Image, ImageData, ImageDrawProps, InterpreterCache, InterpreterSettings, InterpreterWarning,
    LumaData, Paint, RenderContent, SoftMask, StrokeProps,
};

use super::fonts::FontLibrary;
use super::pdf_page::{
    ring_area, triangulate, PdfFill, PdfImage, PdfPicture, PdfStroke, PdfVectors, CURVE_STEPS,
    MAX_IMAGE_PIXELS, MAX_OPERATORS, MAX_POINTS, MAX_WORK_BYTES, MIN_PLACEMENT_PIXELS,
};
use crate::types::{Vector2, Vector3};

/// Most steps of flattening and clipping one page is given: points of
/// curves, and pairs of a triangle or a segment with a piece of a clip
/// path.
const MAX_EFFORT: u64 = 1 << 31;
/// The nesting of forms, patterns and Type 3 glyphs at which the
/// interpreter stops drawing them (its `MAX_NESTED_INTERPRETATION_DEPTH`).
const INTERPRETER_DEPTH: u32 = 50;
/// What drawing a form, a pattern cell or a Type 3 glyph counts as at
/// least, in bytes of [`MAX_WORK_BYTES`].
const MIN_RUN_BYTES: u64 = 64;
/// Longest the interpreter is given for one page: a last resort behind the
/// counts, for work of the interpreter that [`audit`] does not foresee.
const MAX_TIME: std::time::Duration = std::time::Duration::from_secs(30);
/// Most points of a clip path that is cut exactly.
const MAX_CLIP_POINTS: usize = 8192;
/// Most triangles of a clip path that is cut exactly.
const MAX_CLIP_PIECES: usize = 2048;
/// Chords of one curve of a glyph outline.
const GLYPH_CURVE_STEPS: usize = 8;
/// Most dashes one stroked path is cut into; a path that would give more
/// is drawn solid.
const MAX_DASHES: usize = 200_000;
/// Most layers of the paint order of a page that are told apart; what comes
/// after shares the last.
const MAX_LAYERS: u32 = 1 << 16;
/// Samples along each side of the grid a shading is averaged over.
const SHADING_GRID: f64 = 8.0;

type Pt = (f64, f64);

/// What the hayro reader said of a page the built-in reader has read.
pub(crate) struct Improved {
    pub page: Result<PdfVectors, &'static str>,
    /// Why the page is the built-in reader's although that reader did not
    /// end at a limit.
    pub note: Option<&'static str>,
}

/// The page as the interpreter draws it, where that is safe and works, and
/// as the built-in reader read it (`built_in`) where not.
pub(crate) fn improve(
    built_in: Result<PdfVectors, &'static str>,
    bytes: Vec<u8>,
    page_number: usize,
    fonts: &FontLibrary,
) -> Improved {
    // A page that asks for more than the built-in reader allows is not
    // handed to a reader that cannot be stopped as surely.
    if matches!(&built_in, Ok(vectors) if vectors.truncated) {
        return Improved {
            page: built_in,
            note: None,
        };
    }
    match (read_page(bytes, page_number, fonts), built_in) {
        (Ok(vectors), Ok(plain)) if vectors.truncated => Improved {
            // All of the paths without the text rather than a part of both.
            page: Ok(plain),
            note: Some("pdf page ran into the limits of the interpreter"),
        },
        // A stream the interpreter does not decode leaves it a blank page.
        (Ok(vectors), Ok(plain)) if is_blank(&vectors) && !is_blank(&plain) => Improved {
            page: Ok(plain),
            note: Some("pdf interpreter drew nothing of the page"),
        },
        (Ok(vectors), _) => Improved {
            page: Ok(vectors),
            note: None,
        },
        (Err(why), Ok(plain)) => Improved {
            page: Ok(plain),
            note: Some(why),
        },
        (Err(_), Err(why)) => Improved {
            page: Err(why),
            note: None,
        },
    }
}

fn is_blank(vectors: &PdfVectors) -> bool {
    vectors.strokes.is_empty() && vectors.fills.is_empty() && vectors.images.is_empty()
}

/// The page through the interpreter alone. An error is a file or a page it
/// does not open, or a panic of its own.
pub(crate) fn read_page(
    bytes: Vec<u8>,
    page_number: usize,
    fonts: &FontLibrary,
) -> Result<PdfVectors, &'static str> {
    let mut collector = Collector::new();
    let warnings = Arc::new(Warnings::default());
    // The collector is only read again when the interpreter was unwound by
    // `Collector::stop`, which leaves it whole.
    let run = catch_unwind(AssertUnwindSafe(|| {
        interpret(bytes, page_number, fonts, &warnings, &mut collector)
    }));
    match run {
        Ok(Ok(())) => {}
        Ok(Err(why)) => return Err(why),
        Err(payload) if is_stop(payload.as_ref()) => collector.out.truncated = true,
        Err(_) => return Err("pdf interpreter failed on the page"),
    }
    let mut out = collector.out;
    out.text_runs += warnings.fonts.load(Ordering::Relaxed);
    out.unsupported_images += warnings.images.load(Ordering::Relaxed);
    Ok(out)
}

fn is_stop(payload: &(dyn Any + Send)) -> bool {
    payload.is::<Stop>()
}

/// The payload the device unwinds the interpreter with.
struct Stop;

#[derive(Default)]
struct Warnings {
    fonts: AtomicUsize,
    images: AtomicUsize,
}

fn interpret(
    bytes: Vec<u8>,
    page_number: usize,
    fonts: &FontLibrary,
    warnings: &Arc<Warnings>,
    collector: &mut Collector,
) -> Result<(), &'static str> {
    let bytes_len = bytes.len();
    let pdf = Pdf::new(bytes).map_err(|error| match error {
        LoadPdfError::Decryption(_) => "pdf file is encrypted",
        LoadPdfError::Invalid => "pdf file could not be read",
    })?;
    let page = pdf
        .pages()
        .get(page_number)
        .ok_or("pdf page was not found")?;
    let crop = page.intersected_crop_box();
    // The size the interpreter takes for a box without an area.
    let (width, height) = page.base_dimensions();
    let (width, height) = (f64::from(width), f64::from(height));
    let unit = page
        .raw()
        .get::<f32>(b"UserUnit")
        .map(f64::from)
        .filter(|unit| unit.is_finite() && *unit > 0.0)
        .unwrap_or(1.0);
    // `/Rotate` turns the page clockwise; the turned box has its lower left
    // corner at the origin.
    let (turn, shown) = match page.rotation() {
        Rotation::None => (Affine::IDENTITY, (width, height)),
        Rotation::Horizontal => (
            Affine::new([0.0, -1.0, 1.0, 0.0, 0.0, width]),
            (height, width),
        ),
        Rotation::Flipped => (
            Affine::new([-1.0, 0.0, 0.0, -1.0, width, height]),
            (width, height),
        ),
        Rotation::FlippedHorizontal => (
            Affine::new([0.0, 1.0, -1.0, 0.0, height, 0.0]),
            (height, width),
        ),
    };
    let initial = Affine::scale(unit) * turn * Affine::translate((-crop.x0, -crop.y0));
    let shown = (shown.0 * unit, shown.1 * unit);
    collector.out.media_max = shown;
    collector.page = [0.0, 0.0, shown.0, shown.1];
    collector
        .clips
        .push(Region::rectangle(collector.page, None));

    let library = fonts.clone();
    let sink = Arc::clone(warnings);
    let settings = InterpreterSettings {
        font_resolver: Arc::new(move |query| resolve_font(&library, query)),
        warning_sink: Arc::new(move |warning| match warning {
            InterpreterWarning::UnsupportedFont => {
                sink.fonts.fetch_add(1, Ordering::Relaxed);
            }
            InterpreterWarning::ImageDecodeFailure => {
                sink.images.fetch_add(1, Ordering::Relaxed);
            }
            _ => {}
        }),
        // AutoCAD shows the page, not the comments and form fields on it.
        render_content: RenderContent::PAGE,
        ..InterpreterSettings::default()
    };
    if !audit(page, bytes_len) {
        return Err("pdf page asks for more work than the interpreter is given");
    }
    let cache = InterpreterCache::new();
    let mut context = Context::new(
        initial,
        Rect::new(0.0, 0.0, shown.0, shown.1),
        &cache,
        pdf.xref(),
        settings,
    );
    interpret_page(page, &mut context, collector);
    Ok(())
}

// ───────────────────────────── the work of a page ─────────────────────────────

/// Whether the interpreter decodes and reads no more than the size of the
/// file plus [`MAX_WORK_BYTES`] for `page`.
///
/// The interpreter decodes the stream of a form each time a `Do` names it
/// (also where it then does not draw it: under hidden optional content and
/// at its nesting limit), the group of a soft mask each time a `gs` sets
/// it, a pattern cell and the procedure of a Type 3 glyph each time they
/// are drawn, and it reads what it draws. None of that passes the device,
/// so it is added up here beforehand, with the interpreter's own parser:
/// the two cannot read a file differently.
fn audit(page: &Page<'_>, file_len: usize) -> bool {
    let mut audit = Audit {
        left: (file_len as u64).saturating_add(MAX_WORK_BYTES as u64),
        reading: (file_len as u64).saturating_add(MAX_WORK_BYTES as u64),
        forms: HashMap::new(),
        fonts: HashMap::new(),
        lengths: HashMap::new(),
    };
    let Some(content) = page.page_stream() else {
        return true;
    };
    let cost = (content.len() as u64).saturating_add(audit.content(content, page.resources(), 0));
    cost <= audit.left && audit.reading > 0
}

struct Audit {
    /// The bytes the interpreter may decode and read.
    left: u64,
    /// The bytes the audit itself may still read; at 0 the page is refused.
    reading: u64,
    /// What one `Do` of a form costs, by the form, the resources it
    /// inherits and its nesting.
    forms: HashMap<(u128, u128, u32), u64>,
    /// What one glyph of a Type 3 font costs at most, by font and nesting.
    fonts: HashMap<(u128, u32), u64>,
    /// The decoded length of a stream that is only decoded.
    lengths: HashMap<u128, u64>,
}

impl Audit {
    /// The decoded stream, if the audit may still read that much.
    fn decoded<'s>(&mut self, stream: &Stream<'s>) -> Option<std::borrow::Cow<'s, [u8]>> {
        if self.reading == 0 {
            return None;
        }
        let decoded = stream.decoded_data().ok()?;
        self.reading = self.reading.saturating_sub((decoded.len() as u64).max(MIN_RUN_BYTES));
        Some(decoded)
    }

    fn length(&mut self, stream: &Stream<'_>) -> u64 {
        let key = stream.cache_key();
        if let Some(known) = self.lengths.get(&key) {
            return *known;
        }
        let length = self.decoded(stream).map_or(MIN_RUN_BYTES, |data| (data.len() as u64).max(MIN_RUN_BYTES));
        self.lengths.insert(key, length);
        length
    }

    /// What the operators of `content` cost beyond reading it, at nesting
    /// `depth`.
    fn content(&mut self, content: &[u8], resources: &Resources<'_>, depth: u32) -> u64 {
        let mut total = 0u64;
        // What a glyph of the current font costs, when it is a Type 3 font.
        let mut glyph = 0u64;
        let mut ops = TypedIter::new(content);
        while let Some(op) = ops.next() {
            if self.reading == 0 || total > self.left {
                return u64::MAX;
            }
            let added = match op {
                TypedInstruction::XObject(x) => resources
                    .get_x_object(x.0)
                    .filter(|stream| {
                        stream.dict().get::<Name<'_>>(b"Subtype").is_some_and(|kind| kind.as_ref() == b"Form")
                    })
                    .map_or(0, |stream| self.form(&stream, resources, depth)),
                TypedInstruction::SetGraphicsState(gs) => resources
                    .get_ext_g_state(gs.0)
                    .and_then(|state| state.get::<Dict<'_>>(b"SMask"))
                    .and_then(|mask| mask.get::<Stream<'_>>(b"G"))
                    .map_or(0, |group| self.length(&group)),
                TypedInstruction::NonStrokeColorNamed(n) => self.pattern(n.1, resources, depth),
                TypedInstruction::StrokeColorNamed(n) => self.pattern(n.1, resources, depth),
                TypedInstruction::TextFont(t) => {
                    glyph = resources.get_font(t.0).map_or(0, |font| self.font(&font, resources, depth));
                    0
                }
                TypedInstruction::ShowText(s) => glyph.saturating_mul(s.0.as_bytes().len() as u64),
                TypedInstruction::NextLineAndShowText(s) => glyph.saturating_mul(s.0.as_bytes().len() as u64),
                TypedInstruction::ShowTextWithParameters(s) => glyph.saturating_mul(s.2.as_bytes().len() as u64),
                TypedInstruction::ShowTexts(s) => {
                    let codes: usize = s.0.iter::<Object<'_>>().map(|part| match part {
                        Object::String(text) => text.as_bytes().len(),
                        _ => 0,
                    }).sum();
                    glyph.saturating_mul(codes as u64)
                }
                _ => 0,
            };
            total = total.saturating_add(added);
        }
        total
    }

    /// One `Do` of a form: decoded each time, read when it is drawn.
    fn form<'a>(&mut self, stream: &Stream<'a>, inherited: &Resources<'a>, depth: u32) -> u64 {
        let own = stream.dict().get::<Dict<'a>>(b"Resources").map(Resources::new);
        let key = (
            stream.cache_key(),
            if own.is_some() { 0 } else { inherited.cache_key() },
            depth,
        );
        if let Some(known) = self.forms.get(&key) {
            return *known;
        }
        let Some(decoded) = self.decoded(stream) else {
            return if self.reading == 0 { u64::MAX } else { MIN_RUN_BYTES };
        };
        let mut cost = (decoded.len() as u64).max(MIN_RUN_BYTES);
        if depth < INTERPRETER_DEPTH {
            let inside = self.content(&decoded, own.as_ref().unwrap_or(inherited), depth + 1);
            cost = cost.saturating_add(decoded.len() as u64).saturating_add(inside);
        }
        self.forms.insert(key, cost);
        cost
    }

    /// Setting a tiling pattern as the colour: its cell is drawn once to
    /// find the colour that stands in for it.
    fn pattern<'a>(&mut self, name: Option<&Name<'_>>, resources: &Resources<'a>, depth: u32) -> u64 {
        let Some(Object::Stream(cell)) = name.and_then(|name| resources.get_pattern(name)) else {
            return 0;
        };
        if depth >= INTERPRETER_DEPTH {
            return 0;
        }
        let Some(decoded) = self.decoded(&cell) else {
            return if self.reading == 0 { u64::MAX } else { MIN_RUN_BYTES };
        };
        let own = Resources::new(cell.dict().get::<Dict<'a>>(b"Resources").unwrap_or_default());
        (2 * decoded.len() as u64)
            .max(MIN_RUN_BYTES)
            .saturating_add(self.content(&decoded, &own, depth + 1))
    }

    /// The most one glyph of `font` costs: nothing unless it is a Type 3
    /// font, whose glyphs are content streams.
    fn font<'a>(&mut self, font: &Dict<'a>, inherited: &Resources<'a>, depth: u32) -> u64 {
        if font.get::<Name<'_>>(b"Subtype").is_none_or(|kind| kind.as_ref() != b"Type3") {
            return 0;
        }
        let key = (font.cache_key() ^ inherited.cache_key().rotate_left(1), depth);
        if let Some(known) = self.fonts.get(&key) {
            return *known;
        }
        let shared = font.get::<Dict<'a>>(b"Resources").map(Resources::new);
        let procedures = font.get::<Dict<'a>>(b"CharProcs").unwrap_or_default();
        let mut worst = MIN_RUN_BYTES;
        if depth < INTERPRETER_DEPTH {
            for name in procedures.keys() {
                let Some(procedure) = procedures.get::<Stream<'a>>(&name) else {
                    continue;
                };
                let Some(decoded) = self.decoded(&procedure) else {
                    worst = if self.reading == 0 { u64::MAX } else { worst };
                    continue;
                };
                let own = procedure.dict().get::<Dict<'a>>(b"Resources").map(Resources::new);
                let resources = own.as_ref().or(shared.as_ref()).unwrap_or(inherited);
                let cost = (2 * decoded.len() as u64)
                    .max(MIN_RUN_BYTES)
                    .saturating_add(self.content(&decoded, resources, depth + 1));
                worst = worst.max(cost);
            }
        }
        self.fonts.insert(key, worst);
        worst
    }
}

// ───────────────────────────── fonts ─────────────────────────────

/// The font data for a font the file does not embed.
fn resolve_font(library: &FontLibrary, query: &FontQuery) -> Option<(FontData, u32)> {
    match query {
        // The embedded substitutes have the advances of the standard fonts
        // and the glyph names their encodings ask for.
        FontQuery::Standard(standard) => Some(standard.get_font_data()),
        FontQuery::Fallback(wanted) => library_face(library, wanted)
            .or_else(|| Some(wanted.pick_standard_font().get_font_data())),
    }
}

fn library_face(library: &FontLibrary, wanted: &FallbackFontQuery) -> Option<(FontData, u32)> {
    let names: Vec<String> = [
        &wanted.font_family,
        &wanted.font_name,
        &wanted.post_script_name,
    ]
    .into_iter()
    .flatten()
    .flat_map(|name| family_candidates(name))
    .collect();
    let (bold, italic) = (
        wanted.is_bold || wanted.font_weight >= 600,
        wanted.is_italic,
    );
    let face = names
        .iter()
        .find_map(|name| library.family_face(name, bold, italic))
        .or_else(|| {
            names
                .iter()
                .find_map(|name| library.alike_face(name, bold, italic))
        })?;
    let bytes = library.bytes(&face.file)?;
    if !super::fonts::is_sfnt(&bytes) {
        return None;
    }
    let data: FontData = Arc::new(bytes);
    Some((data, face.index))
}

/// The family names a font name of a PDF may stand for: `Arial-BoldMT` is
/// `arial`, `TimesNewRomanPS-ItalicMT` is `times new roman`.
fn family_candidates(name: &str) -> Vec<String> {
    let base = name.split(['-', ',']).next().unwrap_or(name).trim();
    let mut stems = vec![base.to_string()];
    for suffix in ["PSMT", "MT", "PS"] {
        if let Some(stem) = base.strip_suffix(suffix) {
            if !stem.is_empty() {
                stems.push(stem.to_string());
            }
        }
    }
    let mut out = Vec::new();
    for stem in stems {
        // `TimesNewRoman` as `Times New Roman`.
        let mut spaced = String::new();
        let mut previous_lower = false;
        for ch in stem.chars() {
            if ch.is_uppercase() && previous_lower {
                spaced.push(' ');
            }
            previous_lower = ch.is_lowercase();
            spaced.push(ch);
        }
        for candidate in [stem, spaced] {
            let candidate = candidate.to_lowercase();
            if !candidate.is_empty() && !out.contains(&candidate) {
                out.push(candidate);
            }
        }
    }
    out
}

// ───────────────────────────── clip regions ─────────────────────────────

/// One level of the clip stack: convex pieces, counter-clockwise, whose
/// union is the area that shows.
struct Region {
    /// The box around the pieces: `[min x, min y, max x, max y]`.
    bounds: [f64; 4],
    pieces: Vec<Vec<Vector2>>,
    /// The region is its box.
    rectangle: bool,
    /// The level below that still has to be applied: a rectangle pushed on
    /// a rectangle holds their intersection and skips the one below.
    below: Option<usize>,
}

impl Region {
    fn rectangle(bounds: [f64; 4], below: Option<usize>) -> Self {
        let empty = !(bounds[2] > bounds[0] && bounds[3] > bounds[1]);
        Region {
            bounds,
            pieces: if empty {
                Vec::new()
            } else {
                vec![super::clip::rectangle(
                    Vector2::new(bounds[0], bounds[1]),
                    Vector2::new(bounds[2], bounds[3]),
                )]
            },
            rectangle: true,
            below,
        }
    }

    /// Whether everything inside `bounds` shows.
    fn holds(&self, bounds: [f64; 4]) -> bool {
        self.rectangle
            && !self.pieces.is_empty()
            && bounds[0] >= self.bounds[0]
            && bounds[1] >= self.bounds[1]
            && bounds[2] <= self.bounds[2]
            && bounds[3] <= self.bounds[3]
    }
}

fn bounds_of(points: impl IntoIterator<Item = Pt>) -> [f64; 4] {
    let mut bounds = [f64::MAX, f64::MAX, f64::MIN, f64::MIN];
    for (x, y) in points {
        bounds = [
            bounds[0].min(x),
            bounds[1].min(y),
            bounds[2].max(x),
            bounds[3].max(y),
        ];
    }
    bounds
}

fn overlap(a: [f64; 4], b: [f64; 4]) -> bool {
    a[2] >= b[0] && a[0] <= b[2] && a[3] >= b[1] && a[1] <= b[3]
}

fn intersect(a: [f64; 4], b: [f64; 4]) -> [f64; 4] {
    [
        a[0].max(b[0]),
        a[1].max(b[1]),
        a[2].min(b[2]),
        a[3].min(b[3]),
    ]
}

/// The corners of `ring` when it is a rectangle along the axes.
fn as_rectangle(ring: &[Pt]) -> Option<[f64; 4]> {
    if ring.len() != 4 {
        return None;
    }
    let bounds = bounds_of(ring.iter().copied());
    let on_corner = |point: &Pt| {
        ((point.0 - bounds[0]).abs() < 1e-9 || (point.0 - bounds[2]).abs() < 1e-9)
            && ((point.1 - bounds[1]).abs() < 1e-9 || (point.1 - bounds[3]).abs() < 1e-9)
    };
    let area = (bounds[2] - bounds[0]) * (bounds[3] - bounds[1]);
    (ring.iter().all(on_corner) && (ring_area(ring).abs() - area).abs() <= 1e-9 * area.max(1.0))
        .then_some(bounds)
}

// ───────────────────────────── paths ─────────────────────────────

struct Subpath {
    points: Vec<Pt>,
    closed: bool,
}

/// The subpaths of `path` with each curve as `steps` chords. A subpath
/// with a coordinate that is not a number is left out.
fn flatten(path: &BezPath, steps: usize) -> Vec<Subpath> {
    let mut out: Vec<Subpath> = Vec::new();
    let mut start = (0.0, 0.0);
    let mut open = false;
    let pt = |point: Point| (point.x, point.y);
    for element in path.elements() {
        if !open && !matches!(element, PathEl::MoveTo(_)) {
            // A segment after a close starts where the closed subpath did.
            out.push(Subpath {
                points: vec![start],
                closed: false,
            });
            open = true;
        }
        match *element {
            PathEl::MoveTo(point) => {
                start = pt(point);
                out.push(Subpath {
                    points: vec![start],
                    closed: false,
                });
                open = true;
            }
            PathEl::LineTo(point) => {
                if let Some(sub) = out.last_mut() {
                    sub.points.push(pt(point));
                }
            }
            PathEl::QuadTo(control, end) => {
                if let Some(sub) = out.last_mut() {
                    let from = sub.points.last().copied().unwrap_or(start);
                    for step in 1..=steps {
                        let t = step as f64 / steps as f64;
                        let u = 1.0 - t;
                        sub.points.push((
                            u * u * from.0 + 2.0 * u * t * control.x + t * t * end.x,
                            u * u * from.1 + 2.0 * u * t * control.y + t * t * end.y,
                        ));
                    }
                }
            }
            PathEl::CurveTo(first, second, end) => {
                if let Some(sub) = out.last_mut() {
                    let from = sub.points.last().copied().unwrap_or(start);
                    for step in 1..=steps {
                        let t = step as f64 / steps as f64;
                        let u = 1.0 - t;
                        let weights = [u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t];
                        sub.points.push((
                            weights[0] * from.0
                                + weights[1] * first.x
                                + weights[2] * second.x
                                + weights[3] * end.x,
                            weights[0] * from.1
                                + weights[1] * first.y
                                + weights[2] * second.y
                                + weights[3] * end.y,
                        ));
                    }
                }
            }
            PathEl::ClosePath => {
                if let Some(sub) = out.last_mut() {
                    sub.closed = true;
                }
                open = false;
            }
        }
    }
    out.retain(|sub| {
        sub.points
            .iter()
            .all(|point| point.0.is_finite() && point.1.is_finite())
    });
    out
}

/// The rings of flattened subpaths that enclose an area.
fn rings(subpaths: &[Subpath], transform: Affine) -> Vec<Vec<Pt>> {
    subpaths
        .iter()
        .filter_map(|sub| {
            let mut ring: Vec<Pt> = sub
                .points
                .iter()
                .map(|point| apply(transform, *point))
                .collect();
            ring.dedup();
            if ring.len() > 1 && ring.first() == ring.last() {
                ring.pop();
            }
            let sound = ring
                .iter()
                .all(|point| point.0.is_finite() && point.1.is_finite());
            (sound && ring.len() >= 3 && ring_area(&ring).abs() > 1e-12).then_some(ring)
        })
        .collect()
}

fn apply(transform: Affine, point: Pt) -> Pt {
    let moved = transform * Point::new(point.0, point.1);
    (moved.x, moved.y)
}

/// The factor a length has under `transform`: the root of its area factor.
fn scale_of(transform: Affine) -> f64 {
    let scale = transform.determinant().abs().sqrt();
    if scale.is_finite() {
        scale
    } else {
        0.0
    }
}

/// `points` cut into the dashes of `pattern` (lengths of dashes and gaps in
/// turn), which starts `offset` into the pattern. `None` when the pattern
/// has no length or gives more than [`MAX_DASHES`] dashes.
fn dashes(points: &[Pt], pattern: &[f64], offset: f64) -> Option<Vec<Vec<Pt>>> {
    let period: f64 = pattern.iter().sum();
    let length: f64 = points
        .windows(2)
        .map(|pair| (pair[1].0 - pair[0].0).hypot(pair[1].1 - pair[0].1))
        .sum();
    if !(period.is_finite() && period > 1e-9 && length.is_finite())
        || pattern.iter().any(|part| part.is_nan() || *part < 0.0)
        || length / period * pattern.len() as f64 > MAX_DASHES as f64
    {
        return None;
    }
    // An odd pattern is run twice, so that dashes and gaps take turns.
    let pattern: Vec<f64> = if pattern.len() % 2 == 1 {
        pattern.iter().chain(pattern).copied().collect()
    } else {
        pattern.to_vec()
    };
    let period: f64 = pattern.iter().sum();
    let mut index = 0;
    let mut left = pattern[0];
    let mut skip = if offset.is_finite() {
        offset.rem_euclid(period)
    } else {
        0.0
    };
    while skip > 0.0 {
        if skip >= left {
            skip -= left;
            index = (index + 1) % pattern.len();
            left = pattern[index];
        } else {
            left -= skip;
            skip = 0.0;
        }
    }
    let mut out: Vec<Vec<Pt>> = Vec::new();
    let mut current: Vec<Pt> = Vec::new();
    for pair in points.windows(2) {
        let (from, to) = (pair[0], pair[1]);
        let span = (to.0 - from.0).hypot(to.1 - from.1);
        if span <= 0.0 {
            continue;
        }
        let at = |along: f64| {
            let t = along / span;
            (from.0 + (to.0 - from.0) * t, from.1 + (to.1 - from.1) * t)
        };
        let mut done = 0.0;
        while done < span {
            let step = left.min(span - done);
            let drawn = index % 2 == 0;
            if drawn && current.is_empty() {
                current.push(at(done));
            }
            done += step;
            left -= step;
            if drawn {
                current.push(at(done));
            }
            if left <= 1e-12 {
                if drawn && current.len() >= 2 {
                    out.push(std::mem::take(&mut current));
                }
                current.clear();
                index = (index + 1) % pattern.len();
                left = pattern[index];
                if out.len() > MAX_DASHES {
                    return None;
                }
            }
        }
    }
    if current.len() >= 2 {
        out.push(current);
    }
    Some(out)
}

// ───────────────────────────── the device ─────────────────────────────

/// The outline of a glyph in the units of its font.
struct GlyphShape {
    rings: Vec<Vec<Pt>>,
    triangles: Vec<Pt>,
}

struct Collector {
    out: PdfVectors,
    /// The page: `[0, 0, width, height]`.
    page: [f64; 4],
    clips: Vec<Region>,
    /// The alpha of each open transparency group.
    groups: Vec<f32>,
    calls: usize,
    points: usize,
    effort: u64,
    pixels: u64,
    glyphs: HashMap<u128, Arc<GlyphShape>>,
    pictures: HashMap<u128, Option<Arc<PdfPicture>>>,
    /// The stand-in colour and alpha of each pattern met.
    patterns: HashMap<u128, Option<([u8; 3], f32)>>,
    /// The layer of the paint order what comes next lies in, the kind of
    /// what came last and whether that was opaque.
    layer: u32,
    last: Option<Kind>,
    last_opaque: bool,
    started: std::time::Instant,
}

/// The kinds of primitives in the order one rank of a scene paints its own.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Kind {
    Picture,
    Fill,
    Stroke,
}

impl Collector {
    fn new() -> Self {
        Collector {
            out: PdfVectors {
                media_min: (0.0, 0.0),
                media_max: (0.0, 0.0),
                strokes: Vec::new(),
                fills: Vec::new(),
                images: Vec::new(),
                text_runs: 0,
                unsupported_images: 0,
                approximations: 0,
                truncated: false,
            },
            page: [0.0; 4],
            clips: Vec::new(),
            groups: Vec::new(),
            calls: 0,
            points: 0,
            effort: 0,
            pixels: 0,
            glyphs: HashMap::new(),
            pictures: HashMap::new(),
            patterns: HashMap::new(),
            layer: 0,
            last: None,
            last_opaque: false,
            started: std::time::Instant::now(),
        }
    }

    /// The layer a primitive of `kind` painted now lies in: a new one when
    /// its kind would put it under what was painted before it in the same
    /// rank of a scene. A rank paints its pictures, then its fills, then
    /// its strokes, and tells what blends from what is opaque rather than
    /// what came first: so what blends (a picture may) has a layer of its
    /// own, as has what is painted right after it.
    fn layer(&mut self, kind: Kind, opacity: f32) -> u32 {
        let opaque = opacity >= 1.0;
        let above = self.last.is_some_and(|last| kind < last || !opaque || !self.last_opaque);
        if above && self.layer < MAX_LAYERS {
            self.layer += 1;
        }
        self.last = Some(kind);
        self.last_opaque = opaque;
        self.layer
    }

    /// Ends the page: unwinds the interpreter up to [`read_page`]. The hook
    /// of the process is not called, nothing is printed.
    fn stop(&mut self) -> ! {
        self.out.truncated = true;
        resume_unwind(Box::new(Stop))
    }

    /// One call of the device.
    fn tick(&mut self) {
        self.calls += 1;
        if self.calls > MAX_OPERATORS {
            self.stop();
        }
        // The clock is read every 4096 calls.
        if self.calls.is_multiple_of(4096) && self.started.elapsed() > MAX_TIME {
            self.stop();
        }
    }

    fn spend_effort(&mut self, steps: usize) {
        self.effort = self.effort.saturating_add(steps as u64);
        if self.effort > MAX_EFFORT {
            self.stop();
        }
    }

    fn spend_points(&mut self, points: usize) {
        self.points = self.points.saturating_add(points);
        if self.points > MAX_POINTS {
            self.stop();
        }
    }

    fn flat(&mut self, path: &BezPath, steps: usize) -> Vec<Subpath> {
        // What the curves of the path will take, before they take it.
        self.spend_effort(path.elements().len().saturating_mul(steps));
        flatten(path, steps)
    }

    fn opacity(&self) -> f32 {
        self.groups.iter().product::<f32>().clamp(0.0, 1.0)
    }

    /// The clip levels that apply, from the innermost.
    fn levels(&self) -> Vec<usize> {
        let mut out = Vec::new();
        let mut next = self.clips.len().checked_sub(1);
        while let Some(index) = next {
            out.push(index);
            next = self.clips[index].below;
        }
        out
    }

    /// `triangles` cut to every clip level.
    fn clip_triangles(&mut self, mut triangles: Vec<Pt>) -> Vec<Pt> {
        for level in self.levels() {
            if triangles.is_empty() {
                break;
            }
            let all = bounds_of(triangles.iter().copied());
            if self.clips[level].holds(all) {
                continue;
            }
            if !overlap(all, self.clips[level].bounds) {
                return Vec::new();
            }
            let count = triangles.len() / 3;
            self.spend_effort(count.saturating_mul(self.clips[level].pieces.len()));
            let region = &self.clips[level];
            let mut cut = Vec::new();
            for triangle in triangles.as_chunks::<3>().0 {
                let bounds = bounds_of(triangle.iter().copied());
                if !overlap(bounds, region.bounds) {
                    continue;
                }
                let subject = triangle.map(|point| Vector3::new(point.0, point.1, 0.0));
                for piece in &region.pieces {
                    let part = super::clip::clip_polygon(&subject, piece);
                    for index in 1..part.len().saturating_sub(1) {
                        for corner in [part[0], part[index], part[index + 1]] {
                            cut.push((corner.x, corner.y));
                        }
                    }
                }
            }
            // A cut may multiply the triangles: they count before the next.
            if self.points.saturating_add(cut.len()) > MAX_POINTS {
                self.stop();
            }
            triangles = cut;
        }
        triangles
    }

    /// `line` cut to every clip level.
    fn clip_line(&mut self, line: Vec<Pt>) -> Vec<Vec<Pt>> {
        let mut lines = vec![line];
        for level in self.levels() {
            let mut cut = Vec::new();
            for line in lines {
                let all = bounds_of(line.iter().copied());
                if self.clips[level].holds(all) {
                    cut.push(line);
                    continue;
                }
                if !overlap(all, self.clips[level].bounds) {
                    continue;
                }
                self.spend_effort(line.len().saturating_mul(self.clips[level].pieces.len()));
                cut.extend(line_inside(&line, &self.clips[level]));
            }
            lines = cut;
        }
        lines
    }

    fn fill(&mut self, rings: &[Vec<Pt>], rule: FillRule, rgb: [u8; 3], opacity: f32) {
        if rings.is_empty() {
            return;
        }
        self.spend_effort(rings.iter().map(Vec::len).sum());
        let triangles = triangulate(rings, rule == FillRule::EvenOdd);
        self.push_fill(triangles, rgb, opacity);
    }

    fn push_fill(&mut self, triangles: Vec<Pt>, rgb: [u8; 3], opacity: f32) {
        let triangles = self.clip_triangles(triangles);
        if triangles.len() < 3 {
            return;
        }
        self.spend_points(triangles.len());
        let layer = self.layer(Kind::Fill, opacity);
        self.out.fills.push(PdfFill {
            triangles,
            rgb,
            opacity,
            layer,
        });
    }

    /// Strokes subpaths given in the space `transform` maps to the page.
    fn stroke(
        &mut self,
        subpaths: &[Subpath],
        transform: Affine,
        stroke: &StrokeProps,
        rgb: [u8; 3],
        opacity: f32,
    ) {
        let width = f64::from(stroke.line_width) * scale_of(transform);
        let width = if width.is_finite() {
            width.max(0.0)
        } else {
            0.0
        };
        let pattern: Vec<f64> = stroke
            .dash_array
            .iter()
            .map(|part| f64::from(*part))
            .collect();
        for sub in subpaths {
            let mut points = sub.points.clone();
            if sub.closed && points.first() != points.last() {
                points.extend(points.first().copied());
            }
            if points.len() < 2 {
                continue;
            }
            // Dashes are measured before the matrix, as they are set.
            let lines = if pattern.is_empty() {
                vec![points]
            } else {
                match dashes(&points, &pattern, f64::from(stroke.dash_offset)) {
                    Some(lines) => lines,
                    None => {
                        self.out.approximations += 1;
                        vec![points]
                    }
                }
            };
            self.spend_effort(lines.iter().map(Vec::len).sum());
            for line in lines {
                let line: Vec<Pt> = line
                    .into_iter()
                    .map(|point| apply(transform, point))
                    .collect();
                if !line
                    .iter()
                    .all(|point| point.0.is_finite() && point.1.is_finite())
                {
                    continue;
                }
                for points in self.clip_line(line) {
                    self.spend_points(points.len());
                    let layer = self.layer(Kind::Stroke, opacity);
                    self.out.strokes.push(PdfStroke {
                        points,
                        rgb,
                        width,
                        opacity,
                        layer,
                    });
                }
            }
        }
    }

    /// The colour and alpha `paint` gives what it paints inside `bounds` of
    /// the page; `None` when it paints nothing.
    fn paint(&mut self, paint: &Paint<'_>, bounds: [f64; 4]) -> Option<([u8; 3], f32)> {
        let group = self.opacity();
        let (rgb, alpha) = match paint {
            Paint::Color(color) => {
                let [r, g, b, a] = color.to_rgba().to_rgba8();
                ([r, g, b], f32::from(a) / 255.0)
            }
            Paint::Pattern(pattern) => {
                self.out.approximations += 1;
                let key = pattern.cache_key();
                match self.patterns.get(&key) {
                    Some(known) => (*known)?,
                    None => {
                        let found = self.stand_in(pattern, bounds);
                        self.patterns.insert(key, found);
                        found?
                    }
                }
            }
        };
        let alpha = (alpha * group).clamp(0.0, 1.0);
        (alpha > 0.0).then_some((rgb, alpha))
    }

    /// One colour for a pattern.
    fn stand_in(&mut self, pattern: &Pattern<'_>, bounds: [f64; 4]) -> Option<([u8; 3], f32)> {
        match pattern {
            Pattern::Shading(shading) => {
                let bounds = intersect(bounds, self.page);
                let (width, height) = (bounds[2] - bounds[0], bounds[3] - bounds[1]);
                if !(width > 0.0 && height > 0.0) {
                    return None;
                }
                let scale = (SHADING_GRID / width.max(height)) as f32;
                if !(scale.is_finite() && scale > 0.0) {
                    return None;
                }
                self.spend_effort(4096);
                // Straight colours, weighted by their alpha.
                let mut sum = [0.0f64; 4];
                let mut samples = 0usize;
                shading.encode().sample_texture(
                    Rect::new(bounds[0], bounds[1], bounds[2], bounds[3]),
                    scale,
                    |sample| {
                        let alpha = f64::from(sample[3]);
                        sum[0] += f64::from(sample[0]) * alpha;
                        sum[1] += f64::from(sample[1]) * alpha;
                        sum[2] += f64::from(sample[2]) * alpha;
                        sum[3] += alpha;
                        samples += 1;
                    },
                );
                average(sum, samples as f64)
            }
            Pattern::Tiling(tiling) => {
                let cell = (f64::from(tiling.x_step) * f64::from(tiling.y_step)).abs();
                let opacity = tiling.opacity;
                let mut probe = Probe {
                    owner: self,
                    sum: [0.0; 4],
                };
                // The cell in its own space: its ink is weighed there.
                tiling.interpret(&mut probe, Affine::IDENTITY)?;
                let sum = probe.sum;
                let (rgb, alpha) = average(sum, cell)?;
                Some((rgb, alpha * opacity))
            }
        }
    }

    fn approximate_compositing(&mut self, mask: bool, blend: BlendMode) {
        if mask {
            self.out.approximations += 1;
        }
        if blend != BlendMode::Normal {
            self.out.approximations += 1;
        }
    }

    fn glyph_shape(&mut self, key: u128, outline: impl FnOnce() -> BezPath) -> Arc<GlyphShape> {
        if let Some(known) = self.glyphs.get(&key) {
            return Arc::clone(known);
        }
        let path = outline();
        let subpaths = self.flat(&path, GLYPH_CURVE_STEPS);
        let rings = rings(&subpaths, Affine::IDENTITY);
        self.spend_effort(rings.iter().map(Vec::len).sum());
        // The contours of a glyph wind as the non-zero rule reads them.
        let triangles = triangulate(&rings, false);
        let shape = Arc::new(GlyphShape { rings, triangles });
        self.glyphs.insert(key, Arc::clone(&shape));
        shape
    }

    /// The picture of an image, decoded once.
    fn picture(&mut self, image: &Image<'_, '_>) -> Option<Arc<PdfPicture>> {
        let key = match image {
            Image::Raster(raster) => raster.cache_key(),
            // A stencil is a picture of its own in each colour.
            Image::Stencil(stencil) => stencil.cache_key() ^ 0x5354_454E_4349_4C00_u128,
        };
        let stencil_key = |rgb: [u8; 3]| {
            key ^ (u128::from(rgb[0]) << 96 | u128::from(rgb[1]) << 104 | u128::from(rgb[2]) << 112)
        };
        match image {
            Image::Raster(raster) => {
                if let Some(known) = self.pictures.get(&key) {
                    return known.clone();
                }
                let mut picture = None;
                raster.with_rgba(
                    |data, alpha| picture = rgba_picture(&data, alpha.as_ref()),
                    None,
                );
                let picture = picture.map(Arc::new);
                self.pictures.insert(key, picture.clone());
                picture
            }
            Image::Stencil(stencil) => {
                let mut luma = None;
                let mut paint = None;
                stencil.with_stencil(
                    |data, colour| {
                        luma = Some(data);
                        paint = Some(colour.clone());
                    },
                    None,
                );
                let (luma, paint) = (luma?, paint?);
                let (rgb, _) = self.paint(&paint, self.page)?;
                let key = stencil_key(rgb);
                if let Some(known) = self.pictures.get(&key) {
                    return known.clone();
                }
                let picture = stencil_picture(&luma, rgb).map(Arc::new);
                self.pictures.insert(key, picture.clone());
                picture
            }
        }
    }
}

/// The colour of `sum` (red, green and blue weighted by alpha, and the
/// alpha) and its alpha as the share of `whole`.
fn average(sum: [f64; 4], whole: f64) -> Option<([u8; 3], f32)> {
    if !(sum[3] > 1e-9 && whole > 0.0 && sum.iter().all(|part| part.is_finite())) {
        return None;
    }
    let channel = |value: f64| ((value / sum[3]).clamp(0.0, 1.0) * 255.0).round() as u8;
    let alpha = (sum[3] / whole).clamp(0.0, 1.0) as f32;
    Some(([channel(sum[0]), channel(sum[1]), channel(sum[2])], alpha))
}

/// The parts of `line` inside `region`.
fn line_inside(line: &[Pt], region: &Region) -> Vec<Vec<Pt>> {
    let mut out: Vec<Vec<Pt>> = Vec::new();
    let mut current: Vec<Pt> = Vec::new();
    for pair in line.windows(2) {
        let (from, to) = (pair[0], pair[1]);
        let span = (to.0 - from.0).hypot(to.1 - from.1);
        let bounds = bounds_of([from, to]);
        // The stretches of the segment inside each piece, as shares of it.
        let mut inside: Vec<(f64, f64)> = Vec::new();
        if span > 0.0 && overlap(bounds, region.bounds) {
            let (start, end) = (
                Vector3::new(from.0, from.1, 0.0),
                Vector3::new(to.0, to.1, 0.0),
            );
            for piece in &region.pieces {
                if let Some((a, b)) = super::clip::clip_segment(start, end, piece) {
                    let share = |point: Vector3| (point.x - from.0).hypot(point.y - from.1) / span;
                    inside.push((share(a), share(b)));
                }
            }
        }
        inside.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut merged: Vec<(f64, f64)> = Vec::new();
        for (a, b) in inside {
            match merged.last_mut() {
                // Pieces share their edges: stretches that touch are one.
                Some(last) if a <= last.1 + 1e-7 => last.1 = last.1.max(b),
                _ => merged.push((a, b)),
            }
        }
        let at = |share: f64| {
            (
                from.0 + (to.0 - from.0) * share,
                from.1 + (to.1 - from.1) * share,
            )
        };
        let mut carried = false;
        for (a, b) in merged {
            if a > 1e-7 || current.is_empty() {
                if current.len() >= 2 {
                    out.push(std::mem::take(&mut current));
                }
                current.clear();
                current.push(at(a.max(0.0)));
            }
            current.push(at(b.min(1.0)));
            carried = b >= 1.0 - 1e-7;
        }
        if !carried {
            if current.len() >= 2 {
                out.push(std::mem::take(&mut current));
            }
            current.clear();
        }
    }
    if current.len() >= 2 {
        out.push(current);
    }
    out
}

/// The sample of a mask of another size than its picture: the nearest.
fn mask_at(mask: &LumaData, x: u32, y: u32, width: u32, height: u32) -> u8 {
    let mx = (u64::from(x) * u64::from(mask.width) / u64::from(width.max(1))) as usize;
    let my = (u64::from(y) * u64::from(mask.height) / u64::from(height.max(1))) as usize;
    mask.data
        .get(my * mask.width as usize + mx)
        .copied()
        .unwrap_or(255)
}

fn rgba_picture(data: &ImageData, alpha: Option<&LumaData>) -> Option<PdfPicture> {
    let (width, height) = (data.width(), data.height());
    let count = u64::from(width) * u64::from(height);
    if count == 0 || count > super::bitmap::MAX_PIXELS {
        return None;
    }
    let mut pixels = Vec::with_capacity(count as usize * 4);
    for y in 0..height {
        for x in 0..width {
            let index = y as usize * width as usize + x as usize;
            let rgb = match data {
                ImageData::Rgb(rgb) => {
                    let at = rgb.data.get(index * 3..index * 3 + 3)?;
                    [at[0], at[1], at[2]]
                }
                ImageData::Luma(luma) => [*luma.data.get(index)?; 3],
            };
            let a = alpha.map_or(255, |mask| mask_at(mask, x, y, width, height));
            pixels.extend([rgb[0], rgb[1], rgb[2], a]);
        }
    }
    Some(PdfPicture::Rgba {
        width,
        height,
        pixels,
    })
}

/// A stencil in its colour: the mask is the alpha.
fn stencil_picture(luma: &LumaData, rgb: [u8; 3]) -> Option<PdfPicture> {
    let count = u64::from(luma.width) * u64::from(luma.height);
    if count == 0 || count > super::bitmap::MAX_PIXELS || (luma.data.len() as u64) < count {
        return None;
    }
    let pixels = luma.data[..count as usize]
        .iter()
        .flat_map(|alpha| [rgb[0], rgb[1], rgb[2], *alpha])
        .collect();
    Some(PdfPicture::Rgba {
        width: luma.width,
        height: luma.height,
        pixels,
    })
}

impl<'a> Device<'a> for Collector {
    fn draw_path(&mut self, path: &BezPath, props: DrawProps<'a>, draw_mode: &DrawMode) {
        self.tick();
        if matches!(draw_mode, DrawMode::Invisible) {
            return;
        }
        self.approximate_compositing(props.soft_mask.is_some(), props.blend_mode);
        let subpaths = self.flat(path, CURVE_STEPS);
        let bounds = bounds_of(
            subpaths
                .iter()
                .flat_map(|sub| sub.points.iter())
                .map(|point| apply(props.transform, *point)),
        );
        let Some((rgb, opacity)) = self.paint(&props.paint, bounds) else {
            return;
        };
        match draw_mode {
            DrawMode::Fill(rule) => {
                self.fill(&rings(&subpaths, props.transform), *rule, rgb, opacity);
            }
            DrawMode::Stroke(stroke) => {
                self.stroke(&subpaths, props.transform, stroke, rgb, opacity);
            }
            // The interpreter sends a fill and a stroke one after the other;
            // the mode is here for a device that is given both at once.
            DrawMode::FillAndStroke(rule, stroke) => {
                self.fill(&rings(&subpaths, props.transform), *rule, rgb, opacity);
                self.stroke(&subpaths, props.transform, stroke, rgb, opacity);
            }
            DrawMode::Invisible => {}
        }
    }

    fn push_clip_path(&mut self, clip_path: &ClipPath) {
        self.tick();
        let below = self.clips.len().checked_sub(1);
        let subpaths = self.flat(&clip_path.path, CURVE_STEPS);
        let rings = rings(&subpaths, Affine::IDENTITY);
        let points: usize = rings.iter().map(Vec::len).sum();
        let bounds = if rings.is_empty() {
            [0.0; 4]
        } else {
            bounds_of(rings.iter().flatten().copied())
        };
        let rectangle = match rings.as_slice() {
            [ring] => as_rectangle(ring),
            _ => None,
        };
        let region = if let Some(rectangle) = rectangle {
            match below.map(|index| &self.clips[index]) {
                // Rectangles in rectangles stay one level deep.
                Some(under) if under.rectangle => {
                    Region::rectangle(intersect(rectangle, under.bounds), under.below)
                }
                _ => Region::rectangle(rectangle, below),
            }
        } else if rings.is_empty() {
            // A clip path without an area shows nothing.
            Region {
                bounds,
                pieces: Vec::new(),
                rectangle: true,
                below,
            }
        } else if points > MAX_CLIP_POINTS {
            self.out.approximations += 1;
            Region::rectangle(bounds, below)
        } else {
            self.spend_effort(points);
            let triangles = triangulate(&rings, clip_path.fill == FillRule::EvenOdd);
            if triangles.len() / 3 > MAX_CLIP_PIECES {
                self.out.approximations += 1;
                Region::rectangle(bounds, below)
            } else {
                let pieces = triangles
                    .as_chunks::<3>()
                    .0
                    .iter()
                    .filter_map(|triangle| {
                        let area = ring_area(triangle);
                        let mut piece: Vec<Vector2> = triangle
                            .iter()
                            .map(|point| Vector2::new(point.0, point.1))
                            .collect();
                        if area < 0.0 {
                            piece.reverse();
                        }
                        (area.abs() > 1e-12).then_some(piece)
                    })
                    .collect();
                Region {
                    bounds,
                    pieces,
                    rectangle: false,
                    below,
                }
            }
        };
        self.clips.push(region);
    }

    fn push_transparency_group(
        &mut self,
        opacity: f32,
        mask: Option<SoftMask<'a>>,
        blend_mode: BlendMode,
        _isolated: bool,
        _knockout: bool,
    ) {
        self.tick();
        self.approximate_compositing(mask.is_some(), blend_mode);
        self.groups.push(if opacity.is_finite() {
            opacity.clamp(0.0, 1.0)
        } else {
            1.0
        });
    }

    fn draw_glyph_run(
        &mut self,
        glyph_run: &GlyphRun<'_, 'a>,
        props: DrawProps<'a>,
        draw_mode: &DrawMode,
    ) {
        self.tick();
        if matches!(draw_mode, DrawMode::Invisible) {
            return;
        }
        self.approximate_compositing(props.soft_mask.is_some(), props.blend_mode);
        let colour = self.paint(&props.paint, self.page);
        for glyph in glyph_run.glyphs() {
            self.spend_effort(1);
            match &**glyph {
                Glyph::Outline(outline) => {
                    let Some((rgb, opacity)) = colour else {
                        continue;
                    };
                    let shape =
                        self.glyph_shape(outline.identifier().glyph_key(), || outline.outline());
                    let transform = props.transform * glyph.transform();
                    let place = |points: &[Pt]| -> Vec<Pt> {
                        points
                            .iter()
                            .map(|point| apply(transform, *point))
                            .collect()
                    };
                    if matches!(draw_mode, DrawMode::Fill(_) | DrawMode::FillAndStroke(..)) {
                        self.spend_effort(shape.triangles.len());
                        let triangles = place(&shape.triangles);
                        if triangles
                            .iter()
                            .all(|point| point.0.is_finite() && point.1.is_finite())
                        {
                            self.push_fill(triangles, rgb, opacity);
                        }
                    }
                    if let DrawMode::Stroke(stroke) | DrawMode::FillAndStroke(_, stroke) = draw_mode
                    {
                        // The line width is in the space of the text, the
                        // outline in the units of the font.
                        let subpaths: Vec<Subpath> = shape
                            .rings
                            .iter()
                            .map(|ring| Subpath {
                                points: place(ring),
                                closed: true,
                            })
                            .collect();
                        let mut scaled = stroke.clone();
                        scaled.line_width *= scale_of(props.transform) as f32;
                        // Dashes of an outline are not cut: they are measured
                        // in a space the outline is no longer in.
                        scaled.dash_array.clear();
                        self.stroke(&subpaths, Affine::IDENTITY, &scaled, rgb, opacity);
                    }
                }
                Glyph::Type3(procedure) => {
                    self.tick();
                    procedure.interpret(self, props.transform, glyph.transform(), &props.paint);
                }
            }
        }
    }

    fn draw_image(&mut self, image: Image<'a, '_>, props: ImageDrawProps<'a>) {
        self.tick();
        self.approximate_compositing(props.soft_mask.is_some(), props.blend_mode);
        let opacity = self.opacity();
        if opacity <= 0.0 {
            return;
        }
        let (width, height) = (u64::from(image.width()), u64::from(image.height()));
        let count = width * height;
        if count == 0 || count > super::bitmap::MAX_PIXELS {
            self.out.unsupported_images += 1;
            return;
        }
        if self.pixels + count.max(MIN_PLACEMENT_PIXELS) > MAX_IMAGE_PIXELS {
            self.out.unsupported_images += 1;
            self.out.truncated = true;
            return;
        }
        // The samples of the image lie on its `width` by `height` grid, the
        // first row at the top.
        let (w, h) = (width as f64, height as f64);
        let corners =
            [(0.0, h), (w, h), (w, 0.0), (0.0, 0.0)].map(|corner| apply(props.transform, corner));
        if !corners
            .iter()
            .all(|point| point.0.is_finite() && point.1.is_finite())
        {
            return;
        }
        let quad = vec![
            corners[0], corners[1], corners[2], corners[0], corners[2], corners[3],
        ];
        let shown = self.clip_triangles(quad.clone());
        if shown.len() < 3 {
            return;
        }
        let Some(picture) = self.picture(&image) else {
            self.out.unsupported_images += 1;
            return;
        };
        self.pixels += count.max(MIN_PLACEMENT_PIXELS);
        self.spend_points(shown.len());
        // A picture may have pixels that blend.
        let layer = self.layer(Kind::Picture, 0.0);
        self.out.images.push(PdfImage {
            corners,
            picture,
            opacity,
            region: (shown != quad).then_some(shown),
            layer,
        });
    }

    fn pop_clip(&mut self) {
        self.tick();
        // The clip of the page itself stays.
        if self.clips.len() > 1 {
            self.clips.pop();
        }
    }

    fn pop_transparency_group(&mut self) {
        self.tick();
        self.groups.pop();
    }
}

/// The device a tiling pattern cell is drawn on to weigh its ink: the sum
/// of the colours of its paths by the area they cover.
struct Probe<'c> {
    owner: &'c mut Collector,
    sum: [f64; 4],
}

impl Probe<'_> {
    fn add(&mut self, paint: &Paint<'_>, area: f64) {
        // A pattern in a pattern has no colour to give here.
        let Paint::Color(color) = paint else {
            return;
        };
        let [r, g, b, a] = color.to_rgba().components().map(f64::from);
        let weight = area * a;
        if weight.is_finite() && weight > 0.0 {
            self.sum[0] += r * weight;
            self.sum[1] += g * weight;
            self.sum[2] += b * weight;
            self.sum[3] += weight;
        }
    }
}

impl<'a> Device<'a> for Probe<'_> {
    fn draw_path(&mut self, path: &BezPath, props: DrawProps<'a>, draw_mode: &DrawMode) {
        self.owner.tick();
        let subpaths = self.owner.flat(path, CURVE_STEPS);
        let filled = || -> f64 {
            rings(&subpaths, props.transform)
                .iter()
                .map(|ring| ring_area(ring).abs())
                .sum()
        };
        let stroked = |stroke: &StrokeProps| -> f64 {
            let width = f64::from(stroke.line_width) * scale_of(props.transform);
            let length: f64 = subpaths
                .iter()
                .flat_map(|sub| sub.points.windows(2))
                .map(|pair| {
                    let (a, b) = (
                        apply(props.transform, pair[0]),
                        apply(props.transform, pair[1]),
                    );
                    (b.0 - a.0).hypot(b.1 - a.1)
                })
                .sum();
            length * width
        };
        let area = match draw_mode {
            DrawMode::Fill(_) => filled(),
            DrawMode::Stroke(stroke) => stroked(stroke),
            DrawMode::FillAndStroke(_, stroke) => filled() + stroked(stroke),
            DrawMode::Invisible => 0.0,
        };
        self.add(&props.paint, area);
    }

    fn push_clip_path(&mut self, _clip_path: &ClipPath) {
        self.owner.tick();
    }

    fn push_transparency_group(
        &mut self,
        _opacity: f32,
        _mask: Option<SoftMask<'a>>,
        _blend_mode: BlendMode,
        _isolated: bool,
        _knockout: bool,
    ) {
        self.owner.tick();
    }

    fn draw_glyph_run(
        &mut self,
        _glyph_run: &GlyphRun<'_, 'a>,
        _props: DrawProps<'a>,
        _draw_mode: &DrawMode,
    ) {
        self.owner.tick();
    }

    fn draw_image(&mut self, _image: Image<'a, '_>, _props: ImageDrawProps<'a>) {
        self.owner.tick();
    }

    fn pop_clip(&mut self) {
        self.owner.tick();
    }

    fn pop_transparency_group(&mut self) {
        self.owner.tick();
    }
}

#[cfg(test)]
mod tests;
