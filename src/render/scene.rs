//! Display list produced by [`compile`](super::compile).

use std::sync::Arc;

use crate::types::{Handle, Vector2, Vector3};

use super::visual_style::ResolvedVisualStyle;

/// Where a primitive came from. The insert path is outermost first.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EntityRef {
    pub handle: Handle,
    /// Shared: every primitive of an entity points at the same slice, so
    /// cloning a source does not allocate. Build it from a `Vec` or a slice
    /// with `.into()`.
    pub insert_path: Arc<[Handle]>,
}

impl EntityRef {
    /// Handle of the entity a user selects: the outermost insert when the
    /// primitive belongs to a block reference, otherwise the entity itself.
    pub fn selection_handle(&self) -> Handle {
        self.insert_path.first().copied().unwrap_or(self.handle)
    }

    /// True when `handle` selects this primitive, either directly or through
    /// an enclosing insert.
    pub fn selected_by(&self, handle: Handle) -> bool {
        handle == self.handle || handle == self.selection_handle()
    }
}

/// Whether this primitive is the entity's real picture or a stand-in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DrawPath {
    /// The arm that will remain for this entity kind.
    Dedicated,
    /// Extents stand-in. The kind stays unfinished until this disappears.
    Fallback,
    /// A ray or construction line rendered to a finite view-sized reach.
    ///
    /// The endpoints are intentionally excluded from scene extents because
    /// they are synthetic and must not dominate `View::zoom_extents`.
    /// A ray is two points, starting at its base point; a construction line
    /// is three, its base point between the two far ends.
    Infinite,
}

/// Resolved stroke appearance. Dash lengths are already multiplied by
/// `LTSCALE` and the entity linetype scale, before alignment fitting.
///
/// Primitives hold it behind an [`Arc`]: [`compile`](super::compile) resolves
/// each distinct style once and every stroke or fill that looks the same
/// shares it, so a sheet with millions of dashes keeps one copy of each layer
/// name. Fields read through the `Arc` as before (`stroke.style.layer`).
#[derive(Debug, Clone, PartialEq)]
pub struct Style {
    pub layer: String,
    /// `true` when the resolved ACI is 7. The pixel is the contrast color
    /// against the view background. `rgb` is the dark-background value.
    /// Always `false` in a layout compiled with a paper style
    /// ([`CompileOptions::paper`](super::CompileOptions::paper)): the colour
    /// is then settled against the paper.
    pub aci7: bool,
    pub rgb: [u8; 3],
    /// 0 is fully transparent, 1 is opaque.
    pub opacity: f32,
    /// Millimetres. Zero when the stroke is a one-pixel cosmetic hairline.
    pub lineweight_mm: f64,
    pub cosmetic: bool,
    /// Paper-space width. The millimetres become drawing units on the sheet
    /// and grow with zoom. Model space leaves this false and uses pixels.
    pub sheet: bool,
}

/// A closed analytic surface that the GPU can evaluate per fragment.
///
/// The matching [`Fill`] still carries the CPU triangles so extents, picking,
/// clipping, and headless callers keep working. The renderer draws this
/// descriptor instead when it can, which keeps the silhouette and shading
/// independent of the compile-time chord tolerance and of zoom.
#[derive(Debug, Clone, PartialEq)]
pub enum CurvedSurface {
    /// A sphere centered at `center`.
    Sphere {
        center: Vector3,
        radius: f64,
        flip: bool,
    },
    /// A torus around `axis` with `east`/`north` spanning the ring plane.
    Torus {
        center: Vector3,
        axis: Vector3,
        east: Vector3,
        north: Vector3,
        major: f64,
        minor: f64,
        flip: bool,
    },
}

