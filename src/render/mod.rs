//! Display compiler for an AutoCAD-style view of a [`CadDocument`](crate::CadDocument).
//!
//! `compile` resolves visual style, layer color, linetype, and block inserts
//! into a camera-independent [`Scene`]. The `gpu` feature adds `Renderer`, which
//! draws that scene with wgpu: in the drawing's draw order for a 2D
//! wireframe view, by depth for the shaded and hidden styles.
//!
//! Every built-in AutoCAD visual style has a recipe in [`StandardVisualStyle`].
//! A viewport render mode selects one of the seven classic modes. A named
//! [`VisualStyle`](crate::objects::VisualStyle) object selects the rest,
//! including Realistic, Conceptual, Shades of Gray, Sketchy, and X-Ray.
//! A custom style uses the object's face and edge fields.
//!
//! # Fonts
//!
//! A text style's font is looked up in [`CompileOptions::font_files`],
//! [`CompileOptions::font_dirs`] and the [`FontLibrary`] of
//! [`CompileOptions::fonts`], in that order, the way AutoCAD looks through
//! its support paths: without regard to case, with or without an extension,
//! and by file name alone when the style saved a path. A TrueType style is
//! found by its family and its bold and italic flags, whatever its file is
//! called. An SHX font draws a character by the byte it has in the drawing's
//! code page or by its code point, as the font is numbered, and a style's big
//! font draws the characters of its double-byte page.
//!
//! A font that is not there is listed in [`Scene::missing_fonts`] and
//! replaced: by what [`CompileOptions::font_map`] gives for it, a TrueType
//! family by one with the same advances or of the same kind, any font by
//! [`CompileOptions::fallback_font`], and at last by [`acadrust_shx`], an
//! original single-stroke font. [`Scene::font_substitutions`] says what
//! stood in. A shape file is never replaced, since its numbers mean
//! something else in another file. A character an SHX font has no shape for
//! is drawn by the fallback font when that has it (as strokes from an SHX
//! font; as a glyph run of its own from a TrueType face, which needs the
//! `render` feature), else as the font's question mark; one a TrueType face
//! lacks by another face that has it, else by the fallback font when it is
//! a TrueType face. [`Scene::fallbacks`] lists the text for which there was
//! none. A font added with [`FontLibrary::add_fallback_file`] is reached
//! only as the fallback font.
//!
//! The [advance table](#stroke-font-advances) lists every glyph of the
//! built-in font, the Unicode scalar the renderer uses to select it, and the
//! `data-advance` width used when that glyph is drawn in an SVG sheet.
//!
//! Annotation entities are drawn as AutoCAD shows them, which is not what
//! EXPLODE ([`EntityType::explode`](crate::entities::EntityType::explode))
//! leaves of them: a TOLERANCE as its feature control frame (the symbols
//! from `gdt.shx` when the caller supplies it, built-in strokes otherwise),
//! an MLINE with every element, cap, joint and fill of its MLINESTYLE, a
//! LEADER and an MLEADER with the arrowheads their styles name, and a
//! DIMENSION or TABLE from its saved graphics block, or built from its own
//! data and style when it has none.

#![doc = include_str!("stroke_advances.md")]

mod annotation;
#[cfg(feature = "render")]
mod bitmap;
mod clip;
mod compile;
mod curves;
mod dash;
mod external;
mod fonts;
mod geo_marker;
#[cfg(feature = "gpu")]
mod gpu;
mod hatch_fill;
mod hatch_patterns;
mod metafile;
mod mtext_layout;
mod paper;
mod plot_style;
mod outside_clip;
mod pdf_page;
mod proxy;
mod resources;
mod scene;
mod sheet;
mod shx;
mod single_line;
mod space_clip;
mod stroke_font;
mod subdivide;
mod style;
mod tess;
mod text_draw;
mod thickness;
#[cfg(feature = "gpu")]
mod ttf_atlas;
#[cfg(feature = "render")]
mod ttf_metrics;
mod visual_style;
mod wide;
mod xref;

/// Most pixels a decoded picture keeps: 16 megapixels (64 MiB as RGBA). A
/// larger one is scaled down, keeping its proportions.
pub(crate) const MAX_PIXELS: u64 = 16 * 1024 * 1024;

/// Triangulates a polygon with holes. `flat` holds x, y pairs and `holes` the vertex
/// index where each hole starts. Returns triangle vertex indices, empty on failure.
pub(crate) fn earcut(flat: &[f64], holes: &[usize]) -> Vec<usize> {
    let vertices = flat.as_chunks::<2>().0.iter().map(|p| [p[0], p[1]]);
    let holes: Vec<u32> = holes.iter().map(|&h| h as u32).collect();
    let mut out: Vec<u32> = Vec::new();
    ::earcut::Earcut::new().earcut(vertices, &holes, &mut out);
    out.into_iter().map(|i| i as usize).collect()
}

