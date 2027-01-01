//! Opt-in repair of narrow gaps in one solid's triangle fill.
//!
//! Solids whose ACIS faces were never sewn (each face has its own copy of a
//! shared edge) facet into shells that do not share vertices: hairline cracks
//! with misaligned samples along every seam, and small slivers where the two
//! sides' curves part. Two steps cover such gaps, both only within `limit`
//! (drawing units), and neither moves or removes an existing triangle:
//!
//! 1. Fill. Each hole is ear-clipped, shortest new edge first, and kept only
//!    if every new edge is within `limit`. A loop of open edges is a hole
//!    only if it lies outside the triangles along it; the outline of a small
//!    unsewn face lies inside them and is left alone.
//! 2. Bridge. Each remaining open edge with an open edge running the other
//!    way within `limit` (the far side of a crack) gets a fan to the nearest
//!    points over there, through the far side's samples in between, shaded
//!    with this side's normals. Open edges are taken in chain order and a
//!    bridge claims the far edges it reaches, so a crack is covered once
//!    even where the two sides' samples do not line up.
//!
//! Wider openings, such as sheets that are open in the source, stay open.
//! Splitting the existing triangles to share points across a seam was tried
//! first; on real seams where several open chains meet it left more open
//! edges than it closed.

use std::collections::HashMap;

use crate::types::Vector3;

/// What the repair did to one fill.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(super) struct RepairStats {
    pub open_edges_before: usize,
    /// Open edges neither filled nor bridged.
    pub open_edges_after: usize,
    /// Open edges covered by a bridge to the far side of a crack.
    pub edges_bridged: usize,
    pub holes_filled: usize,
}

struct Mesh {
    points: Vec<Vector3>,
    triangles: Vec<[usize; 3]>,
    /// Corner normals, one triple per triangle.
    normals: Vec<[Vector3; 3]>,
}

impl Mesh {
    fn new(triangles: &[Vector3], normals: &[Vector3]) -> Self {
        let mut ids: HashMap<[u64; 3], usize> = HashMap::new();
        let mut points = Vec::new();
        let mut id = |point: Vector3| {
            let key = [point.x.to_bits(), point.y.to_bits(), point.z.to_bits()];
            *ids.entry(key).or_insert_with(|| {
                points.push(point);
                points.len() - 1
            })
        };
        let indexed = triangles
            .as_chunks::<3>().0.iter()
            .map(|t| [id(t[0]), id(t[1]), id(t[2])])
            .collect();
        let corner_normals = normals
            .as_chunks::<3>().0.iter()
            .map(|n| [n[0], n[1], n[2]])
            .collect();
        Self {
            points,
            triangles: indexed,
            normals: corner_normals,
        }
    }

    /// Open edges as they run in their triangle: (triangle, side, from, to).
    fn open_edges(&self) -> Vec<(usize, usize, usize, usize)> {
        let mut uses: HashMap<(usize, usize), usize> = HashMap::new();
        for triangle in &self.triangles {
            for side in 0..3 {
                let (a, b) = (triangle[side], triangle[(side + 1) % 3]);
                *uses.entry((a.min(b), a.max(b))).or_default() += 1;
            }
        }
        let mut open = Vec::new();
        for (index, triangle) in self.triangles.iter().enumerate() {
            for side in 0..3 {
                let (a, b) = (triangle[side], triangle[(side + 1) % 3]);
                if uses[&(a.min(b), a.max(b))] == 1 {
                    open.push((index, side, a, b));
                }
            }
        }
        open
    }

    fn output(&self) -> (Vec<Vector3>, Vec<Vector3>) {
        let mut triangles = Vec::with_capacity(self.triangles.len() * 3);
        let mut normals = Vec::with_capacity(self.triangles.len() * 3);
        for (triangle, corner) in self.triangles.iter().zip(&self.normals) {
            for k in 0..3 {
                triangles.push(self.points[triangle[k]]);
                normals.push(corner[k]);
            }
        }
        (triangles, normals)
    }
}

