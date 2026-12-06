//! Merging TIN surfaces: the lower (or higher) of two or more surfaces
//! everywhere, as one static TIN surface.

use super::support::*;
use super::tin::add_tin_surface_from_triangles;
use crate::error::DxfError;
use crate::types::{Handle, Vector3};
use crate::CadDocument;

/// Which elevation a merge keeps where surfaces overlap.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MergeKeep {
    /// The lowest surface.
    Minimum,
    /// The highest surface.
    Maximum,
}

/// Adds a TIN surface that is the lowest (or highest) of `surfaces`.
pub fn add_tin_surface_merged(doc: &mut CadDocument, name: &str, surfaces: &[Handle], keep: MergeKeep, layer: Option<&str>) -> Result<Handle, DxfError> {
    let _ = (doc, name, surfaces, keep, layer, add_tin_surface_from_triangles as fn(_, _, _, _, _, _) -> _, Vector3::new(0.0, 0.0, 0.0));
    Err(invalid("not yet"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::super::tin::tests::drawing;
    use crate::entities::{EntityType, ExtendedEntityData};

    /// A surface from points and counter-clockwise triangles, all drawn.
    fn surface(doc: &mut CadDocument, name: &str, v: &[Vector3], t: &[[usize; 3]]) -> Handle {
        add_tin_surface_from_triangles(doc, name, v, t, &vec![false; t.len()], None).unwrap()
    }

    /// A square from `(x0, y0)` to `(x1, y1)` (two triangles), at `z(x, y)`.
    fn square(doc: &mut CadDocument, name: &str, (x0, y0): (f64, f64), (x1, y1): (f64, f64), z: impl Fn(f64, f64) -> f64) -> Handle {
        let v = [(x0, y0), (x1, y0), (x1, y1), (x0, y1)].map(|(x, y)| Vector3::new(x, y, z(x, y)));
        surface(doc, name, &v, &[[0, 1, 2], [0, 2, 3]])
    }

    /// The drawn triangles of a surface in the drawing.
    fn drawn(doc: &CadDocument, h: Handle) -> Vec<[Vector3; 3]> {
        let Some(EntityType::Extended(x)) = doc.get_entity(h) else { panic!("no surface") };
        let ExtendedEntityData::Arch(a) = &x.data else { panic!("not a surface") };
        a.tin_surface().unwrap().visible_triangles().collect()
    }

    /// Elevation of drawn triangles at a plan point; `None` off them.
    fn elevation(tris: &[[Vector3; 3]], x: f64, y: f64) -> Option<f64> {
        tris.iter().find_map(|[a, b, c]| {
            let d = (b.y - c.y) * (a.x - c.x) + (c.x - b.x) * (a.y - c.y);
            let l1 = ((b.y - c.y) * (x - c.x) + (c.x - b.x) * (y - c.y)) / d;
            let l2 = ((c.y - a.y) * (x - c.x) + (a.x - c.x) * (y - c.y)) / d;
            let l3 = 1.0 - l1 - l2;
            (l1 >= -1e-9 && l2 >= -1e-9 && l3 >= -1e-9).then(|| l1 * a.z + l2 * b.z + l3 * c.z)
        })
    }

    fn plan_area(tris: &[[Vector3; 3]]) -> f64 {
        tris.iter().map(|[a, b, c]| ((b.x - a.x) * (c.y - a.y) - (b.y - a.y) * (c.x - a.x)) / 2.0).sum()
    }

    /// Every drawn triangle is counter-clockwise, and the merged surface
    /// matches `expected` (None = no surface) on a fine grid of points
    /// over `(x0, y0)`-`(x1, y1)`, edges and corners included.
    fn assert_matches(tris: &[[Vector3; 3]], (x0, y0): (f64, f64), (x1, y1): (f64, f64), expected: impl Fn(f64, f64) -> Option<f64>) {
        for [a, b, c] in tris {
            assert!((b.x - a.x) * (c.y - a.y) - (b.y - a.y) * (c.x - a.x) > 0.0, "a clockwise or flat triangle");
        }
        let n = 40;
        for i in 0..=n {
            for j in 0..=n {
                let (x, y) = (x0 + (x1 - x0) * i as f64 / n as f64, y0 + (y1 - y0) * j as f64 / n as f64);
                match (elevation(tris, x, y), expected(x, y)) {
                    (Some(z), Some(e)) => assert!((z - e).abs() < 1e-7, "at ({x}, {y}): {z}, expected {e}"),
                    (None, None) => {}
                    (got, e) => panic!("at ({x}, {y}): {got:?}, expected {e:?}"),
                }
            }
        }
    }

    /// Two planes that cross along x = 5: the lower of them is a ridge
    /// (min(x, 10 - x)), the higher a valley, each exact, with the crease
    /// on the crossing line. At map coordinates, so the cutting keeps its
    /// precision far from the origin.
    #[test]
    fn crossing_planes_make_a_ridge_and_a_valley() {
        let (e, n) = (502_000.0, 6_950_000.0);
        let mut doc = drawing();
        let a = square(&mut doc, "A", (e, n), (e + 10.0, n + 10.0), |x, _| x - e);
        let b = square(&mut doc, "B", (e, n), (e + 10.0, n + 10.0), |x, _| 10.0 - (x - e));
        let low = add_tin_surface_merged(&mut doc, "LOW", &[a, b], MergeKeep::Minimum, None).unwrap();
        let high = add_tin_surface_merged(&mut doc, "HIGH", &[a, b], MergeKeep::Maximum, None).unwrap();
        let (low, high) = (drawn(&doc, low), drawn(&doc, high));
        assert_matches(&low, (e, n), (e + 10.0, n + 10.0), |x, _| Some((x - e).min(10.0 - (x - e))));
        assert_matches(&high, (e, n), (e + 10.0, n + 10.0), |x, _| Some((x - e).max(10.0 - (x - e))));
        assert!((plan_area(&low) - 100.0).abs() < 1e-6);
        assert!((plan_area(&high) - 100.0).abs() < 1e-6);
    }

    /// Surfaces that only partly overlap: each is kept where it is alone,
    /// the lower where both are, and the merged surface covers both.
    #[test]
    fn partly_overlapping_surfaces_keep_each_alone() {
        let mut doc = drawing();
        let a = square(&mut doc, "A", (0.0, 0.0), (10.0, 10.0), |_, _| 1.0);
        let b = square(&mut doc, "B", (5.0, 5.0), (15.0, 15.0), |_, _| 2.0);
        let h = add_tin_surface_merged(&mut doc, "M", &[a, b], MergeKeep::Minimum, None).unwrap();
        let tris = drawn(&doc, h);
        let inside = |x: f64, y: f64, lo: f64, hi: f64| (lo..=hi).contains(&x) && (lo..=hi).contains(&y);
        assert_matches(&tris, (0.0, 0.0), (15.0, 15.0), |x, y| {
            if inside(x, y, 0.0, 10.0) {
                Some(1.0)
            } else if inside(x, y, 5.0, 15.0) {
                Some(2.0)
            } else {
                None
            }
        });
        assert!((plan_area(&tris) - 175.0).abs() < 1e-6);
    }

    /// A 10 x 10 square at elevation 5 with a hole from 4 to 6: eight
    /// triangles around the hole.
    fn holed(doc: &mut CadDocument) -> Handle {
        let mut v: Vec<Vector3> = [(0.0, 0.0), (10.0, 0.0), (10.0, 10.0), (0.0, 10.0)].iter().map(|(x, y)| Vector3::new(*x, *y, 5.0)).collect();
        v.extend([(4.0, 4.0), (6.0, 4.0), (6.0, 6.0), (4.0, 6.0)].iter().map(|(x, y)| Vector3::new(*x, *y, 5.0)));
        let t = [[0, 1, 5], [0, 5, 4], [1, 2, 6], [1, 6, 5], [2, 3, 7], [2, 7, 6], [3, 0, 4], [3, 4, 7]];
        surface(doc, "HOLED", &v, &t)
    }

    /// A hole in one surface is filled by the other where the other
    /// covers it, and stays a hole where it does not.
    #[test]
    fn a_hole_is_filled_only_where_the_other_surface_is() {
        let mut doc = drawing();
        let a = holed(&mut doc);
        let b = square(&mut doc, "B", (2.0, 2.0), (8.0, 5.0), |x, _| x);
        let h = add_tin_surface_merged(&mut doc, "M", &[a, b], MergeKeep::Maximum, None).unwrap();
        let tris = drawn(&doc, h);
        let in_hole = |x: f64, y: f64| x > 4.0 && x < 6.0 && y > 4.0 && y < 6.0;
        let in_b = |x: f64, y: f64| (2.0..=8.0).contains(&x) && (2.0..=5.0).contains(&y);
        assert_matches(&tris, (0.0, 0.0), (10.0, 10.0), |x, y| match (in_hole(x, y), in_b(x, y)) {
            (true, true) => Some(x),
            (true, false) => None,
            (false, true) => Some(x.max(5.0)),
            (false, false) => Some(5.0),
        });
        // The hole's lower fifth (y 4 to 5) is filled.
        assert!((plan_area(&tris) - 98.0).abs() < 1e-6);
    }

    /// The lowest of three surfaces in one step.
    #[test]
    fn the_lowest_of_three_surfaces() {
        let mut doc = drawing();
        let a = square(&mut doc, "A", (0.0, 0.0), (10.0, 10.0), |x, _| x);
        let b = square(&mut doc, "B", (0.0, 0.0), (10.0, 10.0), |x, _| 10.0 - x);
        let c = square(&mut doc, "C", (0.0, 0.0), (10.0, 10.0), |_, y| 1.0 + y / 4.0);
        let h = add_tin_surface_merged(&mut doc, "M", &[a, b, c], MergeKeep::Minimum, None).unwrap();
        assert_matches(&drawn(&doc, h), (0.0, 0.0), (10.0, 10.0), |x, y| Some(x.min(10.0 - x).min(1.0 + y / 4.0)));
    }

    /// A pyramid (apex 10 at the middle of a 10 x 10 square) against a
    /// plane at 4: the lower is the pyramid cut flat at 4, the higher the
    /// plane with the pyramid's top standing out of it.
    #[test]
    fn a_pyramid_against_a_plane() {
        let mut doc = drawing();
        let v = [Vector3::new(0.0, 0.0, 0.0), Vector3::new(10.0, 0.0, 0.0), Vector3::new(10.0, 10.0, 0.0), Vector3::new(0.0, 10.0, 0.0), Vector3::new(5.0, 5.0, 10.0)];
        let pyramid = surface(&mut doc, "P", &v, &[[0, 1, 4], [1, 2, 4], [2, 3, 4], [3, 0, 4]]);
        let plane = square(&mut doc, "F", (0.0, 0.0), (10.0, 10.0), |_, _| 4.0);
        let p = |x: f64, y: f64| 10.0 * (1.0 - (x - 5.0).abs().max((y - 5.0).abs()) / 5.0);
        for (keep, f) in [(MergeKeep::Minimum, f64::min as fn(f64, f64) -> f64), (MergeKeep::Maximum, f64::max)] {
            let h = add_tin_surface_merged(&mut doc, "M", &[pyramid, plane], keep, None).unwrap();
            assert_matches(&drawn(&doc, h), (0.0, 0.0), (10.0, 10.0), |x, y| Some(f(p(x, y), 4.0)));
        }
    }

    /// The merged surface reads back from a saved drawing unchanged.
    #[test]
    fn a_merged_surface_round_trips() {
        use crate::io::dwg::{DwgReader, DwgWriter};
        let mut doc = drawing();
        let a = square(&mut doc, "A", (0.0, 0.0), (10.0, 10.0), |x, _| x);
        let b = square(&mut doc, "B", (3.0, -2.0), (13.0, 8.0), |_, y| 6.0 - y);
        let h = add_tin_surface_merged(&mut doc, "M", &[a, b], MergeKeep::Minimum, None).unwrap();
        let path = std::env::temp_dir().join(format!("civil-merge-{}.dwg", std::process::id()));
        DwgWriter::write_to_file(&path, &doc).unwrap();
        let back = DwgReader::from_file(&path).unwrap().read().unwrap();
        let _ = std::fs::remove_file(&path);
        assert_eq!(drawn(&back, h), drawn(&doc, h));
    }

    /// Fewer than two surfaces, a surface given twice, or a handle that is
    /// not a surface: refused.
    #[test]
    fn bad_sources_are_refused() {
        let mut doc = drawing();
        let a = square(&mut doc, "A", (0.0, 0.0), (10.0, 10.0), |_, _| 1.0);
        let b = square(&mut doc, "B", (0.0, 0.0), (10.0, 10.0), |_, _| 2.0);
        let nothing = doc.allocate_handle();
        assert!(add_tin_surface_merged(&mut doc, "M", &[a], MergeKeep::Minimum, None).is_err());
        assert!(add_tin_surface_merged(&mut doc, "M", &[a, a], MergeKeep::Minimum, None).is_err());
        assert!(add_tin_surface_merged(&mut doc, "M", &[a, nothing], MergeKeep::Minimum, None).is_err());
        assert!(add_tin_surface_merged(&mut doc, "M", &[a, b], MergeKeep::Minimum, None).is_ok());
    }
}
