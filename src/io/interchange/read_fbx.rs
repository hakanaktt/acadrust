//! FBX (binary or ASCII) → scene.
//!
//! Every `Model` becomes a node, named as in the file, under its parent
//! model; its local transform is `Lcl Translation`, `Lcl Rotation` (Euler
//! XYZ), and `Lcl Scaling` (pivots and pre / post rotation are not applied).
//! A `Geometry` becomes one mesh, shared by every model it is connected to.
//! Normals (`LayerElementNormal`), UVs (`LayerElementUV`), and per-polygon
//! materials (`LayerElementMaterial`, indexing the model's connected
//! materials in connection order) are kept. `GlobalSettings` gives the unit
//! (`UnitScaleFactor`, centimetres per unit) and up axis (`UpAxis`).
//! Materials keep `DiffuseColor` (read as linear) and `Opacity`.

use std::collections::HashMap;

use crate::error::{DxfError, Result};
use crate::io::import::fbx::{
    extract_material, is_binary_fbx, model_local_matrix, parse_ascii_fbx, parse_binary_fbx,
    FbxNode, FbxProp,
};

use super::{CornerWelder, Material, Node, ReadOptions, Scene, TriangleGroup, UnitSource, UpAxis};

pub(super) fn read(bytes: &[u8], options: &ReadOptions) -> Result<Scene> {
    let nodes = if is_binary_fbx(bytes) {
        parse_binary_fbx(bytes)?
    } else {
        if !bytes.iter().take(4096).any(|b| *b == b':') {
            return Err(DxfError::ImportError(
                "Not an FBX file (neither the binary header nor ASCII nodes)".into(),
            ));
        }
        parse_ascii_fbx(bytes)?
    };
    build(&nodes, options)
}

/// `Name` from `Model::Name` (ASCII) or `Name\0\x01Model` (binary).
fn clean_name(raw: &str) -> String {
    let raw = raw.split("\u{0}\u{1}").next().unwrap_or(raw);
    raw.rsplit("::").next().unwrap_or(raw).trim().to_string()
}

fn properties70<'a>(node: &'a FbxNode, name: &str) -> Option<&'a FbxNode> {
    node.child("Properties70")?
        .children_named("P")
        .into_iter()
        .find(|p| p.prop_str(0) == Some(name))
}