pub use compile::{glyph_run_strokes, FALLBACK_KINDS};
pub use curves::curve_bounds;
#[cfg(feature = "export")]
pub(crate) use compile::kind_of as entity_kind;
#[cfg(feature = "gpu")]
pub use gpu::{
    render_rgba, render_rgba_with, RenderError, Renderer, RendererConfig, RgbaImage, HIGHLIGHT_RGB,
};
pub use dash::{pattern_runs, Run};
pub use fonts::{parse_font_map, system_font_dirs, FontLibrary};
pub use hatch_patterns::{parse_hatch_patterns, HatchPatternDefinition};
pub use paper::{Paper, PaperStyle};
pub use plot_style::{
    parse_plot_style_table, PlotStyle, PlotStyleColor, PlotStyleError, PlotStyleTable,
};
pub use scene::{
    Curve, CurvedSurface, DrawPath, EntityRef, FallbackEntry, Fill, GlyphRun, Picture, Scene, SkippedEntity, Stroke,
    StrokePattern, Style,
};
pub use stroke_font::{acadrust_shp, acadrust_shx};
pub use visual_style::{
    EdgeMode, FaceColorMode, FaceShading, LightingModel, ResolvedVisualStyle, StandardVisualStyle,
    VisualStyleRequest,
};

use crate::document::CadDocument;
use crate::types::{Handle, Matrix3, Vector3};

/// Model-space lineweight scale, in pixels per millimetre.
///
/// AutoCAD stores `LWDISPLAY` in the file and keeps the Options "Adjust Display
/// Scale" slider on the machine. At that slider's default position a 0.25 mm
/// stroke is 2 pixels wide, which is 8 pixels per millimetre. The width does
/// not change when the view zooms. Callers who moved the slider pass a
/// different [`CompileOptions::model_lineweight_px_per_mm`].
pub const DEFAULT_MODEL_LINEWEIGHT_PX_PER_MM: f64 = 8.0;

/// Width of the lineweight "Default" as AutoCAD installs it (`LWDEFAULT`),
/// in millimetres: the default of [`CompileOptions::default_lineweight_mm`].
pub const DEFAULT_LINEWEIGHT_MM: f64 = 0.25;

/// Device pixels for a model-space lineweight. The result is at least 1.
pub fn model_lineweight_pixels(millimetres: f64, px_per_mm: f64) -> u32 {
    let pixels = millimetres.max(0.0) * px_per_mm.max(0.0);
    pixels.round().max(1.0) as u32
}

/// How ACIS solids, regions, bodies, and surfaces are drawn.
///
/// The visual style already chooses faces and edges, so the default follows
/// that recipe. `Wireframe` is an explicit override for callers that want
/// boundary edges and parameter isolines without faces.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SolidStyle {
    /// Faces and edges as the resolved visual style asks for them.
    #[default]
    ShadedWithEdges,
    /// Boundary edges and parameter isolines. No faces.
    Wireframe,
}

/// How linetype patterns reach the [`Scene`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LinetypeMode {
    /// Each dash and dot of a fitted pattern is its own [`Stroke`].
    #[default]
    Cut,
    /// A patterned curve is not cut: a [`Stroke`] whose [`Stroke::pattern`]
    /// describes the dashes stands for them, for a renderer that draws them
    /// itself. A long dashed line costs two vertices instead of two per
    /// dash. The pattern is fitted as in `Cut` and [`pattern_runs`] gives
    /// the same runs.
    ///
    /// A closed curve is one such stroke. An open curve starts and ends with
    /// a dash, lengthened where the repeats that fit leave room, which the
    /// pattern cannot say. It comes as up to four strokes of the same
    /// source, in this order: a solid one for the lengthened part of the
    /// first dash, the patterned one, a dot at its end when the pattern
    /// starts with a dot (the pattern lookup leaves a dot at the very end of
    /// a stroke out), and a solid one for the lengthened part of the last
    /// dash. A line whose end dashes are cut instead is the patterned stroke
    /// alone. A polyline without linetype generation (`PLINEGEN` off) comes
    /// segment by segment.
    ///
    /// Complex linetypes (text or shapes) and patterns too dense to draw are
    /// emitted as in `Cut`. The `gpu` feature's renderer draws the dashes and
    /// dots in its fragment shader, the same ones `Cut` gives, and continuous
    /// where a period is under about two pixels; a pattern of more than 16
    /// dashes and dots a period is drawn continuous.
    Pattern,
}

/// Model space, or one layout tab.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DisplaySpace {
    /// `*Model_Space`. Lineweights are pixels.
    Model,
    /// A layout tab. `"Model"` is model space. Any other name draws that sheet:
    /// paper geometry, then each viewport's model picture.
    Layout(String),
}

