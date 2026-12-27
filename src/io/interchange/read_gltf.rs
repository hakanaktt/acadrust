//! glTF 2.0 / GLB → scene (metres, Y up, as the format defines).
//!
//! Kept: the node tree of the default scene (names, TRS or matrix), meshes
//! shared between nodes, triangle / strip / fan primitives with `POSITION`,
//! `NORMAL`, `TEXCOORD_0` (float, or normalized unsigned byte / short), and
//! PBR metallic-roughness factors with `doubleSided`, `alphaMode`, and
//! `extras`. Not kept, but counted: textures, skins, animations, morph
//! targets, cameras, lights, and point / line primitives.

use std::path::Path;

use serde_json::Value;

use crate::error::{DxfError, Result};
use crate::io::import::mesh::matrix_from_trs;
use crate::io::import::{percent_decode, resolve_relative};

use super::{Material, MeshData, Node, Scene, TriangleGroup, UpAxis, IDENTITY};

fn err(message: impl Into<String>) -> DxfError {
    DxfError::ImportError(message.into())
}

pub(super) fn read(bytes: &[u8], base_dir: Option<&Path>) -> Result<Scene> {
    let (json, mut buffers) = if bytes.len() >= 4 && &bytes[0..4] == b"glTF" {
        parse_glb(bytes)?
    } else {
        let text = std::str::from_utf8(bytes).map_err(|e| err(format!("glTF JSON is not UTF-8: {e}")))?;
        let json: Value =
            serde_json::from_str(text).map_err(|e| err(format!("glTF JSON parse error: {e}")))?;
        (json, Vec::new())
    };
    if !json.is_object() {
        return Err(err("glTF root is not an object"));
    }
    // Buffers with a uri (glTF, or extra GLB buffers).
    if let Some(list) = json.get("buffers").and_then(Value::as_array) {
        let glb_bin = std::mem::take(&mut buffers);
        let mut glb_bin = glb_bin.into_iter();
        for (index, buffer) in list.iter().enumerate() {
            match buffer.get("uri").and_then(Value::as_str) {
                Some(uri) => buffers.push(resolve_uri(uri, base_dir)?),
                None if index == 0 => buffers.push(glb_bin.next().unwrap_or_default()),
                None => buffers.push(Vec::new()),
            }
        }
    }

    let mut scene = Scene::new(1.0, UpAxis::Y);
    let reader = Reader {
        json: &json,
        buffers: &buffers,
    };

    // Materials.
    if let Some(list) = json.get("materials").and_then(Value::as_array) {
        let mut textures = 0;
        for (index, m) in list.iter().enumerate() {
            let name = m
                .get("name")
                .and_then(Value::as_str)
                .filter(|s| !s.is_empty())
                .map(str::to_string)
                .unwrap_or_else(|| format!("material_{index}"));
            let pbr = m.get("pbrMetallicRoughness");
            let mut colour = [1.0f32; 4];
            if let Some(f) = pbr
                .and_then(|p| p.get("baseColorFactor"))
                .and_then(Value::as_array)
            {
                for (slot, v) in colour.iter_mut().zip(f) {
                    *slot = v.as_f64().unwrap_or(1.0) as f32;
                }
            }
            let factor = |key: &str| {
                pbr.and_then(|p| p.get(key))
                    .and_then(Value::as_f64)
                    .unwrap_or(1.0) as f32
            };
            for key in ["baseColorTexture", "metallicRoughnessTexture"] {
                if pbr.and_then(|p| p.get(key)).is_some() {
                    textures += 1;
                }
            }
            for key in ["normalTexture", "occlusionTexture", "emissiveTexture"] {
                if m.get(key).is_some() {
                    textures += 1;
                }
            }
            let mut material = Material::named(&name, colour);
            material.metallic = factor("metallicFactor");
            material.roughness = factor("roughnessFactor");
            material.double_sided = m
                .get("doubleSided")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            if !matches!(
                m.get("alphaMode").and_then(Value::as_str),
                Some("BLEND") | Some("MASK")
            ) {
                material.base_color[3] = 1.0;
            }
            material.extras = m.get("extras").cloned();
            scene.materials.push(material);
        }
        if textures > 0 {
            scene.skip(
                "texture",
                textures,
                "textures are not converted; factors are kept",
            );
        }
    }

    // Meshes.
    let mut skipped_primitives = 0usize;
    let mut morph = 0usize;
    if let Some(list) = json.get("meshes").and_then(Value::as_array) {
        for (index, m) in list.iter().enumerate() {
            let name = m
                .get("name")
                .and_then(Value::as_str)
                .filter(|s| !s.is_empty())
                .map(str::to_string)
                .unwrap_or_else(|| format!("mesh_{index}"));
            let mut mesh = MeshData {
                name,
                ..MeshData::default()
            };
            let mut all_normals = true;
            let mut all_uvs = true;
            let mut normals = Vec::new();
            let mut uvs = Vec::new();
            for primitive in m
                .get("primitives")
                .and_then(Value::as_array)
                .map(Vec::as_slice)
                .unwrap_or(&[])
            {
                if primitive.get("targets").is_some() {
                    morph += 1;
                }
                let mode = primitive.get("mode").and_then(Value::as_u64).unwrap_or(4);
                if !(4..=6).contains(&mode) {
                    skipped_primitives += 1;
                    continue;
                }
                let attributes = primitive.get("attributes");
                let Some(position) = attributes
                    .and_then(|a| a.get("POSITION"))
                    .and_then(Value::as_u64)
                else {
                    skipped_primitives += 1;
                    continue;
                };
                let positions = reader.floats(position as usize, 3)?;
                if positions.is_empty() {
                    continue;
                }
                let count = positions.len() / 3;
                let base = mesh.positions.len() as u32;
                for p in positions.as_chunks::<3>().0 {
                    mesh.positions.push([p[0], p[1], p[2]]);
                }
                match attributes
                    .and_then(|a| a.get("NORMAL"))
                    .and_then(Value::as_u64)
                    .map(|i| reader.floats(i as usize, 3))
                    .transpose()?
                {
                    Some(n) if n.len() == count * 3 => normals.extend(
                        n.as_chunks::<3>().0.iter()
                            .map(|n| [n[0] as f32, n[1] as f32, n[2] as f32]),
                    ),
                    _ => {
                        all_normals = false;
                        normals.extend(std::iter::repeat_n([0.0f32; 3], count));
                    }
                }
                match attributes
                    .and_then(|a| a.get("TEXCOORD_0"))
                    .and_then(Value::as_u64)
                    .map(|i| reader.floats(i as usize, 2))
                    .transpose()?
                {
                    Some(t) if t.len() == count * 2 => {
                        uvs.extend(t.as_chunks::<2>().0.iter().map(|t| [t[0] as f32, t[1] as f32]))
                    }
                    _ => {
                        all_uvs = false;
                        uvs.extend(std::iter::repeat_n([0.0f32; 2], count));
                    }
                }
                let indices: Vec<u32> = match primitive.get("indices").and_then(Value::as_u64) {
                    Some(i) => reader.indices(i as usize)?,
                    None => (0..count as u32).collect(),
                };
                let triangles = triangulate(&indices, mode)
                    .into_iter()
                    .filter(|t| t.iter().all(|&i| (i as usize) < count))
                    .map(|t| [t[0] + base, t[1] + base, t[2] + base])
                    .collect();
                let material = primitive
                    .get("material")
                    .and_then(Value::as_u64)
                    .map(|m| m as usize)
                    .filter(|&m| m < scene.materials.len());
                mesh.groups.push(TriangleGroup {
                    material,
                    triangles,
                });
            }
            if all_normals && !mesh.positions.is_empty() {
                mesh.normals = normals;
            }
            if all_uvs && !mesh.positions.is_empty() {
                // glTF's V runs down the image; keep the OBJ / FBX convention.
                mesh.uvs = uvs.into_iter().map(|[u, v]| [u, 1.0 - v]).collect();
            }
            scene.meshes.push(mesh);
        }
    }
    scene.skip(
        "primitive",
        skipped_primitives,
        "point / line primitive or no POSITION",
    );
    scene.skip("morph target", morph, "morph targets are not converted");
    for (key, kind) in [
        ("skins", "skin"),
        ("animations", "animation"),
        ("cameras", "camera"),
    ] {
        let count = json.get(key).and_then(Value::as_array).map_or(0, Vec::len);
        scene.skip(kind, count, &format!("{kind}s are not converted"));
    }

    // Nodes of the default scene, depth first.
    let nodes = json
        .get("nodes")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or(&[]);
    let roots: Vec<usize> = match json.get("scenes").and_then(Value::as_array) {
        Some(scenes) if !scenes.is_empty() => {
            let chosen = json.get("scene").and_then(Value::as_u64).unwrap_or(0) as usize;
            let s = scenes.get(chosen).unwrap_or(&scenes[0]);
            s.get("nodes")
                .and_then(Value::as_array)
                .map(|list| {
                    list.iter()
                        .filter_map(|v| v.as_u64())
                        .map(|v| v as usize)
                        .collect()
                })
                .unwrap_or_default()
        }
        _ => {
            // No scene: every node that is nobody's child.
            let mut child = vec![false; nodes.len()];
            for n in nodes {
                for c in n
                    .get("children")
                    .and_then(Value::as_array)
                    .into_iter()
                    .flatten()
                {
                    if let Some(c) = c.as_u64().and_then(|c| child.get_mut(c as usize)) {
                        *c = true;
                    }
                }
            }
            (0..nodes.len()).filter(|&i| !child[i]).collect()
        }
    };
    let mut visiting = Vec::new();
    for root in roots {
        add_node(&mut scene, nodes, root, None, &mut visiting);
    }
    if nodes.is_empty() {
        // Meshes without nodes: place each once.
        for i in 0..scene.meshes.len() {
            scene.nodes.push(Node {
                name: scene.meshes[i].name.clone(),
                parent: None,
                local: IDENTITY,
                mesh: Some(i),
            });
        }
    }
    Ok(scene)
}

