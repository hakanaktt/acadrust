//! Splitting a closed solid mesh into members along axis-aligned planes,
//! with every cut capped so each member is closed again.
#![cfg(feature = "export")]

use acadrust::io::export::gltf::split::{check_mesh, heal_cracks, split_into_members, AxisPlane, MeshPiece};
use acadrust::types::Vector3;
use std::collections::HashSet;

/// Closed mesh of unit voxels: one outward quad on every face between a
/// filled cell and an empty one. Corners are integers, so seams are exact.
fn voxels(cells: &[(i32, i32, i32)]) -> (Vec<Vector3>, Vec<Vector3>) {
    let filled: HashSet<(i32, i32, i32)> = cells.iter().copied().collect();
    let mut tris = Vec::new();
    let mut normals = Vec::new();
    let v = |x: i32, y: i32, z: i32| Vector3::new(x as f64, y as f64, z as f64);
    for &(x, y, z) in cells {
        // (neighbour offset, quad corners counter-clockwise seen from outside)
        let faces = [
            ((1, 0, 0), [v(x + 1, y, z), v(x + 1, y + 1, z), v(x + 1, y + 1, z + 1), v(x + 1, y, z + 1)]),
            ((-1, 0, 0), [v(x, y, z), v(x, y, z + 1), v(x, y + 1, z + 1), v(x, y + 1, z)]),
            ((0, 1, 0), [v(x, y + 1, z), v(x, y + 1, z + 1), v(x + 1, y + 1, z + 1), v(x + 1, y + 1, z)]),
            ((0, -1, 0), [v(x, y, z), v(x + 1, y, z), v(x + 1, y, z + 1), v(x, y, z + 1)]),
            ((0, 0, 1), [v(x, y, z + 1), v(x + 1, y, z + 1), v(x + 1, y + 1, z + 1), v(x, y + 1, z + 1)]),
            ((0, 0, -1), [v(x, y, z), v(x, y + 1, z), v(x + 1, y + 1, z), v(x + 1, y, z)]),
        ];
        for ((dx, dy, dz), q) in faces {
            if filled.contains(&(x + dx, y + dy, z + dz)) {
                continue;
            }
            let n = Vector3::new(dx as f64, dy as f64, dz as f64);
            for t in [[0, 1, 2], [0, 2, 3]] {
                for k in t {
                    tris.push(q[k]);
                    normals.push(n);
                }
            }
        }
    }
    (tris, normals)
}

fn block(x: std::ops::Range<i32>, y: std::ops::Range<i32>, z: std::ops::Range<i32>) -> Vec<(i32, i32, i32)> {
    let mut out = Vec::new();
    for i in x.clone() {
        for j in y.clone() {
            for k in z.clone() {
                out.push((i, j, k));
            }
        }
    }
    out
}

fn by_centre(axis: usize, at: f64) -> impl FnMut(&MeshPiece) -> usize {
    move |piece: &MeshPiece| usize::from(piece.centre()[axis] > at)
}

fn assert_closed(label: &str, tris: &[Vector3], volume: f64) {
    let check = check_mesh(tris);
    assert_eq!(check.open_edges, 0, "{label}: open edges");
    assert_eq!(check.nonmanifold_edges, 0, "{label}: non-manifold edges");
    assert_eq!(check.inconsistent_edges, 0, "{label}: edges walked the same way twice");
    // Corners within the tolerance move onto the plane, so volumes may differ by that much.
    assert!((check.volume - volume).abs() < 1e-6, "{label}: volume {} not {volume}", check.volume);
}

#[test]
fn check_mesh_counts_the_edges_of_a_missing_face() {
    let (mut tris, _) = voxels(&block(0..1, 0..1, 0..1));
    assert_eq!(check_mesh(&tris).open_edges, 0);
    assert!((check_mesh(&tris).volume - 1.0).abs() < 1e-12);
    tris.drain(0..6); // the +x quad
    assert_eq!(check_mesh(&tris).open_edges, 4);
}