/// What to compile, independent of the camera.
#[derive(Debug, Clone)]
pub struct CompileOptions {
    /// Folders searched for the SHX, SHP, TrueType and OpenType files the
    /// text styles name, in this order, after [`Self::font_files`]. Their
    /// subfolders are not searched: [`system_font_dirs`] lists the folders
    /// of the machine with theirs.
    ///
    /// A style's font is found whatever the case of its name, with or
    /// without its extension (`romans` and `romans.shx` are the same font,
    /// and a name tries `.shx`, `.shp`, `.ttf`, `.ttc` and `.otf` in turn),
    /// and by its file name alone when the style saved the path it had on
    /// another machine: the folders of that path are not followed, unless
    /// [`Self::follow_saved_paths`] is set and no folder holds the name. A TrueType style is found by its family
    /// ([`TextStyle::true_type_font`](crate::tables::TextStyle::true_type_font))
    /// and the bold and italic bits of its flags, read from the `name`
    /// tables of the files; `Arial CE` and the other legacy code page names
    /// are the base family.
    ///
    /// Each folder is listed once a compile and each file read once. A
    /// viewer that compiles more than once keeps both in a [`FontLibrary`]
    /// ([`Self::fonts`]) instead.
    pub font_dirs: Vec<std::path::PathBuf>,
    /// Font files supplied directly by the caller, searched before
    /// [`Self::font_dirs`]. The name is matched against a text style's font
    /// file name or its stem, which lets browser callers use uploaded SHX,
    /// SHP and TrueType data without a filesystem.
    ///
    /// The bytes are shared, not copied: the compile parses them where they
    /// are, and [`Scene::fonts`] hands the same `Arc` on for the TrueType
    /// faces that glyph runs use. A `Vec<u8>` converts with `.into()`.
    pub font_files: Vec<(String, std::sync::Arc<[u8]>)>,
    /// Fonts kept between compiles, searched after [`Self::font_files`] and
    /// [`Self::font_dirs`]: what was read and parsed for one drawing is there
    /// for the next. `None`, the default, keeps nothing.
    pub fonts: Option<FontLibrary>,
    /// Pairs of a font mapping file such as `acad.fmp` ([`parse_font_map`]):
    /// a style whose font file or family has the name of a pair, with or
    /// without its extension and whatever its case, is drawn with the pair's
    /// substitute instead, as AutoCAD does before it looks for the font.
    /// Shape files are not mapped. A mapped font is listed in
    /// [`Scene::font_substitutions`].
    pub font_map: Vec<(String, String)>,
    /// The font that stands in for a text font that was not found, as
    /// AutoCAD's `FONTALT` does: a file name looked up like any other, which
    /// may also name a font added with [`FontLibrary::add_fallback_file`],
    /// one that is used as the fallback font and nowhere else.
    /// AutoCAD's own default is `simplex.shx`. `FONTALT` and `FONTMAP` are
    /// settings of the machine, not of the drawing, so no drawing carries
    /// them. `None`, the default, and a fallback that is not found either,
    /// leave the built-in stroke font to stand in.
    ///
    /// It also draws single characters: one that no SHX font of a text
    /// style has a shape for (nor its big font) is taken from this font
    /// when it has the character, in its place in the string, instead of
    /// the SHX font's question mark. From an SHX fallback font the
    /// character is strokes, scaled to the style's capitals; from a
    /// TrueType one it is a [`GlyphRun`] of its own among the strokes, at
    /// the capitals' height, with the `render` feature only (without it a
    /// glyph cannot be measured and the question mark stays). The text is
    /// measured with what is drawn, and [`Scene::font_substitutions`] lists
    /// this font under the name of the SHX font it drew characters of. A
    /// character this font lacks as well keeps the question mark and its
    /// text is listed in [`Scene::fallbacks`]; so does text that runs down
    /// the page. A character no TrueType face of the fonts has is taken from
    /// this font as well, when it is a TrueType face that has it.
    pub fallback_font: Option<String>,
    /// Hatch patterns of pattern files ([`parse_hatch_patterns`]), for a
    /// HATCH stored with the name of its pattern and without its lines. A
    /// hatch normally carries its lines and is drawn from them. Names
    /// compare without regard to case; a pattern here wins over the built-in
    /// one of the same name (`ANSI31`–`ANSI38`, `LINE`, `NET`, `NET3`,
    /// `DOTS`), and is used in the units of its file, scaled and turned by
    /// the hatch. A name found in neither draws the hatch's boundary and is
    /// listed in [`Scene::fallbacks`].
    pub hatch_patterns: Vec<HatchPatternDefinition>,
    /// Drawings of external references supplied directly by the caller, as
    /// DWG or DXF bytes, the way [`Self::font_files`] supplies fonts.
    ///
    /// An xref whose block holds no entities (its content is in the external
    /// file) is drawn from the file that matches its saved path: the name
    /// that equals the whole path, else the one with the same file name, both
    /// case-insensitive with `\` and `/` alike. The xref's model space is
    /// drawn with its insertion base (`INSBASE`) at the insert point, through
    /// the insert's array cells and clip boundary. Its own nested attachments
    /// are resolved from the same list, up to 16 deep and 256 drawings in
    /// all; a nested overlay is not shown.
    ///
    /// The xref's layers and linetypes are named `<block name>|<name>`, as in
    /// [`Style::layer`], like the rows the host's tables hold for them; its
    /// layers `0` and `Defpoints` are the host's, and layer-0 content takes the
    /// insert's layer. When the host retains xref layer settings (`VISRETAIN`,
    /// [`retain_xref_visibility`](crate::document::HeaderVariables::retain_xref_visibility)),
    /// the host's `<block name>|<layer>` rows' on/off, freeze, color,
    /// lineweight, transparency and plot state override the xref's. Display
    /// variables such as `LTSCALE` and `FILLMODE` come from the host.
    ///
    /// An xref with no file here is looked up on disk in
    /// [`Self::resource_dirs`]. One with no file at all is skipped with reason
    /// `unresolved xref`. One whose file cannot be read, that refers back to
    /// itself, that is nested too deep or past the drawing limit, or a nested
    /// overlay, is skipped with a reason that says so.
    pub xref_files: Vec<(String, Vec<u8>)>,
    /// Folders searched for the files a drawing names by a saved path: raster
    /// images, underlays and the drawings of external references that
    /// [`Self::xref_files`] does not hold. The drawing's own folder is the
    /// usual first entry.
    ///
    /// A saved path is looked up from each folder in turn: a relative path
    /// resolved from the folder, then the longest tail of the path the
    /// folder holds, down to the file name alone, so a project moved as a
    /// whole keeps its subfolders. Names compare without regard to case,
    /// `\` and `/` are alike and a drive letter is dropped. An external
    /// reference nested in another one is looked up from the folder of the
    /// drawing that attaches it first.
    ///
    /// The path is text of the drawing, and by default it is never followed
    /// out of these folders: an absolute path, a UNC path and a path
    /// relative to the working directory of the process are not opened as
    /// they are written, a `..` that would climb above the listed folders
    /// ends that attempt (the tail and the file name are still looked for
    /// inside them), and a file that is found must lie in a listed folder
    /// once the symbolic links on its way are resolved, else it counts as
    /// not found. (Where the system cannot resolve the links of a path, a
    /// file reached without any `..` is taken.) So a drawing from anyone
    /// can only show files of the folders listed here.
    /// [`Self::follow_saved_paths`] lifts all of that for drawings that are
    /// trusted. Nothing is looked up on `wasm32-unknown-unknown`, which has
    /// no file system.
    pub resource_dirs: Vec<std::path::PathBuf>,
    /// Open the paths a drawing saved as they are written, as AutoCAD
    /// does, before the folders of [`Self::resource_dirs`] are searched: an
    /// absolute path or one relative to the working directory of the
    /// process for an image, an underlay or an external reference, with
    /// `..` and symbolic links leading wherever they lead, and a font a
    /// text style names by a path that exists when no font folder
    /// ([`Self::font_dirs`], [`Self::fonts`]) holds a file of that name.
    ///
    /// `false`, the default, is for drawings that may come from anyone: a
    /// converter on a server would otherwise put any file its process can
    /// read into the picture of a drawing that names it, and on Windows a
    /// UNC path makes the machine call the host it names. Set it for a
    /// tool run by the owner of the drawings, as the `dwg2png` example
    /// does.
    pub follow_saved_paths: bool,
    /// Largest image, underlay or external reference file read from disk,
    /// in bytes: 256 MiB by default. A larger file is not read and the
    /// entity is listed in [`Scene::skipped`] with a reason that says so
    /// (`… is larger than the N bytes that are read`). Files the caller
    /// supplies as bytes ([`Self::xref_files`]) are not measured, and font
    /// files have a limit of their own of the same size.
    pub max_resource_bytes: u64,
    pub model_lineweight_px_per_mm: f64,
    pub visual_style: VisualStyleRequest,
    /// Model space, or the named layout tab.
    pub space: DisplaySpace,
    /// Solids are drawn from the resolved visual style unless this asks for
    /// an isoline wireframe override.
    pub solid_style: SolidStyle,
    /// Chord tolerance for ACIS solids, regions, bodies, and surfaces, in the
    /// entity's own drawing units (an insert scale multiplies it).
    ///
    /// `None` derives one per solid from its diagonal, which is coarse enough
    /// for the GPU renderer: it evaluates spheres and tori analytically and
    /// only falls back to these triangles. An export that keeps the triangles
    /// should ask for an explicit, finer value. Some surfaces refine further
    /// on their own, so a coarser request does not always mean fewer facets.
    pub chord_tolerance: Option<f64>,
    /// Compile entities whose layer is off or frozen in the drawing, instead
    /// of reporting them as skipped. Their `Style::layer` still names the
    /// layer, so a viewer can toggle it without recompiling.
    ///
    /// This only bypasses the drawing-wide off/frozen state, including for
    /// entities that inherit the layer from an insert. A layer frozen in a
    /// specific viewport is still honored inside that viewport, and
    /// entities flagged invisible are still dropped. Defaults to `false`.
    pub include_hidden_layers: bool,
    /// Compile the drawing as it plots: an entity whose layer is set not to
    /// plot ([`Layer::is_plottable`](crate::tables::Layer::is_plottable)
    /// false) or is `Defpoints`, which never plots, is skipped with reason
    /// `layer {name} is not plotted`. The layer is the effective one, so
    /// layer-0 geometry inside an insert follows the insert's layer.
    /// Defaults to `false`: the on-screen view keeps those layers.
    pub skip_non_plot_layers: bool,
    /// Stop compiling once the scene holds this many vertices (stroke points
    /// plus fill and picture triangle corners). Every entity reached after
    /// that is dropped and one [`SkippedEntity`] with reason
    /// [`VERTEX_BUDGET_EXCEEDED`] tells the caller the scene is incomplete.
    ///
    /// The budget is checked before each entity, so one entity may overshoot
    /// it. `None`, the default, compiles everything.
    pub max_vertices: Option<usize>,
    /// Most pattern lines one patterned hatch is drawn with. A denser hatch
    /// (a fine pattern over a large boundary, which reads as a dark area
    /// anyway) is drawn as a light fill of its area instead (35 % opaque
    /// for continuous lines, less by the share of gaps in dashed ones) and
    /// listed in [`Scene::fallbacks`], so one hatch cannot overshoot
    /// [`Self::max_vertices`] by hundreds of thousands of segments. `None`,
    /// the default, explodes up to a million lines.
    pub max_hatch_pattern_lines: Option<usize>,
    /// Override of the linetypes of the resolved visual style, for the drawing
    /// and every layout viewport: `Some(true)` keeps them even when the style
    /// turns them off (shaded styles do: a converter that shades its solids
    /// still wants the dashes of the 2D geometry around them), `Some(false)`
    /// draws every curve continuous. `None`, the default, lets the style
    /// decide. [`Scene::dash_vertices`] tells what the dashes cost.
    pub linetypes: Option<bool>,
    /// Keep chord samples of analytic strokes in [`Stroke::points`].
    ///
    /// `true`, the default, samples every stroke that has
    /// [`Stroke::curves`] into short chords, for callers that draw
    /// polylines. A renderer that evaluates the curves itself can ask for
    /// `false`: such a stroke then carries only the start of each curve and
    /// the end of the last one (`curves.len() + 1` points), which saves the
    /// memory of the samples. Strokes without curves are unaffected, and
    /// [`Scene::bounds_min_max`] still covers the whole curves through
    /// [`curve_bounds`]. [`Self::max_vertices`] and [`Scene::dash_vertices`]
    /// count stroke points, so they count fewer vertices with `false`.
    pub curve_samples: bool,
    /// Cut the dashes into strokes (the default), or leave each patterned
    /// curve uncut with a description of its pattern ([`LinetypeMode`]).
    pub linetype_mode: LinetypeMode,
    /// Dim the content of external references, as AutoCAD does on screen
    /// (`XDWGFADECTL`, 50 % by default there) and never on a plot: a
    /// fraction from 0 (no fade) to 1 (invisible). AutoCAD blends the
    /// content toward the view background, which the compiler does not know,
    /// so the fade is an opacity factor of `1 - fade` on
    /// [`Style::opacity`] (and [`GlyphRun::opacity`]) of everything drawn
    /// from a loaded xref: over a plain background the pixels are the same.
    /// An xref nested in another one is faded once. `None`, the default,
    /// does not fade.
    pub xref_fade: Option<f32>,
    /// Dim what lies on a locked layer, as AutoCAD does on screen
    /// (`LAYLOCKFADECTL`, 50 % by default there) and never on a plot: a
    /// fraction from 0 to 1, applied like [`Self::xref_fade`] to the
    /// primitives whose resolved layer ([`Style::layer`]) is locked. Both
    /// fades multiply on locked xref layers. `None`, the default, does not
    /// fade.
    pub locked_layer_fade: Option<f32>,
    /// Draw the sheet of a layout: `Some` makes the paper part of the scene,
    /// as its lowest-ranked primitives, so that every consumer shows it
    /// without support of its own (see [`PaperStyle`]). Ignored in model
    /// space and for a layout without a usable paper size
    /// ([`Scene::paper`] is `None`). `None`, the default, draws the layout's
    /// entities only.
    pub paper: Option<PaperStyle>,
    /// Height of the view the scene is compiled for, in drawing units, for
    /// the size of POINT figures: `PDSIZE` 0 draws them 5 % of the view
    /// height and a negative `PDSIZE` that percentage of it, at the zoom of
    /// AutoCAD's last regeneration, which a camera-independent scene does
    /// not have. `None`, the default, takes the height of the extents the
    /// drawing stores for the space (`EXTMIN`/`EXTMAX`, or the layout's).
    /// Inside a layout viewport the height is always the viewport's own
    /// view height: the size is relative to each viewport.
    pub point_view_height: Option<f64>,
    /// Width of the lineweight "Default", in millimetres: AutoCAD's
    /// `LWDEFAULT`, a setting of the machine (the registry), not of the
    /// drawing. [`DEFAULT_LINEWEIGHT_MM`] (0.25 mm), as AutoCAD installs it.
    /// An entity whose lineweight is Default, or ByLayer on a layer whose
    /// lineweight is Default, or ByBlock in an insert that resolves to it,
    /// is drawn this wide where lineweights are shown.
    pub default_lineweight_mm: f64,
    /// Show the sheet of a layout that was never opened. AutoCAD gives a
    /// layout its page setup the first time its tab is activated; a layout
    /// saved before that stores no paper size and holds no entities. With
    /// `true`, the default, such a layout gets the sheet AutoCAD's default
    /// page setup (no plot device) gives it: Letter (11 by 8.5 inches, in
    /// inches) when `MEASUREMENT` is 0 and ISO A4 (297 by 210 mm, in
    /// millimetres) when it is 1, both landscape, with the margins of that
    /// setup (a quarter inch, and a sixth of an inch on A4) and the origin at
    /// the lower-left corner of the printable area. [`Scene::paper`] holds
    /// it and [`Self::paper`] draws it. With `false` the layout has no paper,
    /// as does always a layout without a paper size that holds entities:
    /// it was drawn by a program that keeps no page setup, and a sheet in a
    /// corner of its drawing would only mislead.
    pub unopened_layout_sheet: bool,
    /// Show the model in the viewport AutoCAD creates when a layout is first
    /// opened (`LAYOUTCREATEVIEWPORT`, on by default there). With `true`,
    /// the default, a never-opened layout (see
    /// [`Self::unopened_layout_sheet`], which must be on too) draws one
    /// viewport on layer `0`: centred on the printable area, 80 % of its
    /// width and height, looking straight down at the extents of what model
    /// space draws, with the margin AutoCAD leaves around a zoom to the
    /// extents. Its strokes have a null source handle, since no entity
    /// stands behind it. An empty model leaves the viewport's frame.
    pub unopened_layout_viewport: bool,
    /// Plot style tables supplied by the caller, as the bytes of `.ctb` or
    /// `.stb` files ([`parse_plot_style_table`]) under their file names, the
    /// way [`Self::font_files`] supplies fonts.
    ///
    /// A layout whose page setup has "Display plot styles" on
    /// ([`PlotFlags::show_plot_styles`](crate::objects::PlotFlags::show_plot_styles))
    /// is drawn through the table it names
    /// ([`Layout::plot_style_sheet`](crate::objects::Layout::plot_style_sheet)),
    /// as AutoCAD shows it, and so is any layout compiled with
    /// [`Self::plot_preview`]. The table is looked up here by its file name
    /// without regard to case, then as a file in [`Self::resource_dirs`].
    /// When it is in neither, the tables every AutoCAD installs are stood in
    /// for by what they are known to do ([`PlotStyleTable::builtin`]):
    /// `monochrome.ctb` (every colour black), `grayscale.ctb` (every colour
    /// its grey), `acad.ctb` (no change) and `screening 25%.ctb` to
    /// `screening 100%.ctb`. Any other table that is not found changes
    /// nothing and is reported in [`Scene::skipped`] (kind
    /// `PlotStyleTable`).
    ///
    /// A colour-dependent table gives each of the 255 colours of the index a
    /// plot colour, a lineweight and a screening; an object with a true
    /// colour is not mapped, as in AutoCAD. Screening blends the colour
    /// toward white.
    ///
    /// A named table (`.stb`) is applied in a drawing with named plot
    /// styles (`PSTYLEMODE` 0,
    /// [`HeaderVariables::plotstyle_mode`](crate::document::HeaderVariables::plotstyle_mode)
    /// `false`): each object takes the style it names, whatever its colour,
    /// a true colour included. The name is the key the object's plot style
    /// placeholder has in the drawing's `ACAD_PLOTSTYLENAME` dictionary;
    /// ByLayer takes the style of the layer (the insert's layer for layer-0
    /// content of a block), ByBlock the style its insert resolves to, and
    /// what names no style has the dictionary's default, `Normal`, which
    /// changes nothing. A name the table does not hold changes nothing
    /// either. Inside an external reference the names come from the
    /// referenced drawing's own dictionary, and the layers the host gives
    /// it (the insert's layer, and the host's rows of xref layers under
    /// `VISRETAIN`) keep the styles the host names. A viewport's plot style
    /// override of a layer is not applied, and a style name outside ASCII
    /// is not matched when the table was written in a local code page.
    /// A named table on a layout of a drawing with colour-dependent plot
    /// styles is not applied and is reported in [`Scene::skipped`].
    pub plot_style_tables: Vec<(String, std::sync::Arc<[u8]>)>,
    /// Compile a layout as it plots rather than as it is shown: the plot
    /// style table is applied when the page setup plots with plot styles
    /// ([`PlotFlags::plot_plot_styles`](crate::objects::PlotFlags::plot_plot_styles)),
    /// whatever "Display plot styles" says, and lineweights are drawn when it
    /// plots object lineweights or plot styles, whatever `LWDISPLAY` says.
    /// Layers that do not plot are a separate choice
    /// ([`Self::skip_non_plot_layers`]). Ignored in model space. Defaults to
    /// `false`.
    pub plot_preview: bool,
    /// Draw the geographic marker of a drawing with a geographic location
    /// (a `GEODATA` object) in model space, at its design point, as AutoCAD
    /// does while `GEOMARKERVISIBILITY` is 1. `true` by default; a drawing
    /// that stores `GEOMARKERVISIBILITY` 0 in its variables dictionary shows
    /// none either way.
    ///
    /// AutoCAD's marker keeps its size on screen, which a camera-independent
    /// scene cannot: the pin is 5 % as high as the view point figures are
    /// sized by ([`Self::point_view_height`], else the extents of what was
    /// drawn, else those the drawing stores). Its strokes are cosmetic, carry
    /// the handle of the `GEODATA` object as their source and lie on no
    /// layer. A design point outside the extents of what the drawing draws
    /// (grown by the size of the pin) gets no marker, and an entry in
    /// [`Scene::skipped`] instead: the marker is no object in AutoCAD and
    /// must not decide what a zoom to the extents shows.
    pub geo_marker: bool,
}

