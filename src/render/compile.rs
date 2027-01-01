//! Walk a drawing into a [`Scene`](super::Scene).

use std::collections::{HashMap, HashSet};

use crate::document::CadDocument;
use crate::entities::{EntityType, Insert, LwPolyline, Text};
use crate::types::{Handle, Matrix3, Matrix4, Transform, Vector2, Vector3};

use super::curves::{
    arc_curve, arc_points, boundary_curves, bulge_curve, circle_curve, circle_points, curve_ends,
    ellipse_curve, ellipse_points, extract_range, fan_triangles, map_curve, path_length,
    point_at_distance, point_chains, sample_curve, spline_curves, spline_points, transform_curve,
};
use super::dash::{fit_runs, fit_stretch, polyline_length, runs_on_segments, Run, SegmentPiece};
use super::scene::{
    Curve, DrawPath, EntityRef, FallbackEntry, Scene, SkippedEntity, Stroke, StrokePattern,
};
use super::style::{layer_is_hidden, layer_is_not_plotted, pattern_elements, resolve_style, Frame, StyleCache};
use super::visual_style;
use super::CompileOptions;

pub(crate) fn compile(doc: &CadDocument, options: &CompileOptions) -> Scene {
    let mut visual = visual_style::resolve(doc, &options.visual_style);
    if let Some(linetypes) = options.linetypes {
        visual.linetypes = linetypes;
    }
    let block = match &options.space {
        super::DisplaySpace::Model => Some("*Model_Space".to_string()),
        super::DisplaySpace::Layout(name) => super::sheet::layout_block_name(doc, name),
    };
    let Some(block) = block else {
        let mut scene = blank_scene(doc, options, visual, false);
        let name = match &options.space {
            super::DisplaySpace::Layout(name) => name.clone(),
            super::DisplaySpace::Model => "Model".to_string(),
        };
        scene.skipped.push(SkippedEntity {
            kind: "Layout".to_string(),
            reason: format!("layout {name} was not found"),
            source: EntityRef {
                handle: Handle::NULL,
                insert_path: std::sync::Arc::from([]),
            },
        });
        return scene;
    };
    let sheet = super::sheet::is_sheet_block(&block);
    let viewports_first = match &options.space {
        super::DisplaySpace::Layout(name) => sheet && super::sheet::draws_viewports_first(doc, name),
        super::DisplaySpace::Model => false,
    };
    let scene = blank_scene(doc, options, visual, sheet);
    let visual = scene.visual_style.clone();
    let xrefs = super::xref::load(doc, &options.xref_files);
    let mut compiler = Compiler {
        doc,
        doc_id: 0,
        xrefs: &xrefs,
        other_docs: HashMap::new(),
        scene,
        visual,
        stack: HashSet::new(),
        font_dirs: &options.font_dirs,
        font_files: &options.font_files,
        resource_dirs: &options.resource_dirs,
        fonts: HashMap::new(),
        #[cfg(feature = "render")]
        ttf_fonts: HashMap::new(),
        sheet,
        viewports_first,
        pattern_scale: 1.0,
        annotation: None,
        annotative_blocks: HashMap::new(),
        block_scale: 1.0,
        viewport_frozen: HashSet::new(),
        sort_tables: sort_tables_by_owner(doc),
        solid_style: options.solid_style,
        chord_tolerance: options.chord_tolerance,
        include_hidden_layers: options.include_hidden_layers,
        skip_non_plot_layers: options.skip_non_plot_layers,
        linetypes: options.linetypes,
        curve_samples: options.curve_samples,
        active_transform: Transform::identity(),
        budget: options.max_vertices.map(VertexBudget::new),
        max_hatch_pattern_lines: options.max_hatch_pattern_lines,
        model_bounds: Vec::new(),
        measuring: false,
        decorated_sources: Vec::new(),
        viewport_cull: None,
        model_viewports: 0,
        current_viewport: None,
        template_viewports: if sheet { template_viewports(doc, &block) } else { HashSet::new() },
        styles: StyleCache::default(),
        linetype_mode: options.linetype_mode,
        patterns: PatternTable::default(),
        order: 0,
    };
    compiler.walk_block(&block, &Frame::model(), &Transform::identity(), &[]);
    let mut scene = compiler.scene;
    scene.patterns = compiler.patterns.elements;
    scene
}

/// Template viewports of the drawing views on sheet `block`. A drawing view
/// has a border (`ViewBorder`) and two viewports with its rectangle: the
/// active one, the real camera the border names, and a template looking at
/// the source model from above. AutoCAD draws the active one only.
fn template_viewports(doc: &CadDocument, block: &str) -> HashSet<Handle> {
    let entities: Vec<&EntityType> = doc.entities_in_block(block).collect();
    let borders: Vec<&crate::entities::ViewBorder> = entities
        .iter()
        .filter_map(|entity| match entity {
            EntityType::ViewBorder(border) => Some(border.as_ref()),
            _ => None,
        })
        .collect();
    if borders.is_empty() {
        return HashSet::new();
    }
    let close = |a: f64, b: f64| (a - b).abs() <= 1e-6 * (1.0 + a.abs().max(b.abs()));
    entities
        .iter()
        .filter_map(|entity| match entity {
            EntityType::Viewport(viewport) => Some(viewport),
            _ => None,
        })
        .filter(|viewport| {
            borders.iter().any(|border| {
                border.active_viewport != viewport.common.handle
                    && close(border.max[0] - border.min[0], viewport.width)
                    && close(border.max[1] - border.min[1], viewport.height)
                    && close((border.min[0] + border.max[0]) / 2.0, viewport.center.x)
                    && close((border.min[1] + border.max[1]) / 2.0, viewport.center.y)
            })
        })
        .map(|viewport| viewport.common.handle)
        .collect()
}

/// Cuts a ring at its proper self-crossings (two non-adjacent segments that
/// cross strictly inside both) into simple rings: a bow tie gives its two
/// triangles. Recursion is bounded; a pathological ring is kept as it is.
fn split_self_crossings(ring: &[Vector2], depth: usize) -> Vec<Vec<Vector2>> {
    let n = ring.len();
    if !(4..=4096).contains(&n) || depth > 32 {
        return vec![ring.to_vec()];
    }
    for i in 0..n {
        let (a, b) = (ring[i], ring[(i + 1) % n]);
        for j in i + 2..n {
            if i == 0 && j == n - 1 {
                continue;
            }
            let (c, d) = (ring[j], ring[(j + 1) % n]);
            if let Some(p) = proper_crossing(a, b, c, d) {
                // The crossing goes last: the nesting test samples the first
                // vertex, which must not lie on the other lobe.
                let mut first = ring[i + 1..=j].to_vec();
                first.push(p);
                let mut second = ring[j + 1..].to_vec();
                second.extend_from_slice(&ring[..=i]);
                second.push(p);
                let mut out = split_self_crossings(&first, depth + 1);
                out.extend(split_self_crossings(&second, depth + 1));
                return out;
            }
        }
    }
    vec![ring.to_vec()]
}

/// Crossing point strictly inside both segments `ab` and `cd`.
fn proper_crossing(a: Vector2, b: Vector2, c: Vector2, d: Vector2) -> Option<Vector2> {
    let (r, s) = (b - a, d - c);
    let denominator = r.x * s.y - r.y * s.x;
    if denominator.abs() < 1e-12 {
        return None;
    }
    let q = c - a;
    let t = (q.x * s.y - q.y * s.x) / denominator;
    let u = (q.x * r.y - q.y * r.x) / denominator;
    let eps = 1e-9;
    (t > eps && t < 1.0 - eps && u > eps && u < 1.0 - eps).then(|| a + r * t)
}

/// Translates every edge of a hatch boundary loop by `offset` (OCS).
fn translate_boundary(path: &mut crate::entities::BoundaryPath, offset: Vector2) {
    use crate::entities::BoundaryEdge;
    if offset.x == 0.0 && offset.y == 0.0 {
        return;
    }
    for edge in &mut path.edges {
        match edge {
            BoundaryEdge::Line(line) => {
                line.start = line.start + offset;
                line.end = line.end + offset;
            }
            BoundaryEdge::CircularArc(arc) => arc.center = arc.center + offset,
            BoundaryEdge::EllipticArc(arc) => arc.center = arc.center + offset,
            BoundaryEdge::Spline(spline) => {
                for point in &mut spline.control_points {
                    point.x += offset.x;
                    point.y += offset.y;
                }
                for point in &mut spline.fit_points {
                    *point = *point + offset;
                }
            }
            BoundaryEdge::Polyline(polyline) => {
                // `z` holds the bulge.
                for vertex in &mut polyline.vertices {
                    vertex.x += offset.x;
                    vertex.y += offset.y;
                }
            }
        }
    }
}

/// An external reference whose content is not in this drawing. A block that
/// still names an xref file (a bound or detached reference keeps its path)
/// but holds its own entities is ordinary content and is drawn.
pub(crate) fn is_unresolved_xref(record: &crate::tables::BlockRecord) -> bool {
    (record.flags.is_xref
        || record.flags.is_xref_overlay
        || record.flags.is_external
        || !record.xref_path.is_empty())
        && record.entity_handles.is_empty()
}

fn blank_scene(
    doc: &CadDocument,
    options: &CompileOptions,
    visual: visual_style::ResolvedVisualStyle,
    sheet: bool,
) -> Scene {
    Scene {
        strokes: Vec::new(),
        fills: Vec::new(),
        glyphs: Vec::new(),
        pictures: Vec::new(),
        fallbacks: Vec::new(),
        skipped: Vec::new(),
        fonts: Vec::new(),
        missing_fonts: Vec::new(),
        dash_vertices: 0,
        patterns: Vec::new(),
        visual_style: visual,
        model_lineweight_px_per_mm: options.model_lineweight_px_per_mm,
        sheet_units_per_mm: if sheet {
            super::sheet::units_per_mm(doc.header.measurement)
        } else {
            0.0
        },
    }
}

struct Compiler<'a> {
    /// Drawing being walked: the host, or a loaded xref while its insert is drawn.
    doc: &'a CadDocument,
    /// Id of `doc` in `xrefs`, 0 for the host.
    doc_id: usize,
    /// Drawings of [`CompileOptions::xref_files`](super::CompileOptions::xref_files).
    xrefs: &'a super::xref::XrefSet,
    /// Per-drawing caches of the drawings not being walked, by id.
    other_docs: HashMap<usize, DocCaches<'a>>,
    /// Draw order tables by the block that owns them, for blocks without an
    /// extension dictionary: asked for every insert.
    sort_tables: HashMap<Handle, &'a crate::objects::SortEntitiesTable>,
    scene: Scene,
    /// Current visual style. Mirrors `scene.visual_style` so emitters can read
    /// it without cloning the resolved style for every primitive.
    visual: visual_style::ResolvedVisualStyle,
    stack: HashSet<String>,
    font_dirs: &'a [std::path::PathBuf],
    font_files: &'a [(String, Vec<u8>)],
    resource_dirs: &'a [std::path::PathBuf],
    fonts: HashMap<String, Option<FaceFont>>,
    /// Parsed TrueType fonts, keyed by path. MText layout asks for advances
    /// repeatedly, so parsing the file per call would dominate compile time.
    #[cfg(feature = "render")]
    ttf_fonts: HashMap<std::path::PathBuf, Option<fontdue::Font>>,
    /// Layout tab. Lineweights are paper millimetres, and viewports open model space.
    /// The layout plots its viewports before its own objects.
    viewports_first: bool,
    sheet: bool,
    /// Extra multiplier for linetype lengths. Viewport contents use the
    /// viewport scale when `PSLTSCALE` is off, because the picture is already
    /// in paper units.
    pattern_scale: f64,
    /// Annotation scale of the viewport being drawn.
    annotation: Option<super::annotation::AnnotationView>,
    /// Whether a block holds an annotative object, at any depth, by upper-case name.
    annotative_blocks: HashMap<String, bool>,
    /// Scale of the inserts around the entity being drawn, for its linetype:
    /// a block's linetype is generated in block space, so its dashes, gaps
    /// and mark offsets grow with the insert like the marks themselves (which
    /// are drawn through [`Self::active_transform`]). See [`insert_block_scale`].
    block_scale: f64,
    viewport_frozen: HashSet<Handle>,
    solid_style: super::SolidStyle,
    /// ACIS chord tolerance from [`CompileOptions::chord_tolerance`](super::CompileOptions::chord_tolerance).
    chord_tolerance: Option<f64>,
    /// From [`CompileOptions::include_hidden_layers`](super::CompileOptions::include_hidden_layers).
    include_hidden_layers: bool,
    /// From [`CompileOptions::skip_non_plot_layers`](super::CompileOptions::skip_non_plot_layers).
    skip_non_plot_layers: bool,
    /// Transform of the entity currently being emitted. This lets helpers
    /// that receive already-world-space points still inherit insert scale.
    active_transform: Transform,
    /// From [`CompileOptions::max_vertices`](super::CompileOptions::max_vertices).
    budget: Option<VertexBudget>,
    /// From [`CompileOptions::max_hatch_pattern_lines`](super::CompileOptions::max_hatch_pattern_lines).
    max_hatch_pattern_lines: Option<usize>,
    /// Model-space extents measured from what each top-level model entity
    /// draws, once per visual style a sheet's viewports use (a style decides
    /// what an entity draws: a face can be one edge in wireframe and a whole
    /// fill when shaded). See [`ModelBounds`].
    model_bounds: Vec<MeasuredBounds>,
    /// Set while [`Self::measure_model_bounds`] draws into its scratch scene.
    measuring: bool,
    /// Sources that drew, while measuring, a curve with the text or shapes of
    /// a complex linetype, with how far those reach from the curve (see
    /// [`Self::decoration_reach`]).
    decorated_sources: Vec<(EntityRef, f64)>,
    /// Viewport being drawn. Top-level model entities whose extents land
    /// outside its clip boundary are not drawn at all, instead of drawn then
    /// clipped.
    viewport_cull: Option<ViewportCull>,
    /// Model viewports drawn so far. The first one walks model space whole:
    /// measuring costs one walk, which only pays off from the second viewport.
    model_viewports: usize,
    /// [`CompileOptions::linetypes`](super::CompileOptions::linetypes).
    linetypes: Option<bool>,
    /// [`CompileOptions::curve_samples`](super::CompileOptions::curve_samples).
    curve_samples: bool,
    /// Handle of the viewport whose model view is being drawn.
    current_viewport: Option<Handle>,
    /// Template viewports of the drawing views of the sheet: drawn by
    /// AutoCAD only through the active viewport their border names.
    template_viewports: HashSet<Handle>,
    /// Resolved styles shared by the primitives that use them.
    styles: StyleCache,
    /// [`CompileOptions::linetype_mode`](super::CompileOptions::linetype_mode).
    linetype_mode: super::LinetypeMode,
    /// Patterns of the strokes kept whole, moved to [`Scene::patterns`] at the
    /// end. Held here rather than in the scene, so the scratch scene of
    /// [`Self::measure_model_bounds`] cannot shift the indices.
    patterns: PatternTable,
    /// Rank of the entity being drawn, see [`Stroke::order`]. Raised by one each
    /// time [`Self::draw`] starts an entity, and not while measuring (the
    /// scratch scene is thrown away, and ranks must not depend on how many
    /// viewports measured).
    order: u32,
}

/// [`Scene::patterns`] being built, each element list stored once.
#[derive(Default)]
struct PatternTable {
    elements: Vec<Vec<f64>>,
    index: HashMap<Vec<u64>, u32>,
}

/// A TEXT justified to its middle or bottom also saves where its baseline
/// starts (the insertion point), as worked out from the font's own middle and
/// descenders. Stand it there instead of measuring again, when what is saved
/// can be a baseline: near the alignment point and not on it.
fn use_saved_baseline(label: &mut super::text_draw::GlyphLabel<'_>) {
    const MIDDLE: u8 = 4;
    if !label.use_alignment
        || (label.vertical == 0 && label.horizontal != MIDDLE)
        || label.backward
        || label.upside_down
    {
        return;
    }
    let up = Matrix3::rotation_z(label.rotation) * Vector3::UNIT_Y;
    let saved = label.insertion - label.alignment;
    let rise = saved.dot(&up);
    if saved.length() < 1e-9 || rise.abs() > 1.5 * label.height.abs() {
        return;
    }
    label.alignment = label.alignment + up * rise;
    label.vertical = 0;
    if label.horizontal == MIDDLE {
        label.horizontal = 1;
    }
}

impl PatternTable {
    fn intern(&mut self, elements: &[f64]) -> u32 {
        let key: Vec<u64> = elements.iter().map(|element| element.to_bits()).collect();
        let next = self.elements.len() as u32;
        let index = *self.index.entry(key).or_insert(next);
        if index == next {
            self.elements.push(elements.to_vec());
        }
        index
    }
}

/// Running vertex count against [`CompileOptions::max_vertices`](super::CompileOptions::max_vertices).
///
/// Counts are taken incrementally from where the previous check stopped, so
/// checking before every entity stays linear. A viewport's picture is counted
/// as it is drawn, then recounted once clipped to its window (see
/// `draw_viewport`), so a sheet is charged for what it keeps.
#[derive(Clone)]
struct VertexBudget {
    max: usize,
    counted: usize,
    strokes: usize,
    fills: usize,
    pictures: usize,
    exceeded: bool,
}

impl VertexBudget {
    fn new(max: usize) -> Self {
        Self {
            max,
            counted: 0,
            strokes: 0,
            fills: 0,
            pictures: 0,
            exceeded: false,
        }
    }

    /// `true` once `scene` holds more than `max` vertices.
    fn spent(&mut self, scene: &Scene) -> bool {
        if self.exceeded {
            return true;
        }
        self.strokes = self.strokes.min(scene.strokes.len());
        self.fills = self.fills.min(scene.fills.len());
        self.pictures = self.pictures.min(scene.pictures.len());
        self.counted += scene.strokes[self.strokes..]
            .iter()
            .map(|stroke| stroke.points.len())
            .sum::<usize>()
            + scene.fills[self.fills..]
                .iter()
                .map(|fill| fill.triangles.len())
                .sum::<usize>()
            + scene.pictures[self.pictures..]
                .iter()
                .map(|picture| picture.triangles.len())
                .sum::<usize>();
        self.strokes = scene.strokes.len();
        self.fills = scene.fills.len();
        self.pictures = scene.pictures.len();
        self.exceeded = self.counted > self.max;
        self.exceeded
    }
}

/// A viewport's model-to-paper map and the paper box of its clip boundary.
struct ViewportCull {
    /// Index in [`Compiler::model_bounds`] of the extents to test against.
    bounds: usize,
    to_paper: Transform,
    /// Images of the model axes under the linear part of `to_paper`.
    axes: [Vector3; 3],
    low: Vector2,
    high: Vector2,
}

/// Extents of top-level model entities: `(h, h)` for the top-level entity
/// `h`, and `(insert, child)` for each entity of a top-level insert's block
/// (all array cells together; the attributes of a nested insert count with
/// that insert). Entities that draw nothing are absent; an entity that may
/// draw outside any box it measures has [`UNBOUNDED`] and is never culled.
type ModelBounds = HashMap<(Handle, Handle), (Vector3, Vector3)>;

/// Extents measured under one visual style.
struct MeasuredBounds {
    visual: visual_style::ResolvedVisualStyle,
    /// Linetype pattern scale while measuring. The text and shapes of a
    /// complex linetype grow with it.
    pattern_scale: f64,
    boxes: ModelBounds,
    /// For keys whose entities draw complex linetype text or shapes: how far
    /// those reach beyond the curve, measured under `pattern_scale` with no
    /// viewport transform.
    reach: HashMap<(Handle, Handle), f64>,
}

/// Box of an entity that must not be culled: its centre is not finite, which
/// the culling test reads as "may be visible".
const UNBOUNDED: (Vector3, Vector3) = (
    Vector3 {
        x: f64::NEG_INFINITY,
        y: f64::NEG_INFINITY,
        z: f64::NEG_INFINITY,
    },
    Vector3 {
        x: f64::INFINITY,
        y: f64::INFINITY,
        z: f64::INFINITY,
    },
);

/// A resolved TrueType font. `path` is empty when the bytes came from
/// `CompileOptions::font_files`; `name` is the lower-case file name.
#[derive(Clone)]
struct TtfRef {
    name: String,
    path: std::path::PathBuf,
}

#[cfg(feature = "render")]
impl TtfRef {
    fn cache_key(&self) -> std::path::PathBuf {
        if self.path.as_os_str().is_empty() {
            std::path::PathBuf::from(format!("memory:{}", self.name))
        } else {
            self.path.clone()
        }
    }
}

/// What the compiler keeps per drawing, swapped out while another drawing
/// (a loaded xref) is walked.
#[derive(Default)]
struct DocCaches<'a> {
    /// `None` until the drawing is first walked.
    sort_tables: Option<HashMap<Handle, &'a crate::objects::SortEntitiesTable>>,
    /// Keyed by text style name, which only means something in its drawing.
    fonts: HashMap<String, Option<FaceFont>>,
    /// Block names, of this drawing, being drawn.
    stack: HashSet<String>,
}

enum FaceFont {
    Shape(super::shx::ShapeFont),
    TrueType(TtfRef),
}

enum PreparedLabel {
    Strokes(Vec<Vec<Vector3>>),
    TrueType(TtfRef),
}

fn is_ttf_name(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    [".ttf", ".ttc", ".otf"]
        .iter()
        .any(|ext| lower.ends_with(ext))
}