/// A filled triangle list. `triangles.len()` is a multiple of three.
#[derive(Debug, Clone, PartialEq)]
pub struct Fill {
    pub triangles: Vec<Vector3>,
    /// Shared with every primitive of the same appearance, see [`Style`].
    pub style: Arc<Style>,
    pub source: EntityRef,
    pub path: DrawPath,
    /// Paint the view background. Wipeouts and text background masks use
    /// this: they erase what has a lower [`order`](Self::order), whatever its
    /// kind, and nothing that has a higher one.
    pub background: bool,
    /// One RGB triple per triangle vertex. Empty means `style` colors the fill.
    pub vertex_rgb: Vec<[u8; 3]>,
    /// One world-space normal per triangle vertex. Empty means the fill is
    /// unlit, which is how hatches and wipeouts stay flat.
    pub normals: Vec<Vector3>,
    pub lighting: super::visual_style::LightingModel,
    /// When set, the triangles are only the fallback mesh. The GPU evaluates
    /// this surface analytically, so zoomed silhouettes stay smooth.
    pub analytic: Option<CurvedSurface>,
    /// Emission rank of the entity that produced this primitive: the value of a
    /// counter of the compiler, taken each time it starts drawing an entity (each
    /// entity nested in an INSERT has its own). Primitives of different kinds
    /// share the counter, so sorting every list by `order` gives the drawing
    /// sequence; a wipeout masks what has a lower rank. Ranks start at 1.
    ///
    /// All primitives of one entity share its rank, including the parts of an
    /// exploded MTEXT or MLEADER text. Exceptions that take their own rank,
    /// like an INSERT's children: each entity of the anonymous block of a
    /// dimension, and the border of a viewport (drawn after its content).
    pub order: u32,
}

/// Analytic piece drawn instead of the chord samples in [`Stroke::points`].
///
/// `points` stays populated so extents, linetype text, and existing callers
/// still see a polyline. The renderer paints `curves` when the list is not
/// empty, so the pixels follow the curve rather than those chords.
#[derive(Debug, Clone, PartialEq)]
pub enum Curve {
    /// Straight segment.
    Line { start: Vector3, end: Vector3 },
    /// `center + u cos t + v sin t` for `t` in `[start, start + sweep]`.
    /// A full turn uses a sweep of ±τ.
    Elliptic {
        center: Vector3,
        u: Vector3,
        v: Vector3,
        start: f64,
        sweep: f64,
    },
    /// Rational cubic Bézier. Weights of 1 are an ordinary polynomial cubic.
    Cubic {
        p0: Vector3,
        p1: Vector3,
        p2: Vector3,
        p3: Vector3,
        weights: [f64; 4],
    },
}

/// One solid run of a stroked curve, after linetype fitting.
#[derive(Debug, Clone, PartialEq)]
pub struct Stroke {
    pub points: Vec<Vector3>,
    pub closed: bool,
    /// A zero-length mark from a linetype dot.
    pub dot: bool,
    /// Shared with every primitive of the same appearance, see [`Style`].
    pub style: Arc<Style>,
    pub source: EntityRef,
    pub path: DrawPath,
    /// Analytic geometry. Empty means `points` are straight segments.
    pub curves: Vec<Curve>,
    /// Linetype pattern still to draw along this stroke, with
    /// [`LinetypeMode::Pattern`](super::LinetypeMode::Pattern). `None` means
    /// the stroke is drawn solid as it is.
    ///
    /// Boxed so the field costs one pointer: only patterned strokes allocate,
    /// and a scene can hold millions of strokes without a pattern.
    pub pattern: Option<Box<StrokePattern>>,
    /// Emission rank of the entity that produced this primitive: the value of a
    /// counter of the compiler, taken each time it starts drawing an entity (each
    /// entity nested in an INSERT has its own). Primitives of different kinds
    /// share the counter, so sorting every list by `order` gives the drawing
    /// sequence; a wipeout masks what has a lower rank. Ranks start at 1.
    ///
    /// All primitives of one entity share its rank, including the parts of an
    /// exploded MTEXT or MLEADER text. Exceptions that take their own rank,
    /// like an INSERT's children: each entity of the anonymous block of a
    /// dimension, and the border of a viewport (drawn after its content).
    pub order: u32,
}