#[test]
fn a_cut_cube_gives_two_closed_halves() {
    let (tris, normals) = voxels(&block(0..2, 0..2, 0..2));
    let split = split_into_members(&tris, &normals, &[AxisPlane { axis: 0, at: 1.0 }], 2, 1e-6, &mut by_centre(0, 1.0));
    assert_eq!(split.members.len(), 2);
    for (i, (member, member_normals)) in split.members.iter().enumerate() {
        assert_eq!(member.len(), member_normals.len());
        assert_closed(&format!("member {i}"), member, 4.0);
    }
    let lo = check_mesh(&split.members[0].0);
    assert!((lo.max[0] - 1.0).abs() < 1e-12 && lo.min[0].abs() < 1e-12);
}

#[test]
fn pieces_of_one_member_are_joined_again() {
    let (tris, normals) = voxels(&block(0..2, 0..2, 0..2));
    let planes = [AxisPlane { axis: 0, at: 1.0 }, AxisPlane { axis: 2, at: 1.0 }];
    let split = split_into_members(&tris, &normals, &planes, 1, 1e-6, &mut |_| 0);
    assert_eq!(split.pieces.len(), 4);
    assert!(split.cancelled_pairs > 0);
    assert_closed("joined", &split.members[0].0, 8.0);
    // No cap is left inside: the joined cube has only its outer faces.
    let area: f64 = split.members[0]
        .0
        .as_chunks::<3>().0.iter()
        .map(|t| (t[1] - t[0]).cross(&(t[2] - t[0])).length() / 2.0)
        .sum();
    assert!((area - 24.0).abs() < 1e-9, "area {area}");
}

#[test]
fn a_face_lying_on_the_cut_stays_with_the_solid_it_bounds() {
    // Slab 3 x 1 x 1 with a 1 x 1 x 1 block on its left end: the slab's top
    // at z = 1 is partly on the cutting plane.
    let mut cells = block(0..3, 0..1, 0..1);
    cells.extend(block(0..1, 0..1, 1..2));
    let (tris, normals) = voxels(&cells);
    let split = split_into_members(&tris, &normals, &[AxisPlane { axis: 2, at: 1.0 }], 2, 1e-6, &mut by_centre(2, 1.0));
    assert_closed("slab", &split.members[0].0, 3.0);
    assert_closed("block", &split.members[1].0, 1.0);
}

#[test]
fn a_cut_through_a_tube_caps_around_the_hole() {
    let mut cells = Vec::new();
    for c in block(0..3, 0..3, 0..2) {
        if (c.0, c.1) != (1, 1) {
            cells.push(c);
        }
    }
    let (tris, normals) = voxels(&cells);
    let split = split_into_members(&tris, &normals, &[AxisPlane { axis: 2, at: 1.0 }], 2, 1e-6, &mut by_centre(2, 1.0));
    assert_closed("lower ring", &split.members[0].0, 8.0);
    assert_closed("upper ring", &split.members[1].0, 8.0);
}

#[test]
fn points_within_the_tolerance_count_as_on_the_plane() {
    let (tris, normals) = voxels(&block(0..2, 0..1, 0..1));
    let split = split_into_members(&tris, &normals, &[AxisPlane { axis: 0, at: 1.0 + 1e-9 }], 2, 1e-6, &mut by_centre(0, 1.0));
    assert_eq!(split.pieces.len(), 2, "no sliver piece");
    assert_closed("left", &split.members[0].0, 1.0);
    assert_closed("right", &split.members[1].0, 1.0);
}

#[test]
fn a_member_that_touches_another_only_along_the_plane_is_separated() {
    // Two blocks stacked, fused: cutting at the contact gives each back.
    let mut cells = block(0..2, 0..2, 0..1);
    cells.extend(block(0..1, 0..2, 1..3));
    let (tris, normals) = voxels(&cells);
    let split = split_into_members(&tris, &normals, &[AxisPlane { axis: 2, at: 1.0 }], 2, 1e-6, &mut by_centre(2, 1.0));
    assert_closed("base", &split.members[0].0, 4.0);
    assert_closed("post", &split.members[1].0, 4.0);
}