fn lower_file_name(name: &str) -> String {
    std::path::Path::new(name)
        .file_name()
        .map(|file| file.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_else(|| name.to_ascii_lowercase())
}

impl<'a> Compiler<'a> {
    /// Walk drawing `id` of `xrefs` from now on, until [`Self::leave_doc`]
    /// gets back the caches this returns.
    fn enter_doc(&mut self, id: usize) -> (&'a CadDocument, usize, DocCaches<'a>) {
        let doc = self.xrefs.doc(id);
        let caches = self.other_docs.remove(&id).unwrap_or_default();
        let sort_tables = caches.sort_tables.unwrap_or_else(|| sort_tables_by_owner(doc));
        let saved = DocCaches {
            sort_tables: Some(std::mem::replace(&mut self.sort_tables, sort_tables)),
            fonts: std::mem::replace(&mut self.fonts, caches.fonts),
            stack: std::mem::replace(&mut self.stack, caches.stack),
        };
        let previous = (std::mem::replace(&mut self.doc, doc), std::mem::replace(&mut self.doc_id, id));
        (previous.0, previous.1, saved)
    }

    fn leave_doc(&mut self, (doc, id, saved): (&'a CadDocument, usize, DocCaches<'a>)) {
        let caches = DocCaches {
            sort_tables: Some(std::mem::replace(&mut self.sort_tables, saved.sort_tables.unwrap_or_default())),
            fonts: std::mem::replace(&mut self.fonts, saved.fonts),
            stack: std::mem::replace(&mut self.stack, saved.stack),
        };
        self.other_docs.insert(self.doc_id, caches);
        self.doc = doc;
        self.doc_id = id;
    }

    /// The nested inserts of the block of `entity`, a top-level insert, that
    /// own each attribute handle, and those whose attributes cannot be told
    /// apart (see [`attribute_owners`]). The block of a loaded xref is the
    /// model space of its drawing.
    fn attribute_owners(&self, entity: &EntityType) -> (HashMap<Handle, Handle>, Vec<Handle>) {
        let EntityType::Insert(insert) = entity else {
            return (HashMap::new(), Vec::new());
        };
        let Some(record) = self.doc.block_records.get(&insert.block_name) else {
            return (HashMap::new(), Vec::new());
        };
        if is_unresolved_xref(record) {
            if let Some(super::xref::XrefLink::Loaded(id)) = self.xrefs.link(self.doc_id, &insert.block_name) {
                let doc = self.xrefs.doc(*id);
                if let Some(model) = doc.block_records.get("*Model_Space") {
                    return attribute_owners(doc, model);
                }
            }
        }
        attribute_owners(self.doc, record)
    }
}

impl Compiler<'_> {
    fn walk_block(
        &mut self,
        name: &str,
        frame: &Frame,
        transform: &Transform,
        path: &[Handle],
    ) {
        let Some(record) = self.doc.block_records.get(name) else {
            return;
        };
        if is_unresolved_xref(record) {
            return;
        }
        let key = name.to_ascii_lowercase();
        if !self.stack.insert(key.clone()) {
            return;
        }
        let mut handles = self.ordered_handles(record);
        if self.viewports_first && path.is_empty() && key != "*model_space" {
            // "Plot paper space last": every window goes down first, then the
            // paper's own objects over them, each set keeping its draw order.
            handles.sort_by_key(|h| !matches!(self.doc.get_entity(*h), Some(EntityType::Viewport(_))));
        }
        let cull = path.is_empty() && key == "*model_space";
        let top_model = path.is_empty() && key == "*model_space";
        for handle in handles {
            if cull && self.outside_viewport(handle) && !(self.annotation.is_some() && self.holds_annotative(handle)) {
                continue;
            }
            let Some(entity) = self.doc.get_entity(handle) else {
                continue;
            };
            if top_model && !self.shows_drawing_view(entity) {
                continue;
            }
            self.draw(entity, frame, transform, path);
        }
        self.stack.remove(&key);
    }

    /// `true` once the vertex budget is spent. The first time, records one
    /// [`VERTEX_BUDGET_EXCEEDED`](super::VERTEX_BUDGET_EXCEEDED) entry for
    /// `entity`.
    fn budget_spent(&mut self, entity: &EntityType, source: &EntityRef) -> bool {
        let Some(budget) = self.budget.as_mut() else {
            return false;
        };
        let reported = budget.exceeded;
        if !budget.spent(&self.scene) {
            return false;
        }
        if !reported {
            self.scene.skipped.push(SkippedEntity {
                kind: kind_of(entity).to_string(),
                reason: super::VERTEX_BUDGET_EXCEEDED.to_string(),
                source: source.clone(),
            });
        }
        true
    }

    /// A drawing view (an insert of model documentation, `view_rep_handle`)
    /// shows only through the viewport it names: neither in model space nor
    /// through another viewport. Model space reports it as skipped.
    fn shows_drawing_view(&mut self, entity: &EntityType) -> bool {
        let EntityType::Insert(insert) = entity else {
            return true;
        };
        let Some(view) = insert.view_rep_handle.filter(|handle| !handle.is_null()) else {
            return true;
        };
        if self.current_viewport == Some(view) {
            return true;
        }
        if !self.sheet {
            self.scene.skipped.push(SkippedEntity {
                kind: "Insert".to_string(),
                reason: "drawing view shows only in its layout viewport".to_string(),
                source: EntityRef {
                    handle: insert.common.handle,
                    insert_path: std::sync::Arc::from([]),
                },
            });
        }
        false
    }

    /// Whether `handle` is an annotative object, or an insert of a block that
    /// holds one: its measured extents are those of the stored representations.
    fn holds_annotative(&mut self, handle: Handle) -> bool {
        let doc = self.doc;
        match doc.get_entity(handle) {
            Some(EntityType::Insert(insert)) => self.block_holds_annotative(&insert.block_name),
            Some(entity) => !super::annotation::representations(doc, entity).is_empty(),
            None => false,
        }
    }

    fn block_holds_annotative(&mut self, name: &str) -> bool {
        let key = name.to_uppercase();
        if let Some(known) = self.annotative_blocks.get(&key) {
            return *known;
        }
        // In place first, so a block that inserts itself ends the walk.
        self.annotative_blocks.insert(key.clone(), false);
        let doc = self.doc;
        let held = doc.block_records.get(name).is_some_and(|record| {
            record.entity_handles.iter().any(|h| self.holds_annotative(*h))
        });
        self.annotative_blocks.insert(key, held);
        held
    }

    /// `true` when the viewport being drawn cannot show `handle`, a top-level
    /// model entity: its measured extents, mapped to paper, miss the paper box
    /// of the viewport's clip boundary.
    fn outside_viewport(&self, handle: Handle) -> bool {
        self.measured_outside_viewport((handle, handle))
    }

    /// [`Self::outside_viewport`] for `child`, an entity of the block of the
    /// top-level insert `insert`. A model often sits in one big insert (a bound
    /// reference), which the top-level test alone cannot skip.
    fn child_outside_viewport(&self, insert: Handle, child: Handle) -> bool {
        self.measured_outside_viewport((insert, child))
    }

    fn measured_outside_viewport(&self, key: (Handle, Handle)) -> bool {
        let Some(cull) = &self.viewport_cull else {
            return false;
        };
        let Some(measured) = self.model_bounds.get(cull.bounds) else {
            return false;
        };
        let Some(&(min, max)) = measured.boxes.get(&key) else {
            return false;
        };
        // Paper box of the model box: centre mapped, half extents through the
        // absolute linear part (exact for an affine map).
        let center = cull.to_paper.apply((min + max) * 0.5);
        let half = (max - min) * 0.5;
        let reach_x = cull.axes[0].x.abs() * half.x
            + cull.axes[1].x.abs() * half.y
            + cull.axes[2].x.abs() * half.z;
        let reach_y = cull.axes[0].y.abs() * half.x
            + cull.axes[1].y.abs() * half.y
            + cull.axes[2].y.abs() * half.z;
        // Complex linetype marks around the curve, in paper units: offsets
        // and text drawn without a glyph transform keep their measured size
        // on paper, shapes scale with the viewport. Both grow with the
        // pattern scale.
        let decoration = match measured.reach.get(&key) {
            Some(&reach) => {
                let viewport_scale = cull
                    .axes
                    .iter()
                    .map(|axis| axis.length())
                    .fold(0.0, f64::max);
                let pattern = if measured.pattern_scale.abs() > 1e-12 {
                    self.pattern_scale.abs() / measured.pattern_scale.abs()
                } else {
                    f64::INFINITY
                };
                reach * pattern * viewport_scale.max(1.0)
            }
            None => 0.0,
        };
        let reach_x = reach_x + decoration;
        let reach_y = reach_y + decoration;
        if !(center.x.is_finite()
            && center.y.is_finite()
            && reach_x.is_finite()
            && reach_y.is_finite())
        {
            return false;
        }
        let (low, high) = (cull.low, cull.high);
        let slack = 1e-9 * (high.x - low.x).abs().max((high.y - low.y).abs()).max(1.0);
        center.x + reach_x < low.x - slack
            || center.x - reach_x > high.x + slack
            || center.y + reach_y < low.y - slack
            || center.y - reach_y > high.y + slack
    }

    /// Measure [`Self::model_bounds`] for the current visual style, from the
    /// second model viewport of a sheet on: draw each top-level model entity
    /// alone into a scratch scene and keep the extents of what it emitted.
    /// Returns the index of those extents, `None` while already measuring.
    /// Font lookups made here are forgotten, so the scene records exactly the
    /// fonts of what the viewports draw.
    fn measure_model_bounds(&mut self) -> Option<usize> {
        if self.measuring {
            return None;
        }
        if let Some(index) = self
            .model_bounds
            .iter()
            .position(|measured| measured.visual == self.visual)
        {
            return Some(index);
        }
        let mut bounds = HashMap::new();
        let mut reach: HashMap<(Handle, Handle), f64> = HashMap::new();
        let Some(record) = self.doc.block_records.get("*Model_Space") else {
            self.model_bounds.push(MeasuredBounds {
                visual: self.visual.clone(),
                pattern_scale: self.pattern_scale,
                boxes: bounds,
                reach,
            });
            return Some(self.model_bounds.len() - 1);
        };
        let handles = self.ordered_handles(record);
        let scratch = Scene {
            strokes: Vec::new(),
            fills: Vec::new(),
            glyphs: Vec::new(),
            pictures: Vec::new(),
            fallbacks: Vec::new(),
            skipped: Vec::new(),
            fonts: Vec::new(),
            missing_fonts: Vec::new(),
            dash_vertices: 0,
            patterns: Vec::new(),
            visual_style: self.scene.visual_style.clone(),
            model_lineweight_px_per_mm: self.scene.model_lineweight_px_per_mm,
            sheet_units_per_mm: self.scene.sheet_units_per_mm,
        };
        let saved_scene = std::mem::replace(&mut self.scene, scratch);
        let saved_budget = self.budget.take();
        let measure_max = saved_budget.as_ref().map(|budget| budget.max);
        let known_fonts: HashSet<String> = self.fonts.keys().cloned().collect();
        // Fonts looked up inside xrefs while measuring, like the drawing's own,
        // are looked up again when drawn, so their misses reach the scene.
        let known_xref_fonts: HashMap<usize, HashSet<String>> = self
            .other_docs
            .iter()
            .map(|(id, caches)| (*id, caches.fonts.keys().cloned().collect()))
            .collect();
        // Measured with every layer thawed: an entity frozen in the viewport
        // that triggers the measure may show in the next one.
        let saved_frozen = std::mem::take(&mut self.viewport_frozen);
        // Curves are measured continuous (see `Self::measured_marks`): dashes
        // do not move a curve's extents, and the viewport's pattern scale,
        // applied here to model units, would cut every dashed curve into
        // thousands of strokes for nothing.
        self.measuring = true;
        let saved_block_scale = std::mem::replace(&mut self.block_scale, 1.0);
        self.stack.insert("*model_space".to_string());
        for handle in handles {
            let Some(entity) = self.doc.get_entity(handle) else {
                continue;
            };
            // Each entity is measured under its own budget, the compile's:
            // the scratch scene then never holds more than that. An entity too
            // big to measure gives culling up for the sheet (no extents at
            // all), and the viewports draw under the normal budget.
            self.budget = measure_max.map(VertexBudget::new);
            self.draw(entity, &Frame::model(), &Transform::identity(), &[]);
            if self.budget.as_ref().is_some_and(|budget| budget.exceeded) {
                bounds.clear();
                reach.clear();
                break;
            }
            if let Some(extent) = scene_extent(&self.scene) {
                bounds.insert((handle, handle), extent);
            }
            let (owners, ambiguous) = self.attribute_owners(entity);
            child_extents(&self.scene, handle, &owners, &mut bounds);
            for child in ambiguous {
                bounds.insert((handle, child), UNBOUNDED);
            }
            for (source, distance) in self.decorated_sources.drain(..) {
                let mut keys = vec![(handle, handle)];
                if source.insert_path.first() == Some(&handle) {
                    keys.push((handle, child_of(&source, &owners)));
                }
                for key in keys {
                    let entry = reach.entry(key).or_insert(0.0);
                    *entry = entry.max(distance);
                }
            }
            self.scene.strokes.clear();
            self.scene.fills.clear();
            self.scene.glyphs.clear();
            self.scene.pictures.clear();
            self.scene.fallbacks.clear();
            self.scene.skipped.clear();
        }
        self.stack.remove("*model_space");
        self.block_scale = saved_block_scale;
        self.measuring = false;
        self.decorated_sources.clear();
        self.viewport_frozen = saved_frozen;
        self.fonts.retain(|name, _| known_fonts.contains(name));
        // Each cache is trimmed on its own: the order reaches nothing.
        self.other_docs.iter_mut().for_each(|(id, caches)| match known_xref_fonts.get(id) {
            Some(known) => caches.fonts.retain(|name, _| known.contains(name)),
            None => caches.fonts.clear(),
        });
        self.scene = saved_scene;
        self.budget = saved_budget;
        self.model_bounds.push(MeasuredBounds {
            visual: self.visual.clone(),
            pattern_scale: self.pattern_scale,
            boxes: bounds,
            reach,
        });
        Some(self.model_bounds.len() - 1)
    }

    /// While measuring, a curve is drawn continuous: its dashes all lie on
    /// it. The text and shapes of a complex linetype do not, so how far they
    /// reach from the curve is noted with their source instead. `along`
    /// gives the curve as a polyline. Returns the marks to draw with.
    fn measured_marks(
        &mut self,
        marks: Vec<super::style::PatternMark>,
        along: impl FnOnce() -> Vec<Vector3>,
        entity: &EntityType,
        frame: &Frame,
        source: &EntityRef,
    ) -> Vec<super::style::PatternMark> {
        if !self.measuring {
            return marks;
        }
        if marks.iter().any(is_complex_mark) {
            let distance = self.decoration_reach(&along(), &marks, entity, frame, source);
            self.decorated_sources.push((source.clone(), distance));
        }
        Vec::new()
    }

    /// `marks` without the shapes and texts whose shape file is missing. A
    /// shape-file style has no stroke-font stand-in, so such a mark cannot be
    /// drawn: its element keeps its length (the dashes stay where they were)
    /// and the file goes to [`Scene::missing_fonts`]. When nothing visible is
    /// left but dots and gaps, an empty pattern draws the curve continuous
    /// rather than as a sparse row of dots or nothing at all.
    fn drawable_marks(
        &mut self,
        mut marks: Vec<super::style::PatternMark>,
    ) -> Vec<super::style::PatternMark> {
        let mut dropped = false;
        for mark in &mut marks {
            if !is_complex_mark(mark) || self.font_for(mark.style_name.as_ref()).is_some() {
                continue;
            }
            self.note_missing_shape_file(mark.style_name.as_ref());
            mark.text = None;
            mark.shape_number = None;
            dropped = true;
        }
        let visible = marks
            .iter()
            .any(|mark| mark.length > 1e-12 || is_complex_mark(mark));
        if dropped && !visible {
            return Vec::new();
        }
        marks
    }

    fn note_missing_shape_file(&mut self, style_name: &str) {
        let file = super::style::text_style(self.doc, style_name)
            .map(|style| style.font_file.as_str())
            .filter(|file| !file.is_empty())
            .unwrap_or(style_name);
        let name = lower_file_name(file);
        if !self.scene.missing_fonts.contains(&name) {
            self.scene.missing_fonts.push(name);
        }
    }

    /// How far the text and shapes of `marks` reach from the point of the
    /// curve they are placed at: for each mark, the length of its offset plus
    /// the farthest point of its drawing from the offset anchor (the two scale
    /// differently with a viewport). Each complex mark is drawn once at the
    /// start of `points` and removed again. Wherever a mark lands along the
    /// curve it is the same drawing turned about that point, so the distance
    /// holds for every repeat.
    fn decoration_reach(
        &mut self,
        points: &[Vector3],
        marks: &[super::style::PatternMark],
        entity: &EntityType,
        frame: &Frame,
        source: &EntityRef,
    ) -> f64 {
        let Some((position, tangent)) = point_along(points, 0.0) else {
            return 0.0;
        };
        let side = Vector3::new(-tangent.y, tangent.x, 0.0);
        let mut reach: f64 = 0.0;
        for mark in marks.iter().filter(|mark| is_complex_mark(mark)) {
            let stroke_from = self.scene.strokes.len();
            let fill_from = self.scene.fills.len();
            let glyph_from = self.scene.glyphs.len();
            self.place_mark(position, tangent, mark, entity, frame, source.clone());
            let anchor = position + tangent * mark.offset_along + side * mark.offset_perp;
            let mut drawing: f64 = 0.0;
            let mut grow = |point: Vector3| drawing = drawing.max((point - anchor).length());
            for stroke in &self.scene.strokes[stroke_from..] {
                stroke.points.iter().for_each(|p| grow(*p));
            }
            for fill in &self.scene.fills[fill_from..] {
                fill.triangles.iter().for_each(|p| grow(*p));
            }
            for glyph in &self.scene.glyphs[glyph_from..] {
                if let Some((low, high)) = glyph_extent(glyph) {
                    for corner in box_corners(low, high) {
                        grow(corner);
                    }
                }
            }
            self.scene.strokes.truncate(stroke_from);
            self.scene.fills.truncate(fill_from);
            self.scene.glyphs.truncate(glyph_from);
            reach = reach.max((anchor - position).length() + drawing);
        }
        if reach.is_finite() {
            reach
        } else {
            f64::INFINITY
        }
    }

    fn draw(
        &mut self,
        entity: &EntityType,
        frame: &Frame,
        transform: &Transform,
        path: &[Handle],
    ) {
        let saved = self.active_transform;
        self.active_transform = *transform;
        let rank = (!self.measuring).then(|| {
            self.order += 1;
            self.order
        });
        let from = self.order_mark();
        let shown = match &self.annotation {
            Some(view) => {
                let x = transform.apply_rotation(Vector3::UNIT_X);
                super::annotation::resolve(self.doc, view, entity, x.y.atan2(x.x))
            }
            None => super::annotation::Shown::AsStored,
        };
        match shown {
            super::annotation::Shown::AsStored => self.draw_inner(entity, frame, transform, path),
            super::annotation::Shown::Hidden(scale) => self.scene.skipped.push(SkippedEntity {
                kind: kind_of(entity).to_string(),
                reason: format!("annotative, with no representation at {scale}"),
                source: EntityRef {
                    handle: entity.common().handle,
                    insert_path: path.into(),
                },
            }),
            super::annotation::Shown::As(drawn) => {
                // Its parts are already at this scale.
                let view = self.annotation.take();
                self.draw_inner(&drawn, frame, transform, path);
                self.annotation = view;
            }
        }
        if let Some(rank) = rank {
            self.stamp_order(rank, from);
        }
        self.active_transform = saved;
    }

    /// Current length of the four primitive lists, for [`Self::stamp_order`].
    fn order_mark(&self) -> (usize, usize, usize, usize) {
        (
            self.scene.strokes.len(),
            self.scene.fills.len(),
            self.scene.glyphs.len(),
            self.scene.pictures.len(),
        )
    }

    /// Gives `rank` to the primitives pushed since `from` that have none yet.
    /// Entities drawn inside this one (the children of an INSERT, the model
    /// seen through a viewport) stamped theirs already and keep them.
    fn stamp_order(&mut self, rank: u32, from: (usize, usize, usize, usize)) {
        let scene = &mut self.scene;
        let (strokes, fills, glyphs, pictures) = from;
        for item in scene.strokes.iter_mut().skip(strokes).filter(|i| i.order == 0) {
            item.order = rank;
        }
        for item in scene.fills.iter_mut().skip(fills).filter(|i| i.order == 0) {
            item.order = rank;
        }
        for item in scene.glyphs.iter_mut().skip(glyphs).filter(|i| i.order == 0) {
            item.order = rank;
        }
        for item in scene.pictures.iter_mut().skip(pictures).filter(|i| i.order == 0) {
            item.order = rank;
        }
    }

    fn draw_inner(
        &mut self,
        entity: &EntityType,
        frame: &Frame,
        transform: &Transform,
        path: &[Handle],
    ) {
        // An invisible viewport hides its frame only: a drawing view's
        // viewport is invisible and still shows its view.
        if entity.common().invisible && !(self.sheet && matches!(entity, EntityType::Viewport(_))) {
            return;
        }
        let source = EntityRef {
            handle: entity.common().handle,
            insert_path: path.into(),
        };
        if self.budget_spent(entity, &source) {
            return;
        }
        let layer = effective_layer_of(entity.common(), frame);
        if !self.include_hidden_layers && layer_is_hidden(self.doc, layer) {
            self.scene.skipped.push(SkippedEntity {
                kind: kind_of(entity).to_string(),
                reason: format!("layer {layer} is off or frozen"),
                source,
            });
            return;
        }
        // A viewport on a layer that does not plot still plots what it shows;
        // `draw_viewport` leaves out its frame.
        if self.skip_non_plot_layers
            && !matches!(entity, EntityType::Viewport(_))
            && layer_is_not_plotted(self.doc, layer)
        {
            self.scene.skipped.push(SkippedEntity {
                kind: kind_of(entity).to_string(),
                reason: format!("layer {layer} is not plotted"),
                source,
            });
            return;
        }
        if self.layer_frozen_in_viewport(layer) {
            self.scene.skipped.push(SkippedEntity {
                kind: kind_of(entity).to_string(),
                reason: format!("layer {layer} is frozen in this viewport"),
                source,
            });
            return;
        }

        match entity {
            EntityType::Line(line) => {
                let points = world(transform, vec![line.start, line.end]);
                if (points[1] - points[0]).length_squared() <= 1e-18 {
                    // Both ends coincide: AutoCAD shows a dot, like a POINT.
                    self.emit_dot(&points[..1], entity, frame, source);
                } else {
                    self.emit_dedicated(&points, entity, frame, source);
                }
            }
            EntityType::LwPolyline(poly) => {
                if has_width(poly) {
                    if self.doc.header.fill_mode {
                        let points = world(transform, lwpolyline_points(poly));
                        let scale = wide_scale(transform, poly.normal);
                        let widths = step_widths(lwpolyline_wide_segments(poly), scale);
                        let solid = world(transform, lwpolyline_wide_triangles(poly));
                        self.emit_wide_polyline(&points, &widths, solid, entity, frame, source);
                    } else {
                        self.emit_lwpolyline(poly, transform, entity, frame, source);
                    }
                    return;
                }
                self.emit_lwpolyline(poly, transform, entity, frame, source);
            }
            EntityType::Circle(circle) => {
                let curve = transform_curve(transform, circle_curve(circle));
                let points = world(transform, circle_points(circle));
                self.emit_analytic(&[curve], &points, entity, frame, source);
            }
            EntityType::Arc(arc) => {
                let curve = transform_curve(transform, arc_curve(arc));
                let points = world(transform, arc_points(arc));
                self.emit_analytic(&[curve], &points, entity, frame, source);
            }
            EntityType::Ellipse(ellipse) => {
                let Some(curve) = ellipse_curve(ellipse) else {
                    return;
                };
                let curve = transform_curve(transform, curve);
                let points = world(transform, ellipse_points(ellipse));
                self.emit_analytic(&[curve], &points, entity, frame, source);
            }
            EntityType::Spline(spline) => {
                if self.doc.header.spline_frame && spline.control_points.len() >= 2 {
                    let frame_points = world(transform, spline.control_points.clone());
                    self.emit_dedicated(&frame_points, entity, frame, source.clone());
                }
                let mut points = world(transform, spline_points(spline));
                let mut curves: Vec<Curve> = spline_curves(spline)
                    .into_iter()
                    .map(|curve| transform_curve(transform, curve))
                    .collect();
                if spline.flags.closed || spline.cv_frame_visible {
                    if points.len() >= 2 {
                        points.push(points[0]);
                    }
                    close_curve_gap(&mut curves);
                }
                if curves.is_empty() {
                    self.emit_dedicated(&points, entity, frame, source);
                } else {
                    self.emit_analytic(&curves, &points, entity, frame, source);
                }
            }
            EntityType::Helix(helix) => {
                let curves: Vec<Curve> = spline_curves(&helix.spline)
                    .into_iter()
                    .map(|curve| transform_curve(transform, curve))
                    .collect();
                let points = world(transform, spline_points(&helix.spline));
                if curves.is_empty() {
                    self.emit_dedicated(&points, entity, frame, source.clone());
                } else {
                    self.emit_analytic(&curves, &points, entity, frame, source.clone());
                }
                let height = helix.turns * helix.turn_height;
                let axis = helix.axis_vector;
                if axis.length_squared() > 1e-18 && height.abs() > 1e-12 {
                    let end = helix.axis_base_point + axis.normalize() * height;
                    let axis_points = world(transform, vec![helix.axis_base_point, end]);
                    self.emit_dedicated(&axis_points, entity, frame, source);
                }
            }
            EntityType::Point(point) => {
                let mut size = self.doc.header.point_display_size;
                if size <= 1e-9 {
                    size = 1.0;
                }
                let mode = self.doc.header.point_display_mode;
                for chain in point_chains(point, mode, size) {
                    let points = world(transform, chain);
                    if points.len() >= 2 && (points[1] - points[0]).length_squared() <= 1e-18 {
                        self.emit_dot(&points, entity, frame, source.clone());
                    } else {
                        self.emit_dedicated(&points, entity, frame, source.clone());
                    }
                }
                if mode & 32 != 0 {
                    let half = size.abs().max(1e-6) * 0.5;
                    let basis = Matrix3::arbitrary_axis(point.normal);
                    let curve = Curve::Elliptic {
                        center: point.location,
                        u: basis * Vector3::UNIT_X * half,
                        v: basis * Vector3::UNIT_Y * half,
                        start: 0.0,
                        sweep: std::f64::consts::TAU,
                    };
                    let samples = sample_curve(&curve, 16);
                    let curve = transform_curve(transform, curve);
                    self.emit_analytic(
                        &[curve],
                        &world(transform, samples),
                        entity,
                        frame,
                        source.clone(),
                    );
                }
            }
            EntityType::Polyline2D(poly) => {
                if polyline2d_has_width(poly) {
                    if self.doc.header.fill_mode {
                        let points = world(transform, polyline2d_points(poly));
                        let scale = wide_scale(transform, poly.normal);
                        let widths = step_widths(polyline2d_wide_segments(poly), scale);
                        let solid = world(transform, polyline2d_wide_triangles(poly));
                        self.emit_wide_polyline(&points, &widths, solid, entity, frame, source);
                    } else {
                        self.emit_polyline2d(poly, transform, entity, frame, source);
                    }
                    return;
                }
                self.emit_polyline2d(poly, transform, entity, frame, source);
            }
            EntityType::Polyline(poly) => {
                let mut points: Vec<Vector3> =
                    poly.vertices.iter().map(|vertex| vertex.location).collect();
                if poly.flags.is_closed() && points.len() >= 2 {
                    points.push(points[0]);
                }
                self.emit_dedicated(&world(transform, points), entity, frame, source);
            }
            EntityType::Polyline3D(poly) => {
                let mut points: Vec<Vector3> =
                    poly.vertices.iter().map(|vertex| vertex.position).collect();
                if poly.flags.closed && points.len() >= 2 {
                    points.push(points[0]);
                }
                self.emit_dedicated(&world(transform, points), entity, frame, source);
            }
            EntityType::Solid(solid) => {
                let basis = Matrix3::arbitrary_axis(solid.normal);
                let corners: Vec<Vector3> = solid
                    .boundary_corners()
                    .into_iter()
                    .map(|corner| basis * corner)
                    .collect();
                let corners = world(transform, corners);
                if self.doc.header.fill_mode {
                    self.emit_fill(&fan_triangles(&corners), entity, frame, source, false);
                } else if corners.len() >= 2 {
                    let mut outline = corners;
                    outline.push(outline[0]);
                    self.emit_dedicated(&outline, entity, frame, source);
                }
            }
            EntityType::Face3D(face) => {
                let corners = [
                    face.first_corner,
                    face.second_corner,
                    face.third_corner,
                    face.fourth_corner,
                ];
                let hidden = [
                    face.invisible_edges.is_first_invisible(),
                    face.invisible_edges.is_second_invisible(),
                    face.invisible_edges.is_third_invisible(),
                    face.invisible_edges.is_fourth_invisible(),
                ];
                if self.visual.edges != visual_style::EdgeMode::None {
                    for index in 0..4 {
                        if hidden[index] {
                            continue;
                        }
                        let start = corners[index];
                        let end = corners[(index + 1) % 4];
                        if (end - start).length_squared() <= 1e-18 {
                            continue;
                        }
                        let points = world(transform, vec![start, end]);
                        self.emit_dedicated(&points, entity, frame, source.clone());
                    }
                }
                if self.visual.faces != visual_style::FaceShading::None
                    || self.visual.hidden_removal
                {
                    let mut ring = corners
                        .into_iter()
                        .map(|corner| transform.apply(corner))
                        .collect::<Vec<_>>();
                    if ring[3] == ring[2] {
                        ring.pop();
                    }
                    self.emit_fill(&fan_triangles(&ring), entity, frame, source, false);
                }
            }
            EntityType::Wipeout(wipeout) => {
                if !wipeout
                    .flags
                    .contains(crate::entities::WipeoutDisplayFlags::SHOW_IMAGE)
                {
                    return;
                }
                let triangles = wipeout_triangles(wipeout);
                self.emit_fill(&world(transform, triangles), entity, frame, source, true);
            }
            EntityType::Hatch(hatch) if hatch.is_mpolygon => {
                self.draw_mpolygon(hatch, entity, frame, transform, source);
            }
            EntityType::Hatch(hatch) => {
                let hatch = &*close_open_chains(hatch);
                if hatch.is_solid || hatch.gradient_color.is_enabled() {
                    let style = self.styles.share(resolve_style(
                        self.doc,
                        entity.common(),
                        frame,
                        &self.visual,
                        self.sheet,
                    ));
                    let color_of =
                        |color: crate::types::Color| match color {
                            crate::types::Color::Rgb { r, g, b } => [r, g, b],
                            crate::types::Color::Index(index) => {
                                let (r, g, b) = crate::types::aci_table::aci_to_rgb(index)
                                    .unwrap_or((style.rgb[0], style.rgb[1], style.rgb[2]));
                                [r, g, b]
                            }
                            _ => style.rgb,
                        };
                    let (triangles, colors) = super::hatch_fill::solid_hatch(hatch, &color_of);
                    let triangles = world(transform, triangles);
                    if self.doc.header.fill_mode {
                        self.emit_fill_colors(&triangles, colors, entity, frame, source, false);
                    } else {
                        self.emit_hatch_boundary(hatch, entity, frame, transform, &source);
                    }
                    return;
                }
                let limit = crate::entities::modification::explode::MAX_HATCH_PATTERN_LINES;
                let cap = self.max_hatch_pattern_lines.map_or(limit, |cap| cap.min(limit));
                let Some(lines) =
                    crate::entities::modification::explode::explode_hatch_bounded(hatch, cap)
                else {
                    if cap < limit {
                        // Over the caller's density cap (#1081): a light fill
                        // of the area stands in for the pattern.
                        let (triangles, _) =
                            super::hatch_fill::solid_hatch(hatch, &|_| [0, 0, 0]);
                        if triangles.len() >= 3 {
                            self.emit_fill(&world(transform, triangles), entity, frame, source.clone(), false);
                            if let Some(fill) = self.scene.fills.last_mut() {
                                fill.style = self.styles.edit(&fill.style, |style| style.opacity *= 0.35);
                            }
                            self.scene.fallbacks.push(FallbackEntry {
                                kind: kind_of(entity).to_string(),
                                source,
                            });
                            return;
                        }
                    }
                    // Too dense to generate (see `MAX_HATCH_PATTERN_LINES`):
                    // draw the boundary and say the pattern is approximated.
                    self.emit_hatch_boundary(hatch, entity, frame, transform, &source);
                    self.scene.fallbacks.push(FallbackEntry {
                        kind: kind_of(entity).to_string(),
                        source,
                    });
                    return;
                };
                if lines.is_empty() {
                    if !has_drawable_pattern_line(hatch) {
                        // No usable definition line: the boundary stands in
                        // for the pattern, reported as approximated.
                        self.emit_hatch_boundary(hatch, entity, frame, transform, &source);
                        self.scene.fallbacks.push(FallbackEntry {
                            kind: kind_of(entity).to_string(),
                            source,
                        });
                    }
                    // Otherwise no pattern line crosses the boundary (a
                    // region smaller than the line spacing): AutoCAD draws
                    // nothing there either.
                    return;
                }
                for (index, line) in lines.into_iter().enumerate() {
                    // A hatch can hold up to a million lines: keep the budget
                    // checked while they are emitted, not only before.
                    if index % 1024 == 1023 && self.budget_spent(entity, &source) {
                        return;
                    }
                    match line {
                        EntityType::Line(segment) => {
                            let points = world(transform, vec![segment.start, segment.end]);
                            self.emit_dedicated(&points, entity, frame, source.clone());
                        }
                        // The zero-length dashes of a dotted pattern.
                        EntityType::Point(dot) => {
                            let points = world(transform, vec![dot.location]);
                            self.emit_dot(&points, entity, frame, source.clone());
                        }
                        _ => {}
                    }
                }
            }
            EntityType::Text(text) => {
                let decoded = crate::entities::mtext_format::decode_single_line(&text.value);
                self.draw_label(
                    &super::text_draw::GlyphLabel {
                        text: &decoded.text,
                        shape_number: None,
                        insertion: text.insertion_point,
                        alignment: text.alignment_point.unwrap_or(text.insertion_point),
                        use_alignment: text.horizontal_alignment
                            != crate::entities::TextHorizontalAlignment::Left
                            || text.vertical_alignment
                                != crate::entities::TextVerticalAlignment::Baseline,
                        height: text.height,
                        rotation: text.rotation,
                        width_factor: text.width_factor,
                        oblique: text.oblique_angle,
                        horizontal: text.horizontal_alignment as u8,
                        vertical: text.vertical_alignment as u8,
                        normal: text.normal,
                        backward: text.generation_flags & 2 != 0,
                        upside_down: text.generation_flags & 4 != 0,
                        lines: &decoded.lines,
                    },
                    &text.style,
                    entity,
                    frame,
                    transform,
                    source,
                );
            }
            EntityType::AttributeDefinition(attribute) => {
                if frame.in_insert || attribute.flags.invisible {
                    return;
                }
                self.draw_label(
                    &super::text_draw::GlyphLabel {
                        // Standalone ATTDEFs are labels for the attribute tag.
                        // The default value is shown on an inserted ATTRIB,
                        // while AutoCAD displays the tag while editing the
                        // block definition itself.
                        text: &attribute.tag,
                        shape_number: None,
                        insertion: attribute.insertion_point,
                        alignment: attribute.alignment_point,
                        use_alignment: attribute.horizontal_alignment as u8 != 0
                            || attribute.vertical_alignment as u8 != 0,
                        height: attribute.height,
                        rotation: attribute.rotation,
                        width_factor: attribute.width_factor,
                        oblique: attribute.oblique_angle,
                        horizontal: attribute.horizontal_alignment as u8,
                        vertical: attribute.vertical_alignment as u8,
                        normal: attribute.normal,
                        backward: attribute.text_generation_flags & 2 != 0,
                        upside_down: attribute.text_generation_flags & 4 != 0,
                        lines: &[],
                    },
                    &attribute.text_style,
                    entity,
                    frame,
                    transform,
                    source,
                );
            }
            EntityType::AttributeEntity(attribute) => {
                if attribute.flags.invisible {
                    return;
                }
                if let Some(mtext) = attribute
                    .embedded_mtext
                    .as_ref()
                    .filter(|_| attribute.is_multiline)
                {
                    // Its lines are laid out as the MTEXT it holds; the look
                    // is the attribute's.
                    let mut mtext = mtext.clone();
                    mtext.common = attribute.common.clone();
                    let mtext = EntityType::MText(mtext);
                    self.draw_exploded(&mtext, frame, transform, path, source);
                    return;
                }
                let decoded;
                let (text, lines) = if attribute.is_multiline {
                    (attribute.value.as_str(), &[][..])
                } else {
                    decoded = crate::entities::mtext_format::decode_single_line(&attribute.value);
                    (decoded.text.as_str(), decoded.lines.as_slice())
                };
                self.draw_label(
                    &super::text_draw::GlyphLabel {
                        text,
                        shape_number: None,
                        insertion: attribute.insertion_point,
                        alignment: attribute.alignment_point,
                        use_alignment: attribute.horizontal_alignment as u8 != 0
                            || attribute.vertical_alignment as u8 != 0,
                        height: attribute.height,
                        rotation: attribute.rotation,
                        width_factor: attribute.width_factor,
                        oblique: attribute.oblique_angle,
                        horizontal: attribute.horizontal_alignment as u8,
                        vertical: attribute.vertical_alignment as u8,
                        normal: attribute.normal,
                        backward: attribute.text_generation_flags & 2 != 0,
                        upside_down: attribute.text_generation_flags & 4 != 0,
                        lines,
                    },
                    &attribute.text_style,
                    entity,
                    frame,
                    transform,
                    source,
                );
            }
            EntityType::Shape(shape) => self.draw_label(
                &super::text_draw::GlyphLabel {
                    text: &shape.shape_name,
                    shape_number: Some(shape.shape_number as u16),
                    insertion: shape.insertion_point,
                    alignment: shape.insertion_point,
                    use_alignment: false,
                    height: shape.size,
                    rotation: shape.rotation,
                    width_factor: shape.relative_x_scale,
                    oblique: shape.oblique_angle,
                    horizontal: 0,
                    vertical: 0,
                    normal: shape.normal,
                    backward: false,
                    upside_down: false,
                    lines: &[],
                },
                &shape.style_name,
                entity,
                frame,
                transform,
                source,
            ),
            EntityType::MText(_)
            | EntityType::Dimension(_)
            | EntityType::Leader(_)
            | EntityType::MultiLeader(_)
            | EntityType::Tolerance(_)
            | EntityType::MLine(_) => self.draw_exploded(entity, frame, transform, path, source),
            EntityType::Table(table) if self.draw_table_block(table, frame, transform, path) => {}
            EntityType::Table(table) => match self.table_with_style_flow(table) {
                Some(up) => self.draw_exploded(
                    &EntityType::Table(Box::new(up)),
                    frame,
                    transform,
                    path,
                    source,
                ),
                None => self.draw_exploded(entity, frame, transform, path, source),
            },
            EntityType::Insert(insert) => self.draw_insert(insert, frame, transform, path),
            EntityType::Block(_) | EntityType::BlockEnd(_) | EntityType::Seqend(_) => {}
            EntityType::Extended(extended) => match &extended.data {
                crate::entities::ExtendedEntityData::LayoutPrintConfig(_)
                | crate::entities::ExtendedEntityData::Format(_)
                | crate::entities::ExtendedEntityData::DynamicBlock(_) => {}
                crate::entities::ExtendedEntityData::Legacy(_) => {
                    self.scene.skipped.push(SkippedEntity {
                        kind: "Legacy".to_string(),
                        reason: "legacy command is not graphical".to_string(),
                        source,
                    });
                }
                crate::entities::ExtendedEntityData::SectionObject(data) => {
                    self.draw_section_object(data, entity, frame, transform, source);
                }
                crate::entities::ExtendedEntityData::Camera { view_handle } => {
                    self.draw_camera(*view_handle, entity, frame, transform, source);
                }
                crate::entities::ExtendedEntityData::ArcAlignedText(data) => {
                    self.draw_arc_text(data, entity, frame, transform, source);
                }
                crate::entities::ExtendedEntityData::RemoteText(data) => {
                    self.draw_remote_text(data, entity, frame, transform, source);
                }
                crate::entities::ExtendedEntityData::GeoPositionMarker(data) => {
                    self.draw_geo_marker(data, entity, frame, transform, source);
                }
                crate::entities::ExtendedEntityData::PointCloud(data) => {
                    self.draw_point_cloud_box(
                        data.extents_min,
                        data.extents_max,
                        &data.clippings,
                        entity,
                        frame,
                        transform,
                        source,
                    );
                }
                crate::entities::ExtendedEntityData::PointCloudEx(data) => {
                    self.draw_point_cloud_box(
                        data.extents_min,
                        data.extents_max,
                        &[],
                        entity,
                        frame,
                        transform,
                        source,
                    );
                }
                crate::entities::ExtendedEntityData::CoordinationModel(data) => {
                    self.draw_coordination(data, entity, frame, transform, source);
                }
                crate::entities::ExtendedEntityData::Proxy(_)
                | crate::entities::ExtendedEntityData::RegisteredClass(_)
                | crate::entities::ExtendedEntityData::OleFrame(_) => {
                    self.draw_cached_graphics(entity, frame, transform, source);
                }
                #[cfg(feature = "aec")]
                crate::entities::ExtendedEntityData::Aec(data) => {
                    self.draw_aec(data, entity, frame, transform, source);
                }
                #[cfg(feature = "arch")]
                crate::entities::ExtendedEntityData::Arch(data) => {
                    self.draw_arch(data, entity, frame, transform, source);
                }
                #[cfg(feature = "mep")]
                crate::entities::ExtendedEntityData::Mep(data) => {
                    self.draw_aec(data, entity, frame, transform, source);
                }
                #[cfg(feature = "civil")]
                crate::entities::ExtendedEntityData::Civil(data) => {
                    self.draw_aec(data, entity, frame, transform, source);
                }
                #[cfg(feature = "mechanical")]
                crate::entities::ExtendedEntityData::Mechanical(_) => {
                    self.draw_cached_graphics(entity, frame, transform, source);
                }
                #[cfg(feature = "plant")]
                crate::entities::ExtendedEntityData::Plant(_) => {
                    self.draw_cached_graphics(entity, frame, transform, source);
                }
                #[cfg(feature = "map")]
                crate::entities::ExtendedEntityData::Map(_) => {
                    self.draw_cached_graphics(entity, frame, transform, source);
                }
                #[cfg(feature = "raster")]
                crate::entities::ExtendedEntityData::Raster(_) => {
                    self.draw_cached_graphics(entity, frame, transform, source);
                }
            },
            EntityType::Viewport(viewport) => {
                self.draw_viewport(viewport, entity, frame, transform, source);
            }
            EntityType::ViewBorder(border) => {
                self.draw_view_border(border, entity, frame, transform, source);
            }
            EntityType::SectionSymbol(symbol) => {
                self.draw_section_symbol(symbol, entity, frame, transform, source);
            }
            EntityType::Solid3D(solid) => {
                self.draw_acis(&solid.acis_data, entity, frame, transform, source);
            }
            EntityType::Region(region) => {
                self.draw_acis(&region.acis_data, entity, frame, transform, source);
            }
            EntityType::Body(body) => {
                self.draw_acis(&body.acis_data, entity, frame, transform, source);
            }
            EntityType::Surface(surface) => {
                self.draw_acis(&surface.acis_data, entity, frame, transform, source);
            }
            EntityType::Mesh(mesh) => self.draw_mesh_entity(mesh, entity, frame, transform, source),
            EntityType::PolyfaceMesh(mesh) => {
                self.draw_polyface(mesh, entity, frame, transform, source);
            }
            EntityType::PolygonMesh(mesh) => {
                self.draw_polygon_mesh(mesh, entity, frame, transform, source);
            }
            EntityType::Light(light) => self.draw_light(light, entity, frame, transform, source),
            EntityType::RasterImage(image) => {
                self.draw_raster(image, entity, frame, transform, source);
            }
            EntityType::Ole2Frame(frame_entity) => {
                self.draw_ole(frame_entity, entity, frame, transform, source);
            }
            EntityType::Underlay(underlay) => {
                self.draw_underlay(underlay, entity, frame, transform, source);
            }
            EntityType::Ray(ray) => self.draw_ray(ray, entity, frame, transform, source),
            EntityType::XLine(line) => self.draw_xline(line, entity, frame, transform, source),
            EntityType::Unknown(_) => self.draw_cached_graphics(entity, frame, transform, source),
        }
    }

    fn layer_frozen_in_viewport(&self, name: &str) -> bool {
        if self.viewport_frozen.is_empty() {
            return false;
        }
        self.doc.layers.get(name).is_some_and(|layer| {
            !layer.handle.is_null() && self.viewport_frozen.contains(&layer.handle)
        })
    }

    fn draw_viewport(
        &mut self,
        viewport: &crate::entities::Viewport,
        entity: &EntityType,
        frame: &Frame,
        transform: &Transform,
        source: EntityRef,
    ) {
        if !self.sheet {
            self.scene.skipped.push(SkippedEntity {
                kind: "Viewport".to_string(),
                reason: "viewport belongs to a layout".to_string(),
                source,
            });
            return;
        }
        if self.template_viewports.contains(&viewport.common.handle) {
            self.scene.skipped.push(SkippedEntity {
                kind: "Viewport".to_string(),
                reason: "template viewport of a drawing view".to_string(),
                source,
            });
            return;
        }
        if !super::sheet::viewport_shows_model(viewport) {
            let reason = if viewport.id == 1 {
                "paper-space viewport"
            } else {
                "viewport is off"
            };
            self.scene.skipped.push(SkippedEntity {
                kind: "Viewport".to_string(),
                reason: reason.to_string(),
                source,
            });
            return;
        }
        let scale = super::sheet::viewport_scale(viewport);
        let frozen: HashSet<Handle> = viewport.frozen_layers.iter().copied().collect();
        let custom = self.boundary_polygon(viewport.clip_boundary_handle);
        let rect = super::sheet::viewport_rectangle(viewport);
        let clip = super::sheet::map_polygon(transform, custom.as_deref().unwrap_or(&rect));
        let unplotted = self.skip_non_plot_layers
            && layer_is_not_plotted(self.doc, effective_layer_of(&viewport.common, frame));
        let border = (custom.is_none() && !viewport.common.invisible && !unplotted).then_some(rect);
        let center_z = viewport.center.z;
        let to_paper = super::sheet::model_to_paper(viewport).then(transform);
        let saved_scale = self.pattern_scale;
        let saved_frozen = std::mem::replace(&mut self.viewport_frozen, frozen);
        let saved_visual = self.visual.clone();
        self.visual = if !viewport.visual_style_handle.is_null() {
            visual_style::resolve(
                self.doc,
                &visual_style::VisualStyleRequest::Object(viewport.visual_style_handle),
            )
        } else {
            visual_style::resolve(
                self.doc,
                &visual_style::VisualStyleRequest::RenderMode(viewport.render_mode),
            )
        };
        if let Some(linetypes) = self.linetypes {
            self.visual.linetypes = linetypes;
        }
        self.scene.visual_style = self.visual.clone();
        self.pattern_scale = if self.doc.header.paper_space_linetype_scaling {
            1.0
        } else {
            scale.abs()
        };
        let stroke_from = self.scene.strokes.len();
        let fill_from = self.scene.fills.len();
        let glyph_from = self.scene.glyphs.len();
        let picture_from = self.scene.pictures.len();
        let budget_before = self.budget.clone();
        let mut low = Vector2::new(f64::INFINITY, f64::INFINITY);
        let mut high = Vector2::new(f64::NEG_INFINITY, f64::NEG_INFINITY);
        for point in &clip {
            low = Vector2::new(low.x.min(point.x), low.y.min(point.y));
            high = Vector2::new(high.x.max(point.x), high.y.max(point.y));
        }
        let saved_cull = self.viewport_cull.take();
        if self.model_viewports > 0 && low.x <= high.x && low.y <= high.y {
            if let Some(bounds) = self.measure_model_bounds() {
                self.viewport_cull = Some(ViewportCull {
                    bounds,
                    axes: [Vector3::UNIT_X, Vector3::UNIT_Y, Vector3::UNIT_Z]
                        .map(|axis| to_paper.apply_rotation(axis)),
                    to_paper,
                    low,
                    high,
                });
            }
        }
        let saved_annotation = std::mem::replace(
            &mut self.annotation,
            super::annotation::AnnotationView::of(self.doc, viewport),
        );
        let saved_viewport = self.current_viewport.replace(viewport.common.handle);
        // Model space starts outside any insert, whatever holds the viewport.
        let saved_block_scale = std::mem::replace(&mut self.block_scale, 1.0);
        self.walk_block("*Model_Space", &Frame::model(), &to_paper, &[]);
        self.block_scale = saved_block_scale;
        self.current_viewport = saved_viewport;
        self.annotation = saved_annotation;
        self.model_viewports += 1;
        self.viewport_cull = saved_cull;
        self.pattern_scale = saved_scale;
        self.viewport_frozen = saved_frozen;
        self.visual = saved_visual;
        self.scene.visual_style = self.visual.clone();
        clip_viewport_depth(
            &mut self.scene,
            stroke_from,
            fill_from,
            glyph_from,
            picture_from,
            viewport,
            &to_paper,
            self.curve_samples,
        );
        clip_recent_geometry(
            &mut self.scene,
            &self.patterns.elements,
            stroke_from,
            fill_from,
            glyph_from,
            picture_from,
            &clip,
            self.curve_samples,
        );
        // The walk was counted unclipped, which bounds it; the sheet keeps
        // only the clipped picture, so charge that instead.
        if let (Some(budget), Some(before)) = (self.budget.as_mut(), budget_before) {
            if !budget.exceeded {
                *budget = before;
                budget.spent(&self.scene);
            }
        }
        if let Some(rect) = border {
            let mut points: Vec<Vector3> = rect
                .into_iter()
                .map(|point| Vector3::new(point.x, point.y, center_z))
                .collect();
            if let Some(first) = points.first().copied() {
                points.push(first);
            }
            let points = world(transform, points);
            // The border is drawn after the content, so it ranks after it.
            let from = self.order_mark();
            self.emit_dedicated(&points, entity, frame, source);
            if !self.measuring {
                self.order += 1;
                self.stamp_order(self.order, from);
            }
        }
    }

    fn boundary_polygon(&self, handle: Handle) -> Option<Vec<Vector2>> {
        if handle.is_null() {
            return None;
        }
        let entity = self.doc.get_entity(handle)?;
        let points = match entity {
            EntityType::LwPolyline(poly) => lwpolyline_points(poly),
            EntityType::Polyline2D(poly) => polyline2d_points(poly),
            EntityType::Circle(circle) => circle_points(circle),
            EntityType::Ellipse(ellipse) => ellipse_points(ellipse),
            EntityType::Polyline(poly) => {
                poly.vertices.iter().map(|vertex| vertex.location).collect()
            }
            _ => return None,
        };
        if points.len() < 3 {
            return None;
        }
        Some(
            points
                .into_iter()
                .map(|point| Vector2::new(point.x, point.y))
                .collect(),
        )
    }

    fn draw_view_border(
        &mut self,
        border: &crate::entities::ViewBorder,
        entity: &EntityType,
        frame: &Frame,
        transform: &Transform,
        source: EntityRef,
    ) {
        let width = border.max[0] - border.min[0];
        let height = border.max[1] - border.min[1];
        if width.abs() <= 1e-9 && height.abs() <= 1e-9 {
            self.fallback(entity, frame, source);
            return;
        }
        let points = world(
            transform,
            vec![
                Vector3::new(border.min[0], border.min[1], 0.0),
                Vector3::new(border.max[0], border.min[1], 0.0),
                Vector3::new(border.max[0], border.max[1], 0.0),
                Vector3::new(border.min[0], border.max[1], 0.0),
                Vector3::new(border.min[0], border.min[1], 0.0),
            ],
        );
        self.emit_dedicated(&points, entity, frame, source);
    }

    fn draw_section_symbol(
        &mut self,
        symbol: &crate::entities::SectionSymbol,
        entity: &EntityType,
        frame: &Frame,
        transform: &Transform,
        source: EntityRef,
    ) {
        let vertices = section_vertices(symbol);
        if vertices.len() < 2 {
            self.fallback(entity, frame, source);
            return;
        }
        let path = section_path(&vertices);
        if path.len() < 2 {
            self.fallback(entity, frame, source);
            return;
        }
        let style = self.doc.section_view_style.clone();
        let symbol_scale = if symbol.symbol_scale.abs() > 1e-9 {
            symbol.symbol_scale.abs()
        } else {
            1.0
        };
        let show_plane = style
            .as_ref()
            .map(|item| item.show_plane_line)
            .unwrap_or(true);
        let show_ends = style
            .as_ref()
            .map(|item| item.show_end_lines)
            .unwrap_or(true);
        let mut drew = false;
        if show_plane {
            let points = world(transform, path.clone());
            if vertices.iter().any(|vertex| vertex.bulge.abs() > 1e-10) {
                let curves: Vec<Curve> = section_curves(&vertices)
                    .into_iter()
                    .map(|curve| transform_curve(transform, curve))
                    .collect();
                self.emit_analytic(&curves, &points, entity, frame, source.clone());
            } else {
                self.emit_dedicated(&points, entity, frame, source.clone());
            }
            drew = true;
        } else if show_ends {
            let length = style
                .as_ref()
                .map(|item| (item.end_line_length + item.end_line_overshoot).abs())
                .unwrap_or(0.0)
                * symbol_scale;
            for stub in [
                take_length(&path, length, false),
                take_length(&path, length, true),
            ] {
                if stub.len() >= 2 {
                    let points = world(transform, stub);
                    self.emit_dedicated(&points, entity, frame, source.clone());
                    drew = true;
                }
            }
        }
        if style.as_ref().is_some_and(|item| item.show_arrows) {
            let size = style
                .as_ref()
                .map(|item| item.arrow_size.abs())
                .unwrap_or(0.0)
                .max(1e-6)
                * symbol_scale;
            if let Some(direction) = path_side(&path, false) {
                let triangle = arrow_triangle(path[0], direction, size);
                self.emit_fill(
                    &world(transform, triangle),
                    entity,
                    frame,
                    source.clone(),
                    false,
                );
                drew = true;
            }
            if let Some(direction) = path_side(&path, true) {
                let origin = *path.last().unwrap();
                let triangle = arrow_triangle(origin, direction, size);
                self.emit_fill(
                    &world(transform, triangle),
                    entity,
                    frame,
                    source.clone(),
                    false,
                );
                drew = true;
            }
        }
        let label_height = style
            .as_ref()
            .map(|item| item.label_height)
            .filter(|height| *height > 1e-9)
            .unwrap_or(2.5)
            * symbol_scale;
        for vertex in &vertices {
            if vertex.label.is_empty() {
                continue;
            }
            let anchor = vertex.point + vertex.label_offset;
            self.draw_label(
                &super::text_draw::GlyphLabel {
                    text: &vertex.label,
                    shape_number: None,
                    insertion: anchor,
                    alignment: anchor,
                    use_alignment: false,
                    height: label_height,
                    rotation: 0.0,
                    width_factor: 1.0,
                    oblique: 0.0,
                    horizontal: 0,
                    vertical: 0,
                    normal: Vector3::UNIT_Z,
                    backward: false,
                    upside_down: false,
                    lines: &[],
                },
                "Standard",
                entity,
                frame,
                transform,
                source.clone(),
            );
            drew = true;
        }
        if !drew {
            self.fallback(entity, frame, source);
        }
    }

    fn draw_section_object(
        &mut self,
        data: &crate::entities::SectionObjectData,
        entity: &EntityType,
        frame: &Frame,
        transform: &Transform,
        source: EntityRef,
    ) {
        let mut chains = Vec::new();
        if let Some(chain) = closed_chain(&data.vertices) {
            chains.push(chain);
        }
        if let Some(chain) = closed_chain(&data.back_line_vertices) {
            chains.push(chain);
        }
        let count = data.vertices.len().min(data.back_line_vertices.len());
        for index in 0..count {
            chains.push(vec![data.vertices[index], data.back_line_vertices[index]]);
        }
        if chains.is_empty() {
            self.fallback(entity, frame, source);
            return;
        }
        for chain in chains {
            self.emit_dedicated(&world(transform, chain), entity, frame, source.clone());
        }
    }

    fn draw_insert(
        &mut self,
        insert: &Insert,
        frame: &Frame,
        transform: &Transform,
        path: &[Handle],
    ) {
        let insert_doc = self.doc;
        let Some(record) = insert_doc.block_records.get(&insert.block_name) else {
            self.scene.skipped.push(SkippedEntity {
                kind: "Insert".to_string(),
                reason: format!("block {} is missing", insert.block_name),
                source: EntityRef {
                    handle: insert.common.handle,
                    insert_path: path.into(),
                },
            });
            return;
        };
        // Found here, in the insert's own drawing: its layer is not one of an xref's.
        let child = Frame::from_insert(insert_doc, frame, &insert.common);
        if is_unresolved_xref(record) {
            let reason = match self.xrefs.link(self.doc_id, &insert.block_name) {
                Some(super::xref::XrefLink::Loaded(id)) => {
                    self.draw_xref(insert, *id, &child, transform, path);
                    return;
                }
                Some(super::xref::XrefLink::Failed(reason)) => reason.clone(),
                None => "unresolved xref".to_string(),
            };
            self.scene.skipped.push(SkippedEntity {
                kind: "Insert".to_string(),
                reason,
                source: EntityRef {
                    handle: insert.common.handle,
                    insert_path: path.into(),
                },
            });
            return;
        }
        let base = Transform::from_translation(record.base_point * -1.0);
        if !self.draw_block_cells(insert_doc, insert, record, &base, &child, transform, path) {
            return;
        }
        for attribute in &insert.attributes {
            if attribute.flags.invisible {
                continue;
            }
            let attribute = EntityType::AttributeEntity(Box::new(attribute.clone()));
            self.draw(&attribute, &child, transform, path);
        }
    }

    /// An insert of an xref drawn with the model space of drawing `id` of
    /// [`Self::xrefs`], whose insertion base (`INSBASE`) sits at the insert.
    fn draw_xref(
        &mut self,
        insert: &Insert,
        id: usize,
        child: &Frame,
        transform: &Transform,
        path: &[Handle],
    ) {
        let insert_doc = self.doc;
        let saved = self.enter_doc(id);
        let doc = self.doc;
        if let Some(record) = doc.block_records.get("*Model_Space") {
            let base = Transform::from_translation(doc.header.model_space_insertion_base * -1.0);
            self.draw_block_cells(insert_doc, insert, record, &base, child, transform, path);
        } else {
            self.scene.skipped.push(SkippedEntity {
                kind: "Insert".to_string(),
                reason: "xref drawing has no model space".to_string(),
                source: EntityRef {
                    handle: insert.common.handle,
                    insert_path: path.into(),
                },
            });
        }
        self.leave_doc(saved);
    }

    /// The block of `insert`, `record`, drawn at each cell of the insert's
    /// array and clipped by the insert's clip boundary. The insert is in
    /// `insert_doc`, the block in [`Self::doc`]: they differ for an xref. `child` is
    /// the look the insert hands down.
    /// `false` when the block is not drawn (a cycle, or too many cells).
    #[expect(clippy::too_many_arguments, reason = "the insert, its block and the walk state it is drawn in")]
    fn draw_block_cells(
        &mut self,
        insert_doc: &CadDocument,
        insert: &Insert,
        record: &crate::tables::BlockRecord,
        base: &Transform,
        child: &Frame,
        transform: &Transform,
        path: &[Handle],
    ) -> bool {
        let key = record.name.to_ascii_lowercase();
        if self.stack.contains(&key) {
            self.scene.skipped.push(SkippedEntity {
                kind: "Insert".to_string(),
                reason: "block cycle".to_string(),
                source: EntityRef {
                    handle: insert.common.handle,
                    insert_path: path.into(),
                },
            });
            return false;
        }
        let cells = cell_transforms(insert);
        if cells.is_empty() {
            self.scene.skipped.push(SkippedEntity {
                kind: "Insert".to_string(),
                reason: "insert array is too large".to_string(),
                source: EntityRef {
                    handle: insert.common.handle,
                    insert_path: path.into(),
                },
            });
            return false;
        }
        let mut child_path = path.to_vec();
        child_path.push(insert.common.handle);
        self.stack.insert(key.clone());
        let handles = self.ordered_handles(record);
        let saved_block_scale = self.block_scale;
        self.block_scale *= insert_block_scale(insert);
        for cell in cells {
            let to_world = base.then(&cell).then(transform);
            let stroke_from = self.scene.strokes.len();
            let fill_from = self.scene.fills.len();
            let glyph_from = self.scene.glyphs.len();
            let picture_from = self.scene.pictures.len();
            for handle in &handles {
                if path.is_empty() && self.child_outside_viewport(insert.common.handle, *handle) && !(self.annotation.is_some() && self.holds_annotative(*handle)) {
                    continue;
                }
                let Some(entity) = self.doc.get_entity(*handle) else {
                    continue;
                };
                self.draw(entity, child, &to_world, &child_path);
            }
            if let Some(polygon) = clip_polygon_world(insert_doc, insert, &to_world) {
                clip_recent_geometry(
                    &mut self.scene,
                    &self.patterns.elements,
                    stroke_from,
                    fill_from,
                    glyph_from,
                    picture_from,
                    &polygon,
                    self.curve_samples,
                );
            }
        }
        self.block_scale = saved_block_scale;
        self.stack.remove(&key);
        true
    }

    fn draw_label(
        &mut self,
        label: &super::text_draw::GlyphLabel<'_>,
        style_name: &str,
        entity: &EntityType,
        frame: &Frame,
        transform: &Transform,
        source: EntityRef,
    ) {
        self.draw_label_with_transforms(
            label, style_name, entity, frame, transform, transform, source,
        );
    }

    #[expect(clippy::too_many_arguments, reason = "the label, the entity it belongs to, and the frame and the two transforms it is drawn with")]
    fn draw_label_with_transforms(
        &mut self,
        label: &super::text_draw::GlyphLabel<'_>,
        style_name: &str,
        entity: &EntityType,
        frame: &Frame,
        anchor_transform: &Transform,
        glyph_transform: &Transform,
        source: EntityRef,
    ) {
        let mut effective_label = self.effective_label(label, style_name);
        use_saved_baseline(&mut effective_label);
        let label = &effective_label;
        if self.doc.header.quick_text_mode {
            let points = world(anchor_transform, super::text_draw::quick_box(label));
            let style = self.styles.share(resolve_style(
                self.doc,
                entity.common(),
                frame,
                &self.visual,
                self.sheet,
            ));
            self.emit_plain(&points, &[], style, source);
            return;
        }
        let mut lacks_glyphs = false;
        let produced = match self.font_for(style_name) {
            None => None,
            Some(FaceFont::Shape(font)) => {
                // A character the shape font has no shape for draws nothing
                // (CJK text under the stroke font that stands in for a
                // missing SHX/big font): reported below so a viewer can tell.
                lacks_glyphs = label.shape_number.is_none()
                    && label.text.chars().any(|ch| {
                        !ch.is_whitespace()
                            && u16::try_from(u32::from(ch))
                                .map_or(true, |number| !font.contains_number(number))
                    });
                Some(PreparedLabel::Strokes(super::text_draw::place_label(
                    font, label,
                )))
            }
            Some(FaceFont::TrueType(font)) => Some(PreparedLabel::TrueType(font.clone())),
        };
        let Some(produced) = produced else {
            self.scene.skipped.push(SkippedEntity {
                kind: kind_of(entity).to_string(),
                reason: format!("font for style {style_name} was not found"),
                source,
            });
            return;
        };
        if lacks_glyphs
            && !self
                .scene
                .fallbacks
                .last()
                .is_some_and(|entry| entry.source == source)
        {
            self.scene.fallbacks.push(FallbackEntry {
                kind: kind_of(entity).to_string(),
                source: source.clone(),
            });
        }
        let mut style = resolve_style(self.doc, entity.common(), frame, &self.visual, self.sheet);
        apply_face_color(&mut style.rgb, self.visual.face_color);
        let style = self.styles.share(style);
        match produced {
            PreparedLabel::Strokes(chains) => {
                for chain in chains {
                    self.emit_plain(
                        &world(anchor_transform, chain),
                        &[],
                        std::sync::Arc::clone(&style),
                        source.clone(),
                    );
                }
            }
            // A run without text shows nothing; a shape number has no
            // TrueType glyph either.
            PreparedLabel::TrueType(_) if label.text.is_empty() => {}
            PreparedLabel::TrueType(font) => {
                self.note_memory_font(&font);
                if !label.lines.is_empty() {
                    // The run's glyphs are rasterised later; its lines are
                    // strokes, measured with the advances the atlas uses.
                    #[cfg(feature = "render")]
                    let advances: Vec<f64> = self
                        .ttf_font(&font)
                        .map(|face| {
                            label
                                .text
                                .chars()
                                .map(|ch| face.metrics(ch, 1.0).advance_width as f64)
                                .collect()
                        })
                        .unwrap_or_default();
                    #[cfg(not(feature = "render"))]
                    let advances: Vec<f64> = Vec::new();
                    for chain in super::text_draw::place_lines(label, &advances) {
                        self.emit_plain(
                            &world(anchor_transform, chain),
                            &[],
                            std::sync::Arc::clone(&style),
                            source.clone(),
                        );
                    }
                }
                let anchor = world(
                    anchor_transform,
                    vec![if label.use_alignment {
                        label.alignment
                    } else {
                        label.insertion
                    }],
                );
                let local_x = Matrix3::arbitrary_axis(label.normal)
                    * (Matrix3::rotation_z(label.rotation) * Vector3::UNIT_X);
                let local_y = Matrix3::arbitrary_axis(label.normal)
                    * (Matrix3::rotation_z(label.rotation) * Vector3::UNIT_Y);
                let axis_x = glyph_transform.apply_rotation(local_x);
                let axis_y = glyph_transform.apply_rotation(local_y);
                let scale_x = axis_x.length().max(1e-9);
                let scale_y = axis_y.length().max(1e-9);
                self.scene.glyphs.push(super::scene::GlyphRun {
                    text: label.text.to_string(),
                    anchor: anchor.first().copied().unwrap_or(label.insertion),
                    rotation: 0.0,
                    height: label.height * scale_y,
                    width_factor: label.width_factor * scale_x / scale_y,
                    horizontal: label.horizontal,
                    vertical: label.vertical,
                    normal: {
                        let normal = axis_x.cross(&axis_y);
                        if normal.length_squared() > 1e-18 {
                            normal * (1.0 / normal.length())
                        } else {
                            Vector3::UNIT_Z
                        }
                    },
                    axis_x: axis_x * (1.0 / scale_x),
                    axis_y: axis_y * (1.0 / scale_y),
                    oblique: label.oblique,
                    backward: label.backward,
                    upside_down: label.upside_down,
                    font: font.name.clone(),
                    font_path: font.path.clone(),
                    rgb: style.rgb,
                    aci7: style.aci7,
                    opacity: style.opacity,
                    source,
                    order: 0,
                });
            }
        }
    }

    fn effective_label<'a>(
        &self,
        label: &super::text_draw::GlyphLabel<'a>,
        style_name: &str,
    ) -> super::text_draw::GlyphLabel<'a> {
        let Some(style) = super::style::text_style(self.doc, style_name) else {
            return super::text_draw::GlyphLabel {
                text: label.text,
                shape_number: label.shape_number,
                insertion: label.insertion,
                alignment: label.alignment,
                use_alignment: label.use_alignment,
                height: label.height,
                rotation: label.rotation,
                width_factor: label.width_factor,
                oblique: label.oblique,
                horizontal: label.horizontal,
                vertical: label.vertical,
                normal: label.normal,
                backward: label.backward,
                upside_down: label.upside_down,
                lines: label.lines,
            };
        };
        let entity_width = if label.width_factor == 0.0 {
            1.0
        } else {
            label.width_factor
        };
        let style_width = if style.width_factor == 0.0 {
            1.0
        } else {
            style.width_factor
        };
        super::text_draw::GlyphLabel {
            text: label.text,
            shape_number: label.shape_number,
            insertion: label.insertion,
            alignment: label.alignment,
            use_alignment: label.use_alignment,
            height: label.height,
            rotation: label.rotation,
            width_factor: entity_width * style_width,
            oblique: label.oblique + style.oblique_angle,
            horizontal: label.horizontal,
            vertical: label.vertical,
            normal: label.normal,
            backward: label.backward || style.flags.backward,
            upside_down: label.upside_down || style.flags.upside_down,
            lines: label.lines,
        }
    }

    #[cfg(feature = "render")]
    fn ttf_font(&mut self, font: &TtfRef) -> Option<&fontdue::Font> {
        let key = font.cache_key();
        if !self.ttf_fonts.contains_key(&key) {
            let bytes = if font.path.as_os_str().is_empty() {
                self.memory_ttf(&font.name).map(|(_, bytes)| bytes.to_vec())
            } else {
                std::fs::read(&font.path).ok()
            };
            let parsed = bytes.and_then(|bytes| {
                fontdue::Font::from_bytes(bytes, fontdue::FontSettings::default()).ok()
            });
            self.ttf_fonts.insert(key.clone(), parsed);
        }
        let font = self.ttf_fonts.get(&key)?;
        font.as_ref()
    }

    /// A TrueType, collection or OpenType file from `font_files`, matched
    /// case-insensitively on the file name, or on the stem when `requested`
    /// has no extension (a typeface name such as `Arial`).
    fn memory_ttf(&self, requested: &str) -> Option<(String, &[u8])> {
        let wanted = lower_file_name(requested);
        let has_extension = std::path::Path::new(&wanted).extension().is_some();
        self.font_files.iter().find_map(|(name, bytes)| {
            let file = lower_file_name(name);
            if !is_ttf_name(&file) {
                return None;
            }
            let matches = file == wanted
                || (!has_extension
                    && std::path::Path::new(&file)
                        .file_stem()
                        .is_some_and(|stem| stem.to_string_lossy() == wanted));
            matches.then_some((file, bytes.as_slice()))
        })
    }

    /// Record the bytes of an in-memory font that glyph runs rely on.
    fn note_memory_font(&mut self, font: &TtfRef) {
        if !font.path.as_os_str().is_empty()
            || self.scene.fonts.iter().any(|(name, _)| *name == font.name)
        {
            return;
        }
        let shared = self
            .memory_ttf(&font.name)
            .map(|(name, bytes)| (name, std::sync::Arc::<[u8]>::from(bytes)));
        if let Some(shared) = shared {
            self.scene.fonts.push(shared);
        }
    }

    fn font_for(&mut self, style_name: &str) -> Option<&FaceFont> {
        if !self.fonts.contains_key(style_name) {
            let loaded = self.load_font(style_name);
            self.fonts.insert(style_name.to_string(), loaded);
        }
        let font = self.fonts.get(style_name)?;
        font.as_ref()
    }

    fn load_font(&mut self, style_name: &str) -> Option<FaceFont> {
        let doc = self.doc;
        let style = super::style::text_style(doc, style_name);
        let shape_file = style.is_some_and(|style| style.is_shape_file);
        if let Some(style) = style {
            if let Some(font) = self.load_style_font(style) {
                return Some(font);
            }
            for name in [&style.font_file, &style.true_type_font] {
                if name.is_empty() {
                    continue;
                }
                let name = lower_file_name(name);
                if !self.scene.missing_fonts.contains(&name) {
                    self.scene.missing_fonts.push(name);
                }
            }
        }
        // A missing shape style must not borrow the stroke font: its numbers
        // mean something else there.
        if shape_file || (style.is_none() && style_name.starts_with('\u{0}')) {
            None
        } else {
            Some(FaceFont::Shape(super::stroke_font::font()))
        }
    }

    fn load_style_font(&self, style: &crate::tables::TextStyle) -> Option<FaceFont> {
        let mut names = Vec::new();
        if !style.font_file.is_empty() {
            names.push(style.font_file.clone());
        }
        if !style.true_type_font.is_empty() {
            names.push(style.true_type_font.clone());
        }
        if !style.big_font_file.is_empty() {
            names.push(style.big_font_file.clone());
        }
        let prefer_ttf = style.font_file.to_ascii_lowercase().ends_with(".ttf");
        if !prefer_ttf {
            for name in &names {
                if let Some(bytes) = self.font_data(name) {
                    if let Some(font) = super::shx::ShapeFont::load_bytes(bytes) {
                        return Some(FaceFont::Shape(font));
                    }
                }
                if let Some(path) = find_font_file(self.font_dirs, name, &["shp", "shx", ""]) {
                    if let Some(font) = super::shx::ShapeFont::load(&path) {
                        return Some(FaceFont::Shape(font));
                    }
                }
            }
        }
        for name in &names {
            if let Some((file, _)) = self.memory_ttf(name) {
                return Some(FaceFont::TrueType(TtfRef {
                    name: file,
                    path: std::path::PathBuf::new(),
                }));
            }
            if let Some(path) = find_font_file(self.font_dirs, name, &["ttf", ""]) {
                if is_ttf_name(&path.to_string_lossy()) || is_ttf_name(name) {
                    return Some(FaceFont::TrueType(TtfRef {
                        name: lower_file_name(&path.to_string_lossy()),
                        path,
                    }));
                }
            }
        }
        None
    }

    fn font_data(&self, requested: &str) -> Option<&[u8]> {
        let requested = std::path::Path::new(requested);
        let requested_file = requested
            .file_name()
            .map(|file| file.to_string_lossy().into_owned())
            .unwrap_or_else(|| requested.to_string_lossy().into_owned());
        let requested_stem = requested
            .file_stem()
            .map(|stem| stem.to_string_lossy().into_owned())
            .unwrap_or_else(|| requested_file.clone());
        self.font_files.iter().find_map(|(name, bytes)| {
            let path = std::path::Path::new(name);
            let file = path.file_name()?.to_string_lossy();
            let stem = path
                .file_stem()
                .map(|stem| stem.to_string_lossy())
                .unwrap_or_else(|| file.clone());
            (file.eq_ignore_ascii_case(&requested_file)
                || stem.eq_ignore_ascii_case(&requested_stem))
            .then_some(bytes.as_slice())
        })
    }

    /// A copy of `table` that flows bottom to top, when its table style says
    /// so and the table carries no flow direction of its own; `None` when the
    /// table draws as it is (the explode cannot see the style).
    fn table_with_style_flow(
        &self,
        table: &crate::entities::Table,
    ) -> Option<crate::entities::Table> {
        if table.own_flow_direction().is_some() {
            return None;
        }
        match self.doc.objects.get(&table.table_style_handle?)? {
            crate::objects::ObjectType::TableStyle(style)
                if style.flow_direction == crate::objects::TableFlowDirection::Up =>
            {
                let mut up = table.clone();
                up.legacy_style_override
                    .get_or_insert_with(Default::default)
                    .flow_direction = Some(1);
                Some(up)
            }
            _ => None,
        }
    }

    /// A multileader as it is shown rather than as EXPLODE leaves it: filled arrowheads and the landing,
    /// with an insert for its block content and for each arrowhead that is a block.
    fn multileader_parts(&mut self, leader: &crate::entities::MultiLeader) -> Vec<EntityType> {
        let mut parts = self.doc.flatten_multileader_with_context(leader);
        if leader.path_type == crate::entities::MultiLeaderPathType::Invisible {
            return parts;
        }
        if leader.extend_leader_to_text {
            let extensions = self.leader_extensions(leader, &parts);
            parts.extend(extensions);
        }
        parts
    }

    /// "Extend leader to text": the landing runs on past its own length to the
    /// end of the line of text it is attached to, a landing gap short of it,
    /// where that line stops short of the text's box.
    fn leader_extensions(&mut self, leader: &crate::entities::MultiLeader, parts: &[EntityType]) -> Vec<EntityType> {
        use crate::entities::modification::explode as ex;
        use crate::entities::TextAttachmentType as At;
        let Some(mtext) = parts.iter().find_map(|part| match part {
            EntityType::MText(mtext) => Some(mtext),
            _ => None,
        }) else {
            return Vec::new();
        };
        if !leader.enable_dogleg {
            return Vec::new();
        }
        let mut laid = EntityType::MText(mtext.clone()).explode();
        self.layout_mtext_parts(mtext, &mut laid);
        let (u, v) = mtext_text_axes(mtext);
        // Each run: how far up the text it sits, and where it starts and ends along it.
        let mut runs: Vec<(f64, f64, f64)> = Vec::new();
        for part in &laid {
            let EntityType::Text(text) = part else {
                continue;
            };
            let mut ink = text.clone();
            ink.value = ink.value.trim_end().to_string();
            if ink.value.is_empty() {
                continue;
            }
            let face = self.cap_ratio(&ink.style);
            let start = ink.insertion_point.dot(&u);
            runs.push((ink.insertion_point.dot(&v), start, start + self.text_advance(&ink) / face));
        }
        let top = runs.iter().map(|r| r.0).fold(f64::NEG_INFINITY, f64::max);
        let bottom = runs.iter().map(|r| r.0).fold(f64::INFINITY, f64::min);
        let slack = 0.5 * mtext.height.abs();
        let context = &leader.context;
        let mut extensions = Vec::new();
        for root in &context.leader_roots {
            let length = root.direction.length();
            if length <= f64::EPSILON || root.landing_distance <= 0.0 {
                continue;
            }
            let direction = root.direction * (1.0 / length);
            // Negative where the landing runs back into the text, from its right.
            let along = direction.dot(&u);
            if along.abs() < 0.5 {
                continue;
            }
            let attached = if along < 0.0 { context.text_right_attachment } else { context.text_left_attachment };
            let line = match attached {
                At::TopOfTopLine
                | At::MiddleOfTopLine
                | At::BottomOfTopLineUnderlineBottomLine
                | At::BottomOfTopLineUnderlineTopLine
                | At::BottomOfTopLineUnderlineAll => top,
                At::MiddleOfBottomLine | At::BottomOfBottomLine | At::BottomLine => bottom,
                At::MiddleOfText | At::CenterOfText | At::CenterOfTextOverline => continue,
            };
            let on_line = runs.iter().filter(|r| (r.0 - line).abs() < slack);
            let edge = if along < 0.0 {
                on_line.map(|r| r.2).fold(f64::NEG_INFINITY, f64::max) + context.landing_gap
            } else {
                on_line.map(|r| r.1).fold(f64::INFINITY, f64::min) - context.landing_gap
            };
            let reach = (edge - root.connection_point.dot(&u)) / along;
            if reach.is_finite() && reach > root.landing_distance {
                let mut rule = crate::entities::Line::from_points(
                    root.connection_point + direction * root.landing_distance,
                    root.connection_point + direction * reach,
                );
                rule.common = ex::leader_common(leader, None);
                rule.common.handle = Handle::NULL;
                extensions.push(EntityType::Line(rule));
            }
        }
        extensions
    }

    fn draw_exploded(
        &mut self,
        entity: &EntityType,
        frame: &Frame,
        transform: &Transform,
        path: &[Handle],
        source: EntityRef,
    ) {
        if let EntityType::Dimension(dimension) = entity {
            if self.draw_dimension_block(dimension, frame, transform, path) {
                return;
            }
        }
        let mut parts = match entity {
            EntityType::Dimension(dimension) => {
                let doc = self.doc;
                let base = dimension.base();
                let style = doc
                    .dim_styles
                    .get(&base.style_name)
                    .map(|style| doc.dim_style_in_effect(style, &base.common.extended_data));
                let mut parts =
                    crate::entities::modification::explode::explode_dimension_measured(
                        dimension,
                        style.as_ref(),
                        &mut |mtext| self.mtext_ink_size(mtext),
                    );
                doc.name_linetypes(&mut parts);
                parts
            }
            EntityType::MultiLeader(leader) => self.multileader_parts(leader),
            // The hook line is one arrow of the leader's dimension style.
            EntityType::Leader(leader) => {
                use crate::entities::modification::explode as ex;
                let style = self.doc.dim_styles.get(&leader.dimension_style);
                ex::explode_leader_hooked(leader, ex::leader_hook_size(leader, style))
            }
            _ => entity.explode(),
        };
        // A multileader's text is written in the style the multileader names, not the "Standard" explode leaves.
        if let EntityType::MultiLeader(leader) = entity {
            let style = leader
                .context
                .text_style_handle
                .or(leader.text_style_handle)
                .filter(|handle| !handle.is_null())
                .and_then(|handle| self.doc.text_styles.iter().find(|style| style.handle == handle))
                .map(|style| style.name.clone());
            if let Some(name) = style {
                for part in &mut parts {
                    if let EntityType::MText(mtext) = part {
                        mtext.style = name.clone();
                    }
                }
            }
        }
        // A multileader keeps its text's mask on itself, not on the text it shows.
        if let EntityType::MultiLeader(leader) = entity {
            let context = &leader.context;
            if context.background_fill_enabled || context.background_mask_fill_on {
                for part in &mut parts {
                    if let EntityType::MText(mtext) = part {
                        // 291 asks for the window colour, 292 says there is a fill.
                        mtext.background_fill_flags = if context.background_fill_enabled { 3 } else { 1 };
                        mtext.background_scale = context.background_scale_factor;
                        mtext.background_color = context.background_fill_color;
                    }
                }
            }
        }
        if let EntityType::MText(mtext) = entity {
            self.layout_mtext_parts(mtext, &mut parts);
            self.draw_mtext_background(mtext, &parts, entity, frame, transform, &source);
            if parts.is_empty() && mtext_is_blank(mtext) {
                // Nothing to draw, in AutoCAD either: no box in its place.
                self.scene.skipped.push(SkippedEntity {
                    kind: kind_of(entity).to_string(),
                    reason: "MTEXT has no visible text".to_string(),
                    source,
                });
                return;
            }
        }
        if parts.is_empty() {
            self.fallback(entity, frame, source);
            return;
        }
        // The parts are the entity's own picture: they draw under its handle,
        // so a viewer selects and tells apart the entity, not anonymous parts.
        let handle = entity.common().handle;
        for part in &mut parts {
            if part.common().handle.is_null() {
                part.common_mut().handle = handle;
            }
        }
        // One entity, one rank: the parts go through `draw_inner`, which does
        // not take a new one. `active_transform` already is `transform`.
        for part in &parts {
            self.draw_inner(part, frame, transform, path);
        }
    }

    /// A table's anonymous `*T` block holds the picture as AutoCAD shows it:
    /// merged cells, borders, per-cell text height and alignment. Draw it, as
    /// for a DIMENSION. `false` when there is none (or it is empty), so the
    /// caller lays the table out from its cells.
    fn draw_table_block(
        &mut self,
        table: &crate::entities::Table,
        frame: &Frame,
        transform: &Transform,
        path: &[Handle],
    ) -> bool {
        let record = table
            .block_record_handle
            .and_then(|handle| self.doc.block_records.iter().find(|r| r.handle == handle))
            .or_else(|| self.doc.block_records.get(&table.block_name));
        let Some(record) = record else {
            return false;
        };
        if record.entity_handles.is_empty() || is_unresolved_xref(record) {
            return false;
        }
        let key = record.name.to_ascii_lowercase();
        if self.stack.contains(&key) {
            return false;
        }
        // The block is saved already turned to the table's direction (a
        // table turned 90° stores block lines along +Y and MTEXT with
        // direction (0,1)), so it is only moved to the insertion point.
        let at = table.insertion_point;
        let placed = Transform::from_matrix(Matrix4 {
            m: [
                [1.0, 0.0, 0.0, at.x],
                [0.0, 1.0, 0.0, at.y],
                [0.0, 0.0, 1.0, at.z],
                [0.0, 0.0, 0.0, 1.0],
            ],
        })
        .then(transform);
        let child = Frame::from_insert(self.doc, frame, &table.common);
        let mut child_path = path.to_vec();
        child_path.push(table.common.handle);
        let handles = self.ordered_handles(record);
        self.stack.insert(key.clone());
        for handle in &handles {
            if let Some(entity) = self.doc.get_entity(*handle) {
                self.draw(entity, &child, &placed, &child_path);
            }
        }
        self.stack.remove(&key);
        true
    }

    /// Draw AutoCAD's cached dimension picture when the DIMENSION references a
    /// non-empty anonymous block.  That block already contains the exact lines,
    /// arrow solids and text AutoCAD displays, including any custom arrowheads
    /// or text placement, so drawing it is the only way to match the editor
    /// one-to-one.  Returns `false` when the block is missing or empty so the
    /// caller can fall back to regenerating the geometry from the dimension.
    fn draw_dimension_block(
        &mut self,
        dimension: &crate::entities::Dimension,
        frame: &Frame,
        transform: &Transform,
        path: &[Handle],
    ) -> bool {
        let base = dimension.base();
        let block_name = &base.block_name;
        if block_name.is_empty() {
            return false;
        }
        let Some(record) = self.doc.block_records.get(block_name) else {
            return false;
        };
        if record.entity_handles.is_empty() {
            return false;
        }
        if is_unresolved_xref(record) {
            return false;
        }
        let key = block_name.to_ascii_lowercase();
        if self.stack.contains(&key) {
            return false;
        }
        let child = Frame::from_insert(self.doc, frame, &base.common);
        // Group 12 places the block (in the dimension's OCS); it is zero for a dimension
        // drawn in place, not for one inside a block definition (#1074).
        let offset = Matrix3::arbitrary_axis(base.normal) * base.insertion_point;
        let placed = Transform::from_matrix(Matrix4::translation(offset.x, offset.y, offset.z)).then(transform);
        let mut child_path = path.to_vec();
        child_path.push(base.common.handle);
        let handles = self.ordered_handles(record);
        self.stack.insert(key.clone());
        for handle in &handles {
            if let Some(entity) = self.doc.get_entity(*handle) {
                self.draw(entity, &child, &placed, &child_path);
            }
        }
        self.stack.remove(&key);
        true
    }

    /// Sets the runs `explode` makes of an MTEXT one after another, as they measure. They come with their places in the
    /// object coordinates of its plane and leave with those in the drawing, which a label is drawn from.
    fn layout_mtext_parts(&mut self, mtext: &crate::entities::MText, parts: &mut [EntityType]) {
        let (x_axis, y_axis) = mtext_text_axes(mtext);
        let to_drawing = Matrix3::arbitrary_axis(mtext.normal);

        // A run after a tab keeps its stop (or goes past it, when the
        // measured text before it is longer than laid out).
        let tabs = crate::entities::modification::explode::mtext_tab_starts(mtext);
        let mut row_y: Option<f64> = None;
        let mut row_start = Vector3::ZERO;
        let mut advance = 0.0;
        for (index, part) in parts.iter_mut().enumerate() {
            let EntityType::Text(text) = part else {
                continue;
            };
            let place = to_drawing * text.insertion_point;
            let y = (place - mtext.insertion_point).dot(&y_axis);
            if row_y.is_none_or(|previous| (previous - y).abs() > 1e-7) {
                row_y = Some(y);
                row_start = place;
                advance = 0.0;
            } else if tabs.get(index).copied().unwrap_or(false) {
                advance = f64::max(advance, (place - row_start).dot(&x_axis));
            }
            text.insertion_point = row_start + x_axis * advance;
            if text.alignment_point.is_some() {
                text.alignment_point = Some(text.insertion_point);
            }
            advance += self.text_advance(text);
        }
    }

    /// The background mask (flag 1, in the drawing's background colour with
    /// flag 2) under an MTEXT's laid-out lines and its text frame (flag 16)
    /// around them (#1080): the lines' extents, at least the defined width,
    /// grown on every side by `background_scale` - 1 times the text height.
    /// Where the ink of `text` lies: left, bottom, right and top from the start
    /// of its baseline, along and across the text. `None` when nothing in it
    /// has ink.
    fn ink_box(&mut self, text: &Text) -> Option<[f64; 4]> {
        let height = text.height.abs();
        let width_factor = self.width_factor_of(text);
        let mut ink = [f64::MAX, f64::MAX, f64::MIN, f64::MIN];
        let mut add = |left: f64, bottom: f64, right: f64, top: f64| {
            ink = [ink[0].min(left), ink[1].min(bottom), ink[2].max(right), ink[3].max(top)];
        };
        let mut pen = 0.0;
        let cap = self.cap_ratio(&text.style);
        let ttf = match self.font_for(&text.style)? {
            FaceFont::TrueType(font) => Some(font.clone()),
            FaceFont::Shape(_) => None,
        };
        let Some(font) = ttf else {
            let Some(FaceFont::Shape(font)) = self.font_for(&text.style) else {
                return None;
            };
            let y = height / font.above();
            let x = y * width_factor;
            for ch in text.value.chars() {
                let (chains, advance) = font.glyph_for_char(ch);
                for p in chains.iter().flatten() {
                    add((pen + p.x) * x, p.y * y, (pen + p.x) * x, p.y * y);
                }
                pen += advance;
            }
            return (ink[0] <= ink[2]).then_some(ink);
        };
        // A TEXT height is a cap height; the font measures in ems.
        #[cfg(feature = "render")]
        {
            let y = height / cap;
            let x = y * width_factor;
            let font = self.ttf_font(&font)?;
            for ch in text.value.chars() {
                let glyph = font.metrics(ch, 1000.0);
                let b = glyph.bounds;
                if b.width > 0.0 && b.height > 0.0 {
                    let left = pen + f64::from(b.xmin) / 1000.0;
                    add(
                        left * x,
                        f64::from(b.ymin) / 1000.0 * y,
                        (left + f64::from(b.width) / 1000.0) * x,
                        f64::from(b.ymin + b.height) / 1000.0 * y,
                    );
                }
                pen += f64::from(glyph.advance_width) / 1000.0;
            }
            (ink[0] <= ink[2]).then_some(ink)
        }
        #[cfg(not(feature = "render"))]
        {
            let _ = (height, cap, width_factor, font, pen, &mut add);
            None
        }
    }

    /// The width and height of the ink of `mtext`, laid out as it is drawn.
    fn mtext_ink_size(&mut self, mtext: &crate::entities::MText) -> Option<(f64, f64)> {
        let mut parts = EntityType::MText(Box::new(mtext.clone())).explode();
        self.layout_mtext_parts(mtext, &mut parts);
        let (x_axis, y_axis) = mtext_text_axes(mtext);
        let mut all = [f64::MAX, f64::MAX, f64::MIN, f64::MIN];
        for part in &parts {
            let EntityType::Text(text) = part else {
                continue;
            };
            let Some(ink) = self.ink_box(text) else {
                continue;
            };
            let relative = text.insertion_point - mtext.insertion_point;
            let advance = self.text_advance(text) / self.cap_ratio(&text.style);
            let x = relative.dot(&x_axis)
                - match text.horizontal_alignment {
                    crate::entities::TextHorizontalAlignment::Center => advance / 2.0,
                    crate::entities::TextHorizontalAlignment::Right => advance,
                    _ => 0.0,
                };
            let y = relative.dot(&y_axis);
            all = [
                all[0].min(x + ink[0]),
                all[1].min(y + ink[1]),
                all[2].max(x + ink[2]),
                all[3].max(y + ink[3]),
            ];
        }
        (all[0] <= all[2]).then_some((all[2] - all[0], all[3] - all[1]))
    }

    fn draw_mtext_background(
        &mut self,
        mtext: &crate::entities::MText,
        parts: &[EntityType],
        entity: &EntityType,
        frame: &Frame,
        transform: &Transform,
        source: &EntityRef,
    ) {
        let flags = mtext.background_fill_flags;
        // Flag 2 only says what colour a mask has: on its own there is none.
        if flags & (1 | 16) == 0 {
            return;
        }
        let (x_axis, y_axis) = mtext_text_axes(mtext);
        let (mut min, mut max) = ([f64::MAX; 2], [f64::MIN; 2]);
        // Sideways the box goes round the ink: not round a letter's side
        // bearings, nor a space at the end of a line.
        let mut sides = [f64::MAX, f64::MIN];
        for part in parts {
            let EntityType::Text(text) = part else {
                continue;
            };
            let relative = text.insertion_point - mtext.insertion_point;
            let (x, y) = (relative.dot(&x_axis), relative.dot(&y_axis));
            let advance = self.text_advance(text) / self.cap_ratio(&text.style);
            // A centred or right line hangs from its point, not right of it.
            let x = x - match text.horizontal_alignment {
                crate::entities::TextHorizontalAlignment::Center => advance / 2.0,
                crate::entities::TextHorizontalAlignment::Right => advance,
                _ => 0.0,
            };
            min = [min[0].min(x), min[1].min(y)];
            max = [max[0].max(x + advance), max[1].max(y + text.height.abs())];
            if let Some(ink) = self.ink_box(text) {
                sides = [sides[0].min(x + ink[0]), sides[1].max(x + ink[2])];
            }
        }
        if min[0] > max[0] {
            return;
        }
        if sides[0] <= sides[1] {
            (min[0], max[0]) = (sides[0], sides[1]);
        }
        if mtext.rectangle_width > 0.0 {
            use crate::entities::AttachmentPoint as At;
            let width = mtext.rectangle_width;
            let left = match mtext.attachment_point {
                At::TopLeft | At::MiddleLeft | At::BottomLeft => 0.0,
                At::TopCenter | At::MiddleCenter | At::BottomCenter => -width / 2.0,
                At::TopRight | At::MiddleRight | At::BottomRight => -width,
            };
            (min[0], max[0]) = (min[0].min(left), max[0].max(left + width));
        }
        let margin = (mtext.background_scale - 1.0).max(0.0) * mtext.height.abs();
        let corner = |x: f64, y: f64| {
            transform.apply(mtext.insertion_point + x_axis * x + y_axis * y)
        };
        let ring = [
            corner(min[0] - margin, min[1] - margin),
            corner(max[0] + margin, min[1] - margin),
            corner(max[0] + margin, max[1] + margin),
            corner(min[0] - margin, max[1] + margin),
        ];
        if flags & 1 != 0 {
            let triangles = fan_triangles(&ring);
            if flags & 2 != 0 {
                // The drawing's background: the GPU supplies it.
                self.emit_fill(&triangles, entity, frame, source.clone(), true);
            } else {
                let mut filled = entity.clone();
                filled.common_mut().color = mtext.background_color;
                self.emit_fill(&triangles, &filled, frame, source.clone(), false);
            }
        }
        if flags & 16 != 0 {
            let outline = [ring[0], ring[1], ring[2], ring[3], ring[0]];
            self.emit_dedicated(&outline, entity, frame, source.clone());
        }
    }

    /// Cap height as a part of the em, to turn an advance measured at a TEXT
    /// height into the drawn width.
    fn cap_ratio(&mut self, style: &str) -> f64 {
        match self.font_for(style) {
            Some(FaceFont::TrueType(font)) => {
                #[cfg(feature = "render")]
                {
                    let font = font.clone();
                    self.ttf_font(&font)
                        .map_or(1.0, |f| f.metrics('H', 1000.0).height as f64 / 1000.0)
                }
                #[cfg(not(feature = "render"))]
                {
                    let _ = font;
                    1.0
                }
            }
            _ => 1.0,
        }
    }

    /// The entity's width factor times its style's.
    fn width_factor_of(&self, text: &Text) -> f64 {
        let entity_width = if text.width_factor == 0.0 {
            1.0
        } else {
            text.width_factor
        };
        let style_width = self
            .doc
            .text_styles
            .get(&text.style)
            .map(|style| {
                if style.width_factor == 0.0 {
                    1.0
                } else {
                    style.width_factor
                }
            })
            .unwrap_or(1.0);
        entity_width * style_width
    }

    fn text_advance(&mut self, text: &Text) -> f64 {
        let height = text.height.abs();
        if height <= 1e-12 {
            return 0.0;
        }
        let width_factor = self.width_factor_of(text);
        let fallback =
            crate::entities::text::estimated_width_in_heights(&text.value) * height * width_factor;
        let Some(face) = self.font_for(&text.style) else {
            return fallback;
        };
        match face {
            FaceFont::Shape(font) => {
                text.value
                    .chars()
                    .map(|ch| font.glyph_for_char(ch).1)
                    .sum::<f64>()
                    * height
                    / font.above()
                    * width_factor
            }
            FaceFont::TrueType(font) => {
                #[cfg(feature = "render")]
                {
                    let font = font.clone();
                    let Some(font) = self.ttf_font(&font) else {
                        return fallback;
                    };
                    text.value
                        .chars()
                        .map(|ch| font.metrics(ch, 1.0).advance_width as f64)
                        .sum::<f64>()
                        * height
                        * width_factor
                }
                #[cfg(not(feature = "render"))]
                {
                    let _ = font;
                    fallback
                }
            }
        }
    }

    fn ordered_handles(&self, record: &crate::tables::BlockRecord) -> Vec<Handle> {
        let handles = record.entity_handles.clone();
        if self.doc.header.sort_entities & (4 | 16) == 0 {
            return handles;
        }
        let Some(table) = sort_table(self.doc, record, &self.sort_tables) else {
            return handles;
        };
        let mut ordered: Vec<(u64, usize, Handle)> = handles
            .into_iter()
            .enumerate()
            .map(|(index, handle)| {
                let key = table.get_sort_handle(handle).unwrap_or(handle).value();
                (key, index, handle)
            })
            .collect();
        ordered.sort_by(|left, right| left.0.cmp(&right.0).then(left.1.cmp(&right.1)));
        ordered.into_iter().map(|(_, _, handle)| handle).collect()
    }

    fn emit_dedicated(
        &mut self,
        points: &[Vector3],
        entity: &EntityType,
        frame: &Frame,
        source: EntityRef,
    ) {
        self.emit_path(points, entity, frame, source, DrawPath::Dedicated);
    }

    fn emit_path(
        &mut self,
        points: &[Vector3],
        entity: &EntityType,
        frame: &Frame,
        source: EntityRef,
        path: DrawPath,
    ) {
        let style = self.styles.share(resolve_style(
            self.doc,
            entity.common(),
            frame,
            &self.visual,
            self.sheet,
        ));
        let marks = pattern_elements(
            self.doc,
            entity.common(),
            frame,
            &self.visual,
            self.pattern_scale,
            self.block_scale,
        );
        let marks = self.drawable_marks(marks);
        let marks = self.measured_marks(marks, || points.to_vec(), entity, frame, &source);
        let lengths: Vec<f64> = marks.iter().map(|mark| mark.length).collect();
        let whole = self.keeps_pattern(&marks);
        self.scene.dash_vertices += emit_chain(
            &mut self.scene.strokes,
            points,
            &lengths,
            style,
            source.clone(),
            path,
            whole.then_some(&mut self.patterns),
        );
        self.place_complex(points, &marks, entity, frame, source);
    }

    fn emit_plain(
        &mut self,
        points: &[Vector3],
        lengths: &[f64],
        style: std::sync::Arc<super::scene::Style>,
        source: EntityRef,
    ) {
        self.scene.dash_vertices += emit_chain(
            &mut self.scene.strokes,
            points,
            lengths,
            style,
            source,
            DrawPath::Dedicated,
            None,
        );
    }

    /// Whether a curve with `marks` keeps its pattern whole: in
    /// [`LinetypeMode::Pattern`](super::LinetypeMode::Pattern), unless a mark
    /// draws text or a shape (those curves stay cut, their marks placed
    /// between the dashes).
    fn keeps_pattern(&self, marks: &[super::style::PatternMark]) -> bool {
        self.linetype_mode == super::LinetypeMode::Pattern
            && !self.measuring
            && !marks.iter().any(is_complex_mark)
    }

    fn place_complex(
        &mut self,
        points: &[Vector3],
        marks: &[super::style::PatternMark],
        entity: &EntityType,
        frame: &Frame,
        source: EntityRef,
    ) {
        if !marks.iter().any(is_complex_mark) {
            return;
        }
        let length = polyline_length(points);
        let period: f64 = marks.iter().map(|mark| mark.length.abs()).sum();
        if length <= 1e-9 || period <= 1e-12 {
            return;
        }
        // Too dense: `emit_chain` draws the curve continuous, without marks.
        let Some(repeats) = super::dash::pattern_repeats(length, period) else {
            return;
        };
        let stretch = length / (repeats * period);
        let mut cursor = 0.0;
        for _ in 0..repeats as usize {
            for mark in marks {
                let span = mark.length.abs() * stretch;
                if is_complex_mark(mark) {
                    if let Some((position, tangent)) = point_along(points, cursor + span * 0.5) {
                        self.place_mark(position, tangent, mark, entity, frame, source.clone());
                    }
                }
                cursor += span;
            }
        }
    }

    /// Draw the text or shape of one complex linetype mark for the curve
    /// point `position` with direction `tangent`.
    fn place_mark(
        &mut self,
        position: Vector3,
        tangent: Vector3,
        mark: &super::style::PatternMark,
        entity: &EntityType,
        frame: &Frame,
        source: EntityRef,
    ) {
        let mut angle = if mark.absolute {
            mark.rotation
        } else {
            tangent.y.atan2(tangent.x) + mark.rotation
        };
        let glyph_transform = self.active_transform;
        let glyph_scale = glyph_transform
            .apply_rotation(Vector3::UNIT_X)
            .length()
            .max(1e-9);
        let shape_scale = if matches!(
            self.font_for(mark.style_name.as_ref()),
            Some(FaceFont::Shape(_))
        ) {
            glyph_scale
        } else {
            1.0
        };
        let height = mark.scale.abs().max(1e-6) * shape_scale;
        let mut turned = Vector3::ZERO;
        if mark.upright {
            let steep = angle.sin().abs();
            if angle.cos() < 0.0 && steep < 0.999 {
                // Text turns about its own middle, so that it stays where it
                // lay: its corner goes to the opposite one.
                if let Some(text) = &mark.text {
                    let style = mark.style_name.as_ref();
                    let mut measured = Text::new();
                    measured.value = text.clone();
                    measured.height = height;
                    measured.style = style.to_string();
                    let width = self.text_advance(&measured) / self.cap_ratio(style);
                    let (sin, cos) = angle.sin_cos();
                    turned = (Vector3::new(cos, sin, 0.0) * width
                        + Vector3::new(-sin, cos, 0.0) * height)
                        * glyph_scale;
                }
                angle += std::f64::consts::PI;
            }
        }
        let side = Vector3::new(-tangent.y, tangent.x, 0.0);
        let anchor = position + tangent * mark.offset_along + side * mark.offset_perp + turned;
        let text = mark.text.clone().unwrap_or_default();
        self.draw_label_with_transforms(
            &super::text_draw::GlyphLabel {
                text: &text,
                shape_number: mark.shape_number,
                insertion: anchor,
                alignment: anchor,
                use_alignment: false,
                height,
                rotation: angle,
                width_factor: 1.0,
                oblique: 0.0,
                horizontal: 0,
                vertical: 0,
                normal: Vector3::UNIT_Z,
                backward: false,
                upside_down: false,
                lines: &[],
            },
            mark.style_name.as_ref(),
            entity,
            frame,
            &Transform::identity(),
            &glyph_transform,
            source,
        );
    }

    fn emit_dot(
        &mut self,
        points: &[Vector3],
        entity: &EntityType,
        frame: &Frame,
        source: EntityRef,
    ) {
        let style = self.styles.share(resolve_style(
            self.doc,
            entity.common(),
            frame,
            &self.visual,
            self.sheet,
        ));
        self.scene.strokes.push(Stroke {
            points: points.to_vec(),
            closed: false,
            dot: true,
            style,
            source,
            path: DrawPath::Dedicated,
            curves: Vec::new(),
            pattern: None,
            order: 0,
        });
    }

    fn emit_analytic(
        &mut self,
        curves: &[Curve],
        samples: &[Vector3],
        entity: &EntityType,
        frame: &Frame,
        source: EntityRef,
    ) {
        let style = self.styles.share(resolve_style(
            self.doc,
            entity.common(),
            frame,
            &self.visual,
            self.sheet,
        ));
        let marks = pattern_elements(
            self.doc,
            entity.common(),
            frame,
            &self.visual,
            self.pattern_scale,
            self.block_scale,
        );
        let marks = self.drawable_marks(marks);
        let marks = self.measured_marks(
            marks,
            || curve_polyline(curves, samples),
            entity,
            frame,
            &source,
        );
        let lengths: Vec<f64> = marks.iter().map(|mark| mark.length).collect();
        let whole = self.keeps_pattern(&marks);
        self.scene.dash_vertices += emit_curve_chain(
            &mut self.scene.strokes,
            curves,
            samples,
            &lengths,
            style,
            source.clone(),
            DrawPath::Dedicated,
            self.curve_samples,
            whole.then_some(&mut self.patterns),
        );
        if marks.iter().any(is_complex_mark) {
            let along = curve_polyline(curves, samples);
            self.place_complex(&along, &marks, entity, frame, source);
        }
    }

    /// A wide polyline along `points`, drawn with its linetype: the band
    /// `solid` cut to its dashes, each as wide as the polyline is at its place,
    /// then the linetype's text and shapes, placed as along a thin polyline.
    /// `widths` holds the start and end width of each step of `points`. A
    /// continuous linetype, or no width anywhere, leaves the band whole.
    fn emit_wide_polyline(
        &mut self,
        points: &[Vector3],
        widths: &[(f64, f64)],
        solid: Vec<Vector3>,
        entity: &EntityType,
        frame: &Frame,
        source: EntityRef,
    ) {
        let marks = pattern_elements(
            self.doc,
            entity.common(),
            frame,
            &self.visual,
            self.pattern_scale,
            self.block_scale,
        );
        let marks = self.drawable_marks(marks);
        let marks = self.measured_marks(marks, || points.to_vec(), entity, frame, &source);
        let lengths: Vec<f64> = marks.iter().map(|mark| mark.length).collect();
        let has_width = widths.iter().any(|&(from, to)| from > 1e-9 || to > 1e-9);
        let triangles = if lengths.len() < 2 || !has_width {
            solid
        } else {
            let runs = fit_runs(polyline_length(points), &lengths);
            runs_on_segments(points, &runs)
                .into_iter()
                .filter_map(|piece| match piece {
                    SegmentPiece::Dash {
                        start,
                        end,
                        step,
                        along,
                    } => {
                        let &(from, to) = widths.get(step)?;
                        let width = |t: f64| from + (to - from) * t;
                        let (w0, w1) = (width(along.0), width(along.1));
                        Some(wide_triangles(&[start, end], w0, w1, Vector3::UNIT_Z))
                    }
                    SegmentPiece::Dot(_) => None,
                })
                .flatten()
                .collect()
        };
        self.emit_fill(&triangles, entity, frame, source.clone(), false);
        self.place_complex(points, &marks, entity, frame, source);
    }

    fn emit_lwpolyline(
        &mut self,
        poly: &LwPolyline,
        transform: &Transform,
        entity: &EntityType,
        frame: &Frame,
        source: EntityRef,
    ) {
        let points = world(transform, lwpolyline_points(poly));
        if lw_has_bulge(poly) {
            let curves: Vec<Curve> = lwpolyline_curves(poly)
                .into_iter()
                .map(|curve| transform_curve(transform, curve))
                .collect();
            self.emit_analytic(&curves, &points, entity, frame, source);
        } else {
            self.emit_dedicated(&points, entity, frame, source);
        }
    }

    fn emit_polyline2d(
        &mut self,
        poly: &crate::entities::Polyline2D,
        transform: &Transform,
        entity: &EntityType,
        frame: &Frame,
        source: EntityRef,
    ) {
        let points = world(transform, polyline2d_points(poly));
        if polyline2d_has_bulge(poly) {
            let curves: Vec<Curve> = polyline2d_curves(poly)
                .into_iter()
                .map(|curve| transform_curve(transform, curve))
                .collect();
            self.emit_analytic(&curves, &points, entity, frame, source);
        } else {
            self.emit_dedicated(&points, entity, frame, source);
        }
    }

    fn emit_fill(
        &mut self,
        triangles: &[Vector3],
        entity: &EntityType,
        frame: &Frame,
        source: EntityRef,
        background: bool,
    ) {
        self.emit_fill_colors(triangles, Vec::new(), entity, frame, source, background);
    }

    fn emit_fill_colors(
        &mut self,
        triangles: &[Vector3],
        vertex_rgb: Vec<[u8; 3]>,
        entity: &EntityType,
        frame: &Frame,
        source: EntityRef,
        background: bool,
    ) {
        if triangles.len() < 3 {
            self.fallback(entity, frame, source);
            return;
        }
        let mut style = resolve_style(self.doc, entity.common(), frame, &self.visual, self.sheet);
        let background = background
            || self.visual.face_color == visual_style::FaceColorMode::Background
            || (self.visual.faces == visual_style::FaceShading::None
                && self.visual.hidden_removal);
        if !background {
            apply_face_color(&mut style.rgb, self.visual.face_color);
        }
        let style = self.styles.share(style);
        self.scene.fills.push(super::scene::Fill {
            triangles: triangles.to_vec(),
            style,
            source,
            path: DrawPath::Dedicated,
            background,
            vertex_rgb,
            normals: Vec::new(),
            lighting: if background {
                visual_style::LightingModel::None
            } else {
                self.visual.lighting
            },
            analytic: None,
            order: 0,
        });
    }

    fn draw_acis(
        &mut self,
        data: &crate::entities::solid3d::AcisData,
        entity: &EntityType,
        frame: &Frame,
        transform: &Transform,
        source: EntityRef,
    ) {
        let Some(document) = data.parse() else {
            self.fallback(entity, frame, source);
            return;
        };
        let tess = super::tess::tessellate_with_tolerance(&document, self.chord_tolerance);
        if tess.triangles.is_empty() && tess.edges.is_empty() && tess.edge_curves.is_empty() {
            self.fallback(entity, frame, source);
            return;
        }
        let lighting = self.visual.lighting;
        let face_opacity = self.visual.face_opacity;
        let edges_mode = self.visual.edges;
        let wireframe = self.solid_style == super::SolidStyle::Wireframe;
        // Hidden styles draw faces so they can mask edges behind them, even
        // when a custom style leaves the face model off.
        let occluder = self.visual.hidden_removal
            && self.visual.faces == visual_style::FaceShading::None;
        let draw_faces =
            !wireframe && (self.visual.faces != visual_style::FaceShading::None || occluder);
        let analytic_surface = draw_faces
            .then_some(tess.surface.as_ref())
            .flatten()
            .and_then(|surface| transform_surface(transform, surface));
        if draw_faces && !tess.triangles.is_empty() {
            let triangles = world(transform, tess.triangles);
            self.emit_fill(&triangles, entity, frame, source.clone(), occluder);
            if let Some(fill) = self.scene.fills.last_mut() {
                fill.normals = align_normals_to_triangles(
                    &triangles,
                    transform_normals(transform, &tess.normals),
                );
                if lighting == visual_style::LightingModel::None
                    && self.solid_style == super::SolidStyle::Wireframe
                {
                    fill.normals.clear();
                }
                fill.style = self
                    .styles
                    .edit(&fill.style, |style| style.opacity *= face_opacity as f32);
                // The GPU surface pass evaluates the same face analytically.
                // Keeping the triangles lets clipping and picking fall back to
                // the mesh whenever the descriptor cannot be used.
                if fill.style.opacity > 0.0 && !fill.background {
                    fill.analytic = analytic_surface;
                }
            }
        }
        let draw_edges = wireframe || edges_mode != visual_style::EdgeMode::None;
        if draw_edges {
            for edge in &tess.edges {
                if edge.len() >= 2 {
                    self.emit_dedicated(
                        &world(transform, edge.clone()),
                        entity,
                        frame,
                        source.clone(),
                    );
                }
            }
            for curve in &tess.edge_curves {
                let curve = transform_curve(transform, curve.clone());
                let samples = sample_curve(&curve, 16);
                self.emit_analytic(
                    std::slice::from_ref(&curve),
                    &samples,
                    entity,
                    frame,
                    source.clone(),
                );
            }
        }
        if wireframe || edges_mode == visual_style::EdgeMode::Isolines {
            for curve in &tess.isoline_curves {
                let curve = transform_curve(transform, curve.clone());
                let samples = sample_curve(&curve, 16);
                self.emit_analytic(
                    std::slice::from_ref(&curve),
                    &samples,
                    entity,
                    frame,
                    source.clone(),
                );
            }
            for line in &tess.isolines {
                if line.len() >= 2 {
                    self.emit_dedicated(
                        &world(transform, line.clone()),
                        entity,
                        frame,
                        source.clone(),
                    );
                }
            }
        }
    }

    fn draw_mesh_entity(
        &mut self,
        mesh: &crate::entities::Mesh,
        entity: &EntityType,
        frame: &Frame,
        transform: &Transform,
        source: EntityRef,
    ) {
        let faces = mesh
            .faces
            .iter()
            .map(|face| face.indices().to_vec())
            .collect::<Vec<_>>();
        self.draw_faceted(&mesh.vertices, &faces, entity, frame, transform, source);
    }

    fn draw_polyface(
        &mut self,
        mesh: &crate::entities::PolyfaceMesh,
        entity: &EntityType,
        frame: &Frame,
        transform: &Transform,
        source: EntityRef,
    ) {
        let vertices = mesh
            .vertices
            .iter()
            .map(|vertex| vertex.location)
            .collect::<Vec<_>>();
        let mut faces = Vec::new();
        let mut edges = Vec::new();
        for face in &mesh.faces {
            let indices = [
                face.index1,
                face.index2,
                face.index3,
                if face.is_quad() { face.index4 } else { 0 },
            ];
            let mut polygon = Vec::new();
            for (edge_index, index) in indices.into_iter().enumerate() {
                if index == 0 {
                    continue;
                }
                let slot = index.unsigned_abs() as usize;
                if slot == 0 || slot > vertices.len() {
                    continue;
                }
                polygon.push(slot - 1);
                let invisible = match edge_index {
                    0 => face.is_edge1_invisible(),
                    1 => face.is_edge2_invisible(),
                    2 => face.is_edge3_invisible(),
                    _ => face.is_edge4_invisible(),
                };
                if !invisible {
                    let next = indices
                        .iter()
                        .cycle()
                        .skip(edge_index + 1)
                        .find(|candidate| **candidate != 0)
                        .copied()
                        .unwrap_or(0);
                    let next_slot = next.unsigned_abs() as usize;
                    if next_slot > 0 && next_slot <= vertices.len() {
                        edges.push(vec![vertices[slot - 1], vertices[next_slot - 1]]);
                    }
                }
            }
            if polygon.len() >= 3 {
                faces.push(polygon);
            }
        }
        let mut tess = super::tess::facet_faces(&vertices, &faces);
        tess.edges.clear();
        self.emit_tess(&tess, edges, entity, frame, transform, source);
    }

    fn draw_polygon_mesh(
        &mut self,
        mesh: &crate::entities::polygon_mesh::PolygonMesh,
        entity: &EntityType,
        frame: &Frame,
        transform: &Transform,
        source: EntityRef,
    ) {
        let vertices = mesh
            .vertices
            .iter()
            .map(|vertex| vertex.location)
            .collect::<Vec<_>>();
        let tess = super::tess::facet_grid(
            &vertices,
            mesh.m_vertex_count.max(0) as usize,
            mesh.n_vertex_count.max(0) as usize,
            mesh.is_closed_m(),
            mesh.is_closed_n(),
        );
        self.emit_tess(&tess, Vec::new(), entity, frame, transform, source);
    }

    fn draw_faceted(
        &mut self,
        vertices: &[Vector3],
        faces: &[Vec<usize>],
        entity: &EntityType,
        frame: &Frame,
        transform: &Transform,
        source: EntityRef,
    ) {
        if faces.is_empty() {
            self.fallback(entity, frame, source);
            return;
        }
        let tess = super::tess::facet_faces(vertices, faces);
        self.emit_tess(&tess, Vec::new(), entity, frame, transform, source);
    }

    fn emit_tess(
        &mut self,
        tess: &super::tess::Tessellation,
        extra_edges: Vec<Vec<Vector3>>,
        entity: &EntityType,
        frame: &Frame,
        transform: &Transform,
        source: EntityRef,
    ) {
        if tess.triangles.is_empty() && tess.edges.is_empty() && extra_edges.is_empty() {
            self.fallback(entity, frame, source);
            return;
        }
        let lighting = self.visual.lighting;
        let face_opacity = self.visual.face_opacity;
        let occluder = self.visual.hidden_removal
            && self.visual.faces == visual_style::FaceShading::None;
        let draw_faces = self.solid_style != super::SolidStyle::Wireframe
            && (self.visual.faces != visual_style::FaceShading::None || occluder);
        if draw_faces && !tess.triangles.is_empty() {
            let triangles = world(transform, tess.triangles.clone());
            self.emit_fill(&triangles, entity, frame, source.clone(), occluder);
            if let Some(fill) = self.scene.fills.last_mut() {
                fill.normals = align_normals_to_triangles(
                    &triangles,
                    transform_normals(transform, &tess.normals),
                );
                if lighting == visual_style::LightingModel::None
                    && self.solid_style == super::SolidStyle::Wireframe
                {
                    fill.normals.clear();
                }
                fill.style = self
                    .styles
                    .edit(&fill.style, |style| style.opacity *= face_opacity as f32);
            }
        }
        let draw_edges = self.solid_style == super::SolidStyle::Wireframe
            || self.visual.edges != visual_style::EdgeMode::None;
        if !draw_edges {
            return;
        }
        for edge in tess.edges.iter().chain(extra_edges.iter()) {
            if edge.len() >= 2 {
                self.emit_dedicated(
                    &world(transform, edge.clone()),
                    entity,
                    frame,
                    source.clone(),
                );
            }
        }
    }

    fn draw_light(
        &mut self,
        light: &crate::entities::Light,
        entity: &EntityType,
        frame: &Frame,
        transform: &Transform,
        source: EntityRef,
    ) {
        let position = light.position;
        let size = 1.0;
        let arms = [
            vec![
                position + Vector3::new(-size, 0.0, 0.0),
                position + Vector3::new(size, 0.0, 0.0),
            ],
            vec![
                position + Vector3::new(0.0, -size, 0.0),
                position + Vector3::new(0.0, size, 0.0),
            ],
            vec![
                position + Vector3::new(0.0, 0.0, -size),
                position + Vector3::new(0.0, 0.0, size),
            ],
        ];
        for arm in arms {
            self.emit_dedicated(&world(transform, arm), entity, frame, source.clone());
        }
        if (light.target - position).length_squared() > 1e-8 {
            self.emit_dedicated(
                &world(transform, vec![position, light.target]),
                entity,
                frame,
                source,
            );
        }
    }

    fn draw_camera(
        &mut self,
        view_handle: Handle,
        entity: &EntityType,
        frame: &Frame,
        transform: &Transform,
        source: EntityRef,
    ) {
        let Some(view) = self
            .doc
            .views
            .iter()
            .find(|view| view.handle == view_handle)
        else {
            self.scene.skipped.push(SkippedEntity {
                kind: "Camera".to_string(),
                reason: "camera view was not found".to_string(),
                source,
            });
            return;
        };
        let direction = if view.direction.length_squared() > 1e-12 {
            view.direction.normalize()
        } else {
            Vector3::UNIT_Z
        };
        let distance = view.lens_length.abs().max(1.0);
        let eye = view.target + direction * distance;
        let side = if direction.x.abs() < 0.9 {
            direction.cross(&Vector3::UNIT_X).normalize()
        } else {
            direction.cross(&Vector3::UNIT_Y).normalize()
        };
        let up = side.cross(&direction).normalize();
        let span = distance * 0.2;
        let corners = [
            view.target + side * span + up * span,
            view.target - side * span + up * span,
            view.target - side * span - up * span,
            view.target + side * span - up * span,
        ];
        for index in 0..4 {
            self.emit_dedicated(
                &world(transform, vec![eye, corners[index]]),
                entity,
                frame,
                source.clone(),
            );
            self.emit_dedicated(
                &world(transform, vec![corners[index], corners[(index + 1) % 4]]),
                entity,
                frame,
                source.clone(),
            );
        }
    }

    fn draw_ray(
        &mut self,
        ray: &crate::entities::Ray,
        entity: &EntityType,
        frame: &Frame,
        transform: &Transform,
        source: EntityRef,
    ) {
        self.draw_infinite(
            ray.base_point,
            ray.direction,
            false,
            entity,
            frame,
            transform,
            source,
        );
    }

    fn draw_xline(
        &mut self,
        line: &crate::entities::XLine,
        entity: &EntityType,
        frame: &Frame,
        transform: &Transform,
        source: EntityRef,
    ) {
        self.draw_infinite(
            line.base_point,
            line.direction,
            true,
            entity,
            frame,
            transform,
            source,
        );
    }

    #[expect(clippy::too_many_arguments, reason = "the line's geometry, the entity it belongs to and the frame and transform it is drawn in")]
    fn draw_infinite(
        &mut self,
        origin: Vector3,
        direction: Vector3,
        both_ways: bool,
        entity: &EntityType,
        frame: &Frame,
        transform: &Transform,
        source: EntityRef,
    ) {
        if direction.length_squared() <= 1e-18 {
            self.scene.skipped.push(SkippedEntity {
                kind: kind_of(entity).to_string(),
                reason: "direction is zero".to_string(),
                source,
            });
            return;
        }
        let direction = direction.normalize();
        let reach = infinite_reach(self.doc);
        let start = if both_ways {
            origin - direction * reach
        } else {
            origin
        };
        let end = origin + direction * reach;
        self.emit_path(
            &world(transform, vec![start, end]),
            entity,
            frame,
            source,
            DrawPath::Infinite,
        );
    }

    #[expect(clippy::too_many_arguments, reason = "the box's geometry and clips, the entity it belongs to and the frame and transform it is drawn in")]
    fn draw_point_cloud_box(
        &mut self,
        min: Vector3,
        max: Vector3,
        clips: &[crate::entities::PointCloudClip],
        entity: &EntityType,
        frame: &Frame,
        transform: &Transform,
        source: EntityRef,
    ) {
        if !extent_is_real(min, max) {
            self.scene.skipped.push(SkippedEntity {
                kind: kind_of(entity).to_string(),
                reason: "point cloud extents were not stored".to_string(),
                source,
            });
            return;
        }
        self.draw_extent_edges(min, max, entity, frame, transform, source.clone());
        for clip in clips {
            if clip.vertices.len() < 2 {
                continue;
            }
            let mut points: Vec<Vector3> = clip
                .vertices
                .iter()
                .map(|point| Vector3::new(point.x, point.y, min.z))
                .collect();
            points.push(points[0]);
            self.emit_dedicated(&world(transform, points), entity, frame, source.clone());
        }
    }

    fn draw_coordination(
        &mut self,
        data: &crate::entities::CoordinationModelData,
        entity: &EntityType,
        frame: &Frame,
        transform: &Transform,
        source: EntityRef,
    ) {
        let definition = self
            .doc
            .objects
            .get(&data.definition_handle)
            .and_then(|object| match object {
                crate::objects::ObjectType::ClassObject(class) => match &class.data {
                    crate::objects::ClassObjectData::NavisworksModelDefinition(definition) => {
                        Some(definition)
                    }
                    _ => None,
                },
                _ => None,
            });
        let Some(definition) = definition else {
            self.scene.skipped.push(SkippedEntity {
                kind: "CoordinationModel".to_string(),
                reason: "coordination model extents were not stored".to_string(),
                source,
            });
            return;
        };
        if !extent_is_real(definition.extents_min, definition.extents_max) {
            self.scene.skipped.push(SkippedEntity {
                kind: "CoordinationModel".to_string(),
                reason: "coordination model extents were not stored".to_string(),
                source,
            });
            return;
        }
        let scale = if data.unit_factor.is_finite() && data.unit_factor.abs() > 1e-12 {
            data.unit_factor
        } else {
            1.0
        };
        let placement = matrix_from_rows(&data.transform);
        let corners = box_corners(definition.extents_min, definition.extents_max)
            .map(|corner| placement.transform_point(corner * scale));
        for edge in box_edges(&corners) {
            self.emit_dedicated(
                &world(transform, edge.to_vec()),
                entity,
                frame,
                source.clone(),
            );
        }
    }

    fn draw_cached_graphics(
        &mut self,
        entity: &EntityType,
        frame: &Frame,
        transform: &Transform,
        source: EntityRef,
    ) {
        let kind = kind_of(entity).to_string();
        let Some(graphics) = entity.common().proxy_graphics() else {
            self.scene.skipped.push(SkippedEntity {
                kind,
                reason: "proxy graphics were not stored".to_string(),
                source,
            });
            return;
        };
        if !self.draw_proxy_records(&graphics, entity, frame, transform, source.clone()) {
            self.scene.skipped.push(SkippedEntity {
                kind,
                reason: "proxy graphics had no supported records".to_string(),
                source,
            });
        }
    }

    #[cfg(feature = "aec")]
    fn draw_aec(
        &mut self,
        data: &crate::classes::ToolsetEntity,
        entity: &EntityType,
        frame: &Frame,
        transform: &Transform,
        source: EntityRef,
    ) {
        let mut drew = false;
        if data.dxf_name.eq_ignore_ascii_case("AEC_MVBLOCK_REF")
            || data.dxf_name.eq_ignore_ascii_case("AEC_MASKBLOCK_REF")
        {
            drew = self.draw_aec_block(data, entity, frame, transform, &source);
        }
        if !drew {
            for profile in &data.profiles {
                if profile.len() >= 2 {
                    self.emit_dedicated(
                        &world(transform, profile.clone()),
                        entity,
                        frame,
                        source.clone(),
                    );
                    drew = true;
                }
            }
        }
        if !drew {
            self.draw_cached_graphics(entity, frame, transform, source);
        }
    }

    #[cfg(feature = "arch")]
    fn draw_arch(
        &mut self,
        data: &crate::classes::ToolsetEntity,
        entity: &EntityType,
        frame: &Frame,
        transform: &Transform,
        source: EntityRef,
    ) {
        use crate::classes::aec::arch::ArchKind;

        let mut drew = false;
        match data.arch_kind() {
            ArchKind::Wall => {
                if let Some(wall) = data.straight_wall_geometry() {
                    let direction = wall.end - wall.start;
                    let left = Vector3::new(-direction.y, direction.x, 0.0);
                    if left.length_squared() > 1e-18 {
                        let left = left.normalize();
                        let (right_offset, left_offset) = wall.body_offsets();
                        let (a, b) = (left * right_offset, left * left_offset);
                        let ring = vec![
                            wall.start + a,
                            wall.end + a,
                            wall.end + b,
                            wall.start + b,
                            wall.start + a,
                        ];
                        self.emit_dedicated(&world(transform, ring), entity, frame, source.clone());
                        drew = true;
                    }
                }
            }
            ArchKind::Door | ArchKind::Window | ArchKind::Opening => {
                if let Some(opening) = crate::classes::aec::arch::opening_geometry(data) {
                    for points in opening_symbol(&opening, data.arch_kind()) {
                        self.emit_dedicated(
                            &world(transform, points),
                            entity,
                            frame,
                            source.clone(),
                        );
                    }
                    drew = true;
                }
            }
            ArchKind::Stair => {
                if let Some(stair) = crate::classes::aec::arch::stair_geometry(data) {
                    for points in stair_symbol(&stair) {
                        self.emit_dedicated(
                            &world(transform, points),
                            entity,
                            frame,
                            source.clone(),
                        );
                    }
                    drew = true;
                }
            }
            ArchKind::Railing => {
                if let Some(railing) = crate::classes::aec::arch::railing_geometry(data) {
                    for points in railing_symbol(&railing) {
                        self.emit_dedicated(
                            &world(transform, points),
                            entity,
                            frame,
                            source.clone(),
                        );
                    }
                    drew = true;
                }
            }
            ArchKind::CurtainWall => {
                if let Some(wall) = crate::classes::aec::arch::curtain_wall_geometry(data) {
                    for points in curtain_wall_symbol(&wall) {
                        self.emit_dedicated(
                            &world(transform, points),
                            entity,
                            frame,
                            source.clone(),
                        );
                    }
                    drew = true;
                }
            }
            ArchKind::ColumnGrid | ArchKind::CeilingGrid => {
                if let Some(grid) = crate::classes::aec::arch::grid_geometry(data) {
                    for points in grid_symbol(&grid) {
                        self.emit_dedicated(
                            &world(transform, points),
                            entity,
                            frame,
                            source.clone(),
                        );
                    }
                    drew = true;
                }
            }
            _ => {}
        }
        if !drew {
            self.draw_aec(data, entity, frame, transform, source);
        }
    }

    #[cfg(feature = "aec")]
    /// Draw the block representation referenced by an AEC multi-view block.
    ///
    /// AEC stores the drawable representation in ordinary block records linked
    /// from the `AEC_MVBLOCK_DEF` object. The entity's own profile is only the
    /// bounding box of that block, so map the block extents onto the profile
    /// extents and draw the block itself.
    fn draw_aec_block(
        &mut self,
        data: &crate::classes::ToolsetEntity,
        entity: &EntityType,
        frame: &Frame,
        transform: &Transform,
        source: &EntityRef,
    ) -> bool {
        let decoded = data.decode();
        let Some(placement) = decoded.placement else {
            return false;
        };
        if !placement.rigid || !point_is_finite(placement.origin) {
            return false;
        }

        let mut block_names = Vec::new();
        let mut collect = |object: &crate::classes::ToolsetObject| {
            let object = object.decode();
            for handle in object.handles {
                if let Some(block) = self
                    .doc
                    .block_records
                    .iter()
                    .find(|block| block.handle == Handle::new(handle))
                {
                    if !block.entity_handles.is_empty() {
                        block_names.push(block.name.clone());
                    }
                }
            }
        };
        for handle in &decoded.handles {
            if let Some((_, object)) = self
                .doc
                .objects
                .get(&Handle::new(*handle))
                .and_then(|object| object.toolset_record())
            {
                if object.dxf_name.to_ascii_uppercase().contains("MVBLOCK_DEF")
                    || object.dxf_name.to_ascii_uppercase().contains("MASKBLOCK")
                {
                    collect(object);
                }
            }
        }
        if block_names.is_empty() {
            return false;
        }
        block_names.sort_by_key(|name| aec_block_rank(name));
        block_names.dedup();
        let Some(name) = block_names
            .iter()
            .find(|name| self.doc.block_records.get(name).is_some())
        else {
            return false;
        };

        let Some(source_bounds) = self.block_bounds(name) else {
            return false;
        };
        let Some(target_bounds) = profile_bounds(&data.profiles) else {
            return false;
        };
        let basis = Transform::from_matrix(Matrix4 {
            m: [
                [
                    placement.x_axis.x,
                    placement.y_axis.x,
                    placement.z_axis.x,
                    0.0,
                ],
                [
                    placement.x_axis.y,
                    placement.y_axis.y,
                    placement.z_axis.y,
                    0.0,
                ],
                [
                    placement.x_axis.z,
                    placement.y_axis.z,
                    placement.z_axis.z,
                    0.0,
                ],
                [0.0, 0.0, 0.0, 1.0],
            ],
        });
        let rotated = transform_bounds(&basis, source_bounds.0, source_bounds.1);
        let source_center = (source_bounds.0 + source_bounds.1) * 0.5;
        let target_center = (target_bounds.0 + target_bounds.1) * 0.5;
        let mut scale = Vector3::new(1.0, 1.0, 1.0);
        for (axis, source_axis) in [
            (0, Vector3::UNIT_X),
            (1, Vector3::UNIT_Y),
            (2, Vector3::UNIT_Z),
        ] {
            let source_extent = project_extent(rotated.0, rotated.1, source_axis);
            let target_extent = project_extent(target_bounds.0, target_bounds.1, source_axis);
            if source_extent > 1e-9 && target_extent > 1e-9 {
                let value = target_extent / source_extent;
                if value.is_finite() && value > 0.0 {
                    match axis {
                        0 => scale.x = value,
                        1 => scale.y = value,
                        _ => scale.z = value,
                    }
                }
            }
        }
        if !point_is_finite(scale) {
            return false;
        }
        if scale.x.abs().max(scale.y.abs()).max(scale.z.abs()) > 1.0e6
            || scale.x.abs().min(scale.y.abs()).min(scale.z.abs()) < 1.0e-6
        {
            return false;
        }
        let local = Transform::from_translation(-source_center)
            .then(&basis)
            .then(&Transform::from_scaling(scale))
            .then(&Transform::from_translation(target_center));
        let final_transform = local.then(transform);
        let mut path = source.insert_path.to_vec();
        path.push(entity.common().handle);
        let child_frame = Frame::from_insert(self.doc, frame, entity.common());
        let saved_block_scale = self.block_scale;
        self.block_scale *= plane_block_scale(scale.x, scale.y);
        self.walk_block(name, &child_frame, &final_transform, &path);
        self.block_scale = saved_block_scale;
        true
    }

    #[cfg(feature = "arch")]
    fn block_bounds(&self, name: &str) -> Option<(Vector3, Vector3)> {
        let mut min = Vector3::new(f64::INFINITY, f64::INFINITY, f64::INFINITY);
        let mut max = Vector3::new(f64::NEG_INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
        let mut found = false;
        for entity in self.doc.entities_in_block(name) {
            let bounds = entity.as_entity().bounding_box();
            if !bounds.min.x.is_finite()
                || !bounds.min.y.is_finite()
                || !bounds.min.z.is_finite()
                || !bounds.max.x.is_finite()
                || !bounds.max.y.is_finite()
                || !bounds.max.z.is_finite()
            {
                continue;
            }
            min = Vector3::new(
                min.x.min(bounds.min.x),
                min.y.min(bounds.min.y),
                min.z.min(bounds.min.z),
            );
            max = Vector3::new(
                max.x.max(bounds.max.x),
                max.y.max(bounds.max.y),
                max.z.max(bounds.max.z),
            );
            found = true;
        }
        found.then_some((min, max))
    }

    fn draw_proxy_records(
        &mut self,
        graphics: &crate::entities::ProxyGraphics,
        entity: &EntityType,
        frame: &Frame,
        transform: &Transform,
        source: EntityRef,
    ) -> bool {
        let mut drew = false;
        for record in &graphics.records {
            match record {
                crate::entities::ProxyGraphicRecord::UnicodeText(text) => {
                    self.draw_label(
                        &super::text_draw::GlyphLabel {
                            text: &text.text,
                            shape_number: None,
                            insertion: text.position,
                            alignment: text.position,
                            use_alignment: false,
                            height: text.height.abs().max(1e-6),
                            rotation: text.direction.y.atan2(text.direction.x),
                            width_factor: if text.width_factor == 0.0 {
                                1.0
                            } else {
                                text.width_factor
                            },
                            oblique: text.oblique_angle,
                            horizontal: 0,
                            vertical: 0,
                            normal: text.normal,
                            backward: false,
                            upside_down: false,
                            lines: &[],
                        },
                        "Standard",
                        entity,
                        frame,
                        transform,
                        source.clone(),
                    );
                    drew = true;
                }
                crate::entities::ProxyGraphicRecord::Unknown {
                    record_type: 6,
                    data,
                } => {
                    if let Some(points) = crate::classes::toolset::polyline_from_type6(data) {
                        self.emit_dedicated(
                            &world(transform, points),
                            entity,
                            frame,
                            source.clone(),
                        );
                        drew = true;
                    }
                }
                crate::entities::ProxyGraphicRecord::FillOff
                | crate::entities::ProxyGraphicRecord::Unknown { .. } => {}
            }
        }
        drew
    }

    fn draw_placed_underlay(
        &mut self,
        underlay: &crate::entities::Underlay,
        entity: &EntityType,
        frame: &Frame,
        transform: &Transform,
        source: EntityRef,
    ) {
        if !underlay
            .flags
            .contains(crate::entities::UnderlayDisplayFlags::ON)
        {
            self.scene.skipped.push(SkippedEntity {
                kind: "Underlay".to_string(),
                reason: "underlay is off".to_string(),
                source,
            });
            return;
        }
        let kind = if underlay.underlay_type == crate::entities::UnderlayType::Dgn {
            "dgn"
        } else {
            "dwf"
        };
        if underlay
            .flags
            .contains(crate::entities::UnderlayDisplayFlags::CLIPPING)
            && underlay.clip_boundary_vertices.len() >= 2
        {
            let mut points: Vec<Vector3> = underlay
                .clip_boundary_vertices
                .iter()
                .map(|point| place_underlay_local(underlay, point.x, point.y))
                .collect();
            points.push(points[0]);
            self.emit_dedicated(&world(transform, points), entity, frame, source.clone());
        }
        let path = self.underlay_path(underlay);
        let Some(bytes) = self.read_resource(&path) else {
            self.scene.skipped.push(SkippedEntity {
                kind: "Underlay".to_string(),
                reason: format!("{kind} file {path} was not found"),
                source,
            });
            return;
        };
        if underlay.underlay_type == crate::entities::UnderlayType::Dgn {
            self.scene.skipped.push(SkippedEntity {
                kind: "Underlay".to_string(),
                reason: "dgn elements were not decoded".to_string(),
                source,
            });
            return;
        }
        match super::external::read_dwf(&bytes) {
            Ok(vectors) => {
                let stroke_from = self.scene.strokes.len();
                let fill_from = self.scene.fills.len();
                let glyph_from = self.scene.glyphs.len();
                let picture_from = self.scene.pictures.len();
                for stroke in vectors.strokes {
                    let points = world(
                        transform,
                        stroke
                            .into_iter()
                            .map(|(x, y)| place_underlay_local(underlay, x, y))
                            .collect(),
                    );
                    self.emit_dedicated(&points, entity, frame, source.clone());
                }
                if underlay
                    .flags
                    .contains(crate::entities::UnderlayDisplayFlags::CLIPPING)
                    && !underlay.clip_inverted
                {
                    let boundary = world(transform, underlay.world_clip_boundary())
                        .into_iter()
                        .map(|point| Vector2::new(point.x, point.y))
                        .collect::<Vec<_>>();
                    clip_recent_geometry(
                        &mut self.scene,
                        &self.patterns.elements,
                        stroke_from,
                        fill_from,
                        glyph_from,
                        picture_from,
                        &boundary,
                        self.curve_samples,
                    );
                }
                apply_underlay_appearance(
                    &mut self.scene,
                    &mut self.styles,
                    stroke_from,
                    fill_from,
                    underlay,
                );
            }
            Err(reason) => {
                self.scene.skipped.push(SkippedEntity {
                    kind: "Underlay".to_string(),
                    reason: reason.to_string(),
                    source,
                });
            }
        }
    }

    fn draw_extent_edges(
        &mut self,
        min: Vector3,
        max: Vector3,
        entity: &EntityType,
        frame: &Frame,
        transform: &Transform,
        source: EntityRef,
    ) {
        let corners = box_corners(min, max);
        for edge in box_edges(&corners) {
            self.emit_dedicated(
                &world(transform, edge.to_vec()),
                entity,
                frame,
                source.clone(),
            );
        }
    }

    fn draw_raster(
        &mut self,
        image: &crate::entities::RasterImage,
        entity: &EntityType,
        frame: &Frame,
        transform: &Transform,
        source: EntityRef,
    ) {
        if !image
            .flags
            .contains(crate::entities::ImageDisplayFlags::SHOW_IMAGE)
        {
            self.scene.skipped.push(SkippedEntity {
                kind: "RasterImage".to_string(),
                reason: "image display is off".to_string(),
                source,
            });
            return;
        }
        if self.image_frame_shows() {
            self.draw_image_frame(image.corners(), entity, frame, transform, source.clone());
        }
        let path = self.image_file_path(image);
        let Some(bytes) = self.read_resource(&path) else {
            self.scene.skipped.push(SkippedEntity {
                kind: "RasterImage".to_string(),
                reason: format!("image file {path} was not found"),
                source,
            });
            return;
        };
        #[cfg(feature = "render")]
        match super::bitmap::decode(&bytes) {
            Ok(mut decoded) => {
                let opacity = super::bitmap::adjust(
                    &mut decoded,
                    image.brightness,
                    image.contrast,
                    image.fade,
                );
                if !image
                    .flags
                    .contains(crate::entities::ImageDisplayFlags::TRANSPARENCY_ON)
                {
                    for pixel in decoded.pixels.as_chunks_mut::<4>().0 {
                        pixel[3] = 255;
                    }
                }
                self.push_raster(image, &decoded, opacity, transform, source);
            }
            Err(reason) => {
                self.scene.skipped.push(SkippedEntity {
                    kind: "RasterImage".to_string(),
                    reason: reason.to_string(),
                    source,
                });
            }
        }
        #[cfg(not(feature = "render"))]
        {
            let _ = bytes;
            self.scene.skipped.push(SkippedEntity {
                kind: "RasterImage".to_string(),
                reason: "raster image decoding requires the render feature".to_string(),
                source,
            });
        }
    }

    fn draw_ole(
        &mut self,
        ole: &crate::entities::Ole2Frame,
        entity: &EntityType,
        frame: &Frame,
        transform: &Transform,
        source: EntityRef,
    ) {
        let corners = ole_corners(ole.upper_left_corner, ole.lower_right_corner);
        self.draw_image_frame(corners, entity, frame, transform, source.clone());
        let Some(presentation) = ole.presentation() else {
            self.scene.skipped.push(SkippedEntity {
                kind: "Ole2Frame".to_string(),
                reason: "ole frame had no picture".to_string(),
                source,
            });
            return;
        };
        match presentation {
            crate::entities::OlePresentation::Raster(bytes)
            | crate::entities::OlePresentation::Dib(bytes) => {
                #[cfg(feature = "render")]
                match super::bitmap::decode(&bytes) {
                    Ok(decoded) => {
                        self.push_picture(&decoded, corners, 1.0, transform, source);
                    }
                    Err(reason) => {
                        self.scene.skipped.push(SkippedEntity {
                            kind: "Ole2Frame".to_string(),
                            reason: reason.to_string(),
                            source,
                        });
                    }
                }
                #[cfg(not(feature = "render"))]
                {
                    let _ = bytes;
                    self.scene.skipped.push(SkippedEntity {
                        kind: "Ole2Frame".to_string(),
                        reason: "raster image decoding requires the render feature".to_string(),
                        source,
                    });
                }
            }
            crate::entities::OlePresentation::Emf(bytes) => {
                self.draw_metafile(
                    super::metafile::parse_emf(&bytes),
                    corners,
                    entity,
                    frame,
                    transform,
                    source,
                );
            }
            crate::entities::OlePresentation::Wmf(bytes) => {
                self.draw_metafile(
                    super::metafile::parse_wmf(&bytes),
                    corners,
                    entity,
                    frame,
                    transform,
                    source,
                );
            }
        }
    }

    fn draw_underlay(
        &mut self,
        underlay: &crate::entities::Underlay,
        entity: &EntityType,
        frame: &Frame,
        transform: &Transform,
        source: EntityRef,
    ) {
        if underlay.underlay_type != crate::entities::UnderlayType::Pdf {
            self.draw_placed_underlay(underlay, entity, frame, transform, source);
            return;
        }
        if !underlay
            .flags
            .contains(crate::entities::UnderlayDisplayFlags::ON)
        {
            self.scene.skipped.push(SkippedEntity {
                kind: "Underlay".to_string(),
                reason: "pdf underlay is off".to_string(),
                source,
            });
            return;
        }
        let path = self.underlay_path(underlay);
        let Some(bytes) = self.read_resource(&path) else {
            self.scene.skipped.push(SkippedEntity {
                kind: "Underlay".to_string(),
                reason: format!("pdf file {path} was not found"),
                source,
            });
            return;
        };
        let page = underlay_page(self.doc, underlay);
        match super::pdf_page::read_page(&bytes, page) {
            Ok(vectors) => {
                let empty = vectors.strokes.is_empty() && vectors.fills.is_empty();
                let stroke_from = self.scene.strokes.len();
                let fill_from = self.scene.fills.len();
                let glyph_from = self.scene.glyphs.len();
                let picture_from = self.scene.pictures.len();
                let map = |point: (f64, f64)| {
                    underlay_point(underlay, vectors.media_min, vectors.media_max, point)
                };
                for stroke in vectors.strokes {
                    let points = world(transform, stroke.into_iter().map(map).collect());
                    self.emit_dedicated(&points, entity, frame, source.clone());
                }
                for fill in vectors.fills {
                    let ring: Vec<Vector3> = fill.into_iter().map(map).collect();
                    let triangles = fan_triangles(&world(transform, ring));
                    self.emit_fill(&triangles, entity, frame, source.clone(), false);
                }
                let page_frame = [
                    map((vectors.media_min.0, vectors.media_min.1)),
                    map((vectors.media_max.0, vectors.media_min.1)),
                    map((vectors.media_max.0, vectors.media_max.1)),
                    map((vectors.media_min.0, vectors.media_max.1)),
                    map((vectors.media_min.0, vectors.media_min.1)),
                ];
                self.emit_dedicated(
                    &world(transform, page_frame.to_vec()),
                    entity,
                    frame,
                    source.clone(),
                );
                if underlay
                    .flags
                    .contains(crate::entities::UnderlayDisplayFlags::CLIPPING)
                    && !underlay.clip_inverted
                    && underlay.clip_boundary_vertices.len() >= 3
                {
                    let boundary = world(transform, underlay.world_clip_boundary())
                        .into_iter()
                        .map(|point| Vector2::new(point.x, point.y))
                        .collect::<Vec<_>>();
                    clip_recent_geometry(
                        &mut self.scene,
                        &self.patterns.elements,
                        stroke_from,
                        fill_from,
                        glyph_from,
                        picture_from,
                        &boundary,
                        self.curve_samples,
                    );
                }
                apply_underlay_appearance(
                    &mut self.scene,
                    &mut self.styles,
                    stroke_from,
                    fill_from,
                    underlay,
                );
                if empty {
                    self.scene.skipped.push(SkippedEntity {
                        kind: "Underlay".to_string(),
                        reason: "pdf page had no supported path operators".to_string(),
                        source,
                    });
                }
            }
            Err(reason) => {
                self.scene.skipped.push(SkippedEntity {
                    kind: "Underlay".to_string(),
                    reason: reason.to_string(),
                    source,
                });
            }
        }
    }

    fn draw_arc_text(
        &mut self,
        data: &crate::entities::ArcAlignedTextData,
        entity: &EntityType,
        frame: &Frame,
        transform: &Transform,
        source: EntityRef,
    ) {
        let style_name = if data.style_name.is_empty() {
            "Standard"
        } else {
            data.style_name.as_str()
        };
        let (advances, above) = {
            let Some(face) = self.font_for(style_name) else {
                self.scene.skipped.push(SkippedEntity {
                    kind: "ArcAlignedText".to_string(),
                    reason: format!("font for style {style_name} was not found"),
                    source,
                });
                return;
            };
            match face {
                FaceFont::Shape(font) => (
                    data.text
                        .chars()
                        .map(|ch| font.glyph_for_char(ch).1)
                        .collect::<Vec<_>>(),
                    font.above(),
                ),
                FaceFont::TrueType(font) => {
                    #[cfg(feature = "render")]
                    let advances = {
                        let font = font.clone();
                        self.ttf_font(&font)
                            .map(|font| {
                                data.text
                                    .chars()
                                    .map(|ch| font.metrics(ch, 1.0).advance_width as f64)
                                    .collect::<Vec<_>>()
                            })
                            .unwrap_or_else(|| vec![0.5; data.text.chars().count()])
                    };
                    #[cfg(not(feature = "render"))]
                    let advances = {
                        let _ = font;
                        vec![0.5; data.text.chars().count()]
                    };
                    (advances, 1.0)
                }
            }
        };
        let unit = if data.text_size > 0.0 && above > 0.0 {
            data.text_size / above
        } else {
            data.text_size.abs().max(1.0)
        };
        let widths: Vec<f64> = advances
            .iter()
            .map(|advance| advance * unit * data.x_scale.abs().max(1e-6) + data.character_spacing)
            .collect();
        let anchors = arc_anchors(
            data.center,
            data.radius + data.offset_from_arc,
            data.start_angle,
            &widths,
            data.reverse,
        );
        for (ch, anchor) in data.text.chars().zip(anchors) {
            let text = ch.to_string();
            self.draw_label(
                &super::text_draw::GlyphLabel {
                    text: &text,
                    shape_number: None,
                    insertion: anchor.position,
                    alignment: anchor.position,
                    use_alignment: false,
                    height: data.text_size.abs().max(1e-6),
                    rotation: anchor.rotation,
                    width_factor: data.x_scale.abs().max(1e-6),
                    oblique: 0.0,
                    horizontal: 0,
                    vertical: 0,
                    normal: data.normal,
                    backward: false,
                    upside_down: false,
                    lines: &[],
                },
                style_name,
                entity,
                frame,
                transform,
                source.clone(),
            );
        }
    }

    fn draw_remote_text(
        &mut self,
        data: &crate::entities::RemoteTextData,
        entity: &EntityType,
        frame: &Frame,
        transform: &Transform,
        source: EntityRef,
    ) {
        let style_name = if data.style_name.is_empty() {
            "Standard"
        } else {
            data.style_name.as_str()
        };
        self.draw_label(
            &super::text_draw::GlyphLabel {
                text: &data.text,
                shape_number: None,
                insertion: data.position,
                alignment: data.position,
                use_alignment: false,
                height: data.height.abs().max(1e-6),
                rotation: data.rotation,
                width_factor: 1.0,
                oblique: 0.0,
                horizontal: 0,
                vertical: 0,
                normal: data.normal,
                backward: false,
                upside_down: false,
                lines: &[],
            },
            style_name,
            entity,
            frame,
            transform,
            source,
        );
    }

    fn draw_geo_marker(
        &mut self,
        data: &crate::entities::GeoPositionMarkerData,
        entity: &EntityType,
        frame: &Frame,
        transform: &Transform,
        source: EntityRef,
    ) {
        let radius = if data.radius > 1e-9 { data.radius } else { 1.0 };
        let circle = crate::entities::Circle::from_coords(
            data.position.x,
            data.position.y,
            data.position.z,
            radius,
        );
        self.emit_analytic(
            &[transform_curve(transform, circle_curve(&circle))],
            &world(transform, circle_points(&circle)),
            entity,
            frame,
            source.clone(),
        );
        if data.landing_gap.abs() > 1e-9 {
            self.emit_dedicated(
                &world(
                    transform,
                    vec![
                        data.position,
                        data.position + Vector3::new(0.0, 0.0, -data.landing_gap),
                    ],
                ),
                entity,
                frame,
                source.clone(),
            );
        }
        if data.mtext_visible {
            if let Some(mtext) = &data.embedded_mtext {
                let mtext = EntityType::MText(Box::new(mtext.clone()));
                // The text belongs to the leader: same rank, see `draw_exploded`.
                self.draw_inner(&mtext, frame, transform, &[]);
            }
        }
    }

    fn draw_metafile(
        &mut self,
        picture: Option<super::metafile::MetaPicture>,
        corners: [Vector3; 4],
        entity: &EntityType,
        frame: &Frame,
        transform: &Transform,
        source: EntityRef,
    ) {
        let Some(picture) = picture else {
            self.scene.skipped.push(SkippedEntity {
                kind: "Ole2Frame".to_string(),
                reason: "metafile was not recognized".to_string(),
                source,
            });
            return;
        };
        if picture.strokes.is_empty() && picture.fills.is_empty() {
            self.scene.skipped.push(SkippedEntity {
                kind: "Ole2Frame".to_string(),
                reason: "metafile had no supported records".to_string(),
                source,
            });
            return;
        }
        let map = |point: (f64, f64)| meta_point(picture.bounds, corners, point);
        for stroke in picture.strokes {
            self.emit_dedicated(
                &world(transform, stroke.into_iter().map(map).collect()),
                entity,
                frame,
                source.clone(),
            );
        }
        for fill in picture.fills {
            let ring: Vec<Vector3> = fill.into_iter().map(map).collect();
            self.emit_fill(
                &fan_triangles(&world(transform, ring)),
                entity,
                frame,
                source.clone(),
                false,
            );
        }
    }

    /// A layout leaves a raster image's frame out when IMAGEFRAME hides it (0)
    /// or keeps it to the screen (2).
    fn image_frame_shows(&self) -> bool {
        !self.sheet
            || !self.doc.objects.values().any(|object| {
                matches!(object, crate::objects::ObjectType::RasterVariables(settings)
                    if matches!(settings.display_image_frame, 0 | 2))
            })
    }

    fn draw_image_frame(
        &mut self,
        corners: [Vector3; 4],
        entity: &EntityType,
        frame: &Frame,
        transform: &Transform,
        source: EntityRef,
    ) {
        let mut points = corners.to_vec();
        points.push(corners[0]);
        self.emit_dedicated(&world(transform, points), entity, frame, source);
    }

    #[cfg(feature = "render")]
    fn push_raster(
        &mut self,
        image: &crate::entities::RasterImage,
        decoded: &super::bitmap::RgbaImage,
        opacity: f32,
        transform: &Transform,
        source: EntityRef,
    ) {
        let clipped = image.clipping_enabled
            && image
                .flags
                .contains(crate::entities::ImageDisplayFlags::USE_CLIPPING_BOUNDARY)
            && image.clip_boundary.vertices.len() >= 2;
        let (triangles, uvs) = if clipped {
            clip_triangles(image)
        } else {
            quad_triangles(image.corners(), image.size.x as f32, image.size.y as f32)
        };
        self.scene.pictures.push(super::scene::Picture {
            triangles: world(transform, triangles),
            uvs,
            rgba: decoded.pixels.clone(),
            width: decoded.width,
            height: decoded.height,
            opacity,
            source,
            order: 0,
        });
    }

    #[cfg(feature = "render")]
    fn push_picture(
        &mut self,
        decoded: &super::bitmap::RgbaImage,
        corners: [Vector3; 4],
        opacity: f32,
        transform: &Transform,
        source: EntityRef,
    ) {
        let (triangles, uvs) = quad_triangles(corners, decoded.width as f32, decoded.height as f32);
        self.scene.pictures.push(super::scene::Picture {
            triangles: world(transform, triangles),
            uvs,
            rgba: decoded.pixels.clone(),
            width: decoded.width,
            height: decoded.height,
            opacity,
            source,
            order: 0,
        });
    }

    fn image_file_path(&self, image: &crate::entities::RasterImage) -> String {
        if !image.file_path.is_empty() {
            return image.file_path.clone();
        }
        image
            .definition_handle
            .and_then(|handle| self.doc.objects.get(&handle))
            .and_then(|object| match object {
                crate::objects::ObjectType::ImageDefinition(definition) => {
                    Some(definition.file_name.clone())
                }
                _ => None,
            })
            .unwrap_or_default()
    }

    fn underlay_path(&self, underlay: &crate::entities::Underlay) -> String {
        self.doc
            .objects
            .get(&underlay.definition_handle)
            .and_then(|object| match object {
                crate::objects::ObjectType::UnderlayDefinition(definition) => {
                    Some(definition.file_path.clone())
                }
                _ => None,
            })
            .unwrap_or_default()
    }

    fn read_resource(&self, path: &str) -> Option<Vec<u8>> {
        if path.is_empty() {
            return None;
        }
        let direct = std::path::Path::new(path);
        if direct.is_file() {
            return std::fs::read(direct).ok();
        }
        for dir in self.resource_dirs {
            let candidate = dir.join(direct);
            if candidate.is_file() {
                return std::fs::read(candidate).ok();
            }
            if let Some(name) = direct.file_name() {
                let candidate = dir.join(name);
                if candidate.is_file() {
                    return std::fs::read(candidate).ok();
                }
            }
        }
        None
    }

    /// MPOLYGON: the loops translated by the offset vector, the fill in the
    /// fill colour (a monochrome gradient gives its first colour) drawn as a
    /// plain hatch, the edges of every loop (invalid loops included) in the
    /// entity's colour and linetype. `POLYDISPLAY` 1 shows the fill only, 2
    /// the edges only.
    fn draw_mpolygon(
        &mut self,
        hatch: &crate::entities::Hatch,
        entity: &EntityType,
        frame: &Frame,
        transform: &Transform,
        source: EntityRef,
    ) {
        let display = self
            .doc
            .drawing_variable("POLYDISPLAY")
            .and_then(|value| value.trim().parse::<i32>().ok());
        let offset = hatch.mpolygon_x_direction;
        let mut placed = hatch.clone();
        placed.is_mpolygon = false;
        for path in placed.paths.iter_mut().chain(placed.mpolygon_invalid_loops.iter_mut()) {
            translate_boundary(path, offset);
        }
        if display != Some(2) {
            let mut fill = placed.clone();
            fill.mpolygon_invalid_loops.clear();
            fill.common.color = match fill.gradient_color.colors.first() {
                Some(first) if fill.gradient_color.enabled => first.color,
                _ => hatch.mpolygon_hatch_color,
            };
            fill.gradient_color.enabled = false;
            // A loop that crosses itself (a bow tie) fills each of its lobes:
            // the loops are cut at their crossings, then filled even-odd.
            let rings: Vec<Vec<Vector2>> = fill
                .paths
                .iter()
                .map(|path| {
                    super::curves::path_ring(&fill, path)
                        .into_iter()
                        .map(|point| Vector2::new(point.x, point.y))
                        .collect::<Vec<_>>()
                })
                .flat_map(|ring| split_self_crossings(&ring, 0))
                .filter(|ring| ring.len() >= 3)
                .collect();
            fill.paths = rings
                .into_iter()
                .map(|ring| {
                    let mut path = crate::entities::BoundaryPath::new();
                    let mut edge = crate::entities::PolylineEdge::new(ring, true);
                    edge.is_closed = true;
                    path.add_edge(crate::entities::BoundaryEdge::Polyline(edge));
                    path
                })
                .collect();
            fill.style = crate::entities::HatchStyleType::Normal;
            // The pattern of a patterned MPOLYGON has no linetype.
            fill.common.linetype = "Continuous".to_string();
            fill.common.linetype_handle = None;
            if fill.pattern.name.trim().eq_ignore_ascii_case("SOLID") {
                fill.is_solid = true;
            }
            self.draw_inner(
                &EntityType::Hatch(Box::new(fill)),
                frame,
                transform,
                &source.insert_path,
            );
        }
        if display != Some(1) {
            self.emit_hatch_boundary(&placed, entity, frame, transform, &source);
            if !placed.mpolygon_invalid_loops.is_empty() {
                let mut invalid = placed.clone();
                invalid.paths = std::mem::take(&mut invalid.mpolygon_invalid_loops);
                self.emit_hatch_boundary(&invalid, entity, frame, transform, &source);
            }
        }
    }

    /// The boundary paths of `hatch`, as strokes.
    fn emit_hatch_boundary(
        &mut self,
        hatch: &crate::entities::Hatch,
        entity: &EntityType,
        frame: &Frame,
        transform: &Transform,
        source: &EntityRef,
    ) {
        for path in &hatch.paths {
            let mut curves: Vec<Curve> = boundary_curves(hatch, path)
                .into_iter()
                .map(|curve| transform_curve(transform, curve))
                .collect();
            let mut points = world(
                transform,
                super::curves::path_ring(hatch, path)
                    .into_iter()
                    .map(|point| super::curves::to_world(hatch, point))
                    .collect(),
            );
            if points.len() >= 2 {
                points.push(points[0]);
            }
            let curved = curves
                .iter()
                .any(|curve| !matches!(curve, Curve::Line { .. }));
            if curved {
                close_curve_gap(&mut curves);
                self.emit_analytic(&curves, &points, entity, frame, source.clone());
            } else if points.len() >= 2 {
                self.emit_dedicated(&points, entity, frame, source.clone());
            }
        }
    }

    fn fallback(&mut self, entity: &EntityType, frame: &Frame, source: EntityRef) {
        let kind = kind_of(entity).to_string();
        let bounds = entity.as_entity().bounding_box();
        let local_corners = box_corners(bounds.min, bounds.max);
        let corners =
            std::array::from_fn(|index| self.active_transform.apply(local_corners[index]));
        let style = self.styles.share(resolve_style(
            self.doc,
            entity.common(),
            frame,
            &self.visual,
            self.sheet,
        ));
        for edge in box_edges(&corners) {
            self.scene.strokes.push(Stroke {
                points: edge.to_vec(),
                closed: false,
                dot: false,
                style: std::sync::Arc::clone(&style),
                source: source.clone(),
                path: DrawPath::Fallback,
                curves: Vec::new(),
                pattern: None,
                order: 0,
            });
        }
        self.scene.fallbacks.push(FallbackEntry { kind, source });
    }
}

