//! Several GLBs written by this module, placed under one tree of named nodes.
//!
//! Hardware that moves with a door or a drawer is drawn as separate parts.
//! An assembly puts each part under a group node (a fixed carcass group, a
//! moving door or drawer group), so an application moves the group and the
//! parts follow. Parts keep their own units, origin, and gap repair: their
//! vertices are copied as written, and each part's root `extras` (source
//! unit, bounding box, ...) move to `extras.source` on its node.

use std::collections::HashMap;
use std::fmt;

use serde_json::{json, Map, Value};

use super::{glb_container, CHUNK_BIN, CHUNK_JSON, GLB_MAGIC, GLB_VERSION};

/// One node of an assembly: a group, a part, or both.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct AssemblyNode {
    pub name: String,
    /// Offset from the parent node, in glTF metres and axes; see
    /// [`gltf_translation`](super::gltf_translation).
    pub translation: [f64; 3],
    /// A GLB written by [`export_document`](super::export_document),
    /// [`export_document_by_entity`](super::export_document_by_entity) or
    /// [`scene_to_glb`](super::scene_to_glb). Its meshes become this node's
    /// mesh.
    pub glb: Option<Vec<u8>>,
    /// Written as the node's `extras`. A part's own source description is
    /// added as `extras.source`.
    pub extras: Option<Value>,
    pub children: Vec<AssemblyNode>,
}

/// A part that is not a GLB this module can read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AssemblyError {
    /// Name of the node whose part could not be read.
    pub node: String,
    pub reason: String,
}

impl fmt::Display for AssemblyError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "part of node {:?}: {}", self.node, self.reason)
    }
}

impl std::error::Error for AssemblyError {}

/// Write `root` and its children as one GLB with one scene. Identical
/// materials across parts are written once.
pub fn assemble_glb(root: &AssemblyNode) -> Result<Vec<u8>, AssemblyError> {
    let mut assembly = Assembly::default();
    let root_index = assembly.add(root)?;
    let mut gltf = Map::new();
    gltf.insert(
        "asset".to_string(),
        json!({
            "version": "2.0",
            "generator": concat!("acadrust ", env!("CARGO_PKG_VERSION"), " GLB export"),
        }),
    );
    gltf.insert("scene".to_string(), json!(0));
    gltf.insert("scenes".to_string(), json!([{ "nodes": [root_index] }]));
    gltf.insert("nodes".to_string(), Value::Array(assembly.nodes));
    if !assembly.meshes.is_empty() {
        gltf.insert("meshes".to_string(), Value::Array(assembly.meshes));
        gltf.insert("materials".to_string(), Value::Array(assembly.materials));
        gltf.insert("accessors".to_string(), Value::Array(assembly.accessors));
        gltf.insert("bufferViews".to_string(), Value::Array(assembly.views));
        gltf.insert(
            "buffers".to_string(),
            json!([{ "byteLength": assembly.bin.len() }]),
        );
    }
    Ok(glb_container(&Value::Object(gltf), assembly.bin))
}

#[derive(Default)]
struct Assembly {
    bin: Vec<u8>,
    views: Vec<Value>,
    accessors: Vec<Value>,
    materials: Vec<Value>,
    material_index: HashMap<String, usize>,
    meshes: Vec<Value>,
    nodes: Vec<Value>,
}

impl Assembly {
    fn add(&mut self, node: &AssemblyNode) -> Result<usize, AssemblyError> {
        let index = self.nodes.len();
        self.nodes.push(Value::Null);
        let mut gltf_node = Map::new();
        gltf_node.insert("name".to_string(), json!(node.name));
        if node.translation.iter().any(|value| *value != 0.0) {
            gltf_node.insert("translation".to_string(), json!(node.translation));
        }
        let mut extras = node.extras.clone();
        if let Some(bytes) = &node.glb {
            let fail = |reason: String| AssemblyError {
                node: node.name.clone(),
                reason,
            };
            let (part, bin) = read_glb(bytes).map_err(fail)?;
            if let Some(mesh) = self.add_part(&part, bin).map_err(fail)? {
                self.meshes
                    .push(json!({ "name": node.name, "primitives": mesh }));
                gltf_node.insert("mesh".to_string(), json!(self.meshes.len() - 1));
            }
            let source = part["nodes"][0]["extras"].clone();
            if !source.is_null() {
                let mut object = match extras {
                    Some(Value::Object(object)) => object,
                    Some(other) => Map::from_iter([("value".to_string(), other)]),
                    None => Map::new(),
                };
                object.insert("source".to_string(), source);
                extras = Some(Value::Object(object));
            }
        }
        if let Some(extras) = extras {
            gltf_node.insert("extras".to_string(), extras);
        }
        let mut children = Vec::new();
        for child in &node.children {
            children.push(self.add(child)?);
        }
        if !children.is_empty() {
            gltf_node.insert("children".to_string(), json!(children));
        }
        self.nodes[index] = Value::Object(gltf_node);
        Ok(index)
    }