/// Close gaps narrower than `limit` in one solid's triangles. Returns the
/// new triangles and corner normals, and what was done.
pub(super) fn close_gaps(
    triangles: &[Vector3],
    normals: &[Vector3],
    limit: f64,
) -> (Vec<Vector3>, Vec<Vector3>, RepairStats) {
    let mut mesh = Mesh::new(triangles, normals);
    let mut stats = RepairStats::default();
    let open = mesh.open_edges();
    stats.open_edges_before = open.len();
    if open.is_empty() || limit.is_nan() || limit <= 0.0 {
        stats.open_edges_after = open.len();
        return (triangles.to_vec(), normals.to_vec(), stats);
    }
    stats.holes_filled = fill_holes(&mut mesh, limit);
    let still_open = mesh.open_edges().len();
    stats.edges_bridged = bridge(&mut mesh, limit);
    stats.open_edges_after = still_open - stats.edges_bridged;
    let (triangles, normals) = mesh.output();
    (triangles, normals, stats)
}

fn segment_projection(point: Vector3, a: Vector3, b: Vector3) -> (f64, f64) {
    let direction = b - a;
    let length_squared = direction.length_squared();
    if length_squared <= 0.0 {
        return (0.0, (point - a).length());
    }
    let t = ((point - a).dot(&direction) / length_squared).clamp(0.0, 1.0);
    (t, (a + direction * t - point).length())
}

/// Spatial hash of open edges. Edges that would span too many cells are
/// kept in a list checked for every query.
struct EdgeGrid {
    cell: f64,
    /// How many rings of cells cover `limit` around a query.
    reach: i64,
    cells: HashMap<[i64; 3], Vec<usize>>,
    long: Vec<usize>,
}

impl EdgeGrid {
    fn key(&self, point: Vector3) -> [i64; 3] {
        [
            (point.x / self.cell).floor() as i64,
            (point.y / self.cell).floor() as i64,
            (point.z / self.cell).floor() as i64,
        ]
    }

    /// Cells about as large as a typical open edge (between `limit` / 8 and
    /// `limit`), so a query near dense samples sees few candidates.
    fn new(points: &[Vector3], edges: &[(usize, usize, usize, usize)], limit: f64) -> Self {
        let mut lengths: Vec<f64> = edges
            .iter()
            .map(|&(_, _, a, b)| (points[b] - points[a]).length())
            .collect();
        let median = if lengths.is_empty() {
            limit
        } else {
            let middle = lengths.len() / 2;
            *lengths
                .select_nth_unstable_by(middle, |x, y| x.total_cmp(y))
                .1
        };
        let cell = median.clamp(limit / 8.0, limit);
        let mut grid = Self {
            cell,
            reach: (limit / cell).ceil() as i64 + 1,
            cells: HashMap::new(),
            long: Vec::new(),
        };
        for (index, &(_, _, a, b)) in edges.iter().enumerate() {
            let (pa, pb) = (points[a], points[b]);
            let low = grid.key(Vector3::new(pa.x.min(pb.x), pa.y.min(pb.y), pa.z.min(pb.z)));
            let high = grid.key(Vector3::new(pa.x.max(pb.x), pa.y.max(pb.y), pa.z.max(pb.z)));
            let span = (0..3)
                .map(|k| (high[k] - low[k] + 1) as i128)
                .product::<i128>();
            if span > 64 {
                grid.long.push(index);
                continue;
            }
            for x in low[0]..=high[0] {
                for y in low[1]..=high[1] {
                    for z in low[2]..=high[2] {
                        grid.cells.entry([x, y, z]).or_default().push(index);
                    }
                }
            }
        }
        grid
    }

