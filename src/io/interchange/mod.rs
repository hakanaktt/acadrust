//! A neutral mesh scene for converting between 3D formats directly.
//!
//! [`Scene`] holds named nodes in a hierarchy (local transforms), named
//! triangle meshes (positions, optional normals and UVs, triangles grouped by
//! material), and PBR materials. Readers fill it straight from STL, OBJ (+MTL),
//! FBX, COLLADA, and glTF / GLB, with no [`CadDocument`](crate::CadDocument)
//! in between; writers produce GLB, glTF (+`.bin`), OBJ (+MTL), binary STL,
//! COLLADA, and ASCII FBX 7.4 from it. With the `export` feature, DWG / DXF
//! drawings are read through the existing GLB export, one node per block
//! insert and one per layer for the rest.
//!
//! Coordinates are kept in the source's unit and up axis
//! ([`Scene::metres_per_unit`], [`Scene::up`]); [`Scene::converted`] changes
//! both. Writers convert themselves: glTF writes metres, Y up; the other
//! formats millimetres, Z up, with their unit field set where they have one.
//!
//! ```rust,ignore
//! use acadrust::io::interchange::{read_file, write_file, ReadOptions};
//! let scene = read_file("cabinet.fbx", &ReadOptions::default())?;
//! write_file(&scene, "cabinet.glb")?;
//! ```

use std::path::Path;

use crate::error::{DxfError, Result};
use crate::io::import::mesh::{mul_matrix, transform_point};

mod read_collada;
mod read_fbx;
mod read_gltf;
mod read_obj;
mod read_stl;
mod write_collada;
mod write_fbx;
mod write_gltf;
mod write_obj;
mod write_stl;

#[cfg(feature = "export")]
mod read_cad;

mod document;

pub use document::scene_to_document;
pub use write_gltf::{to_glb, to_gltf};

/// Column-major identity matrix.
pub const IDENTITY: [f64; 16] = crate::io::import::mesh::IDENTITY;

/// Which axis points up.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UpAxis {
    Y,
    Z,
}

impl UpAxis {
    /// `"y"` or `"z"`.
    pub fn as_str(self) -> &'static str {
        match self {
            UpAxis::Y => "y",
            UpAxis::Z => "z",
        }
    }
}

/// Where a unit or up axis came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnitSource {
    /// The file says so (or its format defines it, as glTF does).
    File,
    /// [`ReadOptions`] supplied it because the file did not say.
    Option,
    /// Neither: the reader's default was used.
    Assumed,
}

impl UnitSource {
    pub fn as_str(self) -> &'static str {
        match self {
            UnitSource::File => "file",
            UnitSource::Option => "option",
            UnitSource::Assumed => "assumed",
        }
    }
}

/// A node: a name, a parent, a local transform, and optionally a mesh.
#[derive(Debug, Clone, PartialEq)]
pub struct Node {
    pub name: String,
    /// Index into [`Scene::nodes`]; always smaller than the node's own index
    /// is not required, but the parent chain must not loop.
    pub parent: Option<usize>,
    /// Column-major 4 × 4 local transform.
    pub local: [f64; 16],
    /// Index into [`Scene::meshes`]. Several nodes may share one mesh.
    pub mesh: Option<usize>,
}

/// Triangles that share one material.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct TriangleGroup {
    /// Index into [`Scene::materials`]; `None` is the writer's default.
    pub material: Option<usize>,
    /// Indices into the mesh's vertex arrays.
    pub triangles: Vec<[u32; 3]>,
}

/// A triangle mesh with per-vertex attributes.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct MeshData {
    pub name: String,
    pub positions: Vec<[f64; 3]>,
    /// Empty, or one per position.
    pub normals: Vec<[f32; 3]>,
    /// Empty, or one per position.
    pub uvs: Vec<[f32; 2]>,
    pub groups: Vec<TriangleGroup>,
}