fn add_node(
    scene: &mut Scene,
    nodes: &[Value],
    index: usize,
    parent: Option<usize>,
    visiting: &mut Vec<usize>,
) {
    let Some(node) = nodes.get(index) else {
        return;
    };
    if visiting.contains(&index) || visiting.len() > 256 {
        return;
    }
    visiting.push(index);
    let mesh = node
        .get("mesh")
        .and_then(Value::as_u64)
        .map(|m| m as usize)
        .filter(|&m| m < scene.meshes.len());
    let name = node
        .get("name")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .or_else(|| mesh.map(|m| scene.meshes[m].name.clone()))
        .unwrap_or_else(|| format!("node_{index}"));
    let me = scene.nodes.len();
    scene.nodes.push(Node {
        name,
        parent,
        local: node_matrix(node),
        mesh,
    });
    for child in node
        .get("children")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        if let Some(c) = child.as_u64() {
            add_node(scene, nodes, c as usize, Some(me), visiting);
        }
    }
    visiting.pop();
}

fn node_matrix(node: &Value) -> [f64; 16] {
    let numbers = |key: &str| -> Option<Vec<f64>> {
        node.get(key)
            .and_then(Value::as_array)
            .map(|a| a.iter().map(|v| v.as_f64().unwrap_or(0.0)).collect())
    };
    if let Some(m) = numbers("matrix").filter(|m| m.len() == 16) {
        let mut out = [0.0; 16];
        out.copy_from_slice(&m);
        return out;
    }
    let t = numbers("translation").filter(|v| v.len() == 3);
    let r = numbers("rotation").filter(|v| v.len() == 4);
    let s = numbers("scale").filter(|v| v.len() == 3);
    matrix_from_trs(
        t.map_or([0.0; 3], |v| [v[0], v[1], v[2]]),
        r.map_or([0.0, 0.0, 0.0, 1.0], |v| [v[0], v[1], v[2], v[3]]),
        s.map_or([1.0; 3], |v| [v[0], v[1], v[2]]),
    )
}