/// The default of [`CompileOptions::max_resource_bytes`]: 256 MiB.
pub const DEFAULT_MAX_RESOURCE_BYTES: u64 = 256 << 20;

/// [`SkippedEntity::reason`] of the entry `compile` adds when it stops at
/// [`CompileOptions::max_vertices`].
pub const VERTEX_BUDGET_EXCEEDED: &str = "vertex budget exceeded";

impl Default for CompileOptions {
    fn default() -> Self {
        Self {
            font_dirs: Vec::new(),
            font_files: Vec::new(),
            fonts: None,
            font_map: Vec::new(),
            fallback_font: None,
            hatch_patterns: Vec::new(),
            xref_files: Vec::new(),
            resource_dirs: Vec::new(),
            follow_saved_paths: false,
            max_resource_bytes: DEFAULT_MAX_RESOURCE_BYTES,
            model_lineweight_px_per_mm: DEFAULT_MODEL_LINEWEIGHT_PX_PER_MM,
            visual_style: VisualStyleRequest::ActiveViewport,
            space: DisplaySpace::Model,
            solid_style: SolidStyle::ShadedWithEdges,
            chord_tolerance: None,
            include_hidden_layers: false,
            skip_non_plot_layers: false,
            max_vertices: None,
            max_hatch_pattern_lines: None,
            linetypes: None,
            curve_samples: true,
            linetype_mode: LinetypeMode::Cut,
            xref_fade: None,
            locked_layer_fade: None,
            paper: None,
            point_view_height: None,
            default_lineweight_mm: DEFAULT_LINEWEIGHT_MM,
            unopened_layout_sheet: true,
            unopened_layout_viewport: true,
            plot_style_tables: Vec::new(),
            plot_preview: false,
            geo_marker: true,
        }
    }
}