    /// Copy a part's buffers, accessors, and materials; return the
    /// primitives of all its meshes, renumbered, or `None` without meshes.
    fn add_part(&mut self, part: &Value, bin: &[u8]) -> Result<Option<Vec<Value>>, String> {
        let Some(meshes) = part.get("meshes").and_then(Value::as_array) else {
            return Ok(None);
        };
        let views = array(part, "bufferViews")?;
        let accessors = array(part, "accessors")?;
        let materials = array(part, "materials")?;

        while !self.bin.len().is_multiple_of(4) {
            self.bin.push(0);
        }
        let offset = self.bin.len();
        self.bin.extend_from_slice(bin);
        let view_base = self.views.len();
        for view in views {
            let start = view["byteOffset"].as_u64().unwrap_or(0) as usize;
            let length = view["byteLength"]
                .as_u64()
                .ok_or("buffer view without byteLength")? as usize;
            if view["buffer"].as_u64().unwrap_or(0) != 0 || start + length > bin.len() {
                return Err("buffer view outside the BIN chunk".to_string());
            }
            let mut view = view.clone();
            view["buffer"] = json!(0);
            view["byteOffset"] = json!(offset + start);
            self.views.push(view);
        }
        let accessor_base = self.accessors.len();
        for accessor in accessors {
            let view = accessor["bufferView"]
                .as_u64()
                .ok_or("accessor without bufferView")? as usize;
            if view >= views.len() {
                return Err("accessor refers to a missing buffer view".to_string());
            }
            let mut accessor = accessor.clone();
            accessor["bufferView"] = json!(view_base + view);
            self.accessors.push(accessor);
        }
        let mut material_map = Vec::with_capacity(materials.len());
        for material in materials {
            let key = serde_json::to_string(material).expect("JSON value serializes");
            let index = *self.material_index.entry(key).or_insert_with(|| {
                self.materials.push(material.clone());
                self.materials.len() - 1
            });
            material_map.push(index);
        }

        let accessor = |value: &Value| -> Result<Value, String> {
            let index = value.as_u64().ok_or("accessor index is not a number")? as usize;
            if index >= accessors.len() {
                return Err("primitive refers to a missing accessor".to_string());
            }
            Ok(json!(accessor_base + index))
        };
        let mut primitives = Vec::new();
        for mesh in meshes {
            for primitive in mesh["primitives"]
                .as_array()
                .ok_or("mesh without primitives")?
            {
                let mut primitive = primitive.clone();
                let attributes = primitive["attributes"]
                    .as_object_mut()
                    .ok_or("primitive without attributes")?;
                for value in attributes.values_mut() {
                    *value = accessor(value)?;
                }
                if let Some(indices) = primitive.get("indices").cloned() {
                    primitive["indices"] = accessor(&indices)?;
                }
                if let Some(material) = primitive.get("material").and_then(Value::as_u64) {
                    let mapped = material_map
                        .get(material as usize)
                        .ok_or("primitive refers to a missing material")?;
                    primitive["material"] = json!(mapped);
                }
                primitives.push(primitive);
            }
        }
        Ok(Some(primitives))
    }
}

fn array<'a>(gltf: &'a Value, key: &str) -> Result<&'a Vec<Value>, String> {
    gltf.get(key)
        .and_then(Value::as_array)
        .ok_or_else(|| format!("no {key}"))
}

fn u32_at(bytes: &[u8], offset: usize) -> Option<u32> {
    bytes
        .get(offset..offset + 4)
        .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}

/// The JSON and BIN chunks of a GLB.
fn read_glb(bytes: &[u8]) -> Result<(Value, &[u8]), String> {
    if u32_at(bytes, 0) != Some(GLB_MAGIC) {
        return Err("not a GLB (bad magic)".to_string());
    }
    if u32_at(bytes, 4) != Some(GLB_VERSION) {
        return Err("not a glTF 2.0 GLB".to_string());
    }
    if u32_at(bytes, 8).map(|n| n as usize) != Some(bytes.len()) {
        return Err("declared length does not match".to_string());
    }
    let json_length = u32_at(bytes, 12).ok_or("truncated header")? as usize;
    if u32_at(bytes, 16) != Some(CHUNK_JSON) {
        return Err("first chunk is not JSON".to_string());
    }
    let json_bytes = bytes
        .get(20..20 + json_length)
        .ok_or("JSON chunk runs past the end")?;
    let json: Value =
        serde_json::from_slice(json_bytes).map_err(|error| format!("JSON chunk: {error}"))?;
    let bin_header = 20 + json_length;
    let bin = if bin_header < bytes.len() {
        let length = u32_at(bytes, bin_header).ok_or("truncated BIN header")? as usize;
        if u32_at(bytes, bin_header + 4) != Some(CHUNK_BIN) {
            return Err("second chunk is not BIN".to_string());
        }
        bytes
            .get(bin_header + 8..bin_header + 8 + length)
            .ok_or("BIN chunk runs past the end")?
    } else {
        &[][..]
    };
    Ok((json, bin))
}