impl MeshData {
    pub fn triangle_count(&self) -> usize {
        self.groups.iter().map(|g| g.triangles.len()).sum()
    }
}

/// A PBR metallic-roughness material.
#[derive(Debug, Clone, PartialEq)]
pub struct Material {
    pub name: String,
    /// Linear RGBA, 0–1.
    pub base_color: [f32; 4],
    pub metallic: f32,
    pub roughness: f32,
    pub double_sided: bool,
    /// Free-form data kept from the source (glTF `extras`).
    pub extras: Option<serde_json::Value>,
}

impl Material {
    /// A dielectric material with roughness 0.5.
    pub fn named(name: &str, base_color: [f32; 4]) -> Self {
        Self {
            name: name.to_string(),
            base_color,
            metallic: 0.0,
            roughness: 0.5,
            double_sided: false,
            extras: None,
        }
    }
}

/// Something worth telling the user about.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Warning {
    /// kebab-case
    pub code: String,
    pub message: String,
}

/// Source content that was not converted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Skipped {
    pub kind: String,
    pub count: usize,
    pub reason: String,
}

/// The neutral scene.
#[derive(Debug, Clone, PartialEq)]
pub struct Scene {
    pub nodes: Vec<Node>,
    pub meshes: Vec<MeshData>,
    pub materials: Vec<Material>,
    /// Metres per coordinate unit of the geometry.
    pub metres_per_unit: f64,
    /// The source's unit, for reports (`"mm"`, `"in"` …). May differ from
    /// [`metres_per_unit`](Self::metres_per_unit) when the reader converted
    /// on the way in (DWG goes through GLB, which is metres).
    pub source_unit: String,
    pub unit_source: UnitSource,
    pub up: UpAxis,
    pub up_source: UnitSource,
    pub warnings: Vec<Warning>,
    pub skipped: Vec<Skipped>,
}

impl Scene {
    /// An empty scene in the given unit and up axis.
    pub fn new(metres_per_unit: f64, up: UpAxis) -> Self {
        Self {
            nodes: Vec::new(),
            meshes: Vec::new(),
            materials: Vec::new(),
            metres_per_unit,
            source_unit: unit_short_name(metres_per_unit).to_string(),
            unit_source: UnitSource::File,
            up,
            up_source: UnitSource::File,
            warnings: Vec::new(),
            skipped: Vec::new(),
        }
    }

    pub fn warn(&mut self, code: &str, message: impl Into<String>) {
        let message = message.into();
        if !self
            .warnings
            .iter()
            .any(|w| w.code == code && w.message == message)
        {
            self.warnings.push(Warning {
                code: code.to_string(),
                message,
            });
        }
    }

    pub fn skip(&mut self, kind: &str, count: usize, reason: &str) {
        if count == 0 {
            return;
        }
        if let Some(entry) = self
            .skipped
            .iter_mut()
            .find(|s| s.kind == kind && s.reason == reason)
        {
            entry.count += count;
        } else {
            self.skipped.push(Skipped {
                kind: kind.to_string(),
                count,
                reason: reason.to_string(),
            });
        }
    }

    /// World transform of a node (parents applied). A looping parent chain
    /// is cut.
    pub fn world(&self, index: usize) -> [f64; 16] {
        let mut chain = Vec::new();
        let mut current = Some(index);
        while let Some(i) = current {
            if chain.len() > self.nodes.len() || i >= self.nodes.len() {
                break;
            }
            chain.push(i);
            current = self.nodes[i].parent;
        }
        let mut world = IDENTITY;
        for &i in chain.iter().rev() {
            world = mul_matrix(&world, &self.nodes[i].local);
        }
        world
    }

    /// Triangles over all mesh instances.
    pub fn triangle_count(&self) -> usize {
        self.nodes
            .iter()
            .filter_map(|n| n.mesh)
            .filter_map(|m| self.meshes.get(m))
            .map(MeshData::triangle_count)
            .sum()
    }