/// A world point projected into a viewport, in device pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ScreenPoint {
    pub x: f64,
    pub y: f64,
    /// Distance along the view direction. Larger values are closer to the camera.
    pub depth: f64,
}

/// Orthographic camera. Pan, zoom, and orbit change this and do not recompile.
#[derive(Debug, Clone, PartialEq)]
pub struct View {
    pub target: Vector3,
    /// Vertical size of the view, in drawing units.
    pub height: f64,
    /// Roll about the view direction. Positive roll turns the model clockwise,
    /// matching a paper viewport's twist.
    pub twist: f64,
    /// From the target toward the camera. `(0, 0, 1)` is the plan view.
    /// Paper viewports use this same axis and the same twist sense.
    pub direction: Vector3,
    /// `None` keeps the style `compile` resolved from the drawing.
    pub visual_style: Option<Handle>,
}

impl Default for View {
    fn default() -> Self {
        Self {
            target: Vector3::ZERO,
            height: 1.0,
            twist: 0.0,
            direction: Vector3::UNIT_Z,
            visual_style: None,
        }
    }
}

impl View {
    /// Frame `scene` with a small margin. `width_px` and `height_px` preserve
    /// the viewport aspect.
    ///
    /// Rays and construction lines have no extents
    /// ([`DrawPath::Infinite`] strokes are left out of
    /// [`Scene::bounds_min_max`]). A scene that holds nothing else is framed
    /// on their base points instead, so that the lines cross the picture: a
    /// single base point gets a view one unit high around it.
    pub fn zoom_extents(scene: &Scene, width_px: u32, height_px: u32) -> Self {
        if let Some((min, max)) = scene.bounds_min_max() {
            return Self::plan_of(min, max, width_px, height_px);
        }
        let mut bases = scene
            .strokes
            .iter()
            .filter(|stroke| stroke.path == DrawPath::Infinite)
            .filter_map(infinite_base)
            .filter(|point| point.x.is_finite() && point.y.is_finite() && point.z.is_finite());
        let Some(first) = bases.next() else {
            return Self::default();
        };
        let (min, max) = bases.fold((first, first), |(min, max), point| {
            (
                Vector3::new(min.x.min(point.x), min.y.min(point.y), min.z.min(point.z)),
                Vector3::new(max.x.max(point.x), max.y.max(point.y), max.z.max(point.z)),
            )
        });
        let mut view = Self::plan_of(min, max, width_px, height_px);
        if (max.x - min.x).abs() <= 1e-9 && (max.y - min.y).abs() <= 1e-9 {
            view.height = 1.0;
        }
        view
    }

