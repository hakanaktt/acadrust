//! TIN surfaces built from points (`AECC_TIN_SURFACE`).

use super::label_group_edit::same_record_bits;
use super::support::*;
use crate::classes::ToolsetEntity;
use crate::io::dwg::dwg_stream_writers::object_writer::DwgObjectWriter;
use super::tree::{ensure_surface_tree, KEY_SURFACE_STYLES};
use crate::entities::{EntityCommon, EntityType, ExtendedEntityData};
use crate::error::DxfError;
use crate::io::dwg::dwg_stream_writers::DwgMergedWriter;
use crate::classes::aec::civil::tin::AUTO_REBUILD;
use crate::classes::aec::civil::{TinBoundaryType, TinBreaklineType, TinCrossingElevation, TinDefinition, TinLines, TinOperation};
use crate::types::{Handle, Vector2, Vector3};
use crate::CadDocument;
pub use super::engine::Triangulation;
use super::engine::engine;

/// How far the four bounding corners lie outside the points' extents.
pub(super) const CORNER_MARGIN: f64 = 100.0;
/// Flags of a bounding corner and of a surface point.
const CORNER: u32 = 0x8440;
const POINT: u32 = 0x80;

impl Triangulation {
    /// The triangulation of a surface with no data: the four bounding
    /// corners at the drawing extremes, each with no incident triangle, and
    /// no triangles — the record the application writes for a surface it
    /// has not built (the "EG" shell of the tutorials' `Surface-2.dwg`).
    fn empty() -> Triangulation {
        let m = f64::MAX;
        Triangulation {
            vertices: vec![
                Vector3::new(m, m, m),
                Vector3::new(-m, m, m),
                Vector3::new(-m, -m, -m),
                Vector3::new(m, -m, -m),
            ],
            triangles: Vec::new(),
        }
    }

    /// The triangle across the edge that starts at each vertex.
    fn neighbors(&self) -> Vec<[i32; 3]> {
        let mut by_edge = std::collections::HashMap::new();
        for (t, tri) in self.triangles.iter().enumerate() {
            for k in 0..3 {
                by_edge.insert((tri[k], tri[(k + 1) % 3]), t as i32);
            }
        }
        self.triangles.iter().map(|tri| [0, 1, 2].map(|k| *by_edge.get(&(tri[(k + 1) % 3], tri[k])).unwrap_or(&-1))).collect()
    }
}

/// The drawing's default surface style (see [`default_style`]); `None` in
/// a drawing without a surface style collection.
pub fn default_surface_style(doc: &CadDocument) -> Option<Handle> {
    default_style(doc).map(Handle::new)
}

/// The surface style a command's settings give a new surface: the
/// settings node named `command` (`AeccCreateSurface`,
/// `AeccCreateGradingGroup`, `AeccCreateCropSurface`, ...) and then the
/// nodes it inherits from (its owners) up to the root, the first surface
/// style each holds. A node keeps a style only where it overrides the one
/// above it. `None` when no node gives one (see [`default_surface_style`]).
pub fn command_surface_style(doc: &CadDocument, command: &str) -> Option<Handle> {
    let node = |a: &crate::classes::ToolsetObject| a.dxf_name == "AECC_SETTINGS_NODE";
    let mut at = doc.objects.values().find_map(|o| match o {
        crate::objects::ObjectType::Civil(a) if node(a) && a.decode().strings.first().is_some_and(|s| s == command) => Some(a),
        _ => None,
    })?;
    loop {
        // ponytail: the first surface style of the node; a node with two
        // surface style settings would need their keys.
        let style = at.decode().handles.into_iter().find(|h| object(doc, Handle::new(*h)).is_some_and(|o| o.dxf_name == "AECC_SURFACE_STYLE"));
        if let Some(h) = style {
            return Some(Handle::new(h));
        }
        at = object(doc, at.owner).filter(|a| node(a))?;
    }
}

/// The object layer the drawing's settings give a class of objects
/// (`AeccDbSurfaceTin`, `AeccDbSurfaceGrid`, ...): the first layer name of
/// the class node (`AECC_CLASS_NODE`, texts: the class, the layer between
/// empty texts, the label layer, the class again). `None` when the
/// drawing has no node for the class.
pub fn object_layer(doc: &CadDocument, class: &str) -> Option<String> {
    doc.objects.values().find_map(|o| match o {
        crate::objects::ObjectType::Civil(a) if a.dxf_name == "AECC_CLASS_NODE" => {
            let texts = a.decode().strings;
            (texts.first().map(String::as_str) == Some(class)).then(|| texts.into_iter().skip(1).find(|t| !t.is_empty() && t != class))?
        }
        _ => None,
    })
}

/// What a new surface shows besides its geometry.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SurfaceProperties {
    pub name: String,
    pub description: String,
    /// The surface style; the drawing's default surface style when `None`.
    pub style: Option<Handle>,
    /// The layer, which must exist; layer "0" when `None`.
    pub layer: Option<String>,
}

/// The drawing's default surface style: the first style of the style
/// tree's surface style collection.
pub(super) fn default_style(doc: &CadDocument) -> Option<u64> {
    let tree = read_node(doc, root_node(doc, 31)?)?;
    let head = tree.children.iter().find(|c| c.0 == KEY_SURFACE_STYLES)?.1;
    object(doc, Handle::new(head))?.decode().handles.first().copied().filter(|h| *h != 0)
}

/// A 16-byte identifier, unique per call.
fn new_guid(seed: u64) -> [u8; 16] {
    use std::hash::{BuildHasher, Hasher};
    let half = |salt: u64| {
        let mut h = std::collections::hash_map::RandomState::new().build_hasher();
        h.write_u64(seed ^ salt);
        h.finish().to_le_bytes()
    };
    let (a, b) = (half(1), half(2));
    let mut g = [0; 16];
    g[..8].copy_from_slice(&a);
    g[8..].copy_from_slice(&b);
    g
}

/// The definitions block (see `tin::read_definitions`): head (10 bits
/// 8 + count / 32 + 32 x (count % 32), RC 2 + 8 x count wrapped, RC 4
/// with a boundary holding its own lines else 2, RC 0x81 with contours else
/// 0x80), 2 bits (00 with contours), BL 0, BS 0x800C and B holding 1 + the
/// breaklines holding their own lines (no source objects), the definitions, BL 0 (four-byte
/// form), BL options, 2 bits. `rebuilt` writes the operations the way the
/// application does after the rebuild it runs on every edit (see
/// [`write_operation`]).
pub(super) fn write_definitions(w: &mut DwgMergedWriter, definitions: &[TinDefinition], auto_rebuild: bool, seed: u64, rebuilt: bool) {
    let n = definitions.len() as u32;
    let contours = definitions.iter().any(|d| matches!(d.operation, TinOperation::Contours(_)));
    // Measured: lines kept as source objects count in neither (a detached
    // surface's, every line an object of a null source: 2 and 1; one
    // breakline of an entity added to 31 of their own: 32).
    let boundary = definitions.iter().any(|d| matches!(&d.operation, TinOperation::Boundary { lines, .. } if lines.objects == 0));
    let breaklines = definitions.iter().filter(|d| matches!(&d.operation, TinOperation::Breaklines(_, lines) if lines.objects == 0)).count() as u16 + 1;
    // Past 31 definitions the low five bits count the whole 32s (measured:
    // 154 definitions, 1101001100 and the byte D2).
    bits(w, &format!("{:010b}", (8 + n / 32) | (n % 32) << 5));
    w.write_bytes(&[(2 + 8 * n) as u8, if boundary { 4 } else { 2 }, if contours { 0x81 } else { 0x80 }]);
    bits(w, if contours { "00" } else { "10" });
    w.write_bit_long(0);
    // The BS in its 16-bit form.
    w.write_2bits(0);
    w.write_bytes(&(0x800C_u16 | ((breaklines >> 1) << 8)).to_le_bytes());
    w.write_bit(breaklines & 1 == 1);
    for (k, d) in definitions.iter().enumerate() {
        // A caller's own id is kept, so a surface built twice writes the same record.
        let guid = if d.id == [0; 16] { new_guid(seed ^ ((k as u64 + 1) << 32)) } else { d.id };
        write_operation(w, &d.operation, guid, rebuilt);
    }
    w.write_2bits(0);
    w.write_raw_long(0);
    w.write_bit_long(0xAC15_0A00_u32 as i32 | if auto_rebuild { AUTO_REBUILD } else { 0 });
    bits(w, "00");
}

fn write_raw_vertices(w: &mut DwgMergedWriter, vertices: &[Vector2]) {
    w.write_bit_long(vertices.len() as i32);
    for v in vertices {
        w.write_raw_double(v.x);
        w.write_raw_double(v.y);
    }
}

fn write_points(w: &mut DwgMergedWriter, points: &[Vector3]) {
    w.write_bit_long(points.len() as i32);
    for p in points {
        w.write_bit_double(p.x);
        w.write_bit_double(p.y);
        w.write_bit_double(p.z);
    }
}

/// `BL kind, BL flags (9; 4 for other object-backed operations, 2 proximity), BL 16, GUID, BL k`
/// and the kind's data (see `tin::read_operation`). `rebuilt` writes the
/// flags the application records after the rebuild it runs on an edit:
/// every operation then keeps 0x04 clear with its source linked (a
/// captured boundary edit keeps flags 9; with 0x04 set the same stored
/// mesh opens as out of date).
fn write_operation(w: &mut DwgMergedWriter, operation: &TinOperation, guid: [u8; 16], rebuilt: bool) {
    let lines = match operation {
        TinOperation::Breaklines(_, l) | TinOperation::Contours(l) | TinOperation::Boundary { lines: l, .. } | TinOperation::WallBreaklines { lines: l, .. } => Some(l),
        _ => None,
    };
    let kind = match operation {
        TinOperation::AddPoints(_) => 47,
        TinOperation::PointGroup => 0,
        TinOperation::Breaklines(t, _) => *t as i32,
        TinOperation::Contours(_) => 27,
        TinOperation::Boundary { .. } => 13,
        TinOperation::AddVertex(_) => 1,
        TinOperation::DeleteVertex(_) => 2,
        TinOperation::MoveVertex { .. } => 8,
        TinOperation::SwapEdge(_) => 9,
        TinOperation::Raise(_) => 17,
        TinOperation::VertexElevation(_) => 20,
        TinOperation::AddLine(..) => 22,
        TinOperation::DeleteLine(_) => 23,
        TinOperation::Import { .. } => 33,
        TinOperation::Transform(_) => 34,
        TinOperation::DeleteLines(_) => 35,
        TinOperation::DeleteVertices(_) => 36,
        TinOperation::VerticesElevation { .. } => 37,
        TinOperation::WallBreaklines { .. } => 16,
        TinOperation::Faces { .. } => 42,
        TinOperation::Smooth { .. } => 11,
        TinOperation::TinDemFile { .. } => 28,
        TinOperation::Kind40(_) => 40,
        TinOperation::PasteSurface => 12,
        TinOperation::DrawingObjects { .. } => 31,
        TinOperation::PointFile { .. } => 30,
        TinOperation::CorridorSurface(_) => 41,
        TinOperation::TinFile { .. } => 5,
        TinOperation::MinimizeFlatAreas { .. } => 25,
        TinOperation::GradingGroup => 29,
        TinOperation::Simplify { .. } => 43,
        TinOperation::TinVolume { .. } => 6,
        TinOperation::GridVolume { .. } => 3,
        TinOperation::DemFile { .. } => 7,
    };
    let k = lines.map_or(0, |l| l.objects as i32 + l.polylines.len() as i32);
    // Civil's rebuilt Standard operations leave 0x04 clear even when the
    // source remains linked. Setting it opens the computed mesh as out of date.
    let object_flag = !rebuilt
        && lines.is_some_and(|l| l.objects > 0)
        && !matches!(operation, TinOperation::Breaklines(TinBreaklineType::Standard, _));
    let proximity = matches!(operation, TinOperation::Breaklines(TinBreaklineType::Proximity, _));
    let delta = matches!(operation, TinOperation::VerticesElevation { delta: true, .. });
    w.write_bit_long(kind);
    w.write_bit_long(9 | if object_flag { 4 } else { 0 } | if proximity { 2 } else { 0 } | if delta { 0x20 } else { 0 });
    w.write_bit_long(16);
    w.write_bytes(&guid);
    w.write_bit_long(k);
    if let Some(l) = lines {
        w.write_bit_long(l.objects as i32);
        w.write_bit_double(l.mid_ordinate);
        w.write_bit_long(l.polylines.len() as i32);
        for p in &l.polylines {
            write_points(w, p);
        }
        w.write_bit_long(k);
        for e in 1..=k {
            w.write_bit_long(e);
        }
        w.write_bit_double(l.maximum_distance);
        w.write_bit_double(l.weeding_distance);
        w.write_bit_double(l.weeding_angle);
    }
    let v2 = |w: &mut DwgMergedWriter, v: &Vector2| {
        w.write_bit_double(v.x);
        w.write_bit_double(v.y);
    };
    match operation {
        TinOperation::AddPoints(p) => write_points(w, p),
        TinOperation::Contours(_) => w.write_bit_long(0),
        TinOperation::Boundary { boundary_type, non_destructive, .. } => {
            w.write_bit_long(*boundary_type as i32);
            w.write_bit_long(i32::from(*non_destructive));
        }
        TinOperation::AddVertex(p) | TinOperation::VertexElevation(p) => {
            w.write_bit_double(p.x);
            w.write_bit_double(p.y);
            w.write_bit_double(p.z);
        }
        TinOperation::DeleteVertex(p) | TinOperation::SwapEdge(p) | TinOperation::DeleteLine(p) => v2(w, p),
        TinOperation::MoveVertex { from, to } => {
            v2(w, from);
            v2(w, to);
        }
        TinOperation::AddLine(a, b) => {
            v2(w, a);
            v2(w, b);
        }
        TinOperation::Raise(d) => w.write_bit_double(*d),
        TinOperation::Import { file_time, value } => {
            w.write_bit_long((file_time >> 32) as i32);
            w.write_bit_long(*file_time as i32);
            w.write_bit_long(*value);
        }
        TinOperation::PointFile { file_time, options } => {
            w.write_bit_long((file_time >> 32) as i32);
            w.write_bit_long(*file_time as i32);
            bits(w, &format!("{:03b}", options & 7));
        }
        TinOperation::DeleteLines(p) | TinOperation::DeleteVertices(p) => write_raw_vertices(w, p),
        TinOperation::VerticesElevation { vertices, elevation, .. } => {
            write_raw_vertices(w, vertices);
            w.write_bit_double(*elevation);
        }
        TinOperation::WallBreaklines { stored, elevations, .. } => {
            for v in stored {
                w.write_bit_long(*v);
            }
            w.write_bit_long(elevations.len() as i32);
            for e in elevations {
                w.write_bit_double(*e);
            }
        }
        TinOperation::Faces { object_type, maintain_edges, points, edges } => {
            w.write_bit_long(*object_type);
            w.write_bit_long(i32::from(*maintain_edges));
            write_points(w, points);
            w.write_bit_long(edges.len() as i32);
            for [a, b] in edges {
                w.write_bit_long(*a);
                w.write_bit_long(*b);
            }
        }
        TinOperation::Smooth { a, c, nugget, options, samples, points } => {
            w.write_bit_double(*a);
            w.write_bit_double(*c);
            w.write_bit_double(*nugget);
            w.write_bit_long(*options);
            write_points(w, samples);
            write_points(w, points);
        }
        TinOperation::Transform(m) => {
            for v in m {
                w.write_raw_double(*v);
            }
            w.write_bit_long(0);
        }
        TinOperation::Kind40(v) => w.write_bit_long(*v),
        TinOperation::DrawingObjects { object_type, maintain_edges, points } => {
            w.write_bit_long(*object_type);
            w.write_bit_long(i32::from(*maintain_edges));
            write_points(w, points);
        }
        TinOperation::CorridorSurface(id) => w.write_bytes(id),
        TinOperation::TinFile { file_time } => {
            w.write_bit_long((file_time >> 32) as i32);
            w.write_bit_long(*file_time as i32);
        }
        TinOperation::MinimizeFlatAreas { counts, options } => {
            w.write_bit_long(counts[0]);
            w.write_bit_long(counts[1]);
            w.write_bit_long(*options);
        }
        TinOperation::Simplify { method, options, percentage, elevation_change, region, removed } => {
            w.write_bit_long(*method);
            w.write_bit_long(*options);
            w.write_bit_double(*percentage);
            w.write_bit_double(*elevation_change);
            w.write_bit_long(*region);
            w.write_bit_long(*removed);
        }
        TinOperation::TinVolume { cut_factor, fill_factor } => {
            w.write_bit_double(*cut_factor);
            w.write_bit_double(*fill_factor);
        }
        TinOperation::GridVolume { cut_factor, fill_factor, spacing, stored, orientation } => {
            for v in [*cut_factor, *fill_factor, spacing.x, spacing.y, stored[0], stored[1], *orientation] {
                w.write_bit_double(v);
            }
        }
        TinOperation::DemFile { file_time, stored, options } | TinOperation::TinDemFile { file_time, stored, options } => {
            w.write_bit_long((file_time >> 32) as i32);
            w.write_bit_long(*file_time as i32);
            if let Some(v) = stored {
                w.write_raw_long(*v as i32);
                w.write_raw_long((v >> 32) as i32);
            }
            bits(w, &format!("{:03b}", options & 7));
        }
        TinOperation::PointGroup | TinOperation::PasteSurface | TinOperation::GradingGroup | TinOperation::Breaklines(..) => {}
    }
}