    /// Nodes that place a mesh, with their world transform.
    pub fn instances(&self) -> Vec<(usize, [f64; 16])> {
        (0..self.nodes.len())
            .filter(|&i| self.nodes[i].mesh.map_or(false, |m| m < self.meshes.len()))
            .map(|i| (i, self.world(i)))
            .collect()
    }

    /// The bounding box of every placed triangle corner, in millimetres,
    /// with Z up. `None` when there are no triangles.
    pub fn bounds_mm_zup(&self) -> Option<([f64; 3], [f64; 3])> {
        let to_mm = self.metres_per_unit * 1000.0;
        let axes = axis_matrix(self.up, UpAxis::Z);
        let mut min = [f64::INFINITY; 3];
        let mut max = [f64::NEG_INFINITY; 3];
        let mut any = false;
        for (node, world) in self.instances() {
            let mesh = &self.meshes[self.nodes[node].mesh.unwrap()];
            let full = mul_matrix(&axes, &world);
            let mut used = vec![false; mesh.positions.len()];
            for group in &mesh.groups {
                for tri in &group.triangles {
                    for &i in tri {
                        if let Some(slot) = used.get_mut(i as usize) {
                            *slot = true;
                        }
                    }
                }
            }
            for (position, used) in mesh.positions.iter().zip(used) {
                if !used {
                    continue;
                }
                let p = transform_point(&full, position[0], position[1], position[2]);
                for (axis, value) in [p.x, p.y, p.z].into_iter().enumerate() {
                    let value = value * to_mm;
                    if value.is_finite() {
                        min[axis] = min[axis].min(value);
                        max[axis] = max[axis].max(value);
                        any = true;
                    }
                }
            }
        }
        any.then_some((min, max))
    }

    /// The same scene in another unit and up axis. Node transforms are
    /// conjugated and mesh vertices mapped, so world positions move with the
    /// unit and axis change only.
    pub fn converted(&self, metres_per_unit: f64, up: UpAxis) -> Scene {
        let scale = self.metres_per_unit / metres_per_unit;
        let rotation = axis_matrix(self.up, up);
        let mut forward = rotation;
        for value in forward.iter_mut().take(12) {
            *value *= scale;
        }
        let mut inverse = transpose3(&rotation);
        for value in inverse.iter_mut().take(12) {
            *value /= scale;
        }
        let mut out = self.clone();
        out.metres_per_unit = metres_per_unit;
        out.up = up;
        for node in &mut out.nodes {
            node.local = mul_matrix(&mul_matrix(&forward, &node.local), &inverse);
        }
        for mesh in &mut out.meshes {
            for p in &mut mesh.positions {
                let q = transform_point(&forward, p[0], p[1], p[2]);
                *p = [q.x, q.y, q.z];
            }
            for n in &mut mesh.normals {
                let q = transform_point(&rotation, n[0] as f64, n[1] as f64, n[2] as f64);
                *n = [q.x as f32, q.y as f32, q.z as f32];
            }
        }
        out
    }

    /// Every mesh instance in world space, one mesh per placing node, as
    /// formats without a hierarchy need. Returns `(node name, mesh)`.
    pub fn baked(&self) -> Vec<(String, MeshData)> {
        let mut out = Vec::new();
        for (node, world) in self.instances() {
            let source = &self.meshes[self.nodes[node].mesh.unwrap()];
            let normal_matrix = normal_matrix(&world);
            let mut mesh = source.clone();
            for p in &mut mesh.positions {
                let q = transform_point(&world, p[0], p[1], p[2]);
                *p = [q.x, q.y, q.z];
            }
            for n in &mut mesh.normals {
                *n = transform_normal(&normal_matrix, *n);
            }
            if determinant3(&world) < 0.0 {
                for group in &mut mesh.groups {
                    for tri in &mut group.triangles {
                        tri.swap(1, 2);
                    }
                }
            }
            out.push((self.nodes[node].name.clone(), mesh));
        }
        out
    }