    /// Frame the paper of a layout ([`Scene::paper`]) with a small margin,
    /// whatever lies beside the sheet. A scene without a paper (model space,
    /// a layout without a paper size) is framed like
    /// [`Self::zoom_extents`].
    pub fn zoom_paper(scene: &Scene, width_px: u32, height_px: u32) -> Self {
        let Some(paper) = scene.paper else {
            return Self::zoom_extents(scene, width_px, height_px);
        };
        Self::plan_of(
            Vector3::new(paper.min.x, paper.min.y, 0.0),
            Vector3::new(paper.max.x, paper.max.y, 0.0),
            width_px,
            height_px,
        )
    }

    /// The plan view that shows the box from `min` to `max` with a small
    /// margin in a `width_px` by `height_px` picture.
    fn plan_of(min: Vector3, max: Vector3, width_px: u32, height_px: u32) -> Self {
        let width = (max.x - min.x).abs();
        let depth = (max.y - min.y).abs();
        let aspect = if height_px == 0 {
            1.0
        } else {
            width_px.max(1) as f64 / height_px as f64
        };
        let height = (depth.max(width / aspect) * 1.05).max(1e-6);
        Self {
            target: Vector3::new(
                (min.x + max.x) * 0.5,
                (min.y + max.y) * 0.5,
                (min.z + max.z) * 0.5,
            ),
            height,
            twist: 0.0,
            direction: Vector3::UNIT_Z,
            visual_style: None,
        }
    }