/// A triangulation block: the four corners first, `hidden` by triangle.
pub(super) fn triangulation(w: &mut DwgMergedWriter, tin: &Triangulation, hidden: &[bool]) {
    let neighbors = tin.neighbors();
    // A vertex of a shell surface has no incident triangle (-1); on a
    // built surface every vertex lies on one.
    let mut incident = vec![-1i32; tin.vertices.len()];
    for (t, tri) in tin.triangles.iter().enumerate() {
        for v in tri {
            incident[*v] = t as i32;
        }
    }
    // A built surface's corners carry the hidden-triangle bits (0x8440);
    // the shell stores the bare corner flag (0x40), the app's form.
    let corner = if tin.triangles.is_empty() { 0x40 } else { CORNER };
    w.write_bit_long(tin.vertices.len() as i32);
    for c in 0..4 {
        w.write_bit_long(c);
    }
    for (i, v) in tin.vertices.iter().enumerate() {
        w.write_raw_long((if i < 4 { corner } else { POINT }) as i32);
        w.write_raw_long(incident[i]);
        w.write_raw_double(v.x);
        w.write_raw_double(v.y);
        w.write_raw_double(v.z);
    }
    w.write_bit_long(tin.triangles.len() as i32);
    for ((tri, n), h) in tin.triangles.iter().zip(&neighbors).zip(hidden) {
        for v in tri {
            w.write_raw_long(*v as i32);
        }
        for t in n {
            w.write_raw_long(*t);
        }
        w.write_raw_long(i32::from(*h));
        w.write_raw_long(-1);
    }
}

/// The surface record:
///
/// ```text
/// BL 80, 2 bits 11, BL 0x1554C738, BL 0x087C1120, BL 5 (version)
/// BL 8 keys: 0x03011E29 RC 1, 0x0D011E25 BL 0, 0x02011E26 BD DBL_MAX,
///   0x0B001081 BL 2, BL 0, BL 0 (geometry stamp), 0x03001093 RC 0,
///   0x0201230C BD 0, 0x02011E27 BD DBL_MAX, 0x01011E28 BL 8
/// BL 0 (byte form), 121 zero bits, 3BD origin 0, 9 BD identity, BD 1
/// RC 1 item, 5 bits 8 + definition count / 32
/// the definitions (`write_definitions`)
/// RL -1, RS 0x04A2, RC 2, RS 0, RS 0x2A3C, "MMS01"
/// triangulation: BL vertex count, BL 0, 1, 2, 3 (the corners),
///   per vertex RL flags (corner 0x8440, point 0x80), RL a triangle using
///   it, 3 RD; BL triangle count, per triangle 3 RL vertices, 3 RL
///   neighbours, RL flags (1 hidden), RL -1
/// BL 0, BL 0 (1 with a snapshot: "MMS01", the snapshot's triangulation
///   as above, BL 0), BL 0, B 0, BS 0x04BE
/// references: soft pointer 0, hard owner 0, the definitions' sources,
///   hard pointer 0, style
/// texts: "", "", the definitions' names, name, "", ""
/// ```
///
/// `rebuilt` writes the
/// definitions' operation flags the way the application records them
/// after the rebuild it runs on an edit (see [`write_operation`]).
#[expect(clippy::too_many_arguments, reason = "one argument per field of the record it writes")]
pub(super) fn write_surface(doc: &mut CadDocument, common: EntityCommon, name: &str, description: &str, definitions: &[TinDefinition], auto_rebuild: bool, tin: &Triangulation, hidden: &[bool], snapshot: Option<(&Triangulation, &[bool])>, style: u64, rebuilt: bool) -> Result<Handle, DxfError> {
    let byte = |w: &mut DwgMergedWriter, v: u8| bits(w, &format!("{v:08b}"));
    let seed = common.handle.value() ^ tin.vertices.len() as u64;
    let mut refs = vec![soft_pointer(0), Ref(crate::io::dwg::dwg_reference_type::DwgReferenceType::HardOwnership, 0)];
    refs.extend(definitions.iter().flat_map(|d| d.sources.iter().map(|h| hard_pointer(*h))));
    refs.extend([hard_pointer(0), hard_pointer(style)]);
    let mut strings = vec![String::new(), String::new()];
    strings.extend(definitions.iter().flat_map(|d| d.texts.iter().cloned()));
    // The name, the description and one empty text.
    strings.extend([name.to_string(), description.to_string(), String::new()]);
    put_entity(
        doc,
        "AECC_TIN_SURFACE",
        common,
        |w| {
            w.write_bit_long(80);
            bits(w, "11");
            for v in [0x1554_C738, 0x087C_1120, 5, 8] {
                w.write_bit_long(v);
            }
            w.write_bit_long(0x0301_1E29);
            byte(w, 1);
            w.write_bit_long(0x0D01_1E25);
            w.write_bit_long(0);
            w.write_bit_long(0x0201_1E26);
            w.write_bit_double(f64::MAX);
            for v in [0x0B00_1081, 2, 0, 0, 0x0300_1093] {
                w.write_bit_long(v);
            }
            byte(w, 0);
            w.write_bit_long(0x0201_230C);
            w.write_bit_double(0.0);
            w.write_bit_long(0x0201_1E27);
            w.write_bit_double(f64::MAX);
            w.write_bit_long(0x0101_1E28);
            w.write_bit_long(8);
            bl_byte(w, 0);
            bits(w, &"0".repeat(121));
            for v in [0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 1.0] {
                w.write_bit_double(v);
            }
            byte(w, 1);
            // Measured: the head's whole 32s again (154 definitions 01100,
            // 32 01001); the application refuses the surface otherwise.
            bits(w, &format!("{:05b}", 8 + definitions.len() / 32));
            write_definitions(w, definitions, auto_rebuild, seed, rebuilt);
            w.write_raw_long(-1);
            w.write_bytes(&[0xA2, 0x04, 2, 0, 0, 0x3C, 0x2A]);
            w.write_bytes(b"MMS01");
            triangulation(w, tin, hidden);
            w.write_bit_long(0);
            match snapshot {
                Some((s, h)) => {
                    w.write_bit_long(1);
                    w.write_bytes(b"MMS01");
                    triangulation(w, s, h);
                    w.write_bit_long(0);
                }
                None => w.write_bit_long(0),
            }
            bits(w, "100");
            w.write_bit_short(VERSION);
        },
        Body { refs, strings },
    )
}

/// The geometry a definition's sources bring in, for the triangulation:
/// a point group's points (from the drawing's COGO points), the vertices of
/// the lines, 2D and 3D polylines and feature lines lines come from (a
/// feature line's arcs tessellated to the operation's mid-ordinate
/// distance). Point files and corridor surfaces bring none (the
/// application adds them when it rebuilds the surface); pasted surfaces
/// are read by `add_surface`.
pub(super) fn with_source_geometry(doc: &CadDocument, definitions: &[TinDefinition]) -> Result<Vec<TinDefinition>, DxfError> {
    let shape = |h: u64, mid_ordinate: f64| -> Result<Vec<Vector3>, DxfError> {
        match doc.get_entity(Handle::new(h)) {
            Some(EntityType::Line(l)) => Ok(vec![l.start, l.end]),
            Some(EntityType::LwPolyline(p)) => {
                let mut v: Vec<Vector3> = p.vertices.iter().map(|v| Vector3::new(v.location.x, v.location.y, p.elevation)).collect();
                if p.is_closed {
                    v.extend(v.first().copied());
                }
                Ok(v)
            }
            Some(EntityType::Polyline3D(p)) => {
                let mut v: Vec<Vector3> = p.vertices.iter().map(|v| v.position).collect();
                if p.is_closed() {
                    v.extend(v.first().copied());
                }
                Ok(v)
            }
            _ => super::site::feature_line_vertices(doc, Handle::new(h))
                .map(|v| feature_line_points(&v, mid_ordinate).into_iter().map(|p| Vector3::new(feature_line_plan(p.x), feature_line_plan(p.y), p.z)).collect())
                .ok_or_else(|| invalid("a line source is not a line, a polyline, a 3D polyline or a feature line")),
        }
    };
    let points = super::points::cogo_points(doc);
    definitions
        .iter()
        .map(|d| {
            let mut d = d.clone();
            match &mut d.operation {
                TinOperation::PointGroup => {
                    let numbers = object(doc, Handle::new(d.sources[0])).map(|g| g.point_group_numbers()).ok_or_else(|| invalid("a point group source is not a point group"))?;
                    d.operation = TinOperation::AddPoints(numbers.iter().filter_map(|n| points.iter().find(|p| p.number == *n)).map(|p| p.position).collect());
                }
                // Civil 3D 2027 adds linked sources in the listed order (acadrust#979).
                TinOperation::Breaklines(_, l) | TinOperation::Contours(l) | TinOperation::Boundary { lines: l, .. } => {
                    // A null source (a detached surface's) keeps its line
                    // with the definition.
                    for h in d.sources.iter().filter(|h| **h != 0) {
                        l.polylines.push(shape(*h, l.mid_ordinate)?);
                    }
                }
                _ => {}
            }
            Ok(d)
        })
        .collect()
}

/// A feature line's plan coordinate as Civil 3D 2027 hands it to the
/// triangulation: rounded to the binary64 grid of a value biased by
/// 3 * 2^20 (2^-31 ft near zero, 2^-30 ft at 1,500,000 ft), which predicts
/// every measured coordinate in acadrust#979. Polyline sources keep theirs.
fn feature_line_plan(value: f64) -> f64 {
    (value + 3_145_728.0) - 3_145_728.0
}

/// A feature line's points: its PIs and elevation points, each arc
/// (a nonzero bulge) split so no chord strays more than `mid_ordinate`
/// from the arc, the elevation interpolated along the arc.
fn feature_line_points(vertices: &[super::site::FeatureLineVertex], mid_ordinate: f64) -> Vec<Vector3> {
    let mut out = Vec::new();
    for (i, v) in vertices.iter().enumerate() {
        out.push(v.point);
        let Some(next) = vertices.get(i + 1) else { break };
        let (a, b) = (v.point, next.point);
        let chord = ((b.x - a.x).powi(2) + (b.y - a.y).powi(2)).sqrt();
        if v.bulge == 0.0 || chord == 0.0 {
            continue;
        }
        let angle = 4.0 * v.bulge.atan();
        let radius = chord / (2.0 * (angle / 2.0).sin()).abs();
        let step = if mid_ordinate > 0.0 && mid_ordinate < radius { 2.0 * (1.0 - mid_ordinate / radius).acos() } else { std::f64::consts::FRAC_PI_2 };
        let sweep = angle.abs();
        let n = (sweep / step).ceil() as usize;
        // Centre: the chord midpoint moved along the chord's left normal.
        let (mx, my) = ((a.x + b.x) / 2.0, (a.y + b.y) / 2.0);
        let offset = chord / 2.0 / (angle / 2.0).tan();
        let (cx, cy) = (mx - (b.y - a.y) / chord * offset, my + (b.x - a.x) / chord * offset);
        let start = (a.y - cy).atan2(a.x - cx);
        for k in 1..n {
            // Civil takes full mid-ordinate steps and leaves the remainder to the endpoint.
            let t = k as f64 * step / sweep;
            if t >= 1.0 {
                break;
            }
            let theta = start + angle * t;
            out.push(Vector3::new(cx + radius * theta.cos(), cy + radius * theta.sin(), a.z + (b.z - a.z) * t));
        }
    }
    out
}

/// Adds a TIN surface triangulated from `points` (three or more, distinct
/// in plan) with the drawing's default surface style, on `layer` (layer
/// "0" when `None`). An empty `points` slice adds the empty surface's
/// shell (see [`add_empty_tin_surface`]). A drawing without a surface
/// style collection gets one (`tree.rs`).
pub fn add_tin_surface(doc: &mut CadDocument, name: &str, points: &[Vector3], layer: Option<&str>) -> Result<Handle, DxfError> {
    if points.is_empty() {
        return add_empty_tin_surface(doc, name, layer);
    }
    let points = TinDefinition { operation: TinOperation::AddPoints(points.to_vec()), id: [0; 16], texts: Vec::new(), sources: Vec::new() };
    add_tin_surface_with(doc, name, &[points], false, layer)
}

/// Adds a TIN surface triangulated from `points` (as
/// [`add_tin_surface`]) with the triangles at the `hidden` triples' plan
/// positions marked hidden (see [`mark_hidden`]) — an imported surface's
/// own hidden regions, the triangles its engine's triangulation adds over
/// the imported data's face list. A `hidden` triple may be given in any
/// vertex order; `hidden` triples that match no built triangle (its
/// tie-break diagonal differs from the source's) are dropped.
pub fn add_tin_surface_hidden(doc: &mut CadDocument, name: &str, points: &[Vector3], hidden: &[[Vector3; 3]], layer: Option<&str>) -> Result<Handle, DxfError> {
    let points = TinDefinition { operation: TinOperation::AddPoints(points.to_vec()), id: [0; 16], texts: Vec::new(), sources: Vec::new() };
    add_tin_surface_with_hidden(doc, name, &[points], false, layer, hidden)
}

