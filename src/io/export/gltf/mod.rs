//! GLB (binary glTF 2.0) writer for 3D solids and meshes.
//!
//! The input is a compiled [`Scene`]. Only its lit fills are written: the
//! faces of ACIS solids, regions, bodies, and surfaces, and of mesh,
//! polyface, and polygon-mesh entities. Strokes, text, raster pictures,
//! hatches, wipeouts, 2D solids, and other unlit fills are dropped and
//! counted in [`ExportReport::dropped`].
//!
//! # Output
//!
//! * One scene, one root node, one mesh. The mesh has one indexed triangle
//!   primitive per material, with `POSITION`, `NORMAL`, and `TEXCOORD_0`.
//!   Vertices are welded on position, normal, and UV.
//! * One material per (layer, colour, opacity). The material is named after
//!   the layer. A `#RRGGBB` suffix is added only when one layer has more than
//!   one colour, and an `@NN%` opacity suffix only when the names would still
//!   collide. `baseColorFactor` is the colour converted from sRGB to linear,
//!   with the opacity as alpha (`alphaMode: BLEND` below 1). Metallic is 0,
//!   roughness 0.5. Fills from mesh entities make their material
//!   `doubleSided`, because their winding is not reliable.
//! * Optional material names from XDATA ([`GlbOptions::material_xdata`]):
//!   fills tagged with a name share one material
//!   per name, named after it, with `extras.xdataMaterial` and
//!   `extras.xdataMaterialSource`. Untagged fills are named as above.
//! * Coordinates are metres. Drawing units come from `$INSUNITS` (unitless is
//!   read as millimetres) unless [`GlbOptions::unit_override`] says
//!   otherwise. `$INSBASE` becomes the origin. The drawing's Z-up axes become
//!   glTF's Y-up axes as `(x, y, z) -> (x, z, -y)`, a proper rotation, so
//!   winding and normals stay consistent.
//! * UVs are a box projection from the dominant face-normal axis, one UV unit
//!   per metre of world position, so neighbouring parts share a texture scale.
//! * The root node's `extras` carry the source unit, the bounding box in
//!   millimetres in the drawing's own Z-up axes (relative to `$INSBASE`), and
//!   the triangle count.
//! * Optional gap repair ([`GlbOptions::close_gaps`]): solids whose faces were
//!   never sewn leave cracks along their seams. Holes whose new edges all fit
//!   within the limit are filled, and remaining open edges are bridged to the
//!   far side of a crack within the limit. Wider openings stay as they are.
//! * Parts and assemblies: [`export_document_by_entity`] writes one GLB per
//!   top-level entity in the drawing's frame, and [`assemble_glb`] places
//!   such GLBs under a tree of named nodes ([`AssemblyNode`]) so a door or
//!   drawer group can be moved as one.

use std::collections::{HashMap, HashSet};

use serde_json::{json, Map, Value};

use crate::document::CadDocument;
use crate::render::{
    self, CompileOptions, DisplaySpace, FallbackEntry, Fill, Scene, SkippedEntity, SolidStyle,
    StandardVisualStyle, VisualStyleRequest,
};
use crate::types::{Handle, Vector3};
use crate::xdata::XDataValue;

mod assembly;
mod repair;
pub mod split;

pub use assembly::{assemble_glb, AssemblyError, AssemblyNode};

const GLB_MAGIC: u32 = 0x4654_6C67; // "glTF"
const GLB_VERSION: u32 = 2;
const CHUNK_JSON: u32 = 0x4E4F_534A; // "JSON"
const CHUNK_BIN: u32 = 0x004E_4942; // "BIN\0"

const COMPONENT_FLOAT: u32 = 5126;
const COMPONENT_U16: u32 = 5123;
const COMPONENT_U32: u32 = 5125;
const TARGET_ARRAY_BUFFER: u32 = 34962;
const TARGET_ELEMENT_ARRAY_BUFFER: u32 = 34963;
const MODE_TRIANGLES: u32 = 4;

/// Entity kinds whose faces carry a reliable outward winding.
const SOLID_KINDS: &[&str] = &["Solid3D", "Region", "Body", "Surface"];
/// Entity kinds whose face winding comes from user-ordered vertices.
const MESH_KINDS: &[&str] = &["Mesh", "PolyfaceMesh", "PolygonMesh"];
/// Entity kind of loose 3D faces, which the scene compiler draws unlit.
const FACE_KIND: &str = "Face3D";

/// Options for [`export_document`].
#[derive(Debug, Clone, Default, PartialEq)]
pub struct GlbOptions {
    /// Chord tolerance for curved ACIS faces, in drawing units. `None` uses
    /// the renderer's derived tolerance, which is meant for a GPU that
    /// redraws spheres and tori analytically and is usually too coarse for
    /// an export. See [`CompileOptions::chord_tolerance`].
    pub chord_tolerance: Option<f64>,
    /// `$INSUNITS` code to use instead of the drawing's own, for drawings
    /// whose header is wrong. `0` (unitless) is read as millimetres.
    pub unit_override: Option<i16>,
    /// Close gaps narrower than this, in drawing units: cover open seams
    /// between unsewn faces and fill small holes. `None` writes the faceted
    /// shells as they are. See [`GapRepairReport`].
    pub close_gaps: Option<f64>,
    /// XDATA applications to read a material name from, in priority order.
    /// For each listed application the fill's source entity is asked first,
    /// then the inserts it sits in, innermost first; the first non-blank
    /// string value of the application's record is the name, without a
    /// trailing ` (category)` (`Steel (metal)` is `Steel`). Named fills go
    /// to one glTF material per name, named exactly so whatever the layer,
    /// colour, and opacity of the fills (those of the first fill are kept),
    /// with `extras.xdataMaterial` and `extras.xdataMaterialSource` (the
    /// application). Empty, the default, reads no XDATA: the output is the
    /// same as without this option.
    pub material_xdata: Vec<String>,
}