    /// Unit vector from the target toward the camera. A zero direction is the
    /// plan view.
    pub fn toward_camera(&self) -> Vector3 {
        if self.direction.length_squared() > 1e-18 {
            self.direction.normalize()
        } else {
            Vector3::UNIT_Z
        }
    }

    /// Screen axes. `right` is +X on screen, `up` is +Y on screen, and
    /// `toward_camera` points from the target to the camera.
    pub fn basis(&self) -> (Vector3, Vector3, Vector3) {
        let normal = self.toward_camera();
        let (x_dir, y_dir) = view_reference_axes(normal);
        let (sin, cos) = self.twist.sin_cos();
        let right = x_dir * cos + y_dir * sin;
        let up = x_dir * (-sin) + y_dir * cos;
        (right, up, normal)
    }

    /// Project a world point into a `width_px` by `height_px` viewport.
    pub fn project(&self, point: Vector3, width_px: u32, height_px: u32) -> ScreenPoint {
        let width = width_px.max(1) as f64;
        let height = height_px.max(1) as f64;
        let (right, up, normal) = self.basis();
        let delta = point - self.target;
        let world_height = self.height.max(1e-9);
        let world_width = world_height * width / height;
        ScreenPoint {
            x: width * 0.5 + right.dot(&delta) / world_width * width,
            y: height * 0.5 - up.dot(&delta) / world_height * height,
            depth: normal.dot(&delta),
        }
    }

