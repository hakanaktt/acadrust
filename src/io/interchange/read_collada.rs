//! COLLADA → scene.
//!
//! Each geometry instance becomes a node with its world transform, under
//! group nodes named after its enclosing `<node>` elements (their own
//! transforms are folded into the instance, so the groups are at identity).
//! Each geometry becomes one mesh with a triangle group per bound material.
//! Positions only: normals and texture coordinates are not read. `<unit>` and
//! `<up_axis>` give the unit and up axis (COLLADA's defaults are 1 m, Y up).

use std::collections::HashMap;
use std::io::BufReader;

use crate::error::Result;
use crate::io::import::collada::parser::parse_collada;

use super::{
    Material, MeshData, Node, ReadOptions, Scene, TriangleGroup, UnitSource, UpAxis, IDENTITY,
};

pub(super) fn read(bytes: &[u8], options: &ReadOptions) -> Result<Scene> {
    let parsed = parse_collada(BufReader::new(bytes))?;
    let (unit, unit_source) = match parsed.unit_meter.filter(|m| m.is_finite() && *m > 0.0) {
        Some(m) => (m, UnitSource::File),
        None => match options.fallback_unit.filter(|u| u.is_finite() && *u > 0.0) {
            Some(u) => (u, UnitSource::Option),
            None => (1.0, UnitSource::Assumed),
        },
    };
    let (up, up_source) = match parsed.up_axis.as_deref() {
        Some("Z_UP") => (UpAxis::Z, UnitSource::File),
        Some("Y_UP") => (UpAxis::Y, UnitSource::File),
        Some(_) => (UpAxis::Y, UnitSource::File),
        None => options.up_or(UpAxis::Y),
    };
    let mut scene = Scene::new(unit, up);
    scene.unit_source = unit_source;
    scene.up_source = up_source;
    if parsed.up_axis.as_deref() == Some("X_UP") {
        scene.warn("up-axis-unsupported", "COLLADA X_UP is read as Y up");
    }

    // Materials, in a stable (id) order.
    let mut ids: Vec<&String> = parsed.materials.keys().collect();
    ids.sort();
    let mut material_slot: HashMap<String, usize> = HashMap::new();
    for id in ids {
        let m = &parsed.materials[id];
        material_slot.insert(id.clone(), scene.materials.len());
        let name = if m.name.is_empty() {
            id.clone()
        } else {
            m.name.clone()
        };
        scene.materials.push(Material::named(&name, m.diffuse));
    }

    let geometries: HashMap<&str, usize> = parsed
        .geometries
        .iter()
        .enumerate()
        .map(|(i, g)| (g.id.as_str(), i))
        .collect();
    // One mesh per (geometry, material binding) combination.
    let mut meshes: HashMap<(usize, Vec<(String, String)>), usize> = HashMap::new();
    let mut groups_by_path: HashMap<Vec<String>, usize> = HashMap::new();
    let mut missing = 0usize;
    for instance in &parsed.nodes {
        let id = instance
            .geometry_url
            .strip_prefix('#')
            .unwrap_or(&instance.geometry_url);
        let Some(&geometry_index) = geometries.get(id) else {
            missing += 1;
            continue;
        };
        let geometry = &parsed.geometries[geometry_index];
        let mut bindings: Vec<(String, String)> = instance
            .material_bindings
            .iter()
            .map(|(a, b)| (a.clone(), b.clone()))
            .collect();
        bindings.sort();
        let key = (geometry_index, bindings);
        let mesh_index = match meshes.get(&key) {
            Some(&i) => i,
            None => {
                let mut groups: Vec<TriangleGroup> = Vec::new();
                for primitive in &geometry.triangles {
                    let material = instance
                        .material_bindings
                        .get(&primitive.material_symbol)
                        .or_else(|| {
                            // Unbound symbol that names a material directly.
                            parsed
                                .materials
                                .contains_key(&primitive.material_symbol)
                                .then_some(&primitive.material_symbol)
                        })
                        .and_then(|id| material_slot.get(id.strip_prefix('#').unwrap_or(id)))
                        .copied();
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
                    groups[slot].triangles.extend(
                        primitive
                            .indices
                            .as_chunks::<3>().0.iter()
                            .map(|t| [t[0] as u32, t[1] as u32, t[2] as u32]),
                    );
                }
                scene.meshes.push(MeshData {
                    name: if geometry.name.is_empty() {
                        geometry.id.clone()
                    } else {
                        geometry.name.clone()
                    },
                    positions: geometry.vertices.clone(),
                    normals: Vec::new(),
                    uvs: Vec::new(),
                    groups,
                });
                meshes.insert(key, scene.meshes.len() - 1);
                scene.meshes.len() - 1
            }
        };
        // Group nodes for the ancestors.
        let mut parent = None;
        for depth in 0..instance.ancestors.len() {
            let path = instance.ancestors[..=depth].to_vec();
            let index = *groups_by_path.entry(path).or_insert_with(|| {
                scene.nodes.push(Node {
                    name: instance.ancestors[depth].clone(),
                    parent,
                    local: IDENTITY,
                    mesh: None,
                });
                scene.nodes.len() - 1
            });
            parent = Some(index);
        }
        scene.nodes.push(Node {
            name: if instance.name.is_empty() {
                scene.meshes[mesh_index].name.clone()
            } else {
                instance.name.clone()
            },
            parent,
            local: instance.transform,
            mesh: Some(mesh_index),
        });
    }
    scene.skip(
        "geometry instance",
        missing,
        "references a geometry that is not in the file",
    );
    Ok(scene)
}
