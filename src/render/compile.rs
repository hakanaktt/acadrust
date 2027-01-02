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
use super::dash::{
    fit, fit_runs, polyline_length, polyline_range, runs_on_segments, Fit, Run, SegmentPiece,
};
use super::scene::{
    Curve, DrawPath, EntityRef, FallbackEntry, Scene, SkippedEntity, Stroke, StrokePattern,
};
use super::style::{
    layer_is_frozen, layer_is_hidden, layer_is_not_plotted, pattern_elements, resolve_style,
    viewport_overrides, Frame, StyleCache,
};
use super::visual_style;
use super::CompileOptions;

mod annotation;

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
    let sheet_layout = match &options.space {
        super::DisplaySpace::Layout(name) if sheet => super::paper::find_layout(doc, name),
        _ => None,
    };
    let (rules, missing_table) = display_rules(doc, options, sheet_layout);
    let paper = sheet_layout
        .and_then(|layout| super::paper::sheet_of(doc, layout, options.unopened_layout_sheet));
    let default_viewport = options.unopened_layout_viewport
        && options.unopened_layout_sheet
        && sheet_layout.is_some_and(|layout| super::paper::is_unopened(doc, layout));
    let mut scene = blank_scene(doc, options, visual, sheet);
    if let Some(layout) = sheet_layout {
        scene.sheet_units_per_mm =
            super::sheet::lineweight_units_per_mm(layout, doc.header.measurement);
    }
    if let Some(reason) = missing_table {
        scene.skipped.push(SkippedEntity {
            kind: "PlotStyleTable".to_string(),
            reason,
            source: EntityRef {
                handle: sheet_layout.map_or(Handle::NULL, |layout| layout.handle),
                insert_path: std::sync::Arc::from([]),
            },
        });
    }
    let visual = scene.visual_style.clone();
    let resources = super::resources::Lookup::new(
        &options.resource_dirs,
        options.follow_saved_paths,
        options.max_resource_bytes,
    );
    let xrefs = super::xref::load(doc, &options.xref_files, &resources);
    let library = super::fonts::FontLibrary::layered(
        options.fonts.as_ref(),
        &options.font_files,
        &options.font_dirs,
        options.follow_saved_paths,
    );
    let mut compiler = Compiler {
        doc,
        doc_id: 0,
        xrefs: &xrefs,
        other_docs: HashMap::new(),
        scene,
        visual,
        stack: HashSet::new(),
        library,
        font_map: &options.font_map,
        fallback_font: options.fallback_font.as_deref(),
        resources,
        fonts: HashMap::new(),
        #[cfg(feature = "render")]
        ttf_fonts: HashMap::new(),
        shx_stand_in: None,
        gdt_font: None,
        sheet,
        viewports_first,
        // Model space dashes at the annotation scale (MSLTSCALE); a sheet in
        // its own units.
        pattern_scale: if sheet {
            1.0
        } else {
            model_linetype_scale(doc)
        },
        psltscale: match sheet_layout {
            Some(layout) if !block.eq_ignore_ascii_case("*Paper_Space") => layout.flags & 1 != 0,
            _ => doc.header.paper_space_linetype_scaling,
        },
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
        hatch_patterns: &options.hatch_patterns,
        model_bounds: Vec::new(),
        measuring: false,
        decorated_sources: Vec::new(),
        viewport_cull: None,
        model_viewports: 0,
        current_viewport: None,
        per_segment: false,
        template_viewports: if sheet {
            template_viewports(doc, &block)
        } else {
            HashSet::new()
        },
        styles: StyleCache::default(),
        linetype_mode: options.linetype_mode,
        patterns: PatternTable::default(),
        order: 0,
        point_view_height: space_view_height(doc, options, sheet),
        // Objects drawn on the sheet itself show what they store: paper
        // space has no annotation scale but 1:1.
        annotation: (!sheet).then(|| super::annotation::model_scale(doc)),
        representing: None,
        layout_name: match &options.space {
            super::DisplaySpace::Layout(name) if sheet => Some(name.clone()),
            _ => None,
        },
        xref_opacity: fade_opacity(options.xref_fade),
        locked_opacity: fade_opacity(options.locked_layer_fade),
    };
    let root = Frame {
        locked_opacity: compiler.locked_opacity,
        rules: std::sync::Arc::new(rules),
        ..Frame::model()
    };
    compiler.walk_block(&block, &root, &Transform::identity(), &[]);
    if let (true, Some(paper)) = (default_viewport, paper) {
        compiler.draw_default_viewport(&paper, &root);
    }
    #[cfg(feature = "render")]
    compiler.cover_glyph_runs();
    let point_view_height = compiler.point_view_height;
    let mut scene = compiler.scene;
    scene.patterns = compiler.patterns.elements;
    if !sheet && options.geo_marker {
        let view_height = options
            .point_view_height
            .filter(|height| height.is_finite() && *height > 1e-9);
        super::geo_marker::draw(&mut scene, doc, view_height, point_view_height);
    }
    if sheet {
        scene.paper = paper;
        if let (Some(paper), Some(style)) = (scene.paper, options.paper) {
            super::paper::draw(&mut scene, &paper, &style);
        }
    }
    scene
}

/// The rules every entity of the compile is drawn by: the caller's default
/// lineweight and, for a layout, what its page setup says about plot styles
/// and lineweights. The second value names a plot style table that was asked
/// for and could not be used.
fn display_rules(
    doc: &CadDocument,
    options: &CompileOptions,
    layout: Option<&crate::objects::Layout>,
) -> (super::style::DisplayRules, Option<String>) {
    let mut rules = super::style::DisplayRules {
        default_lineweight_mm: options.default_lineweight_mm,
        ..super::style::DisplayRules::default()
    };
    let Some(layout) = layout else {
        return (rules, None);
    };
    let flags = &layout.plot_flags;
    if options.plot_preview {
        // A plot draws the lineweights of the objects, or those of the plot
        // styles, when the page setup says so, and none otherwise.
        rules.lineweights = Some(flags.print_lineweights || flags.plot_plot_styles);
    }
    let through_table = if options.plot_preview {
        flags.plot_plot_styles
    } else {
        flags.show_plot_styles
    };
    let name = layout.plot_style_sheet.trim();
    if !through_table || name.is_empty() {
        return (rules, None);
    }
    let resources = super::resources::Lookup::new(
        &options.resource_dirs,
        options.follow_saved_paths,
        options.max_resource_bytes,
    );
    match super::plot_style::load(name, &options.plot_style_tables, &resources) {
        Ok(table) => {
            // The styles of a named table are found by the names the
            // entities and layers of a drawing with named plot styles
            // (`PSTYLEMODE` 0) carry; a colour-dependent drawing names none.
            if !table.color_dependent && doc.header.plotstyle_mode {
                let unused = format!(
                    "plot style table {name} is a named table, and the drawing uses colour-dependent plot styles"
                );
                return (rules, Some(unused));
            }
            rules.plot_styles = Some(table);
            (rules, None)
        }
        Err(reason) => (rules, Some(format!("plot style table {name} {reason}"))),
    }
}

/// The factor model-space linetypes take from the annotation scale.
///
/// `MSLTSCALE` 1 scales the linetypes shown on the Model tab by the
/// annotation scale: at `CANNOSCALE` 1:50 a dash is 50 times as long, so
/// that it plots at its pattern length through a 1:50 viewport. The variable
/// lives in the drawing's variables dictionary and its initial value is 1.
///
/// A drawing that does not store it has the initial value when its format
/// is AC1024 (AutoCAD 2010) or later, and 0 in an older one: AutoCAD sets
/// the variable to 0 when it opens a drawing of AutoCAD 2007 and earlier,
/// and the AC1021 format is that of AutoCAD 2007 as well as of 2008, which
/// brought the variable. The drawings looked at agree: an AC1021 sample at
/// 1/4" = 1'-0" gives its centre lines an entity scale of 5 to be read
/// without the annotation scale, while AC1024 and AC1027 drawings at 1:50
/// and 1:55 have patterns that only read with it.
///
/// 1 when the variable is off or the scale unknown.
fn model_linetype_scale(doc: &CadDocument) -> f64 {
    let stored = doc
        .drawing_variable("MSLTSCALE")
        .and_then(|value| value.trim().parse::<i32>().ok());
    let on = match stored {
        Some(value) => value != 0,
        None => doc.version >= crate::types::DxfVersion::AC1024,
    };
    if !on {
        return 1.0;
    }
    let usable = |factor: &f64| factor.is_finite() && *factor > 1e-12;
    super::annotation::model_scale(doc)
        .factor
        .filter(usable)
        .or(Some(doc.header.annotation_scale_value).filter(usable))
        .map_or(1.0, |factor| 1.0 / factor)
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
        font_substitutions: Vec::new(),
        dash_vertices: 0,
        patterns: Vec::new(),
        paper: None,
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
    /// Where fonts are looked up: the compile's own files and folders, then
    /// the caller's library.
    library: super::fonts::FontLibrary,
    /// [`CompileOptions::font_map`](super::CompileOptions::font_map).
    font_map: &'a [(String, String)],
    /// [`CompileOptions::fallback_font`](super::CompileOptions::fallback_font).
    fallback_font: Option<&'a str>,
    /// Where images and underlays are looked up
    /// ([`CompileOptions::resource_dirs`](super::CompileOptions::resource_dirs)).
    resources: super::resources::Lookup<'a>,
    fonts: HashMap<String, Option<FaceFont>>,
    /// Parsed TrueType faces, keyed by [`TtfRef::name`]. MText layout asks
    /// for advances repeatedly, so asking the library each time would lock
    /// it for every character.
    #[cfg(feature = "render")]
    ttf_fonts: HashMap<String, Option<std::sync::Arc<fontdue::Font>>>,
    /// What draws the characters the SHX fonts of a style lack
    /// ([`Self::shx_stand_in`]), looked for once a drawing, whose code page
    /// an SHX fallback font is read in: `Some(None)` when there is no
    /// fallback font. Kept with [`Self::fonts`] while another drawing is
    /// walked ([`DocCaches`]).
    shx_stand_in: Option<Option<std::sync::Arc<ShxStandIn>>>,
    /// `gdt.shx`, looked for among the caller's fonts when the first feature
    /// control frame is drawn: `Some(None)` when it is not there and the
    /// built-in symbols stand in.
    gdt_font: Option<Option<super::shx::ShapeFont>>,
    /// Layout tab. Lineweights are paper millimetres, and viewports open model space.
    /// The layout plots its viewports before its own objects.
    viewports_first: bool,
    sheet: bool,
    /// Extra multiplier for linetype lengths. Viewport contents use the
    /// viewport scale when `PSLTSCALE` is off, because the picture is already
    /// in paper units.
    pattern_scale: f64,
    /// `PSLTSCALE` of the layout being compiled: its viewports dash their
    /// model in paper units. The header holds the variable of the active
    /// layout (the one whose block is `*Paper_Space`); every other layout
    /// stores its own in bit 1 of its flags.
    psltscale: bool,
    /// Whether a block holds an annotative object, at any depth, by upper-case name.
    annotative_blocks: HashMap<(usize, String), bool>,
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
    /// From [`CompileOptions::hatch_patterns`](super::CompileOptions::hatch_patterns).
    hatch_patterns: &'a [super::HatchPatternDefinition],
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
    /// Set while a polyline without linetype generation (`PLINEGEN` off) is
    /// emitted: its pattern is fitted on each segment, not on the whole.
    per_segment: bool,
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
    /// Height of the view a relative `PDSIZE` refers to, in the coordinates
    /// of the scene: of the space being compiled, or of the viewport being
    /// drawn (its height on the sheet). See [`space_view_height`].
    point_view_height: f64,
    /// The annotation scale in effect for what is being drawn: `CANNOSCALE`
    /// in model space, the viewport's inside a layout viewport. `None` on
    /// the sheet itself and in a viewport without an annotation scale.
    annotation: Option<super::annotation::ScaleInEffect>,
    /// The annotative entity whose representation for the scale in effect is
    /// being drawn in its place: it is not looked up a second time.
    representing: Option<(usize, Handle)>,
    /// The layout tab being compiled, `None` for model space.
    layout_name: Option<String>,
    /// Opacity factor of xref content, from
    /// [`CompileOptions::xref_fade`](super::CompileOptions::xref_fade).
    xref_opacity: f32,
    /// Opacity factor of locked layers, from
    /// [`CompileOptions::locked_layer_fade`](super::CompileOptions::locked_layer_fade).
    locked_opacity: f32,
}

/// The view height point figures are sized by outside a viewport
/// ([`CompileOptions::point_view_height`](super::CompileOptions::point_view_height)):
/// the caller's, else the height of the extents the drawing stores for the
/// space, else 20 units, which draws the default figure one unit large.
fn space_view_height(doc: &CadDocument, options: &CompileOptions, sheet: bool) -> f64 {
    let usable = |height: f64| height.is_finite() && height > 1e-9;
    if let Some(height) = options.point_view_height.filter(|height| usable(*height)) {
        return height;
    }
    let stored = if sheet {
        let layout = match &options.space {
            super::DisplaySpace::Layout(name) => super::paper::find_layout(doc, name),
            super::DisplaySpace::Model => None,
        };
        layout
            .and_then(|layout| super::paper::sheet_of(doc, layout, options.unopened_layout_sheet))
            .map(|paper| paper.max.y - paper.min.y)
            .or(layout.map(|layout| layout.max_extents.1 - layout.min_extents.1))
            .unwrap_or(0.0)
    } else {
        doc.header.model_space_extents_max.y - doc.header.model_space_extents_min.y
    };
    if usable(stored) && stored < 1e19 {
        stored
    } else {
        20.0
    }
}

/// The opacity factor of a fade given as a fraction (0 none, 1 invisible).
fn fade_opacity(fade: Option<f32>) -> f32 {
    match fade {
        Some(fade) if fade.is_finite() => 1.0 - fade.clamp(0.0, 1.0),
        _ => 1.0,
    }
}

/// [`Scene::patterns`] being built, each element list stored once.
#[derive(Default)]
struct PatternTable {
    elements: Vec<Vec<f64>>,
    index: HashMap<Vec<u64>, u32>,
}

/// First character of the style name of a TEXT that is one run of a laid-out
/// MTEXT (see [`run_style`]): no text style has it in its name.
const RUN_STYLE: char = '\u{1}';

/// The style name of a run of an MTEXT of text style `style`: the key of the
/// run's font in the compiler's fonts, the font `font` names or the style's.
///
/// Three parts, each after a [`RUN_STYLE`]: the text style, the name a `\f`
/// or `\F` code gives, and letters for what else the run asks of its font:
/// `b` bold, `i` italic, `t` a typeface (the code says bold, italic or pitch,
/// as `\fArial|b1|i0|c238|p34;` does and `\Fromans|c0;` does not), and `v`
/// for text that runs down the page.
fn run_style(
    style: &str,
    font: Option<&crate::entities::mtext_format::MTextFont>,
    down: bool,
) -> String {
    let name = font.map_or("", |font| font.name.trim());
    let mut asks = String::new();
    if let Some(font) = font {
        let typeface = font.bold_explicit || font.italic_explicit || font.pitch.is_some();
        for (letter, set) in [('b', font.bold), ('i', font.italic), ('t', typeface)] {
            if set {
                asks.push(letter);
            }
        }
    }
    if down {
        asks.push('v');
    }
    format!("{RUN_STYLE}{style}{RUN_STYLE}{name}{RUN_STYLE}{asks}")
}

/// The text style, the font name and the letters of a [`run_style`] name.
fn run_style_parts(key: &str) -> Option<(&str, &str, &str)> {
    let mut parts = key.strip_prefix(RUN_STYLE)?.split(RUN_STYLE);
    Some((parts.next()?, parts.next()?, parts.next().unwrap_or("")))
}

/// The advances of the characters of `text` in `face` and where its ink
/// lies, in text heights: the em is `1 / cap_ratio` high.
#[cfg(feature = "render")]
fn ttf_extent(face: &fontdue::Font, text: &str) -> (Vec<f64>, super::text_draw::Ink) {
    let em = 1000.0 * super::ttf_metrics::cap_ratio(face);
    let mut span: Option<(f64, f64)> = None;
    let advances = text
        .chars()
        .map(|ch| {
            let glyph = face.metrics(ch, 1000.0);
            let bounds = glyph.bounds;
            if bounds.width > 0.0 && bounds.height > 0.0 {
                let (low, high) = (
                    f64::from(bounds.ymin) / em,
                    f64::from(bounds.ymin + bounds.height) / em,
                );
                span = Some(span.map_or((low, high), |(a, b)| (a.min(low), b.max(high))));
            }
            f64::from(glyph.advance_width) / em
        })
        .collect();
    let below = face
        .horizontal_line_metrics(1000.0)
        .map_or(0.0, |line| f64::from(-line.descent).max(0.0) / em);
    (advances, super::text_draw::Ink { span, below })
}

/// The MTEXT a multiline attribute shows: its embedded MTEXT, painted as the
/// attribute. `None` for a single-line attribute.
fn multiline_attribute_text(
    attribute: &crate::entities::AttributeEntity,
) -> Option<crate::entities::MText> {
    if !attribute.is_multiline {
        return None;
    }
    let mut mtext = attribute.embedded_mtext.as_deref()?.clone();
    mtext.common = attribute.common.clone();
    if mtext.height <= 0.0 {
        mtext.height = attribute.height;
    }
    if mtext.style.is_empty() {
        mtext.style = attribute.text_style.clone();
    }
    Some(mtext)
}

/// The MTEXT a multiline attribute definition shows: its embedded MTEXT,
/// painted as the definition. In a block reference that is the value of a
/// constant definition; on its own the definition shows its tag, where and
/// how the MTEXT stands. `None` for a single-line definition.
fn multiline_definition_text(
    definition: &crate::entities::AttributeDefinition,
    in_insert: bool,
) -> Option<crate::entities::MText> {
    if !definition.is_multiline {
        return None;
    }
    let mut mtext = definition.embedded_mtext.as_deref()?.clone();
    mtext.common = definition.common.clone();
    if !in_insert {
        // A tag is plain text: nothing in it is a format code.
        mtext.value = definition
            .tag
            .chars()
            .flat_map(|ch| matches!(ch, '\\' | '{' | '}').then_some('\\').into_iter().chain([ch]))
            .collect();
    }
    if mtext.height <= 0.0 {
        mtext.height = definition.height;
    }
    if mtext.style.is_empty() {
        mtext.style = definition.text_style.clone();
    }
    Some(mtext)
}

/// The fonts of an MTEXT being laid out, each string measured once.
struct RunMeasure<'c, 'a> {
    compiler: &'c mut Compiler<'a>,
    /// Text style of the MTEXT.
    style: &'c str,
    /// The text runs down the page.
    down: bool,
    /// Style names of the runs measured so far (see [`run_style`]).
    fonts: Vec<String>,
    /// What a string measures, by index into `fonts`.
    known: HashMap<(usize, String), super::mtext_layout::Extent>,
}

impl RunMeasure<'_, '_> {
    /// Where the style name of a run in `font` is in `fonts`.
    fn font_index(&mut self, font: Option<&crate::entities::mtext_format::MTextFont>) -> usize {
        let key = run_style(self.style, font, self.down);
        match self.fonts.iter().position(|known| *known == key) {
            Some(index) => index,
            None => {
                self.fonts.push(key);
                self.fonts.len() - 1
            }
        }
    }
}

impl super::mtext_layout::Measure for RunMeasure<'_, '_> {
    fn extent(
        &mut self,
        font: Option<&crate::entities::mtext_format::MTextFont>,
        text: &str,
    ) -> super::mtext_layout::Extent {
        let known = (self.font_index(font), text.to_string());
        if let Some(extent) = self.known.get(&known) {
            return extent.clone();
        }
        let extent = self.compiler.text_extent(&self.fonts[known.0], text);
        self.known.insert(known, extent.clone());
        extent
    }