/// Adds an empty TIN surface: the shell the application stores for a
/// surface it has not built (the four bounding corners at the drawing
/// extremes, no triangles), with the drawing's default surface style, on
/// `layer` (layer "0" when `None`). Reading it back yields a
/// [`TinSurface`][crate::classes::aec::civil::TinSurface] with four vertices and
/// no triangles.
pub fn add_empty_tin_surface(doc: &mut CadDocument, name: &str, layer: Option<&str>) -> Result<Handle, DxfError> {
    add_tin_surface_with(doc, name, &[], false, layer)
}

/// Adds a TIN surface built from `definitions` in order (an all-zero `id`
/// gets a new one, any other is written as given, as are texts and sources),
/// rebuilding itself on a source change when `auto_rebuild`. The stored
/// triangulation applies the definitions in order (`tin_build`), with the
/// geometry of their sources read from the drawing. A paste definition
/// ([`TinOperation::PasteSurface`]; its text the pasted surface's name, its
/// source the surface) replaces the surface built so far wherever the
/// pasted surface has drawn triangles, keeps it elsewhere, and meets it
/// with a 1 mm wall outside the pasted edge (keep new, as
/// [`MergeKeep::Last`][super::merge::MergeKeep::Last]); the pasted
/// surface is read as it is in the drawing now.
pub fn add_tin_surface_with(doc: &mut CadDocument, name: &str, definitions: &[TinDefinition], auto_rebuild: bool, layer: Option<&str>) -> Result<Handle, DxfError> {
    add_tin_surface_with_hidden(doc, name, definitions, auto_rebuild, layer, &[])
}

/// Marks every built triangle whose three vertices sit at a `hidden`
/// triple's plan positions (exact coordinates), and returns how many
/// triples matched. This carries a source surface's own hidden regions
/// into the rebuild: an imported surface stores the engine's
/// triangulation of its points with every triangle the imported data's
/// face list does not hold marked hidden (the `tin` module header), so
/// the hidden regions ride in with the import, not a hide boundary. A
/// triple with no matching triangle is dropped — the built engine's
/// tie-break diagonal on a cocircular quad can differ from the source's.
fn mark_hidden(tin: &mut Triangulation, hidden: &mut [bool], tris: &[[Vector3; 3]]) -> usize {
    if tris.is_empty() {
        return 0;
    }
    let key = |p: &Vector3| (p.x.to_bits(), p.y.to_bits());
    let want: std::collections::HashSet<[(u64, u64); 3]> = tris
        .iter()
        .map(|t| {
            let mut k: Vec<_> = t.iter().map(key).collect();
            k.sort();
            [k[0], k[1], k[2]]
        })
        .collect();
    let mut matched = 0;
    for (t, h) in tin.triangles.iter().zip(hidden.iter_mut()) {
        let mut k: Vec<_> = t.iter().map(|&v| key(&tin.vertices[v])).collect();
        k.sort();
        if want.contains(&[k[0], k[1], k[2]]) {
            *h = true;
            matched += 1;
        }
    }
    matched
}

/// Adds a TIN surface built from `definitions` (as
/// [`add_tin_surface_with`]) with the triangles at the `hidden_tris`
/// triples' plan positions marked hidden (see [`mark_hidden`]): the stored form of
/// an imported surface, whose hidden regions are the triangles its
/// engine's triangulation adds over the imported data's own face list.
pub fn add_tin_surface_with_hidden(doc: &mut CadDocument, name: &str, definitions: &[TinDefinition], auto_rebuild: bool, layer: Option<&str>, hidden_tris: &[[Vector3; 3]]) -> Result<Handle, DxfError> {
    let props = SurfaceProperties { name: name.into(), layer: layer.map(String::from), ..SurfaceProperties::default() };
    add_surface(doc, &props, definitions, auto_rebuild, hidden_tris, TinCrossingElevation::UseNone)
}

/// Adds a TIN surface built from `definitions` (as
/// [`add_tin_surface_with`]) with the name, description, style and layer
/// of `props`. Without definitions it is the empty surface's shell (see
/// [`add_empty_tin_surface`]).
pub fn add_tin_surface_with_properties(doc: &mut CadDocument, props: &SurfaceProperties, definitions: &[TinDefinition], auto_rebuild: bool) -> Result<Handle, DxfError> {
    add_surface(doc, props, definitions, auto_rebuild, &[], TinCrossingElevation::UseNone)
}

/// [`add_tin_surface_with_properties`] with breaklines that cross an
/// earlier breakline built under `crossing` (opt-in; the other builders
/// use `UseNone`). Only the stored triangulation follows it: the
/// surface's own build option is not written, so a rebuild in the
/// application applies the drawing's setting.
pub fn add_tin_surface_with_crossing(doc: &mut CadDocument, props: &SurfaceProperties, definitions: &[TinDefinition], auto_rebuild: bool, crossing: TinCrossingElevation) -> Result<Handle, DxfError> {
    add_surface(doc, props, definitions, auto_rebuild, &[], crossing)
}

/// Appends a boundary to the definitions of `surface`, a TIN surface
/// this crate can read and rewrite (the application's surface-editor
/// edit, which adds the boundary operation and rebuilds the stored mesh).
/// The boundary runs along `lines` — closed lines, 2D/3D polylines or
/// feature lines already in the drawing, which the definition links as
/// its sources (the application's recorded form: the operation holds no
/// polyline of its own) — of `boundary_type`, cutting the triangles it
/// crosses instead of dropping them when `non_destructive`. `name` is the
/// definition's name, `mid_ordinate` tessellates arcs (the application's
/// default 1.0). The record keeps its handle, name, description, style,
/// layer, identifier, the definitions before it (identifiers included)
/// and its auto-rebuild flag; the stored mesh is rebuilt the way the
/// application rebuilds it.
///
/// Refused, with nothing changed: the surface is not a TIN surface; its
/// definitions do not read (a surface without a definitions block, the
/// application's shell, is not updated); its definitions head is one of
/// the two alternate counts (a rewrite would re-lay the record); a `lines`
/// entity is not a line, polyline, 3D polyline or feature line; another
/// definition's sources no longer resolve; or the resulting surface
/// cannot be built (fewer than three points, or a boundary that leaves
/// nothing).
pub fn add_tin_surface_boundary(doc: &mut CadDocument, surface: Handle, boundary_type: TinBoundaryType, non_destructive: bool, lines: &[Handle], mid_ordinate: f64, name: &str) -> Result<(), DxfError> {
    if lines.is_empty() {
        return Err(invalid("a boundary needs a line, polyline or feature line to run along"));
    }
    if !mid_ordinate.is_finite() || mid_ordinate < 0.0 {
        return Err(invalid("a boundary needs a finite, non-negative mid-ordinate distance"));
    }
    if name.is_empty() {
        return Err(invalid("a boundary needs a name"));
    }
    let held = TinLines { objects: lines.len() as u32, polylines: Vec::new(), mid_ordinate, maximum_distance: 0.0, weeding_distance: 0.0, weeding_angle: 0.0 };
    let sources = lines.iter().map(|h| h.value()).collect();
    update_tin_surface(doc, surface, TinOperation::Boundary { boundary_type, non_destructive, lines: held }, vec![name.to_string()], sources, &[])
}

/// Appends breaklines to the definitions of `surface` (the application's
/// surface-editor edit). The breaklines run along `lines` — lines, 2D/3D
/// polylines or feature lines already in the drawing, linked as the
/// definition's sources — of `kind`, with `mid_ordinate` tessellating
/// arcs and, for [`TinBreaklineType::Standard`], `maximum_distance`
/// supplementing and `weeding_distance`/`weeding_angle` weeding stations
/// (all 0.0 when off, the application's defaults for an edit). `name` is
/// the definition's name. The record keeps its handle, name, description,
/// style, layer, identifier, the definitions before it (identifiers
/// included) and its auto-rebuild flag; the stored mesh is rebuilt.
///
/// Refused under the conditions of [`add_tin_surface_boundary`], and when
/// `name` is empty or an option is not finite and non-negative.
#[expect(clippy::too_many_arguments, reason = "public API: grouping the arguments into a struct would break callers")]
pub fn add_tin_surface_breakline(doc: &mut CadDocument, surface: Handle, kind: TinBreaklineType, lines: &[Handle], mid_ordinate: f64, maximum_distance: f64, weeding_distance: f64, weeding_angle: f64, name: &str) -> Result<(), DxfError> {
    if lines.is_empty() {
        return Err(invalid("a breakline needs a line, polyline or feature line to run along"));
    }
    if name.is_empty() {
        return Err(invalid("a breakline needs a name"));
    }
    for (label, value) in [("mid-ordinate", mid_ordinate), ("maximum distance", maximum_distance), ("weeding distance", weeding_distance), ("weeding angle", weeding_angle)] {
        if !value.is_finite() || value < 0.0 {
            return Err(invalid(&format!("a breakline needs a finite, non-negative {label}")));
        }
    }
    let held = TinLines { objects: lines.len() as u32, polylines: Vec::new(), mid_ordinate, maximum_distance, weeding_distance, weeding_angle };
    let sources = lines.iter().map(|h| h.value()).collect();
    update_tin_surface(doc, surface, TinOperation::Breaklines(kind, held), vec![name.to_string()], sources, &[])
}

/// Appends a point file to the definitions of `surface` (the application's
/// surface-editor edit). `path` is the point file's path (the
/// definition's text), `format` the drawing's point-file format object
/// (the definition's source), `file_time` the file's date as a FILETIME
/// (the application records it with the operation), `options` the three
/// stored bits (use adjusted elevations, transform the coordinates,
/// expand the coordinate data). `points` are the file's parsed points:
/// the operation stores only the file reference, but the stored mesh is
/// rebuilt and needs them — the application adds them when it rebuilds
/// the surface (this crate cannot read the file).
///
/// Refused under the conditions of [`add_tin_surface_boundary`], when
/// `options` exceeds the three stored bits, `path` is empty, `format` is
/// not an object of the drawing, or `points` is empty (the application's
/// rebuilt mesh carries the file's points).
pub fn add_tin_surface_point_file(doc: &mut CadDocument, surface: Handle, path: &str, format: Handle, points: &[Vector3], file_time: u64, options: u8) -> Result<(), DxfError> {
    if path.is_empty() {
        return Err(invalid("a point file needs its path"));
    }
    if options > 7 {
        return Err(invalid("a point file keeps three option bits"));
    }
    if points.is_empty() {
        return Err(invalid("a point file needs its parsed points for the rebuilt mesh"));
    }
    if object(doc, format).is_none() {
        return Err(invalid("the point file's format is not an object of the drawing"));
    }
    update_tin_surface(doc, surface, TinOperation::PointFile { file_time, options }, vec![path.to_string()], vec![format.value()], points)
}

/// Appends an edit to the definitions of `surface` (the application's
/// surface-editor edits: add, delete or move a point, set a point's
/// elevation, swap an edge, add or delete a line, raise or lower the
/// whole surface) and rebuilds the stored mesh. The record keeps what
/// [`add_tin_surface_breakline`] keeps.
///
/// Refused under the conditions of [`add_tin_surface_boundary`], when
/// `operation` is not one of those edits or has a coordinate that is not
/// finite, and when a definition after the surface's snapshot keeps its
/// geometry outside the drawing (an import, a file ...): the rebuild would
/// lose the triangles it stands for. A snapshot (a surface of given
/// triangles, an import) is the start of the rebuild, as in the
/// application: the edits after it apply to its stored triangles.
pub fn add_tin_surface_edit(doc: &mut CadDocument, surface: Handle, operation: TinOperation) -> Result<(), DxfError> {
    let finite2 = |p: &Vector2| p.x.is_finite() && p.y.is_finite();
    let finite3 = |p: &Vector3| p.x.is_finite() && p.y.is_finite() && p.z.is_finite();
    let valid = match &operation {
        TinOperation::AddVertex(p) | TinOperation::VertexElevation(p) => finite3(p),
        TinOperation::DeleteVertex(p) | TinOperation::SwapEdge(p) | TinOperation::DeleteLine(p) => finite2(p),
        TinOperation::MoveVertex { from, to } => finite2(from) && finite2(to),
        TinOperation::AddLine(a, b) => finite2(a) && finite2(b),
        TinOperation::Raise(d) => d.is_finite(),
        _ => return Err(invalid("not a surface edit")),
    };
    if !valid {
        return Err(invalid("a surface edit needs finite coordinates"));
    }
    let kept = match doc.get_entity(surface) {
        Some(EntityType::Extended(x)) => match &x.data {
            ExtendedEntityData::Civil(a) => a.tin_definitions().map(|(defs, _)| {
                let after = defs.iter().rposition(|d| matches!(d.operation, TinOperation::Kind40(_))).map_or(0, |k| k + 1);
                defs[after..].iter().all(|d| super::paste::rebuildable(&d.operation))
            }),
            _ => None,
        },
        _ => None,
    };
    if kept == Some(false) {
        return Err(invalid("the surface is built from data the drawing does not hold (an import, a file or stored triangles), so it cannot be rebuilt with an edit"));
    }
    update_tin_surface(doc, surface, operation, Vec::new(), Vec::new(), &[])
}

