//! Wavefront OBJ (+MTL) → scene.
//!
//! `o` starts an object and `g` a group inside it; every (object, group)
//! with faces becomes a node named after the group (or the object), under
//! the object's node when both are given. `usemtl` switches the material
//! group within that node's mesh. `v`, `vt`, `vn` are kept; polygons are fan
//! triangulated. MTL: `Kd` (read as linear), `d` / `Tr`, `Pm`, `Pr`, `Ns`.

use std::collections::HashMap;
use std::path::Path;

use crate::error::Result;
use crate::io::import::{read_path_bytes, resolve_relative};

use super::{CornerWelder, Material, Node, ReadOptions, Scene, TriangleGroup, UpAxis, IDENTITY};

pub(super) fn read_file(path: &Path, options: &ReadOptions) -> Result<Scene> {
    let bytes = read_path_bytes(path)?;
    let text = String::from_utf8_lossy(&bytes);
    let base = path.parent();
    read_text(&text, base, options)
}

struct Part {
    object: Option<String>,
    group: Option<String>,
    welder: CornerWelder,
    groups: Vec<TriangleGroup>,
    current: usize,
}

pub(super) fn read_text(text: &str, base: Option<&Path>, options: &ReadOptions) -> Result<Scene> {
    let (unit, unit_source) = options.unit_or_mm();
    let (up, up_source) = options.up_or(UpAxis::Z);
    let mut scene = Scene::new(unit, up);
    scene.unit_source = unit_source;
    scene.up_source = up_source;

    let mut positions: Vec<[f64; 3]> = Vec::new();
    let mut normals: Vec<[f32; 3]> = Vec::new();
    let mut uvs: Vec<[f32; 2]> = Vec::new();
    let mut parts: Vec<Part> = Vec::new();
    let mut object: Option<String> = None;
    let mut group: Option<String> = None;
    let mut material: Option<String> = None;
    let mut material_index: HashMap<String, usize> = HashMap::new();
    let mut mtl_files: Vec<String> = Vec::new();
    let mut skipped_lines = 0usize;
    let mut skipped_points = 0usize;

    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let mut words = line.split_whitespace();
        let Some(keyword) = words.next() else {
            continue;
        };
        #[expect(clippy::string_slice, reason = "`keyword` is the first word of `line`")]
        let rest = || line[keyword.len()..].trim().to_string();
        match keyword {
            "v" => {
                let v: Vec<f64> = words.filter_map(|w| w.parse().ok()).collect();
                if v.len() >= 3 {
                    positions.push([v[0], v[1], v[2]]);
                } else {
                    positions.push([f64::NAN; 3]);
                }
            }
            "vn" => {
                let v: Vec<f32> = words.filter_map(|w| w.parse().ok()).collect();
                normals.push(if v.len() >= 3 {
                    [v[0], v[1], v[2]]
                } else {
                    [0.0, 0.0, 1.0]
                });
            }
            "vt" => {
                let v: Vec<f32> = words.filter_map(|w| w.parse().ok()).collect();
                uvs.push(if v.len() >= 2 {
                    [v[0], v[1]]
                } else if v.len() == 1 {
                    [v[0], 0.0]
                } else {
                    [0.0, 0.0]
                });
            }
            "o" => {
                let name = rest();
                object = (!name.is_empty()).then_some(name);
                group = None;
            }
            "g" => {
                let name = rest();
                group = (!name.is_empty() && name != "default").then_some(name);
            }
            "usemtl" => {
                let name = rest();
                material = (!name.is_empty()).then_some(name);
            }
            "mtllib" => {
                let name = rest();
                if !name.is_empty() {
                    mtl_files.push(name);
                }
            }
            "l" => skipped_lines += 1,
            "p" => skipped_points += 1,
            "f" => {
                let corners: Vec<(u32, u32, u32)> = words
                    .filter_map(|w| {
                        let mut fields = w.split('/');
                        let p = resolve(fields.next()?, positions.len())?;
                        let t = fields
                            .next()
                            .and_then(|f| resolve(f, uvs.len()))
                            .unwrap_or(u32::MAX);
                        let n = fields
                            .next()
                            .and_then(|f| resolve(f, normals.len()))
                            .unwrap_or(u32::MAX);
                        Some((p, n, t))
                    })
                    .collect();
                if corners.len() < 3 {
                    continue;
                }
                let need_new = parts
                    .last()
                    .map_or(true, |p| p.object != object || p.group != group);
                if need_new {
                    parts.push(Part {
                        object: object.clone(),
                        group: group.clone(),
                        welder: CornerWelder::new(),
                        groups: Vec::new(),
                        current: usize::MAX,
                    });
                }
                let part = parts.last_mut().unwrap();
                let material_slot = match &material {
                    None => None,
                    Some(name) => Some(*material_index.entry(name.clone()).or_insert_with(|| {
                        scene
                            .materials
                            .push(Material::named(name, [0.8, 0.8, 0.8, 1.0]));
                        scene.materials.len() - 1
                    })),
                };
                if part.current == usize::MAX || part.groups[part.current].material != material_slot
                {
                    part.current =
                        match part.groups.iter().position(|g| g.material == material_slot) {
                            Some(i) => i,
                            None => {
                                part.groups.push(TriangleGroup {
                                    material: material_slot,
                                    triangles: Vec::new(),
                                });
                                part.groups.len() - 1
                            }
                        };
                }
                let indices: Vec<Option<u32>> = corners
                    .iter()
                    .map(|&(p, n, t)| part.welder.corner(p, n, t, &positions, &normals, &uvs))
                    .collect();
                for i in 1..indices.len() - 1 {
                    if let (Some(a), Some(b), Some(c)) = (indices[0], indices[i], indices[i + 1]) {
                        part.groups[part.current].triangles.push([a, b, c]);
                    }
                }
            }
            _ => {}
        }
    }
    scene.skip("line", skipped_lines, "OBJ line elements have no faces");
    scene.skip("point", skipped_points, "OBJ point elements have no faces");

    if let Some(base) = base {
        for file in &mtl_files {
            match resolve_relative(base, file).and_then(|p| read_path_bytes(&p)) {
                Ok(bytes) => apply_mtl(&String::from_utf8_lossy(&bytes), &mut scene.materials),
                Err(_) => scene.warn(
                    "material-library-missing",
                    format!("Material library '{file}' could not be read"),
                ),
            }
        }
    } else if !mtl_files.is_empty() {
        scene.warn(
            "material-library-missing",
            "Material libraries cannot be resolved without a file directory",
        );
    }

    let mut object_nodes: HashMap<String, usize> = HashMap::new();
    for part in parts {
        if part.groups.iter().all(|g| g.triangles.is_empty()) {
            continue;
        }
        let name = part
            .group
            .clone()
            .or_else(|| part.object.clone())
            .unwrap_or_else(|| "obj".to_string());
        let parent = match (&part.object, &part.group) {
            (Some(object), Some(group)) if object != group => {
                Some(*object_nodes.entry(object.clone()).or_insert_with(|| {
                    scene.nodes.push(Node {
                        name: object.clone(),
                        parent: None,
                        local: IDENTITY,
                        mesh: None,
                    });
                    scene.nodes.len() - 1
                }))
            }
            _ => None,
        };
        let groups: Vec<TriangleGroup> = part
            .groups
            .into_iter()
            .filter(|g| !g.triangles.is_empty())
            .collect();
        let mesh = part.welder.finish(name.clone(), groups);
        scene.meshes.push(mesh);
        let node_index = scene.nodes.len();
        if parent.is_none() {
            if let Some(object) = &part.object {
                if part.group.is_none() || part.group.as_ref() == Some(object) {
                    // An object with its own faces: later groups of the same
                    // object hang under this node.
                    object_nodes.entry(object.clone()).or_insert(node_index);
                }
            }
        }
        scene.nodes.push(Node {
            name,
            parent,
            local: IDENTITY,
            mesh: Some(scene.meshes.len() - 1),
        });
    }
    Ok(scene)
}