    fn drops(
        &mut self,
        font: Option<&crate::entities::mtext_format::MTextFont>,
        text: &str,
    ) -> Vec<f64> {
        let index = self.font_index(font);
        self.compiler.text_drops(&self.fonts[index], text)
    }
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

/// A resolved TrueType face. `name` is what a glyph run calls it
/// ([`GlyphRun::font`](super::scene::GlyphRun::font)): the lower-case file
/// name, with `#<index>` after it for a later face of a collection. `path`
/// is empty when the bytes were given in memory.
#[derive(Clone)]
struct TtfRef {
    name: String,
    path: std::path::PathBuf,
    /// The file's name in the font library.
    file: String,
    /// The face's index in its file.
    #[cfg(feature = "render")]
    index: u32,
}

impl TtfRef {
    fn of(face: &super::fonts::FaceEntry) -> Self {
        TtfRef {
            name: face.key(),
            path: face.path.clone(),
            file: face.file.clone(),
            #[cfg(feature = "render")]
            index: face.index,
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
    /// The fallback font as the stand-in of single characters, an SHX one
    /// read in the code page of its drawing.
    shx_stand_in: Option<Option<std::sync::Arc<ShxStandIn>>>,
    /// Block names, of this drawing, being drawn.
    stack: HashSet<String>,
}

enum FaceFont {
    Shape(super::shx::ShapeFont),
    TrueType(TtfRef),
}

enum PreparedLabel {
    /// SHX strokes, and the TrueType face the slots of its stand-ins are
    /// drawn in.
    Strokes(super::text_draw::Placed, Option<TtfRef>),
    TrueType(TtfRef),
}

/// The code point ranges a TrueType face has glyphs for, sorted.
#[cfg(feature = "render")]
type Coverage = std::sync::Arc<[(u32, u32)]>;

/// What draws a character the SHX fonts of a style lack: the fallback font
/// ([`CompileOptions::fallback_font`]). A TrueType face stands in only where
/// its glyphs can be measured, with the `render` feature.
enum ShxStandIn {
    /// A TrueType face, with its capitals' share of the em.
    #[cfg(feature = "render")]
    TrueType {
        face: TtfRef,
        font: std::sync::Arc<fontdue::Font>,
        cap_ratio: f64,
    },
    /// Another SHX font.
    Shape(super::shx::ShapeFont),
}

impl ShxStandIn {
    /// The stand-in for `ch` in a font whose capitals are `above` units
    /// high, when the fallback font has the character. A TrueType glyph
    /// takes the room its advance takes at the style's capital height.
    fn of(&self, ch: char, above: f64) -> Option<super::shx::StandIn> {
        match self {
            #[cfg(feature = "render")]
            ShxStandIn::TrueType {
                font, cap_ratio, ..
            } => (font.lookup_glyph_index(ch) != 0).then(|| {
                let glyph = font.metrics(ch, 1000.0);
                let unit = above / (1000.0 * cap_ratio);
                let bounds = glyph.bounds;
                super::shx::StandIn {
                    chains: Vec::new(),
                    ink: (bounds.width > 0.0 && bounds.height > 0.0).then(|| {
                        [
                            f64::from(bounds.xmin) * unit,
                            f64::from(bounds.ymin) * unit,
                            f64::from(bounds.xmin + bounds.width) * unit,
                            f64::from(bounds.ymin + bounds.height) * unit,
                        ]
                    }),
                    advance: f64::from(glyph.advance_width) * unit,
                }
            }),
            ShxStandIn::Shape(other) => other.has_char(ch).then(|| {
                let (chains, advance) = other.glyph_for_char(ch);
                let scale = above / other.above();
                super::shx::StandIn {
                    chains: chains
                        .into_iter()
                        .map(|chain| chain.into_iter().map(|point| point * scale).collect())
                        .collect(),
                    ink: None,
                    advance: advance * scale,
                }
            }),
        }
    }

    /// The TrueType face that fills the slots of a placed label.
    fn face(&self) -> Option<&TtfRef> {
        match self {
            #[cfg(feature = "render")]
            ShxStandIn::TrueType { face, .. } => Some(face),
            ShxStandIn::Shape(_) => None,
        }
    }

    /// What [`Scene::font_substitutions`](super::Scene::font_substitutions)
    /// calls the font: the name of a TrueType face, the file of an SHX font.
    fn name(&self) -> &str {
        match self {
            #[cfg(feature = "render")]
            ShxStandIn::TrueType { face, .. } => &face.name,
            ShxStandIn::Shape(font) => font.file(),
        }
    }
}

/// The file name of a font as a style saved it, in lower case: `\` and `/`
/// are alike and a drive and folders are dropped.
fn lower_file_name(name: &str) -> String {
    super::fonts::file_name_of(name)
}

/// The file and the face index a glyph run's font name stands for, see
/// [`TtfRef::name`].
#[cfg(feature = "render")]
fn split_face_key(key: &str) -> (&str, u32) {
    match key.rsplit_once('#') {
        Some((file, index)) => match index.parse() {
            Ok(index) => (file, index),
            Err(_) => (key, 0),
        },
        None => (key, 0),
    }
}

/// The bold and italic bits of
/// [`TextStyle::true_type_font_flags`](crate::tables::TextStyle::true_type_font_flags),
/// as AutoCAD stores them beside the pitch-and-family byte.
fn bold_italic(flags: i32) -> (bool, bool) {
    (flags & 0x0200_0000 != 0, flags & 0x0100_0000 != 0)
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
            shx_stand_in: std::mem::replace(&mut self.shx_stand_in, caches.shx_stand_in),
            stack: std::mem::replace(&mut self.stack, caches.stack),
        };
        let previous = (std::mem::replace(&mut self.doc, doc), std::mem::replace(&mut self.doc_id, id));
        (previous.0, previous.1, saved)
    }

    fn leave_doc(&mut self, (doc, id, saved): (&'a CadDocument, usize, DocCaches<'a>)) {
        let caches = DocCaches {
            sort_tables: Some(std::mem::replace(&mut self.sort_tables, saved.sort_tables.unwrap_or_default())),
            fonts: std::mem::replace(&mut self.fonts, saved.fonts),
            shx_stand_in: std::mem::replace(&mut self.shx_stand_in, saved.shx_stand_in),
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
            Some(EntityType::Insert(insert)) => {
                !super::annotation::representations(doc, &insert.common).is_empty()
                    || self.block_holds_annotative(&insert.block_name)
            }
            Some(entity) => !super::annotation::representations(doc, entity.common()).is_empty(),
            None => false,
        }
    }

    fn block_holds_annotative(&mut self, name: &str) -> bool {
        let key = (self.doc_id, name.to_uppercase());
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
            font_substitutions: Vec::new(),
            dash_vertices: 0,
            patterns: Vec::new(),
            paper: None,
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
        self.draw_inner(entity, frame, transform, path);
        self.extrude_thickness(entity, transform, from);
        if let Some(rank) = rank {
            self.stamp_order(rank, from);
        }
        self.active_transform = saved;
    }

    /// Extrude what `entity` drew since `from` by its thickness, along its
    /// normal: see [`super::thickness`]. A no-op for an entity without one.
    fn extrude_thickness(
        &mut self,
        entity: &EntityType,
        transform: &Transform,
        from: (usize, usize, usize, usize),
    ) {
        if self.measuring {
            return;
        }
        let Some((thickness, normal)) = super::thickness::thickness_of(entity) else {
            return;
        };
        let offset = transform.apply(normal * thickness) - transform.apply(Vector3::ZERO);
        let source = EntityRef {
            handle: entity.common().handle,
            insert_path: Vec::new().into(),
        };
        self.extrude_since(&source, offset, from);
    }