/// Linetype pattern of a [`Stroke`] that is kept whole, for a renderer that
/// draws the dashes itself (in a fragment shader, for example).
///
/// The point at arc length `s` from the stroke start (along `curves` when they
/// are not empty, along `points` otherwise) lies in the pattern element that
/// holds `((phase + s) / stretch) mod period`, where `period` is the sum of the
/// absolute element lengths of [`Scene::patterns`]`[pattern]`.
/// [`pattern_runs`](super::pattern_runs) is the reference expansion.
///
/// The stroke is the patterned part of its curve. An open curve starts and
/// ends with a dash (AutoCAD alignment A), lengthened where the repeats that
/// fit leave room: that part of each end dash is a solid stroke of its own
/// beside the patterned one (see
/// [`LinetypeMode::Pattern`](super::LinetypeMode::Pattern)).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StrokePattern {
    /// Index into [`Scene::patterns`].
    pub pattern: u32,
    /// Factor from pattern lengths to arc length. 1 on an open curve, whose
    /// pattern keeps its lengths. Round a closed curve (a circle, a closed
    /// polyline with linetype generation) the compiler fits a whole number
    /// of repeats: `length / (repeats * period)`.
    pub stretch: f64,
    /// Arc length added to `s` before the pattern lookup, always in
    /// `[0, period * stretch)`. Zero where the stroke starts with the
    /// pattern: a closed curve, and an open one whose first dash is whole or
    /// lengthened. An open curve whose first dash is cut by its start has the
    /// length cut off, at most half of that dash. A piece cut out of a
    /// stroke (by a viewport or a clip boundary) adds the arc length of its
    /// start along that stroke, reduced to one period, so its dashes stay
    /// where they were.
    pub phase: f64,
}

/// A graphical entity that does not yet have its dedicated arm, or text with
/// characters no font had a shape for: an SHX font draws its question mark
/// for them, a TrueType face its missing-glyph box. A character an SHX font
/// lacks and the fallback font
/// ([`CompileOptions::fallback_font`](super::CompileOptions::fallback_font))
/// draws in its place is not listed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FallbackEntry {
    pub kind: String,
    pub source: EntityRef,
}

/// Something AutoCAD would also omit, with the reason.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SkippedEntity {
    pub kind: String,
    pub reason: String,
    pub source: EntityRef,
}

/// A TrueType run. The atlas is built when the scene is prepared for a view.
///
/// A renderer sets the characters of [`text`](Self::text) one after another
/// from left to right, each by its own advance in the face
/// [`font`](Self::font) names: there is no kerning and no shaping. The bytes
/// of that face are in the scene ([`Scene::font`]); no font file needs to be
/// opened to draw a run.
#[derive(Debug, Clone, PartialEq)]
pub struct GlyphRun {
    /// The characters in the order they are drawn, from left to right.
    /// Hebrew, which a drawing stores in the order it is read, is already
    /// turned (numbers and Latin words in it keep their own order); Arabic
    /// is left as stored, since its letters would also need their contextual
    /// forms.
    pub text: String,
    /// The point the run is justified at by `horizontal` and `vertical`.
    /// Aligned and fit text, middle text and bottom text are settled by the
    /// compiler, which has the font: their run starts at `anchor` on its
    /// baseline (`horizontal` 0 or, for middle text, 1; `vertical` 0), with
    /// the fitted `height` and `width_factor`.
    pub anchor: Vector3,
    pub rotation: f64,
    /// The AutoCAD text height: the height of the font's capitals, as for
    /// SHX text (a TEXT of height 1 draws an `H` 1 high). The em the run is
    /// drawn at is `height / cap_ratio`, where `cap_ratio` is the height of
    /// the font's `H` as a part of its em (0.7 for a font without one), so
    /// a character advances by its advance in ems times that em and times
    /// `width_factor`.
    pub height: f64,
    pub width_factor: f64,
    /// Justification about `anchor`: 0 left, 1 centre, 2 right.
    pub horizontal: u8,
    /// Justification about `anchor`: 0 baseline, 2 middle of the capitals,
    /// 3 top of the capitals.
    pub vertical: u8,
    pub normal: Vector3,
    /// World-space unit vectors for the text's local X/Y axes. These preserve
    /// insert and viewport transforms, including non-uniform scale.
    pub axis_x: Vector3,
    pub axis_y: Vector3,
    pub oblique: f64,
    pub backward: bool,
    pub upside_down: bool,
    /// The face that draws the run: the file name of the font that was
    /// resolved, lower case, for example `"arial.ttf"`, and `#<index>` after
    /// it for a later face of a collection (`"msgothic.ttc#1"`).
    /// [`Scene::font`] gives its bytes and the index.
    pub font: String,
    /// Where the font was read from, for a message to the user. Empty when
    /// the bytes were given in memory. A renderer does not need to open it:
    /// [`Scene::fonts`] holds the bytes.
    pub font_path: std::path::PathBuf,
    pub rgb: [u8; 3],
    pub aci7: bool,
    pub opacity: f32,
    pub source: EntityRef,
    /// Emission rank of the entity that produced this primitive: the value of a
    /// counter of the compiler, taken each time it starts drawing an entity (each
    /// entity nested in an INSERT has its own). Primitives of different kinds
    /// share the counter, so sorting every list by `order` gives the drawing
    /// sequence; a wipeout masks what has a lower rank. Ranks start at 1.
    ///
    /// All primitives of one entity share its rank, including the parts of an
    /// exploded MTEXT or MLEADER text. Exceptions that take their own rank,
    /// like an INSERT's children: each entity of the anonymous block of a
    /// dimension, and the border of a viewport (drawn after its content).
    pub order: u32,
}

