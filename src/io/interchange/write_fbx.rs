//! Scene → ASCII FBX 7.4, in millimetres (`UnitScaleFactor` 0.1) with Z up
//! (`UpAxis` 2).
//!
//! Every node is a `Model` (named as the node, parented as the node) with
//! `Lcl Translation`, `Lcl Rotation` (Euler XYZ), and `Lcl Scaling`
//! decomposed from its local transform; a mesh is a `Geometry` connected to
//! every model that places it. If some transform has shear (no exact TRS),
//! the whole scene is written with world-space geometry and identity models
//! instead. Normals are `ByPolygonVertex` / `Direct`, UVs `ByPolygonVertex`
//! / `IndexToDirect`, materials `ByPolygon` indexing the model's connected
//! materials. Binary FBX is not written.

use std::fmt::Write;

use crate::io::import::mesh::trs_euler_xyz;

use super::{fmt_f64, MeshData, Scene, UpAxis};

fn fbx_string(text: &str) -> String {
    text.chars()
        .map(|c| if c == '"' || c.is_control() { '\'' } else { c })
        .collect()
}

fn floats(values: impl Iterator<Item = f64>) -> String {
    let mut out = String::new();
    for (i, v) in values.enumerate() {
        if i > 0 {
            out.push(',');
        }
        out.push_str(&fmt_f64(v));
    }
    out
}

#[expect(clippy::let_underscore_must_use, reason = "writing to a `String` cannot fail")]
fn ints(values: impl Iterator<Item = i64>) -> String {
    let mut out = String::new();
    for (i, v) in values.enumerate() {
        if i > 0 {
            out.push(',');
        }
        let _ = write!(out, "{v}");
    }
    out
}

/// A transform decomposed by [`decompose`]: translation, Euler XYZ degrees
/// and scale.
type Decomposed = ([f64; 3], [f64; 3], [f64; 3]);