fn build(nodes: &[FbxNode], options: &ReadOptions) -> Result<Scene> {
    // Unit and up axis.
    let settings = nodes.iter().find(|n| n.name == "GlobalSettings");
    let unit_cm = settings
        .and_then(|s| properties70(s, "UnitScaleFactor"))
        .and_then(|p| p.prop_f64(4))
        .filter(|v| v.is_finite() && *v > 0.0);
    let up_axis = settings
        .and_then(|s| properties70(s, "UpAxis"))
        .and_then(|p| p.prop_f64(4));
    let up_sign = settings
        .and_then(|s| properties70(s, "UpAxisSign"))
        .and_then(|p| p.prop_f64(4))
        .unwrap_or(1.0);
    let (unit, unit_source) = match unit_cm {
        Some(cm) => (cm * 0.01, UnitSource::File),
        None => options.unit_or_mm(),
    };
    let (up, up_source) = match up_axis.map(|v| v.round() as i64) {
        Some(1) => (UpAxis::Y, UnitSource::File),
        Some(2) => (UpAxis::Z, UnitSource::File),
        _ => options.up_or(UpAxis::Y),
    };
    let mut scene = Scene::new(unit, up);
    scene.unit_source = unit_source;
    scene.up_source = up_source;
    if up_axis.map(|v| v.round() as i64) == Some(0) {
        scene.warn("up-axis-unsupported", "FBX X-up files are read as Y up");
    }
    if up_sign < 0.0 {
        scene.warn(
            "up-axis-unsupported",
            "FBX negative up axis sign is ignored",
        );
    }

    let Some(objects) = nodes.iter().find(|n| n.name == "Objects") else {
        return Ok(scene);
    };

    // Materials, in file order.
    let mut material_slot: HashMap<i64, usize> = HashMap::new();
    for node in objects.children_named("Material") {
        if let Some(info) = extract_material(node) {
            let opacity = properties70(node, "Opacity")
                .and_then(|p| p.prop_f64(4))
                .unwrap_or(1.0) as f32;
            let mut material = Material::named(
                &clean_name(&info.name),
                [
                    info.diffuse[0],
                    info.diffuse[1],
                    info.diffuse[2],
                    opacity.clamp(0.0, 1.0),
                ],
            );
            if let Some(shininess) = properties70(node, "Shininess").and_then(|p| p.prop_f64(4)) {
                material.roughness = (1.0 - (shininess as f32 / 100.0).sqrt()).clamp(0.0, 1.0);
            }
            material_slot.insert(info.id, scene.materials.len());
            scene.materials.push(material);
        }
    }

    // Models.
    let mut model_slot: HashMap<i64, usize> = HashMap::new();
    for node in objects.children_named("Model") {
        let Some(id) = node.prop_i64(0) else {
            continue;
        };
        let name = clean_name(node.prop_str(1).unwrap_or("Model"));
        model_slot.insert(id, scene.nodes.len());
        scene.nodes.push(Node {
            name: if name.is_empty() {
                "Model".into()
            } else {
                name
            },
            parent: None,
            local: model_local_matrix(node),
            mesh: None,
        });
    }

    // Connections: object → parent.
    let mut geometry_models: HashMap<i64, Vec<usize>> = HashMap::new();
    let mut model_materials: HashMap<usize, Vec<usize>> = HashMap::new();
    let geometry_ids: Vec<i64> = objects
        .children_named("Geometry")
        .iter()
        .filter_map(|g| g.prop_i64(0))
        .collect();
    if let Some(connections) = nodes.iter().find(|n| n.name == "Connections") {
        for c in connections.children_named("C") {
            let (Some(child), Some(parent)) = (c.prop_i64(1), c.prop_i64(2)) else {
                continue;
            };
            if let Some(&parent_node) = model_slot.get(&parent) {
                if let Some(&child_node) = model_slot.get(&child) {
                    if child_node != parent_node {
                        scene.nodes[child_node].parent = Some(parent_node);
                    }
                } else if let Some(&material) = material_slot.get(&child) {
                    model_materials
                        .entry(parent_node)
                        .or_default()
                        .push(material);
                } else if geometry_ids.contains(&child) {
                    geometry_models.entry(child).or_default().push(parent_node);
                }
            }
        }
    }

    // Geometries.
    let mut other_geometry = 0usize;
    for node in objects.children_named("Geometry") {
        let Some(id) = node.prop_i64(0) else {
            continue;
        };
        let subtype = node.prop_str(2).unwrap_or("");
        if !subtype.is_empty() && subtype != "Mesh" {
            other_geometry += 1;
            continue;
        }
        let name = clean_name(node.prop_str(1).unwrap_or("Geometry"));
        let models = geometry_models.get(&id).cloned().unwrap_or_default();
        let materials = models
            .first()
            .and_then(|m| model_materials.get(m))
            .cloned()
            .unwrap_or_default();
        let Some(mesh) = geometry_mesh(node, &name, &materials) else {
            continue;
        };
        let mesh_index = scene.meshes.len();
        scene.meshes.push(mesh);
        if models.is_empty() {
            scene.nodes.push(Node {
                name,
                parent: None,
                local: super::IDENTITY,
                mesh: Some(mesh_index),
            });
        }
        for model in models {
            if scene.nodes[model].mesh.is_none() {
                scene.nodes[model].mesh = Some(mesh_index);
            } else {
                // A second geometry on one model: a child node holds it.
                scene.nodes.push(Node {
                    name: scene.meshes[mesh_index].name.clone(),
                    parent: Some(model),
                    local: super::IDENTITY,
                    mesh: Some(mesh_index),
                });
            }
        }
    }
    scene.skip(
        "geometry",
        other_geometry,
        "FBX geometry that is not a polygon mesh (NURBS, lines, shapes)",
    );
    for (name, kind) in [
        ("AnimationStack", "animation"),
        ("Deformer", "deformer"),
        ("Texture", "texture"),
    ] {
        let count = objects.children_named(name).len();
        scene.skip(kind, count, &format!("FBX {kind}s are not converted"));
    }
    Ok(scene)
}

struct Layer<'a> {
    mapping: String,
    reference: String,
    values: &'a [f64],
    index: Option<&'a [i32]>,
}

fn layer<'a>(geometry: &'a FbxNode, element: &str, values: &str, index: &str) -> Option<Layer<'a>> {
    let node = geometry.child(element)?;
    let text = |name: &str| {
        node.child(name)
            .and_then(|n| n.prop_str(0))
            .unwrap_or("")
            .to_string()
    };
    Some(Layer {
        mapping: text("MappingInformationType"),
        reference: text("ReferenceInformationType"),
        values: node.child(values)?.prop_f64_array(0)?.as_slice(),
        index: node
            .child(index)
            .and_then(|n| n.prop_i32_array(0))
            .map(Vec::as_slice),
    })
}