    /// Give every mesh without normals flat face normals. Vertices are split
    /// per triangle corner so each face keeps its own normal.
    pub fn ensure_normals(&mut self) {
        for mesh in &mut self.meshes {
            if !mesh.normals.is_empty() && mesh.normals.len() == mesh.positions.len() {
                continue;
            }
            let has_uv = mesh.uvs.len() == mesh.positions.len();
            let mut positions = Vec::new();
            let mut normals = Vec::new();
            let mut uvs = Vec::new();
            let mut groups = Vec::new();
            for group in &mesh.groups {
                let mut triangles = Vec::with_capacity(group.triangles.len());
                for tri in &group.triangles {
                    let Some(corners) = tri
                        .iter()
                        .map(|&i| mesh.positions.get(i as usize).copied())
                        .collect::<Option<Vec<_>>>()
                    else {
                        continue;
                    };
                    let normal = face_normal(corners[0], corners[1], corners[2]);
                    let base = positions.len() as u32;
                    for (k, &i) in tri.iter().enumerate() {
                        positions.push(corners[k]);
                        normals.push(normal);
                        if has_uv {
                            uvs.push(mesh.uvs[i as usize]);
                        }
                    }
                    triangles.push([base, base + 1, base + 2]);
                }
                groups.push(TriangleGroup {
                    material: group.material,
                    triangles,
                });
            }
            mesh.positions = positions;
            mesh.normals = normals;
            mesh.uvs = uvs;
            mesh.groups = groups;
        }
    }

    /// Drop triangles whose index is out of range, empty groups, and the
    /// normal / UV arrays that do not match the vertex count. Readers call it
    /// so writers can trust the indices.
    pub fn sanitize(&mut self) {
        let mut dropped = 0usize;
        for mesh in &mut self.meshes {
            let count = mesh.positions.len() as u32;
            if mesh.normals.len() != mesh.positions.len() {
                mesh.normals.clear();
            }
            if mesh.uvs.len() != mesh.positions.len() {
                mesh.uvs.clear();
            }
            for group in &mut mesh.groups {
                let before = group.triangles.len();
                group.triangles.retain(|t| {
                    t[0] < count
                        && t[1] < count
                        && t[2] < count
                        && t[0] != t[1]
                        && t[1] != t[2]
                        && t[0] != t[2]
                });
                dropped += before - group.triangles.len();
                if group.material.map_or(false, |m| m >= self.materials.len()) {
                    group.material = None;
                }
            }
            mesh.groups.retain(|g| !g.triangles.is_empty());
        }
        let node_count = self.nodes.len();
        for node in &mut self.nodes {
            if node.mesh.map_or(false, |m| m >= self.meshes.len()) {
                node.mesh = None;
            }
            if node.parent.map_or(false, |p| p >= node_count) {
                node.parent = None;
            }
        }
        // Cut loops in the parent chain.
        for i in 0..self.nodes.len() {
            let mut seen = 0;
            let mut current = self.nodes[i].parent;
            while let Some(p) = current {
                seen += 1;
                if p == i || seen > self.nodes.len() {
                    self.nodes[i].parent = None;
                    break;
                }
                current = self.nodes[p].parent;
            }
        }
        if dropped > 0 {
            self.skip(
                "triangle",
                dropped,
                "index out of range or a repeated corner",
            );
        }
    }
}

/// A supported file format.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    Dwg,
    Dxf,
    Stl,
    Obj,
    Fbx,
    Dae,
    Gltf,
    Glb,
}