/// Options for [`scene_to_glb`], which has no document to read them from.
#[derive(Debug, Clone, PartialEq)]
pub struct SceneGlbOptions {
    /// Metres per drawing unit.
    pub metres_per_unit: f64,
    /// Name of the drawing unit, written to the root node's `extras`.
    pub source_unit: String,
    /// `$INSUNITS` code the unit came from.
    pub insunits: i16,
    /// Drawing point that becomes the glTF origin, in drawing units.
    pub base_point: Vector3,
    /// Fill sources whose material must be `doubleSided`. Matched against
    /// [`EntityRef::handle`](render::EntityRef::handle).
    pub double_sided_sources: HashSet<Handle>,
    /// Chord tolerance the scene was compiled with, for the report only.
    pub chord_tolerance: Option<f64>,
    /// As [`GlbOptions::close_gaps`].
    pub close_gaps: Option<f64>,
}

impl Default for SceneGlbOptions {
    fn default() -> Self {
        Self {
            metres_per_unit: 0.001,
            source_unit: "millimeters".to_string(),
            insunits: 4,
            base_point: Vector3::ZERO,
            double_sided_sources: HashSet::new(),
            chord_tolerance: None,
            close_gaps: None,
        }
    }
}

/// One written material.
#[derive(Debug, Clone, PartialEq)]
pub struct MaterialReport {
    /// glTF material name.
    pub name: String,
    /// DWG layer the fills sit on (after layer-0 inheritance in blocks).
    pub layer: String,
    /// sRGB colour. ACI 7 is written as white.
    pub rgb: [u8; 3],
    /// 0 is fully transparent, 1 is opaque.
    pub opacity: f32,
    pub double_sided: bool,
    pub triangle_count: usize,
    pub vertex_count: usize,
    /// Material name read from XDATA ([`GlbOptions::material_xdata`]); the
    /// glTF material is named after it.
    pub xdata_material: Option<String>,
    /// XDATA application the name came from.
    pub xdata_material_source: Option<String>,
}

/// Fills that were not written, grouped by source kind and reason.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DroppedFills {
    /// Entity kind of the fill's source, or `"unknown"`.
    pub kind: String,
    pub reason: String,
    pub fills: usize,
    pub triangles: usize,
}

/// What the optional gap repair did, summed over all solids.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GapRepairReport {
    /// Widest gap closed, in drawing units.
    pub limit: f64,
    /// Open edges in the faceted solids before the repair, and those left
    /// neither filled nor bridged: wider than the limit, or an open sheet in
    /// the source.
    pub open_edges_before: usize,
    pub open_edges_after: usize,
    /// Open edges covered by a bridge to the far side of a crack.
    pub edges_bridged: usize,
    /// Small holes filled.
    pub holes_filled: usize,
    /// Solids that had open edges before the repair.
    pub solids_repaired: usize,
}

/// What [`export_document`] or [`scene_to_glb`] wrote, and what it left out.
#[derive(Debug, Clone, PartialEq)]
pub struct ExportReport {
    /// Unit name, for example `"millimeters"`. Unitless drawings report
    /// `"millimeters"` with [`insunits`](Self::insunits) 0.
    pub source_unit: String,
    /// `$INSUNITS` code that was used (after any override).
    pub insunits: i16,
    pub metres_per_unit: f64,
    /// `$INSBASE`, in drawing units. This point is the glTF origin.
    pub base_point: [f64; 3],
    pub chord_tolerance: Option<f64>,
    pub triangle_count: usize,
    pub vertex_count: usize,
    /// Bounds of the written triangles in millimetres, in the drawing's own
    /// Z-up axes, relative to [`base_point`](Self::base_point). `None` when
    /// nothing was written.
    pub bbox_mm: Option<([f64; 3], [f64; 3])>,
    pub materials: Vec<MaterialReport>,
    pub dropped: Vec<DroppedFills>,
    /// Zero-area triangles removed from otherwise written fills.
    pub degenerate_triangles: usize,
    /// Entities the scene compiler skipped, with its reason.
    pub skipped: Vec<SkippedEntity>,
    /// Entities the scene compiler drew as an extents stand-in. Their stand-in
    /// is strokes only, so nothing of them reaches the GLB.
    pub fallbacks: Vec<FallbackEntry>,
    /// Set when [`GlbOptions::close_gaps`] was used.
    pub gap_repair: Option<GapRepairReport>,
    /// As [`GlbOptions::material_xdata`].
    pub material_xdata: Vec<String>,
}

/// A written GLB file and its report.
#[derive(Debug, Clone)]
pub struct GlbExport {
    pub glb: Vec<u8>,
    pub report: ExportReport,
}

/// Metres per drawing unit and the unit's name for an `$INSUNITS` code.
/// `None` for 0 (unitless) and unknown codes.
pub fn insunits_metres(code: i16) -> Option<(f64, &'static str)> {
    Some(match code {
        1 => (0.0254, "inches"),
        2 => (0.3048, "feet"),
        3 => (1609.344, "miles"),
        4 => (0.001, "millimeters"),
        5 => (0.01, "centimeters"),
        6 => (1.0, "meters"),
        7 => (1000.0, "kilometers"),
        8 => (2.54e-8, "microinches"),
        9 => (2.54e-5, "mils"),
        10 => (0.9144, "yards"),
        11 => (1e-10, "angstroms"),
        12 => (1e-9, "nanometers"),
        13 => (1e-6, "microns"),
        14 => (0.1, "decimeters"),
        15 => (10.0, "decameters"),
        16 => (100.0, "hectometers"),
        17 => (1e9, "gigameters"),
        18 => (1.495_978_707e11, "astronomical units"),
        19 => (9.460_730_472_580_8e15, "light years"),
        20 => (3.085_677_581_491_367e16, "parsecs"),
        21 => (1200.0 / 3937.0, "US survey feet"),
        22 => (100.0 / 3937.0, "US survey inches"),
        23 => (3600.0 / 3937.0, "US survey yards"),
        24 => (6_336_000.0 / 3937.0, "US survey miles"),
        _ => return None,
    })
}