/// A path flagged "not closed" can hold several chains of edges, each missing its closing side (a footpath either side
/// of a road, say). BricsCAD closes each chain on itself; read as one loop they would be joined across the gap. Such a
/// path comes back as one path per chain.
fn close_open_chains(hatch: &crate::entities::Hatch) -> std::borrow::Cow<'_, crate::entities::Hatch> {
    use crate::entities::{BoundaryEdge, BoundaryPath};
    let open = |path: &BoundaryPath| {
        path.flags.is_not_closed() && path.edges.iter().all(|edge| !matches!(edge, BoundaryEdge::Polyline(_)))
    };
    if !hatch.paths.iter().any(open) {
        return std::borrow::Cow::Borrowed(hatch);
    }
    let ends = |edge: &BoundaryEdge| {
        let mut one = BoundaryPath::with_flags(crate::entities::BoundaryPathFlags::DEFAULT);
        one.edges.push(edge.clone());
        let ring = super::curves::path_ring(hatch, &one);
        Some((*ring.first()?, *ring.last()?))
    };
    let mut paths = Vec::with_capacity(hatch.paths.len());
    for path in &hatch.paths {
        if !open(path) {
            paths.push(path.clone());
            continue;
        }
        let points: Vec<_> = path.edges.iter().map(ends).collect();
        // A break is a jump large beside the path itself, not the rounding between two edges that meet.
        let (mut low, mut high) = ((f64::MAX, f64::MAX), (f64::MIN, f64::MIN));
        for (start, end) in points.iter().flatten() {
            for p in [start, end] {
                low = (low.0.min(p.x), low.1.min(p.y));
                high = (high.0.max(p.x), high.1.max(p.y));
            }
        }
        let slack = (high.0 - low.0).hypot(high.1 - low.1) * 1e-3;
        // Edges that touch, in whatever order and direction they are stored,
        // are one chain; only chains apart from each other are separate.
        let touch = |a: (Vector3, Vector3), b: (Vector3, Vector3)| {
            [a.0, a.1]
                .iter()
                .any(|p| [b.0, b.1].iter().any(|q| (p.x - q.x).hypot(p.y - q.y) <= slack))
        };
        let mut chain_of: Vec<usize> = (0..points.len()).collect();
        for i in 0..points.len() {
            for j in 0..i {
                if let (Some(a), Some(b)) = (points[i], points[j]) {
                    let (from, to) = (chain_of[i], chain_of[j]);
                    if from != to && touch(a, b) {
                        for chain in &mut chain_of {
                            if *chain == from {
                                *chain = to;
                            }
                        }
                    }
                }
            }
        }
        // An edge with no ends of its own stays with the one before it.
        for i in 1..points.len() {
            if points[i].is_none() {
                chain_of[i] = chain_of[i - 1];
            }
        }
        let mut seen: Vec<usize> = Vec::new();
        for &id in &chain_of {
            if seen.contains(&id) {
                continue;
            }
            seen.push(id);
            let mut chain = BoundaryPath::with_flags(path.flags);
            for (edge, &of) in path.edges.iter().zip(&chain_of) {
                if of == id {
                    chain.edges.push(edge.clone());
                }
            }
            paths.push(chain);
        }
    }
    let mut split = hatch.clone();
    split.paths = paths;
    std::borrow::Cow::Owned(split)
}

