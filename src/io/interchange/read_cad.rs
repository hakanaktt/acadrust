//! DWG / DXF → scene, through the drawing's GLB export.
//!
//! The drawing is compiled once and written as one GLB per top-level entity
//! ([`export_document_parts`]). Each block insert becomes its own node named
//! after the block; every other entity joins one node per layer, named after
//! the layer. Materials are those of the export (layer and colour, or XDATA
//! names), merged by name and colour. The geometry is in metres with Y up, as
//! the export writes it; [`Scene::source_unit`] is the drawing's unit.

use std::collections::HashMap;
use std::path::Path;

use crate::entities::EntityType;
use crate::error::Result;
use crate::io::export::gltf::{export_document_parts, insunits_metres, GlbOptions};
use crate::{DwgReader, DxfReader};

use super::{
    read_gltf, Format, MeshData, Node, ReadOptions, Scene, TriangleGroup, UnitSource, UpAxis,
    IDENTITY,
};

/// `$INSUNITS` code for a metres-per-unit value, if there is one.
pub fn insunits_code(metres_per_unit: f64) -> Option<i16> {
    (1..=24).find(|&code| {
        insunits_metres(code).map_or(false, |(m, _)| (m / metres_per_unit - 1.0).abs() < 1e-9)
    })
}

pub(super) fn read(path: &Path, format: Format, options: &ReadOptions) -> Result<Scene> {
    let doc = match format {
        Format::Dxf => DxfReader::from_file(path)?.read()?,
        _ => DwgReader::from_file(path)?.read()?,
    };
    let file_code = doc.header.insertion_units;
    let (unit_override, unit_source) = if insunits_metres(file_code).is_some() {
        (None, UnitSource::File)
    } else {
        match options
            .fallback_unit
            .filter(|u| u.is_finite() && *u > 0.0)
            .and_then(insunits_code)
        {
            Some(code) => (Some(code), UnitSource::Option),
            None => (None, UnitSource::Assumed),
        }
    };
    let glb_options = GlbOptions {
        chord_tolerance: options.chord_tolerance,
        unit_override,
        close_gaps: None,
        material_xdata: options.material_xdata.clone(),
    };
    let export = export_document_parts(&doc, &glb_options);

    let mut scene = Scene::new(1.0, UpAxis::Y);
    scene.source_unit = super::unit_short_name(export.metres_per_unit);
    scene.unit_source = unit_source;
    scene.up_source = UnitSource::File;
    if options.fallback_unit.is_some() && unit_source == UnitSource::File {
        scene.warn(
            "unit-option-ignored",
            "The drawing gives its own unit ($INSUNITS); --units is used only for unitless drawings",
        );
    }

    let mut material_slot: HashMap<(String, [u32; 4]), usize> = HashMap::new();
    let mut node_slot: HashMap<String, usize> = HashMap::new();
    for (handle, part) in &export.parts {
        for dropped in &part.report.dropped {
            scene.skip(&dropped.kind, dropped.fills, &dropped.reason);
        }
        let mut sub = match read_gltf::read(&part.glb, None) {
            Ok(sub) => sub,
            Err(error) => {
                scene.warn(
                    "part-unreadable",
                    format!("A part could not be re-read: {error}"),
                );
                continue;
            }
        };
        sub.sanitize();
        let (name, own) = match doc.get_entity(*handle) {
            Some(EntityType::Insert(insert)) => (insert.block_name.clone(), true),
            Some(entity) => (entity.common().layer.clone(), false),
            None => ("part".to_string(), true),
        };
        // Material remap.
        let remap: Vec<usize> = sub
            .materials
            .iter()
            .map(|m| {
                let key = (m.name.clone(), m.base_color.map(f32::to_bits));
                *material_slot.entry(key).or_insert_with(|| {
                    scene.materials.push(m.clone());
                    scene.materials.len() - 1
                })
            })
            .collect();
        // Bake the sub-scene's instances into one mesh.
        let mut merged = MeshData {
            name: name.clone(),
            ..MeshData::default()
        };
        for (_, mesh) in sub.baked() {
            append(&mut merged, &mesh, &remap);
        }
        if merged.triangle_count() == 0 {
            continue;
        }
        let existing = (!own).then(|| node_slot.get(&name).copied()).flatten();
        match existing {
            Some(node) => {
                let mesh = scene.nodes[node].mesh.unwrap();
                let identity: Vec<usize> = (0..scene.materials.len()).collect();
                append(&mut scene.meshes[mesh], &merged, &identity);
            }
            None => {
                scene.meshes.push(merged);
                let index = scene.nodes.len();
                scene.nodes.push(Node {
                    name: name.clone(),
                    parent: None,
                    local: IDENTITY,
                    mesh: Some(scene.meshes.len() - 1),
                });
                if !own {
                    node_slot.insert(name, index);
                }
            }
        }
    }
    for dropped in &export.dropped {
        scene.skip(&dropped.kind, dropped.fills, &dropped.reason);
    }
    let mut skipped: HashMap<(String, String), usize> = HashMap::new();
    let mut order = Vec::new();
    for s in &export.skipped {
        let key = (s.kind.clone(), s.reason.clone());
        if !skipped.contains_key(&key) {
            order.push(key.clone());
        }
        *skipped.entry(key).or_default() += 1;
    }
    for key in order {
        scene.skip(&key.0, skipped[&key], &key.1);
    }
    let fallbacks = export.fallbacks.len();
    scene.skip(
        "fallback",
        fallbacks,
        "drawn as an extents stand-in (strokes only), no faces",
    );
    Ok(scene)
}

/// Append `mesh` to `into`, with material indices passed through `remap`.
/// Normals / UVs survive only when both sides have them.
fn append(into: &mut MeshData, mesh: &MeshData, remap: &[usize]) {
    let base = into.positions.len() as u32;
    let was_empty = into.positions.is_empty();
    let keep_normals = (was_empty || into.normals.len() == into.positions.len())
        && mesh.normals.len() == mesh.positions.len();
    let keep_uvs = (was_empty || into.uvs.len() == into.positions.len())
        && mesh.uvs.len() == mesh.positions.len();
    into.positions.extend_from_slice(&mesh.positions);
    if keep_normals {
        into.normals.extend_from_slice(&mesh.normals);
    } else {
        into.normals.clear();
    }
    if keep_uvs {
        into.uvs.extend_from_slice(&mesh.uvs);
    } else {
        into.uvs.clear();
    }
    for group in &mesh.groups {
        let material = group.material.and_then(|m| remap.get(m).copied());
        let triangles = group
            .triangles
            .iter()
            .map(|t| [t[0] + base, t[1] + base, t[2] + base]);
        match into.groups.iter_mut().find(|g| g.material == material) {
            Some(g) => g.triangles.extend(triangles),
            None => into.groups.push(TriangleGroup {
                material,
                triangles: triangles.collect(),
            }),
        }
    }
}
