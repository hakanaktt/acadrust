//! Split one closed solid mesh into members along axis-aligned planes.
//!
//! Some product drawings hold parts that move separately as one fused solid:
//! the modeller united them, so the faces where they touched or overlapped
//! are gone and the drawing has one shell. This puts them apart again:
//!
//! 1. Every plane cuts every triangle. A corner within `tolerance` of the
//!    plane is moved onto it, so drawing noise (`10.525000000000135`) leaves
//!    no slivers. A triangle lying in the plane goes with the solid it
//!    bounds: the side its normal points away from.
//! 2. Each cut is capped at once. The triangles on the low side of the plane
//!    that came from one earlier cell are a closed shell minus the cut; its
//!    open edges are chained into loops (at a corner where loops touch, the
//!    sharpest left turn is taken), loops become polygons with holes, and
//!    the polygons are triangulated with earcut. The same triangles, turned
//!    over, cap the high side. Cut points are computed from the edge's
//!    endpoints in a fixed order, so both sides and every later cut agree to
//!    the bit and the pieces stay watertight.
//! 3. The pieces (connected triangles of one cell) are handed to members by
//!    the caller, by their bounding box.
//! 4. Pieces of one member are rejoined: a cap triangle and its turned-over
//!    twin, now in the same member, cancel. Nothing else is removed.
//!
//! Cut caps between two different members remain on both: each member is a
//! closed solid, and the pair lies where the parts touch.

use std::collections::HashMap;

use crate::types::Vector3;

/// The plane `p[axis] == at` (axis 0 = x, 1 = y, 2 = z).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AxisPlane {
    pub axis: usize,
    pub at: f64,
}

/// One closed piece after all cuts, before it is given to a member.
#[derive(Debug, Clone, PartialEq)]
pub struct MeshPiece {
    pub min: [f64; 3],
    pub max: [f64; 3],
    pub triangles: usize,
    pub volume: f64,
}

impl MeshPiece {
    /// Centre of the bounding box.
    pub fn centre(&self) -> [f64; 3] {
        [0, 1, 2].map(|k| (self.min[k] + self.max[k]) / 2.0)
    }
}

/// Topology and size of a triangle list, with corners welded on exact
/// position.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct MeshCheck {
    pub triangles: usize,
    /// Edges used by one triangle only.
    pub open_edges: usize,
    /// Edges used by more than two triangles.
    pub nonmanifold_edges: usize,
    /// Edges used twice but walked the same way both times (flipped winding).
    pub inconsistent_edges: usize,
    /// Signed volume, positive for outward winding.
    pub volume: f64,
    pub min: [f64; 3],
    pub max: [f64; 3],
}

/// Members, each a triangle list with one normal per corner.
#[derive(Debug, Clone, Default)]
pub struct SplitMembers {
    pub members: Vec<(Vec<Vector3>, Vec<Vector3>)>,
    /// Every piece and the member it went to.
    pub pieces: Vec<(MeshPiece, usize)>,
    /// Coincident opposite triangle pairs removed inside members.
    pub cancelled_pairs: usize,
    /// Open or non-manifold edges of the input (it was not closed).
    pub stray_edges: usize,
    /// Cut loops that did not close, and polygons earcut could not fill.
    pub failed_caps: usize,
}

type P = [f64; 3];
type Key = [u64; 3];

fn key(p: &P) -> Key {
    // -0.0 and 0.0 are one point.
    p.map(|v| if v == 0.0 { 0.0f64.to_bits() } else { v.to_bits() })
}

