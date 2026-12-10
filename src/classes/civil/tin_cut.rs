//! A line cut against a TIN's triangles: the section of the surface along
//! the line, as runs of (chainage, elevation) points.
//!
//! The line is taken in plan. A run has a point at every triangle edge the
//! line crosses and at every bend of the line, so the straight piece
//! between two points lies on one triangle (one grade). A run ends where
//! the line leaves the drawn triangles (the surface's edge, or a hole of
//! hidden triangles) and the next starts where it comes back.

use super::tin::TinSurface;
use crate::error::DxfError;
use crate::types::{Vector2, Vector3};

/// A point of a section: the plan chainage along the line from its first
/// point, and the point on the surface (`position.z` is the elevation).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SectionPoint {
    pub chainage: f64,
    pub position: Vector3,
}

/// The section of the triangles `triangles` (indices into `vertices`)
/// along the plan polyline `line`; only the triangles whose `drawn` flag
/// is set count as surface.
pub fn cut_triangles(vertices: &[Vector3], triangles: &[[usize; 3]], drawn: &[bool], line: &[Vector2]) -> Result<Vec<Vec<SectionPoint>>, DxfError> {
    let _ = (vertices, triangles, drawn, line);
    Ok(Vec::new())
}

impl TinSurface {
    /// The section of the drawn surface along the plan polyline `line`
    /// (see [`cut_triangles`]).
    pub fn cut(&self, line: &[Vector2]) -> Result<Vec<Vec<SectionPoint>>, DxfError> {
        let _ = line;
        Ok(Vec::new())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::classes::civil::add_tin_surface_from_triangles;
    use crate::entities::{EntityType, ExtendedEntityData};
    use crate::CadDocument;

    /// Near the origin and at survey coordinates.
    const PLACES: [(f64, f64); 2] = [(0.0, 0.0), (500_000.0, 6_000_000.0)];

    fn v3(o: (f64, f64), x: f64, y: f64, z: f64) -> Vector3 {
        Vector3::new(o.0 + x, o.1 + y, z)
    }

    fn v2(o: (f64, f64), x: f64, y: f64) -> Vector2 {
        Vector2::new(o.0 + x, o.1 + y)
    }

    /// Each run as (chainage, x, y, z) with x and y back from `o`.
    fn plain(runs: &[Vec<SectionPoint>], o: (f64, f64)) -> Vec<Vec<[f64; 4]>> {
        runs.iter().map(|r| r.iter().map(|p| [p.chainage, p.position.x - o.0, p.position.y - o.1, p.position.z]).collect()).collect()
    }

    fn assert_runs(runs: &[Vec<SectionPoint>], o: (f64, f64), expected: &[&[[f64; 4]]]) {
        let got = plain(runs, o);
        let ok = got.len() == expected.len()
            && got.iter().zip(expected).all(|(g, e)| g.len() == e.len() && g.iter().zip(e.iter()).all(|(p, q)| p.iter().zip(q).all(|(a, b)| (a - b).abs() < 1e-6)));
        assert!(ok, "at {o:?}\n got      {got:?}\n expected {expected:?}");
    }

    /// The grade of each piece of a run.
    fn grades(run: &[SectionPoint]) -> Vec<f64> {
        run.windows(2).map(|w| (w[1].position.z - w[0].position.z) / (w[1].chainage - w[0].chainage)).collect()
    }

    /// A grid of 10 m squares, `columns` × `rows`, each split along its
    /// rising diagonal, at `z(x, y)`; `skip(column, row)` leaves a square
    /// out, `hide(column, row)` hides it.
    fn squares(o: (f64, f64), columns: usize, rows: usize, z: impl Fn(f64, f64) -> f64, skip: impl Fn(usize, usize) -> bool, hide: impl Fn(usize, usize) -> bool) -> (Vec<Vector3>, Vec<[usize; 3]>, Vec<bool>) {
        let mut vertices = Vec::new();
        for r in 0..=rows {
            for c in 0..=columns {
                let (x, y) = (10.0 * c as f64, 10.0 * r as f64);
                vertices.push(v3(o, x, y, z(x, y)));
            }
        }
        let at = |c: usize, r: usize| r * (columns + 1) + c;
        let (mut triangles, mut drawn) = (Vec::new(), Vec::new());
        for r in 0..rows {
            for c in 0..columns {
                if skip(c, r) {
                    continue;
                }
                triangles.push([at(c, r), at(c + 1, r), at(c + 1, r + 1)]);
                triangles.push([at(c, r), at(c + 1, r + 1), at(c, r + 1)]);
                drawn.extend([!hide(c, r); 2]);
            }
        }
        (vertices, triangles, drawn)
    }

    #[test]
    fn two_planes_break_at_the_ridge() {
        for o in PLACES {
            // Rising at 5 % to a ridge at x = 40 (z 12), falling at 10 % after.
            let z = |x: f64| if x <= 40.0 { 10.0 + 0.05 * x } else { 12.0 - 0.1 * (x - 40.0) };
            let vertices = [(0.0, 0.0), (40.0, 0.0), (100.0, 0.0), (0.0, 100.0), (40.0, 100.0), (100.0, 100.0)].map(|(x, y)| v3(o, x, y, z(x)));
            let triangles = [[0, 1, 4], [0, 4, 3], [1, 2, 5], [1, 5, 4]];
            let runs = cut_triangles(&vertices, &triangles, &[true; 4], &[v2(o, 10.0, 30.0), v2(o, 90.0, 30.0)]).unwrap();
            // The diagonals cross y = 30 at x = 12 and x = 58.
            assert_runs(&runs, o, &[&[[0.0, 10.0, 30.0, 10.5], [2.0, 12.0, 30.0, 10.6], [30.0, 40.0, 30.0, 12.0], [48.0, 58.0, 30.0, 10.2], [80.0, 90.0, 30.0, 7.0]]]);
            let g = grades(&runs[0]);
            assert!([0.05, 0.05, -0.1, -0.1].iter().zip(&g).all(|(a, b)| (a - b).abs() < 1e-9), "{g:?}");
        }
    }

    /// A pyramid 20 m high on a 100 m square base centred on (0, 0).
    fn pyramid(o: (f64, f64)) -> (Vec<Vector3>, Vec<[usize; 3]>) {
        let v = vec![v3(o, -50.0, -50.0, 0.0), v3(o, 50.0, -50.0, 0.0), v3(o, 50.0, 50.0, 0.0), v3(o, -50.0, 50.0, 0.0), v3(o, 0.0, 0.0, 20.0)];
        (v, vec![[0, 1, 4], [1, 2, 4], [2, 3, 4], [3, 0, 4]])
    }

    #[test]
    fn a_pyramid_breaks_at_its_edges_with_its_grades() {
        for o in PLACES {
            let (v, t) = pyramid(o);
            let runs = cut_triangles(&v, &t, &[true; 4], &[v2(o, -50.0, -20.0), v2(o, 50.0, -20.0)]).unwrap();
            assert_runs(&runs, o, &[&[[0.0, -50.0, -20.0, 0.0], [30.0, -20.0, -20.0, 12.0], [70.0, 20.0, -20.0, 12.0], [100.0, 50.0, -20.0, 0.0]]]);
            let g = grades(&runs[0]);
            assert!([0.4, 0.0, -0.4].iter().zip(&g).all(|(a, b)| (a - b).abs() < 1e-9), "{g:?}");
        }
    }

    #[test]
    fn a_line_along_edges_and_through_the_apex_has_no_doubled_point() {
        for o in PLACES {
            let (v, t) = pyramid(o);
            let runs = cut_triangles(&v, &t, &[true; 4], &[v2(o, -50.0, -50.0), v2(o, 50.0, 50.0)]).unwrap();
            let d = 100.0 * 2f64.sqrt();
            assert_runs(&runs, o, &[&[[0.0, -50.0, -50.0, 0.0], [d / 2.0, 0.0, 0.0, 20.0], [d, 50.0, 50.0, 0.0]]]);
        }
    }

    #[test]
    fn a_bend_keeps_its_point_and_the_run_goes_on() {
        for o in PLACES {
            let (v, t) = pyramid(o);
            // In the south face to (0, -30), then north up its axis to the apex.
            let runs = cut_triangles(&v, &t, &[true; 4], &[v2(o, -10.0, -30.0), v2(o, 0.0, -30.0), v2(o, 0.0, 0.0)]).unwrap();
            assert_runs(&runs, o, &[&[[0.0, -10.0, -30.0, 8.0], [10.0, 0.0, -30.0, 8.0], [40.0, 0.0, 0.0, 20.0]]]);
        }
    }

    #[test]
    fn a_hole_breaks_the_line() {
        for o in PLACES {
            let z = |x: f64, y: f64| 1.0 + 0.01 * x + 0.02 * y;
            let (v, t, drawn) = squares(o, 3, 3, z, |_, _| false, |c, r| c == 1 && r == 1);
            let runs = cut_triangles(&v, &t, &drawn, &[v2(o, 2.0, 15.0), v2(o, 28.0, 15.0)]).unwrap();
            // The diagonals cross y = 15 at x = 5, 15 (in the hole) and 25.
            let p = |c: f64, x: f64| [c, x, 15.0, z(x, 15.0)];
            assert_runs(&runs, o, &[&[p(0.0, 2.0), p(3.0, 5.0), p(8.0, 10.0)], &[p(18.0, 20.0), p(23.0, 25.0), p(26.0, 28.0)]]);
        }
    }

    #[test]
    fn a_line_leaving_and_reentering_the_surface_gives_two_runs() {
        for o in PLACES {
            let z = |x: f64, y: f64| 5.0 - 0.03 * x + 0.01 * y;
            // A U: the middle square of the top row is not there at all.
            let (v, t, drawn) = squares(o, 3, 2, z, |c, r| c == 1 && r == 1, |_, _| false);
            // Starting and ending off the surface.
            let runs = cut_triangles(&v, &t, &drawn, &[v2(o, -5.0, 15.0), v2(o, 35.0, 15.0)]).unwrap();
            let p = |c: f64, x: f64| [c, x, 15.0, z(x, 15.0)];
            assert_runs(&runs, o, &[&[p(5.0, 0.0), p(10.0, 5.0), p(15.0, 10.0)], &[p(25.0, 20.0), p(30.0, 25.0), p(35.0, 30.0)]]);
        }
    }

    #[test]
    fn a_line_off_the_surface_gives_no_run() {
        for o in PLACES {
            let (v, t) = pyramid(o);
            let runs = cut_triangles(&v, &t, &[true; 4], &[v2(o, 60.0, -60.0), v2(o, 60.0, 60.0)]).unwrap();
            assert!(runs.is_empty(), "{runs:?}");
        }
    }

    #[test]
    fn a_surface_in_a_drawing_is_cut_through_its_hole() {
        for o in PLACES {
            let z = |x: f64, y: f64| 1.0 + 0.01 * x + 0.02 * y;
            let (v, t, drawn) = squares(o, 3, 3, z, |_, _| false, |c, r| c == 1 && r == 1);
            let hidden: Vec<bool> = drawn.iter().map(|d| !d).collect();
            let mut doc = CadDocument::new();
            let h = add_tin_surface_from_triangles(&mut doc, "S", &v, &t, &hidden, None).unwrap();
            let Some(EntityType::Extended(x)) = doc.get_entity(h) else { panic!("no surface") };
            let ExtendedEntityData::Arch(a) = &x.data else { panic!("not a surface") };
            let runs = a.tin_surface().unwrap().cut(&[v2(o, -5.0, 15.0), v2(o, 35.0, 15.0)]).unwrap();
            let p = |c: f64, x: f64| [c, x, 15.0, z(x, 15.0)];
            assert_runs(&runs, o, &[&[p(5.0, 0.0), p(10.0, 5.0), p(15.0, 10.0)], &[p(25.0, 20.0), p(30.0, 25.0), p(35.0, 30.0)]]);
        }
    }

    #[test]
    fn a_line_through_a_vertex_beside_thin_triangles_has_no_gap() {
        for o in PLACES {
            // Two triangles whose lower edges run 0.1 µm from the line, which
            // passes exactly through the vertex where they meet.
            let v = vec![v3(o, 0.0, 0.0, 1.0), v3(o, 10.0, 1e-7, 2.0), v3(o, 10.0, 10.0, 3.0), v3(o, 20.0, 0.0, 4.0)];
            let t = vec![[0, 1, 2], [1, 3, 2]];
            let runs = cut_triangles(&v, &t, &[true; 2], &[v2(o, 1.0, 1e-7), v2(o, 19.0, 1e-7)]).unwrap();
            assert_eq!(runs.len(), 1, "{:?}", plain(&runs, o));
            let r = &runs[0];
            assert!((r[0].chainage).abs() < 1e-9 && (r[r.len() - 1].chainage - 18.0).abs() < 1e-6, "{:?}", plain(&runs, o));
            assert!(r.windows(2).all(|w| w[1].chainage > w[0].chainage), "{:?}", plain(&runs, o));
        }
    }
}