/// Whether `hatch` has a definition line its explode can draw (the lines
/// [`explode_hatch_bounded`](crate::entities::modification::explode::explode_hatch_bounded)
/// does not skip).
fn has_drawable_pattern_line(hatch: &crate::entities::Hatch) -> bool {
    hatch.pattern.lines.iter().any(|line| {
        line.angle.is_finite()
            && line.base_point.x.is_finite()
            && line.base_point.y.is_finite()
            && line.offset.x.is_finite()
            && line.offset.y.is_finite()
    })
}

#[expect(clippy::too_many_arguments, reason = "the scene, the marks where the viewport's geometry starts in each of its lists, and the viewport's clip settings")]
fn clip_viewport_depth(
    scene: &mut Scene,
    stroke_from: usize,
    fill_from: usize,
    glyph_from: usize,
    picture_from: usize,
    viewport: &crate::entities::Viewport,
    paper_transform: &Transform,
    curve_samples: bool,
) {
    if !viewport.status.front_clipping && !viewport.status.back_clipping {
        return;
    }
    let linear = Matrix3::from_rows(
        [
            paper_transform.matrix.m[0][0],
            paper_transform.matrix.m[0][1],
            paper_transform.matrix.m[0][2],
        ],
        [
            paper_transform.matrix.m[1][0],
            paper_transform.matrix.m[1][1],
            paper_transform.matrix.m[1][2],
        ],
        [
            paper_transform.matrix.m[2][0],
            paper_transform.matrix.m[2][1],
            paper_transform.matrix.m[2][2],
        ],
    );
    let inverse = linear.inverse();
    let translation = Vector3::new(
        paper_transform.matrix.m[0][3],
        paper_transform.matrix.m[1][3],
        paper_transform.matrix.m[2][3],
    );
    let depth = |point: Vector3| {
        let model = inverse
            .as_ref()
            .map(|transform| *transform * (point - translation))
            .unwrap_or(point);
        (model - viewport.view_target).dot(&viewport.view_direction)
    };
    let visible = |point: Vector3| {
        let value = depth(point);
        (!viewport.status.front_clipping || value <= viewport.front_clip_z)
            && (!viewport.status.back_clipping || value >= viewport.back_clip_z)
    };
    let strokes = scene
        .strokes
        .split_off(stroke_from.min(scene.strokes.len()));
    // Without chord samples the points of a curved stroke are only the ends
    // of its curves: test the curves between them too.
    let kept = |stroke: &Stroke| {
        stroke.points.iter().any(|point| visible(*point))
            || (!curve_samples
                && stroke
                    .curves
                    .iter()
                    .any(|curve| sample_curve(curve, 12).into_iter().any(visible)))
    };
    scene.strokes.extend(strokes.into_iter().filter(kept));
    let fills = scene.fills.split_off(fill_from.min(scene.fills.len()));
    scene.fills.extend(
        fills
            .into_iter()
            .filter(|fill| fill.triangles.iter().any(|point| visible(*point))),
    );
    let pictures = scene
        .pictures
        .split_off(picture_from.min(scene.pictures.len()));
    scene.pictures.extend(
        pictures
            .into_iter()
            .filter(|picture| picture.triangles.iter().any(|point| visible(*point))),
    );
    let glyphs = scene.glyphs.split_off(glyph_from.min(scene.glyphs.len()));
    scene
        .glyphs
        .extend(glyphs.into_iter().filter(|glyph| visible(glyph.anchor)));
}