/// `(translation, Euler XYZ degrees, scale)` with `trs_euler_xyz` giving the
/// matrix back, or `None` for shear and non-finite values.
pub(super) fn decompose(m: &[f64; 16]) -> Option<([f64; 3], [f64; 3], [f64; 3])> {
    if m.iter().any(|v| !v.is_finite()) || m[3] != 0.0 || m[7] != 0.0 || m[11] != 0.0 {
        return None;
    }
    let column = |c: usize| [m[c * 4], m[c * 4 + 1], m[c * 4 + 2]];
    let length = |v: [f64; 3]| (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    let mut scale = [length(column(0)), length(column(1)), length(column(2))];
    if scale.iter().any(|s| *s < 1e-12) {
        return None;
    }
    if super::determinant3(m) < 0.0 {
        scale[0] = -scale[0];
    }
    // r[row][col]
    let r = |row: usize, col: usize| m[col * 4 + row] / scale[col];
    let sin_y = (-r(2, 0)).clamp(-1.0, 1.0);
    let y = sin_y.asin();
    let (x, z) = if y.cos().abs() > 1e-9 {
        (r(2, 1).atan2(r(2, 2)), r(1, 0).atan2(r(0, 0)))
    } else {
        (0.0, (-r(0, 1)).atan2(r(1, 1)))
    };
    let translation = [m[12], m[13], m[14]];
    let rotation = [x.to_degrees(), y.to_degrees(), z.to_degrees()];
    let back = trs_euler_xyz(translation, rotation, scale);
    let size = m.iter().take(12).fold(1.0f64, |a, v| a.max(v.abs()));
    let tolerance = 1e-9
        * size
            .max(m[12].abs())
            .max(m[13].abs())
            .max(m[14].abs())
            .max(1.0);
    back.iter()
        .zip(m.iter())
        .all(|(a, b)| (a - b).abs() <= tolerance.max(1e-7 * size))
        .then_some((translation, rotation, scale))
}

#[expect(clippy::let_underscore_must_use, reason = "writing to a `String` cannot fail")]
pub(super) fn to_ascii_fbx(source: &Scene) -> String {
    let scene = source.converted(0.001, UpAxis::Z);
    let decomposed: Vec<Option<Decomposed>> =
        scene.nodes.iter().map(|n| decompose(&n.local)).collect();
    let bake = decomposed.iter().any(Option::is_none);

    // (model node, geometry mesh) pairs and the geometries to write.
    let mut geometries: Vec<MeshData> = Vec::new();
    let mut model_geometry: Vec<Option<usize>> = vec![None; scene.nodes.len()];
    if bake {
        let baked = scene.baked();
        for (instance, (node, _)) in scene.instances().into_iter().enumerate() {
            model_geometry[node] = Some(geometries.len());
            geometries.push(baked[instance].1.clone());
        }
    } else {
        let mut slot = vec![None; scene.meshes.len()];
        for (i, n) in scene.nodes.iter().enumerate() {
            if let Some(m) = n.mesh.filter(|&m| m < scene.meshes.len()) {
                let g = *slot[m].get_or_insert_with(|| {
                    geometries.push(scene.meshes[m].clone());
                    geometries.len() - 1
                });
                model_geometry[i] = Some(g);
            }
        }
    }

    let geometry_id = |g: usize| 1_000_000 + g as i64;
    let model_id = |n: usize| 2_000_000 + n as i64;
    let material_id = |m: usize| 3_000_000 + m as i64;

    let mut out = String::new();
    out.push_str("; FBX 7.4.0 project file\n; acadrust interchange, millimetres, Z up\n\n");
    out.push_str("FBXHeaderExtension:  {\n\tFBXHeaderVersion: 1003\n\tFBXVersion: 7400\n\tCreator: \"acadrust interchange\"\n}\n");
    out.push_str("GlobalSettings:  {\n\tVersion: 1000\n\tProperties70:  {\n");
    for (name, value) in [
        ("UpAxis", "2"),
        ("UpAxisSign", "1"),
        ("FrontAxis", "1"),
        ("FrontAxisSign", "-1"),
        ("CoordAxis", "0"),
        ("CoordAxisSign", "1"),
    ] {
        let _ = writeln!(out, "\t\tP: \"{name}\", \"int\", \"Integer\", \"\",{value}");
    }
    out.push_str("\t\tP: \"UnitScaleFactor\", \"double\", \"Number\", \"\",0.1\n");
    out.push_str("\t\tP: \"OriginalUnitScaleFactor\", \"double\", \"Number\", \"\",0.1\n");
    out.push_str("\t}\n}\n");
    let _ = writeln!(
        out,
        "Definitions:  {{\n\tVersion: 100\n\tCount: {}\n\tObjectType: \"Model\" {{\n\t\tCount: {}\n\t}}\n\tObjectType: \"Geometry\" {{\n\t\tCount: {}\n\t}}\n\tObjectType: \"Material\" {{\n\t\tCount: {}\n\t}}\n}}",
        scene.nodes.len() + geometries.len() + scene.materials.len(),
        scene.nodes.len(),
        geometries.len(),
        scene.materials.len()
    );

    out.push_str("Objects:  {\n");
    // Materials each geometry uses, in order: the model's connection order.
    let mut geometry_materials: Vec<Vec<usize>> = Vec::new();
    for (g, mesh) in geometries.iter().enumerate() {
        let mut used: Vec<usize> = mesh
            .groups
            .iter()
            .filter_map(|grp| grp.material)
            .filter(|&m| m < scene.materials.len())
            .collect();
        used.sort();
        used.dedup();
        geometry_materials.push(used.clone());
        let _ = writeln!(
            out,
            "\tGeometry: {}, \"Geometry::{}\", \"Mesh\" {{",
            geometry_id(g),
            fbx_string(&mesh.name)
        );
        let _ = writeln!(
            out,
            "\t\tVertices: *{} {{\n\t\t\ta: {}\n\t\t}}",
            mesh.positions.len() * 3,
            floats(mesh.positions.iter().flatten().copied())
        );
        let corners: Vec<u32> = mesh
            .groups
            .iter()
            .flat_map(|grp| grp.triangles.iter().flatten().copied())
            .collect();
        let polygon_index =
            corners.iter().enumerate().map(
                |(i, &v)| {
                    if i % 3 == 2 {
                        !(v as i64)
                    } else {
                        v as i64
                    }
                },
            );
        let _ = writeln!(
            out,
            "\t\tPolygonVertexIndex: *{} {{\n\t\t\ta: {}\n\t\t}}\n\t\tGeometryVersion: 124",
            corners.len(),
            ints(polygon_index)
        );
        let mut elements = Vec::new();
        if mesh.normals.len() == mesh.positions.len() && !mesh.normals.is_empty() {
            let values = corners
                .iter()
                .flat_map(|&v| mesh.normals[v as usize])
                .map(|x| x as f64);
            let _ = writeln!(
                out,
                "\t\tLayerElementNormal: 0 {{\n\t\t\tVersion: 101\n\t\t\tName: \"\"\n\t\t\tMappingInformationType: \"ByPolygonVertex\"\n\t\t\tReferenceInformationType: \"Direct\"\n\t\t\tNormals: *{} {{\n\t\t\t\ta: {}\n\t\t\t}}\n\t\t}}",
                corners.len() * 3,
                floats(values)
            );
            elements.push("LayerElementNormal");
        }
        if mesh.uvs.len() == mesh.positions.len() && !mesh.uvs.is_empty() {
            let _ = writeln!(
                out,
                "\t\tLayerElementUV: 0 {{\n\t\t\tVersion: 101\n\t\t\tName: \"UVMap\"\n\t\t\tMappingInformationType: \"ByPolygonVertex\"\n\t\t\tReferenceInformationType: \"IndexToDirect\"\n\t\t\tUV: *{} {{\n\t\t\t\ta: {}\n\t\t\t}}\n\t\t\tUVIndex: *{} {{\n\t\t\t\ta: {}\n\t\t\t}}\n\t\t}}",
                mesh.uvs.len() * 2,
                floats(mesh.uvs.iter().flatten().map(|x| *x as f64)),
                corners.len(),
                ints(corners.iter().map(|&v| v as i64))
            );
            elements.push("LayerElementUV");
        }
        let polygon_material = mesh.groups.iter().flat_map(|grp| {
            let local = grp
                .material
                .and_then(|m| used.iter().position(|&u| u == m))
                .unwrap_or(0) as i64;
            std::iter::repeat_n(local, grp.triangles.len())
        });
        let _ = writeln!(
            out,
            "\t\tLayerElementMaterial: 0 {{\n\t\t\tVersion: 101\n\t\t\tName: \"\"\n\t\t\tMappingInformationType: \"ByPolygon\"\n\t\t\tReferenceInformationType: \"IndexToDirect\"\n\t\t\tMaterials: *{} {{\n\t\t\t\ta: {}\n\t\t\t}}\n\t\t}}",
            corners.len() / 3,
            ints(polygon_material)
        );
        elements.push("LayerElementMaterial");
        out.push_str("\t\tLayer: 0 {\n\t\t\tVersion: 100\n");
        for e in elements {
            let _ = writeln!(
                out,
                "\t\t\tLayerElement:  {{\n\t\t\t\tType: \"{e}\"\n\t\t\t\tTypedIndex: 0\n\t\t\t}}"
            );
        }
        out.push_str("\t\t}\n\t}\n");
    }

    for (i, n) in scene.nodes.iter().enumerate() {
        let (t, r, s) = if bake {
            ([0.0; 3], [0.0; 3], [1.0; 3])
        } else {
            decomposed[i].unwrap_or(([0.0; 3], [0.0; 3], [1.0; 3]))
        };
        let kind = if model_geometry[i].is_some() {
            "Mesh"
        } else {
            "Null"
        };
        let _ = writeln!(
            out,
            "\tModel: {}, \"Model::{}\", \"{kind}\" {{\n\t\tVersion: 232\n\t\tProperties70:  {{",
            model_id(i),
            fbx_string(&n.name)
        );
        for (name, v) in [
            ("Lcl Translation", t),
            ("Lcl Rotation", r),
            ("Lcl Scaling", s),
        ] {
            let _ = writeln!(
                out,
                "\t\t\tP: \"{name}\", \"{name}\", \"\", \"A\",{}",
                floats(v.into_iter())
            );
        }
        out.push_str("\t\t}\n\t\tShading: T\n\t\tCulling: \"CullingOff\"\n\t}\n");
    }

    for (i, m) in scene.materials.iter().enumerate() {
        let _ = writeln!(
            out,
            "\tMaterial: {}, \"Material::{}\", \"\" {{\n\t\tVersion: 102\n\t\tShadingModel: \"phong\"\n\t\tMultiLayer: 0\n\t\tProperties70:  {{",
            material_id(i),
            fbx_string(&m.name)
        );
        let _ = writeln!(
            out,
            "\t\t\tP: \"DiffuseColor\", \"Color\", \"\", \"A\",{}",
            floats(m.base_color[..3].iter().map(|c| *c as f64))
        );
        let _ = writeln!(
            out,
            "\t\t\tP: \"Opacity\", \"double\", \"Number\", \"\",{}",
            fmt_f64(m.base_color[3] as f64)
        );
        out.push_str("\t\t}\n\t}\n");
    }
    out.push_str("}\n");

    out.push_str("Connections:  {\n");
    for (i, n) in scene.nodes.iter().enumerate() {
        let parent = n
            .parent
            .filter(|&p| p < scene.nodes.len() && p != i)
            .map_or(0, model_id);
        let _ = writeln!(out, "\tC: \"OO\",{},{}", model_id(i), parent);
    }
    for (i, g) in model_geometry.iter().enumerate() {
        if let Some(g) = g {
            let _ = writeln!(out, "\tC: \"OO\",{},{}", geometry_id(*g), model_id(i));
            for &m in &geometry_materials[*g] {
                let _ = writeln!(out, "\tC: \"OO\",{},{}", material_id(m), model_id(i));
            }
        }
    }
    out.push_str("}\n");
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::io::interchange::IDENTITY;

    #[test]
    fn decomposes_rotation_scale_translation() {
        let m = trs_euler_xyz([1.0, 2.0, 3.0], [10.0, -20.0, 30.0], [2.0, 3.0, 4.0]);
        let (t, r, s) = decompose(&m).unwrap();
        assert_eq!(t, [1.0, 2.0, 3.0]);
        for (a, b) in r.iter().zip([10.0, -20.0, 30.0]) {
            assert!((a - b).abs() < 1e-9, "{r:?}");
        }
        for (a, b) in s.iter().zip([2.0, 3.0, 4.0]) {
            assert!((a - b).abs() < 1e-9);
        }
    }

    #[test]
    fn shear_does_not_decompose() {
        let mut m = IDENTITY;
        m[4] = 0.5;
        assert!(decompose(&m).is_none());
    }

    #[test]
    fn the_y_up_conversion_of_a_z_up_scene_decomposes() {
        let m = super::super::axis_matrix(UpAxis::Z, UpAxis::Y);
        assert!(decompose(&m).is_some());
    }
}