/// A decoded raster placed on a quad, or on the clip polygon's triangles.
/// `uvs` matches `triangles` one to one. Texture v of 0 is the top row.
#[derive(Debug, Clone, PartialEq)]
pub struct Picture {
    pub triangles: Vec<Vector3>,
    pub uvs: Vec<[f32; 2]>,
    pub rgba: Vec<u8>,
    pub width: u32,
    pub height: u32,
    pub opacity: f32,
    pub source: EntityRef,
    /// Emission rank of the entity that produced this primitive: the value of a
    /// counter of the compiler, taken each time it starts drawing an entity (each
    /// entity nested in an INSERT has its own). Primitives of different kinds
    /// share the counter, so sorting every list by `order` gives the drawing
    /// sequence; a wipeout masks what has a lower rank. Ranks start at 1.
    ///
    /// All primitives of one entity share its rank, including the parts of an
    /// exploded MTEXT or MLEADER text. Exceptions that take their own rank,
    /// like an INSERT's children: each entity of the anonymous block of a
    /// dimension, and the border of a viewport (drawn after its content).
    pub order: u32,
}

/// Camera-independent display list.
#[derive(Debug, Clone, PartialEq)]
pub struct Scene {
    pub strokes: Vec<Stroke>,
    pub fills: Vec<Fill>,
    pub glyphs: Vec<GlyphRun>,
    pub pictures: Vec<Picture>,
    pub fallbacks: Vec<FallbackEntry>,
    pub skipped: Vec<SkippedEntity>,
    /// Every TrueType, OpenType or collection file that glyph runs use, keyed
    /// by [`GlyphRun::font`], wherever it came from: bytes given in
    /// [`CompileOptions::font_files`](super::CompileOptions::font_files) or a
    /// [`FontLibrary`](super::FontLibrary), and files read from a folder.
    ///
    /// The bytes are the ones the compile parsed, shared and not copied: with
    /// a [`FontLibrary`](super::FontLibrary) every scene compiled from it
    /// holds the same `Arc`. Two faces of one collection are two entries of
    /// the same bytes. [`Scene::font`] looks a run's face up.
    ///
    /// These bytes are all a renderer needs: the built-in one parses each
    /// face from them in place, once for all its prepares, and never opens
    /// [`GlyphRun::font_path`].
    pub fonts: Vec<(String, Arc<[u8]>)>,
    /// Fonts a text style asked for that were not found, by file name in
    /// lower case, or by family for a TrueType style without a file. Their
    /// text is drawn with what [`Self::font_substitutions`] names, or with
    /// the built-in stroke font when it names nothing for them. Shape files
    /// are never replaced: complex linetypes leave those shapes out and keep
    /// their dashes, or draw continuous when only dots and gaps would be left.
    pub missing_fonts: Vec<String>,
    /// What was drawn instead of a font: the name a style asked for, as in
    /// [`Self::missing_fonts`], and the file that stood in, by its file name
    /// in lower case. Lists the fonts replaced through
    /// [`CompileOptions::font_map`](super::CompileOptions::font_map), a
    /// family with the same advances or of the same kind, and
    /// [`CompileOptions::fallback_font`](super::CompileOptions::fallback_font);
    /// and, under the name of the face that lacked them, each face that drew
    /// single characters of its runs, as well as the fallback font under the
    /// name of each SHX font it drew single characters of. The built-in
    /// stroke font is not listed, neither as what stood in nor as the font
    /// that lacked a character.
    pub font_substitutions: Vec<(String, String)>,
    pub visual_style: ResolvedVisualStyle,
    /// Provisional model-space pixels per millimetre of lineweight.
    /// Replaced when the AutoCAD lineweight chart is calibrated.
    pub model_lineweight_px_per_mm: f64,
    /// Drawing units per millimetre of lineweight. Zero in model space.
    pub sheet_units_per_mm: f64,
    /// Stroke vertices produced by linetype dashes (each dash and dot of a
    /// fitted pattern), counted when emitted, before a viewport clips them.
    /// Lets a caller weigh what the linetypes cost and compile again without
    /// them ([`CompileOptions::linetypes`](super::CompileOptions::linetypes)).
    pub dash_vertices: usize,
    /// Linetype patterns of the strokes that carry one
    /// ([`StrokePattern::pattern`]), each listed once: signed element lengths
    /// in drawing units, already scaled by `LTSCALE`, the entity linetype
    /// scale, and the viewport. Positive is a dash, negative a gap, zero a dot.
    /// Empty with [`LinetypeMode::Cut`](super::LinetypeMode::Cut).
    pub patterns: Vec<Vec<f64>>,
    /// The sheet of the layout that was compiled: where its paper and its
    /// printable area lie in the layout's coordinates. `None` in model space
    /// and for a layout whose plot settings give no paper size.
    pub paper: Option<super::paper::Paper>,
}