/// Pattern of a curve of `length` kept whole, or `None` when `fit_runs`
/// would not draw `elements` as dashes (too dense, no period, too short):
/// such a curve is emitted as in `Cut` mode.
fn whole_pattern(
    patterns: Option<&mut PatternTable>,
    length: f64,
    elements: &[f64],
) -> Option<Box<StrokePattern>> {
    let patterns = patterns?;
    let stretch = fit_stretch(length, elements)?;
    Some(Box::new(StrokePattern {
        pattern: patterns.intern(elements),
        stretch,
        phase: 0.0,
    }))
}

/// Returns the vertices of the dashes it emitted (0 for a continuous chain).
///
/// With `patterns`, a curve whose pattern can be drawn stays one stroke that
/// carries it ([`LinetypeMode::Pattern`](super::LinetypeMode::Pattern)).
fn emit_chain(
    strokes: &mut Vec<Stroke>,
    points: &[Vector3],
    elements: &[f64],
    style: std::sync::Arc<super::scene::Style>,
    source: EntityRef,
    path: DrawPath,
    patterns: Option<&mut PatternTable>,
) -> usize {
    if points.len() < 2 {
        return 0;
    }
    let length = polyline_length(points);
    if length <= 1e-12 {
        return 0;
    }
    let patterned = elements.iter().any(|element| element.abs() > 1e-12);
    let pattern = if patterned {
        whole_pattern(patterns, length, elements)
    } else {
        None
    };
    if !patterned || pattern.is_some() {
        strokes.push(Stroke {
            points: points.to_vec(),
            closed: false,
            dot: false,
            style,
            source,
            path,
            curves: Vec::new(),
            pattern,
            order: 0,
        });
        return 0;
    }
    let before = strokes.len();
    let runs = fit_runs(length, elements);
    for piece in runs_on_segments(points, &runs) {
        let (points, dot) = match piece {
            SegmentPiece::Dash { start, end, .. } => (vec![start, end], false),
            SegmentPiece::Dot(point) => (vec![point, point], true),
        };
        strokes.push(Stroke {
            points,
            closed: false,
            dot,
            style: std::sync::Arc::clone(&style),
            source: source.clone(),
            path,
            curves: Vec::new(),
            pattern: None,
            order: 0,
        });
    }
    strokes[before..].iter().map(|stroke| stroke.points.len()).sum()
}

