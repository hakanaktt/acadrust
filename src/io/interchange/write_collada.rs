//! Scene → COLLADA 1.4.1, in millimetres (`<unit meter="0.001">`) with
//! `Z_UP`.
//!
//! Nodes keep names, hierarchy, and local transforms (`<matrix>`); meshes
//! shared by several nodes are one geometry instanced several times. Each
//! geometry has positions, normals and texture coordinates when present, and
//! one `<triangles>` per material group, bound through `<bind_material>`.
//! Materials are Lambert effects with the base colour as diffuse.

use std::fmt::Write;

use super::{fmt_f64, Scene, UpAxis, IDENTITY};

pub(super) fn xml_escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            _ if c.is_control() && c != '\t' => out.push(' '),
            _ => out.push(c),
        }
    }
    out
}

fn list(values: impl Iterator<Item = f64>) -> String {
    let mut out = String::new();
    for (i, v) in values.enumerate() {
        if i > 0 {
            out.push(' ');
        }
        out.push_str(&fmt_f64(v));
    }
    out
}

#[expect(clippy::let_underscore_must_use, reason = "writing to a `String` cannot fail")]
pub(super) fn to_collada(source: &Scene) -> String {
    let scene = source.converted(0.001, UpAxis::Z);
    let mut out = String::new();
    out.push_str("<?xml version=\"1.0\" encoding=\"utf-8\"?>\n");
    out.push_str(
        "<COLLADA xmlns=\"http://www.collada.org/2005/11/COLLADASchema\" version=\"1.4.1\">\n",
    );
    out.push_str("  <asset>\n    <contributor><authoring_tool>acadrust interchange</authoring_tool></contributor>\n");
    out.push_str("    <created>2000-01-01T00:00:00Z</created>\n    <modified>2000-01-01T00:00:00Z</modified>\n");
    out.push_str("    <unit name=\"millimeter\" meter=\"0.001\"/>\n    <up_axis>Z_UP</up_axis>\n  </asset>\n");

    if !scene.materials.is_empty() {
        out.push_str("  <library_effects>\n");
        for (i, m) in scene.materials.iter().enumerate() {
            let _ = writeln!(
                out,
                "    <effect id=\"effect-{i}\"><profile_COMMON><technique sid=\"common\"><lambert>\
                 <diffuse><color sid=\"diffuse\">{}</color></diffuse>\
                 </lambert></technique></profile_COMMON>{}</effect>",
                list(m.base_color.iter().map(|c| *c as f64)),
                if m.double_sided {
                    "<extra><technique profile=\"GOOGLEEARTH\"><double_sided>1</double_sided></technique></extra>"
                } else {
                    ""
                }
            );
        }
        out.push_str("  </library_effects>\n  <library_materials>\n");
        for (i, m) in scene.materials.iter().enumerate() {
            let _ = writeln!(
                out,
                "    <material id=\"material-{i}\" name=\"{}\"><instance_effect url=\"#effect-{i}\"/></material>",
                xml_escape(&m.name)
            );
        }
        out.push_str("  </library_materials>\n");
    }

    out.push_str("  <library_geometries>\n");
    for (g, mesh) in scene.meshes.iter().enumerate() {
        let id = format!("geometry-{g}");
        let _ = writeln!(
            out,
            "    <geometry id=\"{id}\" name=\"{}\"><mesh>",
            xml_escape(&mesh.name)
        );
        let source = |out: &mut String, suffix: &str, values: Vec<f64>, params: &[&str]| {
            let count = values.len() / params.len().max(1);
            let _ = write!(
                out,
                "      <source id=\"{id}-{suffix}\"><float_array id=\"{id}-{suffix}-array\" count=\"{}\">{}</float_array>\
                 <technique_common><accessor source=\"#{id}-{suffix}-array\" count=\"{count}\" stride=\"{}\">",
                values.len(),
                list(values.into_iter()),
                params.len()
            );
            for p in params {
                let _ = write!(out, "<param name=\"{p}\" type=\"float\"/>");
            }
            out.push_str("</accessor></technique_common></source>\n");
        };
        source(
            &mut out,
            "positions",
            mesh.positions.iter().flatten().copied().collect(),
            &["X", "Y", "Z"],
        );
        let has_normals = !mesh.normals.is_empty() && mesh.normals.len() == mesh.positions.len();
        let has_uvs = !mesh.uvs.is_empty() && mesh.uvs.len() == mesh.positions.len();
        if has_normals {
            source(
                &mut out,
                "normals",
                mesh.normals.iter().flatten().map(|v| *v as f64).collect(),
                &["X", "Y", "Z"],
            );
        }
        if has_uvs {
            source(
                &mut out,
                "uvs",
                mesh.uvs.iter().flatten().map(|v| *v as f64).collect(),
                &["S", "T"],
            );
        }
        let _ = writeln!(
            out,
            "      <vertices id=\"{id}-vertices\"><input semantic=\"POSITION\" source=\"#{id}-positions\"/></vertices>"
        );
        for group in &mesh.groups {
            let material = group
                .material
                .filter(|&m| m < scene.materials.len())
                .map(|m| format!(" material=\"material-{m}\""))
                .unwrap_or_default();
            let _ = write!(
                out,
                "      <triangles{material} count=\"{}\"><input semantic=\"VERTEX\" source=\"#{id}-vertices\" offset=\"0\"/>",
                group.triangles.len()
            );
            if has_normals {
                let _ = write!(
                    out,
                    "<input semantic=\"NORMAL\" source=\"#{id}-normals\" offset=\"0\"/>"
                );
            }
            if has_uvs {
                let _ = write!(
                    out,
                    "<input semantic=\"TEXCOORD\" source=\"#{id}-uvs\" offset=\"0\" set=\"0\"/>"
                );
            }
            out.push_str("<p>");
            for (i, t) in group.triangles.iter().enumerate() {
                if i > 0 {
                    out.push(' ');
                }
                let _ = write!(out, "{} {} {}", t[0], t[1], t[2]);
            }
            out.push_str("</p></triangles>\n");
        }
        out.push_str("    </mesh></geometry>\n");
    }
    out.push_str("  </library_geometries>\n");

    out.push_str("  <library_visual_scenes>\n    <visual_scene id=\"scene\" name=\"scene\">\n");
    let mut children: Vec<Vec<usize>> = vec![Vec::new(); scene.nodes.len()];
    let mut roots = Vec::new();
    for (i, n) in scene.nodes.iter().enumerate() {
        match n.parent {
            Some(p) if p < scene.nodes.len() && p != i => children[p].push(i),
            _ => roots.push(i),
        }
    }
    #[expect(
        clippy::float_cmp_const,
        reason = "only an exact identity matrix may be left out"
    )]
    #[expect(clippy::let_underscore_must_use, reason = "writing to a `String` cannot fail")]
    fn node(out: &mut String, scene: &Scene, children: &[Vec<usize>], i: usize, depth: usize) {
        if depth > 256 {
            return;
        }
        let n = &scene.nodes[i];
        let pad = "  ".repeat(depth + 3);
        let _ = writeln!(
            out,
            "{pad}<node id=\"node-{i}\" name=\"{}\" type=\"NODE\">",
            xml_escape(&n.name)
        );
        if n.local != IDENTITY {
            // COLLADA matrices are row-major.
            let m = &n.local;
            let rows = (0..4).flat_map(|r| (0..4).map(move |c| m[c * 4 + r]));
            let _ = writeln!(
                out,
                "{pad}  <matrix sid=\"transform\">{}</matrix>",
                list(rows)
            );
        }
        if let Some(g) = n.mesh.filter(|&g| g < scene.meshes.len()) {
            let _ = write!(out, "{pad}  <instance_geometry url=\"#geometry-{g}\">");
            let mut used: Vec<usize> = scene.meshes[g]
                .groups
                .iter()
                .filter_map(|grp| grp.material)
                .filter(|&m| m < scene.materials.len())
                .collect();
            used.sort();
            used.dedup();
            if !used.is_empty() {
                out.push_str("<bind_material><technique_common>");
                for m in used {
                    let _ = write!(
                        out,
                        "<instance_material symbol=\"material-{m}\" target=\"#material-{m}\"/>"
                    );
                }
                out.push_str("</technique_common></bind_material>");
            }
            out.push_str("</instance_geometry>\n");
        }
        for &c in &children[i] {
            node(out, scene, children, c, depth + 1);
        }
        let _ = writeln!(out, "{pad}</node>");
    }
    for r in roots {
        node(&mut out, &scene, &children, r, 0);
    }
    out.push_str("    </visual_scene>\n  </library_visual_scenes>\n");
    out.push_str("  <scene><instance_visual_scene url=\"#scene\"/></scene>\n</COLLADA>\n");
    out
}