fn triangulate(indices: &[u32], mode: u64) -> Vec<[u32; 3]> {
    let mut out = Vec::new();
    match mode {
        4 => out.extend(indices.as_chunks::<3>().0.iter().map(|t| [t[0], t[1], t[2]])),
        5 => {
            for i in 0..indices.len().saturating_sub(2) {
                let (a, b, c) = (indices[i], indices[i + 1], indices[i + 2]);
                out.push(if i % 2 == 0 { [a, b, c] } else { [b, a, c] });
            }
        }
        6 => {
            for i in 1..indices.len().saturating_sub(1) {
                out.push([indices[0], indices[i], indices[i + 1]]);
            }
        }
        _ => {}
    }
    out
}

struct Reader<'a> {
    json: &'a Value,
    buffers: &'a [Vec<u8>],
}

impl Reader<'_> {
    fn accessor(&self, index: usize) -> Result<&Value> {
        self.json
            .get("accessors")
            .and_then(Value::as_array)
            .and_then(|a| a.get(index))
            .ok_or_else(|| err(format!("glTF accessor {index} is missing")))
    }

    /// The bytes an accessor reads from, its element stride, and count.
    fn view(&self, accessor: &Value, element_size: usize) -> Result<Option<(&[u8], usize, usize)>> {
        let count = accessor.get("count").and_then(Value::as_u64).unwrap_or(0) as usize;
        let Some(view_index) = accessor.get("bufferView").and_then(Value::as_u64) else {
            return Ok(None);
        };
        let view = self
            .json
            .get("bufferViews")
            .and_then(Value::as_array)
            .and_then(|v| v.get(view_index as usize))
            .ok_or_else(|| err(format!("glTF bufferView {view_index} is missing")))?;
        let buffer_index = view.get("buffer").and_then(Value::as_u64).unwrap_or(0) as usize;
        let buffer = self
            .buffers
            .get(buffer_index)
            .ok_or_else(|| err(format!("glTF buffer {buffer_index} is missing")))?;
        let view_offset = view.get("byteOffset").and_then(Value::as_u64).unwrap_or(0) as usize;
        let view_length = view.get("byteLength").and_then(Value::as_u64).unwrap_or(0) as usize;
        let stride = view
            .get("byteStride")
            .and_then(Value::as_u64)
            .map(|s| s as usize)
            .filter(|&s| s >= element_size)
            .unwrap_or(element_size);
        let end = view_offset
            .checked_add(view_length)
            .filter(|&e| e <= buffer.len())
            .ok_or_else(|| err("glTF bufferView runs past its buffer"))?;
        let accessor_offset = accessor
            .get("byteOffset")
            .and_then(Value::as_u64)
            .unwrap_or(0) as usize;
        let bytes = &buffer[view_offset..end];
        let needed = if count == 0 {
            0
        } else {
            accessor_offset
                .checked_add(
                    (count - 1)
                        .checked_mul(stride)
                        .ok_or_else(|| err("glTF accessor too large"))?,
                )
                .and_then(|v| v.checked_add(element_size))
                .ok_or_else(|| err("glTF accessor too large"))?
        };
        if needed > bytes.len() {
            return Err(err("glTF accessor runs past its bufferView"));
        }
        Ok(Some((
            &bytes[accessor_offset.min(bytes.len())..],
            stride,
            count,
        )))
    }

    /// `components` floats per element, widened to f64. Accepts float and
    /// normalized unsigned byte / short components.
    fn floats(&self, index: usize, components: usize) -> Result<Vec<f64>> {
        let accessor = self.accessor(index)?;
        if accessor.get("sparse").is_some() {
            return Err(err("sparse glTF accessors are not supported"));
        }
        let component_type = accessor
            .get("componentType")
            .and_then(Value::as_u64)
            .unwrap_or(0);
        let normalized = accessor
            .get("normalized")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let (size, decode): (usize, fn(&[u8]) -> f64) = match (component_type, normalized) {
            (5126, _) => (4, |b| f32::from_le_bytes([b[0], b[1], b[2], b[3]]) as f64),
            (5121, true) => (1, |b| b[0] as f64 / 255.0),
            (5123, true) => (2, |b| u16::from_le_bytes([b[0], b[1]]) as f64 / 65535.0),
            _ => {
                return Err(err(format!(
                    "glTF accessor {index}: unsupported component type {component_type}"
                )))
            }
        };
        let Some((bytes, stride, count)) = self.view(accessor, size * components)? else {
            return Ok(vec![0.0; 0]);
        };
        let mut out = Vec::with_capacity(count * components);
        for i in 0..count {
            for c in 0..components {
                let at = i * stride + c * size;
                out.push(decode(&bytes[at..at + size]));
            }
        }
        Ok(out)
    }

    fn indices(&self, index: usize) -> Result<Vec<u32>> {
        let accessor = self.accessor(index)?;
        let component_type = accessor
            .get("componentType")
            .and_then(Value::as_u64)
            .unwrap_or(0);
        let size = match component_type {
            5121 => 1,
            5123 => 2,
            5125 => 4,
            other => return Err(err(format!("glTF index component type {other}"))),
        };
        let Some((bytes, stride, count)) = self.view(accessor, size)? else {
            return Ok(Vec::new());
        };
        Ok((0..count)
            .map(|i| {
                let b = &bytes[i * stride..];
                match size {
                    1 => b[0] as u32,
                    2 => u16::from_le_bytes([b[0], b[1]]) as u32,
                    _ => u32::from_le_bytes([b[0], b[1], b[2], b[3]]),
                }
            })
            .collect())
    }
}