    /// Extrude the strokes and fills pushed since `from` by `offset`.
    fn extrude_since(
        &mut self,
        source: &EntityRef,
        offset: Vector3,
        from: (usize, usize, usize, usize),
    ) {
        let (strokes, fills, _, _) = from;
        if self.scene.strokes.len() <= strokes && self.scene.fills.len() <= fills {
            return;
        }
        let shaded = self.visual.faces != visual_style::FaceShading::None
            || self.visual.hidden_removal;
        let extrusion = super::thickness::extrude(
            &self.scene.strokes[strokes..],
            &self.scene.fills[fills..],
            offset,
            shaded,
        );
        // A dot that became a line: the line stands for it.
        for index in extrusion.dots.iter().rev() {
            self.scene.strokes.remove(strokes + index);
        }
        if extrusion.walls.len() >= 3 {
            let source = EntityRef {
                handle: source.handle,
                insert_path: self
                    .scene
                    .strokes
                    .get(strokes)
                    .map(|stroke| std::sync::Arc::clone(&stroke.source.insert_path))
                    .or_else(|| self.scene.fills.get(fills).map(|fill| std::sync::Arc::clone(&fill.source.insert_path)))
                    .unwrap_or_default(),
            };
            let style = extrusion
                .strokes
                .first()
                .map(|stroke| std::sync::Arc::clone(&stroke.style))
                .or_else(|| extrusion.fills.first().map(|fill| std::sync::Arc::clone(&fill.style)));
            if let Some(style) = style {
                let background = self.visual.faces == visual_style::FaceShading::None;
                self.scene.fills.push(super::scene::Fill {
                    triangles: extrusion.walls,
                    style,
                    source,
                    path: DrawPath::Dedicated,
                    background,
                    vertex_rgb: Vec::new(),
                    normals: extrusion.wall_normals,
                    lighting: if background {
                        visual_style::LightingModel::None
                    } else {
                        self.visual.lighting
                    },
                    analytic: None,
                    order: 0,
                });
            }
        }
        self.scene.strokes.extend(extrusion.strokes);
        self.scene.fills.extend(extrusion.fills);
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
        // A viewport on a layer that is off or frozen still shows its view;
        // `draw_viewport` leaves out its frame.
        let sheet_viewport = self.sheet && matches!(entity, EntityType::Viewport(_));
        // A block reference on a layer that is off still shows the entities
        // of its block that sit on other layers: only those that take the
        // reference's layer (layer 0) are hidden, by this same test when they
        // are drawn. A frozen layer hides the whole reference.
        let hidden = if matches!(entity, EntityType::Insert(_)) {
            layer_is_frozen(self.doc, layer)
        } else {
            layer_is_hidden(self.doc, layer)
        };
        if !self.include_hidden_layers && !sheet_viewport && hidden {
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
        // An annotative object is drawn as its representation for the
        // annotation scale in effect, see `annotation`.
        let handle = entity.common().handle;
        if entity.common().xdictionary_handle.is_some() && self.representing != Some((self.doc_id, handle)) {
            if self.measuring {
                // The extents a viewport culls by cover every representation.
                for other in super::annotation::others(self.doc, entity) {
                    let saved = self.representing.replace((self.doc_id, handle));
                    self.draw_inner(&other, frame, transform, path);
                    self.representing = saved;
                }
            } else if let Some(shown) = self
                .annotation
                .as_ref()
                .map(|scale| {
                    let axis = transform.apply_rotation(Vector3::UNIT_X);
                    super::annotation::shown(
                        self.doc, entity, scale, axis.y.atan2(axis.x), self.doc_id != 0,
                    )
                })
            {
                match shown {
                    super::annotation::Shown::Stored => {}
                    super::annotation::Shown::Hidden => {
                        let scale = self.annotation.as_ref().map_or("", |scale| &scale.name);
                        self.scene.skipped.push(SkippedEntity {
                            kind: kind_of(entity).to_string(),
                            reason: format!("annotation scale {scale} is not supported"),
                            source,
                        });
                        return;
                    }
                    super::annotation::Shown::Other(other) => {
                        let saved = self.representing.replace((self.doc_id, handle));
                        self.draw_inner(&other, frame, transform, path);
                        self.representing = saved;
                        return;
                    }
                }
            }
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
                    let ocs = Matrix3::arbitrary_axis(poly.normal);
                    self.draw_wide(
                        &lwpolyline_wide_vertices(poly),
                        || (lwpolyline_curves(poly), lwpolyline_points(poly)),
                        poly.is_closed,
                        poly.plinegen,
                        &|point| ocs * Vector3::new(point.x, point.y, poly.elevation),
                        transform,
                        entity,
                        frame,
                        source,
                    );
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
                // The control polygon shows with SPLFRAME on, or when the
                // spline itself shows its control vertices (CVSHOW). Neither
                // changes the curve.
                if (self.doc.header.spline_frame || spline.cv_frame_visible)
                    && spline.control_points.len() >= 2
                {
                    let mut frame_points = spline.control_points.clone();
                    if spline.flags.closed && !spline.flags.periodic {
                        frame_points.push(frame_points[0]);
                    }
                    let frame_points = world(transform, frame_points);
                    self.emit_dedicated(&frame_points, entity, frame, source.clone());
                }
                let curves: Vec<Curve> = spline_curves(spline)
                    .into_iter()
                    .map(|curve| transform_curve(transform, curve))
                    .collect();
                if curves.is_empty() {
                    // Nothing to evaluate (one control point, no knots a
                    // curve could run over): the stored points as they are.
                    let mut points = world(transform, spline_points(spline));
                    if spline.flags.closed && points.len() >= 2 {
                        points.push(points[0]);
                    }
                    self.emit_dedicated(&points, entity, frame, source);
                } else {
                    // The stroke's points are sampled from the curves.
                    self.emit_analytic(&curves, &[], entity, frame, source);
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
                // `PDSIZE` above zero is the size in drawing units. Zero is
                // 5 % of the height of the view and a negative value that
                // percentage of it: of the viewport on the sheet, whatever
                // the scale of the viewport and of the inserts around the
                // point, so the scale of `transform` is taken out again.
                let stored = self.doc.header.point_display_size;
                let size = if stored > 1e-9 {
                    stored
                } else {
                    let percent = if stored < -1e-9 { -stored } else { 5.0 };
                    let x = transform.apply_rotation(Vector3::UNIT_X).length();
                    let y = transform.apply_rotation(Vector3::UNIT_Y).length();
                    let scale = (x * y).sqrt();
                    let scale = if scale.is_finite() && scale > 1e-12 {
                        scale
                    } else {
                        1.0
                    };
                    self.point_view_height * percent / 100.0 / scale
                };
                // The definition points of a dimension are POINT entities of
                // its block. AutoCAD shows them as plain points whatever
                // `PDMODE` says; a point the user draws, on layer Defpoints
                // or any other, follows `PDMODE`.
                let of_dimension = path
                    .last()
                    .and_then(|handle| self.doc.get_entity(*handle))
                    .is_some_and(|parent| matches!(parent, EntityType::Dimension(_)));
                let mode = if of_dimension {
                    0
                } else {
                    self.doc.header.point_display_mode
                };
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
                // A curve-fit or spline-fit polyline stores the fitted
                // vertices and the control points of its frame (vertex flag
                // 16): the curve is drawn, the frame only with SPLFRAME on.
                let control = crate::entities::VertexFlags::SPLINE_CONTROL.bits();
                let fitted;
                let poly = if poly.vertices.iter().any(|v| v.flags.bits() & control != 0) {
                    if self.doc.header.spline_frame {
                        let ocs = Matrix3::arbitrary_axis(poly.normal);
                        let mut points: Vec<Vector3> = poly
                            .vertices
                            .iter()
                            .filter(|v| v.flags.bits() & control != 0)
                            .map(|v| ocs * Vector3::new(v.location.x, v.location.y, poly.elevation))
                            .collect();
                        if poly.is_closed() && points.len() >= 2 {
                            points.push(points[0]);
                        }
                        self.emit_dedicated(&world(transform, points), entity, frame, source.clone());
                    }
                    let mut shown = crate::entities::Polyline2D::clone(poly);
                    shown.vertices.retain(|v| v.flags.bits() & control == 0);
                    fitted = shown;
                    &fitted
                } else {
                    poly
                };
                if polyline2d_has_width(poly) {
                    let ocs = Matrix3::arbitrary_axis(poly.normal);
                    self.draw_wide(
                        &polyline2d_wide_vertices(poly),
                        || (polyline2d_curves(poly), polyline2d_points(poly)),
                        poly.is_closed(),
                        poly.flags.bits() & PLINEGEN != 0,
                        &|point| ocs * Vector3::new(point.x, point.y, poly.elevation),
                        transform,
                        entity,
                        frame,
                        source,
                    );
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
                self.per_segment = poly.flags.bits() & PLINEGEN == 0;
                self.emit_dedicated(&world(transform, points), entity, frame, source);
                self.per_segment = false;
            }
            EntityType::Polyline3D(poly) => {
                // As for a 2D polyline: the spline-fit curve, and its frame
                // (vertex flag 16) only with SPLFRAME on.
                let chain = |control: bool| {
                    let mut points: Vec<Vector3> = poly
                        .vertices
                        .iter()
                        .filter(|vertex| (vertex.flags & 16 != 0) == control)
                        .map(|vertex| vertex.position)
                        .collect();
                    if poly.flags.closed && points.len() >= 2 {
                        points.push(points[0]);
                    }
                    points
                };
                let frame_points = chain(true);
                if self.doc.header.spline_frame && frame_points.len() >= 2 {
                    self.emit_dedicated(&world(transform, frame_points), entity, frame, source.clone());
                }
                self.per_segment = !poly.flags.linetype_continuous;
                self.emit_dedicated(&world(transform, chain(false)), entity, frame, source);
                self.per_segment = false;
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
                self.emit_fill(&world(transform, triangles), entity, frame, source.clone(), true);
                // WIPEOUTFRAME: 0 hidden, 1 shown and plotted, 2 shown on
                // screen only. The frame runs along the mask's own outline.
                if self.frame_mode_shows(self.unified_frame().unwrap_or(self.doc.wipeout_frame())) {
                    self.draw_outlines(&wipeout_outlines(wipeout), entity, frame, transform, &source);
                }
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
                    if triangles.len() < 3 && !super::hatch_patterns::encloses_area(hatch) {
                        // Loops that hold no area (a single line, a point):
                        // AutoCAD draws nothing for such a hatch.
                        return;
                    }
                    let triangles = world(transform, triangles);
                    if self.doc.header.fill_mode {
                        self.emit_fill_colors(&triangles, colors, entity, frame, source, false);
                    } else {
                        self.emit_hatch_boundary(hatch, entity, frame, transform, &source);
                    }
                    return;
                }
                // A pattern stored without its definition lines is drawn
                // from the standard definition of its name.
                let defined;
                let hatch = if hatch.pattern.lines.is_empty() {
                    match super::hatch_patterns::standard_lines(
                        hatch,
                        self.doc.header.measurement != 0,
                        self.hatch_patterns,
                    ) {
                        Some(lines) => {
                            let mut with_lines = hatch.clone();
                            with_lines.pattern.lines = lines;
                            defined = with_lines;
                            &defined
                        }
                        None => hatch,
                    }
                } else {
                    hatch
                };
                let limit = crate::entities::modification::explode::MAX_HATCH_PATTERN_LINES;
                let cap = self.max_hatch_pattern_lines.map_or(limit, |cap| cap.min(limit));
                let Some(lines) =
                    crate::entities::modification::explode::explode_hatch_bounded(hatch, cap)
                else {
                    if cap < limit {
                        // Over the caller's density cap (#1081): a light fill
                        // of the area stands in for the pattern, as dark as
                        // the ink of its lines. Every line was dropped, so
                        // the hatch is listed as approximated.
                        let (triangles, _) = super::hatch_fill::solid_hatch(hatch, &|_| [0, 0, 0]);
                        if triangles.len() >= 3 {
                            self.emit_fill(
                                &world(transform, triangles),
                                entity,
                                frame,
                                source.clone(),
                                false,
                            );
                            let tone = super::hatch_patterns::dense_tone(hatch);
                            if let Some(fill) = self.scene.fills.last_mut() {
                                fill.style =
                                    self.styles.edit(&fill.style, |style| style.opacity *= tone);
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
                    if !has_drawable_pattern_line(hatch)
                        && super::hatch_patterns::encloses_area(hatch)
                    {
                        // No usable definition line: the boundary stands in
                        // for the pattern, reported as approximated.
                        self.emit_hatch_boundary(hatch, entity, frame, transform, &source);
                        self.scene.fallbacks.push(FallbackEntry {
                            kind: kind_of(entity).to_string(),
                            source,
                        });
                    }
                    // Otherwise no pattern line crosses the boundary (a
                    // region smaller than the line spacing, or loops that
                    // hold no area): AutoCAD draws nothing there either.
                    return;
                }
                // The lines of a pattern are continuous whatever linetype
                // the hatch has: the dashes come from the definition, and
                // the explode has cut them already.
                let style = self.styles.share(resolve_style(
                    self.doc,
                    entity.common(),
                    frame,
                    &self.visual,
                    self.sheet,
                ));
                for (index, line) in lines.into_iter().enumerate() {
                    // A hatch can hold up to a million lines: keep the budget
                    // checked while they are emitted, not only before.
                    if index % 1024 == 1023 && self.budget_spent(entity, &source) {
                        return;
                    }
                    match line {
                        EntityType::Line(segment) => {
                            let points = world(transform, vec![segment.start, segment.end]);
                            self.emit_plain(
                                &points,
                                &[],
                                std::sync::Arc::clone(&style),
                                source.clone(),
                            );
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
                if text.style.starts_with(RUN_STYLE) {
                    // A run of a laid-out MTEXT: placed, sized and decoded.
                    self.draw_run(text, entity, frame, transform, source);
                    return;
                }
                let decoded =
                    super::single_line::display_text(&text.value, &self.doc.header.code_page);
                self.draw_ocs_label(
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
                // In a block reference only a constant definition draws, with
                // its value: the others are stood in for by the reference's
                // own attributes.
                if (frame.in_insert && !attribute.flags.constant)
                    || !self.attribute_shows(attribute.flags.invisible)
                {
                    return;
                }
                if let Some(mtext) = multiline_definition_text(attribute, frame.in_insert) {
                    // A multiline definition is an MTEXT in all but name.
                    let mtext = EntityType::MText(Box::new(mtext));
                    self.draw_exploded(&mtext, frame, transform, path, source);
                    return;
                }
                let decoded = super::single_line::display_text(
                    if frame.in_insert {
                        &attribute.default_value
                    } else {
                        // Standalone ATTDEFs are labels for the attribute tag.
                        // The default value is shown on an inserted ATTRIB,
                        // while AutoCAD displays the tag while editing the
                        // block definition itself.
                        &attribute.tag
                    },
                    &self.doc.header.code_page,
                );
                self.draw_ocs_label(
                    &super::text_draw::GlyphLabel {
                        text: &decoded.text,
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
                        lines: if frame.in_insert { &decoded.lines } else { &[] },
                    },
                    &attribute.text_style,
                    entity,
                    frame,
                    transform,
                    source,
                );
            }
            EntityType::AttributeEntity(attribute) => {
                if !self.attribute_shows(attribute.flags.invisible) {
                    return;
                }
                if let Some(mtext) = multiline_attribute_text(attribute) {
                    // A multiline attribute is an MTEXT in all but name.
                    let mtext = EntityType::MText(Box::new(mtext));
                    self.draw_exploded(&mtext, frame, transform, path, source);
                    return;
                }
                let decoded =
                    super::single_line::display_text(&attribute.value, &self.doc.header.code_page);
                let (text, lines) = (decoded.text.as_str(), decoded.lines.as_slice());
                self.draw_ocs_label(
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
        let frozen: HashSet<Handle> = viewport.frozen_layers.iter().copied().collect();
        let custom = self.boundary_polygon(viewport.clip_boundary_handle);
        let rect = super::sheet::viewport_rectangle(viewport);
        let clip = super::sheet::map_polygon(transform, custom.as_deref().unwrap_or(&rect));
        let layer = effective_layer_of(&viewport.common, frame);
        let unplotted = self.skip_non_plot_layers && layer_is_not_plotted(self.doc, layer);
        let hidden = !self.include_hidden_layers && layer_is_hidden(self.doc, layer);
        let border = (custom.is_none() && !viewport.common.invisible && !unplotted && !hidden)
            .then_some(rect);
        let center_z = viewport.center.z;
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
        // The default view of a layout that was never opened is fitted to
        // the model, as AutoCAD does when the layout is first activated.
        let fitted = self.fitted_stale_view(viewport);
        let viewport = fitted.as_ref().unwrap_or(viewport);
        let scale = super::sheet::viewport_scale(viewport);
        let to_paper = super::sheet::model_to_paper(viewport).then(transform);
        self.pattern_scale = if self.psltscale {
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
        // A perspective viewport: the model is walked through the parallel
        // projection, which is exact in the plane through the target, and
        // the picture is then projected point by point.
        let camera = viewport
            .status
            .perspective
            .then(|| {
                super::space_clip::Camera::new(
                    &to_paper,
                    viewport.view_target,
                    viewport.view_direction,
                    super::sheet::perspective_magnification(viewport),
                )
            })
            .flatten();
        let saved_cull = self.viewport_cull.take();
        // The extents of an entity say where its parallel picture lies, not
        // its perspective one: a perspective viewport culls nothing.
        if camera.is_none() && self.model_viewports > 0 && low.x <= high.x && low.y <= high.y {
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
        let saved_viewport = self.current_viewport.replace(viewport.common.handle);
        let saved_annotation = std::mem::replace(
            &mut self.annotation,
            super::annotation::viewport_scale(
                self.doc,
                viewport.common.handle,
                self.layout_name.as_deref(),
            ),
        );
        // Point figures are sized by the viewport, as it lies on the sheet.
        let saved_point_height = std::mem::replace(
            &mut self.point_view_height,
            viewport.height.abs() * transform.apply_rotation(Vector3::UNIT_Y).length(),
        );
        // Model space starts outside any insert, whatever holds the viewport.
        let saved_block_scale = std::mem::replace(&mut self.block_scale, 1.0);
        let model_frame = Frame {
            overrides: viewport_overrides(self.doc, viewport.common.handle),
            locked_opacity: self.locked_opacity,
            rules: std::sync::Arc::clone(&frame.rules),
            ..Frame::model()
        };
        self.walk_block("*Model_Space", &model_frame, &to_paper, &[]);
        self.block_scale = saved_block_scale;
        self.point_view_height = saved_point_height;
        self.annotation = saved_annotation;
        self.current_viewport = saved_viewport;
        self.model_viewports += 1;
        self.viewport_cull = saved_cull;
        self.pattern_scale = saved_scale;
        self.viewport_frozen = saved_frozen;
        self.visual = saved_visual;
        self.scene.visual_style = self.visual.clone();
        let marks = super::space_clip::Marks {
            strokes: stroke_from,
            fills: fill_from,
            glyphs: glyph_from,
            pictures: picture_from,
        };
        clip_viewport_depth(
            &mut self.scene,
            &self.patterns.elements,
            marks,
            viewport,
            &to_paper,
        );
        if let Some(camera) = &camera {
            super::space_clip::project_perspective(
                &mut self.scene,
                &self.patterns.elements,
                marks,
                camera,
            );
        }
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

    /// Draws the viewport AutoCAD creates when a layout is first opened
    /// ([`CompileOptions::unopened_layout_viewport`](super::CompileOptions::unopened_layout_viewport)):
    /// 80 % of the printable area of `paper` and centred on it, as the
    /// viewports of the layouts AutoCAD initialised are (8.4 by 6.4 on the
    /// 10.5 by 8 of a Letter sheet), looking down at the extents of what
    /// model space draws.
    fn draw_default_viewport(&mut self, paper: &super::paper::Paper, frame: &Frame) {
        let (low, high) = (paper.printable_min, paper.printable_max);
        let mut viewport = crate::entities::Viewport::new();
        viewport.id = 2;
        viewport.center = Vector3::new((low.x + high.x) / 2.0, (low.y + high.y) / 2.0, 0.0);
        viewport.width = (high.x - low.x) * 0.8;
        viewport.height = (high.y - low.y) * 0.8;
        viewport.view_direction = Vector3::UNIT_Z;
        viewport.view_target = Vector3::ZERO;
        viewport.view_center = Vector3::ZERO;
        viewport.view_height = viewport.height;
        if let Some((min, max)) = self.model_extents() {
            if let Some(fitted) = super::sheet::fitted_to(
                &viewport,
                Vector2::new(min.x, min.y),
                Vector2::new(max.x, max.y),
            ) {
                viewport = fitted;
            }
        }
        let entity = EntityType::Viewport(Box::new(viewport));
        self.draw(&entity, frame, &Transform::identity(), &[]);
    }

    /// The extents of what model space draws: measured from its entities,
    /// else the ones the drawing stores (`EXTMIN`/`EXTMAX`). `None` for an
    /// empty model.
    fn model_extents(&mut self) -> Option<(Vector3, Vector3)> {
        let measured = self.measure_model_bounds().and_then(|index| {
            // The order of the map does not reach the union.
            self.model_bounds[index]
                .boxes
                .iter()
                .filter(|((top, child), (min, max))| {
                    top == child && point_is_finite(*min) && point_is_finite(*max)
                })
                .fold(None, |extents: Option<(Vector3, Vector3)>, (_, (min, max))| {
                    Some(match extents {
                        Some((low, high)) => (component_min(low, *min), component_max(high, *max)),
                        None => (*min, *max),
                    })
                })
        });
        measured.or_else(|| {
            let (min, max) = (
                self.doc.header.model_space_extents_min,
                self.doc.header.model_space_extents_max,
            );
            (min.x <= max.x
                && min.y <= max.y
                && [min, max]
                    .iter()
                    .all(|corner| corner.x.abs() < 1e19 && corner.y.abs() < 1e19))
            .then_some((min, max))
        })
    }

    /// The viewport with its view fitted to the model, when it still holds
    /// the default view of a layout that was never opened
    /// ([`default_view_frame`](super::sheet::default_view_frame)) and that
    /// view frames nothing of the model; `None` keeps the stored view.
    ///
    /// A frame that meets the extents the drawing stores (`EXTMIN`/`EXTMAX`)
    /// is taken to show something and is kept without looking further. Else
    /// the model is measured, which costs one walk of it (shared with the
    /// culling of the other viewports): the view is kept when the frame
    /// meets what any entity draws, when an entity has no extents to tell
    /// (it may draw anywhere), and when the model is empty.
    fn fitted_stale_view(
        &mut self,
        viewport: &crate::entities::Viewport,
    ) -> Option<crate::entities::Viewport> {
        let (limits_min, limits_max) = (
            self.doc.header.model_space_limits_min,
            self.doc.header.model_space_limits_max,
        );
        let limits = (limits_min.x < limits_max.x && limits_min.y < limits_max.y)
            .then_some((limits_min, limits_max));
        let (low, high) = super::sheet::default_view_frame(viewport, limits)?;
        let meets = |min: Vector3, max: Vector3| {
            min.x <= high.x && max.x >= low.x && min.y <= high.y && max.y >= low.y
        };
        let (stored_min, stored_max) = (
            self.doc.header.model_space_extents_min,
            self.doc.header.model_space_extents_max,
        );
        let stored = stored_min.x <= stored_max.x
            && stored_min.y <= stored_max.y
            && [stored_min, stored_max]
                .iter()
                .all(|corner| corner.x.abs() < 1e19 && corner.y.abs() < 1e19);
        if stored && meets(stored_min, stored_max) {
            return None;
        }
        let index = self.measure_model_bounds()?;
        // The union of the entities' extents, unless one of them shows in
        // the frame or cannot tell where it draws. The order of the map does
        // not reach the result.
        let extents = self.model_bounds[index]
            .boxes
            .iter()
            .filter(|((top, child), _)| top == child)
            .try_fold(None, |extents: Option<(Vector3, Vector3)>, (_, (min, max))| {
                let finite = point_is_finite(*min) && point_is_finite(*max);
                if !finite || meets(*min, *max) {
                    return None;
                }
                Some(Some(match extents {
                    Some((low, high)) => (component_min(low, *min), component_max(high, *max)),
                    None => (*min, *max),
                }))
            })??;
        super::sheet::fitted_to(
            viewport,
            Vector2::new(extents.0.x, extents.0.y),
            Vector2::new(extents.1.x, extents.1.y),
        )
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
            // A closed spline, as chords.
            EntityType::Spline(spline) => spline_points(spline),
            EntityType::Region(region) => return region_clip_polygon(region),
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
        // An attribute stands in the space of the insert, but takes ByBlock
        // paint and the layer of a layer-0 attribute from it, like the block.
        for attribute in &insert.attributes {
            if !self.attribute_shows(attribute.flags.invisible) {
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
        // An xref nested in a faded one is not faded twice.
        let faded = Frame {
            opacity: child.opacity.min(self.xref_opacity),
            ..child.clone()
        };
        if let Some(record) = doc.block_records.get("*Model_Space") {
            let base = Transform::from_translation(doc.header.model_space_insertion_base * -1.0);
            self.draw_block_cells(insert_doc, insert, record, &base, &faded, transform, path);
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
            for plane in clip_depth_planes(insert_doc, insert, &to_world) {
                super::space_clip::clip_half_space(
                    &mut self.scene,
                    &self.patterns.elements,
                    super::space_clip::Marks {
                        strokes: stroke_from,
                        fills: fill_from,
                        glyphs: glyph_from,
                        pictures: picture_from,
                    },
                    &plane,
                );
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
        // A column of text has no baseline to stand on.
        if !self.runs_down(style_name, entity) {
            use_saved_baseline(&mut effective_label);
        }
        self.draw_placed_label(
            &effective_label,
            style_name,
            entity,
            frame,
            anchor_transform,
            glyph_transform,
            source,
        );
    }

    /// A TEXT, ATTRIB or ATTDEF: its points are in the object coordinate
    /// system of its normal, which goes into the transform.
    fn draw_ocs_label(
        &mut self,
        label: &super::text_draw::GlyphLabel<'_>,
        style_name: &str,
        entity: &EntityType,
        frame: &Frame,
        transform: &Transform,
        source: EntityRef,
    ) {
        let normal = label.normal;
        if normal.length_squared() < 1e-18 || (normal.normalize() - Vector3::UNIT_Z).length() < 1e-9
        {
            self.draw_label(label, style_name, entity, frame, transform, source);
            return;
        }
        let plane = Transform::from_matrix(Matrix4::from_matrix3(Matrix3::arbitrary_axis(normal)))
            .then(transform);
        let flat = super::text_draw::GlyphLabel {
            normal: Vector3::UNIT_Z,
            ..*label
        };
        self.draw_label(&flat, style_name, entity, frame, &plane, source);
    }

    /// Whether an attribute shows, by its invisible flag and `ATTMODE`:
    /// 0 hides every attribute, 2 shows every one.
    fn attribute_shows(&self, invisible: bool) -> bool {
        match self.doc.header.attribute_visibility {
            0 => false,
            2 => true,
            _ => !invisible,
        }
    }

    /// One run of a laid-out MTEXT (see [`Self::layout_mtext_parts`]): a TEXT
    /// whose point, size, width and slant are final and whose style names
    /// the run's font.
    fn draw_run(
        &mut self,
        text: &Text,
        entity: &EntityType,
        frame: &Frame,
        transform: &Transform,
        source: EntityRef,
    ) {
        self.ensure_run_font(&text.style);
        let label = super::text_draw::GlyphLabel {
            text: &text.value,
            shape_number: None,
            insertion: text.insertion_point,
            alignment: text.insertion_point,
            use_alignment: false,
            height: text.height,
            rotation: text.rotation,
            width_factor: text.width_factor,
            oblique: text.oblique_angle,
            horizontal: 0,
            vertical: 0,
            normal: text.normal,
            backward: false,
            upside_down: false,
            lines: &[],
        };
        self.draw_placed_label(
            &label,
            &text.style,
            entity,
            frame,
            transform,
            transform,
            source,
        );
    }

    /// The font of a run of a laid-out MTEXT, under the run's style name
    /// (see [`run_style`]) in [`Self::fonts`]: the font a `\f` or `\F` code
    /// names ([`Self::run_font`]), or the font of the MTEXT's text style when
    /// the code names none that is found.
    fn ensure_run_font(&mut self, key: &str) {
        if self.fonts.contains_key(key) {
            return;
        }
        let Some((style, name, asks)) = run_style_parts(key) else {
            return;
        };
        let named = if name.is_empty() {
            None
        } else {
            let (bold, italic) = (asks.contains('b'), asks.contains('i'));
            self.run_font(name, bold, italic, asks.contains('t'))
        };
        let font = named.or_else(|| match self.font_for(style) {
            Some(FaceFont::Shape(font)) => Some(FaceFont::Shape(font.clone())),
            Some(FaceFont::TrueType(font)) => Some(FaceFont::TrueType(font.clone())),
            None => None,
        });
        self.fonts.insert(key.to_string(), font);
    }

    /// The font an MTEXT `\f` or `\F` code names, as AutoCAD writes them:
    /// `\fArial|b1|i0|c238|p34;` is a typeface with its bold and italic, and
    /// `\Fromans|c0;` or `\Fromans.shx;` an SHX font by its file.
    ///
    /// A name with a font file's extension is that file. A code that says
    /// bold, italic or pitch (`typeface`) is looked up as a family first, in
    /// the style it asks for ([`Self::ttf_face`] says how), then as a file of
    /// that name; any other code the other way round, so that `romans` is
    /// `romans.shx` and `Arial` is `arial.ttf`. A family that lacks the style
    /// asked for gives its nearest face: AutoCAD emboldens or slants the
    /// regular one itself, which glyphs from an atlas are not, so such a run
    /// is drawn regular. `None`, with the font listed as missing, when
    /// nothing is found: the run keeps the font of its text style.
    fn run_font(
        &mut self,
        name: &str,
        bold: bool,
        italic: bool,
        typeface: bool,
    ) -> Option<FaceFont> {
        let lower = name.to_ascii_lowercase();
        let is_file = super::fonts::is_ttf_name(&lower)
            || lower.ends_with(".shx")
            || lower.ends_with(".shp");
        if is_file {
            let found = self.named_font(name).map(|(_, font)| font);
            if found.is_none() {
                self.note_missing_font(name);
            }
            return found;
        }
        if typeface {
            if let Some(face) = self.library.family_face(name, bold, italic) {
                return Some(FaceFont::TrueType(TtfRef::of(&face)));
            }
        }
        if let Some((_, font)) = self.named_font(name) {
            return Some(font);
        }
        self.ttf_face(name, bold, italic).map(FaceFont::TrueType)
    }

    /// True when a label of the style called `style_name` runs down the
    /// page: a TEXT, ATTRIB or ATTDEF of a text style flagged vertical, or a
    /// run of an MTEXT laid out in columns, whose font is an SHX font with
    /// vertical forms. A TrueType font is drawn along its baseline whatever
    /// the style says: the `@` families that turn their glyphs are not read.
    fn runs_down(&mut self, style_name: &str, entity: &EntityType) -> bool {
        let asked = match run_style_parts(style_name) {
            Some((_, _, asks)) => asks.contains('v'),
            None => {
                matches!(
                    entity,
                    EntityType::Text(_)
                        | EntityType::AttributeEntity(_)
                        | EntityType::AttributeDefinition(_)
                ) && super::style::text_style(self.doc, style_name)
                    .is_some_and(|style| style.is_vertical)
            }
        };
        asked
            && matches!(
                self.font_for(style_name),
                Some(FaceFont::Shape(font)) if font.has_vertical_forms()
            )
    }

    /// What `text` measures in the font cached under `key`, in text heights
    /// at width factor 1: the advance of each character, and the highest and
    /// lowest ink. An SHX font draws the string with one pen, as the label
    /// that shows it will.
    fn text_extent(&mut self, key: &str, text: &str) -> super::mtext_layout::Extent {
        self.ensure_run_font(key);
        let mut extent = super::mtext_layout::Extent::default();
        let ttf = match self.font_for(key) {
            None => None,
            Some(FaceFont::Shape(_)) => {
                // Measured as it is drawn: a character the fonts lack takes
                // its stand-in's room ([`Self::shx_run`]).
                let Some((run, above)) = self.shx_run(key, text) else {
                    return extent;
                };
                for glyph in run.glyphs {
                    extent.advances.push(glyph.advance.x / above);
                    let stood = glyph.ink.map(|[_, bottom, _, top]| [bottom, top]);
                    let ink = glyph.chains.iter().flatten().map(|point| point.y);
                    for y in ink.chain(stood.into_iter().flatten()) {
                        extent.top = extent.top.max(y / above);
                        extent.bottom = extent.bottom.min(y / above);
                    }
                }
                return extent;
            }
            Some(FaceFont::TrueType(font)) => Some(font.clone()),
        };
        #[cfg(feature = "render")]
        if let Some(face) = ttf.and_then(|font| self.ttf_font(&font)) {
            let (advances, ink) = ttf_extent(face, text);
            extent.advances = advances;
            if let Some((low, high)) = ink.span {
                extent.top = extent.top.max(high);
                extent.bottom = extent.bottom.min(low);
            }
            return extent;
        }
        #[cfg(not(feature = "render"))]
        let _ = ttf;
        let mut one = [0_u8; 4];
        extent.advances = text
            .chars()
            .map(|ch| crate::entities::text::estimated_width_in_heights(ch.encode_utf8(&mut one)))
            .collect();
        extent
    }

    /// How far each character of `text` moves the pen down the page in the
    /// font cached under `key`, in text heights. A font without vertical
    /// forms gives a line pitch a character.
    fn text_drops(&mut self, key: &str, text: &str) -> Vec<f64> {
        self.ensure_run_font(key);
        match self.font_for(key) {
            Some(FaceFont::Shape(font)) if font.has_vertical_forms() => {
                let above = font.above();
                let run = font.run(text, true);
                run.glyphs
                    .iter()
                    .map(|glyph| -glyph.advance.y / above)
                    .collect()
            }
            _ => text.chars().map(|_| 5.0 / 3.0).collect(),
        }
    }

    /// True when `mtext` is laid out in columns of characters: its drawing
    /// direction is top to bottom, or by a text style flagged vertical, and
    /// the font of its style is an SHX font with vertical forms.
    fn mtext_runs_down(&mut self, mtext: &crate::entities::MText) -> bool {
        use crate::entities::DrawingDirection;
        let asked = match mtext.drawing_direction {
            DrawingDirection::TopToBottom => true,
            DrawingDirection::ByStyle => super::style::text_style(self.doc, &mtext.style)
                .is_some_and(|style| style.is_vertical),
            DrawingDirection::LeftToRight => false,
        };
        asked
            && matches!(
                self.font_for(&mtext.style),
                Some(FaceFont::Shape(font)) if font.has_vertical_forms()
            )
    }

    /// `mtext` laid out with the fonts its runs are drawn in.
    fn laid_out(&mut self, mtext: &crate::entities::MText) -> super::mtext_layout::Layout {
        let style = super::style::text_style(self.doc, &mtext.style);
        let defaults = super::mtext_layout::StyleDefaults {
            width_factor: style
                .map(|style| style.width_factor.abs())
                .filter(|factor| *factor > 0.0)
                .unwrap_or(1.0),
            oblique: style.map_or(0.0, |style| style.oblique_angle),
            down: self.mtext_runs_down(mtext),
        };
        let mut measure = RunMeasure {
            compiler: self,
            style: &mtext.style,
            down: defaults.down,
            fonts: Vec::new(),
            known: HashMap::new(),
        };
        super::mtext_layout::layout(mtext, defaults, &mut measure)
    }

    /// The label as it stands, the style's defaults already in it.
    /// `style_name` is the key of its font in [`Self::fonts`]: a text
    /// style's name, or the style name of an MTEXT run.
    #[expect(
        clippy::too_many_arguments,
        reason = "the label, its font and the two transforms a linetype mark is placed with"
    )]
    fn draw_placed_label(
        &mut self,
        label: &super::text_draw::GlyphLabel<'_>,
        style_name: &str,
        entity: &EntityType,
        frame: &Frame,
        anchor_transform: &Transform,
        glyph_transform: &Transform,
        source: EntityRef,
    ) {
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
        let down = self.runs_down(style_name, entity);
        let produced = match self.font_for(style_name) {
            None => None,
            Some(FaceFont::Shape(_)) => {
                // A character no font of the style has a shape for draws
                // from the fallback font, where it has one; else the font's
                // question mark, or nothing (CJK text under the stroke font
                // that stands in for a missing SHX or big font): reported
                // below so a viewer can tell.
                let placed = self.place_shx_label(style_name, label, down);
                if let Some((placed, _)) = &placed {
                    lacks_glyphs = label.shape_number.is_none() && placed.missing;
                }
                placed.map(|(placed, face)| PreparedLabel::Strokes(placed, face))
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
            PreparedLabel::Strokes(placed, face) => {
                for chain in placed.strokes {
                    self.emit_plain(
                        &world(anchor_transform, chain),
                        &[],
                        std::sync::Arc::clone(&style),
                        source.clone(),
                    );
                }
                // Each run of TrueType stand-ins is a glyph run of the
                // fallback font, built as the run of a TrueType label is
                // below: it starts where the placement put it, on the
                // label's axes, and carries its slant and mirroring.
                let Some(face) = face.filter(|_| !placed.slots.is_empty()) else {
                    return;
                };
                self.note_memory_font(&face);
                let (turn, stretch, grow) = placed.fit;
                let width_factor = if label.width_factor == 0.0 {
                    1.0
                } else {
                    label.width_factor
                };
                let basis = Matrix3::arbitrary_axis(label.normal);
                let local_x = basis * (Matrix3::rotation_z(turn) * Vector3::UNIT_X);
                let local_y = basis * (Matrix3::rotation_z(turn) * Vector3::UNIT_Y);
                let axis_x = glyph_transform.apply_rotation(local_x);
                let axis_y = glyph_transform.apply_rotation(local_y);
                let scale_x = axis_x.length().max(1e-9);
                let scale_y = axis_y.length().max(1e-9);
                let normal = axis_x.cross(&axis_y);
                for slot in placed.slots {
                    let anchor = world(anchor_transform, vec![slot.start]);
                    self.scene.glyphs.push(super::scene::GlyphRun {
                        text: slot.text,
                        anchor: anchor.first().copied().unwrap_or(slot.start),
                        rotation: 0.0,
                        height: label.height * grow * scale_y,
                        width_factor: width_factor * stretch / grow * scale_x / scale_y,
                        horizontal: 0,
                        vertical: 0,
                        normal: if normal.length_squared() > 1e-18 {
                            normal * (1.0 / normal.length())
                        } else {
                            Vector3::UNIT_Z
                        },
                        axis_x: axis_x * (1.0 / scale_x),
                        axis_y: axis_y * (1.0 / scale_y),
                        oblique: label.oblique,
                        backward: label.backward,
                        upside_down: label.upside_down,
                        font: face.name.clone(),
                        font_path: face.path.clone(),
                        rgb: style.rgb,
                        aci7: style.aci7,
                        opacity: style.opacity,
                        source: source.clone(),
                        order: 0,
                    });
                }
            }
            // A run without text shows nothing; a shape number has no
            // TrueType glyph either.
            PreparedLabel::TrueType(_) if label.text.is_empty() => {}
            PreparedLabel::TrueType(font) => {
                self.note_memory_font(&font);
                // The atlas sets the characters of a run from left to right.
                let shown = super::text_draw::display_order(label.text);
                // The run's glyphs are rasterised later, an em of
                // `height / cap_ratio` high: measured the same way here.
                #[cfg(feature = "render")]
                let (advances, ink) = self
                    .ttf_font(&font)
                    .map(|face| ttf_extent(face, &shown))
                    .unwrap_or_default();
                #[cfg(not(feature = "render"))]
                let (advances, ink): (Vec<f64>, super::text_draw::Ink) = Default::default();
                if !label.lines.is_empty() {
                    // Its lines are strokes, measured with the advances the
                    // atlas uses.
                    for chain in super::text_draw::place_lines(label, &advances, ink) {
                        self.emit_plain(
                            &world(anchor_transform, chain),
                            &[],
                            std::sync::Arc::clone(&style),
                            source.clone(),
                        );
                    }
                }
                let width_factor = if label.width_factor == 0.0 {
                    1.0
                } else {
                    label.width_factor
                };
                let natural = advances.iter().sum::<f64>() * width_factor.abs();
                // Aligned and fit text starts at its first point and is
                // stretched to the second; the renderer of the run justifies
                // centred, right and top text itself, from the fields below.
                let fit = super::text_draw::fit_between(label, natural * label.height);
                let (turn, stretch, grow) = fit.unwrap_or((label.rotation, 1.0, 1.0));
                let mut horizontal = label.horizontal;
                let mut vertical = label.vertical;
                let mut rise = 0.0;
                if matches!(horizontal, 3 | 5) {
                    horizontal = 0;
                } else if !label.backward && !label.upside_down {
                    // Middle centres the ink and bottom stands on the
                    // descenders: both need the font, so they are settled
                    // here and the run is left on its baseline.
                    let (_, shift) = super::text_draw::justify(label, natural, 1.0, ink);
                    if horizontal == 4 {
                        (horizontal, vertical, rise) = (1, 0, shift);
                    } else if vertical == 1 {
                        (vertical, rise) = (0, shift);
                    }
                }
                let basis = Matrix3::arbitrary_axis(label.normal);
                let local_x = basis * (Matrix3::rotation_z(turn) * Vector3::UNIT_X);
                let local_y = basis * (Matrix3::rotation_z(turn) * Vector3::UNIT_Y);
                let anchor = world(
                    anchor_transform,
                    vec![
                        if label.use_alignment
                            && fit.is_none()
                            && !matches!(label.horizontal, 3 | 5)
                        {
                            label.alignment
                        } else {
                            label.insertion
                        } + local_y * (rise * label.height),
                    ],
                );
                let axis_x = glyph_transform.apply_rotation(local_x);
                let axis_y = glyph_transform.apply_rotation(local_y);
                let scale_x = axis_x.length().max(1e-9);
                let scale_y = axis_y.length().max(1e-9);
                self.scene.glyphs.push(super::scene::GlyphRun {
                    text: shown.into_owned(),
                    anchor: anchor.first().copied().unwrap_or(label.insertion),
                    rotation: 0.0,
                    height: label.height * grow * scale_y,
                    width_factor: label.width_factor * stretch / grow * scale_x / scale_y,
                    horizontal,
                    vertical,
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
        if !self.ttf_fonts.contains_key(&font.name) {
            let parsed = self.library.ttf(&font.file, font.index);
            self.ttf_fonts.insert(font.name.clone(), parsed);
        }
        self.ttf_fonts.get(&font.name)?.as_deref()
    }

    /// Record the bytes of a TrueType face that glyph runs rely on in
    /// [`Scene::fonts`](super::Scene::fonts), whether they were given in
    /// memory or read from a folder: the same shared bytes the face was
    /// parsed from.
    fn note_memory_font(&mut self, font: &TtfRef) {
        if self.scene.fonts.iter().any(|(name, _)| *name == font.name) {
            return;
        }
        if let Some(bytes) = self.library.bytes(&font.file) {
            self.scene.fonts.push((font.name.clone(), bytes));
        }
    }

    /// The TrueType face of `family` in the style asked for, for a run that
    /// names its font itself, as an MTEXT `\fArial|b1|i0|c238|p34;` does.
    ///
    /// The family is looked up in the `name` tables of the TrueType, OpenType
    /// and collection files of the font library: by family name, then by
    /// typographic family name, the face nearest in weight and slant; a
    /// legacy code page name (`Arial CE`) is its base family. A family that
    /// is not there is listed in [`Scene::missing_fonts`](super::Scene) and
    /// replaced by one with the same advances (Arial by Liberation Sans, and
    /// so on), which [`Scene::font_substitutions`](super::Scene) then names.
    /// `None` when neither is there: the caller keeps the style's font.
    ///
    /// The face is used like a style's: [`Self::ttf_font`] gives its metrics,
    /// [`Self::note_memory_font`] records its bytes for the scene, and a
    /// glyph run names it by `name` and `path`.
    fn ttf_face(&mut self, family: &str, bold: bool, italic: bool) -> Option<TtfRef> {
        if let Some(face) = self.library.family_face(family, bold, italic) {
            return Some(TtfRef::of(&face));
        }
        self.family_stand_in(family, bold, italic, None, family)
    }

    /// What stands in for `family`, which the library does not hold: a family
    /// with the same advances, then one of the generic kind `generic`. The
    /// font is listed as missing, and as replaced, under the name `asked`.
    fn family_stand_in(
        &mut self,
        family: &str,
        bold: bool,
        italic: bool,
        generic: Option<super::fonts::Generic>,
        asked: &str,
    ) -> Option<TtfRef> {
        self.note_missing_font(asked);
        let face = match self.library.alike_face(family, bold, italic) {
            Some(face) => face,
            None => self.library.generic_face(generic?, bold, italic)?,
        };
        self.note_substitution(asked, &face.file);
        Some(TtfRef::of(&face))
    }

    fn note_missing_font(&mut self, requested: &str) {
        let name = lower_file_name(requested);
        if !name.is_empty() && !self.scene.missing_fonts.contains(&name) {
            self.scene.missing_fonts.push(name);
        }
    }

    fn note_substitution(&mut self, requested: &str, used: &str) {
        let pair = (lower_file_name(requested), used.to_string());
        if !pair.0.is_empty() && !self.scene.font_substitutions.contains(&pair) {
            self.scene.font_substitutions.push(pair);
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
        let Some(style) = super::style::text_style(doc, style_name) else {
            // A missing shape style must not borrow the stroke font: its
            // numbers mean something else there.
            return (!style_name.starts_with('\u{0}'))
                .then(|| FaceFont::Shape(super::stroke_font::font()));
        };
        if style.is_shape_file {
            // Never replaced, for the same reason.
            let font = self
                .library
                .locate(&style.font_file)
                .and_then(|file| self.library.shx(&file.name));
            if font.is_none() {
                self.note_missing_font(&style.font_file);
            }
            return font.map(|font| FaceFont::Shape(super::shx::ShapeFont::shapes(font)));
        }
        Some(self.text_style_font(style))
    }

    /// The font of a text style: the one it names, or what stands in for it.
    ///
    /// The style's file name goes through the font map first. A TrueType
    /// style is found by its family and its bold and italic bits, in the file
    /// it names when that file is the family, else in the library's index;
    /// any other by its file name. What is not found is listed as missing
    /// and replaced, in this order: a TrueType family by one with the same
    /// advances, then by one of the generic kind its pitch-and-family byte
    /// names; any font by the fallback font; and at last by the built-in
    /// stroke font. An SHX font is paired with the style's big font.
    fn text_style_font(&mut self, style: &crate::tables::TextStyle) -> FaceFont {
        use super::fonts::{family_of_file, mapped, Generic};
        let (bold, italic) = bold_italic(style.true_type_font_flags);
        let family = style.true_type_font.trim();
        let map = self.font_map;
        let substitute = mapped(map, &style.font_file).or_else(|| mapped(map, family));
        let file = substitute.unwrap_or(&style.font_file).trim();
        let lower = lower_file_name(file);
        let shx_named = lower.ends_with(".shx") || lower.ends_with(".shp");
        // The family of a mapped font is the old font's, not the new one's.
        let family = if substitute.is_some() { "" } else { family };
        let truetype = |face: TtfRef| (face.file.clone(), FaceFont::TrueType(face));
        let by_family = |this: &mut Self| {
            (!family.is_empty())
                .then(|| this.exact_family(file, family, bold, italic))
                .flatten()
                .map(truetype)
        };
        // The file that draws the style, and the font in it.
        let mut found = None;
        if !shx_named {
            found = by_family(self);
        }
        if found.is_none() {
            found = self.named_font(file);
        }
        if found.is_none() && shx_named {
            found = by_family(self);
        }
        let asked = if style.font_file.trim().is_empty() {
            style.true_type_font.as_str()
        } else {
            style.font_file.as_str()
        };
        if found.is_none() {
            for name in [&style.font_file, &style.true_type_font] {
                self.note_missing_font(name);
            }
            // A TrueType file named without its family is known by its name.
            let known = family_of_file(&lower).filter(|_| family.is_empty());
            let wanted = match known {
                Some((family, bold, italic)) => Some((family, bold, italic)),
                None => (!family.is_empty()).then_some((family, bold, italic)),
            };
            if let Some((family, bold, italic)) = wanted {
                let generic = Generic::of_pitch_and_family(style.true_type_font_flags)
                    .filter(|_| known.is_none());
                found = self
                    .family_stand_in(family, bold, italic, generic, asked)
                    .map(truetype);
            }
            if found.is_none() {
                found = self.fallback_face();
                // A style that names a fallback-only file does not find it
                // and is drawn by it as the fallback font: not listed as
                // replaced by itself.
                if let Some((used, _)) = found.as_ref().filter(|(used, _)| *used != lower) {
                    self.note_substitution(asked, used);
                }
            }
        } else if let (Some((used, _)), Some(_)) = (&found, substitute) {
            self.note_substitution(asked, used);
        }
        let font = found.map_or_else(|| FaceFont::Shape(super::stroke_font::font()), |found| found.1);
        match font {
            FaceFont::Shape(font) => FaceFont::Shape(self.with_big_font(font, style)),
            FaceFont::TrueType(_) => font,
        }
    }

    /// The face of `family` in the style asked for, when the library has the
    /// family itself: in the file the style names when one of its faces is
    /// that family in that style, which spares reading the names of every
    /// font, else in the index of all of them.
    fn exact_family(
        &mut self,
        file: &str,
        family: &str,
        bold: bool,
        italic: bool,
    ) -> Option<TtfRef> {
        let wanted = super::fonts::family_names(family);
        let named = self.library.locate(file).and_then(|found| {
            let faces = self.library.faces_of(&found.name);
            faces
                .iter()
                .find(|face| {
                    wanted.iter().any(|name| face.families.contains(name))
                        && face.is_bold() == bold
                        && face.italic == italic
                })
                .cloned()
        });
        named
            .or_else(|| self.library.family_face(family, bold, italic))
            .map(|face| TtfRef::of(&face))
    }

    /// The file a style calls `file`, by its name in the library, and the
    /// font in it: the first face of a TrueType, OpenType or collection file,
    /// or an SHX or SHP text font.
    fn named_font(&mut self, file: &str) -> Option<(String, FaceFont)> {
        self.named_font_with(file, false)
    }

    /// The fallback font ([`CompileOptions::fallback_font`]) and its file
    /// name, a fallback-only file of the library included
    /// ([`FontLibrary::add_fallback_file`](super::FontLibrary::add_fallback_file)).
    fn fallback_face(&mut self) -> Option<(String, FaceFont)> {
        let fallback = self.fallback_font?;
        self.named_font_with(fallback, true)
    }

    /// The fallback font when it is a TrueType face, with the characters it
    /// has: what draws a character no face of the library has. An SHX
    /// fallback font is not read for it.
    #[cfg(feature = "render")]
    fn fallback_truetype(&self) -> Option<(TtfRef, Coverage)> {
        let found = self.library.locate_with(self.fallback_font?, true)?;
        let face = TtfRef::of(self.library.faces_of(&found.name).first()?);
        let coverage = self.library.coverage(&face.file, face.index);
        Some((face, coverage))
    }

    /// [`Self::named_font`], finding fallback-only files when
    /// `fallback_only` is set.
    fn named_font_with(&mut self, file: &str, fallback_only: bool) -> Option<(String, FaceFont)> {
        let found = self.library.locate_with(file, fallback_only)?;
        let font = match self.library.faces_of(&found.name).first() {
            Some(face) => FaceFont::TrueType(TtfRef::of(face)),
            None => FaceFont::Shape(super::shx::ShapeFont::text(
                self.library.shx(&found.name)?,
                &found.name,
                &self.doc.header.code_page,
            )),
        };
        Some((found.name, font))
    }

    /// What draws the characters the SHX fonts of a style lack: the
    /// fallback font, when it is there. A TrueType fallback font stands in
    /// with the `render` feature only: without it no glyph can be measured.
    fn shx_stand_in(&mut self) -> Option<std::sync::Arc<ShxStandIn>> {
        if let Some(found) = &self.shx_stand_in {
            return found.clone();
        }
        let found = match self.fallback_face() {
            None => None,
            Some((_, FaceFont::Shape(font))) => Some(ShxStandIn::Shape(font)),
            #[cfg(feature = "render")]
            Some((_, FaceFont::TrueType(face))) => self.truetype_stand_in(face),
            #[cfg(not(feature = "render"))]
            Some((_, FaceFont::TrueType(_))) => None,
        }
        .map(std::sync::Arc::new);
        self.shx_stand_in = Some(found.clone());
        found
    }

    #[cfg(feature = "render")]
    fn truetype_stand_in(&mut self, face: TtfRef) -> Option<ShxStandIn> {
        self.ttf_font(&face)?;
        let font = self.ttf_fonts.get(&face.name)?.clone()?;
        let cap_ratio = super::ttf_metrics::cap_ratio(&font);
        Some(ShxStandIn::TrueType {
            face,
            font,
            cap_ratio,
        })
    }

    /// `text` drawn along the baseline with one pen in the SHX font cached
    /// under `key`, and the height of that font's capitals; `None` when the
    /// font is not an SHX font. A character the font lacks is what the
    /// fallback font gives for it ([`Self::shx_stand_in`]), as in the label
    /// that shows the text ([`Self::place_shx_label`]): whatever measures
    /// SHX text measures this run.
    fn shx_run(&mut self, key: &str, text: &str) -> Option<(super::shx::ShapeRun, f64)> {
        let plain = self.fallback_font.is_none();
        let Some(FaceFont::Shape(font)) = self.font_for(key) else {
            return None;
        };
        // Without a fallback font nothing stands in: the string is not
        // searched for what the font lacks.
        if plain || !font.lacks_glyphs(text) {
            return Some((font.run(text, false), font.above()));
        }
        let stand_in = self.shx_stand_in();
        let Some(FaceFont::Shape(font)) = self.font_for(key) else {
            return None;
        };
        let above = font.above();
        let run = font.run_with(text, false, &mut |ch| stand_in.as_deref()?.of(ch, above));
        Some((run, above))
    }

    /// `label` placed in the SHX font cached under `style_name`, a character
    /// the font lacks drawn by the fallback font where it has one, and the
    /// TrueType face that fills the slots of the placed label; `None` when
    /// the font is not an SHX font.
    ///
    /// A glyph run is set from left to right, so a text in which a TrueType
    /// stand-in draws a Hebrew letter is turned first, as the text of a
    /// TrueType label is
    /// ([`display_order`](super::text_draw::display_order)). The rule: the
    /// text is turned whole or not at all. It is turned only when such a
    /// letter is in fact drawn by the stand-in, not when the fallback font
    /// lacks it too or is an SHX font; once it is, the letters the SHX font
    /// draws itself are turned with it, since a line half in the order it
    /// is read and half in the order it is shown would put neither where it
    /// belongs. A text whose Hebrew the SHX fonts draw all of stays as it
    /// is stored, as before.
    ///
    /// A font that drew characters of another is listed in
    /// [`Scene::font_substitutions`](super::Scene::font_substitutions).
    fn place_shx_label(
        &mut self,
        style_name: &str,
        label: &super::text_draw::GlyphLabel<'_>,
        down: bool,
    ) -> Option<(super::text_draw::Placed, Option<TtfRef>)> {
        use super::text_draw::{display_order, is_hebrew, place_label_with};
        let plain = label.shape_number.is_some() || self.fallback_font.is_none();
        let Some(FaceFont::Shape(font)) = self.font_for(style_name) else {
            return None;
        };
        if plain || !font.lacks_glyphs(label.text) {
            return Some((place_label_with(font, label, down, &mut |_| None), None));
        }
        let stand_in = self.shx_stand_in();
        let face = stand_in.as_deref().and_then(ShxStandIn::face);
        let Some(FaceFont::Shape(font)) = self.font_for(style_name) else {
            return None;
        };
        let above = font.above();
        let turned = face.is_some()
            && !(down && font.has_vertical_forms())
            && label.text.chars().any(|ch| {
                is_hebrew(ch)
                    && !font.has_char(ch)
                    && stand_in.as_deref().is_some_and(|other| other.of(ch, above).is_some())
            });
        let shown = if turned {
            display_order(label.text)
        } else {
            std::borrow::Cow::Borrowed(label.text)
        };
        let label = super::text_draw::GlyphLabel {
            text: &shown,
            ..*label
        };
        let placed = place_label_with(font, &label, down, &mut |ch| {
            stand_in.as_deref()?.of(ch, above)
        });
        if let (true, Some(other)) = (placed.stood_in, stand_in.as_deref()) {
            // Under the name of the font that lacked them, as the face that
            // draws single characters of a TrueType run is listed.
            let lacking = font.file().to_string();
            self.note_substitution(&lacking, other.name());
        }
        Some((placed, face.cloned()))
    }

    /// `font` beside the big font the style names, when that file is there
    /// and is one.
    fn with_big_font(
        &mut self,
        font: super::shx::ShapeFont,
        style: &crate::tables::TextStyle,
    ) -> super::shx::ShapeFont {
        if style.big_font_file.trim().is_empty() {
            return font;
        }
        let found = self.library.locate(&style.big_font_file);
        let big = found
            .as_ref()
            .and_then(|found| self.library.shx(&found.name));
        match (found, big) {
            (Some(found), Some(big)) => {
                font.with_big(big, &found.name, &self.doc.header.code_page)
            }
            _ => {
                self.note_missing_font(&style.big_font_file);
                font
            }
        }
    }

    /// Splits each TrueType run whose face lacks some of its characters, so
    /// that another face of the library that has them draws those: the
    /// nearest one, a face of the same family before one with the same
    /// advances, before one of the same generic kind, before any other
    /// ([`FontLibrary::face_with_char`](super::FontLibrary)). The run stays
    /// whole when no face has them, and is then listed in
    /// [`Scene::fallbacks`](super::Scene::fallbacks).
    ///
    /// The pieces are placed with the advances the atlas uses, so the text
    /// keeps its justification. Its width was laid out with the first face
    /// alone, so a piece of another face may be wider or narrower than the
    /// room the layout left for it.
    #[cfg(feature = "render")]
    fn cover_glyph_runs(&mut self) {
        if self.scene.glyphs.is_empty() {
            return;
        }
        let runs = std::mem::take(&mut self.scene.glyphs);
        let mut out = Vec::with_capacity(runs.len());
        let mut coverage: HashMap<String, std::sync::Arc<[(u32, u32)]>> = HashMap::new();
        // The last resort for a character no face of the library has: the
        // fallback font, a fallback-only one included. Looked for when the
        // first such character turns up.
        let mut fallback: Option<Option<(TtfRef, Coverage)>> = None;
        for run in runs {
            let (file, index) = split_face_key(&run.font);
            let own = std::sync::Arc::clone(
                coverage
                    .entry(run.font.clone())
                    .or_insert_with(|| self.library.coverage(file, index)),
            );
            let lacking = |ch: char| {
                !ch.is_whitespace() && !ch.is_control() && !super::fonts::covers(&own, ch)
            };
            // A face whose characters cannot be read says nothing.
            if own.is_empty() || !run.text.chars().any(lacking) {
                out.push(run);
                continue;
            }
            let faces = self.library.faces_of(file);
            let own_entry = faces.get(index as usize);
            let own_face = TtfRef {
                name: run.font.clone(),
                path: run.font_path.clone(),
                file: file.to_string(),
                index,
            };
            let mut pieces: Vec<(TtfRef, String)> = Vec::new();
            let mut uncovered = false;
            for ch in run.text.chars() {
                let face = if lacking(ch) {
                    let other = self
                        .library
                        .face_with_char(ch, own_entry)
                        .map(|face| TtfRef::of(&face))
                        .or_else(|| {
                            fallback
                                .get_or_insert_with(|| self.fallback_truetype())
                                .as_ref()
                                .filter(|(face, has)| {
                                    face.name != run.font && super::fonts::covers(has, ch)
                                })
                                .map(|(face, _)| face.clone())
                        });
                    uncovered |= other.is_none();
                    other.unwrap_or_else(|| own_face.clone())
                } else {
                    // White space stays with what is before it.
                    match pieces.last() {
                        Some((last, _)) if ch.is_whitespace() => last.clone(),
                        _ => own_face.clone(),
                    }
                };
                match pieces.last_mut() {
                    Some((last, text)) if last.name == face.name => text.push(ch),
                    _ => pieces.push((face, ch.to_string())),
                }
            }
            if uncovered && !self.scene.fallbacks.iter().any(|entry| entry.source == run.source) {
                let kind = self
                    .doc
                    .get_entity(run.source.handle)
                    .map_or("Text", kind_of);
                self.scene.fallbacks.push(FallbackEntry {
                    kind: kind.to_string(),
                    source: run.source.clone(),
                });
            }
            if pieces.len() < 2 && pieces.first().is_none_or(|(face, _)| face.name == run.font) {
                out.push(run);
                continue;
            }
            // Advances in ems, as the atlas adds them up.
            let mut widths = Vec::with_capacity(pieces.len());
            for (face, text) in &pieces {
                self.note_memory_font(face);
                if face.name != run.font {
                    let from = run.font.clone();
                    self.note_substitution(&from, &face.name);
                }
                let width = self.ttf_font(face).map_or(0.0, |font| {
                    text.chars()
                        .map(|ch| f64::from(font.metrics(ch, 1.0).advance_width))
                        .sum::<f64>()
                });
                widths.push(width * run.width_factor.abs() * run.height);
            }
            let total: f64 = widths.iter().sum();
            let mut along = match run.horizontal {
                1 | 4 => -total * 0.5,
                2 => -total,
                _ => 0.0,
            };
            let axis_x = if run.axis_x.length_squared() > 1e-12 {
                run.axis_x
            } else {
                Matrix3::arbitrary_axis(run.normal)
                    * (Matrix3::rotation_z(run.rotation) * Vector3::UNIT_X)
            };
            for ((face, text), width) in pieces.into_iter().zip(widths) {
                let shift = if run.backward { -along } else { along };
                out.push(super::scene::GlyphRun {
                    text,
                    anchor: run.anchor + axis_x * shift,
                    horizontal: 0,
                    font: face.name,
                    font_path: face.path,
                    ..run.clone()
                });
                along += width;
            }
        }
        self.scene.glyphs = out;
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
            let start = ink.insertion_point.dot(&u);
            runs.push((
                ink.insertion_point.dot(&v),
                start,
                start + self.text_advance(&ink),
            ));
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
        if self.draw_annotation(entity, frame, transform, path, &source) {
            return;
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
            EntityType::MultiLeader(leader) => self.mleader_parts(leader),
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

    /// Replaces the parts EXPLODE makes of `mtext` by the MTEXT as it is
    /// displayed (see [`super::mtext_layout`]): a TEXT for each run, a LINE
    /// for each underline, overline, strike-through and fraction bar. The
    /// TEXTs are drawn by [`Self::draw_run`].
    fn layout_mtext_parts(&mut self, mtext: &crate::entities::MText, parts: &mut Vec<EntityType>) {
        let layout = self.laid_out(mtext);
        let (x_axis, y_axis) = mtext_text_axes(mtext);
        let basis = Matrix3::arbitrary_axis(mtext.normal);
        // The direction of the text in the plane of its normal.
        let rotation = x_axis
            .dot(&(basis * Vector3::UNIT_Y))
            .atan2(x_axis.dot(&(basis * Vector3::UNIT_X)));
        let at = |x: f64, y: f64| mtext.insertion_point + x_axis * x + y_axis * y;
        let common = crate::entities::modification::explode::inherit_common(&mtext.common);
        let painted = |color: Option<crate::types::Color>| {
            let mut common = common.clone();
            if let Some(color) = color {
                common.color = color;
            }
            common
        };
        parts.clear();
        for run in layout.runs {
            parts.push(EntityType::Text(Box::new(Text {
                common: painted(run.color),
                value: run.text,
                insertion_point: at(run.x, run.y),
                alignment_point: None,
                height: run.height,
                // A column runs the way its rotation points: down the MTEXT.
                rotation: if run.down {
                    rotation - std::f64::consts::FRAC_PI_2
                } else {
                    rotation
                },
                width_factor: run.width_factor,
                oblique_angle: run.oblique,
                style: run_style(&mtext.style, run.font.as_ref(), run.down),
                horizontal_alignment: crate::entities::TextHorizontalAlignment::Left,
                vertical_alignment: crate::entities::TextVerticalAlignment::Baseline,
                normal: mtext.normal,
                thickness: 0.0,
                generation_flags: 0,
            })));
        }
        for rule in layout.rules {
            let mut line = crate::entities::Line::from_points(
                at(rule.from[0], rule.from[1]),
                at(rule.to[0], rule.to[1]),
            );
            line.common = painted(rule.color);
            // Text is drawn solid whatever the linetype of its entity.
            line.common.linetype = "Continuous".to_string();
            line.common.linetype_handle = None;
            parts.push(EntityType::Line(line));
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
        self.ensure_run_font(&text.style);
        // A column of a vertical MTEXT has no baseline to measure along.
        if run_style_parts(&text.style).is_some_and(|(_, _, asks)| asks.contains('v')) {
            return None;
        }
        let height = text.height.abs();
        let width_factor = self.width_factor_of(text);
        let mut ink = [f64::MAX, f64::MAX, f64::MIN, f64::MIN];
        let mut add = |left: f64, bottom: f64, right: f64, top: f64| {
            ink = [ink[0].min(left), ink[1].min(bottom), ink[2].max(right), ink[3].max(top)];
        };
        #[cfg(feature = "render")]
        let mut pen = 0.0;
        let cap = self.cap_ratio(&text.style);
        let ttf = match self.font_for(&text.style)? {
            FaceFont::TrueType(font) => Some(font.clone()),
            FaceFont::Shape(_) => None,
        };
        let Some(font) = ttf else {
            // The ink of what is drawn: a stand-in's, not the question
            // mark's, for a character the font lacks.
            let (run, above) = self.shx_run(&text.style, &text.value)?;
            let y = height / above;
            let x = y * width_factor;
            for glyph in run.glyphs {
                for p in glyph.chains.iter().flatten() {
                    add(p.x * x, p.y * y, p.x * x, p.y * y);
                }
                if let Some([left, bottom, right, top]) = glyph.ink {
                    add(left * x, bottom * y, right * x, top * y);
                }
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
            let _ = (cap, font);
            None
        }
    }

    /// The width and height of the ink of `mtext`, laid out as it is drawn.
    fn mtext_ink_size(&mut self, mtext: &crate::entities::MText) -> Option<(f64, f64)> {
        let mut parts = Vec::new();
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
            let x = relative.dot(&x_axis);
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
        let layout = self.laid_out(mtext);
        if layout.runs.is_empty() {
            return;
        }
        // The box of the laid-out text: from the top of the first line to
        // the lowest ink of the last, as wide as the defined width.
        let [left, bottom, right, top] = layout.bounds;
        let (mut min, mut max) = ([left, bottom], [right, top]);
        if mtext.rectangle_width <= 0.0 {
            // Without a defined width the box goes round the ink sideways:
            // not round a letter's side bearings.
            let mut sides = [f64::MAX, f64::MIN];
            for part in parts {
                let EntityType::Text(text) = part else {
                    continue;
                };
                let x = (text.insertion_point - mtext.insertion_point).dot(&x_axis);
                if let Some(ink) = self.ink_box(text) {
                    sides = [sides[0].min(x + ink[0]), sides[1].max(x + ink[2])];
                }
            }
            if sides[0] <= sides[1] {
                (min[0], max[0]) = (sides[0], sides[1]);
            }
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
        self.ensure_run_font(style);
        match self.font_for(style) {
            #[cfg(feature = "render")]
            Some(FaceFont::TrueType(font)) => {
                let font = font.clone();
                self.ttf_font(&font)
                    .map_or(1.0, super::ttf_metrics::cap_ratio)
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

    /// The width `text` is drawn at: the advances of its font at the text
    /// height, a TrueType em being `height / cap_ratio` high.
    fn text_advance(&mut self, text: &Text) -> f64 {
        let height = text.height.abs();
        if height <= 1e-12 {
            return 0.0;
        }
        self.ensure_run_font(&text.style);
        let width_factor = self.width_factor_of(text);
        let fallback =
            crate::entities::text::estimated_width_in_heights(&text.value) * height * width_factor;
        let Some(face) = self.font_for(&text.style) else {
            return fallback;
        };
        match face {
            // With the stand-ins of the characters the font lacks.
            FaceFont::Shape(_) => self
                .shx_run(&text.style, &text.value)
                .map_or(fallback, |(run, above)| {
                    run.end.x * height / above * width_factor
                }),
            #[cfg(not(feature = "render"))]
            FaceFont::TrueType(_) => fallback,
            #[cfg(feature = "render")]
            FaceFont::TrueType(font) => {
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
                    / super::ttf_metrics::cap_ratio(font)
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
        if !self.per_segment || lengths.is_empty() {
            self.scene.dash_vertices += emit_chain(
                &mut self.scene.strokes,
                points,
                &lengths,
                style,
                source.clone(),
                path,
                whole.then_some(&mut self.patterns),
            );
            let length = polyline_length(points);
            self.place_complex(points, length, &marks, entity, frame, source);
            return;
        }
        // Without linetype generation each segment of a polyline is a curve
        // of its own for the pattern. Segments too short for it are
        // continuous: those that follow each other stay one stroke, so that
        // a polyline of many short segments does not become as many strokes.
        let mut solid: Vec<Vector3> = Vec::new();
        for piece in points.windows(2) {
            if fit((piece[1] - piece[0]).length(), &lengths, false) == Fit::Continuous {
                if solid.is_empty() {
                    solid.push(piece[0]);
                }
                solid.push(piece[1]);
                continue;
            }
            let strokes = &mut self.scene.strokes;
            emit_chain(
                strokes,
                &std::mem::take(&mut solid),
                &[],
                std::sync::Arc::clone(&style),
                source.clone(),
                path,
                None,
            );
            self.scene.dash_vertices += emit_chain(
                strokes,
                piece,
                &lengths,
                std::sync::Arc::clone(&style),
                source.clone(),
                path,
                whole.then_some(&mut self.patterns),
            );
            let length = polyline_length(piece);
            self.place_complex(piece, length, &marks, entity, frame, source.clone());
        }
        emit_chain(
            &mut self.scene.strokes,
            &solid,
            &[],
            style,
            source,
            path,
            None,
        );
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

    /// Draw the texts and shapes of `marks` along `points`, the curve itself
    /// or its chords. `length` is the length the dashes are fitted on: that
    /// of the curve, which its chords fall a little short of.
    fn place_complex(
        &mut self,
        points: &[Vector3],
        length: f64,
        marks: &[super::style::PatternMark],
        entity: &EntityType,
        frame: &Frame,
        source: EntityRef,
    ) {
        if !marks.iter().any(is_complex_mark) || points.len() < 2 || length <= 1e-12 {
            return;
        }
        // An arc length on the curve is the same share of its chords: the
        // marks stay with their dashes all along a long arc.
        let on_chords = polyline_length(points) / length;
        let elements: Vec<f64> = marks.iter().map(|mark| mark.length).collect();
        let closed = points.len() > 2 && is_loop(points[0], points[points.len() - 1], length);
        // Too dense or too short: `emit_chain` draws the curve continuous,
        // without marks.
        let (origin, stretch, repeats) = match fit(length, &elements, closed) {
            Fit::Continuous => return,
            Fit::Open { origin, repeats } => (origin, 1.0, repeats),
            Fit::Closed { stretch, repeats } => (0.0, stretch, repeats),
        };
        // A mark stands where its element ends: the linetype file writes it
        // after the dash or gap the pen has just passed, and its offsets
        // count from there.
        let mut cursor = origin;
        let place = |compiler: &mut Self, mark: &super::style::PatternMark, at: f64| {
            if !is_complex_mark(mark) || at < -1e-9 || at > length + 1e-9 {
                return;
            }
            let along = at.clamp(0.0, length) * on_chords;
            if let Some((position, tangent)) = point_along(points, along) {
                compiler.place_mark(position, tangent, mark, entity, frame, source.clone());
            }
        };
        for _ in 0..repeats {
            for mark in marks {
                cursor += mark.length.abs() * stretch;
                place(self, mark, cursor);
            }
        }
        // An open curve ends with the pattern's first element once more.
        if let (false, Some(first)) = (closed, marks.first()) {
            if first.length >= 0.0 {
                place(self, first, cursor + first.length);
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
        // The curve is already where it is drawn, so the mark is laid out
        // there too. Its size follows the dashes: `mark.scale` holds the
        // linetype scales and, in a viewport, the viewport scale or none
        // (PSLTSCALE); the inserts around the curve scale it as they scale
        // the dashes. The entity's transform is not applied again: it would
        // count the viewport scale twice.
        let height = mark.scale.abs().max(1e-6) * self.block_scale.abs().max(1e-9);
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
                    let width = self.text_advance(&measured);
                    let (sin, cos) = angle.sin_cos();
                    turned =
                        Vector3::new(cos, sin, 0.0) * width + Vector3::new(-sin, cos, 0.0) * height;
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
            &Transform::identity(),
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
        // Without linetype generation each segment of a polyline is a curve
        // of its own for the pattern. Segments too short for it are
        // continuous: those that follow each other stay one stroke.
        if self.per_segment && !lengths.is_empty() && curves.len() > 1 {
            let mut solid: Vec<Curve> = Vec::new();
            for curve in curves {
                let piece = std::slice::from_ref(curve);
                if fit(path_length(piece), &lengths, false) == Fit::Continuous {
                    solid.push(curve.clone());
                    continue;
                }
                let strokes = &mut self.scene.strokes;
                emit_curve_chain(
                    strokes,
                    &std::mem::take(&mut solid),
                    &[],
                    &[],
                    std::sync::Arc::clone(&style),
                    source.clone(),
                    DrawPath::Dedicated,
                    self.curve_samples,
                    None,
                );
                self.scene.dash_vertices += emit_curve_chain(
                    strokes,
                    piece,
                    &[],
                    &lengths,
                    std::sync::Arc::clone(&style),
                    source.clone(),
                    DrawPath::Dedicated,
                    self.curve_samples,
                    whole.then_some(&mut self.patterns),
                );
                if marks.iter().any(is_complex_mark) {
                    let along = curve_polyline(piece, &[]);
                    let length = path_length(piece);
                    self.place_complex(&along, length, &marks, entity, frame, source.clone());
                }
            }
            emit_curve_chain(
                &mut self.scene.strokes,
                &solid,
                &[],
                &[],
                style,
                source,
                DrawPath::Dedicated,
                self.curve_samples,
                None,
            );
            return;
        }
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
            // As `emit_curve_chain` measures it.
            let length = if curves.is_empty() {
                polyline_length(&along)
            } else {
                path_length(curves)
            };
            self.place_complex(&along, length, &marks, entity, frame, source);
        }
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
        self.per_segment = !poly.plinegen;
        if lw_has_bulge(poly) {
            let curves: Vec<Curve> = lwpolyline_curves(poly)
                .into_iter()
                .map(|curve| transform_curve(transform, curve))
                .collect();
            self.emit_analytic(&curves, &points, entity, frame, source);
        } else {
            self.emit_dedicated(&points, entity, frame, source);
        }
        self.per_segment = false;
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
        self.per_segment = poly.flags.bits() & PLINEGEN == 0;
        if polyline2d_has_bulge(poly) {
            let curves: Vec<Curve> = polyline2d_curves(poly)
                .into_iter()
                .map(|curve| transform_curve(transform, curve))
                .collect();
            self.emit_analytic(&curves, &points, entity, frame, source);
        } else {
            self.emit_dedicated(&points, entity, frame, source);
        }
        self.per_segment = false;
    }

    /// Draw a polyline with a width: the bands of its segments as one fill
    /// (their outlines with `FILLMODE` off), cut into the dashes of its
    /// linetype, and the segments without a width as lines.
    #[expect(clippy::too_many_arguments, reason = "the polyline's geometry and the usual drawing context")]
    fn draw_wide(
        &mut self,
        vertices: &[super::wide::WideVertex],
        center_line: impl FnOnce() -> (Vec<Curve>, Vec<Vector3>),
        closed: bool,
        plinegen: bool,
        place: &dyn Fn(Vector2) -> Vector3,
        transform: &Transform,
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
        // The dashes are measured in the polyline's own units: the pattern
        // lengths are those of the drawing, so the entity's scale is taken
        // out of them.
        let scale = {
            let (a, b) = (transform.apply(place(Vector2::ZERO)), transform.apply(place(Vector2::new(1.0, 0.0))));
            (b - a).length().max(1e-12)
        };
        // Decoration follows the same centre line as the corresponding thin
        // polyline. Only complex linetypes need its analytic arcs and samples.
        let marks = self.drawable_marks(marks);
        let (curves, samples) = if marks.iter().any(is_complex_mark) {
            let (curves, points) = center_line();
            let curves: Vec<Curve> = curves
                .into_iter()
                .map(|curve| transform_curve(transform, curve))
                .collect();
            (curves, world(transform, points))
        } else {
            (Vec::new(), Vec::new())
        };
        let marks = self.measured_marks(marks, || samples.clone(), entity, frame, &source);
        let lengths: Vec<f64> = marks.iter().map(|mark| mark.length / scale).collect();
        let patterned = lengths.iter().any(|length| length.abs() > 1e-12);
        let runs = |length: f64, loops: bool| -> Option<Vec<(f64, f64)>> {
            if fit(length, &lengths, loops) == Fit::Continuous {
                return None;
            }
            Some(
                fit_runs(length, &lengths, loops)
                    .into_iter()
                    .filter_map(|run| match run {
                        Run::Dash { start, end } => Some((start, end)),
                        // A dot has no length: a wide dot is nothing.
                        Run::Dot { .. } => None,
                    })
                    .collect(),
            )
        };
        let dashes = super::wide::Dashes {
            whole: plinegen,
            runs: &runs,
        };
        let geometry = super::wide::wide_geometry(vertices, closed, patterned.then_some(&dashes));
        let to_world = |point: Vector2| transform.apply(place(point));
        let finite = |points: &[Vector3]| points.iter().all(|point| point_is_finite(*point));
        if self.doc.header.fill_mode {
            let mut flat = Vec::new();
            for band in &geometry.bands {
                band.triangles(&mut flat);
            }
            let triangles: Vec<Vector3> = flat
                .as_chunks::<3>()
                .0
                .iter()
                .map(|triangle| triangle.map(to_world))
                .filter(|triangle| finite(triangle))
                .flatten()
                .collect();
            if triangles.len() >= 3 {
                self.emit_fill(&triangles, entity, frame, source.clone(), false);
            }
        }
        let style = self.styles.share(resolve_style(
            self.doc,
            entity.common(),
            frame,
            &self.visual,
            self.sheet,
        ));
        let mut lines: Vec<Vec<Vector2>> = geometry.hairlines;
        if !self.doc.header.fill_mode {
            lines.extend(geometry.bands.iter().map(super::wide::Band::outline));
        }
        for line in lines {
            let points: Vec<Vector3> = line.into_iter().map(to_world).collect();
            if finite(&points) {
                self.emit_plain(&points, &[], std::sync::Arc::clone(&style), source.clone());
            }
        }
        if !marks.iter().any(is_complex_mark) {
            return;
        }
        if plinegen || curves.len() <= 1 {
            self.place_complex(&samples, path_length(&curves), &marks, entity, frame, source);
        } else {
            for curve in &curves {
                let piece = std::slice::from_ref(curve);
                let along = curve_polyline(piece, &[]);
                self.place_complex(&along, path_length(piece), &marks, entity, frame, source.clone());
            }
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
            // A style that shows materials paints the faces it shades with
            // the material of the object. Colours given per vertex (a
            // gradient) are the object's own and stay.
            if self.visual.materials
                && self.visual.faces != visual_style::FaceShading::None
                && vertex_rgb.is_empty()
            {
                if let Some(paint) =
                    super::style::material_paint(self.doc, entity.common(), frame)
                {
                    if let Some(rgb) = paint.rgb {
                        style.rgb = rgb;
                        style.aci7 = false;
                    }
                    style.opacity *= paint.opacity;
                }
            }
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
        // The surface at the entity's smoothness level: the base cage is
        // what is stored, not what AutoCAD shows.
        let level = usize::try_from(mesh.subdivision_level).unwrap_or(0);
        if level == 0 {
            self.draw_faceted(&mesh.vertices, &faces, entity, frame, transform, source);
            return;
        }
        let creases: Vec<(usize, usize, f64)> = mesh
            .edges
            .iter()
            .filter_map(|edge| edge.crease.map(|crease| (edge.start, edge.end, crease)))
            .collect();
        let (vertices, faces) = super::subdivide::subdivide(&mesh.vertices, &faces, &creases, level);
        self.draw_faceted(&vertices, &faces, entity, frame, transform, source);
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
        // A smoothed mesh stores the fitted M x N surface (its densities)
        // and the control mesh (vertex flag 16, the vertex counts): the
        // surface is drawn, the control mesh only with SPLFRAME on.
        let grid = |control: bool| -> Vec<Vector3> {
            mesh.vertices
                .iter()
                .filter(|vertex| (vertex.flags & 16 != 0) == control)
                .map(|vertex| vertex.location)
                .collect()
        };
        let counts = (
            mesh.m_vertex_count.max(0) as usize,
            mesh.n_vertex_count.max(0) as usize,
        );
        let densities = (
            mesh.m_smooth_density.max(0) as usize,
            mesh.n_smooth_density.max(0) as usize,
        );
        let control = grid(true);
        let surface = grid(false);
        let (vertices, (m, n)) = if control.is_empty() {
            (surface, counts)
        } else if surface.len() == densities.0 * densities.1 && !surface.is_empty() {
            if self.doc.header.spline_frame && control.len() == counts.0 * counts.1 {
                let cage = super::tess::facet_grid(
                    &control,
                    counts.0,
                    counts.1,
                    mesh.is_closed_m(),
                    mesh.is_closed_n(),
                );
                for edge in cage.edges {
                    let points = world(transform, edge);
                    self.emit_dedicated(&points, entity, frame, source.clone());
                }
            }
            (surface, densities)
        } else if surface.len() == counts.0 * counts.1 {
            (surface, counts)
        } else {
            // Counts that match neither: the control mesh is what is known.
            (control, counts)
        };
        let tess = super::tess::facet_grid(
            &vertices,
            m,
            n,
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
        let end = origin + direction * reach;
        // A construction line keeps its base point between its two far
        // ends: `View::zoom_extents` frames a drawing of nothing but such
        // lines on their base points.
        let points = if both_ways {
            vec![origin - direction * reach, origin, end]
        } else {
            vec![origin, end]
        };
        self.emit_path(
            &world(transform, points),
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
        let Some(bytes) = entity.proxy_graphics_bytes() else {
            self.scene.skipped.push(SkippedEntity {
                kind,
                reason: "proxy graphics were not stored".to_string(),
                source,
            });
            return;
        };
        // The checked decoder types every record it knows. A stream it
        // refuses (a framing it does not accept, more than its size limit)
        // is read by the lenient one, which keeps what it does not know as
        // bytes.
        let records = match crate::entities::CheckedProxyGraphics::decode_checked(&bytes) {
            Ok(checked) => checked.records,
            Err(_refused) => crate::entities::ProxyGraphics::decode(&bytes)
                .map(|graphics| graphics.records)
                .unwrap_or_default()
                .into_iter()
                .map(|record| match record {
                    crate::entities::ProxyGraphicRecord::FillOff => {
                        crate::entities::CheckedProxyGraphicRecord::FillOff
                    }
                    crate::entities::ProxyGraphicRecord::UnicodeText(text) => {
                        crate::entities::CheckedProxyGraphicRecord::UnicodeText(text)
                    }
                    crate::entities::ProxyGraphicRecord::Unknown { record_type: 6, data } => {
                        match crate::classes::toolset::polyline_from_type6(&data) {
                            Some(points) => crate::entities::CheckedProxyGraphicRecord::Command(
                                crate::entities::ProxyGraphicCommand::Polyline(points),
                            ),
                            None => crate::entities::CheckedProxyGraphicRecord::Unknown {
                                record_type: 6,
                                data,
                            },
                        }
                    }
                    crate::entities::ProxyGraphicRecord::Unknown { record_type, data } => {
                        crate::entities::CheckedProxyGraphicRecord::Unknown { record_type, data }
                    }
                })
                .collect(),
        };
        let drawing = super::proxy::proxy_items(&records, entity.common(), self.doc);
        let drew = self.draw_proxy_records(&drawing, frame, transform, &source);
        if !drew {
            self.scene.skipped.push(SkippedEntity {
                kind,
                reason: "proxy graphics had no supported records".to_string(),
                source,
            });
        } else if !drawing.undrawn.is_empty() {
            // Records that are kept as bytes (a clip boundary, the face
            // data of a shell, a type the decoder does not know): the
            // picture is incomplete.
            self.scene.fallbacks.push(FallbackEntry { kind, source });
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

    /// Draw the primitives of a played proxy-graphics stream
    /// ([`super::proxy::proxy_items`]), each with the traits and the model
    /// transform it was stored under. Returns whether anything was drawn.
    fn draw_proxy_records(
        &mut self,
        drawing: &super::proxy::ProxyDrawing,
        frame: &Frame,
        transform: &Transform,
        source: &EntityRef,
    ) -> bool {
        let before = self.order_mark();
        for placed in &drawing.items {
            let placed_transform;
            let transform = match placed.matrix {
                Some(matrix) => {
                    placed_transform = transform.compose(&Transform::from_matrix(matrix));
                    &placed_transform
                }
                None => transform,
            };
            let from = self.order_mark();
            // A carrier for the traits: the drawing code reads the style of
            // what it draws from an entity's common data.
            let mut carrier = crate::entities::Line::new();
            carrier.common = placed.common.clone();
            let carrier = EntityType::Line(carrier);
            match &placed.item {
                super::proxy::ProxyItem::Entity(entity) => {
                    self.draw_inner(entity, frame, transform, &source.insert_path);
                }
                super::proxy::ProxyItem::Text(text) => {
                    let Some(normal) = Some(text.normal).filter(|n| n.length() > 1e-12) else {
                        continue;
                    };
                    // A label is placed in the plane of its normal.
                    let to_plane = Matrix3::arbitrary_axis(normal.normalize()).transpose();
                    let position = to_plane * text.position;
                    let direction = to_plane * text.direction;
                    let style = self.proxy_text_style(&text.font_file);
                    self.draw_label(
                        &super::text_draw::GlyphLabel {
                            text: &text.text,
                            shape_number: None,
                            insertion: position,
                            alignment: position,
                            use_alignment: false,
                            height: text.height.abs().max(1e-6),
                            rotation: direction.y.atan2(direction.x),
                            width_factor: if text.width_factor.abs() > 1e-9 {
                                text.width_factor
                            } else {
                                1.0
                            },
                            oblique: text.oblique,
                            horizontal: 0,
                            vertical: 0,
                            normal,
                            backward: text.backward,
                            upside_down: text.upside_down,
                            lines: &[],
                        },
                        &style,
                        &carrier,
                        frame,
                        transform,
                        source.clone(),
                    );
                }
                super::proxy::ProxyItem::Faces { rings, fill } => {
                    if *fill && self.doc.header.fill_mode {
                        let triangles: Vec<Vector3> = rings
                            .iter()
                            .flat_map(|ring| fan_triangles(&world(transform, ring.clone())))
                            .collect();
                        if triangles.len() >= 3 {
                            self.emit_fill(&triangles, &carrier, frame, source.clone(), false);
                        }
                    } else {
                        for ring in rings {
                            let mut points = world(transform, ring.clone());
                            points.push(points[0]);
                            self.emit_dedicated(&points, &carrier, frame, source.clone());
                        }
                    }
                }
            }
            if let Some(extrude) = placed.extrude {
                let offset = transform.apply(extrude) - transform.apply(Vector3::ZERO);
                self.extrude_since(source, offset, from);
            }
        }
        before != self.order_mark()
    }

    /// The text style a proxy text is drawn with: the one whose font file
    /// is the one the record names, else `Standard`.
    fn proxy_text_style(&self, font_file: &str) -> String {
        let wanted = lower_file_name(font_file);
        let stem = |name: &str| name.rsplit_once('.').map_or(name, |(stem, _)| stem).to_string();
        if !wanted.is_empty() {
            for style in self.doc.text_styles.iter() {
                if stem(&lower_file_name(&style.font_file)) == stem(&wanted) {
                    return style.name.clone();
                }
            }
        }
        "Standard".to_string()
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
        let bytes = match self.read_resource(&path) {
            Ok(bytes) => bytes,
            Err(why) => {
                self.scene.skipped.push(SkippedEntity {
                    kind: "Underlay".to_string(),
                    reason: format!("{kind} file {path} {why}"),
                    source,
                });
                return;
            }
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
        let framed = self.image_frame_shows();
        let outlines = image_outlines(image);
        let path = self.image_file_path(image);
        // "Show image" off hides the picture, not the frame.
        if !image
            .flags
            .contains(crate::entities::ImageDisplayFlags::SHOW_IMAGE)
        {
            if framed {
                self.draw_outlines(&outlines, entity, frame, transform, &source);
            }
            self.scene.skipped.push(SkippedEntity {
                kind: "RasterImage".to_string(),
                reason: "image display is off".to_string(),
                source,
            });
            return;
        }
        let bytes = match self.read_resource(&path) {
            Ok(bytes) => bytes,
            Err(why) => {
                // AutoCAD shows the frame of an image it cannot find, with the
                // saved path in it. A sheet that does not plot frames (the
                // setting is 0 or 2) plots neither.
                if !self.sheet || self.image_frame_mode() == 1 {
                    self.draw_outlines(&[image.corners().to_vec()], entity, frame, transform, &source);
                    self.draw_missing_image_name(image, &path, entity, frame, transform, &source);
                }
                self.scene.skipped.push(SkippedEntity {
                    kind: "RasterImage".to_string(),
                    reason: format!("image file {path} {why}"),
                    source,
                });
                return;
            }
        };
        if framed {
            self.draw_outlines(&outlines, entity, frame, transform, &source);
        }
        #[cfg(feature = "render")]
        let decoded = if path.to_ascii_lowercase().ends_with(".tga") {
            super::bitmap::decode_tga(&bytes)
        } else {
            super::bitmap::decode(&bytes)
        };
        #[cfg(feature = "render")]
        match decoded {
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

    /// Closed outlines, as frames of a picture or a mask.
    fn draw_outlines(
        &mut self,
        outlines: &[Vec<Vector3>],
        entity: &EntityType,
        frame: &Frame,
        transform: &Transform,
        source: &EntityRef,
    ) {
        for outline in outlines {
            if outline.len() < 2 {
                continue;
            }
            let mut points = outline.clone();
            points.push(outline[0]);
            self.emit_dedicated(&world(transform, points), entity, frame, source.clone());
        }
    }

    /// The saved path of an image that was not found, written across the
    /// middle of its frame in the Standard text style.
    fn draw_missing_image_name(
        &mut self,
        image: &crate::entities::RasterImage,
        path: &str,
        entity: &EntityType,
        frame: &Frame,
        transform: &Transform,
        source: &EntityRef,
    ) {
        let (u, v) = (image.u_vector * image.size.x, image.v_vector * image.size.y);
        let (width, height) = (u.length(), v.length());
        let count = path.chars().count();
        if !(width > 1e-9 && height > 1e-9) || count == 0 {
            return;
        }
        // A character of a stroke font is about as wide as it is high: the
        // name takes at most nine tenths of the width and a fifth of the
        // height.
        let size = (width * 0.9 / count as f64).min(height * 0.2);
        let (along, up) = (u / width, v / height);
        let normal = along.cross(&up);
        if normal.length() < 1e-9 {
            return;
        }
        // The frame's own plane: x along the image's width, y up its height.
        let mut plane = Matrix4::identity();
        for (column, axis) in [along, up, normal.normalize(), image.insertion_point].into_iter().enumerate() {
            plane.m[0][column] = axis.x;
            plane.m[1][column] = axis.y;
            plane.m[2][column] = axis.z;
        }
        let placed = transform.compose(&Transform::from_matrix(plane));
        let anchor = Vector3::new((width - size * count as f64) * 0.5, (height - size) * 0.5, 0.0);
        self.draw_label(
            &super::text_draw::GlyphLabel {
                text: path,
                shape_number: None,
                insertion: anchor,
                alignment: anchor,
                use_alignment: false,
                height: size,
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
            &placed,
            source.clone(),
        );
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
        // OLEFRAME: 0 no frame, 1 shown and plotted, 2 (AutoCAD's default)
        // shown on screen only.
        if self.frame_mode_shows(self.frame_mode("OLEFRAME", 2)) {
            self.draw_image_frame(corners, entity, frame, transform, source.clone());
        }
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
        let bytes = match self.read_resource(&path) {
            Ok(bytes) => bytes,
            Err(why) => {
                self.scene.skipped.push(SkippedEntity {
                    kind: "Underlay".to_string(),
                    reason: format!("pdf file {path} {why}"),
                    source,
                });
                return;
            }
        };
        let page = underlay_page(self.doc, underlay);
        let vectors = match super::pdf_page::read_page(&bytes, page) {
            Ok(vectors) => vectors,
            Err(reason) => {
                self.scene.skipped.push(SkippedEntity {
                    kind: "Underlay".to_string(),
                    reason: reason.to_string(),
                    source,
                });
                return;
            }
        };
        let empty =
            vectors.strokes.is_empty() && vectors.fills.is_empty() && vectors.images.is_empty();
        let incomplete =
            vectors.text_runs > 0 || vectors.unsupported_images > 0 || vectors.truncated
                || (cfg!(not(feature = "render")) && !vectors.images.is_empty());
        let from = self.order_mark();
        let (media_min, media_max) = (vectors.media_min, vectors.media_max);
        // A page is measured in points, 72 to the inch, and an underlay at
        // scale 1 shows an inch of its page as one drawing unit: the unit
        // chosen at attach is part of the stored scale.
        let map = |point: (f64, f64)| {
            let inches = (
                (point.0 - media_min.0) / 72.0,
                (point.1 - media_min.1) / 72.0,
            );
            underlay_point(underlay, (0.0, 0.0), media_max, inches)
        };
        // The colours and widths of the page, on the entity's layer.
        let base = resolve_style(self.doc, entity.common(), frame, &self.visual, self.sheet);
        let adjust = underlay
            .flags
            .contains(crate::entities::UnderlayDisplayFlags::ADJUST_FOR_BACKGROUND);
        let styled = |styles: &mut StyleCache, rgb: [u8; 3], width: f64| {
            styles.edit(&base, |style| {
                // "Adjust colours for background": what is as good as black
                // or white takes the colour that shows on the background.
                let light = u16::from(rgb[0]) + u16::from(rgb[1]) + u16::from(rgb[2]);
                style.aci7 = adjust && !(48..=717).contains(&light);
                style.rgb = if style.aci7 { [255, 255, 255] } else { rgb };
                // A width of the page in points, as a lineweight.
                style.lineweight_mm = if width.is_finite() { width * 25.4 / 72.0 } else { 0.0 };
                style.cosmetic = style.lineweight_mm <= 1e-9;
            })
        };
        for stroke in &vectors.strokes {
            let points = world(transform, stroke.points.iter().copied().map(map).collect());
            let style = styled(&mut self.styles, stroke.rgb, stroke.width);
            // The lines of a page are continuous whatever the linetype of
            // the underlay entity.
            self.emit_plain(&points, &[], style, source.clone());
        }
        for fill in &vectors.fills {
            let triangles = world(transform, fill.triangles.iter().copied().map(map).collect());
            if triangles.len() < 3 {
                continue;
            }
            let style = styled(&mut self.styles, fill.rgb, 0.0);
            self.scene.fills.push(super::scene::Fill {
                triangles,
                style,
                source: source.clone(),
                path: DrawPath::Dedicated,
                background: false,
                vertex_rgb: Vec::new(),
                normals: Vec::new(),
                lighting: visual_style::LightingModel::None,
                analytic: None,
                order: 0,
            });
        }
        #[cfg(feature = "render")]
        {
            let monochrome = underlay
                .flags
                .contains(crate::entities::UnderlayDisplayFlags::MONOCHROME);
            let fade = (1.0 - f32::from(underlay.fade) / 100.0).clamp(0.0, 1.0);
            // A picture the page places several times is decoded and adjusted
            // once.
            let mut adjusted: HashMap<*const super::pdf_page::PdfPicture, Option<super::bitmap::RgbaImage>> =
                HashMap::new();
            for image in &vectors.images {
                let decoded = adjusted.entry(std::sync::Arc::as_ptr(&image.picture)).or_insert_with(|| {
                    let mut decoded = match &*image.picture {
                        super::pdf_page::PdfPicture::Encoded(bytes) => super::bitmap::decode(bytes).ok()?,
                        super::pdf_page::PdfPicture::Rgba { width, height, pixels } => {
                            super::bitmap::RgbaImage { width: *width, height: *height, pixels: pixels.clone() }
                        }
                    };
                    for pixel in decoded.pixels.as_chunks_mut::<4>().0 {
                        let rgb = underlay_rgb([pixel[0], pixel[1], pixel[2]], underlay.contrast, monochrome);
                        pixel[..3].copy_from_slice(&rgb);
                    }
                    Some(decoded)
                });
                let Some(decoded) = decoded else {
                    continue;
                };
                let corners = image.corners.map(map);
                self.push_picture(decoded, corners, fade, transform, source.clone());
            }
        }
        // The clip boundary, in the plane it is drawn in.
        let clipped = underlay
            .flags
            .contains(crate::entities::UnderlayDisplayFlags::CLIPPING)
            && underlay.clip_boundary_vertices.len() >= 2;
        let boundary: Vec<Vector3> = if clipped {
            let ring = if underlay.clip_boundary_vertices.len() == 2 {
                // Two vertices are the opposite corners of a rectangle.
                let (a, b) = (underlay.clip_boundary_vertices[0], underlay.clip_boundary_vertices[1]);
                let mut rectangle = underlay.clone();
                rectangle.clip_boundary_vertices =
                    vec![a, Vector2::new(b.x, a.y), b, Vector2::new(a.x, b.y)];
                rectangle.world_clip_boundary()
            } else {
                underlay.world_clip_boundary()
            };
            world(transform, ring)
        } else {
            Vec::new()
        };
        let inverted = underlay.clip_inverted
            || underlay
                .flags
                .contains(crate::entities::UnderlayDisplayFlags::CLIP_INSIDE);
        if boundary.len() >= 3 {
            let polygon: Vec<Vector2> =
                boundary.iter().map(|point| Vector2::new(point.x, point.y)).collect();
            if inverted {
                clip_recent_outside(&mut self.scene, from, &polygon);
            } else {
                clip_recent_geometry(
                    &mut self.scene,
                    &self.patterns.elements,
                    from.0,
                    from.1,
                    from.2,
                    from.3,
                    &polygon,
                    self.curve_samples,
                );
            }
        }
        apply_underlay_appearance(&mut self.scene, &mut self.styles, from.0, from.1, underlay);
        // PDFFRAME: 0 no frame, 1 shown and plotted, 2 shown on screen
        // only. The frame runs round the page, or along the clip boundary
        // (round both when the clip is inverted).
        if self.frame_mode_shows(self.frame_mode("PDFFRAME", 1)) {
            let page_frame = world(
                transform,
                vec![
                    map((media_min.0, media_min.1)),
                    map((media_max.0, media_min.1)),
                    map((media_max.0, media_max.1)),
                    map((media_min.0, media_max.1)),
                ],
            );
            let mut outlines = Vec::new();
            if boundary.len() < 3 || inverted {
                outlines.push(page_frame);
            }
            if boundary.len() >= 3 {
                outlines.push(boundary);
            }
            // The outlines are in drawing coordinates already.
            self.draw_outlines(&outlines, entity, frame, &Transform::identity(), &source);
        }
        if empty {
            self.scene.skipped.push(SkippedEntity {
                kind: "Underlay".to_string(),
                reason: if vectors.text_runs > 0 {
                    "pdf page holds text only, which is not drawn".to_string()
                } else {
                    "pdf page had no supported path operators".to_string()
                },
                source,
            });
        } else if incomplete {
            // Text, images in a format that is not read, or more than the
            // point budget: the page is not all there.
            self.scene.fallbacks.push(FallbackEntry {
                kind: "Underlay".to_string(),
                source,
            });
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
                // Spaced as each character is drawn: by its stand-in's
                // advance where the font lacks it.
                FaceFont::Shape(_) => match self.shx_run(style_name, &data.text) {
                    Some((run, above)) => (
                        run.glyphs
                            .iter()
                            .map(|glyph| glyph.advance.x)
                            .collect::<Vec<_>>(),
                        above,
                    ),
                    None => (Vec::new(), 1.0),
                },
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
        self.frame_mode_shows(self.image_frame_mode())
    }

    /// IMAGEFRAME, from the drawing's raster variables: 1 without them.
    fn image_frame_mode(&self) -> i16 {
        let stored = self.doc.objects.values().find_map(|object| match object {
            crate::objects::ObjectType::RasterVariables(settings) => {
                Some(settings.display_image_frame)
            }
            _ => None,
        });
        self.unified_frame().or(stored).unwrap_or(1)
    }

    /// The unified `FRAME` variable when it sets all frames alike (0, 1 or
    /// 2); 3 leaves each kind its own setting.
    fn unified_frame(&self) -> Option<i16> {
        self.doc
            .drawing_variable("FRAME")
            .and_then(|value| value.trim().parse::<i16>().ok())
            .filter(|mode| (0..=2).contains(mode))
    }

    /// A frame setting kept among the drawing's variables (`OLEFRAME`,
    /// `PDFFRAME`), `FRAME` overriding it.
    fn frame_mode(&self, name: &str, default: i16) -> i16 {
        let own = || self.doc.drawing_variable(name)?.trim().parse::<i16>().ok();
        self.unified_frame()
            .or_else(own)
            .unwrap_or(default)
    }

    /// Whether a frame with setting `mode` is drawn: 0 never, 1 always, 2
    /// on screen but not on a plotted sheet. A layout is compiled as it
    /// plots.
    fn frame_mode_shows(&self, mode: i16) -> bool {
        match mode {
            0 => false,
            1 => true,
            _ => !self.sheet,
        }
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

    /// The bytes of the image or underlay file saved as `path`, looked up as
    /// [`Lookup::find`](super::resources::Lookup::find) does. The error says
    /// why there are none, to follow the name of the file: `was not found`,
    /// or what kept a file that was found from being read.
    fn read_resource(&self, path: &str) -> Result<Vec<u8>, String> {
        let found = self
            .resources
            .find(path)
            .ok_or_else(|| "was not found".to_string())?;
        self.resources.read(&found)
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
        // Only the ends are read: the coarsest flattening will do.
        let ring = super::curves::path_ring_with(hatch, &one, f64::MAX);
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

fn clip_viewport_depth(
    scene: &mut Scene,
    patterns: &[Vec<f64>],
    from: super::space_clip::Marks,
    viewport: &crate::entities::Viewport,
    paper_transform: &Transform,
) {
    use super::space_clip::{affine_inverse, clip_half_space, HalfSpace};
    let (front, back) = (viewport.status.front_clipping, viewport.status.back_clipping);
    if !front && !back {
        return;
    }
    // Depth of a model point: its distance from the plane through the
    // target toward the camera, in drawing units. The view direction is not
    // a unit vector, its length is the distance of the camera.
    let distance = viewport.view_direction.length();
    let unit = if distance > 1e-9 {
        viewport.view_direction * (1.0 / distance)
    } else {
        Vector3::UNIT_Z
    };
    let Some(to_model) = affine_inverse(&paper_transform.matrix) else {
        return;
    };
    let column = |index: usize| {
        Vector3::new(
            to_model.m[0][index],
            to_model.m[1][index],
            to_model.m[2][index],
        )
    };
    let normal = Vector3::new(
        unit.dot(&column(0)),
        unit.dot(&column(1)),
        unit.dot(&column(2)),
    );
    let offset = unit.dot(&column(3)) - unit.dot(&viewport.view_target);
    if front {
        // "Front clip not at eye" off: `FRONTZ` is ignored and the plane
        // passes through the camera (DXF reference, VIEWMODE bit 16).
        let level = if viewport.status.front_clip_not_at_eye {
            viewport.front_clip_z
        } else {
            distance
        };
        clip_half_space(
            scene,
            patterns,
            from,
            &HalfSpace {
                normal: normal * -1.0,
                offset: level - offset,
            },
        );
    }
    if back {
        clip_half_space(
            scene,
            patterns,
            from,
            &HalfSpace {
                normal,
                offset: offset - viewport.back_clip_z,
            },
        );
    }
}

/// Polyline flag 128: the linetype pattern runs on through the vertices
/// (`PLINEGEN`), instead of starting anew on each segment.
const PLINEGEN: u16 = 128;

/// Whether a chain of `length` ends where it starts: a loop has no ends for
/// its linetype to align with.
fn is_loop(first: Vector3, last: Vector3, length: f64) -> bool {
    (last - first).length() <= 1e-9 * length.max(1.0)
}

/// How a curve whose pattern is kept whole
/// ([`LinetypeMode::Pattern`](super::LinetypeMode::Pattern)) is emitted: the
/// stretch from its start to `body.0` and from `body.1` to its end is solid
/// (the lengthened end dashes of an open curve), the part between carries
/// `pattern`, and `dot` asks for a dot at `body.1` (a pattern that starts
/// with a dot ends with one, which the pattern lookup leaves out there).
struct WholePattern {
    body: (f64, f64),
    pattern: Box<StrokePattern>,
    dot: bool,
}

/// The parts of a curve of `length` kept whole, or `None` when `elements`
/// are not drawn as dashes on it (too dense, no period, too short): such a
/// curve is one continuous stroke.
fn whole_pattern(
    patterns: &mut PatternTable,
    length: f64,
    elements: &[f64],
    closed: bool,
) -> Option<WholePattern> {
    let (body, stretch, phase, dot) = match fit(length, elements, closed) {
        Fit::Continuous => return None,
        Fit::Closed { stretch, .. } => ((0.0, length), stretch, 0.0, false),
        Fit::Open { origin, .. } => {
            let head = origin.max(0.0);
            let dot = elements.first().is_some_and(|first| *first == 0.0);
            ((head, length - head), 1.0, head - origin, dot)
        }
    };
    Some(WholePattern {
        body,
        pattern: Box::new(StrokePattern {
            pattern: patterns.intern(elements),
            stretch,
            phase,
        }),
        dot,
    })
}

/// A stroke of `points` in `style`, without curves or pattern.
fn plain_stroke(
    points: Vec<Vector3>,
    dot: bool,
    style: &std::sync::Arc<super::scene::Style>,
    source: &EntityRef,
    path: DrawPath,
) -> Stroke {
    Stroke {
        points,
        closed: false,
        dot,
        style: std::sync::Arc::clone(style),
        source: source.clone(),
        path,
        curves: Vec::new(),
        pattern: None,
        order: 0,
    }
}

/// Returns the vertices of the dashes it emitted (0 for a continuous chain).
///
/// With `patterns`, a curve whose pattern can be drawn stays one stroke that
/// carries it ([`LinetypeMode::Pattern`](super::LinetypeMode::Pattern)), with
/// a solid stroke before and after it where an end dash is lengthened.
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
    let closed = points.len() > 2 && is_loop(points[0], points[points.len() - 1], length);
    if !patterned || fit(length, elements, closed) == Fit::Continuous {
        strokes.push(plain_stroke(points.to_vec(), false, &style, &source, path));
        return 0;
    }
    if let Some(whole) = patterns.and_then(|table| whole_pattern(table, length, elements, closed)) {
        let (from, to) = whole.body;
        // A part too short to hold a segment is left out.
        let solid = |strokes: &mut Vec<Stroke>, part: Vec<Vector3>| {
            if part.len() >= 2 {
                strokes.push(plain_stroke(part, false, &style, &source, path));
            }
        };
        if from > 1e-9 {
            solid(strokes, polyline_range(points, 0.0, from));
        }
        let body = if from > 1e-9 || length - to > 1e-9 {
            polyline_range(points, from, to)
        } else {
            points.to_vec()
        };
        let mut stroke = plain_stroke(body, false, &style, &source, path);
        stroke.pattern = Some(whole.pattern);
        strokes.push(stroke);
        if whole.dot {
            if let Some((point, _)) = point_along(points, to) {
                strokes.push(plain_stroke(
                    vec![point, point],
                    true,
                    &style,
                    &source,
                    path,
                ));
            }
        }
        if length - to > 1e-9 {
            solid(strokes, polyline_range(points, to, length));
        }
        return 0;
    }
    let before = strokes.len();
    let runs = fit_runs(length, elements, closed);
    for piece in runs_on_segments(points, &runs) {
        let (points, dot) = match piece {
            SegmentPiece::Dash { start, end, .. } => (vec![start, end], false),
            SegmentPiece::Dot(point) => (vec![point, point], true),
        };
        strokes.push(plain_stroke(points, dot, &style, &source, path));
    }
    strokes[before..].iter().map(|stroke| stroke.points.len()).sum()
}

/// Chords a stroke samples `curve` with: eight, or one for each 10 degrees
/// an arc turns, as the samples of a whole arc are spaced.
fn chord_steps(curve: &Curve) -> usize {
    match curve {
        Curve::Elliptic { sweep, .. } => {
            ((sweep.abs() / 10f64.to_radians()).ceil() as usize).clamp(8, 128)
        }
        Curve::Line { .. } | Curve::Cubic { .. } => 8,
    }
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
    // A stroke of `pieces`, a part of the curves or all of them. `None` for
    // a part too short to hold a curve.
    let curved = |pieces: Vec<Curve>, whole: bool| -> Option<Stroke> {
        if pieces.is_empty() {
            return None;
        }
        let points = if !curve_samples {
            curve_ends(&pieces)
        } else if whole && samples.len() >= 2 {
            samples.to_vec()
        } else {
            pieces
                .iter()
                .flat_map(|curve| sample_curve(curve, chord_steps(curve)))
                .collect()
        };
        let mut stroke = plain_stroke(points, false, &style, &source, path);
        stroke.curves = pieces;
        Some(stroke)
    };
    let patterned = elements.iter().any(|element| element.abs() > 1e-12);
    let ends = curve_ends(curves);
    let closed = match (ends.first(), ends.last()) {
        (Some(first), Some(last)) => is_loop(*first, *last, length),
        _ => false,
    };
    if !patterned || fit(length, elements, closed) == Fit::Continuous {
        strokes.extend(curved(curves.to_vec(), true));
        return 0;
    }
    if let Some(whole) = patterns.and_then(|table| whole_pattern(table, length, elements, closed)) {
        let (from, to) = whole.body;
        if from > 1e-9 {
            strokes.extend(curved(extract_range(curves, 0.0, from), false));
        }
        let body = if from > 1e-9 || length - to > 1e-9 {
            curved(extract_range(curves, from, to), false)
        } else {
            curved(curves.to_vec(), true)
        };
        if let Some(mut stroke) = body {
            stroke.pattern = Some(whole.pattern);
            strokes.push(stroke);
        }
        if whole.dot {
            if let Some(point) = point_at_distance(curves, to) {
                strokes.push(plain_stroke(
                    vec![point, point],
                    true,
                    &style,
                    &source,
                    path,
                ));
            }
        }
        if length - to > 1e-9 {
            strokes.extend(curved(extract_range(curves, to, length), false));
        }
        return 0;
    }
    let before = strokes.len();
    for run in &fit_runs(length, elements, closed) {
        match *run {
            Run::Dash { start, end } => {
                strokes.extend(curved(extract_range(curves, start, end), false));
            }
            Run::Dot { at } => {
                if let Some(point) = point_at_distance(curves, at) {
                    strokes.push(plain_stroke(
                        vec![point, point],
                        true,
                        &style,
                        &source,
                        path,
                    ));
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

/// Where a point of an image's clip boundary lies. The boundary is in the
/// image's pixels, counted from its top left with the first pixel's middle at
/// 0: the whole image is -0.5 to size - 0.5.
fn clip_point_place(image: &crate::entities::RasterImage, pixel: Vector2) -> Vector3 {
    image.insertion_point
        + image.u_vector * (pixel.x + 0.5)
        + image.v_vector * (image.size.y - pixel.y - 0.5)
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
            clip_point_place(image, point),
            [
                ((point.x + 0.5) / image.size.x.max(1.0)) as f32,
                ((point.y + 0.5) / image.size.y.max(1.0)) as f32,
            ],
        )
    };
    let inverted = boundary.clip_mode == crate::entities::ClipMode::Inside;
    let outer = if inverted {
        let (right, bottom) = (image.size.x - 0.5, image.size.y - 0.5);
        vec![
            Vector2::new(-0.5, -0.5),
            Vector2::new(right, -0.5),
            Vector2::new(right, bottom),
            Vector2::new(-0.5, bottom),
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
                        style.rgb = underlay_rgb(style.rgb, underlay.contrast, monochrome);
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

/// A colour of an underlay under its contrast (100 leaves it, 0 is middle
/// gray: the channels move towards 128) and as a shade of gray when the
/// underlay is monochrome.
fn underlay_rgb(rgb: [u8; 3], contrast: u8, monochrome: bool) -> [u8; 3] {
    let share = f64::from(contrast.min(100)) / 100.0;
    let mut out = rgb.map(|channel| (128.0 + (f64::from(channel) - 128.0) * share).round() as u8);
    if monochrome {
        let gray = (0.299 * f64::from(out[0]) + 0.587 * f64::from(out[1]) + 0.114 * f64::from(out[2]))
            .round()
            .clamp(0.0, 255.0) as u8;
        out = [gray, gray, gray];
    }
    out
}

/// Keeps what was drawn since `from` outside `polygon`: the inverted clip
/// of an underlay. Strokes are polylines here (a page has no analytic
/// curves), fills and pictures are cut triangle by triangle.
fn clip_recent_outside(
    scene: &mut Scene,
    from: (usize, usize, usize, usize),
    polygon: &[Vector2],
) {
    use super::outside_clip::{polyline_outside, triangles_outside, ClipVertex};
    let pieces = convex_pieces(polygon);
    let (strokes, fills, _, pictures) = from;
    let recent: Vec<Stroke> = scene.strokes.drain(strokes.min(scene.strokes.len())..).collect();
    for stroke in recent {
        for points in polyline_outside(&stroke.points, polygon) {
            let mut piece = stroke.clone();
            piece.points = points;
            piece.closed = false;
            piece.curves = Vec::new();
            scene.strokes.push(piece);
        }
    }
    let plain = |points: &[Vector3]| -> Vec<ClipVertex> {
        points.iter().map(|point| ClipVertex { point: *point, uv: [0.0, 0.0] }).collect()
    };
    let fill_start = fills.min(scene.fills.len());
    for fill in &mut scene.fills[fill_start..] {
        if !fill.vertex_rgb.is_empty() || !fill.normals.is_empty() {
            continue;
        }
        fill.triangles = triangles_outside(&plain(&fill.triangles), &pieces)
            .into_iter()
            .map(|vertex| vertex.point)
            .collect();
    }
    let picture_start = pictures.min(scene.pictures.len());
    for picture in &mut scene.pictures[picture_start..] {
        let corners: Vec<ClipVertex> = picture
            .triangles
            .iter()
            .zip(&picture.uvs)
            .map(|(point, uv)| ClipVertex { point: *point, uv: *uv })
            .collect();
        let kept = triangles_outside(&corners, &pieces);
        picture.triangles = kept.iter().map(|vertex| vertex.point).collect();
        picture.uvs = kept.iter().map(|vertex| vertex.uv).collect();
    }
    scene.fills.retain(|fill| !fill.triangles.is_empty());
    scene.pictures.retain(|picture| !picture.triangles.is_empty());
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

/// The outlines a raster image's frame runs along: its clip boundary when
/// it is clipped (and the image's own border too when the clip is
/// inverted), else its four corners.
fn image_outlines(image: &crate::entities::RasterImage) -> Vec<Vec<Vector3>> {
    let boundary = &image.clip_boundary;
    let clipped = image.clipping_enabled
        && image
            .flags
            .contains(crate::entities::ImageDisplayFlags::USE_CLIPPING_BOUNDARY)
        && boundary.vertices.len() >= 2;
    if !clipped {
        return vec![image.corners().to_vec()];
    }
    let place = |x: f64, y: f64| clip_point_place(image, Vector2::new(x, y));
    let ring: Vec<Vector3> = if boundary.vertices.len() == 2 {
        let (a, b) = (boundary.vertices[0], boundary.vertices[1]);
        vec![place(a.x, a.y), place(b.x, a.y), place(b.x, b.y), place(a.x, b.y)]
    } else {
        boundary.vertices.iter().map(|point| place(point.x, point.y)).collect()
    };
    if boundary.clip_mode == crate::entities::ClipMode::Inside {
        vec![image.corners().to_vec(), ring]
    } else {
        vec![ring]
    }
}

/// The outlines a wipeout's frame runs along: its polygon or its rectangle,
/// and its own border too when the clip is inverted.
fn wipeout_outlines(wipeout: &crate::entities::Wipeout) -> Vec<Vec<Vector3>> {
    let vertices = &wipeout.clip_boundary_vertices;
    if !wipeout.clipping_enabled || vertices.len() < 2 {
        return vec![wipeout.corners().to_vec()];
    }
    let place = |x: f64, y: f64| {
        wipeout.insertion_point
            + wipeout.u_vector * (x + wipeout.size.x * 0.5)
            + wipeout.v_vector * (wipeout.size.y * 0.5 - y)
    };
    let ring = if wipeout.clip_type == crate::entities::WipeoutClipType::Rectangular || vertices.len() == 2 {
        let (a, b) = (vertices[0], vertices[1]);
        vec![place(a.x, a.y), place(b.x, a.y), place(b.x, b.y), place(a.x, b.y)]
    } else {
        vertices.iter().map(|point| place(point.x, point.y)).collect()
    };
    if wipeout.clip_mode == crate::entities::WipeoutClipMode::Inside {
        vec![wipeout.corners().to_vec(), ring]
    } else {
        vec![ring]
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

/// The boundary a REGION gives a viewport clipped by it, read from the
/// region's ACIS data: the outline of its largest island, in the region's
/// own x and y (a clip boundary lies in the paper plane), with that island's
/// holes joined to it at one repeated vertex each, the form [`slit_pieces`]
/// takes apart again. Curved edges are chords. A region of several islands
/// clips to the largest: the clip takes one polygon. `None` when the data
/// has no loop to read, and the viewport then keeps its rectangle.
fn region_clip_polygon(region: &crate::entities::Region) -> Option<Vec<Vector2>> {
    let document = region.acis_data.parse()?;
    let flat = |points: &[Vector3]| -> Vec<Vector2> {
        points
            .iter()
            .map(|point| Vector2::new(point.x, point.y))
            .collect()
    };
    let area = |ring: &[Vector2]| -> f64 {
        (0..ring.len())
            .map(|i| {
                let (a, b) = (ring[i], ring[(i + 1) % ring.len()]);
                a.x * b.y - b.x * a.y
            })
            .sum::<f64>()
            .abs()
    };
    // Each island with its loops, the largest loop (the outline) first.
    let mut islands: Vec<Vec<Vec<Vector2>>> = super::tess::face_outlines(&document)
        .iter()
        .map(|loops| {
            let mut rings: Vec<Vec<Vector2>> = loops.iter().map(|ring| flat(ring)).collect();
            rings.sort_by(|a, b| area(b).total_cmp(&area(a)));
            rings
        })
        .filter(|rings| area(&rings[0]) > 1e-12)
        .collect();
    islands.sort_by(|a, b| area(&b[0]).total_cmp(&area(&a[0])));
    let mut rings = islands.into_iter().next()?.into_iter();
    let outline = rings.next()?;
    let anchor = outline[0];
    let mut polygon = outline;
    for hole in rings.filter(|hole| area(hole) > 1e-12) {
        polygon.push(anchor);
        polygon.extend(hole.iter().copied());
        polygon.push(hole[0]);
    }
    Some(polygon)
}

/// The clip boundary (XCLIP) of `insert` in the coordinates its block is
/// drawn in through `parent`, the transform of the block's own coordinates.
///
/// The filter stores the boundary in the coordinates of the clip plane, with
/// two matrices: `clip_bound_transform` from the drawing the reference was in
/// when it was clipped to the clip plane, and `inverse_block_transform` from
/// that drawing back into the block. Brought into the block that way, the
/// boundary follows the reference when it is moved, turned, scaled or
/// mirrored afterwards, and through the references around it.
///
/// An inverted clip (XCLIP, Invert) is stored as what stays: one polygon,
/// the frame around the block joined to the hole by a slit. When the filter
/// names the boundary the clip was drawn with
/// ([`CadDocument::inverted_clip`]), the polygon returned is that frame with
/// exactly that hole, joined at one repeated vertex each, which
/// [`slit_pieces`] takes apart again; the stored slit, a hair wide, would
/// leave a gap in what crosses it. Without the record the stored polygon is
/// cut into pieces as it is.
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
    let ring = |points: &[Vector2]| {
        if points.len() == 2 {
            super::clip::rectangle(points[0], points[1])
        } else {
            points.to_vec()
        }
    };
    let local = match doc.inverted_clip(filter.handle) {
        Some(inverted) => {
            // The frame is the extent of the stored polygon.
            let (mut low, mut high) = (filter.boundary_points[0], filter.boundary_points[0]);
            for point in &filter.boundary_points {
                low = Vector2::new(low.x.min(point.x), low.y.min(point.y));
                high = Vector2::new(high.x.max(point.x), high.y.max(point.y));
            }
            let frame = super::clip::rectangle(low, high);
            let hole = ring(&inverted.boundary);
            let mut joined = frame.clone();
            joined.push(frame[0]);
            joined.extend(hole.iter().copied());
            joined.push(hole[0]);
            joined
        }
        None => ring(&filter.boundary_points),
    };
    let to_block = clip_plane_to_block(filter);
    let mut polygon: Vec<Vector2> = local
        .into_iter()
        .map(|point| {
            let placed = to_block.transform_point(Vector3::new(point.x, point.y, 0.0));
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

/// From the clip plane of `filter` into the block's coordinates.
fn clip_plane_to_block(filter: &crate::objects::SpatialFilter) -> Matrix4 {
    let from_clip_plane = super::space_clip::affine_inverse(&filter.clip_bound_transform)
        .unwrap_or_else(Matrix4::identity);
    filter.inverse_block_transform * from_clip_plane
}

/// The front and back clip planes (XCLIP, Clipdepth) of `insert`, as the half
/// spaces to keep in the coordinates its block is drawn in through `parent`.
/// The distances are heights above the clip plane, along its normal: what
/// lies above the front one or below the back one is cut off.
fn clip_depth_planes(
    doc: &CadDocument,
    insert: &Insert,
    parent: &Transform,
) -> Vec<super::space_clip::HalfSpace> {
    use super::space_clip::{affine_inverse, local_z_half_space};
    let Some(filter) = spatial_filter(doc, insert).filter(|filter| filter.display_enabled) else {
        return Vec::new();
    };
    if filter.front_clip.is_none() && filter.back_clip.is_none() {
        return Vec::new();
    }
    let (Some(to_block), Some(block_to_plane)) = (
        affine_inverse(&parent.matrix),
        affine_inverse(&clip_plane_to_block(filter)),
    ) else {
        return Vec::new();
    };
    let to_plane = block_to_plane * to_block;
    let mut planes = Vec::new();
    if let Some(front) = filter.front_clip.filter(|level| level.is_finite()) {
        planes.push(local_z_half_space(&to_plane, front, -1.0));
    }
    if let Some(back) = filter.back_clip.filter(|level| level.is_finite()) {
        planes.push(local_z_half_space(&to_plane, back, 1.0));
    }
    planes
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
    if let Some(pieces) = slit_pieces(&ring) {
        return pieces;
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

/// Triangles covering a ring that touches itself: a frame joined to a hole by
/// a slit, which is how an inverted insert clip is stored. The ring is taken
/// apart at its repeated vertices into simple loops; the largest is the
/// outline and the others its holes, whichever way each runs. `None` for a
/// ring without repeated vertices.
fn slit_pieces(ring: &[Vector2]) -> Option<Vec<Vec<Vector2>>> {
    let same = |a: Vector2, b: Vector2| (a.x - b.x).abs() < 1e-9 && (a.y - b.y).abs() < 1e-9;
    let area = |ring: &[Vector2]| -> f64 {
        (0..ring.len())
            .map(|i| {
                let (a, b) = (ring[i], ring[(i + 1) % ring.len()]);
                a.x * b.y - b.x * a.y
            })
            .sum::<f64>()
            / 2.0
    };
    let mut pending = vec![ring.to_vec()];
    let mut loops: Vec<Vec<Vector2>> = Vec::new();
    let mut split = false;
    while let Some(mut current) = pending.pop() {
        current.dedup_by(|a, b| same(*a, *b));
        while current.len() > 1 && same(current[0], current[current.len() - 1]) {
            current.pop();
        }
        let n = current.len();
        let repeated = (0..n)
            .flat_map(|i| (i + 1..n).map(move |j| (i, j)))
            .find(|&(i, j)| same(current[i], current[j]));
        match repeated {
            Some((i, j)) if pending.len() + loops.len() < 64 => {
                split = true;
                let inner = current[i..j].to_vec();
                let mut outer = current[j..].to_vec();
                outer.extend_from_slice(&current[..i]);
                pending.push(inner);
                pending.push(outer);
            }
            _ if n >= 3 && area(&current).abs() > 1e-12 => loops.push(current),
            _ => {}
        }
    }
    if !split || loops.is_empty() {
        return None;
    }
    loops.sort_by(|a, b| area(b).abs().total_cmp(&area(a).abs()));
    let mut flat = Vec::new();
    let mut holes = Vec::new();
    let mut points = Vec::new();
    for (index, mut ring) in loops.into_iter().enumerate() {
        // The outline counter-clockwise, the holes clockwise.
        if (area(&ring) < 0.0) == (index == 0) {
            ring.reverse();
        }
        if index > 0 {
            holes.push(points.len());
        }
        for point in ring {
            flat.extend([point.x, point.y]);
            points.push(point);
        }
    }
    let pieces: Vec<Vec<Vector2>> = super::earcut(&flat, &holes)
        .as_chunks::<3>()
        .0
        .iter()
        .filter_map(|corner| {
            let (a, b, c) = (points[corner[0]], points[corner[1]], points[corner[2]]);
            let turn = (b.x - a.x) * (c.y - a.y) - (b.y - a.y) * (c.x - a.x);
            if turn.abs() <= 1e-12 {
                None
            } else if turn > 0.0 {
                Some(vec![a, b, c])
            } else {
                Some(vec![a, c, b])
            }
        })
        .collect();
    (!pieces.is_empty()).then_some(pieces)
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

/// The vertices of a wide LWPOLYLINE. Its constant width (DXF 43), when
/// set, is the width of every segment; else each vertex has its own start
/// and end width, zero included (a segment may taper to nothing).
fn lwpolyline_wide_vertices(poly: &LwPolyline) -> Vec<super::wide::WideVertex> {
    let constant = poly.constant_width.abs();
    poly.vertices
        .iter()
        .map(|vertex| {
            let (start_width, end_width) = if constant > 1e-9 {
                (constant, constant)
            } else {
                (vertex.start_width, vertex.end_width)
            };
            super::wide::WideVertex {
                point: vertex.location,
                bulge: vertex.bulge,
                start_width,
                end_width,
            }
        })
        .collect()
}

fn polyline2d_has_width(poly: &crate::entities::Polyline2D) -> bool {
    poly.start_width.abs() > 1e-9
        || poly.end_width.abs() > 1e-9
        || poly
            .vertices
            .iter()
            .any(|vertex| vertex.start_width.abs() > 1e-9 || vertex.end_width.abs() > 1e-9)
}

/// The vertices of a wide 2D POLYLINE. The widths of its vertices are the
/// widths (zero included) as soon as one vertex has one; a polyline whose
/// vertices carry none (a DXF file may leave them out) has its default
/// start and end width on every segment.
fn polyline2d_wide_vertices(poly: &crate::entities::Polyline2D) -> Vec<super::wide::WideVertex> {
    let own = poly
        .vertices
        .iter()
        .any(|vertex| vertex.start_width.abs() > 1e-9 || vertex.end_width.abs() > 1e-9);
    drawn_vertices(poly)
        .map(|vertex| {
            let (start_width, end_width) = if own {
                (vertex.start_width, vertex.end_width)
            } else {
                (poly.start_width, poly.end_width)
            };
            super::wide::WideVertex {
                point: Vector2::new(vertex.location.x, vertex.location.y),
                bulge: vertex.bulge,
                start_width,
                end_width,
            }
        })
        .collect()
}

/// The vertices of a 2D polyline that make the curve it shows: all of them
/// for a plain one; for a curve-fit or spline-fit one the fitted vertices
/// without the control points of the spline frame (vertex flag 16).
fn drawn_vertices(
    poly: &crate::entities::Polyline2D,
) -> impl Iterator<Item = &crate::entities::Vertex2D> {
    poly.vertices.iter().filter(|vertex| {
        vertex.flags.bits() & crate::entities::VertexFlags::SPLINE_CONTROL.bits() == 0
    })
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
    for chain in super::text_draw::place_label(&super::stroke_font::font(), &label, false) {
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
    use super::{align_normals_to_triangles, transform_normals};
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
}