fn sub(a: &P, b: &P) -> P {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn cross(a: &P, b: &P) -> P {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

fn dot(a: &P, b: &P) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn p(v: &Vector3) -> P {
    [v.x, v.y, v.z]
}

fn v(p: &P) -> Vector3 {
    Vector3::new(p[0], p[1], p[2])
}

#[derive(Debug, Clone)]
struct Tri {
    p: [P; 3],
    n: [P; 3],
    /// Bit k set: on the high side of plane k.
    sig: u64,
}

/// Check a triangle list: open, non-manifold and flipped edges, volume, box.
pub fn check_mesh(triangles: &[Vector3]) -> MeshCheck {
    let tris: Vec<[P; 3]> = triangles.as_chunks::<3>().0.iter().map(|t| [p(&t[0]), p(&t[1]), p(&t[2])]).collect();
    check(&tris)
}

fn check(tris: &[[P; 3]]) -> MeshCheck {
    let mut directed: HashMap<(Key, Key), usize> = HashMap::new();
    let mut volume = 0.0;
    let mut min = [f64::INFINITY; 3];
    let mut max = [f64::NEG_INFINITY; 3];
    for t in tris {
        volume += dot(&t[0], &cross(&t[1], &t[2])) / 6.0;
        for q in t {
            for k in 0..3 {
                min[k] = min[k].min(q[k]);
                max[k] = max[k].max(q[k]);
            }
        }
        for i in 0..3 {
            let (a, b) = (key(&t[i]), key(&t[(i + 1) % 3]));
            if a != b {
                *directed.entry((a, b)).or_default() += 1;
            }
        }
    }
    let mut out = MeshCheck { triangles: tris.len(), volume, min, max, ..MeshCheck::default() };
    let mut seen: HashMap<(Key, Key), ()> = HashMap::new();
    #[expect(clippy::iter_over_hash_type, reason = "counts edges")]
    for (&(a, b), &forward) in &directed {
        let edge = if a < b { (a, b) } else { (b, a) };
        if seen.insert(edge, ()).is_some() {
            continue;
        }
        let backward = directed.get(&(b, a)).copied().unwrap_or(0);
        let total = forward + backward;
        if total == 1 {
            out.open_edges += 1;
        } else if total > 2 {
            out.nonmanifold_edges += 1;
        } else if forward != backward {
            out.inconsistent_edges += 1;
        }
    }
    out
}

/// Open edges of a triangle list (used by one triangle only), as point
/// pairs in the triangle's winding. For diagnostics.
pub fn open_edges(triangles: &[Vector3]) -> Vec<(Vector3, Vector3)> {
    let mut directed: HashMap<(Key, Key), (P, P)> = HashMap::new();
    let mut uses: HashMap<(Key, Key), usize> = HashMap::new();
    for t in triangles.as_chunks::<3>().0 {
        for i in 0..3 {
            let (a, b) = (p(&t[i]), p(&t[(i + 1) % 3]));
            let (ka, kb) = (key(&a), key(&b));
            if ka == kb {
                continue;
            }
            directed.insert((ka, kb), (a, b));
            *uses.entry(if ka < kb { (ka, kb) } else { (kb, ka) }).or_default() += 1;
        }
    }
    let mut out: Vec<(Vector3, Vector3)> = directed
        .iter()
        .filter(|(&(a, b), _)| uses[&if a < b { (a, b) } else { (b, a) }] == 1)
        .map(|(_, (a, b))| (v(a), v(b)))
        .collect();
    let coords = |(a, b): &(Vector3, Vector3)| [a.x, a.y, a.z, b.x, b.y, b.z];
    out.sort_by(|x, y| coords(x).partial_cmp(&coords(y)).unwrap());
    out
}

/// Close cracks between faces that were faceted separately:
///
/// 1. corners closer than `eps / 100` become one (rounding noise);
/// 2. needle triangles go: area below `1e-9` of the longest edge squared,
///    which the GLB writer would drop anyway (it drops below `1e-12`),
///    leaving their long edge open;
/// 3. T-junctions: a corner of an open edge that lies within `eps` of
///    another open edge (not at its ends) is put into that edge, splitting
///    its triangle. The corner keeps its position, so the edge bends onto
///    it by at most `eps`. Repeats until nothing changes (at most eight
///    rounds).
///
/// Returns the triangles, their normals and the number of corners put in.
pub fn heal_cracks(triangles: &[Vector3], normals: &[Vector3], eps: f64) -> (Vec<Vector3>, Vec<Vector3>, usize) {
    let needle = |t: &Tri| {
        let g = cross(&sub(&t.p[1], &t.p[0]), &sub(&t.p[2], &t.p[0]));
        let longest = (0..3)
            .map(|i| {
                let e = sub(&t.p[(i + 1) % 3], &t.p[i]);
                dot(&e, &e)
            })
            .fold(0.0f64, f64::max);
        dot(&g, &g).sqrt() <= longest * 1e-9
    };
    let mut tris: Vec<Tri> = weld(to_tris(triangles, normals), eps / 100.0);
    tris.retain(|t| !needle(t));
    let mut inserted = 0;
    for _ in 0..8 {
        // Open edges and their corners.
        let mut uses: HashMap<(Key, Key), usize> = HashMap::new();
        for t in &tris {
            for e in 0..3 {
                let (a, b) = (key(&t.p[e]), key(&t.p[(e + 1) % 3]));
                if a != b {
                    *uses.entry(if a < b { (a, b) } else { (b, a) }).or_default() += 1;
                }
            }
        }
        let open = |a: Key, b: Key| uses.get(&if a < b { (a, b) } else { (b, a) }) == Some(&1);
        let cell = (eps * 64.0).max(0.5);
        let cell_of = |q: &P| q.map(|x| (x / cell).floor() as i64);
        let mut grid: HashMap<[i64; 3], Vec<P>> = HashMap::new();
        let mut seen: HashMap<Key, ()> = HashMap::new();
        for t in &tris {
            for e in 0..3 {
                let (a, b) = (t.p[e], t.p[(e + 1) % 3]);
                if !open(key(&a), key(&b)) {
                    continue;
                }
                for q in [a, b] {
                    if seen.insert(key(&q), ()).is_none() {
                        grid.entry(cell_of(&q)).or_default().push(q);
                    }
                }
            }
        }
        let mut changed = false;
        let mut next = Vec::with_capacity(tris.len());
        for t in tris {
            let mut polygon: Vec<(P, P)> = Vec::with_capacity(3);
            let mut edges_split = 0;
            for e in 0..3 {
                let (a, b) = ((t.p[e], t.n[e]), (t.p[(e + 1) % 3], t.n[(e + 1) % 3]));
                polygon.push(a);
                if !open(key(&a.0), key(&b.0)) {
                    continue;
                }
                let ab = sub(&b.0, &a.0);
                let len2 = dot(&ab, &ab);
                if len2 <= eps * eps * 4.0 {
                    continue;
                }
                let (lo, hi) = (cell_of(&[0, 1, 2].map(|k| a.0[k].min(b.0[k]) - eps)), cell_of(&[0, 1, 2].map(|k| a.0[k].max(b.0[k]) + eps)));
                let mut on: Vec<(f64, P)> = Vec::new();
                for i in lo[0]..=hi[0] {
                    for j in lo[1]..=hi[1] {
                        for k in lo[2]..=hi[2] {
                            for q in grid.get(&[i, j, k]).into_iter().flatten() {
                                let aq = sub(q, &a.0);
                                let s = dot(&aq, &ab) / len2;
                                let margin = eps / len2.sqrt();
                                if s <= margin || s >= 1.0 - margin {
                                    continue;
                                }
                                let off = sub(&aq, &ab.map(|x| x * s));
                                if dot(&off, &off) <= eps * eps {
                                    on.push((s, *q));
                                }
                            }
                        }
                    }
                }
                if on.is_empty() {
                    continue;
                }
                on.sort_by(|x, y| x.0.total_cmp(&y.0));
                on.dedup_by(|x, y| key(&x.1) == key(&y.1));
                edges_split += 1;
                inserted += on.len();
                for (s, q) in on {
                    let n = unit(&[0, 1, 2].map(|k| a.1[k] + s * (b.1[k] - a.1[k])));
                    polygon.push((q, n));
                }
            }
            if edges_split == 0 {
                next.push(t);
                continue;
            }
            changed = true;
            // Points on one edge: a fan from the opposite corner; on more, from the centroid.
            let corners: Vec<usize> = (0..polygon.len()).filter(|&i| t.p.iter().any(|c| key(c) == key(&polygon[i].0))).collect();
            if edges_split == 1 {
                let apex = (0..polygon.len())
                    .find(|&i| {
                        let prev = polygon[(i + polygon.len() - 1) % polygon.len()].0;
                        let nxt = polygon[(i + 1) % polygon.len()].0;
                        corners.contains(&i)
                            && t.p.iter().any(|c| key(c) == key(&prev))
                            && t.p.iter().any(|c| key(c) == key(&nxt))
                    })
                    .unwrap_or(0);
                let m = polygon.len();
                for i in 1..m - 1 {
                    let (x, y, z) = (polygon[apex], polygon[(apex + i) % m], polygon[(apex + i + 1) % m]);
                    next.push(Tri { p: [x.0, y.0, z.0], n: [x.1, y.1, z.1], sig: t.sig });
                }
            } else {
                let m = polygon.len() as f64;
                let g = [0, 1, 2].map(|k| polygon.iter().map(|q| q.0[k]).sum::<f64>() / m);
                let gn = unit(&[0, 1, 2].map(|k| t.n.iter().map(|n| n[k]).sum::<f64>()));
                for i in 0..polygon.len() {
                    let (y, z) = (polygon[i], polygon[(i + 1) % polygon.len()]);
                    next.push(Tri { p: [g, y.0, z.0], n: [gn, y.1, z.1], sig: t.sig });
                }
            }
        }
        tris = next;
        if !changed {
            break;
        }
    }
    let (mut positions, mut out_normals) = (Vec::new(), Vec::new());
    for t in &tris {
        for c in 0..3 {
            positions.push(v(&t.p[c]));
            out_normals.push(v(&t.n[c]));
        }
    }
    (positions, out_normals, inserted)
}

/// Move corners closer than `eps` to each other onto one position (the
/// first met), and drop triangles that collapse. Faces faceted one by one
/// meet with rounding noise (`6.200000000000019` / `6.200000000000177`).
fn weld(tris: Vec<Tri>, eps: f64) -> Vec<Tri> {
    if eps <= 0.0 {
        return tris;
    }
    let cell_of = |q: &P| q.map(|x| (x / eps).floor() as i64);
    let mut grid: HashMap<[i64; 3], Vec<P>> = HashMap::new();
    let mut snap = |q: P| -> P {
        let c = cell_of(&q);
        for i in -1..=1 {
            for j in -1..=1 {
                for k in -1..=1 {
                    if let Some(list) = grid.get(&[c[0] + i, c[1] + j, c[2] + k]) {
                        for r in list {
                            let d = sub(r, &q);
                            if dot(&d, &d) <= eps * eps {
                                return *r;
                            }
                        }
                    }
                }
            }
        }
        grid.entry(c).or_default().push(q);
        q
    };
    let mut out = Vec::with_capacity(tris.len());
    for mut t in tris {
        t.p = t.p.map(&mut snap);
        let k = [key(&t.p[0]), key(&t.p[1]), key(&t.p[2])];
        if k[0] != k[1] && k[1] != k[2] && k[0] != k[2] {
            out.push(t);
        }
    }
    out
}

fn to_tris(triangles: &[Vector3], normals: &[Vector3]) -> Vec<Tri> {
    triangles
        .as_chunks::<3>().0.iter()
        .enumerate()
        .map(|(i, t)| {
            let pts = [p(&t[0]), p(&t[1]), p(&t[2])];
            let face = unit(&cross(&sub(&pts[1], &pts[0]), &sub(&pts[2], &pts[0])));
            let n = [0, 1, 2].map(|k| normals.get(i * 3 + k).map(p).unwrap_or(face));
            Tri { p: pts, n, sig: 0 }
        })
        .collect()
}

/// Cut `triangles` (closed and outward-wound, one normal per corner) with
/// `planes`, cap every cut, give each piece to one of `members` via
/// `assign`, and rejoin the pieces of each member. See the module comment.
pub fn split_into_members(
    triangles: &[Vector3],
    normals: &[Vector3],
    planes: &[AxisPlane],
    members: usize,
    tolerance: f64,
    assign: &mut dyn FnMut(&MeshPiece) -> usize,
) -> SplitMembers {
    assert!(planes.len() <= 64, "at most 64 planes");
    let mut tris: Vec<Tri> = to_tris(triangles, normals);
    let input = check(&tris.iter().map(|t| t.p).collect::<Vec<_>>());
    let mut result = SplitMembers {
        stray_edges: input.open_edges + input.nonmanifold_edges,
        ..SplitMembers::default()
    };
    for (k, plane) in planes.iter().enumerate() {
        let bit = 1u64 << k;
        let mut cut = Vec::with_capacity(tris.len() + tris.len() / 8);
        for t in tris {
            split_triangle(t, plane, tolerance, bit, &mut cut);
        }
        tris = cut;
        result.failed_caps += cap(&mut tris, plane, bit);
    }
    // A later cut can put a point a hair off an earlier plane (interpolated
    // between corners on both sides of it): every corner within the
    // tolerance of any plane goes onto it, and collapsed triangles go.
    for t in &mut tris {
        for q in &mut t.p {
            for plane in planes {
                if (q[plane.axis] - plane.at).abs() <= tolerance {
                    q[plane.axis] = plane.at;
                }
            }
        }
    }
    tris.retain(|t| {
        let k = [key(&t.p[0]), key(&t.p[1]), key(&t.p[2])];
        k[0] != k[1] && k[1] != k[2] && k[0] != k[2]
    });

    // Pieces: triangles of one cell joined by shared edges.
    let mut parent: Vec<usize> = (0..tris.len()).collect();
    fn find(parent: &mut [usize], mut x: usize) -> usize {
        while parent[x] != x {
            parent[x] = parent[parent[x]];
            x = parent[x];
        }
        x
    }
    let mut by_edge: HashMap<(u64, Key, Key), usize> = HashMap::new();
    for (i, t) in tris.iter().enumerate() {
        for e in 0..3 {
            let (a, b) = (key(&t.p[e]), key(&t.p[(e + 1) % 3]));
            if a == b {
                continue;
            }
            let edge = if a < b { (t.sig, a, b) } else { (t.sig, b, a) };
            match by_edge.get(&edge) {
                Some(&j) => {
                    let (ri, rj) = (find(&mut parent, i), find(&mut parent, j));
                    if ri != rj {
                        parent[ri] = rj;
                    }
                }
                None => {
                    by_edge.insert(edge, i);
                }
            }
        }
    }
    let mut piece_of_root: HashMap<usize, usize> = HashMap::new();
    let mut piece_tris: Vec<Vec<usize>> = Vec::new();
    for i in 0..tris.len() {
        let root = find(&mut parent, i);
        let slot = *piece_of_root.entry(root).or_insert_with(|| {
            piece_tris.push(Vec::new());
            piece_tris.len() - 1
        });
        piece_tris[slot].push(i);
    }
    // Deterministic order: by box, low corner first.
    let mut pieces: Vec<(MeshPiece, Vec<usize>)> = piece_tris
        .into_iter()
        .map(|list| {
            let c = check(&list.iter().map(|&i| tris[i].p).collect::<Vec<_>>());
            (MeshPiece { min: c.min, max: c.max, triangles: list.len(), volume: c.volume }, list)
        })
        .collect();
    pieces.sort_by(|a, b| {
        a.0.min
            .iter()
            .zip(b.0.min.iter())
            .chain(a.0.max.iter().zip(b.0.max.iter()))
            .map(|(x, y)| x.total_cmp(y))
            .find(|o| o.is_ne())
            .unwrap_or(std::cmp::Ordering::Equal)
    });

    let mut member_tris: Vec<Vec<usize>> = vec![Vec::new(); members];
    for (piece, list) in pieces {
        let member = assign(&piece).min(members.saturating_sub(1));
        member_tris[member].extend(list);
        result.pieces.push((piece, member));
    }

    // Rejoin: a triangle and its turned-over twin cancel.
    for list in &member_tris {
        let mut twins: HashMap<[Key; 3], (Vec<usize>, Vec<usize>)> = HashMap::new();
        for &i in list {
            let ks = [key(&tris[i].p[0]), key(&tris[i].p[1]), key(&tris[i].p[2])];
            let mut sorted = ks;
            sorted.sort();
            // Even rotation of the sorted order, or odd.
            let start = ks.iter().position(|k| *k == sorted[0]).unwrap();
            let even = ks[(start + 1) % 3] == sorted[1];
            let entry = twins.entry(sorted).or_default();
            if even { entry.0.push(i) } else { entry.1.push(i) }
        }
        let mut dropped = std::collections::HashSet::new();
        #[expect(clippy::iter_over_hash_type, reason = "fills a set and a sum")]
        for (_, (even, odd)) in twins {
            let pairs = even.len().min(odd.len());
            result.cancelled_pairs += pairs;
            dropped.extend(even.into_iter().take(pairs));
            dropped.extend(odd.into_iter().take(pairs));
        }
        let mut positions = Vec::new();
        let mut member_normals = Vec::new();
        for &i in list {
            if dropped.contains(&i) {
                continue;
            }
            for c in 0..3 {
                positions.push(v(&tris[i].p[c]));
                member_normals.push(v(&tris[i].n[c]));
            }
        }
        result.members.push((positions, member_normals));
    }
    result
}

fn unit(a: &P) -> P {
    let l = dot(a, a).sqrt();
    if l > 0.0 { a.map(|x| x / l) } else { [0.0; 3] }
}

/// The point where edge `a`-`b` meets the plane, from the endpoints in
/// position order so every triangle sharing the edge gets the same bits.
fn crossing(a: (&P, &P), b: (&P, &P), axis: usize, at: f64) -> (P, P) {
    let (lo, hi) = if key(a.0) < key(b.0) { (a, b) } else { (b, a) };
    let t = (at - lo.0[axis]) / (hi.0[axis] - lo.0[axis]);
    let mut point = [0, 1, 2].map(|k| lo.0[k] + t * (hi.0[k] - lo.0[k]));
    point[axis] = at;
    let normal = unit(&[0, 1, 2].map(|k| lo.1[k] + t * (hi.1[k] - lo.1[k])));
    (point, normal)
}

fn split_triangle(mut t: Tri, plane: &AxisPlane, tolerance: f64, bit: u64, out: &mut Vec<Tri>) {
    let axis = plane.axis;
    let mut side = [0i8; 3];
    for i in 0..3 {
        let d = t.p[i][axis] - plane.at;
        if d.abs() <= tolerance {
            t.p[i][axis] = plane.at;
        } else {
            side[i] = if d > 0.0 { 1 } else { -1 };
        }
    }
    let high = side.iter().any(|&s| s > 0);
    let low = side.iter().any(|&s| s < 0);
    if !high && !low {
        // In the plane: with the solid it bounds, behind its normal.
        let g = cross(&sub(&t.p[1], &t.p[0]), &sub(&t.p[2], &t.p[0]));
        if g[axis] <= 0.0 {
            t.sig |= bit;
        }
        out.push(t);
        return;
    }
    if !low {
        t.sig |= bit;
        out.push(t);
        return;
    }
    if !high {
        out.push(t);
        return;
    }
    let mut below: Vec<(P, P)> = Vec::with_capacity(4);
    let mut above: Vec<(P, P)> = Vec::with_capacity(4);
    for i in 0..3 {
        let j = (i + 1) % 3;
        if side[i] <= 0 {
            below.push((t.p[i], t.n[i]));
        }
        if side[i] >= 0 {
            above.push((t.p[i], t.n[i]));
        }
        if side[i] * side[j] < 0 {
            let x = crossing((&t.p[i], &t.n[i]), (&t.p[j], &t.n[j]), axis, plane.at);
            below.push(x);
            above.push(x);
        }
    }
    fan(&below, t.sig, out);
    fan(&above, t.sig | bit, out);
}

/// Triangulate a convex polygon from its lowest corner, so a polygon and its
/// reverse give the same triangles turned over.
fn fan(poly: &[(P, P)], sig: u64, out: &mut Vec<Tri>) {
    let mut poly: Vec<(P, P)> = poly.to_vec();
    poly.dedup_by(|a, b| key(&a.0) == key(&b.0));
    while poly.len() > 1 && key(&poly[0].0) == key(&poly[poly.len() - 1].0) {
        poly.pop();
    }
    if poly.len() < 3 {
        return;
    }
    let start = (0..poly.len()).min_by_key(|&i| key(&poly[i].0)).unwrap();
    let at = |i: usize| &poly[(start + i) % poly.len()];
    for i in 1..poly.len() - 1 {
        let (a, b, c) = (at(0), at(i), at(i + 1));
        out.push(Tri { p: [a.0, b.0, c.0], n: [a.1, b.1, c.1], sig });
    }
}

/// Cap plane `bit`'s cut in every cell. Returns loops or polygons that
/// could not be capped.
fn cap(tris: &mut Vec<Tri>, plane: &AxisPlane, bit: u64) -> usize {
    let axis = plane.axis;
    let (u, w) = ((axis + 1) % 3, (axis + 2) % 3);
    // Open edges of each low-side cell that lie in the plane.
    let mut directed: HashMap<u64, HashMap<(Key, Key), i64>> = HashMap::new();
    let mut point: HashMap<Key, P> = HashMap::new();
    for t in tris.iter().filter(|t| t.sig & bit == 0) {
        let cell = directed.entry(t.sig).or_default();
        for e in 0..3 {
            let (a, b) = (&t.p[e], &t.p[(e + 1) % 3]);
            if a[axis] != plane.at || b[axis] != plane.at {
                continue;
            }
            let (ka, kb) = (key(a), key(b));
            if ka == kb {
                continue;
            }
            point.insert(ka, *a);
            point.insert(kb, *b);
            *cell.entry((ka, kb)).or_default() += 1;
        }
    }
    let mut failed = 0;
    let mut cells: Vec<u64> = directed.keys().copied().collect();
    cells.sort();
    for sig in cells {
        let edges = &directed[&sig];
        // The cap walks the open edges backwards.
        let mut out_of: HashMap<Key, Vec<Key>> = HashMap::new();
        for (&(a, b), &n) in crate::document::in_key_order(edges) {
            let back = edges.get(&(b, a)).copied().unwrap_or(0);
            for _ in 0..(n - back).max(0) {
                out_of.entry(b).or_default().push(a);
            }
        }
        if out_of.is_empty() {
            continue;
        }
        let flat = |k: &Key| {
            let q = point[k];
            [q[u], q[w]]
        };
        let mut loops: Vec<Vec<Key>> = Vec::new();
        let mut starts: Vec<Key> = out_of.keys().copied().collect();
        starts.sort();
        for s in starts {
            while out_of.get(&s).is_some_and(|l| !l.is_empty()) {
                let first = out_of.get_mut(&s).unwrap().pop().unwrap();
                let mut ring = vec![s, first];
                let mut ok = true;
                loop {
                    let (prev, here) = (ring[ring.len() - 2], ring[ring.len() - 1]);
                    if here == s {
                        ring.pop();
                        break;
                    }
                    let Some(list) = out_of.get_mut(&here).filter(|l| !l.is_empty()) else {
                        ok = false;
                        break;
                    };
                    let (pp, ph) = (flat(&prev), flat(&here));
                    let d = [ph[0] - pp[0], ph[1] - pp[1]];
                    let turn = |k: &Key| {
                        let q = flat(k);
                        let e = [q[0] - ph[0], q[1] - ph[1]];
                        let a = (d[0] * e[1] - d[1] * e[0]).atan2(d[0] * e[0] + d[1] * e[1]);
                        if a >= std::f64::consts::PI - 1e-12 { -std::f64::consts::PI } else { a }
                    };
                    let best = (0..list.len())
                        .max_by(|&i, &j| turn(&list[i]).total_cmp(&turn(&list[j])).then(list[j].cmp(&list[i])))
                        .unwrap();
                    let next = list.swap_remove(best);
                    ring.push(next);
                    if ring.len() > 1_000_000 {
                        ok = false;
                        break;
                    }
                }
                if ok && ring.len() >= 3 {
                    loops.push(ring);
                } else {
                    failed += 1;
                }
            }
        }
        let area = |ring: &[Key]| {
            let mut s = 0.0;
            for i in 0..ring.len() {
                let (a, b) = (flat(&ring[i]), flat(&ring[(i + 1) % ring.len()]));
                s += a[0] * b[1] - b[0] * a[1];
            }
            s / 2.0
        };
        let inside = |q: [f64; 2], ring: &[Key]| {
            let mut c = false;
            for i in 0..ring.len() {
                let (a, b) = (flat(&ring[i]), flat(&ring[(i + 1) % ring.len()]));
                if (a[1] > q[1]) != (b[1] > q[1]) && q[0] < (b[0] - a[0]) * (q[1] - a[1]) / (b[1] - a[1]) + a[0] {
                    c = !c;
                }
            }
            c
        };
        let (outers, holes): (Vec<Vec<Key>>, Vec<Vec<Key>>) = loops.into_iter().partition(|r| area(r) > 0.0);
        let mut holes_of: Vec<Vec<usize>> = vec![Vec::new(); outers.len()];
        for (h, hole) in holes.iter().enumerate() {
            // A corner of the hole that is not on the outer ring decides.
            let owner = (0..outers.len())
                .filter(|&o| {
                    hole.iter()
                        .find(|k| !outers[o].contains(*k))
                        .is_some_and(|k| inside(flat(k), &outers[o]))
                })
                .min_by(|&a, &b| area(&outers[a]).total_cmp(&area(&outers[b])));
            match owner {
                Some(o) => holes_of[o].push(h),
                None => failed += 1,
            }
        }
        let normal_low = {
            let mut n = [0.0; 3];
            n[axis] = 1.0;
            n
        };
        let normal_high = normal_low.map(|x| -x);
        for (o, outer) in outers.iter().enumerate() {
            let mut ring_keys: Vec<Key> = outer.clone();
            let mut hole_starts = Vec::new();
            for &h in &holes_of[o] {
                hole_starts.push(ring_keys.len());
                ring_keys.extend(holes[h].iter().copied());
            }
            let coords: Vec<f64> = ring_keys.iter().flat_map(&flat).collect();
            let indices = crate::render::earcut(&coords, &hole_starts);
            if indices.is_empty() {
                failed += 1;
                continue;
            }
            // Earcut drops corners where a ring runs straight on, but the
            // shell's edges end there: such corners go back into the
            // triangle's edges, and the triangle becomes a fan from its
            // centroid, so every cap edge meets one shell edge.
            let ring_points: Vec<P> = ring_keys.iter().map(|k| point[k]).collect();
            let mut push = |polygon: &[P]| {
                for c in fan_from_centroid(polygon, axis, plane.at) {
                    tris.push(Tri { p: c, n: [normal_low; 3], sig });
                    tris.push(Tri { p: [c[0], c[2], c[1]], n: [normal_high; 3], sig: sig | bit });
                }
            };
            for t in indices.as_chunks::<3>().0 {
                let mut c = [point[&ring_keys[t[0]]], point[&ring_keys[t[1]]], point[&ring_keys[t[2]]]];
                let g = cross(&sub(&c[1], &c[0]), &sub(&c[2], &c[0]));
                if g[axis] < 0.0 {
                    c.swap(1, 2);
                }
                let mut polygon = Vec::with_capacity(3);
                for e in 0..3 {
                    let (a, b) = (c[e], c[(e + 1) % 3]);
                    polygon.push(a);
                    let ab = sub(&b, &a);
                    let len2 = dot(&ab, &ab);
                    let mut on: Vec<(f64, P)> = ring_points
                        .iter()
                        .filter_map(|q| {
                            let aq = sub(q, &a);
                            let s = dot(&aq, &ab) / len2;
                            if s <= 0.0 || s >= 1.0 || key(q) == key(&a) || key(q) == key(&b) {
                                return None;
                            }
                            let off = sub(&aq, &ab.map(|x| x * s));
                            (dot(&off, &off) <= 1e-12 * len2.max(1.0)).then_some((s, *q))
                        })
                        .collect();
                    on.sort_by(|x, y| x.0.total_cmp(&y.0));
                    on.dedup_by(|x, y| key(&x.1) == key(&y.1));
                    polygon.extend(on.into_iter().map(|(_, q)| q));
                }
                push(&polygon);
            }
        }
    }
    failed
}

/// A convex polygon in the plane (a cap triangle with corners on its edges)
/// as triangles; a bare triangle stays as it is, otherwise a fan from the
/// centroid, so no triangle is flat on a straight run of corners.
fn fan_from_centroid(polygon: &[P], axis: usize, at: f64) -> Vec<[P; 3]> {
    if polygon.len() == 3 {
        return vec![[polygon[0], polygon[1], polygon[2]]];
    }
    let n = polygon.len() as f64;
    let mut g = [0, 1, 2].map(|k| polygon.iter().map(|q| q[k]).sum::<f64>() / n);
    g[axis] = at;
    (0..polygon.len()).map(|i| [g, polygon[i], polygon[(i + 1) % polygon.len()]]).collect()
}