impl Format {
    /// From a path's extension, case-insensitively.
    pub fn from_path(path: &Path) -> Option<Format> {
        let ext = path.extension()?.to_str()?.to_ascii_lowercase();
        Some(match ext.as_str() {
            "dwg" => Format::Dwg,
            "dxf" => Format::Dxf,
            "stl" => Format::Stl,
            "obj" => Format::Obj,
            "fbx" => Format::Fbx,
            "dae" => Format::Dae,
            "gltf" => Format::Gltf,
            "glb" => Format::Glb,
            _ => return None,
        })
    }

    /// Lower-case extension without the dot.
    pub fn as_str(self) -> &'static str {
        match self {
            Format::Dwg => "dwg",
            Format::Dxf => "dxf",
            Format::Stl => "stl",
            Format::Obj => "obj",
            Format::Fbx => "fbx",
            Format::Dae => "dae",
            Format::Gltf => "gltf",
            Format::Glb => "glb",
        }
    }

    /// Whether [`write_file`] can write it.
    pub fn writable(self) -> bool {
        !matches!(self, Format::Dwg | Format::Dxf)
    }
}

/// Options for the readers.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ReadOptions {
    /// Metres per unit to use when the file does not give its unit.
    pub fallback_unit: Option<f64>,
    /// Up axis to use when the file does not give it.
    pub fallback_up: Option<UpAxis>,
    /// DWG / DXF: chord tolerance for curved faces, in drawing units.
    pub chord_tolerance: Option<f64>,
    /// DWG / DXF: XDATA applications to name materials after (see
    /// `GlbOptions::material_xdata`).
    pub material_xdata: Vec<String>,
}

impl ReadOptions {
    /// Unit for a file that has none: the option, else millimetres.
    pub(crate) fn unit_or_mm(&self) -> (f64, UnitSource) {
        match self.fallback_unit {
            Some(unit) if unit.is_finite() && unit > 0.0 => (unit, UnitSource::Option),
            _ => (0.001, UnitSource::Assumed),
        }
    }

    pub(crate) fn up_or(&self, default: UpAxis) -> (UpAxis, UnitSource) {
        match self.fallback_up {
            Some(up) => (up, UnitSource::Option),
            None => (default, UnitSource::Assumed),
        }
    }
}

/// Read a file into a [`Scene`], choosing the reader by extension.
pub fn read_file(path: impl AsRef<Path>, options: &ReadOptions) -> Result<Scene> {
    let path = path.as_ref();
    let format = Format::from_path(path).ok_or_else(|| {
        DxfError::ImportError(format!("Unsupported input format: {}", path.display()))
    })?;
    let mut scene = match format {
        Format::Stl => read_stl::read(&crate::io::import::read_path_bytes(path)?, path, options)?,
        Format::Obj => read_obj::read_file(path, options)?,
        Format::Fbx => read_fbx::read(&crate::io::import::read_path_bytes(path)?, options)?,
        Format::Dae => read_collada::read(&crate::io::import::read_path_bytes(path)?, options)?,
        Format::Gltf | Format::Glb => {
            read_gltf::read(&crate::io::import::read_path_bytes(path)?, path.parent())?
        }
        Format::Dwg | Format::Dxf => read_drawing(path, format, options)?,
    };
    scene.sanitize();
    Ok(scene)
}

#[cfg(feature = "export")]
fn read_drawing(path: &Path, format: Format, options: &ReadOptions) -> Result<Scene> {
    read_cad::read(path, format, options)
}

#[cfg(not(feature = "export"))]
fn read_drawing(path: &Path, _format: Format, _options: &ReadOptions) -> Result<Scene> {
    Err(DxfError::ImportError(format!(
        "Reading {} needs the `export` feature",
        path.display()
    )))
}

/// Read glTF / GLB bytes into a scene (metres, Y up).
pub fn read_gltf_bytes(bytes: &[u8], base_dir: Option<&Path>) -> Result<Scene> {
    let mut scene = read_gltf::read(bytes, base_dir)?;
    scene.sanitize();
    Ok(scene)
}