    /// Visit candidate edges ring by ring of cells around `point`, nearest
    /// rings first. `visit` returns the best distance found so far; the
    /// search stops once no unvisited cell can hold anything nearer.
    fn search(&self, point: Vector3, mut visit: impl FnMut(usize) -> f64) {
        let mut best = f64::INFINITY;
        for &index in &self.long {
            best = best.min(visit(index));
        }
        let centre = self.key(point);
        for ring in 0..=self.reach {
            for dx in -ring..=ring {
                for dy in -ring..=ring {
                    let edge = dx.abs() == ring || dy.abs() == ring;
                    let mut dz = -ring;
                    while dz <= ring {
                        if let Some(list) =
                            self.cells
                                .get(&[centre[0] + dx, centre[1] + dy, centre[2] + dz])
                        {
                            for &index in list {
                                best = best.min(visit(index));
                            }
                        }
                        // Inside the ring only its two z faces are new.
                        dz += if edge || ring == 0 { 1 } else { 2 * ring };
                    }
                }
            }
            // Cells beyond this ring are at least `ring` cells away.
            if best <= ring as f64 * self.cell {
                break;
            }
        }
    }
}

/// Unit direction from a triangle's side into the triangle, in its plane.
fn inward(mesh: &Mesh, triangle: usize, side: usize) -> Vector3 {
    let corners = mesh.triangles[triangle];
    let (pa, pb, pc) = (
        mesh.points[corners[side]],
        mesh.points[corners[(side + 1) % 3]],
        mesh.points[corners[(side + 2) % 3]],
    );
    let along = pb - pa;
    let length_squared = along.length_squared();
    if length_squared <= 0.0 {
        return Vector3::ZERO;
    }
    let across = (pc - pa) - along * ((pc - pa).dot(&along) / length_squared);
    if across.length_squared() > 0.0 {
        across.normalize()
    } else {
        Vector3::ZERO
    }
}

/// Number open edges along their chains (each edge followed by one that
/// starts where it ends), so both sides of a crack get a definite order.
fn chain_order(open: &[(usize, usize, usize, usize)]) -> Vec<usize> {
    let mut starting: HashMap<usize, Vec<usize>> = HashMap::new();
    let mut ends: HashMap<usize, usize> = HashMap::new();
    for (index, &(_, _, a, b)) in open.iter().enumerate() {
        starting.entry(a).or_default().push(index);
        *ends.entry(b).or_default() += 1;
    }
    let mut order = vec![usize::MAX; open.len()];
    let mut count = 0;
    // Open chains from their first edge, then whatever is left (loops).
    let heads = (0..open.len())
        .filter(|&index| !ends.contains_key(&open[index].2))
        .chain(0..open.len());
    for head in heads {
        let mut edge = head;
        while order[edge] == usize::MAX {
            order[edge] = count;
            count += 1;
            let after = starting
                .get(&open[edge].3)
                .and_then(|list| list.iter().copied().find(|&e| order[e] == usize::MAX));
            match after {
                Some(after) => edge = after,
                None => break,
            }
        }
    }
    order
}