impl Layer<'_> {
    /// Element index for a corner (`corner` running over all polygon
    /// vertices), its control point, and its polygon.
    fn element(&self, corner: usize, point: usize, polygon: usize) -> u32 {
        let direct = match self.mapping.as_str() {
            "ByPolygonVertex" => corner,
            "ByVertice" | "ByVertex" | "ByControlPoint" => point,
            "ByPolygon" => polygon,
            "AllSame" => 0,
            _ => return u32::MAX,
        };
        if self.reference == "IndexToDirect" || self.reference == "Index" {
            match self.index.and_then(|i| i.get(direct)) {
                Some(&i) if i >= 0 => i as u32,
                _ => u32::MAX,
            }
        } else {
            direct as u32
        }
    }
}

fn geometry_mesh(node: &FbxNode, name: &str, materials: &[usize]) -> Option<super::MeshData> {
    let vertices = node.child("Vertices")?.prop_f64_array(0)?;
    let indices = node.child("PolygonVertexIndex")?.prop_i32_array(0)?;
    let positions: Vec<[f64; 3]> = vertices
        .as_chunks::<3>().0.iter()
        .map(|c| [c[0], c[1], c[2]])
        .collect();
    let normals_layer = layer(node, "LayerElementNormal", "Normals", "NormalsIndex");
    let uv_layer = layer(node, "LayerElementUV", "UV", "UVIndex");
    let normals: Vec<[f32; 3]> = normals_layer
        .as_ref()
        .map(|l| {
            l.values
                .as_chunks::<3>().0.iter()
                .map(|n| [n[0] as f32, n[1] as f32, n[2] as f32])
                .collect()
        })
        .unwrap_or_default();
    let uvs: Vec<[f32; 2]> = uv_layer
        .as_ref()
        .map(|l| {
            l.values
                .as_chunks::<2>().0.iter()
                .map(|t| [t[0] as f32, t[1] as f32])
                .collect()
        })
        .unwrap_or_default();
    let material_layer = node.child("LayerElementMaterial");
    let material_mapping = material_layer
        .and_then(|l| l.child("MappingInformationType"))
        .and_then(|n| n.prop_str(0))
        .unwrap_or("AllSame")
        .to_string();
    let material_indices: Vec<i32> = material_layer
        .and_then(|l| l.child("Materials"))
        .and_then(|n| match n.properties.first() {
            Some(FbxProp::ArrayI32(v)) => Some(v.clone()),
            Some(FbxProp::ArrayF64(v)) => Some(v.iter().map(|x| *x as i32).collect()),
            _ => None,
        })
        .unwrap_or_default();

    let mut welder = CornerWelder::new();
    let mut groups: Vec<TriangleGroup> = Vec::new();
    let mut polygon: Vec<Option<u32>> = Vec::new();
    let mut polygon_index = 0usize;
    for (corner, &raw) in indices.iter().enumerate() {
        let point = if raw < 0 { !raw } else { raw } as usize;
        let n = normals_layer
            .as_ref()
            .map_or(u32::MAX, |l| l.element(corner, point, polygon_index));
        let t = uv_layer
            .as_ref()
            .map_or(u32::MAX, |l| l.element(corner, point, polygon_index));
        polygon.push(welder.corner(point as u32, n, t, &positions, &normals, &uvs));
        if raw < 0 {
            let local = match material_mapping.as_str() {
                "ByPolygon" => material_indices.get(polygon_index).copied(),
                _ => material_indices.first().copied(),
            }
            .unwrap_or(0);
            let material = (local >= 0)
                .then(|| materials.get(local as usize).copied())
                .flatten();
            let slot = match groups.iter().position(|g| g.material == material) {
                Some(i) => i,
                None => {
                    groups.push(TriangleGroup {
                        material,
                        triangles: Vec::new(),
                    });
                    groups.len() - 1
                }
            };
            for i in 1..polygon.len().saturating_sub(1) {
                if let (Some(a), Some(b), Some(c)) = (polygon[0], polygon[i], polygon[i + 1]) {
                    groups[slot].triangles.push([a, b, c]);
                }
            }
            polygon.clear();
            polygon_index += 1;
        }
    }
    groups.retain(|g| !g.triangles.is_empty());
    Some(welder.finish(name.to_string(), groups))
}