/// Write a scene, choosing the writer by extension. glTF also writes a
/// `.bin` beside it; OBJ an `.mtl`.
pub fn write_file(scene: &Scene, path: impl AsRef<Path>) -> Result<()> {
    let path = path.as_ref();
    let format = Format::from_path(path).ok_or_else(|| {
        DxfError::ImportError(format!("Unsupported output format: {}", path.display()))
    })?;
    let write = |p: &Path, bytes: &[u8]| {
        std::fs::write(p, bytes).map_err(|error| {
            DxfError::ImportError(format!("Cannot write '{}': {}", p.display(), error))
        })
    };
    match format {
        Format::Glb => write(path, &to_glb(scene)),
        Format::Gltf => {
            let bin_name = format!(
                "{}.bin",
                path.file_stem().and_then(|s| s.to_str()).unwrap_or("scene")
            );
            let (json, bin) = to_gltf(scene, &bin_name);
            write(&path.with_file_name(&bin_name), &bin)?;
            write(path, json.as_bytes())
        }
        Format::Obj => {
            let mtl_name = format!(
                "{}.mtl",
                path.file_stem().and_then(|s| s.to_str()).unwrap_or("scene")
            );
            let (obj, mtl) = write_obj::to_obj(scene, &mtl_name);
            write(&path.with_file_name(&mtl_name), mtl.as_bytes())?;
            write(path, obj.as_bytes())
        }
        Format::Stl => write(path, &write_stl::to_binary_stl(scene)),
        Format::Dae => write(path, write_collada::to_collada(scene).as_bytes()),
        Format::Fbx => write(path, write_fbx::to_ascii_fbx(scene).as_bytes()),
        Format::Dwg | Format::Dxf => Err(DxfError::ImportError(format!(
            "Writing {} is not supported by the interchange writers",
            format.as_str()
        ))),
    }
}

/// Short name of a unit: `mm`, `cm`, `m`, `in`, `ft` …, else `"<x> m"`.
pub fn unit_short_name(metres_per_unit: f64) -> String {
    const NAMES: &[(f64, &str)] = &[
        (0.001, "mm"),
        (0.01, "cm"),
        (0.1, "dm"),
        (1.0, "m"),
        (1000.0, "km"),
        (0.0254, "in"),
        (0.3048, "ft"),
        (0.9144, "yd"),
        (1609.344, "mi"),
        (1e-6, "um"),
    ];
    for (value, name) in NAMES {
        if (metres_per_unit / value - 1.0).abs() < 1e-9 {
            return name.to_string();
        }
    }
    format!("{metres_per_unit} m")
}

/// Rotation taking `from`-up coordinates to `to`-up coordinates.
/// Z up → Y up is `(x, y, z) -> (x, z, -y)`.
pub fn axis_matrix(from: UpAxis, to: UpAxis) -> [f64; 16] {
    match (from, to) {
        (UpAxis::Z, UpAxis::Y) => [
            1.0, 0.0, 0.0, 0.0, // x column
            0.0, 0.0, -1.0, 0.0, // y column
            0.0, 1.0, 0.0, 0.0, // z column
            0.0, 0.0, 0.0, 1.0,
        ],
        (UpAxis::Y, UpAxis::Z) => [
            1.0, 0.0, 0.0, 0.0, //
            0.0, 0.0, 1.0, 0.0, //
            0.0, -1.0, 0.0, 0.0, //
            0.0, 0.0, 0.0, 1.0,
        ],
        _ => IDENTITY,
    }
}

fn transpose3(m: &[f64; 16]) -> [f64; 16] {
    let mut out = IDENTITY;
    for col in 0..3 {
        for row in 0..3 {
            out[col * 4 + row] = m[row * 4 + col];
        }
    }
    out
}

pub(crate) fn determinant3(m: &[f64; 16]) -> f64 {
    m[0] * (m[5] * m[10] - m[9] * m[6]) - m[4] * (m[1] * m[10] - m[9] * m[2])
        + m[8] * (m[1] * m[6] - m[5] * m[2])
}