/// Cover cracks. An open edge with an open edge running the other way
/// within `limit` (the far side) gets a fan from the edge to the nearest
/// points over there, through the far side's samples between them, shaded
/// with this side's normals. Only one side of a crack bridges: edges are
/// taken in chain order, and the far edges a bridge reaches are claimed by it
/// and do not bridge back. Each side must lie outside the other's triangle
/// (up to a lens of 5 % of `limit`), and fan triangles that would face away
/// from their own side are left out, so a bridge does not fold over surface
/// that is already there. Existing triangles are left as they are. Returns
/// how many open edges are covered, from either side.
fn bridge(mesh: &mut Mesh, limit: f64) -> usize {
    let open = mesh.open_edges();
    if open.is_empty() {
        return 0;
    }
    let order = chain_order(&open);
    let mut starting: HashMap<usize, Vec<usize>> = HashMap::new();
    for (index, &(_, _, a, _)) in open.iter().enumerate() {
        starting.entry(a).or_default().push(index);
    }
    let grid = EdgeGrid::new(&mesh.points, &open, limit);
    // For each open edge, the unit direction from it into its own triangle,
    // in the triangle's plane. A crack's far side lies the other way.
    let inward: Vec<Vector3> = open
        .iter()
        .map(|&(triangle, side, _, _)| inward(mesh, triangle, side))
        .collect();
    // Where both sides sample one curve, their chords cross and every other
    // lens of the crack lies slightly inside; allow that much.
    let outside = |point: Vector3, edge: usize| {
        (point - mesh.points[open[edge].2]).dot(&inward[edge]) <= limit * 0.05
    };
    // The nearest point on an open edge across from `point`: (edge, point).
    let nearest_across = |point: Vector3, own: usize| -> Option<(usize, Vector3)> {
        let (_, _, a, b) = open[own];
        let direction = mesh.points[b] - mesh.points[a];
        let mut best: Option<(f64, usize, Vector3)> = None;
        grid.search(point, |index| {
            let found = best.map_or(f64::INFINITY, |(d, _, _)| d);
            let (_, _, c, d) = open[index];
            if index == own || c == a || c == b || d == a || d == b {
                return found;
            }
            let (pc, pd) = (mesh.points[c], mesh.points[d]);
            if (pd - pc).dot(&direction) >= 0.0 {
                return found;
            }
            let (t, distance) = segment_projection(point, pc, pd);
            let across = pc + (pd - pc) * t;
            // Each side must lie outside the other's triangle, or the bridge
            // would fold over surface that is already there.
            if distance <= limit
                && distance < found
                && outside(across, own)
                && outside(point, index)
            {
                best = Some((distance, index, across));
                return distance;
            }
            found
        });
        best.map(|(_, index, point)| (index, point))
    };
    // The far side of each open edge, for both its ends.
    /// A vertex on the far side: its index and point.
    type FarSide = (usize, Vector3);
    let across: Vec<Option<(FarSide, FarSide)>> = open
        .iter()
        .enumerate()
        .map(|(index, &(_, _, a, b))| {
            Some((
                nearest_across(mesh.points[a], index)?,
                nearest_across(mesh.points[b], index)?,
            ))
        })
        .collect();
    // Bridge in chain order. A bridge claims the far edges it reaches, which
    // leaves that stretch of the crack to it.
    let mut sequence: Vec<usize> = (0..open.len()).collect();
    sequence.sort_unstable_by_key(|&index| order[index]);
    let mut claimed = vec![false; open.len()];
    let mut added = Vec::new();
    let mut covered = 0;
    for index in sequence {
        let (triangle, side, a, b) = open[index];
        let Some(((ea, qa), (eb, qb))) = across[index] else {
            continue;
        };
        if claimed[index] {
            covered += 1;
            continue;
        }
        claimed[ea] = true;
        claimed[eb] = true;
        // The far side runs from b's end to a's end: walk it from qb's edge
        // to qa's edge to collect the samples in between.
        let mut between = Vec::new();
        let mut walked = Vec::new();
        let mut edge = eb;
        while edge != ea && walked.len() < 64 {
            let end = open[edge].3;
            let Some(&[after]) = starting.get(&end).map(Vec::as_slice) else {
                break;
            };
            between.push(mesh.points[end]);
            walked.push(after);
            edge = after;
        }
        if edge == ea {
            for &edge in &walked {
                claimed[edge] = true;
            }
        } else {
            between.clear();
        }
        between.reverse();
        let mut far = vec![qa];
        far.extend(between);
        far.push(qb);
        let (pa, pb) = (mesh.points[a], mesh.points[b]);
        let corner = mesh.normals[triangle];
        let (na, nb) = (corner[side], corner[(side + 1) % 3]);
        // The fan holds the edge b -> a, against its own triangle.
        let mut fan = vec![([pb, pa, far[0]], [nb, na, na])];
        for pair in far.windows(2) {
            fan.push(([pb, pair[0], pair[1]], [nb, nb, nb]));
        }
        let own = mesh.triangles[triangle].map(|v| mesh.points[v]);
        let facing = (own[1] - own[0]).cross(&(own[2] - own[0]));
        let mut pushed = false;
        for (points, normals) in fan {
            let normal = (points[1] - points[0]).cross(&(points[2] - points[0]));
            let area = normal.length();
            let longest = (0..3)
                .map(|k| (points[(k + 1) % 3] - points[k]).length_squared())
                .fold(0.0f64, f64::max);
            // A triangle facing away from its own side folds back over the
            // surface (the far samples turn back): leave it out.
            if area > longest * 1e-9 && normal.dot(&facing) > 0.0 {
                added.push((points, normals));
                pushed = true;
            }
        }
        if pushed {
            covered += 1;
        }
    }
    for (points, normals) in added {
        let ids = points.map(|point| {
            mesh.points.push(point);
            mesh.points.len() - 1
        });
        mesh.triangles.push(ids);
        mesh.normals.push(normals);
    }
    covered
}