#[test]
fn seams_faceted_apart_are_closed_before_cutting() {
    // Two unit cubes side by side whose +y side is one quad: its top and
    // bottom edges pass the corners (1, 1, 0) and (1, 1, 1) of the other
    // faces (T-junctions). One corner also carries rounding noise.
    let (cubes, _) = voxels(&block(0..2, 0..1, 0..1));
    let mut tris: Vec<Vector3> = Vec::new();
    for t in cubes.as_chunks::<3>().0 {
        if t.iter().all(|p| p.y == 1.0) {
            continue;
        }
        tris.extend_from_slice(t);
    }
    let v = |x: f64, y: f64, z: f64| Vector3::new(x, y, z);
    for t in [[v(0.0, 1.0, 0.0), v(0.0, 1.0, 1.0), v(2.0, 1.0, 1.0)], [v(0.0, 1.0, 0.0), v(2.0, 1.0, 1.0), v(2.0, 1.0, 0.0)]] {
        tris.extend_from_slice(&t);
    }
    tris[0] = Vector3::new(tris[0].x + 1e-13, tris[0].y, tris[0].z);
    assert!(check_mesh(&tris).open_edges > 0);
    let normals = vec![Vector3::new(0.0, 0.0, 0.0); tris.len()];
    let (healed, healed_normals, inserted) = heal_cracks(&tris, &normals, 0.01);
    assert_eq!(healed.len(), healed_normals.len());
    assert_eq!(inserted, 2);
    assert_closed("healed", &healed, 2.0);
}

#[test]
fn needle_triangles_go_and_their_crack_closes() {
    // As above, but the T-junctions are closed by flat triangles along the
    // seam: closed on paper, yet a GLB writer drops them and leaves a crack.
    let (cubes, _) = voxels(&block(0..2, 0..1, 0..1));
    let mut tris: Vec<Vector3> = cubes.as_chunks::<3>().0.iter().filter(|t| !t.iter().all(|p| p.y == 1.0)).flatten().copied().collect();
    let v = |x: f64, y: f64, z: f64| Vector3::new(x, y, z);
    for t in [
        [v(0.0, 1.0, 0.0), v(0.0, 1.0, 1.0), v(2.0, 1.0, 1.0)],
        [v(0.0, 1.0, 0.0), v(2.0, 1.0, 1.0), v(2.0, 1.0, 0.0)],
        [v(0.0, 1.0, 1.0), v(1.0, 1.0, 1.0), v(2.0, 1.0, 1.0)],
        [v(0.0, 1.0, 0.0), v(2.0, 1.0, 0.0), v(1.0, 1.0, 0.0)],
    ] {
        tris.extend_from_slice(&t);
    }
    assert_eq!(check_mesh(&tris).open_edges, 0);
    let normals = vec![Vector3::new(0.0, 0.0, 0.0); tris.len()];
    let (healed, _, _) = heal_cracks(&tris, &normals, 1e-4);
    assert_closed("healed", &healed, 2.0);
    assert!(healed.as_chunks::<3>().0.iter().all(|t| (t[1] - t[0]).cross(&(t[2] - t[0])).length() > 1e-9), "no flat triangle left");
}

#[test]
fn loops_that_touch_at_a_corner_are_capped_in_the_same_order_every_time() {
    // Two columns that share only the edge x = y = 0: the cut has two loops
    // that start at one corner.
    let mut cells = block(0..1, 0..1, 0..2);
    cells.extend(block(-1..0, -1..0, 0..2));
    let (tris, normals) = voxels(&cells);
    let planes = [AxisPlane { axis: 2, at: 1.0 }];
    let split = || split_into_members(&tris, &normals, &planes, 2, 1e-6, &mut by_centre(2, 1.0)).members;
    let first = split();
    for run in 1..16 {
        assert_eq!(split(), first, "run {run} differs from the first");
    }
}