/// Inverse-transpose of the upper 3 × 3, for normals.
pub(crate) fn normal_matrix(m: &[f64; 16]) -> [f64; 16] {
    let det = determinant3(m);
    if !det.is_finite() || det.abs() < 1e-300 {
        return IDENTITY;
    }
    let a = |c: usize, r: usize| m[c * 4 + r];
    // Cofactor matrix equals det * inverse-transpose.
    let mut out = IDENTITY;
    for col in 0..3 {
        for row in 0..3 {
            let (c1, c2) = ((col + 1) % 3, (col + 2) % 3);
            let (r1, r2) = ((row + 1) % 3, (row + 2) % 3);
            out[col * 4 + row] = (a(c1, r1) * a(c2, r2) - a(c2, r1) * a(c1, r2)) / det;
        }
    }
    out
}

pub(crate) fn transform_normal(m: &[f64; 16], n: [f32; 3]) -> [f32; 3] {
    let q = transform_point(m, n[0] as f64, n[1] as f64, n[2] as f64);
    let length = (q.x * q.x + q.y * q.y + q.z * q.z).sqrt();
    if length > 0.0 && length.is_finite() {
        [
            (q.x / length) as f32,
            (q.y / length) as f32,
            (q.z / length) as f32,
        ]
    } else {
        n
    }
}

pub(crate) fn face_normal(a: [f64; 3], b: [f64; 3], c: [f64; 3]) -> [f32; 3] {
    let u = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
    let v = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
    let n = [
        u[1] * v[2] - u[2] * v[1],
        u[2] * v[0] - u[0] * v[2],
        u[0] * v[1] - u[1] * v[0],
    ];
    let length = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
    if length > 0.0 && length.is_finite() {
        [
            (n[0] / length) as f32,
            (n[1] / length) as f32,
            (n[2] / length) as f32,
        ]
    } else {
        [0.0, 0.0, 1.0]
    }
}

/// sRGB channel (0–1) to linear.
pub fn srgb_to_linear(value: f32) -> f32 {
    if value <= 0.04045 {
        value / 12.92
    } else {
        ((value + 0.055) / 1.055).powf(2.4)
    }
}

/// Linear channel (0–1) to sRGB.
pub fn linear_to_srgb(value: f32) -> f32 {
    if value <= 0.003_130_8 {
        value * 12.92
    } else {
        1.055 * value.powf(1.0 / 2.4) - 0.055
    }
}

/// Collects triangle corners into a vertex list, welding corners whose
/// position, normal, and UV indices are the same.
pub(crate) struct CornerWelder {
    map: std::collections::HashMap<(u32, u32, u32), u32>,
    pub positions: Vec<[f64; 3]>,
    pub normals: Vec<[f32; 3]>,
    pub uvs: Vec<[f32; 2]>,
}

impl CornerWelder {
    pub(crate) fn new() -> Self {
        Self {
            map: std::collections::HashMap::new(),
            positions: Vec::new(),
            normals: Vec::new(),
            uvs: Vec::new(),
        }
    }

    /// `normal` and `uv` are `u32::MAX` when absent. Returns `None` when the
    /// position index is out of range.
    pub(crate) fn corner(
        &mut self,
        position: u32,
        normal: u32,
        uv: u32,
        source_positions: &[[f64; 3]],
        source_normals: &[[f32; 3]],
        source_uvs: &[[f32; 2]],
    ) -> Option<u32> {
        let p = *source_positions.get(position as usize)?;
        let key = (position, normal, uv);
        if let Some(&index) = self.map.get(&key) {
            return Some(index);
        }
        let index = self.positions.len() as u32;
        self.positions.push(p);
        self.normals.push(
            source_normals
                .get(normal as usize)
                .copied()
                .unwrap_or([f32::NAN; 3]),
        );
        self.uvs.push(
            source_uvs
                .get(uv as usize)
                .copied()
                .unwrap_or([f32::NAN; 2]),
        );
        self.map.insert(key, index);
        Some(index)
    }