/// The surface-editor edit both writers share: reads the surface's
/// definitions, appends `operation` (with `texts` and `sources`), rebuilds
/// the stored mesh — with `build_points` added to the build only (a point
/// file's points; the recorded operation stays file-backed) — and rewrites
/// the record in place, keeping its handle, common fields, name,
/// description, style, identifier and the definitions before it.
fn update_tin_surface(doc: &mut CadDocument, surface: Handle, operation: TinOperation, texts: Vec<String>, sources: Vec<u64>, build_points: &[Vector3]) -> Result<(), DxfError> {
    let (common, style, name, description, auto_rebuild, form, mut definitions, base) = {
        let Some(EntityType::Extended(entity)) = doc.get_entity(surface) else {
            return Err(invalid("surface not found"));
        };
        let ExtendedEntityData::Civil(a) = &entity.data else {
            return Err(invalid("not a TIN surface"));
        };
        if a.dxf_name != "AECC_TIN_SURFACE" {
            return Err(invalid("not a TIN surface"));
        }
        let Some((form, _, auto_rebuild, definitions)) = a.tin_definitions_of() else {
            return Err(invalid("the surface's definitions do not read; a surface without a definitions block is not updated"));
        };
        let refs = a.typed_handles();
        let Some(style) = refs.last().map(|r| r.0) else {
            return Err(invalid("the surface's references do not read"));
        };
        let strings = a.decode().strings;
        let (Some(name), Some(description)) = (strings.get(strings.len().wrapping_sub(3)), strings.get(strings.len().wrapping_sub(2))) else {
            return Err(invalid("the surface's name does not read"));
        };
        // The stored snapshot starts the rebuild when the definitions
        // before it bring nothing this crate can rebuild (given triangles,
        // an import).
        let base = match definitions.iter().rposition(|d| matches!(d.operation, TinOperation::Kind40(_))) {
            Some(k) if k == 0 || !definitions[..k].iter().all(|d| super::paste::rebuildable(&d.operation)) => {
                let stored = a.tin_snapshot().ok_or_else(|| invalid("the surface's snapshot does not read"))?;
                Some((k, stored))
            }
            _ => None,
        };
        (entity.common.clone(), style, name.clone(), description.clone(), auto_rebuild, form, definitions, base)
    };
    if form != super::super::tin::DefinitionsForm::Counted {
        return Err(invalid("only a surface whose definitions head is in the counted form is updated; the alternate counts would re-lay the record"));
    }
    let ranges = super::elevation_ranges::kept_ranges(doc, surface);
    definitions.push(TinDefinition { operation, id: [0; 16], texts, sources });
    // A point file's points build but stay out of the recorded operation.
    let built = if build_points.is_empty() {
        definitions.clone()
    } else {
        let mut with_points = definitions.clone();
        if let Some(last) = with_points.last_mut() {
            last.operation = TinOperation::AddPoints(build_points.to_vec());
            last.texts.clear();
            last.sources.clear();
        }
        with_points
    };
    let (tin, hidden, snapshot) = match base {
        Some((k, stored)) => {
            let (tin, hidden) = rebuild_on_snapshot(doc, &stored, &built[k + 1..])?;
            (tin, hidden, Some(stored_triangulation(&stored)?))
        }
        None => rebuild(doc, &built, TinCrossingElevation::UseNone)?,
    };
    write_surface(doc, common, &name, &description, &definitions, auto_rebuild, &tin, &hidden, snapshot.as_ref().map(|(t, h)| (t, h.as_slice())), style, true)?;
    if !ranges.is_empty() {
        super::elevation_ranges::put_ranges(doc, surface, &ranges)?;
    }
    Ok(())
}

/// The triangulation `definitions` build on a stored snapshot: its drawn
/// triangles are the start (pasted in, so their edges stay), the
/// definitions apply on top.
fn rebuild_on_snapshot(doc: &CadDocument, snapshot: &crate::classes::aec::civil::TinSurface, definitions: &[TinDefinition]) -> Result<(Triangulation, Vec<bool>), DxfError> {
    let drawn: Vec<[Vector3; 3]> = snapshot.visible_triangles().filter(|[a, b, c]| super::merge::proper((a.x, a.y), (b.x, b.y), (c.x, c.y))).collect();
    if drawn.is_empty() {
        return Err(invalid("the surface's snapshot has no triangles"));
    }
    let start = TinDefinition { operation: TinOperation::PasteSurface, id: [0; 16], texts: Vec::new(), sources: Vec::new() };
    let resolved: Vec<TinDefinition> = std::iter::once(start).chain(with_source_geometry(doc, definitions)?).collect();
    let mut pasted = vec![vec![drawn]];
    pasted.extend(super::paste::pasted_surfaces(doc, definitions)?);
    engine()?.build(&resolved, TinCrossingElevation::UseNone, &pasted, super::merge::metres_per_unit(doc)).ok_or_else(|| invalid("the edit leaves the surface with fewer than three points"))
}

/// A stored triangulation in the form the writer takes: the four bounding
/// corners first, the deleted triangles left out, the hidden ones flagged.
pub(super) fn stored_triangulation(source: &crate::classes::aec::civil::TinSurface) -> Result<(Triangulation, Vec<bool>), DxfError> {
    // The corners first, as the writer stores them.
    let corners: Vec<usize> = source.corners.iter().map(|c| *c as usize).collect();
    if corners.iter().any(|c| *c >= source.vertices.len()) {
        return Err(invalid("the source surface has no bounding corners"));
    }
    let order: Vec<usize> = corners.iter().copied().chain((0..source.vertices.len()).filter(|v| !corners.contains(v))).collect();
    let mut at = vec![0usize; source.vertices.len()];
    for (new, old) in order.iter().enumerate() {
        at[*old] = new;
    }
    let mut tin = Triangulation { vertices: order.iter().map(|v| source.vertices[*v].position).collect(), triangles: Vec::new() };
    let mut hidden = Vec::new();
    for t in &source.triangles {
        // A deleted triangle keeps no vertices.
        if t.vertices.iter().any(|v| *v as usize >= source.vertices.len()) {
            continue;
        }
        tin.triangles.push(t.vertices.map(|v| at[v as usize]));
        hidden.push(!t.is_visible());
    }
    Ok((tin, hidden))
}

/// Adds a static TIN surface that keeps a copy of `source`'s
/// triangulation: one snapshot definition (kind 40, value 0) whose
/// snapshot and the surface's own triangulation are both the copy, as the
/// application writes a surface extracted from a corridor surface. The
/// copy keeps every vertex and every triangle not deleted, the hidden ones
/// hidden; `source` needs its four bounding corners and a triangle.
pub fn add_tin_surface_copy(doc: &mut CadDocument, props: &SurfaceProperties, source: &crate::classes::aec::civil::TinSurface) -> Result<Handle, DxfError> {
    let (tin, hidden) = stored_triangulation(source)?;
    if tin.triangles.is_empty() {
        return Err(invalid("the source surface has no triangles"));
    }
    let snapshot = [TinDefinition { operation: TinOperation::Kind40(0), id: [0; 16], texts: Vec::new(), sources: Vec::new() }];
    let (common, style) = surface_common(doc, props)?;
    write_surface(doc, common, &props.name, &props.description, &snapshot, false, &tin, &hidden, Some((&tin, &hidden)), style, false)
}

/// The new surface's entity data (handle, owner, layer) and its style.
pub(super) fn surface_common(doc: &mut CadDocument, props: &SurfaceProperties) -> Result<(EntityCommon, u64), DxfError> {
    let layer = props.layer.as_deref().unwrap_or("0");
    let layer_handle = doc.layers.get(layer).map(|l| l.handle).ok_or_else(|| invalid("layer does not exist"))?;
    if default_style(doc).is_none() {
        ensure_surface_tree(doc)?;
    }
    let style = match props.style {
        Some(h) => h.value(),
        None => default_style(doc).ok_or_else(|| invalid("drawing has no surface styles"))?,
    };
    let common = EntityCommon {
        handle: doc.allocate_handle(),
        owner_handle: doc.header.model_space_block_handle,
        layer: layer.into(),
        layer_handle: Some(layer_handle),
        ..EntityCommon::default()
    };
    Ok((common, style))
}

/// A triangulation and the hidden flags of its triangles.
type FlaggedTriangulation = (Triangulation, Vec<bool>);

/// The triangulation the definitions build, with their sources resolved
/// in the drawing (point groups, line entities, pasted surfaces), the
/// hidden flags, and the one snapshot's triangulation (a `Kind40`
/// definition's), which keeps what the definitions before it build.
pub(super) fn rebuild(doc: &CadDocument, definitions: &[TinDefinition], crossing: TinCrossingElevation) -> Result<(Triangulation, Vec<bool>, Option<FlaggedTriangulation>), DxfError> {
    for d in definitions {
        // ponytail: these kinds read and write but do not build; a surface
        // holding one is refused rather than rebuilt without it.
        if matches!(
            d.operation,
            TinOperation::DeleteLines(_) | TinOperation::DeleteVertices(_) | TinOperation::VerticesElevation { .. } | TinOperation::WallBreaklines { .. } | TinOperation::Faces { .. } | TinOperation::TinDemFile { .. } | TinOperation::Smooth { .. }
        ) {
            return Err(invalid("rebuilding a surface with this TIN definition kind is unsupported"));
        }
        if d.sources.len() != d.source_count() || d.texts.len() != d.text_count() {
            return Err(invalid("a definition's texts or sources do not match its kind"));
        }
    }
    let resolved = with_source_geometry(doc, definitions)?;
    // Each pasted surface's drawn triangles (a composite's members').
    let pasted = super::paste::pasted_surfaces(doc, definitions)?;
    let unit = super::merge::metres_per_unit(doc);
    // Whether the definitions bring any geometry in: a surface without any
    // stores the empty shell (the four bounding corners, no triangles), as
    // the application does for a surface it has not built.
    let geometry = |ds: &[TinDefinition]| {
        pasted[..ds.len()].iter().flatten().any(|p| !p.is_empty()) || ds.iter().any(|d| match &d.operation {
            TinOperation::AddPoints(p) | TinOperation::DrawingObjects { points: p, .. } => !p.is_empty(),
            TinOperation::Breaklines(_, l) | TinOperation::Contours(l) | TinOperation::Boundary { lines: l, .. } => l.polylines.iter().flatten().next().is_some(),
            TinOperation::AddVertex(_) | TinOperation::VertexElevation(_) => true,
            _ => false,
        })
    };
    let finite = |p: &Vector3| p.x.is_finite() && p.y.is_finite() && p.z.is_finite();
    let built = |ds: &[TinDefinition]| -> Result<(Triangulation, Vec<bool>), DxfError> {
        let all_finite = ds.iter().all(|d| match &d.operation {
            TinOperation::AddPoints(p) | TinOperation::DrawingObjects { points: p, .. } => p.iter().all(finite),
            TinOperation::Breaklines(_, l) | TinOperation::Contours(l) | TinOperation::Boundary { lines: l, .. } => l.polylines.iter().flatten().all(finite),
            TinOperation::AddVertex(p) | TinOperation::VertexElevation(p) => finite(p),
            _ => true,
        });
        if geometry(ds) {
            if !all_finite {
                return Err(invalid("a surface needs three or more finite points, distinct in plan"));
            }
            engine()?.build(ds, crossing, &pasted[..ds.len()], unit).ok_or_else(|| invalid("a surface needs three or more finite points, distinct in plan, and pasted surfaces that overlay"))
        } else {
            Ok((Triangulation::empty(), Vec::new()))
        }
    };
    let (tin, hidden) = built(&resolved)?;
    // A snapshot keeps what the definitions before it build.
    let snapshots: Vec<usize> = definitions.iter().enumerate().filter(|(_, d)| matches!(d.operation, TinOperation::Kind40(_))).map(|(i, _)| i).collect();
    let snapshot = match snapshots.as_slice() {
        [] => None,
        [k] => Some(built(&resolved[..*k]).map_err(|_about_the_whole_surface| invalid("a snapshot needs a surface of three or more points before it"))?),
        _ => return Err(invalid("a surface holds one snapshot")),
    };
    Ok((tin, hidden, snapshot))
}

fn add_surface(doc: &mut CadDocument, props: &SurfaceProperties, definitions: &[TinDefinition], auto_rebuild: bool, hidden_tris: &[[Vector3; 3]], crossing: TinCrossingElevation) -> Result<Handle, DxfError> {
    let (mut tin, mut hidden, snapshot) = rebuild(doc, definitions, crossing)?;
    mark_hidden(&mut tin, &mut hidden, hidden_tris);
    let snapshot = match snapshot {
        None => None,
        Some((mut tin, mut hidden)) => {
            mark_hidden(&mut tin, &mut hidden, hidden_tris);
            Some((tin, hidden))
        }
    };
    let (common, style) = surface_common(doc, props)?;
    write_surface(doc, common, &props.name, &props.description, definitions, auto_rebuild, &tin, &hidden, snapshot.as_ref().map(|(t, h)| (t, h.as_slice())), style, false)
}

/// Adds a TIN surface whose stored triangulation is `triangles` over
/// `vertices`, kept as given: not re-triangulated, so a design surface
/// read from a file (a LandXML face list) keeps every triangle, also where
/// the Delaunay triangulation of its points would choose another diagonal.
/// Each triangle is three indices into `vertices`, counter-clockwise in
/// plan and not degenerate; `hidden` holds one flag per triangle (a
/// LandXML face with `i="1"`), stored as the triangle's hidden bit.
/// Points no triangle uses are left out.
///
/// The stored triangulation is the application's form (see the `tin`
/// module header): the four bounding corners first, then the points; the
/// given triangles, and hidden triangles filling the rest of the corner
/// rectangle (around the surface and in its holes) between the given
/// triangles' boundary edges. The surface's one definition is a snapshot
/// holding the same triangulation, so a rebuild, or an edit added on top,
/// starts from the given triangles. Refused, with nothing added, when an
/// index is out of range, a triangle is clockwise or degenerate, two used
/// points share a plan position, or the triangles overlap.
pub fn add_tin_surface_from_triangles(doc: &mut CadDocument, name: &str, vertices: &[Vector3], triangles: &[[usize; 3]], hidden: &[bool], layer: Option<&str>) -> Result<Handle, DxfError> {
    let (tin, hidden) = triangulation_from(vertices, triangles, hidden)?;
    let snapshot = TinDefinition { operation: TinOperation::Kind40(0), id: [0; 16], texts: Vec::new(), sources: Vec::new() };
    let props = SurfaceProperties { name: name.into(), layer: layer.map(String::from), ..SurfaceProperties::default() };
    let (common, style) = surface_common(doc, &props)?;
    write_surface(doc, common, name, "", &[snapshot], false, &tin, &hidden, Some((&tin, &hidden)), style, false)
}

/// The stored triangulation of [`add_tin_surface_from_triangles`]: the
/// corners, the used points, the given triangles and the hidden fill.
pub(super) fn triangulation_from(vertices: &[Vector3], triangles: &[[usize; 3]], hidden: &[bool]) -> Result<(Triangulation, Vec<bool>), DxfError> {
    triangulation_within(vertices, triangles, hidden, &[])
}