/// Returns the vertices of the dashes it emitted (0 for a continuous chain).
/// `patterns` as for [`emit_chain`].
///
/// Without `curve_samples`, a stroke with curves keeps only their ends.
#[expect(clippy::too_many_arguments, reason = "the curves, their samples and their drawing settings come from different sources")]
fn emit_curve_chain(
    strokes: &mut Vec<Stroke>,
    curves: &[Curve],
    samples: &[Vector3],
    elements: &[f64],
    style: std::sync::Arc<super::scene::Style>,
    source: EntityRef,
    path: DrawPath,
    curve_samples: bool,
    patterns: Option<&mut PatternTable>,
) -> usize {
    if curves.is_empty() {
        return emit_chain(strokes, samples, elements, style, source, path, patterns);
    }
    let length = path_length(curves);
    if length <= 1e-12 {
        return 0;
    }
    let patterned = elements.iter().any(|element| element.abs() > 1e-12);
    let pattern = if patterned {
        whole_pattern(patterns, length, elements)
    } else {
        None
    };
    if !patterned || pattern.is_some() {
        let points = if !curve_samples {
            curve_ends(curves)
        } else if samples.len() >= 2 {
            samples.to_vec()
        } else {
            curves
                .iter()
                .flat_map(|curve| sample_curve(curve, 8))
                .collect()
        };
        strokes.push(Stroke {
            points,
            closed: false,
            dot: false,
            style,
            source,
            path,
            curves: curves.to_vec(),
            pattern,
            order: 0,
        });
        return 0;
    }
    let before = strokes.len();
    for run in &fit_runs(length, elements) {
        match *run {
            Run::Dash { start, end } => {
                let pieces = extract_range(curves, start, end);
                if pieces.is_empty() {
                    continue;
                }
                let points = if curve_samples {
                    pieces
                        .iter()
                        .flat_map(|curve| sample_curve(curve, 8))
                        .collect()
                } else {
                    curve_ends(&pieces)
                };
                strokes.push(Stroke {
                    points,
                    closed: false,
                    dot: false,
                    style: std::sync::Arc::clone(&style),
                    source: source.clone(),
                    path,
                    curves: pieces,
                    pattern: None,
                    order: 0,
                });
            }
            Run::Dot { at } => {
                if let Some(point) = point_at_distance(curves, at) {
                    strokes.push(Stroke {
                        points: vec![point, point],
                        closed: false,
                        dot: true,
                        style: std::sync::Arc::clone(&style),
                        source: source.clone(),
                        path,
                        curves: Vec::new(),
                        pattern: None,
                        order: 0,
                    });
                }
            }
        }
    }
    strokes[before..].iter().map(|stroke| stroke.points.len()).sum()
}

fn sort_table<'a>(
    doc: &'a CadDocument,
    record: &crate::tables::BlockRecord,
    by_owner: &HashMap<Handle, &'a crate::objects::SortEntitiesTable>,
) -> Option<&'a crate::objects::SortEntitiesTable> {
    if let Some(entity) = doc.get_entity(record.block_entity_handle) {
        if let Some(dictionary) = entity.common().xdictionary_handle {
            if let Some(crate::objects::ObjectType::Dictionary(dictionary)) =
                doc.objects.get(&dictionary)
            {
                if let Some((_, handle)) = dictionary.entries.iter().find(|(name, _)| {
                    name.eq_ignore_ascii_case(crate::objects::SortEntitiesTable::DICTIONARY_KEY)
                }) {
                    if let Some(crate::objects::ObjectType::SortEntitiesTable(table)) =
                        doc.objects.get(handle)
                    {
                        return Some(table);
                    }
                }
            }
        }
    }
    by_owner.get(&record.handle).copied()
}

/// The sort entities table of each owner: the one with the lowest handle,
/// should a block have two, so every run draws it in the same order.
fn sort_tables_by_owner(doc: &CadDocument) -> HashMap<Handle, &crate::objects::SortEntitiesTable> {
    let mut found: Vec<_> = doc
        .objects
        .iter()
        .filter_map(|(handle, object)| match object {
            crate::objects::ObjectType::SortEntitiesTable(table) => Some((*handle, table)),
            _ => None,
        })
        .collect();
    found.sort_unstable_by_key(|(handle, _)| *handle);
    let mut tables = HashMap::new();
    for (_, table) in found {
        tables.entry(table.block_owner_handle).or_insert(table);
    }
    tables
}

/// Apply an entity/insert transform to an analytic surface descriptor.
/// Returns `None` for a non-similarity transform, where a sphere or torus
/// would become a general quadric the analytic shader cannot evaluate.
fn transform_surface(
    transform: &Transform,
    surface: &super::scene::CurvedSurface,
) -> Option<super::scene::CurvedSurface> {
    let m = &transform.matrix.m;
    let columns = [
        Vector3::new(m[0][0], m[1][0], m[2][0]),
        Vector3::new(m[0][1], m[1][1], m[2][1]),
        Vector3::new(m[0][2], m[1][2], m[2][2]),
    ];
    let lengths = [
        columns[0].length(),
        columns[1].length(),
        columns[2].length(),
    ];
    let scale = lengths[0];
    if scale <= 1e-12
        || (lengths[1] - scale).abs() > scale * 1e-6
        || (lengths[2] - scale).abs() > scale * 1e-6
    {
        return None;
    }
    let tolerance = scale * scale * 1e-6;
    if columns[0].dot(&columns[1]).abs() > tolerance
        || columns[0].dot(&columns[2]).abs() > tolerance
        || columns[1].dot(&columns[2]).abs() > tolerance
    {
        return None;
    }
    Some(match surface {
        super::scene::CurvedSurface::Sphere {
            center,
            radius,
            flip,
        } => super::scene::CurvedSurface::Sphere {
            center: transform.apply(*center),
            radius: radius * scale,
            flip: *flip,
        },
        super::scene::CurvedSurface::Torus {
            center,
            axis,
            east,
            north: _,
            major,
            minor,
            flip,
        } => {
            let axis = transform.apply_rotation(*axis).normalize();
            let east = transform.apply_rotation(*east).normalize();
            let north = axis.cross(&east).normalize();
            super::scene::CurvedSurface::Torus {
                center: transform.apply(*center),
                axis,
                east,
                north,
                major: major * scale,
                minor: minor * scale,
                flip: *flip,
            }
        }
    })
}

fn transform_normals(transform: &Transform, normals: &[Vector3]) -> Vec<Vector3> {
    let linear = Matrix3::from_rows(
        [
            transform.matrix.m[0][0],
            transform.matrix.m[0][1],
            transform.matrix.m[0][2],
        ],
        [
            transform.matrix.m[1][0],
            transform.matrix.m[1][1],
            transform.matrix.m[1][2],
        ],
        [
            transform.matrix.m[2][0],
            transform.matrix.m[2][1],
            transform.matrix.m[2][2],
        ],
    );
    let normal_matrix = linear.inverse().map(|matrix| matrix.transpose());
    let winding_sign = if linear.determinant() < 0.0 {
        -1.0
    } else {
        1.0
    };
    normals
        .iter()
        .map(|normal| {
            let turned = normal_matrix
                .as_ref()
                .map(|matrix| (*matrix * *normal) * winding_sign)
                .unwrap_or_else(|| transform.apply_rotation(*normal) * winding_sign);
            let length = turned.length();
            if length > 1e-12 {
                turned * (1.0 / length)
            } else {
                *normal
            }
        })
        .collect()
}

/// Keep interpolated vertex normals consistent with the winding of each
/// tessellated triangle.  ACIS loops can arrive with either orientation, while
/// the GPU's `front_facing` flag is derived from the emitted triangle winding.
/// Aligning the three normals as a group avoids abrupt lighting inversions at
/// loop seams and keeps Gooch shading stable for conceptual views.
fn align_normals_to_triangles(triangles: &[Vector3], mut normals: Vec<Vector3>) -> Vec<Vector3> {
    for (triangle, normal_triplet) in triangles.as_chunks::<3>().0.iter().zip(normals.as_chunks_mut::<3>().0.iter_mut()) {
        let geometric = (triangle[1] - triangle[0]).cross(&(triangle[2] - triangle[0]));
        if geometric.length_squared() <= 1e-24 {
            continue;
        }
        // The sum is proportional to the interpolated normal at the triangle's
        // center. A single corner can oppose the winding on a curved face.
        let average = normal_triplet[0] + normal_triplet[1] + normal_triplet[2];
        let reference = if average.length_squared() > 1e-24 {
            Some(average)
        } else {
            normal_triplet
                .iter()
                .copied()
                .find(|normal| normal.length_squared() > 1e-24)
        };
        if let Some(reference) = reference {
            if geometric.dot(&reference) < 0.0 {
                for normal in normal_triplet {
                    *normal = -*normal;
                }
            }
        }
    }
    normals
}

fn apply_face_color(rgb: &mut [u8; 3], mode: visual_style::FaceColorMode) {
    match mode {
        visual_style::FaceColorMode::Object => {}
        visual_style::FaceColorMode::Mono => {
            let gray = (0.299 * rgb[0] as f64 + 0.587 * rgb[1] as f64 + 0.114 * rgb[2] as f64)
                .round()
                .clamp(0.0, 255.0) as u8;
            *rgb = [gray, gray, gray];
        }
        visual_style::FaceColorMode::Tint => {
            rgb[0] = ((rgb[0] as f64 * 0.7 + 255.0 * 0.3).round()).clamp(0.0, 255.0) as u8;
            rgb[1] = ((rgb[1] as f64 * 0.75 + 180.0 * 0.25).round()).clamp(0.0, 255.0) as u8;
        }
        visual_style::FaceColorMode::Desaturate => {
            let gray = (rgb[0] as u16 + rgb[1] as u16 + rgb[2] as u16) / 3;
            for channel in rgb.iter_mut() {
                *channel = ((*channel as u16 + gray) / 2) as u8;
            }
        }
        // The actual background is supplied by the GPU at render time; keep
        // the object color here rather than baking an arbitrary background.
        visual_style::FaceColorMode::Background => {}
        // Custom mono color is not exposed on the resolved style yet.
        visual_style::FaceColorMode::Custom => {}
    }
}

pub(crate) struct ArcAnchor {
    pub position: Vector3,
    pub rotation: f64,
}

pub(crate) fn arc_anchors(
    center: Vector3,
    radius: f64,
    start: f64,
    widths: &[f64],
    reverse: bool,
) -> Vec<ArcAnchor> {
    let radius = if radius.abs() < 1e-9 { 1.0 } else { radius };
    let direction = if reverse { -1.0 } else { 1.0 };
    let mut angle = start;
    let mut anchors = Vec::with_capacity(widths.len());
    for width in widths {
        let step = width / radius;
        let middle = angle + direction * step * 0.5;
        anchors.push(ArcAnchor {
            position: center + Vector3::new(middle.cos(), middle.sin(), 0.0) * radius.abs(),
            rotation: middle + direction * std::f64::consts::FRAC_PI_2,
        });
        angle += direction * step;
    }
    anchors
}

fn ole_corners(upper_left: Vector3, lower_right: Vector3) -> [Vector3; 4] {
    [
        Vector3::new(upper_left.x, lower_right.y, upper_left.z),
        Vector3::new(lower_right.x, lower_right.y, lower_right.z),
        Vector3::new(lower_right.x, upper_left.y, lower_right.z),
        upper_left,
    ]
}

#[cfg(feature = "render")]
fn quad_triangles(
    corners: [Vector3; 4],
    _width: f32,
    _height: f32,
) -> (Vec<Vector3>, Vec<[f32; 2]>) {
    let uvs = [
        [0.0, 1.0],
        [1.0, 1.0],
        [1.0, 0.0],
        [0.0, 1.0],
        [1.0, 0.0],
        [0.0, 0.0],
    ];
    let triangles = vec![
        corners[0], corners[1], corners[2], corners[0], corners[2], corners[3],
    ];
    (triangles, uvs.to_vec())
}

#[cfg(feature = "render")]
fn clip_triangles(image: &crate::entities::RasterImage) -> (Vec<Vector3>, Vec<[f32; 2]>) {
    let boundary = &image.clip_boundary;
    let polygon = if boundary.vertices.len() == 2 {
        let min = boundary.vertices[0];
        let max = boundary.vertices[1];
        vec![
            Vector2::new(min.x.min(max.x), min.y.min(max.y)),
            Vector2::new(max.x.max(min.x), min.y.min(max.y)),
            Vector2::new(max.x.max(min.x), max.y.max(min.y)),
            Vector2::new(min.x.min(max.x), max.y.max(min.y)),
        ]
    } else {
        boundary.vertices.clone()
    };
    let map = |point: Vector2| {
        (
            image.insertion_point + image.u_vector * point.x + image.v_vector * point.y,
            [
                (point.x / image.size.x.max(1.0)) as f32,
                1.0 - (point.y / image.size.y.max(1.0)) as f32,
            ],
        )
    };
    let inverted = boundary.clip_mode == crate::entities::ClipMode::Inside;
    let outer = if inverted {
        vec![
            Vector2::new(0.0, 0.0),
            Vector2::new(image.size.x, 0.0),
            Vector2::new(image.size.x, image.size.y),
            Vector2::new(0.0, image.size.y),
        ]
    } else {
        Vec::new()
    };
    let mut flat = Vec::new();
    let mut located = Vec::new();
    for point in outer.iter().chain(polygon.iter()) {
        let (world, uv) = map(*point);
        flat.push(point.x);
        flat.push(point.y);
        located.push((world, uv));
    }
    let holes = if inverted {
        vec![outer.len()]
    } else {
        Vec::new()
    };
    let indices = crate::render::earcut(&flat, &holes);
    let mut triangles = Vec::new();
    let mut uvs = Vec::new();
    for index in indices {
        if let Some((point, uv)) = located.get(index) {
            triangles.push(*point);
            uvs.push(*uv);
        }
    }
    if triangles.is_empty() {
        return quad_triangles(image.corners(), image.size.x as f32, image.size.y as f32);
    }
    (triangles, uvs)
}

fn meta_point(bounds: (f64, f64, f64, f64), corners: [Vector3; 4], point: (f64, f64)) -> Vector3 {
    let (left, top, right, bottom) = bounds;
    let width = (right - left).abs().max(1e-9);
    let height = (bottom - top).abs().max(1e-9);
    let u = ((point.0 - left) / width).clamp(0.0, 1.0);
    let v = ((point.1 - top) / height).clamp(0.0, 1.0);
    let bottom_left = corners[0];
    let across = corners[1] - corners[0];
    let up = corners[3] - corners[0];
    bottom_left + across * u + up * (1.0 - v)
}

fn underlay_page(
    doc: &CadDocument,
    underlay: &crate::entities::Underlay,
) -> usize {
    let name = doc
        .objects
        .get(&underlay.definition_handle)
        .and_then(|object| match object {
            crate::objects::ObjectType::UnderlayDefinition(definition) => {
                Some(definition.page_name.as_str())
            }
            _ => None,
        })
        .unwrap_or("");
    name.parse::<usize>()
        .ok()
        .filter(|page| *page > 0)
        .map(|page| page - 1)
        .unwrap_or(0)
}

fn place_underlay_local(underlay: &crate::entities::Underlay, x: f64, y: f64) -> Vector3 {
    underlay_point(underlay, (0.0, 0.0), (1.0, 1.0), (x, y))
}

fn apply_underlay_appearance(
    scene: &mut Scene,
    styles: &mut StyleCache,
    stroke_from: usize,
    fill_from: usize,
    underlay: &crate::entities::Underlay,
) {
    let opacity = (1.0 - underlay.fade as f32 / 100.0).clamp(0.0, 1.0);
    let monochrome = underlay
        .flags
        .contains(crate::entities::UnderlayDisplayFlags::MONOCHROME);
    // Each shared style is faded once, then shared again. The entry keeps the
    // original alive so its address cannot be reused while it keys the map.
    type Shared = std::sync::Arc<super::scene::Style>;
    let mut faded: HashMap<*const super::scene::Style, (Shared, Shared)> = HashMap::new();
    let mut fade = |style: &Shared| {
        std::sync::Arc::clone(
            &faded
                .entry(std::sync::Arc::as_ptr(style))
                .or_insert_with(|| {
                    let changed = styles.edit(style, |style| {
                        style.opacity *= opacity;
                        if monochrome {
                            let gray = (0.299 * style.rgb[0] as f64
                                + 0.587 * style.rgb[1] as f64
                                + 0.114 * style.rgb[2] as f64)
                                .round()
                                .clamp(0.0, 255.0) as u8;
                            style.rgb = [gray, gray, gray];
                        }
                    });
                    (std::sync::Arc::clone(style), changed)
                })
                .1,
        )
    };
    let stroke_start = stroke_from.min(scene.strokes.len());
    for stroke in &mut scene.strokes[stroke_start..] {
        stroke.style = fade(&stroke.style);
    }
    let fill_start = fill_from.min(scene.fills.len());
    for fill in &mut scene.fills[fill_start..] {
        fill.style = fade(&fill.style);
    }
}