    /// Finish into a mesh; normals / UVs are kept only when every vertex has one.
    pub(crate) fn finish(self, name: String, groups: Vec<TriangleGroup>) -> MeshData {
        let normals = if !self.normals.is_empty() && self.normals.iter().all(|n| n[0].is_finite()) {
            self.normals
        } else {
            Vec::new()
        };
        let uvs = if !self.uvs.is_empty() && self.uvs.iter().all(|u| u[0].is_finite()) {
            self.uvs
        } else {
            Vec::new()
        };
        MeshData {
            name,
            positions: self.positions,
            normals,
            uvs,
            groups,
        }
    }
}

/// A float in a form that always has a `.` or an exponent with a mantissa
/// dot, invariant culture, round-trip exact.
pub(crate) fn fmt_f64(value: f64) -> String {
    if !value.is_finite() {
        return "0.0".to_string();
    }
    let text = format!("{value:?}");
    if text.contains('.') {
        text
    } else if let Some((mantissa, exponent)) = text.split_once('e') {
        format!("{mantissa}.0e{exponent}")
    } else {
        format!("{text}.0")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn z_up_to_y_up_maps_as_the_glb_writer() {
        let m = axis_matrix(UpAxis::Z, UpAxis::Y);
        let p = transform_point(&m, 1.0, 2.0, 3.0);
        assert_eq!((p.x, p.y, p.z), (1.0, 3.0, -2.0));
        let back = axis_matrix(UpAxis::Y, UpAxis::Z);
        let q = transform_point(&back, p.x, p.y, p.z);
        assert_eq!((q.x, q.y, q.z), (1.0, 2.0, 3.0));
    }

    #[test]
    fn converting_keeps_world_positions() {
        let mut scene = Scene::new(0.001, UpAxis::Z);
        scene.meshes.push(MeshData {
            name: "m".into(),
            positions: vec![[0.0, 0.0, 0.0], [1000.0, 0.0, 0.0], [0.0, 0.0, 500.0]],
            normals: Vec::new(),
            uvs: Vec::new(),
            groups: vec![TriangleGroup {
                material: None,
                triangles: vec![[0, 1, 2]],
            }],
        });
        let mut local = IDENTITY;
        local[13] = 2000.0;
        scene.nodes.push(Node {
            name: "n".into(),
            parent: None,
            local,
            mesh: Some(0),
        });
        let before = scene.bounds_mm_zup().unwrap();
        let metres = scene.converted(1.0, UpAxis::Y);
        let after = metres.bounds_mm_zup().unwrap();
        for axis in 0..3 {
            assert!((before.0[axis] - after.0[axis]).abs() < 1e-9);
            assert!((before.1[axis] - after.1[axis]).abs() < 1e-9);
        }
        assert_eq!(before.1, [1000.0, 2000.0, 500.0]);
    }

    #[test]
    fn floats_always_have_a_point() {
        assert_eq!(fmt_f64(1.0), "1.0");
        assert_eq!(fmt_f64(0.25), "0.25");
        assert!(fmt_f64(1e21).contains('.'));
        assert_eq!(fmt_f64(f64::NAN), "0.0");
    }

    #[test]
    fn units_have_short_names() {
        assert_eq!(unit_short_name(0.001), "mm");
        assert_eq!(unit_short_name(0.0254), "in");
        assert_eq!(unit_short_name(1.0), "m");
    }

    #[test]
    fn normal_matrix_of_a_scale_is_its_inverse() {
        let mut m = IDENTITY;
        m[0] = 2.0;
        let n = normal_matrix(&m);
        assert!((n[0] - 0.5).abs() < 1e-12 && (n[5] - 1.0).abs() < 1e-12);
    }
}