/// The compile options [`export_document`] uses: model space, a shaded
/// visual style with object colours and no edges, and the requested chord
/// tolerance.
pub fn export_compile_options(options: &GlbOptions) -> CompileOptions {
    CompileOptions {
        visual_style: VisualStyleRequest::Standard(StandardVisualStyle::GouraudShaded),
        space: DisplaySpace::Model,
        solid_style: SolidStyle::ShadedWithEdges,
        chord_tolerance: options.chord_tolerance,
        ..CompileOptions::default()
    }
}

/// Compile model space of `doc` and write its 3D faces as GLB.
///
/// Fills are classified by their source entity: ACIS kinds are written
/// single-sided, mesh kinds and 3DFACEs double-sided (a 3DFACE, drawn unlit by
/// the scene compiler, takes the normal of each of its triangles). A lit fill whose source is some
/// other known entity (a hatch cut by an insert clip boundary picks up
/// normals, for example) is dropped. A fill whose source cannot be found is
/// written double-sided.
pub fn export_document(doc: &CadDocument, options: &GlbOptions) -> GlbExport {
    let (scene, setup) = compile_for_export(doc, options);
    let mut dropped = Dropped::default();
    let mut kept = Vec::new();
    for fill in &scene.fills {
        match classify(doc, fill) {
            Ok((double_sided, flat)) => kept.push(Kept {
                fill,
                double_sided,
                flat,
                tag: material_tag(doc, &fill.source, &options.material_xdata),
            }),
            Err((label, reason)) => dropped.add(label, reason, fill),
        }
    }
    build(kept, dropped, &setup, &scene.skipped, &scene.fallbacks)
}

/// As [`export_document`], but one GLB per top-level entity that has faces
/// (an insert counts as one entity with everything in its block), in the
/// order the entities are drawn. Every part keeps the drawing's frame: the
/// same units and `$INSBASE` origin, so parts placed at the origin line up
/// as in the drawing. Each part's report lists only its own dropped fills;
/// skipped and fallback entities are left to [`export_document`].
pub fn export_document_by_entity(
    doc: &CadDocument,
    options: &GlbOptions,
) -> Vec<(Handle, GlbExport)> {
    export_document_parts(doc, options).parts
}

/// What [`export_document_parts`] wrote.
#[derive(Debug, Clone)]
pub struct PartsExport {
    /// As [`export_document_by_entity`].
    pub parts: Vec<(Handle, GlbExport)>,
    /// Fills dropped from entities that wrote no triangles; the dropped
    /// fills of written parts are in their own reports.
    pub dropped: Vec<DroppedFills>,
    /// Entities the scene compiler skipped, as in [`ExportReport::skipped`].
    pub skipped: Vec<SkippedEntity>,
    /// Entities drawn as an extents stand-in, as in [`ExportReport::fallbacks`].
    pub fallbacks: Vec<FallbackEntry>,
    /// As [`ExportReport::source_unit`], [`ExportReport::insunits`], and
    /// [`ExportReport::metres_per_unit`], for drawings with no part.
    pub source_unit: String,
    pub insunits: i16,
    pub metres_per_unit: f64,
}

