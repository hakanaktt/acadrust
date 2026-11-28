//! Scene → binary STL, in millimetres with Z up. Every mesh instance is
//! written in world space; names, materials, normals, and UVs are lost (the
//! facet normal is recomputed from the corners).

use super::{face_normal, Scene, UpAxis};

pub(super) fn to_binary_stl(source: &Scene) -> Vec<u8> {
    let scene = source.converted(0.001, UpAxis::Z);
    let mut triangles: Vec<[[f64; 3]; 3]> = Vec::new();
    for (_, mesh) in scene.baked() {
        for group in &mesh.groups {
            for t in &group.triangles {
                let corner = |i: u32| mesh.positions[i as usize];
                triangles.push([corner(t[0]), corner(t[1]), corner(t[2])]);
            }
        }
    }
    let mut out = Vec::with_capacity(84 + triangles.len() * 50);
    let mut header = [b' '; 80];
    let label = b"acadrust interchange binary STL, millimetres";
    header[..label.len()].copy_from_slice(label);
    out.extend_from_slice(&header);
    out.extend_from_slice(&(triangles.len() as u32).to_le_bytes());
    for t in triangles {
        let n = face_normal(t[0], t[1], t[2]);
        for v in n {
            out.extend_from_slice(&v.to_le_bytes());
        }
        for corner in t {
            for v in corner {
                let v = if v.is_finite() { v as f32 } else { 0.0 };
                out.extend_from_slice(&v.to_le_bytes());
            }
        }
        out.extend_from_slice(&0u16.to_le_bytes());
    }
    out
}
