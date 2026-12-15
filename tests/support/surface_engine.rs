// A surface engine for the tests only: the codec builds no surfaces
// itself. It triangulates a surface's points (Delaunay, Bowyer-Watson)
// inside four corners 100 units outside them, the corner triangles
// hidden; lines add their vertices as points, raising and deleting a
// vertex apply, other definitions and overlays are not built. It is
// included (`include!`) in a module that brings the codec's names into
// scope.

pub struct TestEngine;

pub static TEST_ENGINE: TestEngine = TestEngine;

fn orient(a: Vector3, b: Vector3, c: Vector3) -> f64 {
    (b.x - a.x) * (c.y - a.y) - (b.y - a.y) * (c.x - a.x)
}

fn in_circle(a: Vector3, b: Vector3, c: Vector3, p: Vector3) -> bool {
    let (ax, ay, bx, by, cx, cy) = (a.x - p.x, a.y - p.y, b.x - p.x, b.y - p.y, c.x - p.x, c.y - p.y);
    (ax * ax + ay * ay) * (bx * cy - cx * by) - (bx * bx + by * by) * (ax * cy - cx * ay) + (cx * cx + cy * cy) * (ax * by - bx * ay) > 0.0
}

/// The stored triangulation of `points` (distinct in plan).
pub fn triangulate(points: &[Vector3]) -> Triangulation {
    let (mut lo, mut hi) = (points[0], points[0]);
    for p in points {
        lo = Vector3::new(lo.x.min(p.x), lo.y.min(p.y), 0.0);
        hi = Vector3::new(hi.x.max(p.x), hi.y.max(p.y), 0.0);
    }
    let corner = |x: f64, y: f64| {
        let near = points.iter().min_by(|a, b| ((a.x - x).powi(2) + (a.y - y).powi(2)).total_cmp(&((b.x - x).powi(2) + (b.y - y).powi(2)))).unwrap();
        Vector3::new(x, y, near.z)
    };
    let m = 100.0;
    let mut vertices = vec![corner(lo.x - m, lo.y - m), corner(hi.x + m, lo.y - m), corner(hi.x + m, hi.y + m), corner(lo.x - m, hi.y + m)];
    let mut triangles: Vec<[usize; 3]> = vec![[0, 1, 2], [0, 2, 3]];
    for p in points {
        let i = vertices.len();
        vertices.push(*p);
        let (bad, keep): (Vec<[usize; 3]>, Vec<[usize; 3]>) = triangles.into_iter().partition(|&[a, b, c]| in_circle(vertices[a], vertices[b], vertices[c], *p));
        let edges: Vec<(usize, usize)> = bad.iter().flat_map(|&[a, b, c]| [(a, b), (b, c), (c, a)]).collect();
        triangles = keep;
        for &(a, b) in &edges {
            if !edges.contains(&(b, a)) {
                triangles.push([a, b, i]);
            }
        }
    }
    Triangulation { vertices, triangles }
}

impl SurfaceEngine for TestEngine {
    fn build(&self, definitions: &[TinDefinition], _: TinCrossingElevation, pasted: &[Vec<Vec<[Vector3; 3]>>], _: f64) -> Option<(Triangulation, Vec<bool>)> {
        let mut points: Vec<Vector3> = Vec::new();
        for d in definitions {
            match &d.operation {
                TinOperation::AddPoints(p) | TinOperation::DrawingObjects { points: p, .. } => points.extend(p),
                TinOperation::Breaklines(_, l) | TinOperation::Contours(l) => points.extend(l.polylines.iter().flatten()),
                TinOperation::AddVertex(p) => points.push(*p),
                TinOperation::Raise(d) => points.iter_mut().for_each(|p| p.z += d),
                TinOperation::DeleteVertex(at) => points.retain(|p| p.x != at.x || p.y != at.y),
                _ => {}
            }
        }
        points.extend(pasted.iter().flatten().flatten().flatten());
        let mut seen = std::collections::HashSet::new();
        points.retain(|p| seen.insert((p.x.to_bits(), p.y.to_bits())));
        if points.len() < 3 || points.windows(3).all(|w| orient(w[0], w[1], w[2]) == 0.0) && points.iter().all(|p| orient(points[0], points[1], *p) == 0.0) {
            return None;
        }
        let tin = triangulate(&points);
        let hidden = tin.triangles.iter().map(|t| t.iter().any(|v| *v < 4)).collect();
        Some((tin, hidden))
    }

    fn overlay(&self, _: &[Vec<[Vector3; 3]>], _: MergeKeep, _: f64) -> Result<Overlay, String> {
        Err("the test engine does not overlay surfaces".into())
    }

    fn volume_overlay(&self, _: &[[Vector3; 3]], _: &[[Vector3; 3]], _: f64, _: &[(TinBoundaryType, Vec<Vec<Vector3>>)]) -> Result<Overlay, String> {
        Err("the test engine does not overlay surfaces".into())
    }

    fn grid_volume(&self, _: Vec<[Vector3; 3]>, _: Vec<[Vector3; 3]>, _: Vector2, _: f64) -> Result<GridNodes, String> {
        Err("the test engine does not compare surfaces".into())
    }
}
