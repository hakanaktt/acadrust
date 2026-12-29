//! Scene → [`CadDocument`]: one `Mesh` entity per mesh instance and material
//! group, on a layer per material (or per node when the group has none),
//! in the scene's unit with Z up. `$INSUNITS` is set when the unit has a code.

use crate::document::CadDocument;
use crate::entities::EntityType;
use crate::error::Result;
use crate::io::import::color_mapping::{color_from_unit_rgb, create_material_layer};
use crate::io::import::mesh::TriangleAssembler;
use crate::io::import::ImportConfig;
use crate::types::Vector3;

use super::{linear_to_srgb, Scene, UpAxis};

/// Build a document from a scene, as the format importers do.
pub fn scene_to_document(scene: &Scene, config: &ImportConfig) -> Result<CadDocument> {
    let scene = scene.converted(scene.metres_per_unit, UpAxis::Z);
    let mut doc = CadDocument::new();
    for code in [4i16, 5, 6, 1, 2, 14, 7, 10] {
        let metres = match code {
            1 => 0.0254,
            2 => 0.3048,
            4 => 0.001,
            5 => 0.01,
            6 => 1.0,
            7 => 1000.0,
            10 => 0.9144,
            _ => 0.1,
        };
        if (scene.metres_per_unit / metres - 1.0).abs() < 1e-9 {
            doc.header.insertion_units = code;
        }
    }
    let scale = config.scale_factor;
    for (name, mesh) in scene.baked() {
        for group in &mesh.groups {
            let (label, color) = match group.material.and_then(|m| scene.materials.get(m)) {
                Some(m) => (
                    m.name.clone(),
                    color_from_unit_rgb(
                        linear_to_srgb(m.base_color[0]),
                        linear_to_srgb(m.base_color[1]),
                        linear_to_srgb(m.base_color[2]),
                    ),
                ),
                None => (name.clone(), config.default_color),
            };
            let mut assembler = TriangleAssembler::with_triangle_capacity(
                config.merge_vertices,
                config.merge_tolerance,
                group.triangles.len(),
            );
            let point = |i: u32| {
                let p = mesh.positions[i as usize];
                Vector3::new(p[0] * scale, p[1] * scale, p[2] * scale)
            };
            for t in &group.triangles {
                assembler.push_triangle(point(t[0]), point(t[1]), point(t[2]));
            }
            let mut entity = assembler.finish();
            if entity.faces.is_empty() {
                continue;
            }
            entity.common.layer =
                create_material_layer(&mut doc, &config.layer_prefix, &label, color);
            entity.common.color = color;
            doc.add_entity(EntityType::Mesh(Box::new(entity)))?;
        }
    }
    Ok(doc)
}