/// Ear-clip each hole whose new edges all fit within `limit`. Loops that lie
/// inside their own triangles (face outlines) and loops of more than 1024
/// points are left alone.
fn fill_holes(mesh: &mut Mesh, limit: f64) -> usize {
    let open = mesh.open_edges();
    // The hole runs against its neighbours: edge a->b is walked b->a.
    let mut next: HashMap<usize, Vec<usize>> = HashMap::new();
    for &(_, _, a, b) in &open {
        next.entry(b).or_default().push(a);
    }
    let mut walked: HashMap<(usize, usize), bool> = HashMap::new();
    let mut loops: Vec<Vec<usize>> = Vec::new();
    let mut starts: Vec<usize> = next.keys().copied().collect();
    starts.sort_unstable();
    for start in starts {
        while let Some(&first) = next[&start]
            .iter()
            .find(|&&to| !walked.contains_key(&(start, to)))
        {
            walked.insert((start, first), true);
            let mut ring = vec![start];
            let mut current = first;
            while current != start && ring.len() <= open.len() {
                ring.push(current);
                let Some(&to) = next.get(&current).and_then(|list| {
                    list.iter()
                        .find(|&&to| !walked.contains_key(&(current, to)))
                }) else {
                    break;
                };
                walked.insert((current, to), true);
                current = to;
            }
            if current == start && ring.len() >= 3 {
                loops.push(ring);
            }
        }
    }
    let own: HashMap<(usize, usize), (usize, usize)> = open
        .iter()
        .map(|&(triangle, side, a, b)| ((a, b), (triangle, side)))
        .collect();
    let mut filled = 0;
    for mut ring in loops {
        // The outline of a face is a loop too, walked the same way. A hole
        // lies outside the triangles along it; a face lies inside them.
        let n = ring.len();
        if n > 1024 {
            continue;
        }
        let centre = ring
            .iter()
            .fold(Vector3::ZERO, |sum, &v| sum + mesh.points[v])
            * (1.0 / n as f64);
        let outside = (0..n)
            .filter(|&i| {
                let (u, w) = (ring[i], ring[(i + 1) % n]);
                let Some(&(triangle, side)) = own.get(&(w, u)) else {
                    return false;
                };
                (centre - mesh.points[w]).dot(&inward(mesh, triangle, side)) <= 0.0
            })
            .count();
        if outside * 2 <= n {
            continue;
        }
        let mut added: Vec<[usize; 3]> = Vec::new();
        let mut ok = true;
        while ring.len() > 3 {
            let n = ring.len();
            let (best, diagonal) = (0..n)
                .map(|i| {
                    let (p, q) = (ring[(i + n - 1) % n], ring[(i + 1) % n]);
                    (i, (mesh.points[q] - mesh.points[p]).length())
                })
                .min_by(|x, y| x.1.total_cmp(&y.1))
                .unwrap();
            if diagonal > limit {
                ok = false;
                break;
            }
            added.push([ring[(best + n - 1) % n], ring[best], ring[(best + 1) % n]]);
            ring.remove(best);
        }
        if !ok {
            continue;
        }
        added.push([ring[0], ring[1], ring[2]]);
        for triangle in added {
            let corners = triangle.map(|v| mesh.points[v]);
            let normal = (corners[1] - corners[0]).cross(&(corners[2] - corners[0]));
            let normal = if normal.length_squared() > 1e-30 {
                normal.normalize()
            } else {
                Vector3::UNIT_Z
            };
            mesh.triangles.push(triangle);
            mesh.normals.push([normal; 3]);
        }
        filled += 1;
    }
    filled
}