/// As [`export_document_by_entity`], from one compile, also returning the
/// skipped and fallback entities of the whole drawing.
pub fn export_document_parts(doc: &CadDocument, options: &GlbOptions) -> PartsExport {
    let (scene, setup) = compile_for_export(doc, options);
    let mut parts: Vec<(Handle, Vec<Kept<'_>>, Dropped)> = Vec::new();
    let mut slot: HashMap<Handle, usize> = HashMap::new();
    for fill in &scene.fills {
        let handle = fill.source.selection_handle();
        let index = *slot.entry(handle).or_insert_with(|| {
            parts.push((handle, Vec::new(), Dropped::default()));
            parts.len() - 1
        });
        match classify(doc, fill) {
            Ok((double_sided, flat)) => parts[index].1.push(Kept {
                fill,
                double_sided,
                flat,
                tag: material_tag(doc, &fill.source, &options.material_xdata),
            }),
            Err((label, reason)) => parts[index].2.add(label, reason, fill),
        }
    }
    let mut dropped_elsewhere = Vec::new();
    let mut written = Vec::new();
    for (handle, kept, dropped) in parts {
        if kept.is_empty() {
            dropped_elsewhere.extend(dropped.into_report());
            continue;
        }
        let part = build(kept, dropped, &setup, &[], &[]);
        if part.report.triangle_count > 0 {
            written.push((handle, part));
        } else {
            dropped_elsewhere.extend(part.report.dropped);
        }
    }
    let parts = written;
    PartsExport {
        parts,
        dropped: dropped_elsewhere,
        skipped: scene.skipped.clone(),
        fallbacks: scene.fallbacks.clone(),
        source_unit: setup.source_unit.clone(),
        insunits: setup.insunits,
        metres_per_unit: setup.metres_per_unit,
    }
}

/// A point in drawing units as a glTF translation: metres, Y-up, as the
/// writer places vertices. Use it for [`AssemblyNode::translation`].
pub fn gltf_translation(point: Vector3, metres_per_unit: f64) -> [f64; 3] {
    y_up([
        point.x * metres_per_unit,
        point.y * metres_per_unit,
        point.z * metres_per_unit,
    ])
}

fn compile_for_export(doc: &CadDocument, options: &GlbOptions) -> (Scene, Setup) {
    let code = options.unit_override.unwrap_or(doc.header.insertion_units);
    let (metres_per_unit, unit) = insunits_metres(code).unwrap_or((0.001, "millimeters"));
    let scene = render::compile(doc, &export_compile_options(options));
    let setup = Setup {
        metres_per_unit,
        source_unit: unit.to_string(),
        insunits: code,
        base_point: doc.header.model_space_insertion_base,
        chord_tolerance: options.chord_tolerance,
        close_gaps: options.close_gaps,
        material_xdata: options.material_xdata.clone(),
    };
    (scene, setup)
}

/// Whether a fill is written double-sided and whether it is a flat 3DFACE
/// fill without normals (written with its face normals), or why it is
/// dropped (entity kind label, reason).
fn classify(doc: &CadDocument, fill: &Fill) -> Result<(bool, bool), (&'static str, &'static str)> {
    let kind = doc.get_entity(fill.source.handle).map(render::entity_kind);
    let label = kind.unwrap_or("unknown");
    // The scene compiler draws a 3DFACE unlit, as AutoCAD flat-shades it.
    // It is still a real face in space, so it is written with the normal of
    // each triangle, double-sided because its corner order is the user's.
    let flat = kind == Some(FACE_KIND) && fill.normals.is_empty();
    if let Some(reason) = unwritable(fill, flat) {
        return Err((label, reason));
    }
    match kind {
        _ if flat => Ok((true, true)),
        Some(kind) if SOLID_KINDS.contains(&kind) => Ok((false, false)),
        Some(kind) if MESH_KINDS.contains(&kind) => Ok((true, false)),
        Some(_) => Err((label, "lit fill from an entity that is not a solid or mesh")),
        None => Ok((true, false)),
    }
}

/// A material name from XDATA, and the application it came from.
#[derive(Clone, PartialEq, Eq, Hash)]
struct MaterialTag {
    name: String,
    app: String,
}

/// The material name of a fill, as [`GlbOptions::material_xdata`] reads it.
fn material_tag(
    doc: &CadDocument,
    source: &render::EntityRef,
    apps: &[String],
) -> Option<MaterialTag> {
    for app in apps {
        let chain = std::iter::once(&source.handle).chain(source.insert_path.iter().rev());
        for handle in chain {
            let Some(entity) = doc.get_entity(*handle) else {
                continue;
            };
            let Some(record) = entity.common().extended_data.get_record(app) else {
                continue;
            };
            let name = record.values.iter().find_map(|value| match value {
                XDataValue::String(text) if !text.trim().is_empty() => {
                    Some(without_category(text).to_string())
                }
                _ => None,
            });
            if let Some(name) = name {
                return Some(MaterialTag {
                    name,
                    app: app.clone(),
                });
            }
        }
    }
    None
}

/// `name` without a trailing ` (category)`, as in `Steel (metal)`.
fn without_category(name: &str) -> &str {
    match name.rsplit_once(" (") {
        Some((base, _)) if name.ends_with(')') && !base.trim().is_empty() => base,
        _ => name,
    }
}

/// A fill to write, whether its material is double-sided, and its XDATA name.
struct Kept<'a> {
    fill: &'a Fill,
    double_sided: bool,
    /// A 3DFACE fill without normals: each triangle gets its face normal.
    flat: bool,
    tag: Option<MaterialTag>,
}

/// Write the lit fills of an already compiled `scene` as GLB.
///
/// Every fill with normals is written, so compile with a shaded visual style
/// and a solid style that draws faces. Materials are `doubleSided` for fills
/// whose source is listed in [`SceneGlbOptions::double_sided_sources`].
pub fn scene_to_glb(scene: &Scene, options: &SceneGlbOptions) -> GlbExport {
    let setup = Setup {
        metres_per_unit: options.metres_per_unit,
        source_unit: options.source_unit.clone(),
        insunits: options.insunits,
        base_point: options.base_point,
        chord_tolerance: options.chord_tolerance,
        close_gaps: options.close_gaps,
        material_xdata: Vec::new(),
    };
    let mut dropped = Dropped::default();
    let mut kept = Vec::new();
    for fill in &scene.fills {
        if let Some(reason) = unwritable(fill, false) {
            dropped.add("unknown", reason, fill);
            continue;
        }
        let double_sided = options.double_sided_sources.contains(&fill.source.handle);
        kept.push(Kept {
            fill,
            double_sided,
            flat: false,
            tag: None,
        });
    }
    build(kept, dropped, &setup, &scene.skipped, &scene.fallbacks)
}

/// Why a fill cannot be written, whatever its source. A `flat` fill (a
/// 3DFACE) needs no normals.
fn unwritable(fill: &Fill, flat: bool) -> Option<&'static str> {
    if fill.normals.is_empty() && !flat {
        Some("unlit fill (hatch, wipeout, 2D solid, wide polyline)")
    } else if !flat && fill.normals.len() != fill.triangles.len() {
        Some("normal count does not match the vertices")
    } else if fill.background {
        Some("background fill")
    } else if fill.style.opacity <= 0.0 {
        Some("fully transparent")
    } else {
        None
    }
}

struct Setup {
    metres_per_unit: f64,
    source_unit: String,
    insunits: i16,
    base_point: Vector3,
    chord_tolerance: Option<f64>,
    close_gaps: Option<f64>,
    material_xdata: Vec<String>,
}

#[derive(Default)]
struct Dropped {
    order: Vec<(String, String)>,
    totals: HashMap<(String, String), (usize, usize)>,
}

impl Dropped {
    fn add(&mut self, kind: &str, reason: &str, fill: &Fill) {
        let key = (kind.to_string(), reason.to_string());
        let entry = self.totals.entry(key.clone()).or_insert_with(|| {
            self.order.push(key);
            (0, 0)
        });
        entry.0 += 1;
        entry.1 += fill.triangles.len() / 3;
    }

