//! STL → scene: one node and one mesh named after the solid; binary facet
//! colours become materials.

use std::path::Path;

use crate::error::Result;
use crate::io::import::stl::StlImporter;

use super::{
    srgb_to_linear, CornerWelder, Material, Node, ReadOptions, Scene, TriangleGroup, UpAxis,
    IDENTITY,
};

pub(super) fn read(bytes: &[u8], path: &Path, options: &ReadOptions) -> Result<Scene> {
    let stl = StlImporter::from_bytes(bytes.to_vec()).parse()?;
    let (unit, unit_source) = options.unit_or_mm();
    let (up, up_source) = options.up_or(UpAxis::Z);
    let mut scene = Scene::new(unit, up);
    scene.unit_source = unit_source;
    scene.up_source = up_source;
    scene.source_unit = super::unit_short_name(unit);
    let name = if stl.name.is_empty() || stl.name == "stl_import" {
        path.file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("stl")
            .to_string()
    } else {
        stl.name.clone()
    };

    let mut welder = CornerWelder::new();
    // Slot 0 is the uncoloured group; colours follow.
    let mut groups: Vec<TriangleGroup> = vec![TriangleGroup::default()];
    let mut colour_slot: Vec<((u8, u8, u8), usize)> = Vec::new();
    let mut positions: Vec<[f64; 3]> = Vec::with_capacity(stl.triangles.len() * 3);
    // Weld on exact positions so a closed STL stays closed.
    let mut keys: std::collections::HashMap<[u64; 3], u32> = std::collections::HashMap::new();
    for triangle in &stl.triangles {
        let mut tri = [0u32; 3];
        for (k, v) in triangle.vertices.iter().enumerate() {
            let key = [v[0].to_bits(), v[1].to_bits(), v[2].to_bits()];
            let index = *keys.entry(key).or_insert_with(|| {
                positions.push(*v);
                (positions.len() - 1) as u32
            });
            tri[k] = welder
                .corner(index, u32::MAX, u32::MAX, &positions, &[], &[])
                .unwrap_or(0);
        }
        let group = match triangle.color {
            None => 0,
            Some(rgb) => match colour_slot.iter().find(|(c, _)| *c == rgb) {
                Some((_, slot)) => *slot,
                None => {
                    let material = scene.materials.len();
                    scene.materials.push(Material::named(
                        &format!("{}_{}_{}_{}", name, rgb.0, rgb.1, rgb.2),
                        [
                            srgb_to_linear(rgb.0 as f32 / 255.0),
                            srgb_to_linear(rgb.1 as f32 / 255.0),
                            srgb_to_linear(rgb.2 as f32 / 255.0),
                            1.0,
                        ],
                    ));
                    groups.push(TriangleGroup {
                        material: Some(material),
                        triangles: Vec::new(),
                    });
                    let slot = groups.len() - 1;
                    colour_slot.push((rgb, slot));
                    slot
                }
            },
        };
        groups[group].triangles.push(tri);
    }
    groups.retain(|g| !g.triangles.is_empty());
    if groups.is_empty() {
        return Ok(scene);
    }
    scene.meshes.push(welder.finish(name.clone(), groups));
    scene.nodes.push(Node {
        name,
        parent: None,
        local: IDENTITY,
        mesh: Some(0),
    });
    Ok(scene)
}