fn parse_glb(bytes: &[u8]) -> Result<(Value, Vec<Vec<u8>>)> {
    let u32_at = |at: usize| -> Result<u32> {
        bytes
            .get(at..at + 4)
            .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
            .ok_or_else(|| err("truncated GLB container"))
    };
    if u32_at(4)? != 2 {
        return Err(err("only GLB version 2 is supported"));
    }
    let mut at = 12usize;
    let mut json = None;
    let mut bins = Vec::new();
    while at + 8 <= bytes.len() {
        let length = u32_at(at)? as usize;
        let kind = u32_at(at + 4)?;
        let start = at + 8;
        let end = start
            .checked_add(length)
            .filter(|&e| e <= bytes.len())
            .ok_or_else(|| err("GLB chunk runs past the end of the file"))?;
        match kind {
            0x4E4F_534A => {
                let text = std::str::from_utf8(&bytes[start..end])
                    .map_err(|e| err(format!("GLB JSON chunk is not UTF-8: {e}")))?;
                json = Some(
                    serde_json::from_str(text.trim_end_matches(['\0', ' ']))
                        .map_err(|e| err(format!("GLB JSON parse error: {e}")))?,
                );
            }
            0x004E_4942 => bins.push(bytes[start..end].to_vec()),
            _ => {}
        }
        at = end;
    }
    Ok((json.ok_or_else(|| err("GLB has no JSON chunk"))?, bins))
}

fn resolve_uri(uri: &str, base_dir: Option<&Path>) -> Result<Vec<u8>> {
    if let Some(data) = uri.strip_prefix("data:") {
        let (_, payload) = data
            .split_once(',')
            .ok_or_else(|| err("glTF data URI has no payload"))?;
        return crate::io::import::gltf::base64_decode(payload);
    }
    let base = base_dir.ok_or_else(|| err(format!("glTF buffer '{uri}' needs a directory")))?;
    let path = resolve_relative(base, &percent_decode(uri)?)?;
    std::fs::read(&path).map_err(|e| err(format!("Cannot read buffer '{}': {e}", path.display())))
}
