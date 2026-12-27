//! Scene → glTF 2.0 (JSON + `.bin`) or GLB, in metres with Y up.
//!
//! Nodes keep their names, hierarchy, and local transforms (as `matrix`);
//! meshes shared by several nodes stay shared. Each mesh has one vertex
//! buffer (`POSITION` with min / max, `NORMAL` and `TEXCOORD_0` when the mesh
//! has them) and one indexed triangle primitive (`UNSIGNED_INT`) per
//! material group. Materials are PBR metallic-roughness factors, with
//! `alphaMode: BLEND` below full opacity, `doubleSided`, and `extras`.

use serde_json::{json, Map, Value};

use super::{Scene, UpAxis, IDENTITY};

const ARRAY_BUFFER: u32 = 34962;
const ELEMENT_ARRAY_BUFFER: u32 = 34963;

/// The scene as GLB bytes.
pub fn to_glb(scene: &Scene) -> Vec<u8> {
    let (root, mut bin) = build(scene, None);
    let mut json = serde_json::to_vec(&root).unwrap_or_default();
    while json.len() % 4 != 0 {
        json.push(b' ');
    }
    while bin.len() % 4 != 0 {
        bin.push(0);
    }
    let has_bin = !bin.is_empty();
    let total = 12 + 8 + json.len() + if has_bin { 8 + bin.len() } else { 0 };
    let mut out = Vec::with_capacity(total);
    out.extend_from_slice(&0x4654_6C67u32.to_le_bytes());
    out.extend_from_slice(&2u32.to_le_bytes());
    out.extend_from_slice(&(total as u32).to_le_bytes());
    out.extend_from_slice(&(json.len() as u32).to_le_bytes());
    out.extend_from_slice(&0x4E4F_534Au32.to_le_bytes());
    out.extend_from_slice(&json);
    if has_bin {
        out.extend_from_slice(&(bin.len() as u32).to_le_bytes());
        out.extend_from_slice(&0x004E_4942u32.to_le_bytes());
        out.extend_from_slice(&bin);
    }
    out
}

/// The scene as glTF JSON text and the bytes of its buffer, which the JSON
/// refers to as `bin_uri`.
pub fn to_gltf(scene: &Scene, bin_uri: &str) -> (String, Vec<u8>) {
    let (root, bin) = build(scene, Some(bin_uri));
    (serde_json::to_string_pretty(&root).unwrap_or_default(), bin)
}

struct Bin {
    data: Vec<u8>,
    views: Vec<Value>,
    accessors: Vec<Value>,
}

impl Bin {
    fn align(&mut self) {
        while !self.data.len().is_multiple_of(4) {
            self.data.push(0);
        }
    }

    fn view(&mut self, bytes: &[u8], target: u32) -> usize {
        self.align();
        let offset = self.data.len();
        self.data.extend_from_slice(bytes);
        self.views.push(json!({
            "buffer": 0,
            "byteOffset": offset,
            "byteLength": bytes.len(),
            "target": target,
        }));
        self.views.len() - 1
    }

    fn floats(&mut self, values: &[f32], components: usize, kind: &str, bounds: bool) -> usize {
        let mut bytes = Vec::with_capacity(values.len() * 4);
        for v in values {
            bytes.extend_from_slice(&v.to_le_bytes());
        }
        let view = self.view(&bytes, ARRAY_BUFFER);
        let mut accessor = json!({
            "bufferView": view,
            "componentType": 5126,
            "count": values.len() / components,
            "type": kind,
        });
        if bounds {
            let mut min = vec![f32::INFINITY; components];
            let mut max = vec![f32::NEG_INFINITY; components];
            for chunk in values.chunks_exact(components) {
                for c in 0..components {
                    min[c] = min[c].min(chunk[c]);
                    max[c] = max[c].max(chunk[c]);
                }
            }
            accessor["min"] = json!(min);
            accessor["max"] = json!(max);
        }
        self.accessors.push(accessor);
        self.accessors.len() - 1
    }

    fn indices(&mut self, triangles: &[[u32; 3]]) -> usize {
        let mut bytes = Vec::with_capacity(triangles.len() * 12);
        for t in triangles {
            for i in t {
                bytes.extend_from_slice(&i.to_le_bytes());
            }
        }
        let view = self.view(&bytes, ELEMENT_ARRAY_BUFFER);
        self.accessors.push(json!({
            "bufferView": view,
            "componentType": 5125,
            "count": triangles.len() * 3,
            "type": "SCALAR",
        }));
        self.accessors.len() - 1
    }
}

fn finite(v: f64) -> f32 {
    if v.is_finite() {
        v as f32
    } else {
        0.0
    }
}