    fn into_report(self) -> Vec<DroppedFills> {
        self.order
            .into_iter()
            .map(|key| {
                let (fills, triangles) = self.totals[&key];
                DroppedFills {
                    kind: key.0,
                    reason: key.1,
                    fills,
                    triangles,
                }
            })
            .collect()
    }
}

/// Opacity in 1/255 steps, so float noise does not split materials.
fn opacity_step(opacity: f32) -> u8 {
    (opacity.clamp(0.0, 1.0) * 255.0).round() as u8
}

#[derive(Clone, PartialEq, Eq, Hash)]
struct MaterialKey {
    layer: String,
    rgb: [u8; 3],
    alpha: u8,
    tag: Option<MaterialTag>,
}

impl MaterialKey {
    /// The key fills are grouped by: a named fill joins every fill of the
    /// same name, whatever its layer, colour, and opacity.
    fn group(&self) -> MaterialKey {
        match &self.tag {
            Some(tag) => MaterialKey {
                layer: String::new(),
                rgb: [0; 3],
                alpha: 0,
                tag: Some(tag.clone()),
            },
            None => self.clone(),
        }
    }
}

struct Primitive {
    key: MaterialKey,
    opacity: f32,
    double_sided: bool,
    positions: Vec<[f32; 3]>,
    normals: Vec<[f32; 3]>,
    uvs: Vec<[f32; 2]>,
    indices: Vec<u32>,
    weld: HashMap<[u32; 8], u32>,
}

impl Primitive {
    fn vertex(&mut self, position: [f32; 3], normal: [f32; 3], uv: [f32; 2]) -> u32 {
        let bits = |value: f32| if value == 0.0 { 0 } else { value.to_bits() };
        let key = [
            bits(position[0]),
            bits(position[1]),
            bits(position[2]),
            bits(normal[0]),
            bits(normal[1]),
            bits(normal[2]),
            bits(uv[0]),
            bits(uv[1]),
        ];
        if let Some(index) = self.weld.get(&key) {
            return *index;
        }
        let index = self.positions.len() as u32;
        self.positions.push(position);
        self.normals.push(normal);
        self.uvs.push(uv);
        self.weld.insert(key, index);
        index
    }
}

type V3 = [f64; 3];

fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn add(a: V3, b: V3) -> V3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