/// [`triangulation_from`] with the corners also outside `extent`.
pub(super) fn triangulation_within(vertices: &[Vector3], triangles: &[[usize; 3]], hidden: &[bool], extent: &[Vector3]) -> Result<(Triangulation, Vec<bool>), DxfError> {
    use std::collections::HashSet;
    if triangles.is_empty() {
        return Err(invalid("a surface needs one or more triangles"));
    }
    if hidden.len() != triangles.len() {
        return Err(invalid("one hidden flag per triangle"));
    }
    if triangles.iter().flatten().any(|i| *i >= vertices.len()) {
        return Err(invalid("a triangle's vertex index is out of range"));
    }
    // The used points, in order, after the four corners.
    let mut index = vec![usize::MAX; vertices.len()];
    let mut points: Vec<Vector3> = Vec::new();
    for i in triangles.iter().flatten() {
        if index[*i] == usize::MAX {
            index[*i] = 4 + points.len();
            points.push(vertices[*i]);
        }
    }
    if !points.iter().all(|p| p.x.is_finite() && p.y.is_finite() && p.z.is_finite()) {
        return Err(invalid("a surface's points must be finite"));
    }
    let mut seen = HashSet::new();
    if !points.iter().all(|p| seen.insert((p.x.to_bits(), p.y.to_bits()))) {
        return Err(invalid("two of a surface's points share a plan position"));
    }
    let given: Vec<[usize; 3]> = triangles.iter().map(|t| t.map(|i| index[i])).collect();
    let at = |i: usize| points[i - 4];
    for [a, b, c] in &given {
        let (a, b, c) = (at(*a), at(*b), at(*c));
        let longest = [(a, b), (b, c), (c, a)].iter().map(|(p, q)| (q.x - p.x).powi(2) + (q.y - p.y).powi(2)).fold(0.0, f64::max);
        let area = (b.x - a.x) * (c.y - a.y) - (b.y - a.y) * (c.x - a.x);
        if area.partial_cmp(&(1e-12 * longest)) != Some(std::cmp::Ordering::Greater) {
            return Err(invalid("a triangle is clockwise or degenerate in plan"));
        }
    }
    // Each directed edge once; the boundary is the edges with no twin.
    let mut edges = HashSet::new();
    for t in &given {
        for k in 0..3 {
            if !edges.insert((t[k], t[(k + 1) % 3])) {
                return Err(invalid("the triangles overlap: two use one edge in the same direction"));
            }
        }
    }
    let boundary: Vec<(usize, usize)> = edges.iter().copied().filter(|(a, b)| !edges.contains(&(*b, *a))).collect();
    // The corners CORNER_MARGIN outside the points' extents, counter-
    // clockwise from the lower left; the lower two at the lowest
    // elevation, the upper two at the highest (as `tin_build`).
    let (mut lo, mut hi) = (points[0], points[0]);
    for p in points.iter().chain(extent) {
        lo = Vector3::new(lo.x.min(p.x), lo.y.min(p.y), lo.z.min(p.z));
        hi = Vector3::new(hi.x.max(p.x), hi.y.max(p.y), hi.z.max(p.z));
    }
    let m = CORNER_MARGIN;
    let mut corners_and_points = vec![Vector3::new(lo.x - m, lo.y - m, lo.z), Vector3::new(hi.x + m, lo.y - m, lo.z), Vector3::new(hi.x + m, hi.y + m, hi.z), Vector3::new(lo.x - m, hi.y + m, hi.z)];
    corners_and_points.extend(points);
    // The fill is cut in coordinates local to the lower left corner, so
    // map coordinates (an easting and northing of millions) keep their
    // precision in the orientation tests.
    let origin = corners_and_points[0];
    let local: Vec<Vector3> = corners_and_points.iter().map(|p| Vector3::new(p.x - origin.x, p.y - origin.y, 0.0)).collect();
    let fill = super::tin_fill::fill(&local, &boundary).ok_or_else(|| invalid("the triangles' boundary edges cross or touch: the area around them cannot be filled"))?;
    let mut all = given;
    let mut flags = hidden.to_vec();
    all.extend(fill);
    flags.resize(all.len(), true);
    // The given triangles and the fill tile the rectangle: every edge has
    // its twin but the rectangle's four.
    let mut directed = HashSet::new();
    for t in &all {
        for k in 0..3 {
            if !directed.insert((t[k], t[(k + 1) % 3])) {
                return Err(invalid("the triangles overlap: the fill crosses a triangle"));
            }
        }
    }
    if directed.iter().any(|(a, b)| !directed.contains(&(*b, *a)) && !(*a < 4 && *b < 4)) {
        return Err(invalid("the triangles overlap: the fill leaves a gap"));
    }
    Ok((Triangulation { vertices: corners_and_points, triangles: all }, flags))
}