#[cfg(feature = "arch")]
fn profile_bounds(profiles: &[Vec<Vector3>]) -> Option<(Vector3, Vector3)> {
    let mut min = Vector3::new(f64::INFINITY, f64::INFINITY, f64::INFINITY);
    let mut max = Vector3::new(f64::NEG_INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
    let mut found = false;
    for point in profiles.iter().flatten().copied() {
        if !point_is_finite(point) {
            continue;
        }
        min = Vector3::new(min.x.min(point.x), min.y.min(point.y), min.z.min(point.z));
        max = Vector3::new(max.x.max(point.x), max.y.max(point.y), max.z.max(point.z));
        found = true;
    }
    found.then_some((min, max))
}

#[cfg(feature = "arch")]
fn transform_bounds(transform: &Transform, min: Vector3, max: Vector3) -> (Vector3, Vector3) {
    let mut out_min = Vector3::new(f64::INFINITY, f64::INFINITY, f64::INFINITY);
    let mut out_max = Vector3::new(f64::NEG_INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
    for x in [min.x, max.x] {
        for y in [min.y, max.y] {
            for z in [min.z, max.z] {
                let point = transform.apply(Vector3::new(x, y, z));
                out_min = Vector3::new(
                    out_min.x.min(point.x),
                    out_min.y.min(point.y),
                    out_min.z.min(point.z),
                );
                out_max = Vector3::new(
                    out_max.x.max(point.x),
                    out_max.y.max(point.y),
                    out_max.z.max(point.z),
                );
            }
        }
    }
    (out_min, out_max)
}

#[cfg(feature = "arch")]
fn project_extent(min: Vector3, max: Vector3, axis: Vector3) -> f64 {
    let a = min.dot(&axis);
    let b = max.dot(&axis);
    (a - b).abs()
}

/// The nested insert that owns each attribute handle in the block of `entity`,
/// a top-level insert. Attributes are drawn with their insert's parent path,
/// so their primitives name the attribute, not the insert. Nested inserts
/// whose attributes cannot be told apart (a null or shared handle) are
/// returned apart: they are never culled.
fn attribute_owners(
    doc: &CadDocument,
    record: &crate::tables::BlockRecord,
) -> (HashMap<Handle, Handle>, Vec<Handle>) {
    let mut owners = HashMap::new();
    let mut ambiguous = Vec::new();
    for child in &record.entity_handles {
        if let Some(EntityType::Insert(nested)) = doc.get_entity(*child) {
            for attribute in &nested.attributes {
                let handle = attribute.common.handle;
                if handle.is_null() {
                    ambiguous.push(*child);
                } else if let Some(other) = owners.insert(handle, *child) {
                    ambiguous.extend([other, *child]);
                }
            }
        }
    }
    (owners, ambiguous)
}

/// Key of the block entity of a top-level insert that drew `source`: the
/// nested insert that holds it, its own handle, or the insert that owns it
/// when it is an attribute.
fn child_of(source: &EntityRef, owners: &HashMap<Handle, Handle>) -> Handle {
    match source.insert_path.get(1) {
        Some(nested) => *nested,
        None => owners.get(&source.handle).copied().unwrap_or(source.handle),
    }
}

/// Add to `bounds` the extents of each entity of the block of `top`, a
/// top-level insert, from the primitives it left in `scene`: keyed
/// `(top, child)`, where `child` is given by [`child_of`].
fn child_extents(
    scene: &Scene,
    top: Handle,
    owners: &HashMap<Handle, Handle>,
    bounds: &mut ModelBounds,
) {
    each_extent_point(scene, |source, point| {
        if source.insert_path.first() != Some(&top) {
            return;
        }
        let entry = bounds
            .entry((top, child_of(source, owners)))
            .or_insert((point, point));
        entry.0 = Vector3::new(
            entry.0.x.min(point.x),
            entry.0.y.min(point.y),
            entry.0.z.min(point.z),
        );
        entry.1 = Vector3::new(
            entry.1.x.max(point.x),
            entry.1.y.max(point.y),
            entry.1.z.max(point.z),
        );
    });
}

/// Every point that bounds what `scene` draws, with its source: stroke
/// samples and the analytic bounds of their curves (a sample can miss an
/// arc's extremum), fill triangles and the bounds of analytic surfaces, and
/// glyph boxes.
fn each_extent_point(scene: &Scene, mut add: impl FnMut(&EntityRef, Vector3)) {
    for stroke in &scene.strokes {
        stroke.points.iter().for_each(|p| add(&stroke.source, *p));
        for curve in &stroke.curves {
            let (low, high) = curve_extent(curve);
            add(&stroke.source, low);
            add(&stroke.source, high);
        }
    }
    for fill in &scene.fills {
        fill.triangles.iter().for_each(|p| add(&fill.source, *p));
        if let Some(surface) = &fill.analytic {
            let (low, high) = surface_extent(surface);
            add(&fill.source, low);
            add(&fill.source, high);
        }
    }
    for picture in &scene.pictures {
        picture
            .triangles
            .iter()
            .for_each(|p| add(&picture.source, *p));
    }
    for glyph in &scene.glyphs {
        if let Some((min, max)) = glyph_extent(glyph) {
            add(&glyph.source, min);
            add(&glyph.source, max);
        }
    }
}

fn component_min(a: Vector3, b: Vector3) -> Vector3 {
    Vector3::new(a.x.min(b.x), a.y.min(b.y), a.z.min(b.z))
}

fn component_max(a: Vector3, b: Vector3) -> Vector3 {
    Vector3::new(a.x.max(b.x), a.y.max(b.y), a.z.max(b.z))
}

/// A box holding all of `curve`: the whole ellipse for an elliptic arc, the
/// control points for a cubic with positive weights (its convex hull), and
/// [`UNBOUNDED`] for a cubic whose weights give no such guarantee.
///
/// This box decides culling, so it stays conservative: unlike
/// [`curve_bounds`](super::curves::curve_bounds), which frames a scene and
/// is exact for arcs, it never trusts samples, since a culled curve that was
/// visible would be lost.
fn curve_extent(curve: &Curve) -> (Vector3, Vector3) {
    match curve {
        Curve::Line { start, end } => super::curves::line_box(*start, *end),
        Curve::Elliptic { center, u, v, .. } => {
            // Each coordinate is c + u cos t + v sin t: amplitude |(u, v)|.
            let reach = Vector3::new(u.x.hypot(v.x), u.y.hypot(v.y), u.z.hypot(v.z));
            (*center - reach, *center + reach)
        }
        Curve::Cubic {
            p0,
            p1,
            p2,
            p3,
            weights,
        } => {
            if !weights.iter().all(|w| *w > 0.0) {
                return UNBOUNDED;
            }
            super::curves::control_box(&[*p0, *p1, *p2, *p3])
        }
    }
}

/// A box holding all of an analytic surface.
fn surface_extent(surface: &super::scene::CurvedSurface) -> (Vector3, Vector3) {
    let (center, reach) = match surface {
        super::scene::CurvedSurface::Sphere { center, radius, .. } => (*center, radius.abs()),
        super::scene::CurvedSurface::Torus {
            center,
            major,
            minor,
            ..
        } => (*center, major.abs() + minor.abs()),
    };
    let reach = Vector3::new(reach, reach, reach);
    (center - reach, center + reach)
}

/// A box generously holding a run of text, on the side of its anchor that the
/// justification sends it. A little too long only costs a clip that cuts
/// nothing; too short loses text that shows.
fn glyph_box(glyph: &super::scene::GlyphRun) -> [Vector3; 4] {
    let width = glyph.height
        * glyph.width_factor.abs().max(0.1)
        * glyph.text.chars().count().max(1) as f64
        * 1.2;
    let (mut from, mut to) = match glyph.horizontal {
        // Centre and middle.
        1 | 4 => (-width / 2.0, width / 2.0),
        // Right.
        2 => (-width, 0.0),
        // Left, and aligned and fit, which start at their anchor.
        _ => (0.0, width),
    };
    if glyph.backward {
        (from, to) = (-to, -from);
    }
    // Room for overhanging and slanted letters.
    let spare = glyph.height * (0.2 + glyph.oblique.tan().abs().min(2.0));
    let (from, to) = (from - spare, to + spare);
    [(from, -1.5), (to, -1.5), (to, 1.5), (from, 1.5)]
        .map(|(x, y)| glyph.anchor + glyph.axis_x * x + glyph.axis_y * (y * glyph.height))
}

/// The extents of [`glyph_box`].
fn glyph_extent(glyph: &super::scene::GlyphRun) -> Option<(Vector3, Vector3)> {
    let corners = glyph_box(glyph);
    let mut min = corners[0];
    let mut max = corners[0];
    for c in corners {
        min = component_min(min, c);
        max = component_max(max, c);
    }
    Some((min, max))
}

/// Extents of everything `scene` holds, glyphs by their estimated box (see
/// [`each_extent_point`]).
fn scene_extent(scene: &Scene) -> Option<(Vector3, Vector3)> {
    let mut min = Vector3::new(f64::INFINITY, f64::INFINITY, f64::INFINITY);
    let mut max = Vector3::new(f64::NEG_INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
    each_extent_point(scene, |_, point| {
        min = component_min(min, point);
        max = component_max(max, point);
    });
    (min.x <= max.x).then_some((min, max))
}

#[cfg(feature = "arch")]
fn point_is_finite(point: Vector3) -> bool {
    point.x.is_finite() && point.y.is_finite() && point.z.is_finite()
}

#[cfg(feature = "aec")]
fn aec_block_rank(name: &str) -> u8 {
    let name = name.trim().to_ascii_uppercase();
    for (suffix, rank) in [
        ("_P", 0),
        ("-P", 0),
        (" _P", 0),
        ("_M", 1),
        ("-M", 1),
        (" _M", 1),
        ("_PLAN", 0),
        ("_MODEL", 1),
    ] {
        if name.ends_with(suffix) {
            return rank;
        }
    }
    2
}

#[cfg(feature = "arch")]
fn opening_symbol(
    opening: &crate::classes::aec::arch::OpeningGeometry,
    kind: crate::classes::aec::arch::ArchKind,
) -> Vec<Vec<Vector3>> {
    use crate::classes::aec::arch::ArchKind;

    let up = Vector3::UNIT_Z;
    let half = opening.across * (opening.depth * 0.5);
    let start_low = opening.origin - half;
    let start_high = opening.origin + half;
    let end = opening.origin + opening.along * opening.width;
    let end_low = end - half;
    let end_high = end + half;
    let top = up * opening.height;

    let mut out = vec![
        vec![start_low, start_high],
        vec![end_low, end_high],
        vec![start_low + top, start_high + top],
        vec![end_low + top, end_high + top],
        vec![start_low, start_low + top],
        vec![start_high, start_high + top],
        vec![end_low, end_low + top],
        vec![end_high, end_high + top],
    ];
    match kind {
        ArchKind::Door => {
            let leaf = opening.origin + opening.across * opening.width;
            out.push(vec![opening.origin, leaf]);
            out.push(quarter_arc(
                opening.origin,
                opening.along,
                opening.across,
                opening.width,
                16,
            ));
        }
        ArchKind::Window => {
            for fraction in [0.25, 0.5, 0.75] {
                let offset = opening.across * (opening.depth * (fraction - 0.5));
                out.push(vec![opening.origin + offset, end + offset]);
            }
            let middle = up * (opening.height * 0.5);
            out.push(vec![opening.origin + middle, end + middle]);
        }
        _ => {}
    }
    out
}

#[cfg(feature = "arch")]
fn quarter_arc(
    center: Vector3,
    along: Vector3,
    across: Vector3,
    radius: f64,
    segments: usize,
) -> Vec<Vector3> {
    (0..=segments)
        .map(|index| {
            let angle = std::f64::consts::FRAC_PI_2 * index as f64 / segments as f64;
            center + along * (radius * angle.cos()) + across * (radius * angle.sin())
        })
        .collect()
}

#[cfg(feature = "arch")]
fn stair_symbol(stair: &crate::classes::aec::arch::StairGeometry) -> Vec<Vec<Vector3>> {
    let half = stair.across * (stair.width * 0.5);
    let start_low = stair.origin - half;
    let start_high = stair.origin + half;
    let end = stair.origin + stair.along * stair.run;
    let end_low = end - half;
    let end_high = end + half;
    let mut out = vec![vec![start_low, end_low, end_high, start_high, start_low]];
    let steps = ((stair.height / 175.0).round() as usize).clamp(2, 64);
    for index in 0..=steps {
        let distance = stair.run * index as f64 / steps as f64;
        let point = stair.origin + stair.along * distance;
        out.push(vec![point - half, point + half]);
    }
    for side in [-1.0, 1.0] {
        let offset = stair.across * (stair.width * 0.5 * side);
        out.push(vec![
            stair.origin + offset,
            end + offset + Vector3::UNIT_Z * stair.height,
        ]);
    }
    out
}

#[cfg(feature = "arch")]
fn railing_symbol(railing: &crate::classes::aec::arch::RailingGeometry) -> Vec<Vec<Vector3>> {
    let end = railing.origin + railing.along * railing.run;
    let mut out = vec![
        vec![railing.origin, end],
        vec![
            railing.origin + Vector3::UNIT_Z * railing.height,
            end + Vector3::UNIT_Z * railing.height,
        ],
    ];
    for fraction in [1.0 / 3.0, 2.0 / 3.0] {
        let height = Vector3::UNIT_Z * (railing.height * fraction);
        out.push(vec![railing.origin + height, end + height]);
    }
    let mut distance = 0.0;
    while distance <= railing.run + 1e-6 && out.len() < 512 {
        let point = railing.origin + railing.along * distance;
        out.push(vec![point, point + Vector3::UNIT_Z * railing.height]);
        distance += railing.post_spacing.max(1e-6);
    }
    out
}

#[cfg(feature = "arch")]
fn curtain_wall_symbol(wall: &crate::classes::aec::arch::CurtainWallGeometry) -> Vec<Vec<Vector3>> {
    let half = wall.across * (wall.depth * 0.5);
    let base_low = wall.origin - half;
    let base_high = wall.origin + half;
    let end_low = base_low + wall.along * wall.length;
    let end_high = base_high + wall.along * wall.length;
    let up = Vector3::UNIT_Z * wall.height;
    let mut out = vec![
        vec![base_low, end_low],
        vec![base_high, end_high],
        vec![base_low + up, end_low + up],
        vec![base_high + up, end_high + up],
        vec![base_low, base_low + up],
        vec![base_high, base_high + up],
        vec![end_low, end_low + up],
        vec![end_high, end_high + up],
    ];
    let panels = ((wall.length / 1200.0).round() as usize).clamp(1, 512);
    for index in 1..panels {
        let distance = wall.length * index as f64 / panels as f64;
        let low = base_low + wall.along * distance;
        let high = base_high + wall.along * distance;
        out.push(vec![low, low + up]);
        out.push(vec![high, high + up]);
    }
    out
}

#[cfg(feature = "arch")]
fn grid_symbol(grid: &crate::classes::aec::arch::GridGeometry) -> Vec<Vec<Vector3>> {
    let mut out = Vec::new();
    let along_positions = grid_axis_positions(grid.length, grid.spacing);
    let across_positions = grid_axis_positions(grid.width, grid.spacing);
    for distance in &along_positions {
        let start = grid.origin + grid.along * *distance;
        out.push(vec![start, start + grid.across * grid.width]);
    }
    for distance in &across_positions {
        let start = grid.origin + grid.across * *distance;
        out.push(vec![start, start + grid.along * grid.length]);
    }
    let corner = grid.origin;
    out.push(vec![
        corner,
        corner + grid.along * grid.length,
        corner + grid.along * grid.length + grid.across * grid.width,
        corner + grid.across * grid.width,
        corner,
    ]);
    out
}

#[cfg(feature = "arch")]
fn grid_axis_positions(extent: f64, spacing: f64) -> Vec<f64> {
    let spacing = spacing.max(1e-6);
    let mut positions = vec![0.0];
    let mut distance = spacing;
    while distance < extent - 1e-6 && positions.len() < 512 {
        positions.push(distance);
        distance += spacing;
    }
    positions.push(extent);
    positions
}

fn infinite_reach(doc: &CadDocument) -> f64 {
    let min = doc.header.model_space_extents_min;
    let max = doc.header.model_space_extents_max;
    if min.x < max.x && min.y < max.y {
        (max - min).length().max(1.0) * 1_000_000.0
    } else {
        1.0e9
    }
}

fn wipeout_triangles(wipeout: &crate::entities::Wipeout) -> Vec<Vector3> {
    let outer = wipeout.corners().to_vec();
    if !wipeout.clipping_enabled
        || !wipeout
            .flags
            .contains(crate::entities::WipeoutDisplayFlags::USE_CLIPPING_BOUNDARY)
        || wipeout.clip_boundary_vertices.len() < 2
    {
        return fan_triangles(&outer);
    }
    let boundary = if wipeout.clip_type == crate::entities::WipeoutClipType::Rectangular
        && wipeout.clip_boundary_vertices.len() >= 2
    {
        let min = wipeout.clip_boundary_vertices[0];
        let max = wipeout.clip_boundary_vertices[1];
        [
            Vector2::new(min.x.min(max.x), min.y.min(max.y)),
            Vector2::new(max.x.max(min.x), min.y.min(max.y)),
            Vector2::new(max.x.max(min.x), max.y.max(min.y)),
            Vector2::new(min.x.min(max.x), max.y.max(min.y)),
        ]
        .to_vec()
    } else {
        wipeout.clip_boundary_vertices.clone()
    };
    let to_world = |point: Vector2| {
        wipeout.insertion_point
            + wipeout.u_vector * (point.x + wipeout.size.x * 0.5)
            + wipeout.v_vector * (wipeout.size.y * 0.5 - point.y)
    };
    let hole: Vec<Vector3> = boundary.into_iter().map(to_world).collect();
    if hole.len() < 3 {
        return fan_triangles(&outer);
    }
    let mut rings = outer.clone();
    let mut flat = Vec::with_capacity((outer.len() + hole.len()) * 2);
    for point in &outer {
        flat.extend([point.x, point.y]);
    }
    let hole_start = outer.len();
    rings.extend(hole.iter().copied());
    for point in &hole {
        flat.extend([point.x, point.y]);
    }
    let indices = if wipeout.clip_mode == crate::entities::WipeoutClipMode::Inside {
        crate::render::earcut(&flat, &[hole_start])
    } else {
        let mut clipped = Vec::new();
        let hole_flat: Vec<f64> = hole.iter().flat_map(|point| [point.x, point.y]).collect();
        let indices = crate::render::earcut(&hole_flat, &[]);
        for index in indices {
            if let Some(point) = hole.get(index) {
                clipped.push(*point);
            }
        }
        return if clipped.is_empty() {
            fan_triangles(&outer)
        } else {
            clipped
        };
    };
    indices
        .into_iter()
        .filter_map(|index| rings.get(index).copied())
        .collect()
}

fn extent_is_real(min: Vector3, max: Vector3) -> bool {
    min.x <= max.x
        && min.y <= max.y
        && min.z <= max.z
        && (min.x < max.x || min.y < max.y || min.z < max.z)
        && min.x.is_finite()
        && max.x.is_finite()
        && min.y.is_finite()
        && max.y.is_finite()
}

fn matrix_from_rows(values: &[f64; 16]) -> Matrix4 {
    let mut matrix = Matrix4::zero();
    for row in 0..4 {
        matrix.m[row].copy_from_slice(&values[row * 4..row * 4 + 4]);
    }
    matrix
}

fn underlay_point(
    underlay: &crate::entities::Underlay,
    media_min: (f64, f64),
    _media_max: (f64, f64),
    point: (f64, f64),
) -> Vector3 {
    let local_x = (point.0 - media_min.0) * underlay.x_scale;
    let local_y = (point.1 - media_min.1) * underlay.y_scale;
    let (sin, cos) = underlay.rotation.sin_cos();
    underlay.insertion_point
        + Matrix3::arbitrary_axis(underlay.normal)
            * Vector3::new(
                cos * local_x - sin * local_y,
                sin * local_x + cos * local_y,
                0.0,
            )
}

fn world(transform: &Transform, points: Vec<Vector3>) -> Vec<Vector3> {
    points
        .into_iter()
        .map(|point| transform.apply(point))
        .collect()
}

fn find_font_file(
    dirs: &[std::path::PathBuf],
    name: &str,
    extensions: &[&str],
) -> Option<std::path::PathBuf> {
    // Drawings often preserve the absolute path from the machine that wrote
    // them. When that machine's path is unavailable, the configured font
    // directories should still be able to resolve the same file by basename.
    let basename = std::path::Path::new(name)
        .file_name()
        .and_then(|file| file.to_str())
        .filter(|file| *file != name);
    for dir in dirs {
        for candidate in [Some(name), basename].into_iter().flatten() {
            for extension in extensions {
                let path = if extension.is_empty() {
                    dir.join(candidate)
                } else {
                    dir.join(format!("{candidate}.{extension}"))
                };
                if path.is_file() {
                    return Some(path);
                }
            }
        }
    }
    None
}

/// A linetype mark that draws text or a shape.
fn is_complex_mark(mark: &super::style::PatternMark) -> bool {
    mark.text.is_some() || mark.shape_number.is_some()
}

/// The polyline complex linetype marks are placed along: the chord samples,
/// or a coarse sampling of the curves when there are none.
fn curve_polyline(curves: &[Curve], samples: &[Vector3]) -> Vec<Vector3> {
    if samples.len() >= 2 {
        samples.to_vec()
    } else {
        curves
            .iter()
            .flat_map(|curve| sample_curve(curve, 8))
            .collect()
    }
}

fn point_along(points: &[Vector3], distance: f64) -> Option<(Vector3, Vector3)> {
    let mut remaining = distance.max(0.0);
    for pair in points.windows(2) {
        let delta = pair[1] - pair[0];
        let length = delta.length();
        if length <= 1e-12 {
            continue;
        }
        if remaining <= length {
            let t = remaining / length;
            let tangent = delta * (1.0 / length);
            return Some((pair[0] + delta * t, tangent));
        }
        remaining -= length;
    }
    let last = points.last()?;
    let prev = points.get(points.len().saturating_sub(2))?;
    let delta = *last - *prev;
    let length = delta.length();
    if length <= 1e-12 {
        return None;
    }
    Some((*last, delta * (1.0 / length)))
}

fn clip_polygon_world(
    doc: &CadDocument,
    insert: &Insert,
    parent: &Transform,
) -> Option<Vec<Vector2>> {
    let filter = spatial_filter(doc, insert)?;
    if !filter.display_enabled {
        return None;
    }
    if filter.boundary_points.len() < 2 {
        return None;
    }
    let local = if filter.boundary_points.len() == 2 {
        super::clip::rectangle(filter.boundary_points[0], filter.boundary_points[1])
    } else {
        filter.boundary_points.clone()
    };
    let mut polygon: Vec<Vector2> = local
        .into_iter()
        .map(|point| {
            let placed = filter
                .clip_bound_transform
                .transform_point(Vector3::new(point.x, point.y, 0.0));
            let world = parent.apply(placed);
            Vector2::new(world.x, world.y)
        })
        .collect();
    if polygon.len() >= 3 {
        let area: f64 = polygon
            .iter()
            .enumerate()
            .map(|(index, point)| {
                let next = polygon[(index + 1) % polygon.len()];
                point.x * next.y - next.x * point.y
            })
            .sum();
        if area < 0.0 {
            polygon.reverse();
            return Some(polygon);
        }
    }
    Some(polygon)
}

fn spatial_filter<'a>(
    doc: &'a CadDocument,
    insert: &Insert,
) -> Option<&'a crate::objects::SpatialFilter> {
    let dictionary = insert.common.xdictionary_handle?;
    let crate::objects::ObjectType::Dictionary(dictionary) = doc.objects.get(&dictionary)? else {
        return None;
    };
    let filter_dictionary = dictionary
        .entries
        .iter()
        .find(|(name, _)| name.eq_ignore_ascii_case("ACAD_FILTER"))
        .map(|(_, handle)| *handle)?;
    let crate::objects::ObjectType::Dictionary(filter_dictionary) =
        doc.objects.get(&filter_dictionary)?
    else {
        return None;
    };
    let spatial = filter_dictionary
        .entries
        .iter()
        .find(|(name, _)| name.eq_ignore_ascii_case("SPATIAL"))
        .map(|(_, handle)| *handle)?;
    match doc.objects.get(&spatial)? {
        crate::objects::ObjectType::SpatialFilter(filter) => Some(filter),
        _ => None,
    }
}

/// Clips what was drawn since the given marks to `polygon`. A concave boundary
/// (an L shaped viewport) is cut into convex pieces and the geometry clipped to
/// each.
#[expect(clippy::too_many_arguments, reason = "the scene and the marks where the clipped geometry starts in each of its lists, the polygon and the sampling setting")]
fn clip_recent_geometry(
    scene: &mut Scene,
    patterns: &[Vec<f64>],
    stroke_from: usize,
    fill_from: usize,
    glyph_from: usize,
    picture_from: usize,
    polygon: &[Vector2],
    curve_samples: bool,
) {
    let pieces = convex_pieces(polygon);
    if pieces.len() == 1 {
        return clip_recent_convex(
            scene, patterns, stroke_from, fill_from, glyph_from, picture_from, polygon,
            curve_samples,
        );
    }
    let strokes = scene.strokes.split_off(stroke_from.min(scene.strokes.len()));
    let fills = scene.fills.split_off(fill_from.min(scene.fills.len()));
    let glyphs = scene.glyphs.split_off(glyph_from.min(scene.glyphs.len()));
    let pictures = scene.pictures.split_off(picture_from.min(scene.pictures.len()));
    let mut kept: Vec<super::scene::GlyphRun> = Vec::new();
    for piece in &pieces {
        let at = (
            scene.strokes.len(),
            scene.fills.len(),
            scene.glyphs.len(),
            scene.pictures.len(),
        );
        // Only what reaches this piece is copied for it.
        let window = extent_2d(piece.iter().map(|p| (p.x, p.y)));
        scene.strokes.extend(
            strokes
                .iter()
                .filter(|stroke| overlaps(stroke_extent(stroke), window))
                .cloned(),
        );
        scene.fills.extend(
            fills
                .iter()
                .filter(|fill| overlaps(extent_2d(fill.triangles.iter().map(|p| (p.x, p.y))), window))
                .cloned(),
        );
        scene.glyphs.extend(glyphs.iter().cloned());
        scene.pictures.extend(
            pictures
                .iter()
                .filter(|picture| {
                    overlaps(extent_2d(picture.triangles.iter().map(|p| (p.x, p.y))), window)
                })
                .cloned(),
        );
        clip_recent_convex(scene, patterns, at.0, at.1, at.2, at.3, piece, curve_samples);
        // Text is kept whole, so one on a seam must not be drawn twice.
        for glyph in scene.glyphs.split_off(at.2) {
            if !kept.contains(&glyph) {
                kept.push(glyph);
            }
        }
    }
    scene.glyphs.extend(kept);
}

/// `[min x, min y, max x, max y]` of the points; inside out when there are
/// none, so that it overlaps nothing.
fn extent_2d(points: impl Iterator<Item = (f64, f64)>) -> [f64; 4] {
    let empty = [f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY];
    points.fold(empty, |b, (x, y)| {
        [b[0].min(x), b[1].min(y), b[2].max(x), b[3].max(y)]
    })
}

/// A stroke's chords and curves together: a curve reaches past its chords.
fn stroke_extent(stroke: &Stroke) -> [f64; 4] {
    let curves = stroke.curves.iter().flat_map(|curve| {
        let (low, high) = curve_extent(curve);
        [(low.x, low.y), (high.x, high.y)]
    });
    extent_2d(stroke.points.iter().map(|p| (p.x, p.y)).chain(curves))
}

/// Whether two extents meet, with the clipper's tolerance to spare.
fn overlaps(a: [f64; 4], b: [f64; 4]) -> bool {
    const SPARE: f64 = 1e-6;
    a[2] >= b[0] - SPARE && a[0] <= b[2] + SPARE && a[3] >= b[1] - SPARE && a[1] <= b[3] + SPARE
}

/// Counter-clockwise convex pieces covering a simple polygon (ear clipping).
/// A convex polygon comes back as it is.
fn convex_pieces(polygon: &[Vector2]) -> Vec<Vec<Vector2>> {
    let cross = |a: Vector2, b: Vector2, c: Vector2| {
        (b.x - a.x) * (c.y - a.y) - (b.y - a.y) * (c.x - a.x)
    };
    let mut ring: Vec<_> = polygon.to_vec();
    ring.dedup_by(|a, b| (a.x - b.x).abs() < 1e-9 && (a.y - b.y).abs() < 1e-9);
    if ring.len() > 1 && (ring[0].x - ring[ring.len() - 1].x).abs() < 1e-9 && (ring[0].y - ring[ring.len() - 1].y).abs() < 1e-9 {
        ring.pop();
    }
    if ring.len() < 4 {
        return vec![polygon.to_vec()];
    }
    let area: f64 = (0..ring.len())
        .map(|i| {
            let (a, b) = (ring[i], ring[(i + 1) % ring.len()]);
            a.x * b.y - b.x * a.y
        })
        .sum();
    if area < 0.0 {
        ring.reverse();
    }
    let n = ring.len();
    if (0..n).all(|i| cross(ring[i], ring[(i + 1) % n], ring[(i + 2) % n]) >= -1e-9) {
        return vec![polygon.to_vec()];
    }
    let mut pieces = Vec::new();
    while ring.len() > 3 {
        let n = ring.len();
        let ear = (0..n).find(|&i| {
            let (a, b, c) = (ring[(i + n - 1) % n], ring[i], ring[(i + 1) % n]);
            cross(a, b, c) > 1e-9
                && !(0..n).any(|j| {
                    let p = ring[j];
                    j != (i + n - 1) % n
                        && j != i
                        && j != (i + 1) % n
                        && cross(a, b, p) >= 0.0
                        && cross(b, c, p) >= 0.0
                        && cross(c, a, p) >= 0.0
                })
        });
        // Collinear runs leave no ear: drop a flat vertex and carry on.
        let i = ear.unwrap_or_else(|| {
            (0..n)
                .find(|&i| cross(ring[(i + n - 1) % n], ring[i], ring[(i + 1) % n]).abs() <= 1e-9)
                .unwrap_or(0)
        });
        if ear.is_some() {
            pieces.push(vec![ring[(i + n - 1) % n], ring[i], ring[(i + 1) % n]]);
        }
        ring.remove(i);
    }
    pieces.push(ring);
    pieces
}

/// [`clip_recent_geometry`] for a convex `polygon`.
/// Without `curve_samples`, a clipped piece of a curve keeps only its ends.
#[expect(clippy::too_many_arguments, reason = "the scene and the marks where the clipped geometry starts in each of its lists, the polygon and the sampling setting")]
fn clip_recent_convex(
    scene: &mut Scene,
    patterns: &[Vec<f64>],
    stroke_from: usize,
    fill_from: usize,
    glyph_from: usize,
    picture_from: usize,
    polygon: &[Vector2],
    curve_samples: bool,
) {
    let fresh = scene
        .strokes
        .split_off(stroke_from.min(scene.strokes.len()));
    for stroke in fresh {
        if let Some(pattern) = stroke.pattern.as_deref().copied() {
            clip_patterned_stroke(scene, &stroke, pattern, patterns, polygon);
            continue;
        }
        if !stroke.curves.is_empty() {
            let pieces = super::curves::clip_curves(&stroke.curves, polygon);
            for curve in pieces {
                let points = if curve_samples {
                    sample_curve(&curve, 12)
                } else {
                    curve_ends(std::slice::from_ref(&curve))
                };
                scene.strokes.push(Stroke {
                    points,
                    closed: false,
                    dot: false,
                    style: std::sync::Arc::clone(&stroke.style),
                    source: stroke.source.clone(),
                    path: stroke.path,
                    curves: vec![curve],
                    pattern: None,
                    order: stroke.order,
                });
            }
            continue;
        }
        if stroke.dot {
            if stroke
                .points
                .first()
                .is_some_and(|point| super::clip::point_inside(*point, polygon))
            {
                scene.strokes.push(stroke);
            }
            continue;
        }
        // Kept pieces that follow each other stay one polyline: a piece starts
        // exactly where the previous one ended unless the boundary cut it.
        // One two-point stroke per segment multiplied the strokes of a layout
        // whose viewports show long polylines (contour lines: 12 times more
        // strokes and twice the points of the model space).
        let mut run: Vec<Vector3> = Vec::new();
        for pair in stroke.points.windows(2) {
            if pair[0] == pair[1] {
                continue;
            }
            match super::clip::clip_segment(pair[0], pair[1], polygon) {
                Some((start, end)) if run.last() == Some(&start) => run.push(end),
                Some((start, end)) => {
                    push_clipped_run(scene, &stroke, std::mem::take(&mut run));
                    run.extend([start, end]);
                }
                None => push_clipped_run(scene, &stroke, std::mem::take(&mut run)),
            }
        }
        push_clipped_run(scene, &stroke, run);
    }
    let fresh_fills = scene.fills.split_off(fill_from.min(scene.fills.len()));
    for mut fill in fresh_fills {
        let mut triangles = Vec::new();
        let mut colours = Vec::new();
        let shaded = fill.vertex_rgb.len() == fill.triangles.len();
        for (number, corner) in fill.triangles.as_chunks::<3>().0.iter().enumerate() {
            let clipped = super::clip::clip_polygon(corner, polygon);
            for index in 1..clipped.len().saturating_sub(1) {
                let part = [clipped[0], clipped[index], clipped[index + 1]];
                triangles.extend(part);
                if shaded {
                    let rgb = &fill.vertex_rgb[number * 3..number * 3 + 3];
                    colours.extend(part.map(|point| colour_at(point, corner, rgb)));
                }
            }
        }
        fill.triangles = triangles;
        // A clipped face is no longer the whole analytic surface descriptor.
        fill.analytic = None;
        fill.vertex_rgb = colours;
        let mut normals = Vec::with_capacity(fill.triangles.len());
        for triangle in fill.triangles.as_chunks::<3>().0 {
            let normal = (triangle[1] - triangle[0]).cross(&(triangle[2] - triangle[0]));
            let normal = if normal.length_squared() > 1e-18 {
                normal * (1.0 / normal.length())
            } else {
                Vector3::ZERO
            };
            normals.extend([normal; 3]);
        }
        fill.normals = normals;
        if !fill.triangles.is_empty() {
            scene.fills.push(fill);
        }
    }
    let pictures = scene
        .pictures
        .split_off(picture_from.min(scene.pictures.len()));
    for mut picture in pictures {
        let mut triangles = Vec::new();
        let mut uvs = Vec::new();
        for (triangle, uv) in picture
            .triangles
            .as_chunks::<3>().0.iter()
            .zip(picture.uvs.as_chunks::<3>().0.iter())
        {
            let clipped = clip_picture_triangle(triangle, uv, polygon);
            for (points, coords) in clipped {
                triangles.extend(points);
                uvs.extend(coords);
            }
        }
        picture.triangles = triangles;
        picture.uvs = uvs;
        if !picture.triangles.is_empty() {
            scene.pictures.push(picture);
        }
    }
    let glyphs = scene.glyphs.split_off(glyph_from.min(scene.glyphs.len()));
    scene.glyphs.extend(glyphs.into_iter().filter(|glyph| {
        !super::clip::clip_polygon(&glyph_box(glyph), polygon).is_empty()
    }));
}

/// Pushes one run of kept segments of `stroke` as an open solid stroke; runs of
/// fewer than two points draw nothing.
fn push_clipped_run(scene: &mut Scene, stroke: &Stroke, points: Vec<Vector3>) {
    if points.len() < 2 {
        return;
    }
    scene.strokes.push(Stroke {
        points,
        closed: false,
        dot: stroke.dot,
        style: std::sync::Arc::clone(&stroke.style),
        source: stroke.source.clone(),
        path: stroke.path,
        curves: Vec::new(),
        pattern: None,
        order: stroke.order,
    });
}

/// Pieces of a stroke kept whole with its pattern that lie inside `polygon`.
/// Each piece runs the way the stroke does and adds the arc length of its
/// start to the phase, so the pattern stays where it was along the stroke.
/// The phase is reduced to one period, which keeps it small for consumers
/// that work in `f32`.
fn clip_patterned_stroke(
    scene: &mut Scene,
    stroke: &Stroke,
    pattern: StrokePattern,
    patterns: &[Vec<f64>],
    polygon: &[Vector2],
) {
    let period: f64 = patterns
        .get(pattern.pattern as usize)
        .map_or(0.0, |elements| {
            elements.iter().map(|element| element.abs()).sum()
        });
    let scaled = period * pattern.stretch;
    let phase_at = |offset: f64| {
        let phase = pattern.phase + offset;
        if scaled > 0.0 && scaled.is_finite() {
            phase.rem_euclid(scaled)
        } else {
            phase
        }
    };
    let piece = |points: Vec<Vector3>, curves: Vec<Curve>, offset: f64| Stroke {
        points,
        closed: false,
        dot: false,
        style: std::sync::Arc::clone(&stroke.style),
        source: stroke.source.clone(),
        path: stroke.path,
        curves,
        pattern: Some(Box::new(StrokePattern {
            phase: phase_at(offset),
            ..pattern
        })),
        order: stroke.order,
    };
    if !stroke.curves.is_empty() {
        for (curve, offset) in super::curves::clip_curves_along(&stroke.curves, polygon) {
            scene
                .strokes
                .push(piece(sample_curve(&curve, 12), vec![curve], offset));
        }
        return;
    }
    let mut origin = 0.0;
    for pair in stroke.points.windows(2) {
        if let Some((start, end)) = super::clip::clip_segment(pair[0], pair[1], polygon) {
            let offset = origin + (start - pair[0]).length();
            scene
                .strokes
                .push(piece(vec![start, end], Vec::new(), offset));
        }
        origin += (pair[1] - pair[0]).length();
    }
}

fn clip_picture_triangle(
    triangle: &[Vector3],
    uv: &[[f32; 2]],
    polygon: &[Vector2],
) -> Vec<(Vec<Vector3>, Vec<[f32; 2]>)> {
    if triangle.len() != 3 || uv.len() != 3 || polygon.len() < 3 {
        return Vec::new();
    }
    let mut output: Vec<(Vector3, [f32; 2])> =
        triangle.iter().copied().zip(uv.iter().copied()).collect();
    for index in 0..polygon.len() {
        if output.is_empty() {
            break;
        }
        let start = polygon[index];
        let end = polygon[(index + 1) % polygon.len()];
        let input = output;
        output = Vec::new();
        let mut previous = *input.last().unwrap();
        for current in input {
            let previous_inside = clip_inside(previous.0, start, end);
            let current_inside = clip_inside(current.0, start, end);
            if current_inside != previous_inside {
                output.push(clip_picture_intersection(previous, current, start, end));
            }
            if current_inside {
                output.push(current);
            }
            previous = current;
        }
    }
    let mut result = Vec::new();
    for index in 1..output.len().saturating_sub(1) {
        result.push((
            vec![output[0].0, output[index].0, output[index + 1].0],
            vec![output[0].1, output[index].1, output[index + 1].1],
        ));
    }
    result
}

fn clip_inside(point: Vector3, start: Vector2, end: Vector2) -> bool {
    (end.x - start.x) * (point.y - start.y) - (end.y - start.y) * (point.x - start.x) >= -1e-8
}

fn clip_picture_intersection(
    start: (Vector3, [f32; 2]),
    end: (Vector3, [f32; 2]),
    edge_start: Vector2,
    edge_end: Vector2,
) -> (Vector3, [f32; 2]) {
    let segment = end.0 - start.0;
    let edge = Vector2::new(edge_end.x - edge_start.x, edge_end.y - edge_start.y);
    let denom = segment.x * edge.y - segment.y * edge.x;
    let t = if denom.abs() <= 1e-12 {
        0.0
    } else {
        ((edge_start.x - start.0.x) * edge.y - (edge_start.y - start.0.y) * edge.x) / denom
    }
    .clamp(0.0, 1.0);
    (
        start.0 + segment * t,
        [
            start.1[0] + (end.1[0] - start.1[0]) * t as f32,
            start.1[1] + (end.1[1] - start.1[1]) * t as f32,
        ],
    )
}

/// Linetype scale of the contents of `insert`, see [`plane_block_scale`].
fn insert_block_scale(insert: &Insert) -> f64 {
    plane_block_scale(insert.x_scale(), insert.y_scale())
}

/// Linetype scale of block contents placed with scales `x` and `y` in the
/// block's plane: their geometric mean, so mirrored blocks draw the same
/// dashes. Exact for a uniform scale in that plane; for a non-uniform one the
/// dashes of a curve cannot follow both axes once fitted along its world
/// length, and this keeps their size between the two. The Z scale and any
/// rotation out of the block's plane are ignored: a linetype is drawn in
/// the plane of its curve.
fn plane_block_scale(x: f64, y: f64) -> f64 {
    let scale = (x * y).abs().sqrt();
    if scale.is_finite() {
        scale
    } else {
        1.0
    }
}

fn cell_transforms(insert: &Insert) -> Vec<Transform> {
    let ocs = Matrix4::from_matrix3(Matrix3::arbitrary_axis(insert.normal));
    let rotation = Matrix4::rotation_z(insert.rotation);
    let scale = Matrix4::scaling(insert.x_scale(), insert.y_scale(), insert.z_scale());
    insert
        .array_points()
        .into_iter()
        .map(|point| {
            let translation = Matrix4::translation(point.x, point.y, point.z);
            Transform::from_matrix(ocs * translation * rotation * scale)
        })
        .collect()
}

fn close_curve_gap(curves: &mut Vec<Curve>) {
    let (Some(first), Some(last)) = (curves.first(), curves.last()) else {
        return;
    };
    let start = sample_curve(first, 1);
    let end = sample_curve(last, 1);
    let start = start[0];
    let end = end[end.len() - 1];
    if (end - start).length_squared() > 1e-12 {
        curves.push(Curve::Line {
            start: end,
            end: start,
        });
    }
}

fn lw_has_bulge(poly: &LwPolyline) -> bool {
    poly.vertices
        .iter()
        .any(|vertex| vertex.bulge.abs() > 1e-10)
}

fn lwpolyline_curves(poly: &LwPolyline) -> Vec<Curve> {
    let verts = &poly.vertices;
    if verts.len() < 2 {
        return Vec::new();
    }
    let ocs = Matrix3::arbitrary_axis(poly.normal);
    let segments = if poly.is_closed && verts.len() >= 2 {
        verts.len()
    } else {
        verts.len().saturating_sub(1)
    };
    (0..segments)
        .map(|index| {
            let from = &verts[index];
            let to = &verts[(index + 1) % verts.len()];
            let curve = bulge_curve(
                Vector3::new(from.location.x, from.location.y, poly.elevation),
                Vector3::new(to.location.x, to.location.y, poly.elevation),
                from.bulge,
            );
            map_curve(curve, &|point| ocs * point)
        })
        .collect()
}

fn polyline2d_has_bulge(poly: &crate::entities::Polyline2D) -> bool {
    poly.vertices
        .iter()
        .any(|vertex| vertex.bulge.abs() > 1e-10)
}

fn polyline2d_curves(poly: &crate::entities::Polyline2D) -> Vec<Curve> {
    let verts = &poly.vertices;
    if verts.len() < 2 {
        return Vec::new();
    }
    let ocs = Matrix3::arbitrary_axis(poly.normal);
    let segments = if poly.is_closed() && verts.len() >= 2 {
        verts.len()
    } else {
        verts.len().saturating_sub(1)
    };
    (0..segments)
        .map(|index| {
            let from = &verts[index];
            let to = &verts[(index + 1) % verts.len()];
            let curve = bulge_curve(
                Vector3::new(from.location.x, from.location.y, poly.elevation),
                Vector3::new(to.location.x, to.location.y, poly.elevation),
                from.bulge,
            );
            map_curve(curve, &|point| ocs * point)
        })
        .collect()
}

fn section_curves(vertices: &[SymbolVertex]) -> Vec<Curve> {
    (0..vertices.len().saturating_sub(1))
        .map(|index| {
            bulge_curve(
                vertices[index].point,
                vertices[index + 1].point,
                vertices[index].bulge,
            )
        })
        .collect()
}

fn has_width(poly: &LwPolyline) -> bool {
    poly.constant_width.abs() > 1e-9
        || poly
            .vertices
            .iter()
            .any(|vertex| vertex.start_width.abs() > 1e-9 || vertex.end_width.abs() > 1e-9)
}

fn lwpolyline_points(poly: &LwPolyline) -> Vec<Vector3> {
    let verts = &poly.vertices;
    if verts.is_empty() {
        return Vec::new();
    }
    let ocs = Matrix3::arbitrary_axis(poly.normal);
    let segments = if poly.is_closed && verts.len() >= 2 {
        verts.len()
    } else {
        verts.len().saturating_sub(1)
    };
    let mut raw = Vec::new();
    for index in 0..segments {
        let from = &verts[index];
        let to = &verts[(index + 1) % verts.len()];
        let start = Vector3::new(from.location.x, from.location.y, poly.elevation);
        let end = Vector3::new(to.location.x, to.location.y, poly.elevation);
        let mut segment = tessellate_bulge(start, end, from.bulge);
        if index > 0 {
            segment.drain(..1.min(segment.len()));
        }
        raw.extend(segment);
    }
    if raw.is_empty() && verts.len() == 1 {
        raw.push(Vector3::new(
            verts[0].location.x,
            verts[0].location.y,
            poly.elevation,
        ));
    }
    raw.into_iter().map(|point| ocs * point).collect()
}

/// A segment's start and end width. A start width with an end width of 0
/// tapers to a point; `constant` stands in for a segment with neither.
fn segment_widths(start_width: f64, end_width: f64, constant: f64) -> (f64, f64) {
    let start = if start_width.abs() > 1e-9 {
        start_width
    } else {
        constant
    };
    let end = if end_width.abs() > 1e-9 {
        end_width
    } else if start_width.abs() > 1e-9 {
        0.0
    } else {
        constant
    };
    (start.abs(), end.abs())
}

/// How much `transform` scales a width in the plane of `normal`.
fn wide_scale(transform: &Transform, normal: Vector3) -> f64 {
    let ocs = Matrix3::arbitrary_axis(normal);
    let origin = transform.apply(ocs * Vector3::ZERO);
    (transform.apply(ocs * Vector3::UNIT_X) - origin).length()
}

fn wide_triangles(
    samples: &[Vector3],
    start_width: f64,
    end_width: f64,
    normal: Vector3,
) -> Vec<Vector3> {
    if samples.len() < 2 || (start_width <= 1e-9 && end_width <= 1e-9) {
        return Vec::new();
    }
    let mut triangles = Vec::new();
    let steps = samples.len() - 1;
    for index in 0..steps {
        let t0 = index as f64 / steps as f64;
        let t1 = (index + 1) as f64 / steps as f64;
        let width0 = start_width + (end_width - start_width) * t0;
        let width1 = start_width + (end_width - start_width) * t1;
        let a = samples[index];
        let b = samples[index + 1];
        let direction = b - a;
        let mut side = normal.cross(&direction);
        if side.length_squared() <= 1e-18 {
            side = Vector3::new(-direction.y, direction.x, 0.0);
        }
        if side.length_squared() <= 1e-18 {
            continue;
        }
        side = side.normalize();
        let a_left = a + side * (width0 * 0.5);
        let a_right = a - side * (width0 * 0.5);
        let b_left = b + side * (width1 * 0.5);
        let b_right = b - side * (width1 * 0.5);
        triangles.extend([a_left, b_left, b_right, a_left, b_right, a_right]);
    }
    triangles
}

/// Each segment of `poly`: its samples in the polyline's plane, then its start
/// and end width.
fn lwpolyline_wide_segments(
    poly: &LwPolyline,
) -> impl Iterator<Item = (Vec<Vector3>, f64, f64)> + '_ {
    let verts = &poly.vertices;
    let segments = match verts.len() {
        0 | 1 => 0,
        count if poly.is_closed => count,
        count => count - 1,
    };
    (0..segments).map(move |index| {
        let from = &verts[index];
        let to = &verts[(index + 1) % verts.len()];
        let (start_width, end_width) =
            segment_widths(from.start_width, from.end_width, poly.constant_width);
        let start = Vector3::new(from.location.x, from.location.y, poly.elevation);
        let end = Vector3::new(to.location.x, to.location.y, poly.elevation);
        let samples = tessellate_bulge(start, end, from.bulge);
        (samples, start_width, end_width)
    })
}