fn dot(a: V3, b: V3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross(a: V3, b: V3) -> V3 {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn length(a: V3) -> f64 {
    dot(a, a).sqrt()
}

fn unit(a: V3) -> Option<V3> {
    let len = length(a);
    (len.is_finite() && len > 1e-12).then(|| [a[0] / len, a[1] / len, a[2] / len])
}

/// Drawing Z-up to glTF Y-up: `(x, y, z) -> (x, z, -y)`.
fn y_up(v: V3) -> V3 {
    [v[0], v[2], -v[1]]
}

fn f32x3(v: V3) -> [f32; 3] {
    [v[0] as f32, v[1] as f32, v[2] as f32]
}

/// Box projection in glTF axes, one UV unit per metre. Each face reads as
/// unmirrored from outside, with v growing downward as glTF images do.
fn box_uv(point: V3, face_normal: V3) -> [f32; 2] {
    let [x, y, z] = point;
    let [nx, ny, nz] = face_normal;
    let sign = |value: f64| if value < 0.0 { -1.0 } else { 1.0 };
    let (u, v) = if nx.abs() >= ny.abs() && nx.abs() >= nz.abs() {
        (-z * sign(nx), -y)
    } else if ny.abs() >= nz.abs() {
        (x, z * sign(ny))
    } else {
        (x * sign(nz), -y)
    };
    [u as f32, v as f32]
}

fn build(
    kept: Vec<Kept<'_>>,
    dropped: Dropped,
    setup: &Setup,
    skipped: &[SkippedEntity],
    fallbacks: &[FallbackEntry],
) -> GlbExport {
    let base = [setup.base_point.x, setup.base_point.y, setup.base_point.z];
    let scale = setup.metres_per_unit;
    let mut primitives: Vec<Primitive> = Vec::new();
    let mut slot_of: HashMap<MaterialKey, usize> = HashMap::new();
    let mut degenerate = 0usize;
    let mut bbox: Option<(V3, V3)> = None;
    let mut gap_repair = setup.close_gaps.map(|limit| GapRepairReport {
        limit,
        open_edges_before: 0,
        open_edges_after: 0,
        edges_bridged: 0,
        holes_filled: 0,
        solids_repaired: 0,
    });

    for Kept {
        fill,
        double_sided,
        flat,
        tag,
    } in kept
    {
        let key = MaterialKey {
            layer: fill.style.layer.clone(),
            rgb: fill.style.rgb,
            alpha: opacity_step(fill.style.opacity),
            tag,
        };
        let slot = *slot_of.entry(key.group()).or_insert_with(|| {
            primitives.push(Primitive {
                key,
                opacity: fill.style.opacity.clamp(0.0, 1.0),
                double_sided: false,
                positions: Vec::new(),
                normals: Vec::new(),
                uvs: Vec::new(),
                indices: Vec::new(),
                weld: HashMap::new(),
            });
            primitives.len() - 1
        });
        let primitive = &mut primitives[slot];
        primitive.double_sided |= double_sided;

        let repaired;
        let face_normals;
        let (fill_triangles, fill_normals) = match gap_repair.as_mut() {
            // Zero normals: every vertex takes its triangle's face normal.
            _ if flat => {
                face_normals = vec![Vector3::ZERO; fill.triangles.len()];
                (fill.triangles.as_slice(), face_normals.as_slice())
            }
            Some(summary) => {
                let (triangles, normals, stats) =
                    repair::close_gaps(&fill.triangles, &fill.normals, summary.limit);
                summary.open_edges_before += stats.open_edges_before;
                summary.open_edges_after += stats.open_edges_after;
                summary.edges_bridged += stats.edges_bridged;
                summary.holes_filled += stats.holes_filled;
                if stats.open_edges_before > 0 {
                    summary.solids_repaired += 1;
                }
                repaired = (triangles, normals);
                (repaired.0.as_slice(), repaired.1.as_slice())
            }
            None => (fill.triangles.as_slice(), fill.normals.as_slice()),
        };

        for (corners, normals) in fill_triangles
            .as_chunks::<3>().0.iter()
            .zip(fill_normals.as_chunks::<3>().0.iter())
        {
            let drawing: [V3; 3] = [0, 1, 2].map(|i| {
                let p = corners[i];
                [
                    (p.x - base[0]) * scale,
                    (p.y - base[1]) * scale,
                    (p.z - base[2]) * scale,
                ]
            });
            if drawing.iter().flatten().any(|value| !value.is_finite()) {
                degenerate += 1;
                continue;
            }
            let mut points = drawing.map(y_up);
            let geometric = cross(sub(points[1], points[0]), sub(points[2], points[0]));
            let longest = (0..3)
                .map(|i| {
                    let edge = sub(points[(i + 1) % 3], points[i]);
                    dot(edge, edge)
                })
                .fold(0.0f64, f64::max);
            // Relative test only: a sub-millimetre triangle in metres has a
            // tiny cross product but is still a real triangle.
            let doubled_area = length(geometric);
            if !(doubled_area.is_finite() && doubled_area > 0.0 && doubled_area > longest * 1e-12) {
                degenerate += 1;
                continue;
            }
            let mut face = geometric.map(|value| value / doubled_area);
            let mut vertex_normals = [0, 1, 2].map(|i| {
                let n = normals[i];
                unit(y_up([n.x, n.y, n.z])).unwrap_or(face)
            });
            let summed = add(add(vertex_normals[0], vertex_normals[1]), vertex_normals[2]);
            if dot(face, summed) < 0.0 {
                points.swap(1, 2);
                vertex_normals.swap(1, 2);
                face = [-face[0], -face[1], -face[2]];
            }

            for point in &drawing {
                let mm = point.map(|value| value * 1000.0);
                bbox = Some(match bbox {
                    None => (mm, mm),
                    Some((min, max)) => (
                        [0, 1, 2].map(|i| min[i].min(mm[i])),
                        [0, 1, 2].map(|i| max[i].max(mm[i])),
                    ),
                });
            }

            for i in 0..3 {
                let index = primitive.vertex(
                    f32x3(points[i]),
                    f32x3(vertex_normals[i]),
                    box_uv(points[i], face),
                );
                primitive.indices.push(index);
            }
        }
    }
    primitives.retain(|primitive| !primitive.indices.is_empty());

    let names = material_names(&primitives);
    let materials: Vec<MaterialReport> = primitives
        .iter()
        .zip(&names)
        .map(|(primitive, name)| MaterialReport {
            name: name.clone(),
            layer: primitive.key.layer.clone(),
            rgb: primitive.key.rgb,
            opacity: primitive.opacity,
            double_sided: primitive.double_sided,
            triangle_count: primitive.indices.len() / 3,
            vertex_count: primitive.positions.len(),
            xdata_material: primitive.key.tag.as_ref().map(|tag| tag.name.clone()),
            xdata_material_source: primitive.key.tag.as_ref().map(|tag| tag.app.clone()),
        })
        .collect();

    let report = ExportReport {
        source_unit: setup.source_unit.clone(),
        insunits: setup.insunits,
        metres_per_unit: setup.metres_per_unit,
        base_point: base,
        chord_tolerance: setup.chord_tolerance,
        triangle_count: materials.iter().map(|m| m.triangle_count).sum(),
        vertex_count: materials.iter().map(|m| m.vertex_count).sum(),
        bbox_mm: bbox,
        materials,
        dropped: dropped.into_report(),
        degenerate_triangles: degenerate,
        gap_repair,
        skipped: skipped.to_vec(),
        fallbacks: fallbacks.to_vec(),
        material_xdata: setup.material_xdata.clone(),
    };
    let glb = write_glb(&primitives, &report);
    GlbExport { glb, report }
}

/// The XDATA name where there is one. Otherwise the layer name, then
/// `#RRGGBB` where a layer has several colours, then `@NN%` where names
/// still collide (one colour, several opacities), among the unnamed
/// materials only.
fn material_names(primitives: &[Primitive]) -> Vec<String> {
    let mut colours: HashMap<&str, HashSet<[u8; 3]>> = HashMap::new();
    for primitive in primitives.iter().filter(|p| p.key.tag.is_none()) {
        colours
            .entry(primitive.key.layer.as_str())
            .or_default()
            .insert(primitive.key.rgb);
    }
    let base: Vec<String> = primitives
        .iter()
        .map(|primitive| {
            let layer = &primitive.key.layer;
            if let Some(tag) = &primitive.key.tag {
                tag.name.clone()
            } else if colours[layer.as_str()].len() > 1 {
                let [r, g, b] = primitive.key.rgb;
                format!("{layer}#{r:02X}{g:02X}{b:02X}")
            } else {
                layer.clone()
            }
        })
        .collect();
    let mut uses: HashMap<&str, usize> = HashMap::new();
    for (name, primitive) in base.iter().zip(primitives) {
        if primitive.key.tag.is_none() {
            *uses.entry(name.as_str()).or_default() += 1;
        }
    }
    base.iter()
        .zip(primitives)
        .map(|(name, primitive)| {
            if primitive.key.tag.is_some() {
                name.clone()
            } else if uses[name.as_str()] > 1 {
                let percent = (primitive.key.alpha as f64 / 255.0 * 100.0).round();
                format!("{name}@{percent}%")
            } else {
                name.clone()
            }
        })
        .collect()
}

fn srgb_to_linear(channel: u8) -> f64 {
    let c = channel as f64 / 255.0;
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

/// Appends tightly packed data to the binary buffer, 4-byte aligned.
struct BinWriter {
    bin: Vec<u8>,
    views: Vec<Value>,
    accessors: Vec<Value>,
}

impl BinWriter {
    fn view(&mut self, bytes: &[u8], target: u32) -> usize {
        while !self.bin.len().is_multiple_of(4) {
            self.bin.push(0);
        }
        let offset = self.bin.len();
        self.bin.extend_from_slice(bytes);
        self.views.push(json!({
            "buffer": 0,
            "byteOffset": offset,
            "byteLength": bytes.len(),
            "target": target,
        }));
        self.views.len() - 1
    }

    fn accessor(&mut self, mut accessor: Map<String, Value>, view: usize) -> usize {
        accessor.insert("bufferView".to_string(), json!(view));
        self.accessors.push(Value::Object(accessor));
        self.accessors.len() - 1
    }

    fn vec3(&mut self, values: &[[f32; 3]], bounds: bool) -> usize {
        let bytes: Vec<u8> = values
            .iter()
            .flatten()
            .flat_map(|value| value.to_le_bytes())
            .collect();
        let view = self.view(&bytes, TARGET_ARRAY_BUFFER);
        let mut accessor = Map::new();
        accessor.insert("componentType".to_string(), json!(COMPONENT_FLOAT));
        accessor.insert("count".to_string(), json!(values.len()));
        accessor.insert("type".to_string(), json!("VEC3"));
        if bounds {
            let mut min = [f32::INFINITY; 3];
            let mut max = [f32::NEG_INFINITY; 3];
            for value in values {
                for axis in 0..3 {
                    min[axis] = min[axis].min(value[axis]);
                    max[axis] = max[axis].max(value[axis]);
                }
            }
            accessor.insert("min".to_string(), json!(min));
            accessor.insert("max".to_string(), json!(max));
        }
        self.accessor(accessor, view)
    }

    fn vec2(&mut self, values: &[[f32; 2]]) -> usize {
        let bytes: Vec<u8> = values
            .iter()
            .flatten()
            .flat_map(|value| value.to_le_bytes())
            .collect();
        let view = self.view(&bytes, TARGET_ARRAY_BUFFER);
        let mut accessor = Map::new();
        accessor.insert("componentType".to_string(), json!(COMPONENT_FLOAT));
        accessor.insert("count".to_string(), json!(values.len()));
        accessor.insert("type".to_string(), json!("VEC2"));
        self.accessor(accessor, view)
    }

    fn indices(&mut self, indices: &[u32], vertex_count: usize) -> usize {
        let (bytes, component): (Vec<u8>, u32) = if vertex_count <= u16::MAX as usize {
            (
                indices
                    .iter()
                    .flat_map(|index| (*index as u16).to_le_bytes())
                    .collect(),
                COMPONENT_U16,
            )
        } else {
            (
                indices
                    .iter()
                    .flat_map(|index| index.to_le_bytes())
                    .collect(),
                COMPONENT_U32,
            )
        };
        let view = self.view(&bytes, TARGET_ELEMENT_ARRAY_BUFFER);
        let mut accessor = Map::new();
        accessor.insert("componentType".to_string(), json!(component));
        accessor.insert("count".to_string(), json!(indices.len()));
        accessor.insert("type".to_string(), json!("SCALAR"));
        self.accessor(accessor, view)
    }
}

fn write_glb(primitives: &[Primitive], report: &ExportReport) -> Vec<u8> {
    let mut writer = BinWriter {
        bin: Vec::new(),
        views: Vec::new(),
        accessors: Vec::new(),
    };
    let mut gltf_primitives = Vec::new();
    let mut materials = Vec::new();
    for (index, (primitive, material)) in primitives.iter().zip(&report.materials).enumerate() {
        let position = writer.vec3(&primitive.positions, true);
        let normal = writer.vec3(&primitive.normals, false);
        let uv = writer.vec2(&primitive.uvs);
        let indices = writer.indices(&primitive.indices, primitive.positions.len());
        gltf_primitives.push(json!({
            "attributes": { "POSITION": position, "NORMAL": normal, "TEXCOORD_0": uv },
            "indices": indices,
            "material": index,
            "mode": MODE_TRIANGLES,
        }));

        let [r, g, b] = material.rgb;
        let mut gltf_material = Map::new();
        gltf_material.insert("name".to_string(), json!(material.name));
        gltf_material.insert(
            "pbrMetallicRoughness".to_string(),
            json!({
                "baseColorFactor": [
                    srgb_to_linear(r),
                    srgb_to_linear(g),
                    srgb_to_linear(b),
                    material.opacity as f64,
                ],
                "metallicFactor": 0.0,
                "roughnessFactor": 0.5,
            }),
        );
        if primitive.key.alpha < 255 {
            gltf_material.insert("alphaMode".to_string(), json!("BLEND"));
        }
        if material.double_sided {
            gltf_material.insert("doubleSided".to_string(), json!(true));
        }
        let mut extras = json!({
            "layer": material.layer,
            "rgb": format!("#{r:02X}{g:02X}{b:02X}"),
        });
        if let (Some(name), Some(app)) = (&material.xdata_material, &material.xdata_material_source)
        {
            extras["xdataMaterial"] = json!(name);
            extras["xdataMaterialSource"] = json!(app);
        }
        gltf_material.insert("extras".to_string(), extras);
        materials.push(Value::Object(gltf_material));
    }

    let mut extras = Map::new();
    extras.insert("source_unit".to_string(), json!(report.source_unit));
    extras.insert("insunits".to_string(), json!(report.insunits));
    extras.insert("metres_per_unit".to_string(), json!(report.metres_per_unit));
    extras.insert("base_point".to_string(), json!(report.base_point));
    if let Some((min, max)) = report.bbox_mm {
        extras.insert("bbox_mm".to_string(), json!({ "min": min, "max": max }));
    }
    extras.insert("triangle_count".to_string(), json!(report.triangle_count));
    extras.insert(
        "chord_tolerance".to_string(),
        report
            .chord_tolerance
            .map_or(Value::Null, |value| json!(value)),
    );
    extras.insert(
        "axes".to_string(),
        json!("glTF Y-up metres; drawing (x, y, z) written as (x, z, -y); bbox_mm in drawing Z-up axes"),
    );

    let mut node = Map::new();
    node.insert("name".to_string(), json!("model"));
    let mut root = Map::new();
    root.insert(
        "asset".to_string(),
        json!({
            "version": "2.0",
            "generator": concat!("acadrust ", env!("CARGO_PKG_VERSION"), " GLB export"),
        }),
    );
    root.insert("scene".to_string(), json!(0));
    root.insert("scenes".to_string(), json!([{ "nodes": [0] }]));
    if !gltf_primitives.is_empty() {
        node.insert("mesh".to_string(), json!(0));
        root.insert(
            "meshes".to_string(),
            json!([{ "name": "model", "primitives": gltf_primitives }]),
        );
        root.insert("materials".to_string(), Value::Array(materials));
        root.insert("accessors".to_string(), Value::Array(writer.accessors));
        root.insert("bufferViews".to_string(), Value::Array(writer.views));
        root.insert(
            "buffers".to_string(),
            json!([{ "byteLength": writer.bin.len() }]),
        );
    }
    node.insert("extras".to_string(), Value::Object(extras));
    root.insert("nodes".to_string(), json!([Value::Object(node)]));
    glb_container(&Value::Object(root), writer.bin)
}

/// The GLB container: header, JSON chunk padded with spaces, and a BIN chunk
/// padded with zeros when there is binary data.
fn glb_container(root: &Value, mut bin: Vec<u8>) -> Vec<u8> {
    let mut json_bytes = serde_json::to_vec(root).expect("glTF JSON is always serializable");
    while !json_bytes.len().is_multiple_of(4) {
        json_bytes.push(b' ');
    }
    while !bin.len().is_multiple_of(4) {
        bin.push(0);
    }

    let has_bin = !bin.is_empty();
    let total = 12 + 8 + json_bytes.len() + if has_bin { 8 + bin.len() } else { 0 };
    let mut glb = Vec::with_capacity(total);
    glb.extend_from_slice(&GLB_MAGIC.to_le_bytes());
    glb.extend_from_slice(&GLB_VERSION.to_le_bytes());
    glb.extend_from_slice(&(total as u32).to_le_bytes());
    glb.extend_from_slice(&(json_bytes.len() as u32).to_le_bytes());
    glb.extend_from_slice(&CHUNK_JSON.to_le_bytes());
    glb.extend_from_slice(&json_bytes);
    if has_bin {
        glb.extend_from_slice(&(bin.len() as u32).to_le_bytes());
        glb.extend_from_slice(&CHUNK_BIN.to_le_bytes());
        glb.extend_from_slice(&bin);
    }
    glb
}

impl ExportReport {
    /// The report as pretty-printed JSON, for a side-car `.report.json`.
    pub fn to_json(&self) -> String {
        let handle = |handle: Handle| format!("{:X}", handle.value());
        let source = |source: &render::EntityRef| {
            json!({
                "handle": handle(source.handle),
                "insert_path": source.insert_path.iter().map(|h| handle(*h)).collect::<Vec<_>>(),
            })
        };
        let value = json!({
            "source_unit": self.source_unit,
            "insunits": self.insunits,
            "metres_per_unit": self.metres_per_unit,
            "base_point": self.base_point,
            "chord_tolerance": self.chord_tolerance,
            "triangle_count": self.triangle_count,
            "vertex_count": self.vertex_count,
            "bbox_mm": self.bbox_mm.map(|(min, max)| json!({ "min": min, "max": max })),
            "materials": self.materials.iter().map(|m| {
                let [r, g, b] = m.rgb;
                json!({
                    "name": m.name,
                    "layer": m.layer,
                    "rgb": format!("#{r:02X}{g:02X}{b:02X}"),
                    "opacity": m.opacity,
                    "double_sided": m.double_sided,
                    "triangle_count": m.triangle_count,
                    "vertex_count": m.vertex_count,
                    "xdata_material": m.xdata_material,
                    "xdata_material_source": m.xdata_material_source,
                })
            }).collect::<Vec<_>>(),
            "dropped": self.dropped.iter().map(|d| json!({
                "kind": d.kind,
                "reason": d.reason,
                "fills": d.fills,
                "triangles": d.triangles,
            })).collect::<Vec<_>>(),
            "degenerate_triangles": self.degenerate_triangles,
            "material_xdata": self.material_xdata,
            "gap_repair": self.gap_repair.map(|g| json!({
                "limit": g.limit,
                "open_edges_before": g.open_edges_before,
                "open_edges_after": g.open_edges_after,
                "edges_bridged": g.edges_bridged,
                "holes_filled": g.holes_filled,
                "solids_repaired": g.solids_repaired,
            })),
            "skipped": self.skipped.iter().map(|s| json!({
                "kind": s.kind,
                "reason": s.reason,
                "source": source(&s.source),
            })).collect::<Vec<_>>(),
            "fallbacks": self.fallbacks.iter().map(|f| json!({
                "kind": f.kind,
                "reason": "no dedicated draw arm yet; drawn as an extents stand-in, not exported",
                "source": source(&f.source),
            })).collect::<Vec<_>>(),
        });
        serde_json::to_string_pretty(&value).expect("report JSON is always serializable")
    }
}