/// Removes a TIN surface the way the application's own deletion does —
/// the entdel capture's d5 pair (`ENTDEL_d5_1.dwg` → `ENTDEL_d5_2.dwg`,
/// the surface `EG`, handle `BB7`): the surface's record goes, and the
/// model-space census is the before-file's minus exactly one line (the
/// capture's census: `AeccDbSurfaceTin` 2→1, NO other class moves; the
/// sibling surface `10C1` carries byte for bit). The records that named
/// the surface back in the application's after-file are *objects* — the
/// grading group `C85` drops its naming reference (118 → 115 bytes, its
/// handle stream 24 bits shorter) and the grading criteria `C8C` keeps
/// its first slot as a null (`BB7/04` → `0/04`, 136 → 134 bytes) — and
/// the crate's object writer has no reference-edit re-encode yet, so
/// they are left as the before-file carries them (the proof test pins
/// that difference; completing it is an `src/io/` change, outside this
/// lane's file set). An *entity* that names the surface back is written
/// again with the reference dropped from its stream, its record
/// qualified by a bit-for-bit re-encode first, all-or-nothing: nothing
/// is removed until every record qualifies.
///
/// Refused, by name: a `surface` that is not a civil record; a record
/// of another class; a naming entity's record that is not one this
/// crate re-encodes bit for bit.
pub fn remove_tin_surface(doc: &mut CadDocument, surface: Handle) -> Result<(), DxfError> {
    let version = doc.version;
    let erased = surface.value();
    super::profile_view::qualify_civil_removal(doc, surface, "AECC_TIN_SURFACE", "TIN surface")?;
    // The naming entities, collected first (the scan's borrow ends
    // before anything is written), every record qualified before
    // anything is removed or written.
    let mut repairs: Vec<(Handle, EntityCommon, ToolsetEntity)> = Vec::new();
    for e in doc.entities() {
        let EntityType::Extended(x) = e else { continue };
        let ExtendedEntityData::Civil(a) = &x.data else { continue };
        if x.common.handle.value() == erased || !a.typed_handles().iter().any(|(h, _)| *h == erased) {
            continue;
        }
        let mut writer = DwgObjectWriter::new(doc)?;
        let (raw0, _) = writer.encode_aec_entity_with_references(&x.common, a, |_| {})?;
        if !same_record_bits(&raw0, a.raw_dwg_data.as_deref().unwrap_or(&Vec::new())) {
            return Err(invalid("a record that names the TIN surface back does not re-encode bit for bit"));
        }
        repairs.push((x.common.handle, x.common.clone(), a.clone()));
    }
    if doc.remove_entity(surface).is_none() {
        return Err(invalid("the TIN surface was not found"));
    }
    for (handle, common, mut data) in repairs {
        let mut writer = DwgObjectWriter::new(doc)?;
        let (raw, bits) = writer.encode_aec_entity_with_references(&common, &data, |refs| {
            refs.retain(|r| r.handle.value() != erased);
        })?;
        let Some(EntityType::Extended(x)) = doc.get_entity_mut(handle) else { continue };
        let ExtendedEntityData::Civil(a) = &mut x.data else { continue };
        data.raw_dwg_data = Some(raw);
        data.dwg_handle_bits = bits;
        data.dwg_source_version = Some(version);
        *a = data;
    }
    Ok(())
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use crate::io::dwg::{DwgReader, DwgWriter};
    use crate::types::DxfVersion;

    /// The edit operations' recorded byte form: a Civil 3D 2027 surface
    /// built from a point group, then a boundary, a breakline and a point
    /// file added through the application's surface editor (a staged
    /// capture: the surface saved after every edit, the definitions
    /// decoded per stage; the recorded operation identifier is masked —
    /// the application generates a fresh one per edit, as this writer
    /// does). The boundary and breakline run along one polyline linked as
    /// the source; the point file keeps the file's path (its text), the
    /// format object (its source) and the file's FILETIME. All three
    /// record flags 9: the application rebuilds on every edit and leaves
    /// 0x04 clear with the source linked.
    #[test]
    fn the_edit_operations_write_the_captured_form() {
        let zero_guid = "0".repeat(128);
        let lines = |objects: u32| TinLines { objects, polylines: Vec::new(), mid_ordinate: 1.0, maximum_distance: 0.0, weeding_distance: 0.0, weeding_angle: 0.0 };
        let cases: [(&str, TinOperation, String); 3] = [
            (
                "boundary",
                TinOperation::Boundary { boundary_type: TinBoundaryType::Outer, non_destructive: false, lines: lines(1) },
                format!("010000110101000010010100010000{zero_guid}01000000010100000001011001000000010100000001101010010000010010"),
            ),
            (
                "breaklines",
                TinOperation::Breaklines(TinBreaklineType::Standard, lines(1)),
                format!("010000111001000010010100010000{zero_guid}01000000010100000001011001000000010100000001101010"),
            ),
            (
                "point file",
                TinOperation::PointFile { file_time: 134411462885241708, options: 0 },
                format!("010001111001000010010100010000{zero_guid}1000100000111000011011011101000000010001101100111100110000001101101011000"),
            ),
        ];
        for (label, operation, recorded) in cases {
            let mut writer = DwgMergedWriter::new(crate::io::dwg::DwgVersion::AC24, DxfVersion::AC1032);
            write_operation(&mut writer, &operation, [0; 16], true);
            let raw = writer.main().to_bytes_snapshot();
            let written: String = raw.iter().flat_map(|b| (0..8).rev().map(move |s| char::from(b'0' + (b >> s & 1)))).collect();
            assert_eq!(&written[..recorded.len()], recorded, "the {label} edit's recorded form");
        }
    }

    /// Civil 3D 2026 definitions of kinds 16, 42, 28 and 37 (#1037, each
    /// from its header to its end, realigned to a byte) read field by field
    /// and are written back bit for bit.
    #[test]
    fn civil_definitions_of_kinds_16_42_28_37_read_and_write_back() {
        use crate::classes::aec::civil::bits::Bits;
        use crate::classes::aec::civil::tin::read_operation;
        use crate::io::dwg::DwgVersion;
        let cases: [(&str, usize); 5] = [
            ("4410944002a071741406413af49117fdacc7379501404000000000000c03f901406a40501405030000000000003e0fc000000000000f83f0000000000003e0fc", 510),
            ("4a909441d08b69b42a124532d39f1d1783e532da411014100000000000a08f4000000000001c27d00000000000080594000000000003823d000000000000709f40000000000028165000000000000e08f4000000000002427d000000000000c0594000000000002823d000000000000909f40000000000028165010490140e4050240903", 1056),
            ("47109441bf9d6b9d6052691ad747415e6f2af92636e1b7404f851f06c4", 231),
            ("4950944122097573f18d390608a8035603d6107e4080000000002023d000000000001827d0000000000000241000000000002827d000000000000e058400", 492),
            ("49529443fa5ae881c7d641021e882a92ea84b7f64080000000002023d000000000001827d0000000000000241000000000002827d00000000000000e83f0", 492),
        ];
        let v2 = Vector2::new;
        for (hex, len) in cases {
            let data: Vec<u8> = (0..hex.len() / 2).map(|i| u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).unwrap()).collect();
            let mut bits = Bits::new(&data, 0, data.len() * 8);
            let read = read_operation(&mut bits).unwrap_or_else(|| panic!("{hex}"));
            assert_eq!(bits.pos, len);
            match &read.operation {
                TinOperation::WallBreaklines { lines, stored, elevations } => {
                    assert_eq!((lines.objects, lines.mid_ordinate), (1, 0.125));
                    assert_eq!(*stored, [1, 1, 1]);
                    assert_eq!(*elevations, vec![1.5; 3]);
                }
                TinOperation::Faces { object_type, maintain_edges, points, edges } => {
                    assert_eq!((*object_type, *maintain_edges), (4, true));
                    assert_eq!(points[0], Vector3::new(1012.0, 2012.0, 102.0));
                    assert_eq!(points.len(), 4);
                    assert_eq!(*edges, vec![[0, 1], [3, 0], [1, 2], [2, 3]]);
                }
                TinOperation::TinDemFile { stored, options, file_time } => {
                    assert_eq!((*file_time, *stored, *options), (0x01DD_86DB_6CF0_51F8, None, 0b010));
                    assert_eq!(read.text_count(), 2);
                }
                TinOperation::VerticesElevation { vertices, elevation, delta } => {
                    assert_eq!(*vertices, vec![v2(1008.0, 2008.0), v2(1024.0, 2024.0)]);
                    assert_eq!((*elevation, *delta), if *delta { (0.75, true) } else { (99.5, false) });
                }
                other => panic!("{other:?}"),
            }
            let mut writer = DwgMergedWriter::new(DwgVersion::AC24, DxfVersion::AC1032);
            write_operation(&mut writer, &read.operation, read.id, true);
            let raw = writer.main().to_bytes_snapshot();
            let bit = |d: &[u8], i: usize| d[i / 8] >> (7 - i % 8) & 1;
            assert!(raw.len() * 8 >= len && (0..len).all(|i| bit(&raw, i) == bit(&data, i)), "{hex}");
        }
    }

    /// Civil 3D 2026 smoothing definitions (kind 11, #1037: natural
    /// neighbour on a grid and at centroids, Kriging spherical; each from
    /// its header to its end, realigned to a byte) read field by field and
    /// are written back bit for bit.
    #[test]
    fn civil_smoothing_definitions_read_and_write_back() {
        use crate::classes::aec::civil::bits::Bits;
        use crate::classes::aec::civil::tin::read_operation;
        use crate::io::dwg::DwgVersion;
        let cases: [(&str, usize, i32, usize, usize); 3] = [
            ("42d09440fd69d3833dfd31269ff976bed11042ba1409238cf98040000354a4d54f87f00000e37c7c8de8000000e401100091900000000002023d000000000000609f4080000000000a08f4000000000001827d0200000000003023d000000000000609f4080000000000e08f4000000000001827d02000000000000241000000000000609f4080000000000808f4000000000001c27d0200000000002823d000000000000709f4080000000000c08f4000000000001c27d0200000000003823d000000000000709f408000000000000904000000000001c27d0200000000002023d000000000000809f4080000000000a08f4000000000002027d0200000000003023d000000000000809f4080000000000e08f4000000000002027d02000000000000241000000000000809f4080000000000808f4000000000002427d0200000000002823d000000000000909f4080000000000c08f4000000000002427d0200000000003823d000000000000909f408000000000000904000000000002427d0200000000002023d000000000000a09f4080000000000a08f4000000000002827d0200000000003023d000000000000a09f4080000000000e08f4000000000002827d02000000000000241000000000000a09f4080", 3754, 0x0010_01E4, 0, 25),
            ("42d0944250d080cca081612a479cfc1d492cf9ce8de0d8df4f77f000000000000001827d000400200090815555555556563d00aaaaaaaaaa6a9f40000000000010165005555555555d58f402aaaaaaaaa9aa7d00aaaaaaaaaa5259402aaaaaaaaaaaa3d005555555555759f402aaaaaaaaa9496500aaaaaaaaaaea8f4015555555555d67d00aaaaaaaaaa62594015555555556563d00aaaaaaaaaa8a9f402aaaaaaaaa98965005555555555d58f402aaaaaaaaaa2a7d00aaaaaaaaaa7259402aaaaaaaaaaaa3d005555555555959f402aaaaaaaaa9c96500aaaaaaaaaaea8f4015555555556567d0000000000008059400", 1924, 0x0020_0004, 0, 8),
            ("42d094438ea018909e7e8d26c686aa30bb70f6ca0000000000000a5000000000000000240000000000000360fc8a2110004640000000000408f4000000000001027d00000000000000594000000000002023d000000000000409f40000000000004165000000000000c08f4000000000001027d000000000000205940000000000000241000000000000409f4000000000000c16500000000000020904000000000001027d00000000000040594000000000001023d000000000000609f40000000000008165000000000000808f4000000000001827d00000000000030594000000000003023d000000000000609f4000000000001016500000000000000904000000000001827d000000000000505940000000000008241000000000000609f40000000000018165000000000000408f4000000000002027d00000000000040594000000000002023d000000000000809f40000000000014165000000000000c08f4000000000002027d000000000000685940000000000000241000000000000809f4000000000001c16500000000000020904000000000002027d00000000000080594000000000001023d000000000000a09f40000000000018165000000000000808f4000000000002827d00000000000070594000000000003023d000000000000a09f4000000000002016500000000000000904000000000002827d000000000000905940000000000008241000000000000a09f40000000000028165000000000000408f4000000000003027d00000000000080594000000000002023d000000000000c09f40000000000024165000000000000c08f4000000000003027d000000000000a05940000000000000241000000000000c09f4000000000002c16500000000000020904000000000003027d000000000000c059404640000000000808f4000000000001827d0200000000002823d000000000000609f4080000000000c08f4000000000001827d0200000000003823d000000000000609f408000000000000904000000000001827d0200000000002023d000000000000709f4080000000000a08f4000000000001c27d0200000000003023d000000000000709f4080000000000e08f4000000000001c27d02000000000000241000000000000709f4080000000000808f4000000000002027d0200000000002823d000000000000809f4080000000000c08f4000000000002027d0200000000003823d000000000000809f408000000000000904000000000002027d0200000000002023d000000000000909f4080000000000a08f4000000000002427d0200000000003023d000000000000909f4080000000000e08f4000000000002427d02000000000000241000000000000909f4080000000000808f4000000000002827d0200000000002823d000000000000a09f4080000000000c08f4000000000002827d0200000000003823d000000000000a09f408000000000000904000000000002827d02", 8712, 0x0010_218A, 25, 25),
        ];
        for (hex, len, word, sample_count, point_count) in cases {
            let data: Vec<u8> = (0..hex.len() / 2).map(|i| u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).unwrap()).collect();
            let mut bits = Bits::new(&data, 0, data.len() * 8);
            let read = read_operation(&mut bits).unwrap_or_else(|| panic!("{hex}"));
            assert_eq!(bits.pos, len);
            let TinOperation::Smooth { a, c, nugget, options, samples, points } = &read.operation else {
                panic!("{:?}", read.operation)
            };
            assert_eq!((*options, samples.len(), points.len()), (word, sample_count, point_count));
            if sample_count > 0 {
                assert_eq!((*a, *c, *nugget), (12.5, 2.25, 0.375));
                assert_eq!((samples[0].x, samples[0].y), (1000.0, 2000.0));
            }
            let mut writer = DwgMergedWriter::new(DwgVersion::AC24, DxfVersion::AC1032);
            write_operation(&mut writer, &read.operation, read.id, true);
            let raw = writer.main().to_bytes_snapshot();
            let bit = |d: &[u8], i: usize| d[i / 8] >> (7 - i % 8) & 1;
            assert!(raw.len() * 8 >= len && (0..len).all(|i| bit(&raw, i) == bit(&data, i)), "{hex}");
        }
    }

    /// Civil 3D 2026's empty surface (#1037 S26-EMPTY: created and rebuilt,
    /// nothing else) is in the no-definitions form: it reads an empty
    /// definition list, its name and its corner shell.
    #[test]
    fn a_civil_empty_surface_reads_an_empty_definition_list() {
        let hex = [
            "7a809c89aab002b002000008000000a800000024000000408cb5781daf1544408cb5781daf1544408cb5781daf154400",
            "000000000000000000000000000000000000000000f03f000000000000f03f000000000000000000000000000000009a",
            "9999999999c93f000000000000f03f000000000000000041006500630063004400620053007500720066006100630065",
            "00540069006e002000280041006500630063004c0061006e006400310033003000290000000000840000000600000005",
            "000000408cb5781daf1544408cb5781daf1544408cb5781daf1544408cb5781daf1544408cb5781daf1544408cb5781d",
            "af1544408cb5781daf1544408cb5781daf1544408cb5781daf1544408cb5781daf1544408cb5781daf1544408cb5781d",
            "af1544408cb5781daf1544408cb5781daf1544408cb5781daf1544840000000600000005000000408cb5781daf154440",
            "8cb5781daf1544408cb5781daf15c4408cb5781daf1544408cb5781daf1544408cb5781daf15c4408cb5781daf154440",
            "8cb5781daf1544408cb5781daf15c4408cb5781daf1544408cb5781daf1544408cb5781daf15c4408cb5781daf154440",
            "8cb5781daf1544408cb5781daf15c43c0000000600000002000000408cb5781daf1544408cb5781daf1544408cb5781d",
            "af15c4408cb5781daf1544408cb5781daf1544408cb5781daf15443c0000000600000002000000408cb5781daf154440",
            "8cb5781daf1544408cb5781daf15c4408cb5781daf1544408cb5781daf1544408cb5781daf15443c0000000600000002",
            "000000408cb5781daf1544408cb5781daf1544408cb5781daf15c4408cb5781daf1544408cb5781daf1544408cb5781d",
            "af15443c0000000600000002000000408cb5781daf1544408cb5781daf1544408cb5781daf15c4408cb5781daf154440",
            "8cb5781daf1544408cb5781daf15440800000015000000a3400010eaa18718ea82a1008be0420a840523c020602128f0",
            "086c130f00811ffffffffffffdefe40880005a046f3eaddea02498800018001846020504e3c02047ffffffffffff7bf8",
            "503c020284200000000000000000000000000000000a9a9a940690140501901000000000000a15ac3fffffffe8810080",
            "000f0a935354cc0c5049014090340000000ffffffffffffffffffffef7fffffffffffffef7fffffffffffffef7f40000",
            "000ffffffffffffffffffffefffffffffffffffef7fffffffffffffef7f40000000ffffffffffffffffffffeffffffff",
            "fffffffefffffffffffffffefff40000000ffffffffffffffffffffef7fffffffffffffefffffffffffffffefffaa17c",
            "09484a98019001b0016802280268028002a002c80228dc00de004000c800ca00cc00d200dc00d200e800d200de00dc00",
            "4000c200e8004000c200d800d8017500cc9c909444100c141489643f",
        ]
        .concat();
        let mut a = ToolsetEntity::from_parts("AECC_TIN_SURFACE", "AeccDbSurfaceTin", None);
        a.raw_dwg_data = Some((0..hex.len() / 2).map(|i| u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).unwrap()).collect());
        a.dwg_type_code = 730;
        a.dwg_handle_bits = 94;
        a.dwg_source_version = Some(DxfVersion::AC1032);
        assert_eq!(a.tin_definitions(), Some((Vec::new(), false)));
        assert_eq!(a.surface_name().as_deref(), Some("S26-EMPTY"));
        let shell = a.tin_surface().unwrap();
        assert_eq!((shell.vertices.len(), shell.triangles.len()), (4, 0));
    }

    #[test]
    fn written_standard_breaklines_have_the_native_current_operation_flags() {
        use crate::classes::aec::civil::bits::Bits;
        use crate::classes::aec::civil::TinLines;
        use crate::io::dwg::DwgVersion;

        // Civil 3D saves 0x09 after rebuilding a standard operation with
        // either inline data or a live source. With 0x04 set in the live
        // operation, it opens the same stored mesh as out of date.
        for objects in [0, 1] {
            let operation = TinOperation::Breaklines(TinBreaklineType::Standard, TinLines {
                objects,
                polylines: if objects == 0 {
                    vec![vec![Vector3::new(2.0, 3.0, 2.0), Vector3::new(8.0, 7.0, 3.0)]]
                } else {
                    Vec::new()
                },
                mid_ordinate: 0.1,
                maximum_distance: 5.0,
                weeding_distance: 5.0,
                weeding_angle: 0.0,
            });
            let mut writer = DwgMergedWriter::new(DwgVersion::AC24, DxfVersion::AC1032);
            write_operation(&mut writer, &operation, [0; 16], false);
            let raw = writer.main().to_bytes_snapshot();
            let mut bits = Bits::new(&raw, 0, raw.len() * 8);
            assert_eq!(bits.bit_long(), Some(TinBreaklineType::Standard as i32));
            assert_eq!(bits.bit_long(), Some(0x09), "source object count {objects}");
        }
    }

    fn orient(a: Vector3, b: Vector3, c: Vector3) -> f64 {
        (b.x - a.x) * (c.y - a.y) - (b.y - a.y) * (c.x - a.x)
    }

    /// A drawing with a stand-in style tree (only the keys and references
    /// the surface writer looks up).
    pub(in crate::classes::aec::civil::create) fn drawing() -> CadDocument {
        let mut doc = CadDocument::new();
        doc.version = DxfVersion::AC1032;
        let root = ensure_civil(&mut doc).unwrap();
        let [tree, head, style] = [(); 3].map(|_| doc.allocate_handle());
        for (h, owner, key, children) in [(tree, root, 31, vec![(KEY_SURFACE_STYLES, head)]), (head, tree, KEY_SURFACE_STYLES, vec![(30, style)]), (style, head, 30, vec![])] {
            let refs = children.iter().map(|c: &(i32, Handle)| soft_owner(c.1.value())).collect();
            put_object(&mut doc, "AECC_TREE_NODE", h, owner, Vec::new(), |w| {
                w.write_bit_long(key);
                w.write_bit_long(children.len() as i32);
                for c in &children {
                    w.write_bit_long(c.0);
                }
                w.write_bit_long(0);
                bits(w, "010");
            }, Body { refs, strings: vec![String::new()] })
            .unwrap();
        }
        set_root_entry(&mut doc, 31, tree).unwrap();
        doc
    }

    #[test]
    fn a_compact_data_reference_uses_its_numbered_local_name() {
        use crate::entities::{EntityType, ExtendedEntityData};

        let mut doc = drawing();
        let source = add_empty_tin_surface(&mut doc, "Source terrain", None).unwrap();
        let EntityType::Extended(entity) = doc.get_entity(source).unwrap() else {
            panic!("expected a custom TIN entity");
        };
        let ExtendedEntityData::Civil(data) = &entity.data else {
            panic!("expected an architectural record");
        };
        let (raw, start, end) = data.main_stream().unwrap();
        let fields: String = (start..end)
            .map(|bit| if raw[bit / 8] & (0x80 >> (bit % 8)) != 0 { '1' } else { '0' })
            .collect();
        let mut common = entity.common.clone();
        common.handle = doc.allocate_handle();
        let local_name = "Survey terrain (2) (1)";
        let strings = [
            "",
            "",
            "../references/Terrain.dwg",
            "AeccDbSurfaceTin",
            "C:/Source/TERRAIN.DWG:Survey terrain",
            local_name,
            "Existing terrain reference",
            "",
        ].map(String::from).to_vec();
        let handle = put_entity(
            &mut doc,
            "AECC_TIN_SURFACE",
            common,
            |writer| bits(writer, &fields),
            Body { refs: Vec::new(), strings },
        ).unwrap();
        let EntityType::Extended(entity) = doc.get_entity(handle).unwrap() else {
            panic!("expected a custom TIN entity");
        };
        let ExtendedEntityData::Civil(data) = &entity.data else {
            panic!("expected an architectural record");
        };
        assert!(data.tin_surface().is_some());
        assert_eq!(data.surface_name().as_deref(), Some(local_name));
    }

    #[test]
    fn surfaces_round_trip() {
        let mut doc = drawing();
        let pts = [Vector3::new(0.0, 0.0, 0.0), Vector3::new(10.0, 0.0, 1.0), Vector3::new(0.0, 10.0, 2.0)];
        add_tin_surface(&mut doc, "S", &pts[..2], None).unwrap_err();
        add_tin_surface(&mut doc, "S", &[pts[0], pts[1], Vector3::new(0.0, 0.0, 5.0)], None).unwrap_err();
        let h = add_tin_surface(&mut doc, "S", &pts, None).unwrap();
        let path = std::env::temp_dir().join(format!("civil-tin-{}.dwg", std::process::id()));
        DwgWriter::write_to_file(&path, &doc).unwrap();
        let back = DwgReader::from_file(&path).unwrap().read().unwrap();
        std::fs::remove_file(&path).unwrap();
        let Some(EntityType::Extended(x)) = back.get_entity(h) else { panic!() };
        let ExtendedEntityData::Civil(a) = &x.data else { panic!() };
        let tin = a.tin_surface().unwrap();
        assert_eq!(tin.vertices.len(), 7);
        let drawn: Vec<_> = tin.visible_triangles().collect();
        assert_eq!(drawn.len(), 1);
        assert!(pts.iter().all(|p| drawn[0].contains(p)));
    }

    #[test]
    fn properties_and_copies_round_trip() {
        let mut doc = drawing();
        let pts = [Vector3::new(0.0, 0.0, 0.0), Vector3::new(10.0, 0.0, 1.0), Vector3::new(0.0, 10.0, 2.0), Vector3::new(10.0, 10.0, 3.0)];
        let defs = [TinDefinition { operation: TinOperation::AddPoints(pts.to_vec()), id: [0; 16], texts: Vec::new(), sources: Vec::new() }];
        let props = SurfaceProperties { name: "EG".into(), description: "Existing ground".into(), ..SurfaceProperties::default() };
        let h = add_tin_surface_with_properties(&mut doc, &props, &defs, false).unwrap();
        let empty = add_tin_surface_with_properties(&mut doc, &SurfaceProperties { name: "E".into(), description: "Description".into(), ..props.clone() }, &[], false).unwrap();
        let read = |doc: &CadDocument, h: Handle| {
            let Some(EntityType::Extended(x)) = doc.get_entity(h) else { panic!() };
            let ExtendedEntityData::Civil(a) = &x.data else { panic!() };
            a.clone()
        };
        let source = read(&doc, h).tin_surface().unwrap();
        let copy = add_tin_surface_copy(&mut doc, &SurfaceProperties { name: "EG (1)".into(), ..SurfaceProperties::default() }, &source).unwrap();
        let path = std::env::temp_dir().join(format!("civil-tin-props-{}.dwg", std::process::id()));
        DwgWriter::write_to_file(&path, &doc).unwrap();
        let back = DwgReader::from_file(&path).unwrap().read().unwrap();
        std::fs::remove_file(&path).unwrap();
        let a = read(&back, h);
        assert_eq!(a.surface_name().as_deref(), Some("EG"));
        assert_eq!(a.decode().strings[3], "Existing ground");
        assert_eq!(read(&back, empty).decode().strings, ["", "", "E", "Description", ""]);
        assert_eq!(read(&back, empty).surface_name().as_deref(), Some("E"));
        let c = read(&back, copy);
        let (defs, auto) = c.tin_definitions().unwrap();
        assert!(!auto);
        assert_eq!(defs.len(), 1);
        assert!(matches!(defs[0].operation, TinOperation::Kind40(0)));
        let (tin, snap) = (c.tin_surface().unwrap(), c.tin_snapshot().unwrap());
        assert_eq!(tin.vertices.len(), source.vertices.len());
        assert_eq!(snap.triangles.len(), source.triangles.len());
        let mut drawn: Vec<_> = tin.visible_triangles().collect();
        let mut want: Vec<_> = source.visible_triangles().collect();
        let key = |t: &[Vector3; 3]| { let mut k: Vec<_> = t.iter().map(|p| (p.x.to_bits(), p.y.to_bits())).collect(); k.sort(); k };
        drawn.sort_by_key(key);
        want.sort_by_key(key);
        assert_eq!(drawn, want);
    }

    #[test]
    fn a_new_drawing_gets_its_surface_style() {
        let mut doc = CadDocument::new();
        doc.version = DxfVersion::AC1032;
        let pts = [Vector3::new(0.0, 0.0, 0.0), Vector3::new(10.0, 0.0, 1.0), Vector3::new(0.0, 10.0, 2.0)];
        add_tin_surface(&mut doc, "S", &pts, None).unwrap();
        let path = std::env::temp_dir().join(format!("civil-tin-new-{}.dwg", std::process::id()));
        DwgWriter::write_to_file(&path, &doc).unwrap();
        let back = DwgReader::from_file(&path).unwrap().read().unwrap();
        std::fs::remove_file(&path).unwrap();
        let style = default_style(&back).unwrap();
        let o = object(&back, Handle::new(style)).unwrap();
        assert_eq!(o.dxf_name, "AECC_SURFACE_STYLE");
        // The name, the 17 key texts and two texts per component.
        let d = o.decode();
        assert_eq!(d.strings.len(), 1 + 17 + 2 * 25);
        assert!(d.strings.iter().any(|t| t.ends_with(";ANSI31")));
    }

    #[test]
    fn definitions_round_trip() {
        use crate::classes::aec::civil::{TinBoundaryType, TinLines};
        let mut doc = drawing();
        let grid: Vec<Vector3> = (0..5).flat_map(|i| (0..5).map(move |j| Vector3::new(i as f64 * 25.0, j as f64 * 25.0, 10.0 + i as f64 + j as f64))).collect();
        let lines = |pl: Vec<Vector3>| TinLines { objects: 0, polylines: vec![pl], mid_ordinate: 1.0, maximum_distance: 0.0, weeding_distance: 0.0, weeding_angle: 0.0 };
        let def = |operation, texts: &[&str]| TinDefinition { operation, id: [0; 16], texts: texts.iter().map(|t| t.to_string()).collect(), sources: Vec::new() };
        let (a, b) = (Vector3::new(10.0, 40.0, 30.0), Vector3::new(90.0, 55.0, 30.0));
        let mut defs = vec![
            def(TinOperation::AddPoints(grid), &[]),
            def(TinOperation::Breaklines(TinBreaklineType::Standard, lines(vec![a, b])), &["B1"]),
            def(TinOperation::Boundary { boundary_type: TinBoundaryType::Hide, non_destructive: false, lines: lines(vec![Vector3::new(70.0, -5.0, 0.0), Vector3::new(105.0, -5.0, 0.0), Vector3::new(105.0, 30.0, 0.0), Vector3::new(70.0, 30.0, 0.0), Vector3::new(70.0, -5.0, 0.0)]) }, &["H1"]),
            def(TinOperation::DeleteVertex(Vector2::new(25.0, 75.0)), &[]),
            def(TinOperation::Raise(2.0), &[]),
        ];
        // A caller's id is kept; an all-zero one gets a new id.
        defs[0].id = [7; 16];
        // Texts must match the kinds.
        add_tin_surface_with(&mut doc, "S", &defs[1..2].iter().map(|d| TinDefinition { texts: Vec::new(), ..d.clone() }).collect::<Vec<_>>(), false, None).unwrap_err();
        let h = add_tin_surface_with(&mut doc, "S", &defs, true, None).unwrap();
        let path = std::env::temp_dir().join(format!("civil-tin-defs-{}.dwg", std::process::id()));
        DwgWriter::write_to_file(&path, &doc).unwrap();
        let back = DwgReader::from_file(&path).unwrap().read().unwrap();
        std::fs::remove_file(&path).unwrap();
        let Some(EntityType::Extended(x)) = back.get_entity(h) else { panic!() };
        let ExtendedEntityData::Civil(r) = &x.data else { panic!() };
        let (read, auto) = r.tin_definitions().unwrap();
        assert!(auto);
        assert_eq!(read.iter().map(|d| (&d.operation, &d.texts)).collect::<Vec<_>>(), defs.iter().map(|d| (&d.operation, &d.texts)).collect::<Vec<_>>());
        assert_eq!(read[0].id, [7; 16]);
        assert_ne!(read[1].id, [0; 16]);
    }

    /// A snapshot keeps what the definitions before it build; the surface
    /// applies the later ones (TS01, TS02); a second snapshot is refused.
    #[test]
    fn a_snapshot_keeps_the_triangulation_before_it() {
        let mut doc = drawing();
        let def = |operation| TinDefinition { operation, id: [0; 16], texts: Vec::new(), sources: Vec::new() };
        let grid: Vec<Vector3> = (0..3).flat_map(|i| (0..3).map(move |j| Vector3::new(i as f64 * 10.0, j as f64 * 10.0, 5.0))).collect();
        let defs = [def(TinOperation::AddPoints(grid)), def(TinOperation::Kind40(0)), def(TinOperation::Raise(2.0))];
        add_tin_surface_with(&mut doc, "T", &[defs[0].clone(), defs[1].clone(), defs[1].clone()], false, None).unwrap_err();
        let h = add_tin_surface_with(&mut doc, "S", &defs, false, None).unwrap();
        let Some(EntityType::Extended(x)) = doc.get_entity(h) else { panic!() };
        let ExtendedEntityData::Civil(a) = &x.data else { panic!() };
        let (now, kept) = (a.tin_surface().unwrap(), a.tin_snapshot().unwrap());
        assert_eq!((now.vertices.len(), kept.vertices.len(), now.vertices[4].position.z, kept.vertices[4].position.z), (13, 13, 7.0, 5.0));
        assert_eq!(a.tin_definitions().unwrap().0.len(), 3);
    }

    /// An edit on a surface of given triangles (an import) starts from its
    /// snapshot: the stored triangles plus the edit, the snapshot kept as
    /// it was, the edit recorded after it (#5340 in OpenCADStudio).
    #[test]
    fn an_edit_on_given_triangles_builds_on_the_snapshot() {
        let mut doc = drawing();
        let v = [Vector3::new(0.0, 0.0, 1.0), Vector3::new(10.0, 0.0, 2.0), Vector3::new(10.0, 10.0, 3.0), Vector3::new(0.0, 10.0, 4.0)];
        let h = add_tin_surface_from_triangles(&mut doc, "Imported", &v, &[[0, 1, 2], [0, 2, 3]], &[false; 2], None).unwrap();
        add_tin_surface_edit(&mut doc, h, TinOperation::AddVertex(Vector3::new(5.0, 4.0, 9.0))).unwrap();
        let Some(EntityType::Extended(x)) = doc.get_entity(h) else { panic!() };
        let ExtendedEntityData::Civil(a) = &x.data else { panic!() };
        let (now, kept) = (a.tin_surface().unwrap(), a.tin_snapshot().unwrap());
        assert_eq!((now.vertices.len(), kept.vertices.len(), kept.visible_triangles().count()), (9, 8, 2));
        assert!(now.vertices.iter().any(|p| p.position == Vector3::new(5.0, 4.0, 9.0)));
        let ops: Vec<TinOperation> = a.tin_definitions().unwrap().0.into_iter().map(|d| d.operation).collect();
        assert_eq!(ops, [TinOperation::Kind40(0), TinOperation::AddVertex(Vector3::new(5.0, 4.0, 9.0))]);
    }

    /// An imported surface's hidden regions ride in with the rebuild: a
    /// triangle hidden by triple (its vertices' plan positions, any
    /// order) reads back hidden; triples that match no built triangle are
    /// dropped (the tie-break diagonal can differ).
    #[test]
    fn a_hidden_triple_hides_its_triangle() {
        let mut doc = drawing();
        let pts: Vec<Vector3> = [(0.0, 0.0, 0.0), (10.0, 0.0, 1.0), (0.0, 10.0, 2.0), (10.0, 10.0, 3.0), (20.0, 0.0, 1.5), (20.0, 10.0, 2.5), (5.0, 5.0, 4.0), (15.0, 5.0, 3.5), (0.0, 20.0, 2.0), (20.0, 20.0, 5.0)].iter().map(|p| Vector3::new(p.0, p.1, p.2)).collect();
        let built = |doc: &mut CadDocument| {
            let h = add_tin_surface(doc, "S", &pts, None).unwrap();
            let Some(EntityType::Extended(x)) = doc.get_entity(h) else { panic!() };
            let ExtendedEntityData::Civil(a) = &x.data else { panic!() };
            a.tin_surface().unwrap()
        };
        let t = built(&mut doc);
        let first = t.visible_triangles().next().unwrap();
        let mut moved = first;
        moved.reverse();
        let mut doc = drawing();
        let t = add_tin_surface_hidden(&mut doc, "S", &pts, &[moved], None).unwrap();
        let Some(EntityType::Extended(x)) = doc.get_entity(t) else { panic!() };
        let ExtendedEntityData::Civil(a) = &x.data else { panic!() };
        let tin = a.tin_surface().unwrap();
        let (corner, interior) = tin.triangles.iter().filter(|tr| tr.flags & 1 != 0).partition::<Vec<_>, _>(|tr| tr.vertices.iter().any(|v| *v < 4));
        assert_eq!(interior.len(), 1);
        assert_eq!(corner.len(), tin.triangles.iter().filter(|tr| tr.flags & 1 != 0).count() - 1);
        let hidden = interior[0].vertices.map(|v| tin.vertices[v as usize].position);
        assert!(hidden.iter().all(|p| first.iter().any(|q| (p.x - q.x).abs() < 1e-9 && (p.y - q.y).abs() < 1e-9)));
        // A triple at plan positions no triangle holds is dropped.
        let mut doc = drawing();
        let t = add_tin_surface_hidden(&mut doc, "S", &pts, &[moved, [Vector3::new(-1.0, -1.0, 0.0), Vector3::new(-2.0, -1.0, 0.0), Vector3::new(-1.0, -2.0, 0.0)]], None).unwrap();
        let Some(EntityType::Extended(x)) = doc.get_entity(t) else { panic!() };
        let ExtendedEntityData::Civil(a) = &x.data else { panic!() };
        let tin = a.tin_surface().unwrap();
        assert_eq!(tin.triangles.iter().filter(|tr| tr.flags & 1 != 0 && tr.vertices.iter().all(|v| *v >= 4)).count(), 1);
    }

    /// An empty surface stores the shell (four corners at the drawing
    /// extremes, no triangles) and decodes back as empty, not `None`; so
    /// does the snapshot of a snapshot-only surface (Pipe Networks-3B).
    #[test]
    fn an_empty_surface_round_trips_as_a_shell() {
        let mut doc = drawing();
        let h = add_empty_tin_surface(&mut doc, "EG", None).unwrap();
        let snapshot_only = [TinDefinition { operation: TinOperation::Kind40(0), id: [0; 16], texts: Vec::new(), sources: Vec::new() }];
        let hs = add_tin_surface_with(&mut doc, "SNAP", &snapshot_only, false, None).unwrap();
        let path = std::env::temp_dir().join(format!("civil-tin-empty-{}.dwg", std::process::id()));
        DwgWriter::write_to_file(&path, &doc).unwrap();
        let back = DwgReader::from_file(&path).unwrap().read().unwrap();
        std::fs::remove_file(&path).unwrap();
        for (handle, snapshot) in [(h, false), (hs, true)] {
            let Some(EntityType::Extended(x)) = back.get_entity(handle) else { panic!() };
            let ExtendedEntityData::Civil(a) = &x.data else { panic!() };
            let shell = a.tin_surface().unwrap();
            assert_eq!(shell.vertices.len(), 4);
            assert!(shell.triangles.is_empty());
            let m = f64::MAX;
            assert_eq!(shell.vertices[0].position, Vector3::new(m, m, m));
            assert_eq!(shell.vertices[3].position, Vector3::new(m, -m, -m));
            assert_eq!(a.tin_snapshot().is_some(), snapshot);
            // An empty surface reads an empty list, not "unread" (#1037).
            assert_eq!(a.tin_definitions().map(|(d, _)| d.len()), Some(usize::from(snapshot)));
            if snapshot {
                assert_eq!(a.tin_snapshot().unwrap().triangles.len(), 0);
            }
        }
    }

    /// The surface `h` of `doc` read back through a DWG round trip.
    fn read_back(doc: &CadDocument, h: Handle, tag: &str) -> (crate::classes::aec::civil::TinSurface, Option<crate::classes::aec::civil::TinSurface>) {
        let path = std::env::temp_dir().join(format!("civil-tin-{tag}-{}.dwg", std::process::id()));
        DwgWriter::write_to_file(&path, doc).unwrap();
        let back = DwgReader::from_file(&path).unwrap().read().unwrap();
        std::fs::remove_file(&path).unwrap();
        let Some(EntityType::Extended(x)) = back.get_entity(h) else { panic!() };
        let ExtendedEntityData::Civil(a) = &x.data else { panic!() };
        (a.tin_surface().unwrap(), a.tin_snapshot())
    }

    /// The visible triangles as sorted plan-position triples, any rotation.
    fn drawn_set(tin: &crate::classes::aec::civil::TinSurface) -> std::collections::BTreeSet<[(u64, u64, u64); 3]> {
        tin.visible_triangles()
            .map(|t| {
                let mut k = t.map(|p| (p.x.to_bits(), p.y.to_bits(), p.z.to_bits()));
                k.sort();
                k
            })
            .collect()
    }

    fn given_set(vertices: &[Vector3], triangles: &[[usize; 3]], hidden: &[bool]) -> std::collections::BTreeSet<[(u64, u64, u64); 3]> {
        triangles
            .iter()
            .zip(hidden)
            .filter(|(_, h)| !**h)
            .map(|(t, _)| {
                let mut k = t.map(|i| (vertices[i].x.to_bits(), vertices[i].y.to_bits(), vertices[i].z.to_bits()));
                k.sort();
                k
            })
            .collect()
    }

    /// Every edge has the triangle across it as its neighbour, except the
    /// four edges of the bounding corners' rectangle: the stored
    /// triangulation covers the rectangle with no gap.
    fn assert_covers_the_corners(tin: &crate::classes::aec::civil::TinSurface) {
        let mut by_edge = std::collections::HashMap::new();
        for (t, tri) in tin.triangles.iter().enumerate() {
            for k in 0..3 {
                assert!(by_edge.insert((tri.vertices[k], tri.vertices[(k + 1) % 3]), t as i32).is_none(), "an edge is used twice in one direction");
            }
        }
        let mut hull = 0;
        for tri in &tin.triangles {
            for k in 0..3 {
                let (a, b) = (tri.vertices[k], tri.vertices[(k + 1) % 3]);
                let across = *by_edge.get(&(b, a)).unwrap_or(&-1);
                assert_eq!(tri.neighbors[k], across);
                if across == -1 {
                    assert!(a < 4 && b < 4, "a hull edge off the corner rectangle");
                    hull += 1;
                }
            }
            let [a, b, c] = tri.vertices.map(|v| tin.vertices[v as usize].position);
            assert!(orient(a, b, c) > 0.0, "a triangle is not counter-clockwise");
        }
        assert_eq!(hull, 4);
        // Triangles that use a corner are hidden.
        assert!(tin.triangles.iter().filter(|t| t.vertices.iter().any(|v| *v < 4)).all(|t| t.flags & 1 != 0));
    }

    /// A surface given by its triangles keeps them exactly, even where the
    /// Delaunay triangulation of its points would choose the other
    /// diagonal; the snapshot holds the same triangulation, so a rebuild
    /// starts from the given triangles.
    #[test]
    fn given_triangles_are_kept_exactly() {
        let mut doc = drawing();
        // A flat rhombus: Delaunay takes the short diagonal (1-3), the
        // given surface the long one (0-2).
        let v = [Vector3::new(0.0, 0.0, 1.0), Vector3::new(10.0, -1.0, 2.0), Vector3::new(20.0, 0.0, 3.0), Vector3::new(10.0, 1.0, 4.0)];
        let t = [[0, 1, 2], [0, 2, 3]];
        let h = add_tin_surface_from_triangles(&mut doc, "FSL", &v, &t, &[false, false], None).unwrap();
        let (tin, snapshot) = read_back(&doc, h, "faces");
        assert_eq!(drawn_set(&tin), given_set(&v, &t, &[false, false]));
        assert_eq!(tin.vertices.len(), 4 + v.len());
        assert_covers_the_corners(&tin);
        let snapshot = snapshot.expect("a snapshot");
        assert_eq!(snapshot.vertices, tin.vertices);
        assert_eq!(snapshot.triangles, tin.triangles);
    }

    /// A non-convex surface with a hole and a triangle given hidden: the
    /// drawn set is the visible given triangles; the given hidden one
    /// stays in the triangulation, hidden; the fill around the surface
    /// and in the hole is hidden.
    #[test]
    fn holes_and_hidden_triangles_are_kept() {
        let mut doc = drawing();
        // A 3 x 3 grid of unit cells, 4 x 4 vertices; the middle cell is a
        // hole (no faces) and the top-right cell is missing (non-convex).
        let v: Vec<Vector3> = (0..4).flat_map(|j| (0..4).map(move |i| Vector3::new(i as f64 * 5.0, j as f64 * 5.0, (i * j) as f64))).collect();
        let at = |i: usize, j: usize| j * 4 + i;
        let mut t = Vec::new();
        for j in 0..3 {
            for i in 0..3 {
                if (i, j) == (1, 1) || (i, j) == (2, 2) {
                    continue;
                }
                t.push([at(i, j), at(i + 1, j), at(i + 1, j + 1)]);
                t.push([at(i, j), at(i + 1, j + 1), at(i, j + 1)]);
            }
        }
        let mut hidden = vec![false; t.len()];
        hidden[0] = true;
        let h = add_tin_surface_from_triangles(&mut doc, "EG", &v, &t, &hidden, None).unwrap();
        let (tin, _) = read_back(&doc, h, "holes");
        assert_eq!(drawn_set(&tin), given_set(&v, &t, &hidden));
        assert_covers_the_corners(&tin);
        // The given hidden triangle is stored, hidden.
        let key = |p: Vector3| (p.x.to_bits(), p.y.to_bits());
        let want: std::collections::BTreeSet<_> = t[0].iter().map(|i| key(v[*i])).collect();
        assert!(tin.triangles.iter().any(|tr| tr.flags & 1 != 0 && tr.vertices.iter().map(|i| key(tin.vertices[*i as usize].position)).collect::<std::collections::BTreeSet<_>>() == want));
        // Nothing visible inside the hole.
        assert!(!tin.visible_triangles().any(|tr| {
            let (x, y) = ((tr[0].x + tr[1].x + tr[2].x) / 3.0, (tr[0].y + tr[1].y + tr[2].y) / 3.0);
            x > 5.0 && x < 10.0 && y > 5.0 && y < 10.0
        }));
    }

    /// Points no triangle uses are left out; the indices of the triangles
    /// follow.
    #[test]
    fn unused_points_are_left_out() {
        let mut doc = drawing();
        let v = [Vector3::new(99.0, 99.0, 0.0), Vector3::new(0.0, 0.0, 0.0), Vector3::new(10.0, 0.0, 1.0), Vector3::new(50.0, 50.0, 0.0), Vector3::new(0.0, 10.0, 2.0)];
        let t = [[1, 2, 4]];
        let h = add_tin_surface_from_triangles(&mut doc, "S", &v, &t, &[false], None).unwrap();
        let (tin, _) = read_back(&doc, h, "unused");
        assert_eq!(tin.vertices.len(), 4 + 3);
        assert_eq!(drawn_set(&tin), given_set(&v, &t, &[false]));
        assert_covers_the_corners(&tin);
    }

    /// Bad input is refused and adds nothing.
    #[test]
    fn bad_triangles_are_refused() {
        let v = [Vector3::new(0.0, 0.0, 0.0), Vector3::new(10.0, 0.0, 1.0), Vector3::new(0.0, 10.0, 2.0), Vector3::new(10.0, 10.0, 3.0), Vector3::new(5.0, 0.0, 9.0), Vector3::new(0.0, 0.0, 5.0)];
        let refused = |t: &[[usize; 3]], hidden: &[bool]| {
            let mut doc = drawing();
            let before = doc.entities().count();
            let r = add_tin_surface_from_triangles(&mut doc, "S", &v, t, hidden, None);
            assert_eq!(doc.entities().count(), before);
            r.is_err()
        };
        assert!(refused(&[], &[]), "no triangles");
        assert!(refused(&[[0, 1, 2]], &[]), "hidden flags do not match");
        assert!(refused(&[[0, 1, 7]], &[false]), "index out of range");
        assert!(refused(&[[0, 2, 1]], &[false]), "clockwise");
        assert!(refused(&[[0, 4, 1]], &[false]), "degenerate");
        assert!(refused(&[[0, 1, 2], [0, 1, 3]], &[false, false]), "overlapping triangles");
        assert!(refused(&[[0, 1, 2], [5, 1, 2]], &[false, false]), "two points at one plan position");
        let nan = [Vector3::new(f64::NAN, 0.0, 0.0), v[1], v[2]];
        let mut doc = drawing();
        assert!(add_tin_surface_from_triangles(&mut doc, "S", &nan, &[[0, 1, 2]], &[false], None).is_err(), "not finite");
    }

    /// An island of triangles inside a hole of the surface, and two
    /// triangles that touch at one point only: all drawn as given, the
    /// rest of the rectangle filled hidden.
    #[test]
    fn islands_and_touching_triangles_are_filled_around() {
        let mut doc = drawing();
        // A ring of four quads around a 30 x 30 hole, an island triangle in
        // the hole, and a triangle outside touching the ring at a corner.
        let mut v = vec![];
        for (x, y) in [(0.0, 0.0), (50.0, 0.0), (50.0, 50.0), (0.0, 50.0), (10.0, 10.0), (40.0, 10.0), (40.0, 40.0), (10.0, 40.0)] {
            v.push(Vector3::new(x, y, 1.0));
        }
        let ring = [[0, 1, 5], [0, 5, 4], [1, 2, 6], [1, 6, 5], [2, 3, 7], [2, 7, 6], [3, 0, 4], [3, 4, 7]];
        v.extend([Vector3::new(20.0, 20.0, 2.0), Vector3::new(30.0, 20.0, 2.0), Vector3::new(25.0, 30.0, 2.0)]);
        v.extend([Vector3::new(60.0, 50.0, 3.0), Vector3::new(60.0, 60.0, 3.0)]);
        let mut t: Vec<[usize; 3]> = ring.to_vec();
        t.push([8, 9, 10]);
        t.push([2, 11, 12]);
        let hidden = vec![false; t.len()];
        let h = add_tin_surface_from_triangles(&mut doc, "S", &v, &t, &hidden, None).unwrap();
        let (tin, _) = read_back(&doc, h, "island");
        assert_eq!(drawn_set(&tin), given_set(&v, &t, &hidden));
        assert_covers_the_corners(&tin);
        // Euler on a covered rectangle: 2V - 2 - 4 triangles.
        assert_eq!(tin.triangles.len(), 2 * tin.vertices.len() - 6);
        // The same surface under every rotation of the point numbers: the
        // fill must not depend on which boundary edge it starts from.
        let n = v.len();
        for k in 1..n {
            let rv: Vec<Vector3> = (0..n).map(|i| v[(i + n - k) % n]).collect();
            let rt: Vec<[usize; 3]> = t.iter().map(|f| f.map(|i| (i + k) % n)).collect();
            let mut doc = drawing();
            let h = add_tin_surface_from_triangles(&mut doc, "S", &rv, &rt, &hidden, None).unwrap_or_else(|e| panic!("rotation {k}: {e:?}"));
            let (tin, _) = read_back(&doc, h, "island");
            assert_eq!(drawn_set(&tin), given_set(&rv, &rt, &hidden), "rotation {k}");
            assert_eq!(tin.triangles.len(), 2 * tin.vertices.len() - 6, "rotation {k}");
        }
    }

    /// Two separate triangles whose rightmost points line up: the second
    /// bridge must leave the corner the first bridge already uses from the
    /// side that faces it (#1456).
    #[test]
    fn separate_triangles_lined_up_on_a_map_grid_are_filled_around() {
        let p = |e: f64, n: f64| Vector3::new(500_000.0 + e, 6_900_000.0 + n, 10.0);
        for shift in [-1.0, 0.0, 1.0, 50.0] {
            let v = [p(20.0, 0.0), p(20.0, 10.0), p(30.0, 10.0), p(20.0 + shift, 20.0), p(30.0 + shift, 20.0), p(30.0 + shift, 30.0)];
            let t = [[0, 2, 1], [3, 4, 5]];
            let hidden = [false, false];
            let mut doc = drawing();
            let h = add_tin_surface_from_triangles(&mut doc, "S", &v, &t, &hidden, None).unwrap_or_else(|e| panic!("shift {shift}: {e:?}"));
            let (tin, _) = read_back(&doc, h, "separate");
            assert_eq!(drawn_set(&tin), given_set(&v, &t, &hidden), "shift {shift}");
            assert_eq!(tin.triangles.len(), 2 * tin.vertices.len() - 6, "shift {shift}");
        }
    }

    #[test]
    fn feature_lines_are_breakline_sources() {
        use super::super::site::{add_feature_line, add_feature_line_vertices, add_site, FeatureLineVertex};
        use crate::classes::aec::civil::TinLines;
        let mut doc = CadDocument::new();
        let site = add_site(&mut doc, "Site", "").unwrap();
        let south = [Vector3::new(0.0, -5.0, 0.0), Vector3::new(10.0, -5.0, 1.0)];
        let straight = add_feature_line(&mut doc, site, "South", &south, None).unwrap();
        // A quarter circle of radius 10 about the origin, counterclockwise.
        let bulge = (std::f64::consts::FRAC_PI_2 / 4.0).tan();
        let arc = [
            FeatureLineVertex { point: Vector3::new(10.0, 0.0, 0.0), bulge, elevation_point: false },
            FeatureLineVertex { point: Vector3::new(0.0, 10.0, 4.0), bulge: 0.0, elevation_point: false },
        ];
        let arc = add_feature_line_vertices(&mut doc, site, "Arc", &arc, None).unwrap();
        let def = TinDefinition {
            operation: TinOperation::Breaklines(TinBreaklineType::Standard, TinLines { objects: 2, polylines: Vec::new(), mid_ordinate: 0.1, maximum_distance: 0.0, weeding_distance: 0.0, weeding_angle: 0.0 }),
            texts: Vec::new(),
            id: [0; 16],
            sources: vec![straight.value(), arc.value()],
        };
        let out = with_source_geometry(&doc, &[def]).unwrap();
        let TinOperation::Breaklines(_, l) = &out[0].operation else { panic!() };
        assert_eq!(l.polylines[0], south.to_vec());
        let pts = &l.polylines[1];
        assert!(pts.len() > 3, "the arc is tessellated: {pts:?}");
        for (k, p) in pts.iter().enumerate() {
            assert!(((p.x * p.x + p.y * p.y).sqrt() - 10.0).abs() < 1e-9, "on the arc: {p:?}");
            assert!(p.x >= -1e-9 && p.y >= -1e-9, "counterclockwise quarter: {p:?}");
            let fraction = if k + 1 == pts.len() {
                1.0
            } else {
                let step = 2.0 * (1.0_f64 - 0.1 / 10.0).acos();
                k as f64 * step / std::f64::consts::FRAC_PI_2
            };
            assert!((p.z - 4.0 * fraction).abs() < 1e-9, "z along the arc: {p:?}");
        }
        for w in pts.windows(2) {
            let half = ((w[1].x - w[0].x).powi(2) + (w[1].y - w[0].y).powi(2)).sqrt() / 2.0;
            assert!(10.0 - (100.0 - half * half).sqrt() <= 0.1 + 1e-9, "mid-ordinate within 0.1");
        }
        // Coordinates Civil 3D 2027 returned for feature lines (acadrust#979).
        for (authored, civil) in [(500000.9823216774, 500000.98232167726), (1500000.7402324784, 1500000.7402324788), (500004.03907070815, 500004.0390707082), (1500003.0561794476, 1500003.056179447)] {
            assert_eq!(feature_line_plan(authored), civil);
        }
    }
}

