//! Scene → Wavefront OBJ + MTL, in millimetres with Z up.
//!
//! OBJ has no hierarchy or transforms: every mesh instance is written in
//! world space as its own `o <node name>`. `vt` / `vn` are written when the
//! mesh has them, `usemtl` per material group. The MTL has `Kd` (linear
//! base colour), `d` (opacity), and the common PBR extension `Pm` / `Pr`.

use std::collections::HashSet;
use std::fmt::Write;

use super::{fmt_f64, Scene, UpAxis};

/// OBJ text and MTL text; the OBJ refers to the MTL as `mtl_name`.
#[expect(clippy::let_underscore_must_use, reason = "writing to a `String` cannot fail")]
pub(super) fn to_obj(source: &Scene, mtl_name: &str) -> (String, String) {
    let scene = source.converted(0.001, UpAxis::Z);
    let names = unique_names(scene.materials.iter().map(|m| m.name.as_str()));
    let mut mtl = String::from("# acadrust interchange\n");
    for (m, name) in scene.materials.iter().zip(&names) {
        let _ = writeln!(mtl, "newmtl {name}");
        let _ = writeln!(
            mtl,
            "Kd {} {} {}",
            fmt_f64(m.base_color[0] as f64),
            fmt_f64(m.base_color[1] as f64),
            fmt_f64(m.base_color[2] as f64)
        );
        let _ = writeln!(mtl, "d {}", fmt_f64(m.base_color[3] as f64));
        let _ = writeln!(mtl, "Pm {}", fmt_f64(m.metallic as f64));
        let _ = writeln!(mtl, "Pr {}", fmt_f64(m.roughness as f64));
        mtl.push('\n');
    }
    let default_name = {
        let mut name = "default".to_string();
        while names.contains(&name) {
            name.push('_');
        }
        name
    };
    let mut uses_default = false;

    let mut obj = String::from("# acadrust interchange, millimetres, Z up\n");
    let _ = writeln!(obj, "mtllib {}", one_line(mtl_name));
    let (mut v_base, mut vt_base, mut vn_base) = (1u64, 1u64, 1u64);
    for (name, mesh) in scene.baked() {
        let _ = writeln!(obj, "o {}", one_line(&name));
        for p in &mesh.positions {
            let _ = writeln!(
                obj,
                "v {} {} {}",
                fmt_f64(p[0]),
                fmt_f64(p[1]),
                fmt_f64(p[2])
            );
        }
        let has_uv = mesh.uvs.len() == mesh.positions.len() && !mesh.uvs.is_empty();
        let has_normal = mesh.normals.len() == mesh.positions.len() && !mesh.normals.is_empty();
        if has_uv {
            for t in &mesh.uvs {
                let _ = writeln!(obj, "vt {} {}", fmt_f64(t[0] as f64), fmt_f64(t[1] as f64));
            }
        }
        if has_normal {
            for n in &mesh.normals {
                let _ = writeln!(
                    obj,
                    "vn {} {} {}",
                    fmt_f64(n[0] as f64),
                    fmt_f64(n[1] as f64),
                    fmt_f64(n[2] as f64)
                );
            }
        }
        for group in &mesh.groups {
            let material = match group.material.and_then(|m| names.get(m)) {
                Some(name) => name.clone(),
                None => {
                    uses_default = true;
                    default_name.clone()
                }
            };
            let _ = writeln!(obj, "usemtl {material}");
            for t in &group.triangles {
                obj.push('f');
                for &i in t {
                    let i = i as u64;
                    let _: std::fmt::Result = match (has_uv, has_normal) {
                        (true, true) => {
                            write!(obj, " {}/{}/{}", v_base + i, vt_base + i, vn_base + i)
                        }
                        (true, false) => write!(obj, " {}/{}", v_base + i, vt_base + i),
                        (false, true) => write!(obj, " {}//{}", v_base + i, vn_base + i),
                        (false, false) => write!(obj, " {}", v_base + i),
                    };
                }
                obj.push('\n');
            }
        }
        v_base += mesh.positions.len() as u64;
        if has_uv {
            vt_base += mesh.uvs.len() as u64;
        }
        if has_normal {
            vn_base += mesh.normals.len() as u64;
        }
    }
    if uses_default {
        let _ = writeln!(mtl, "newmtl {default_name}\nKd 0.8 0.8 0.8\nd 1.0\n");
    }
    (obj, mtl)
}

pub(super) fn one_line(text: &str) -> String {
    let cleaned: String = text
        .chars()
        .map(|c| if c.is_control() { '_' } else { c })
        .collect();
    let cleaned = cleaned.trim().to_string();
    if cleaned.is_empty() {
        "unnamed".to_string()
    } else {
        cleaned
    }
}

/// Names made unique by appending `_2`, `_3` … to later duplicates.
#[expect(
    single_use_lifetimes,
    reason = "an anonymous lifetime inside `impl Trait` is not stable yet"
)]
pub(super) fn unique_names<'a>(names: impl Iterator<Item = &'a str>) -> Vec<String> {
    let mut seen = HashSet::new();
    names
        .map(|name| {
            let base = one_line(name);
            let mut candidate = base.clone();
            let mut n = 2;
            while !seen.insert(candidate.clone()) {
                candidate = format!("{base}_{n}");
                n += 1;
            }
            candidate
        })
        .collect()
}