/// 1-based or negative (relative) OBJ index to 0-based.
fn resolve(field: &str, count: usize) -> Option<u32> {
    if field.is_empty() {
        return None;
    }
    let index: i64 = field.parse().ok()?;
    let zero_based = if index > 0 {
        index - 1
    } else if index < 0 {
        count as i64 + index
    } else {
        return None;
    };
    (zero_based >= 0 && (zero_based as usize) < count).then_some(zero_based as u32)
}

fn apply_mtl(text: &str, materials: &mut [Material]) {
    let mut current: Option<usize> = None;
    for line in text.lines() {
        let line = line.trim();
        let mut words = line.split_whitespace();
        let Some(keyword) = words.next() else {
            continue;
        };
        let values: Vec<f32> = words.clone().filter_map(|w| w.parse().ok()).collect();
        match keyword {
            "newmtl" => {
                #[expect(clippy::string_slice, reason = "`keyword` is the first word of `line`")]
                let name = line[keyword.len()..].trim();
                current = materials.iter().position(|m| m.name == name);
            }
            "Kd" if values.len() >= 3 => {
                if let Some(m) = current.map(|i| &mut materials[i]) {
                    m.base_color[0] = values[0];
                    m.base_color[1] = values[1];
                    m.base_color[2] = values[2];
                }
            }
            "d" if !values.is_empty() => {
                if let Some(m) = current.map(|i| &mut materials[i]) {
                    m.base_color[3] = values[0].clamp(0.0, 1.0);
                }
            }
            "Tr" if !values.is_empty() => {
                if let Some(m) = current.map(|i| &mut materials[i]) {
                    m.base_color[3] = (1.0 - values[0]).clamp(0.0, 1.0);
                }
            }
            "Pm" if !values.is_empty() => {
                if let Some(m) = current.map(|i| &mut materials[i]) {
                    m.metallic = values[0].clamp(0.0, 1.0);
                }
            }
            "Pr" if !values.is_empty() => {
                if let Some(m) = current.map(|i| &mut materials[i]) {
                    m.roughness = values[0].clamp(0.0, 1.0);
                }
            }
            _ => {}
        }
    }
}