#[cfg(test)]
#[test]
fn survey_crest_linked_breakline_resolves_both_rails() {
    use crate::classes::aec::civil::TinLines;

    let mut doc = CadDocument::new();
    let site = super::site::add_site(&mut doc, "Walls", "").unwrap();
    let point = |x, y, z| Vector3::new(500_000.0 + x, 1_500_000.0 + y, z);
    let toe = [point(0.0, 0.0, 0.0), point(8.0, 0.0, 0.0)];
    let crest = [point(0.0, 0.01, 2.0), point(8.0, 0.01, 2.0)];
    let definition = |operation, sources| TinDefinition {
        operation, id: [0; 16], texts: vec![], sources,
    };

    let mut definitions = vec![definition(TinOperation::AddPoints(vec![
        point(-2.0, -2.0, 0.0), point(10.0, -2.0, 0.0),
        point(10.0, 2.0, 2.0), point(-2.0, 2.0, 2.0),
    ]), vec![])];
    for (name, rail) in [("Toe", toe), ("Crest", crest)] {
        let line = super::site::add_feature_line(&mut doc, site, name, &rail, None).unwrap();
        definitions.push(definition(TinOperation::Breaklines(
            TinBreaklineType::Standard,
            TinLines {
                objects: 1, polylines: vec![], mid_ordinate: 0.1,
                maximum_distance: 0.0, weeding_distance: 0.0, weeding_angle: 0.0,
            },
        ), vec![line.value()]));
    }

    let resolved = with_source_geometry(&doc, &definitions).unwrap();
    // The rails resolve to the breaklines' points; building is the engine's.
    let rails: Vec<Vec<Vector3>> = resolved[1..].iter().map(|d| match &d.operation {
        TinOperation::Breaklines(_, lines) => lines.polylines.concat(),
        _ => panic!("a breakline stays a breakline"),
    }).collect();
    for (rail, line) in [toe, crest].iter().zip(&rails) {
        assert!(rail.iter().all(|p| line.iter().any(|q| (*q - *p).length() < 1e-8)), "missing rail vertex");
    }
}