    /// Frame `scene` on the current direction and twist.
    pub fn frame(&mut self, scene: &Scene, width_px: u32, height_px: u32) {
        let Some((min, max)) = scene.bounds_min_max() else {
            return;
        };
        let center = (min + max) * 0.5;
        let (right, up, _) = self.basis();
        let mut min_u = f64::INFINITY;
        let mut max_u = f64::NEG_INFINITY;
        let mut min_v = f64::INFINITY;
        let mut max_v = f64::NEG_INFINITY;
        for x in [min.x, max.x] {
            for y in [min.y, max.y] {
                for z in [min.z, max.z] {
                    let delta = Vector3::new(x, y, z) - center;
                    let u = delta.dot(&right);
                    let v = delta.dot(&up);
                    min_u = min_u.min(u);
                    max_u = max_u.max(u);
                    min_v = min_v.min(v);
                    max_v = max_v.max(v);
                }
            }
        }
        let aspect = if height_px == 0 {
            1.0
        } else {
            width_px.max(1) as f64 / height_px as f64
        };
        let span_u = max_u - min_u;
        let span_v = max_v - min_v;
        self.target = center;
        self.height = (span_v.max(span_u / aspect) * 1.05).max(1e-6);
    }

    /// Turntable orbit. Positive `yaw` moves the camera from +X toward +Y.
    /// Positive `pitch` rotates about the camera's right axis, lowering a
    /// front camera toward the bottom view.
    pub fn orbit(&mut self, yaw: f64, pitch: f64) {
        if yaw == 0.0 && pitch == 0.0 {
            return;
        }
        let (mut right, _, mut direction) = self.basis();
        if yaw != 0.0 {
            direction = rotate_around(direction, Vector3::UNIT_Z, yaw);
            right = rotate_around(right, Vector3::UNIT_Z, yaw);
        }
        if pitch != 0.0 {
            direction = rotate_around(direction, right, pitch);
        }
        self.set_frame(direction, right);
    }

    /// Snap to a view direction and clear the roll, as a ViewCube face does.
    pub fn look_along(&mut self, direction: Vector3) {
        let direction = direction.normalize();
        if direction.length_squared() == 0.0 {
            return;
        }
        self.direction = direction;
        self.twist = 0.0;
    }

    fn set_frame(&mut self, direction: Vector3, right: Vector3) {
        let direction = direction.normalize();
        if direction.length_squared() == 0.0 {
            return;
        }
        let mut right = right - direction * direction.dot(&right);
        if right.length_squared() < 1e-16 {
            right = direction.cross(&Vector3::UNIT_Z);
            if right.length_squared() < 1e-16 {
                right = direction.cross(&Vector3::UNIT_Y);
            }
        }
        let right = right.normalize();
        self.direction = direction;
        self.twist = twist_for(direction, right);
    }
}

/// The base point of a ray or construction line stroke: a ray starts at it
/// (two points), a construction line passes through it (three points, the
/// base in the middle).
fn infinite_base(stroke: &Stroke) -> Option<Vector3> {
    match stroke.points.as_slice() {
        [_, base, _] => Some(*base),
        [base, ..] => Some(*base),
        [] => None,
    }
}

fn view_reference_axes(normal: Vector3) -> (Vector3, Vector3) {
    let axes = Matrix3::arbitrary_axis(normal);
    let x_dir = Vector3::new(axes.m[0][0], axes.m[1][0], axes.m[2][0]);
    let y_dir = Vector3::new(axes.m[0][1], axes.m[1][1], axes.m[2][1]);
    (x_dir, y_dir)
}

fn twist_for(direction: Vector3, right: Vector3) -> f64 {
    let (x_dir, y_dir) = view_reference_axes(direction);
    right.dot(&y_dir).atan2(right.dot(&x_dir))
}

fn rotate_around(vector: Vector3, axis: Vector3, angle: f64) -> Vector3 {
    let axis = axis.normalize();
    if axis.length_squared() == 0.0 || angle == 0.0 {
        return vector;
    }
    let (sin, cos) = angle.sin_cos();
    vector * cos + axis.cross(&vector) * sin + axis * (axis.dot(&vector) * (1.0 - cos))
}

/// Resolve `doc` into a display list.
///
/// [`CompileOptions::space`] selects model space or a named layout. A layout
/// is compiled in paper coordinates. Paper entities are drawn where they sit.
/// Each viewport window receives model space, scaled, twisted, and clipped.
pub fn compile(doc: &CadDocument, options: &CompileOptions) -> Scene {
    compile::compile(doc, options)
}

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_fill;
#[cfg(test)]
mod annotation_tests;