impl Scene {
    /// The bytes of the face a glyph run names in [`GlyphRun::font`], and the
    /// index of the face in them: 0 unless the file is a collection. The
    /// bytes are shared, so a renderer parses them in place, for example with
    /// `fontdue::Font::from_bytes(&bytes[..], settings)`.
    pub fn font(&self, name: &str) -> Option<(&Arc<[u8]>, u32)> {
        let (_, bytes) = self.fonts.iter().find(|(key, _)| key == name)?;
        let index = name
            .rsplit_once('#')
            .and_then(|(_, index)| index.parse().ok())
            .unwrap_or(0);
        Some((bytes, index))
    }

    pub fn bounds_min_max(&self) -> Option<(Vector3, Vector3)> {
        let mut min = Vector3::new(f64::INFINITY, f64::INFINITY, f64::INFINITY);
        let mut max = Vector3::new(f64::NEG_INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
        let mut any = false;
        for stroke in &self.strokes {
            if stroke.path == DrawPath::Infinite {
                continue;
            }
            for point in &stroke.points {
                any = true;
                min.x = min.x.min(point.x);
                min.y = min.y.min(point.y);
                min.z = min.z.min(point.z);
                max.x = max.x.max(point.x);
                max.y = max.y.max(point.y);
                max.z = max.z.max(point.z);
            }
            // Without chord samples (`CompileOptions::curve_samples`) the
            // points are only the ends of the curves: the analytic bounds
            // cover the rest. Sampled strokes keep their points' extents.
            if !super::curves::needs_curve_bounds(stroke) {
                continue;
            }
            for curve in &stroke.curves {
                let (low, high) = super::curves::curve_bounds(curve);
                any = true;
                include(&mut min, &mut max, low);
                include(&mut min, &mut max, high);
            }
        }
        for fill in &self.fills {
            for point in &fill.triangles {
                any = true;
                include(&mut min, &mut max, *point);
            }
        }
        for picture in &self.pictures {
            for point in &picture.triangles {
                any = true;
                include(&mut min, &mut max, *point);
            }
        }
        for glyph in &self.glyphs {
            any = true;
            include(&mut min, &mut max, glyph.anchor);
            let width = glyph.height
                * glyph.width_factor.abs()
                * glyph.text.chars().count().max(1) as f64
                * RUN_ADVANCE;
            for point in [
                glyph.anchor + glyph.axis_x * width,
                glyph.anchor + glyph.axis_x * width + glyph.axis_y * glyph.height,
                glyph.anchor + glyph.axis_y * glyph.height,
            ] {
                include(&mut min, &mut max, point);
            }
        }
        any.then_some((min, max))
    }

    /// Kinds that contributed at least one fallback primitive.
    pub fn fallback_kinds(&self) -> Vec<&str> {
        let mut kinds: Vec<&str> = self
            .fallbacks
            .iter()
            .map(|entry| entry.kind.as_str())
            .collect();
        kinds.sort_unstable();
        kinds.dedup();
        kinds
    }

    /// Entity nearest a viewport pixel.
    ///
    /// Strokes are measured by screen distance, filled primitives by whether
    /// the pixel lies inside them, and text by its run box. Ties go to the
    /// primitive closest to the camera, so an edge lying on a selected face
    /// wins over the face itself.
    pub fn pick_screen(
        &self,
        view: &super::View,
        viewport_px: (u32, u32),
        x: f64,
        y: f64,
        tolerance_px: f64,
    ) -> Option<&EntityRef> {
        let tolerance = tolerance_px.max(0.0);
        let width = viewport_px.0.max(1);
        let height = viewport_px.1.max(1);
        let mut best: Option<(&EntityRef, f64, f64)> = None;

        for stroke in &self.strokes {
            if stroke.curves.is_empty() {
                pick_segments(
                    &mut best,
                    &stroke.source,
                    stroke.points.windows(2).map(|pair| (pair[0], pair[1])),
                    view,
                    (width, height),
                    x,
                    y,
                    tolerance,
                );
            } else {
                for curve in &stroke.curves {
                    let samples = super::curves::sample_curve(curve, 32);
                    pick_segments(
                        &mut best,
                        &stroke.source,
                        samples.windows(2).map(|pair| (pair[0], pair[1])),
                        view,
                        (width, height),
                        x,
                        y,
                        tolerance,
                    );
                }
            }
        }

        for fill in &self.fills {
            for triangle in fill.triangles.as_chunks::<3>().0 {
                let a = view.project(triangle[0], width, height);
                let b = view.project(triangle[1], width, height);
                let c = view.project(triangle[2], width, height);
                if point_in_triangle(x, y, &a, &b, &c) {
                    let depth = a.depth.max(b.depth).max(c.depth);
                    consider_pick(&mut best, &fill.source, 0.0, depth, tolerance);
                }
            }
        }

        for glyph in &self.glyphs {
            let characters = glyph.text.chars().count().max(1) as f64;
            let run_width = glyph.height * glyph.width_factor.abs() * characters * RUN_ADVANCE;
            let (start, end) = match glyph.horizontal {
                1 | 4 => (-run_width * 0.5, run_width * 0.5),
                2 => (-run_width, 0.0),
                _ => (0.0, run_width),
            };
            let baseline = glyph.anchor + glyph.axis_x * start;
            let corners = [
                baseline,
                baseline + glyph.axis_x * (end - start),
                baseline + glyph.axis_x * (end - start) + glyph.axis_y * glyph.height,
                baseline + glyph.axis_y * glyph.height,
            ]
            .map(|corner| view.project(corner, width, height));
            if point_in_quad(x, y, &corners) {
                let depth = corners
                    .iter()
                    .map(|corner| corner.depth)
                    .fold(f64::NEG_INFINITY, f64::max);
                consider_pick(&mut best, &glyph.source, 0.0, depth, tolerance);
            }
        }

        for picture in &self.pictures {
            for triangle in picture.triangles.as_chunks::<3>().0 {
                let a = view.project(triangle[0], width, height);
                let b = view.project(triangle[1], width, height);
                let c = view.project(triangle[2], width, height);
                if point_in_triangle(x, y, &a, &b, &c) {
                    let depth = a.depth.max(b.depth).max(c.depth);
                    consider_pick(&mut best, &picture.source, 0.0, depth, tolerance);
                }
            }
        }

        best.map(|(source, _, _)| source)
    }

    /// World point nearest a stroke, within `tolerance`.
    pub fn pick(&self, point: Vector2, tolerance: f64) -> Option<&EntityRef> {
        let mut best: Option<(&EntityRef, f64)> = None;
        let limit = tolerance.max(0.0);
        for stroke in &self.strokes {
            if !stroke.curves.is_empty() {
                for curve in &stroke.curves {
                    let distance = super::curves::distance_xy(curve, point);
                    if distance <= limit && best.is_none_or(|(_, best_d)| distance < best_d) {
                        best = Some((&stroke.source, distance));
                    }
                }
                continue;
            }
            if stroke.points.len() < 2 {
                continue;
            }
            for pair in stroke.points.windows(2) {
                let distance = segment_distance(point, pair[0], pair[1]);
                if distance <= limit && best.is_none_or(|(_, best_d)| distance < best_d) {
                    best = Some((&stroke.source, distance));
                }
            }
        }
        best.map(|(source, _)| source)
    }
}

/// Advance of an average character of a [`GlyphRun`] in text heights, for
/// the extents and the pick box of a run whose font is not at hand: 0.6 of
/// an em that is `height / cap_ratio` high, the capitals being about 0.72 of
/// it.
const RUN_ADVANCE: f64 = 0.6 / 0.72;

fn include(min: &mut Vector3, max: &mut Vector3, point: Vector3) {
    min.x = min.x.min(point.x);
    min.y = min.y.min(point.y);
    min.z = min.z.min(point.z);
    max.x = max.x.max(point.x);
    max.y = max.y.max(point.y);
    max.z = max.z.max(point.z);
}

/// Keep the closest primitive, breaking ties by depth toward the camera.
fn consider_pick<'a>(
    best: &mut Option<(&'a EntityRef, f64, f64)>,
    source: &'a EntityRef,
    distance: f64,
    depth: f64,
    tolerance: f64,
) {
    if distance > tolerance {
        return;
    }
    let better = match best {
        None => true,
        Some((_, best_distance, best_depth)) => {
            distance < *best_distance - 1e-6
                || ((distance - *best_distance).abs() <= 1e-6 && depth > *best_depth)
        }
    };
    if better {
        *best = Some((source, distance, depth));
    }
}

#[expect(clippy::too_many_arguments, reason = "the best hit so far, one source's segments, and the view, screen position and tolerance of the pick")]
fn pick_segments<'a, I>(
    best: &mut Option<(&'a EntityRef, f64, f64)>,
    source: &'a EntityRef,
    segments: I,
    view: &super::View,
    viewport_px: (u32, u32),
    x: f64,
    y: f64,
    tolerance: f64,
) where
    I: Iterator<Item = (Vector3, Vector3)>,
{
    for (start, end) in segments {
        let start = view.project(start, viewport_px.0, viewport_px.1);
        let end = view.project(end, viewport_px.0, viewport_px.1);
        let (distance, t) = screen_segment_distance(x, y, &start, &end);
        let depth = start.depth + (end.depth - start.depth) * t;
        consider_pick(best, source, distance, depth, tolerance);
    }
}

/// Distance from a pixel to a projected segment, and the parameter of the
/// nearest point along it.
fn screen_segment_distance(
    x: f64,
    y: f64,
    start: &super::ScreenPoint,
    end: &super::ScreenPoint,
) -> (f64, f64) {
    let dx = end.x - start.x;
    let dy = end.y - start.y;
    let len2 = dx * dx + dy * dy;
    let t = if len2 <= f64::EPSILON {
        0.0
    } else {
        (((x - start.x) * dx + (y - start.y) * dy) / len2).clamp(0.0, 1.0)
    };
    let px = start.x + dx * t - x;
    let py = start.y + dy * t - y;
    ((px * px + py * py).sqrt(), t)
}

fn point_in_triangle(
    x: f64,
    y: f64,
    a: &super::ScreenPoint,
    b: &super::ScreenPoint,
    c: &super::ScreenPoint,
) -> bool {
    let cross = |p: &super::ScreenPoint, q: &super::ScreenPoint| {
        (q.x - p.x) * (y - p.y) - (q.y - p.y) * (x - p.x)
    };
    let ab = cross(a, b);
    let bc = cross(b, c);
    let ca = cross(c, a);
    (ab >= -1e-6 && bc >= -1e-6 && ca >= -1e-6) || (ab <= 1e-6 && bc <= 1e-6 && ca <= 1e-6)
}

fn point_in_quad(x: f64, y: f64, corners: &[super::ScreenPoint; 4]) -> bool {
    point_in_triangle(x, y, &corners[0], &corners[1], &corners[2])
        || point_in_triangle(x, y, &corners[0], &corners[2], &corners[3])
}

fn segment_distance(point: Vector2, start: Vector3, end: Vector3) -> f64 {
    let ax = start.x;
    let ay = start.y;
    let bx = end.x;
    let by = end.y;
    let dx = bx - ax;
    let dy = by - ay;
    let len2 = dx * dx + dy * dy;
    let t = if len2 <= f64::EPSILON {
        0.0
    } else {
        (((point.x - ax) * dx + (point.y - ay) * dy) / len2).clamp(0.0, 1.0)
    };
    let x = ax + dx * t - point.x;
    let y = ay + dy * t - point.y;
    (x * x + y * y).sqrt()
}
