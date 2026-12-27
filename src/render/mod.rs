//! Display compiler for an AutoCAD-style view of a [`CadDocument`](crate::CadDocument).
//!
//! `compile` resolves visual style, layer color, linetype, and block inserts
//! into a camera-independent [`Scene`]. The `gpu` feature adds `Renderer`, which
//! draws that scene with wgpu.
//!
//! Every built-in AutoCAD visual style has a recipe in [`StandardVisualStyle`].
//! A viewport render mode selects one of the seven classic modes. A named
//! [`VisualStyle`](crate::objects::VisualStyle) object selects the rest,
//! including Realistic, Conceptual, Shades of Gray, Sketchy, and X-Ray.
//! A custom style uses the object's face and edge fields.
//!
//! Text styles whose SHX or TrueType file is not available are drawn with
//! [`acadrust_shx`], an original single-stroke font. Shape-file styles are
//! left unresolved. The [advance table](#stroke-font-advances) lists every
//! glyph, the Unicode scalar the renderer uses to select it, and the
//! `data-advance` width used when that glyph is drawn in an SVG sheet.

#![doc = include_str!("stroke_advances.md")]

mod annotation;
#[cfg(feature = "render")]
mod bitmap;
mod clip;
mod compile;
mod curves;
mod dash;
mod external;
#[cfg(feature = "gpu")]
mod gpu;
mod hatch_fill;
mod metafile;
mod pdf_page;
mod scene;
mod sheet;
mod shx;
mod stroke_font;
mod style;
mod tess;
mod text_draw;
#[cfg(feature = "gpu")]
mod ttf_atlas;
mod visual_style;
mod xref;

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
    /// A patterned curve stays one [`Stroke`] whose [`Stroke::pattern`]
    /// describes the dashes, for a renderer that draws them itself: a long
    /// dashed line costs two vertices instead of two per dash. The pattern is
    /// fitted as in `Cut` and [`pattern_runs`] gives the same runs.
    ///
    /// Complex linetypes (text or shapes) and patterns too dense to draw are
    /// emitted as in `Cut`. The `gpu` feature's renderer does not read the
    /// pattern and draws such strokes solid.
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
    pub font_dirs: Vec<std::path::PathBuf>,
    /// Font files supplied directly by the caller. The name is matched
    /// against a text style's font filename, which lets browser callers use
    /// uploaded SHX/SHP data without a filesystem.
    pub font_files: Vec<(String, Vec<u8>)>,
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
    /// An xref with no matching file is skipped with reason
    /// `unresolved xref`. One whose file cannot be read, that refers back to
    /// itself, that is nested too deep or past the drawing limit, or a nested
    /// overlay, is skipped with a reason that says so.
    pub xref_files: Vec<(String, Vec<u8>)>,
    pub resource_dirs: Vec<std::path::PathBuf>,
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
    /// anyway) is drawn as a light fill of its area instead and listed in
    /// [`Scene::fallbacks`], so one hatch cannot overshoot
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
    /// Cut the dashes into strokes (the default), or keep each patterned
    /// curve whole with a description of its pattern ([`LinetypeMode`]).
    pub linetype_mode: LinetypeMode,
}

/// [`SkippedEntity::reason`] of the entry `compile` adds when it stops at
/// [`CompileOptions::max_vertices`].
pub const VERTEX_BUDGET_EXCEEDED: &str = "vertex budget exceeded";

impl Default for CompileOptions {
    fn default() -> Self {
        Self {
            font_dirs: Vec::new(),
            font_files: Vec::new(),
            xref_files: Vec::new(),
            resource_dirs: Vec::new(),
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
    pub fn zoom_extents(scene: &Scene, width_px: u32, height_px: u32) -> Self {
        let Some((min, max)) = scene.bounds_min_max() else {
            return Self::default();
        };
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
mod annotation_tests;