#[expect(
    clippy::float_cmp_const,
    reason = "only an exact identity matrix may be left out"
)]
fn build(source: &Scene, bin_uri: Option<&str>) -> (Value, Vec<u8>) {
    let scene = source.converted(1.0, UpAxis::Y);
    let mut bin = Bin {
        data: Vec::new(),
        views: Vec::new(),
        accessors: Vec::new(),
    };

    let materials: Vec<Value> = scene
        .materials
        .iter()
        .map(|m| {
            let mut material = json!({
                "name": m.name,
                "pbrMetallicRoughness": {
                    "baseColorFactor": m.base_color.iter().map(|c| c.clamp(0.0, 1.0)).collect::<Vec<_>>(),
                    "metallicFactor": m.metallic.clamp(0.0, 1.0),
                    "roughnessFactor": m.roughness.clamp(0.0, 1.0),
                },
            });
            if m.base_color[3] < 1.0 {
                material["alphaMode"] = json!("BLEND");
            }
            if m.double_sided {
                material["doubleSided"] = json!(true);
            }
            if let Some(extras) = &m.extras {
                material["extras"] = extras.clone();
            }
            material
        })
        .collect();

    let mut meshes = Vec::new();
    let mut mesh_slot = vec![None; scene.meshes.len()];
    for (index, mesh) in scene.meshes.iter().enumerate() {
        if mesh.triangle_count() == 0 || mesh.positions.is_empty() {
            continue;
        }
        let positions: Vec<f32> = mesh
            .positions
            .iter()
            .flat_map(|p| [finite(p[0]), finite(p[1]), finite(p[2])])
            .collect();
        let position = bin.floats(&positions, 3, "VEC3", true);
        let normal = (mesh.normals.len() == mesh.positions.len()).then(|| {
            let values: Vec<f32> = mesh.normals.iter().flatten().copied().collect();
            bin.floats(&values, 3, "VEC3", false)
        });
        let uv = (mesh.uvs.len() == mesh.positions.len()).then(|| {
            let values: Vec<f32> = mesh.uvs.iter().flat_map(|[u, v]| [*u, 1.0 - *v]).collect();
            bin.floats(&values, 2, "VEC2", false)
        });
        let mut primitives = Vec::new();
        for group in &mesh.groups {
            if group.triangles.is_empty() {
                continue;
            }
            let indices = bin.indices(&group.triangles);
            let mut attributes = Map::new();
            attributes.insert("POSITION".into(), json!(position));
            if let Some(n) = normal {
                attributes.insert("NORMAL".into(), json!(n));
            }
            if let Some(t) = uv {
                attributes.insert("TEXCOORD_0".into(), json!(t));
            }
            let mut primitive = json!({
                "attributes": attributes,
                "indices": indices,
                "mode": 4,
            });
            if let Some(m) = group.material.filter(|&m| m < materials.len()) {
                primitive["material"] = json!(m);
            }
            primitives.push(primitive);
        }
        mesh_slot[index] = Some(meshes.len());
        meshes.push(json!({ "name": mesh.name, "primitives": primitives }));
    }

    let mut nodes: Vec<Value> = scene
        .nodes
        .iter()
        .map(|n| {
            let mut node = json!({ "name": n.name });
            if n.local != IDENTITY {
                node["matrix"] = json!(n
                    .local
                    .iter()
                    .map(|v| if v.is_finite() { *v } else { 0.0 })
                    .collect::<Vec<_>>());
            }
            if let Some(m) = n.mesh.and_then(|m| mesh_slot.get(m).copied().flatten()) {
                node["mesh"] = json!(m);
            }
            node
        })
        .collect();
    let mut roots = Vec::new();
    for (index, node) in scene.nodes.iter().enumerate() {
        match node.parent.filter(|&p| p < nodes.len() && p != index) {
            Some(parent) => {
                let children = nodes[parent]
                    .as_object_mut()
                    .unwrap()
                    .entry("children")
                    .or_insert_with(|| json!([]));
                children.as_array_mut().unwrap().push(json!(index));
            }
            None => roots.push(index),
        }
    }

    bin.align();
    let mut buffer = json!({ "byteLength": bin.data.len() });
    if let Some(uri) = bin_uri {
        buffer["uri"] = json!(uri);
    }
    let mut root = json!({
        "asset": {
            "version": "2.0",
            "generator": concat!("acadrust ", env!("CARGO_PKG_VERSION"), " interchange"),
            "extras": {
                "sourceUnit": source.source_unit,
                "unitSource": source.unit_source.as_str(),
                "triangles": source.triangle_count(),
            },
        },
        "scene": 0,
        "scenes": [ {} ],
    });
    // The schema wants non-empty arrays.
    if !roots.is_empty() {
        root["scenes"][0]["nodes"] = json!(roots);
    }
    if !nodes.is_empty() {
        root["nodes"] = json!(nodes);
    }
    if let Some((min, max)) = source.bounds_mm_zup() {
        root["asset"]["extras"]["bboxMm"] = json!({ "min": min, "max": max });
    }
    if !meshes.is_empty() {
        root["meshes"] = json!(meshes);
    }
    if !materials.is_empty() {
        root["materials"] = json!(materials);
    }
    if !bin.accessors.is_empty() {
        root["accessors"] = json!(bin.accessors);
        root["bufferViews"] = json!(bin.views);
        root["buffers"] = json!([buffer]);
    }
    (root, bin.data)
}