/// The start and end width of each step of the polyline's sampled path, which
/// takes a segment's width linearly over its samples as [`wide_triangles`] does.
fn step_widths(
    segments: impl Iterator<Item = (Vec<Vector3>, f64, f64)>,
    scale: f64,
) -> Vec<(f64, f64)> {
    let mut widths = Vec::new();
    for (samples, start_width, end_width) in segments {
        let steps = samples.len().saturating_sub(1);
        let at = |index: usize| {
            (start_width + (end_width - start_width) * (index as f64 / steps as f64)) * scale
        };
        widths.extend((0..steps).map(|index| (at(index), at(index + 1))));
    }
    widths
}

fn lwpolyline_wide_triangles(poly: &LwPolyline) -> Vec<Vector3> {
    let ocs = Matrix3::arbitrary_axis(poly.normal);
    let mut triangles = Vec::new();
    for (samples, start_width, end_width) in lwpolyline_wide_segments(poly) {
        let local = wide_triangles(&samples, start_width, end_width, Vector3::UNIT_Z);
        triangles.extend(local.into_iter().map(|point| ocs * point));
    }
    triangles
}

fn polyline2d_has_width(poly: &crate::entities::Polyline2D) -> bool {
    poly.start_width.abs() > 1e-9
        || poly.end_width.abs() > 1e-9
        || poly
            .vertices
            .iter()
            .any(|vertex| vertex.start_width.abs() > 1e-9 || vertex.end_width.abs() > 1e-9)
}

/// [`lwpolyline_wide_segments`] for a 2D polyline.
fn polyline2d_wide_segments(
    poly: &crate::entities::Polyline2D,
) -> impl Iterator<Item = (Vec<Vector3>, f64, f64)> + '_ {
    let verts = &poly.vertices;
    let segments = match verts.len() {
        0 | 1 => 0,
        count if poly.is_closed() => count,
        count => count - 1,
    };
    (0..segments).map(move |index| {
        let from = &verts[index];
        let to = &verts[(index + 1) % verts.len()];
        let constant = if index == 0 {
            poly.start_width
        } else {
            poly.end_width
        };
        let (start_width, end_width) = segment_widths(from.start_width, from.end_width, constant);
        let start = Vector3::new(from.location.x, from.location.y, poly.elevation);
        let end = Vector3::new(to.location.x, to.location.y, poly.elevation);
        let samples = tessellate_bulge(start, end, from.bulge);
        (samples, start_width, end_width)
    })
}

fn polyline2d_wide_triangles(poly: &crate::entities::Polyline2D) -> Vec<Vector3> {
    let ocs = Matrix3::arbitrary_axis(poly.normal);
    let mut triangles = Vec::new();
    for (samples, start_width, end_width) in polyline2d_wide_segments(poly) {
        let local = wide_triangles(&samples, start_width, end_width, Vector3::UNIT_Z);
        triangles.extend(local.into_iter().map(|point| ocs * point));
    }
    triangles
}

fn polyline2d_points(poly: &crate::entities::Polyline2D) -> Vec<Vector3> {
    let verts = &poly.vertices;
    if verts.is_empty() {
        return Vec::new();
    }
    let ocs = Matrix3::arbitrary_axis(poly.normal);
    let segments = if poly.is_closed() && verts.len() >= 2 {
        verts.len()
    } else {
        verts.len().saturating_sub(1)
    };
    let mut raw = Vec::new();
    for index in 0..segments {
        let from = &verts[index];
        let to = &verts[(index + 1) % verts.len()];
        let start = Vector3::new(from.location.x, from.location.y, poly.elevation);
        let end = Vector3::new(to.location.x, to.location.y, poly.elevation);
        let mut segment = tessellate_bulge(start, end, from.bulge);
        if index > 0 {
            segment.drain(..1.min(segment.len()));
        }
        raw.extend(segment);
    }
    raw.into_iter().map(|point| ocs * point).collect()
}

pub(crate) fn tessellate_bulge(start: Vector3, end: Vector3, bulge: f64) -> Vec<Vector3> {
    tessellate_bulge_stepped(start, end, bulge, 10.0, 128)
}

/// [`tessellate_bulge`] at `step_degrees` per segment, at most `max_steps`.
pub(crate) fn tessellate_bulge_stepped(
    start: Vector3,
    end: Vector3,
    bulge: f64,
    step_degrees: f64,
    max_steps: usize,
) -> Vec<Vector3> {
    if bulge.abs() < 1e-10 {
        return vec![start, end];
    }
    let dx = end.x - start.x;
    let dy = end.y - start.y;
    let chord = (dx * dx + dy * dy).sqrt();
    if chord < 1e-10 {
        return vec![start];
    }
    let bulge_sq = bulge * bulge;
    let radius = chord * (1.0 + bulge_sq) / (4.0 * bulge.abs());
    let offset = chord * (1.0 - bulge_sq) / (4.0 * bulge);
    let mid_x = (start.x + end.x) / 2.0;
    let mid_y = (start.y + end.y) / 2.0;
    let center_x = mid_x + (-dy / chord) * offset;
    let center_y = mid_y + (dx / chord) * offset;
    let start_angle = (start.y - center_y).atan2(start.x - center_x);
    let end_angle = (end.y - center_y).atan2(end.x - center_x);
    let mut sweep = end_angle - start_angle;
    if bulge > 0.0 && sweep < 0.0 {
        sweep += std::f64::consts::TAU;
    } else if bulge < 0.0 && sweep > 0.0 {
        sweep -= std::f64::consts::TAU;
    }
    let steps = ((sweep.abs() / step_degrees.to_radians()).ceil() as usize).clamp(2, max_steps);
    (0..=steps)
        .map(|step| {
            let angle = start_angle + sweep * step as f64 / steps as f64;
            Vector3::new(
                center_x + radius * angle.cos(),
                center_y + radius * angle.sin(),
                start.z,
            )
        })
        .collect()
}

fn effective_layer_of<'a>(common: &'a crate::entities::EntityCommon, frame: &'a Frame) -> &'a str {
    if frame.in_insert && common.layer.eq_ignore_ascii_case("0") {
        frame.layer.as_str()
    } else if common.layer.is_empty() {
        "0"
    } else {
        common.layer.as_str()
    }
}

fn box_corners(min: Vector3, max: Vector3) -> [Vector3; 8] {
    [
        Vector3::new(min.x, min.y, min.z),
        Vector3::new(max.x, min.y, min.z),
        Vector3::new(max.x, max.y, min.z),
        Vector3::new(min.x, max.y, min.z),
        Vector3::new(min.x, min.y, max.z),
        Vector3::new(max.x, min.y, max.z),
        Vector3::new(max.x, max.y, max.z),
        Vector3::new(min.x, max.y, max.z),
    ]
}

fn box_edges(corners: &[Vector3; 8]) -> [[Vector3; 2]; 12] {
    let edge = |a: usize, b: usize| [corners[a], corners[b]];
    [
        edge(0, 1),
        edge(1, 2),
        edge(2, 3),
        edge(3, 0),
        edge(4, 5),
        edge(5, 6),
        edge(6, 7),
        edge(7, 4),
        edge(0, 4),
        edge(1, 5),
        edge(2, 6),
        edge(3, 7),
    ]
}

struct SymbolVertex {
    point: Vector3,
    bulge: f64,
    label: String,
    label_offset: Vector3,
}

fn section_vertices(symbol: &crate::entities::SectionSymbol) -> Vec<SymbolVertex> {
    if !symbol.points.is_empty() {
        return symbol
            .points
            .iter()
            .map(|point| SymbolVertex {
                point: point.point,
                bulge: point.bulge,
                label: point.label.clone(),
                label_offset: point.label_offset,
            })
            .collect();
    }
    if symbol.end_a == [0.0; 2] && symbol.end_b == [0.0; 2] {
        return Vec::new();
    }
    vec![
        SymbolVertex {
            point: Vector3::new(symbol.end_a[0], symbol.end_a[1], 0.0),
            bulge: 0.0,
            label: symbol.label.clone(),
            label_offset: Vector3::ZERO,
        },
        SymbolVertex {
            point: Vector3::new(symbol.end_b[0], symbol.end_b[1], 0.0),
            bulge: 0.0,
            label: String::new(),
            label_offset: Vector3::ZERO,
        },
    ]
}

fn section_path(vertices: &[SymbolVertex]) -> Vec<Vector3> {
    let mut path = Vec::new();
    for index in 0..vertices.len().saturating_sub(1) {
        let mut segment = tessellate_bulge(
            vertices[index].point,
            vertices[index + 1].point,
            vertices[index].bulge,
        );
        if index > 0 {
            segment.drain(..1.min(segment.len()));
        }
        path.extend(segment);
    }
    path
}

fn take_length(points: &[Vector3], length: f64, from_end: bool) -> Vec<Vector3> {
    if points.len() < 2 || length <= 1e-9 {
        return Vec::new();
    }
    let owned: Vec<Vector3> = if from_end {
        points.iter().rev().copied().collect()
    } else {
        points.to_vec()
    };
    let mut taken = vec![owned[0]];
    let mut remaining = length;
    for pair in owned.windows(2) {
        let delta = pair[1] - pair[0];
        let span = delta.length();
        if span <= 1e-12 {
            continue;
        }
        if remaining <= span {
            taken.push(pair[0] + delta * (remaining / span));
            break;
        }
        taken.push(pair[1]);
        remaining -= span;
    }
    if from_end {
        taken.reverse();
    }
    taken
}

fn path_side(path: &[Vector3], at_end: bool) -> Option<Vector3> {
    let (start, end) = if at_end {
        let end = *path.last()?;
        let start = *path.get(path.len().saturating_sub(2))?;
        (start, end)
    } else {
        (*path.first()?, *path.get(1)?)
    };
    let delta = end - start;
    let length = delta.length();
    if length <= 1e-12 {
        return None;
    }
    let tangent = delta * (1.0 / length);
    Some(Vector3::new(-tangent.y, tangent.x, 0.0))
}

fn arrow_triangle(origin: Vector3, direction: Vector3, size: f64) -> Vec<Vector3> {
    let tangent = Vector3::new(direction.y, -direction.x, 0.0);
    let half = size * 0.3;
    vec![
        origin + direction * size,
        origin + tangent * half,
        origin - tangent * half,
    ]
}

fn closed_chain(points: &[Vector3]) -> Option<Vec<Vector3>> {
    if points.len() < 2 {
        return None;
    }
    let mut chain = points.to_vec();
    if points.len() >= 3 {
        let first = points[0];
        let last = *points.last().unwrap();
        if (first - last).length_squared() > 1e-12 {
            chain.push(first);
        }
    }
    Some(chain)
}

pub(crate) fn kind_of(entity: &EntityType) -> &'static str {
    match entity {
        EntityType::Point(_) => "Point",
        EntityType::Line(_) => "Line",
        EntityType::Circle(_) => "Circle",
        EntityType::Arc(_) => "Arc",
        EntityType::Ellipse(_) => "Ellipse",
        EntityType::Polyline(_) => "Polyline",
        EntityType::Polyline2D(_) => "Polyline2D",
        EntityType::Polyline3D(_) => "Polyline3D",
        EntityType::LwPolyline(_) => "LwPolyline",
        EntityType::Text(_) => "Text",
        EntityType::MText(_) => "MText",
        EntityType::Spline(_) => "Spline",
        EntityType::Helix(_) => "Helix",
        EntityType::Dimension(_) => "Dimension",
        EntityType::Hatch(_) => "Hatch",
        EntityType::Solid(_) => "Solid",
        EntityType::Face3D(_) => "Face3D",
        EntityType::Insert(_) => "Insert",
        EntityType::Block(_) => "Block",
        EntityType::BlockEnd(_) => "BlockEnd",
        EntityType::Ray(_) => "Ray",
        EntityType::XLine(_) => "XLine",
        EntityType::Viewport(_) => "Viewport",
        EntityType::AttributeDefinition(_) => "AttributeDefinition",
        EntityType::AttributeEntity(_) => "AttributeEntity",
        EntityType::Leader(_) => "Leader",
        EntityType::MultiLeader(_) => "MultiLeader",
        EntityType::MLine(_) => "MLine",
        EntityType::Mesh(_) => "Mesh",
        EntityType::RasterImage(_) => "RasterImage",
        EntityType::Solid3D(_) => "Solid3D",
        EntityType::Region(_) => "Region",
        EntityType::Body(_) => "Body",
        EntityType::Surface(_) => "Surface",
        EntityType::Table(_) => "Table",
        EntityType::Tolerance(_) => "Tolerance",
        EntityType::PolyfaceMesh(_) => "PolyfaceMesh",
        EntityType::Wipeout(_) => "Wipeout",
        EntityType::Shape(_) => "Shape",
        EntityType::Underlay(_) => "Underlay",
        EntityType::Seqend(_) => "Seqend",
        EntityType::Ole2Frame(_) => "Ole2Frame",
        EntityType::PolygonMesh(_) => "PolygonMesh",
        EntityType::Light(_) => "Light",
        EntityType::SectionSymbol(_) => "SectionSymbol",
        EntityType::ViewBorder(_) => "ViewBorder",
        EntityType::Extended(extended) => match &extended.data {
            crate::entities::ExtendedEntityData::Camera { .. } => "Camera",
            crate::entities::ExtendedEntityData::SectionObject(_) => "SectionObject",
            crate::entities::ExtendedEntityData::ArcAlignedText(_) => "ArcAlignedText",
            crate::entities::ExtendedEntityData::RemoteText(_) => "RemoteText",
            crate::entities::ExtendedEntityData::GeoPositionMarker(_) => "GeoPositionMarker",
            crate::entities::ExtendedEntityData::CoordinationModel(_) => "CoordinationModel",
            crate::entities::ExtendedEntityData::PointCloud(_) => "PointCloud",
            crate::entities::ExtendedEntityData::PointCloudEx(_) => "PointCloudEx",
            crate::entities::ExtendedEntityData::Proxy(_) => "Proxy",
            crate::entities::ExtendedEntityData::OleFrame(_) => "OleFrame",
            crate::entities::ExtendedEntityData::LayoutPrintConfig(_) => "LayoutPrintConfig",
            crate::entities::ExtendedEntityData::Format(_) => "Format",
            crate::entities::ExtendedEntityData::Legacy(_) => "Legacy",
            crate::entities::ExtendedEntityData::DynamicBlock(_) => "DynamicBlock",
            crate::entities::ExtendedEntityData::RegisteredClass(_) => "RegisteredClass",
            #[cfg(feature = "aec")]
            crate::entities::ExtendedEntityData::Aec(_) => "Aec",
            #[cfg(feature = "arch")]
            crate::entities::ExtendedEntityData::Arch(_) => "Arch",
            #[cfg(feature = "mep")]
            crate::entities::ExtendedEntityData::Mep(_) => "MEP",
            #[cfg(feature = "civil")]
            crate::entities::ExtendedEntityData::Civil(_) => "Civil",
            #[cfg(feature = "mechanical")]
            crate::entities::ExtendedEntityData::Mechanical(_) => "Mechanical",
            #[cfg(feature = "plant")]
            crate::entities::ExtendedEntityData::Plant(_) => "Plant",
            #[cfg(feature = "map")]
            crate::entities::ExtendedEntityData::Map(_) => "Map",
            #[cfg(feature = "raster")]
            crate::entities::ExtendedEntityData::Raster(_) => "Raster",
        },
        EntityType::Unknown(_) => "Unknown",
    }
}

/// Kinds whose only picture is still an extents box. Phase 8 leaves this empty.
pub const FALLBACK_KINDS: &[&str] = &[];

/// `true` when the MTEXT holds no visible character once its formatting
/// codes are removed.
/// The MTEXT's line direction and up direction in its plane.
fn mtext_text_axes(mtext: &crate::entities::MText) -> (Vector3, Vector3) {
    let normal = if mtext.normal.length_squared() > 1e-20 {
        mtext.normal.normalize()
    } else {
        Vector3::UNIT_Z
    };
    let raw_x = mtext.x_direction();
    let projected = raw_x - normal * raw_x.dot(&normal);
    let x_axis = if projected.length_squared() > 1e-20 {
        projected.normalize()
    } else {
        (Matrix3::arbitrary_axis(normal) * Vector3::UNIT_X).normalize()
    };
    (x_axis, normal.cross(&x_axis).normalize())
}

fn mtext_is_blank(mtext: &crate::entities::MText) -> bool {
    crate::entities::mtext_format::parse_mtext(&mtext.value, true)
        .to_plain_text()
        .trim()
        .is_empty()
}

/// Draw a [`GlyphRun`](super::scene::GlyphRun) with the built-in stroke font
/// ([`acadrust_shx`](super::acadrust_shx)). The strokes use the run's anchor,
/// axes, height, width factor, oblique angle and justification. They are
/// hairlines on an empty layer name, coloured like the run.
///
/// A viewer that cannot rasterise TrueType, or has not been given the font
/// named by [`GlyphRun::font`](super::scene::GlyphRun::font), can use this
/// instead of dropping the text.
pub fn glyph_run_strokes(run: &super::scene::GlyphRun) -> Vec<Stroke> {
    let label = super::text_draw::GlyphLabel {
        text: &run.text,
        shape_number: None,
        insertion: Vector3::ZERO,
        alignment: Vector3::ZERO,
        use_alignment: false,
        height: run.height,
        rotation: 0.0,
        width_factor: run.width_factor,
        oblique: run.oblique,
        horizontal: run.horizontal,
        vertical: run.vertical,
        normal: Vector3::UNIT_Z,
        backward: run.backward,
        upside_down: run.upside_down,
        lines: &[],
    };
    // One style for the whole run, shared by its strokes.
    let style = std::sync::Arc::new(super::scene::Style {
        layer: String::new(),
        aci7: run.aci7,
        rgb: run.rgb,
        opacity: run.opacity,
        lineweight_mm: 0.0,
        cosmetic: true,
        sheet: false,
    });
    let mut strokes = Vec::new();
    for chain in super::text_draw::place_label(&super::stroke_font::font(), &label) {
        let points: Vec<Vector3> = chain
            .iter()
            .map(|point| run.anchor + run.axis_x * point.x + run.axis_y * point.y)
            .collect();
        emit_chain(
            &mut strokes,
            &points,
            &[],
            std::sync::Arc::clone(&style),
            run.source.clone(),
            DrawPath::Dedicated,
            None,
        );
    }
    strokes
}

/// The colour a shaded triangle has at a point of it.
fn colour_at(point: Vector3, corner: &[Vector3], rgb: &[[u8; 3]]) -> [u8; 3] {
    let (a, b) = (corner[1] - corner[0], corner[2] - corner[0]);
    let p = point - corner[0];
    let (aa, ab, bb) = (a.dot(&a), a.dot(&b), b.dot(&b));
    let (pa, pb) = (p.dot(&a), p.dot(&b));
    let det = aa * bb - ab * ab;
    if det.abs() <= aa * bb * 1e-12 {
        return rgb[0];
    }
    let v = (bb * pa - ab * pb) / det;
    let w = (aa * pb - ab * pa) / det;
    let weight = [1.0 - v - w, v, w];
    std::array::from_fn(|channel| {
        let value: f64 = (0..3).map(|i| weight[i] * f64::from(rgb[i][channel])).sum();
        value.round().clamp(0.0, 255.0) as u8
    })
}

#[cfg(test)]
mod tests {
    use super::{align_normals_to_triangles, find_font_file, transform_normals};
    use crate::types::{Transform, Vector3};

    #[test]
    fn normal_alignment_uses_all_three_vertex_normals() {
        let triangle = [Vector3::ZERO, Vector3::UNIT_X, Vector3::UNIT_Y];
        let normals = [
            Vector3::new(-0.6, 0.0, -0.8),
            Vector3::new(0.6, 0.0, 0.8),
            Vector3::UNIT_Z,
        ];
        // A wide curved triangle can have one corner normal opposing its
        // winding while the interpolated normal at its center agrees.
        for offset in 0..3 {
            let ordered: Vec<_> = (0..3).map(|i| normals[(i + offset) % 3]).collect();
            assert_eq!(
                align_normals_to_triangles(&triangle, ordered.clone()),
                ordered,
            );
            let reversed: Vec<_> = ordered.iter().map(|normal| -*normal).collect();
            assert_eq!(align_normals_to_triangles(&triangle, reversed), ordered);
        }
    }

    #[test]
    fn mirrored_transform_keeps_normals_aligned_with_face_winding() {
        let transform = Transform::from_scaling(Vector3::new(-1.0, 1.0, 1.0));
        let transformed = transform_normals(&transform, &[Vector3::UNIT_Z]);
        assert_eq!(transformed, vec![-Vector3::UNIT_Z]);
    }

    #[test]
    fn font_lookup_retries_an_absolute_path_by_basename() {
        let root = std::env::temp_dir().join(format!(
            "acadrust-render-font-lookup-{}",
            std::process::id()
        ));
        std::fs::create_dir_all(&root).unwrap();
        let expected = root.join("mini.shx");
        std::fs::write(&expected, b"font").unwrap();
        let missing_path = root.join("other-machine").join("mini.shx");
        let found = find_font_file(
            std::slice::from_ref(&root),
            &missing_path.to_string_lossy(),
            &["shp", "shx", ""],
        );
        assert_eq!(found, Some(expected));
        std::fs::remove_file(root.join("mini.shx")).unwrap();
        std::fs::remove_dir(root).unwrap();
    }
}
