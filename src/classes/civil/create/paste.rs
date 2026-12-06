//! Pasted surfaces (Civil 3D Paste Surface, TBC's "finish replaces
//! existing"): a surface definition that pastes another surface in. The
//! build (`tin_build::build_pasting`) overlays the surface built so far and
//! the pasted surface's drawn triangles with the exact merge
//! (`merge::overlay`, keep new): the pasted surface wins wherever it has
//! triangles, the surface before it is kept elsewhere (in the pasted
//! surface's holes too), and the step along the pasted edge is a wall
//! 1 mm wide outside it. These tests check it through
//! `add_tin_surface_with`.

use super::support::invalid;
use crate::classes::civil::TinDefinition;
use crate::error::DxfError;
use crate::types::Handle;
use crate::CadDocument;

/// Adds a composite surface: one paste definition per member, in order, so
/// the last member wins wherever it has triangles.
pub fn add_tin_surface_composite(_doc: &mut CadDocument, _name: &str, _members: &[Handle], _layer: Option<&str>) -> Result<Handle, DxfError> {
    Err(invalid("composite surfaces are not built yet"))
}

/// Replaces a surface's definitions and rebuilds it in place.
pub fn set_tin_surface_definitions(_doc: &mut CadDocument, _surface: Handle, _definitions: &[TinDefinition], _auto_rebuild: bool) -> Result<(), DxfError> {
    Err(invalid("composite surfaces are not built yet"))
}

/// Rebuilds a surface in place from its definitions.
pub fn rebuild_tin_surface(_doc: &mut CadDocument, _surface: Handle) -> Result<(), DxfError> {
    Err(invalid("composite surfaces are not built yet"))
}

/// Rebuilds the surfaces that paste `changed`.
pub fn rebuild_surfaces_pasting(_doc: &mut CadDocument, _changed: Handle) -> Result<Vec<Handle>, DxfError> {
    Err(invalid("composite surfaces are not built yet"))
}

#[cfg(test)]
mod tests {
    use super::super::tin::tests::drawing;
    use super::{add_tin_surface_composite, rebuild_surfaces_pasting, rebuild_tin_surface, set_tin_surface_definitions};
    use super::super::tin::add_tin_surface;
    use super::super::tin::{add_tin_surface_from_triangles, add_tin_surface_with};
    use crate::classes::civil::{TinDefinition, TinOperation};
    use crate::entities::{EntityType, ExtendedEntityData};
    use crate::types::{Handle, Vector3};
    use crate::CadDocument;

    /// A square from `(x0, y0)` to `(x1, y1)` (two triangles), at `z(x, y)`.
    fn square(doc: &mut CadDocument, name: &str, (x0, y0): (f64, f64), (x1, y1): (f64, f64), z: impl Fn(f64, f64) -> f64) -> Handle {
        let v = [(x0, y0), (x1, y0), (x1, y1), (x0, y1)].map(|(x, y)| Vector3::new(x, y, z(x, y)));
        add_tin_surface_from_triangles(doc, name, &v, &[[0, 1, 2], [0, 2, 3]], &[false; 2], None).unwrap()
    }

    fn paste(doc: &CadDocument, h: Handle) -> TinDefinition {
        TinDefinition { operation: TinOperation::PasteSurface, id: [0; 16], texts: vec![name(doc, h)], sources: vec![h.value()] }
    }

    fn name(doc: &CadDocument, h: Handle) -> String {
        let Some(EntityType::Extended(x)) = doc.get_entity(h) else { panic!("no surface") };
        let ExtendedEntityData::Arch(a) = &x.data else { panic!("not a surface") };
        a.surface_name().unwrap_or_default()
    }

    /// A surface of the base's points with `pasted` pasted onto it, then
    /// `more` definitions.
    fn pasted_onto(doc: &mut CadDocument, points: &[Vector3], pasted: &[Handle], more: &[TinDefinition]) -> Handle {
        let mut defs = vec![TinDefinition { operation: TinOperation::AddPoints(points.to_vec()), id: [0; 16], texts: Vec::new(), sources: Vec::new() }];
        defs.extend(pasted.iter().map(|h| paste(doc, *h)));
        defs.extend(more.iter().cloned());
        add_tin_surface_with(doc, "P", &defs, false, None).unwrap()
    }

    fn grid_points((x0, y0): (f64, f64), (x1, y1): (f64, f64), n: usize, z: impl Fn(f64, f64) -> f64) -> Vec<Vector3> {
        (0..=n)
            .flat_map(|i| (0..=n).map(move |j| (x0 + (x1 - x0) * i as f64 / n as f64, y0 + (y1 - y0) * j as f64 / n as f64)))
            .map(|(x, y)| Vector3::new(x, y, z(x, y)))
            .collect()
    }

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

    /// The plan distance from `(x, y)` to the rectangle `lo`-`hi` (0 inside).
    fn off(x: f64, y: f64, lo: (f64, f64), hi: (f64, f64)) -> f64 {
        (x - x.clamp(lo.0, hi.0)).hypot(y - y.clamp(lo.1, hi.1))
    }

    /// Checks the drawn triangles on a fine grid over `lo`-`hi`: `expected`
    /// gives the elevation (None = no surface), or `Some(NAN)` for points in
    /// the 1 mm wall, which only need to be between `wall.0` and `wall.1`.
    fn assert_matches(tris: &[[Vector3; 3]], lo: (f64, f64), hi: (f64, f64), wall: (f64, f64), expected: impl Fn(f64, f64) -> Option<f64>) {
        for [a, b, c] in tris {
            assert!((b.x - a.x) * (c.y - a.y) - (b.y - a.y) * (c.x - a.x) > 0.0, "a clockwise or flat triangle");
        }
        let n = 120;
        for i in 0..=n {
            for j in 0..=n {
                let (x, y) = (lo.0 + (hi.0 - lo.0) * i as f64 / n as f64, lo.1 + (hi.1 - lo.1) * j as f64 / n as f64);
                match (elevation(tris, x, y), expected(x, y)) {
                    (Some(z), Some(e)) if e.is_nan() => assert!(z >= wall.0.min(wall.1) - 1e-9 && z <= wall.0.max(wall.1) + 1e-9, "at ({x}, {y}): {z} not in the wall"),
                    (Some(z), Some(e)) => assert!((z - e).abs() < 1e-7, "at ({x}, {y}): {z}, expected {e}"),
                    (None, None) => {}
                    (got, e) => panic!("at ({x}, {y}): {got:?}, expected {e:?}"),
                }
            }
        }
    }

    /// A square at 5 pasted onto a sloping plane: inside the square, 5;
    /// 2 mm or more outside it, the plane; between, the wall.
    #[test]
    fn a_pasted_square_replaces_the_plane_inside_it() {
        let mut doc = drawing();
        let base = |x: f64, _: f64| 1.0 + 0.1 * x;
        let sq = square(&mut doc, "SQ", (3.0, 3.0), (7.0, 7.0), |_, _| 5.0);
        let h = pasted_onto(&mut doc, &grid_points((0.0, 0.0), (10.0, 10.0), 10, base), &[sq], &[]);
        let tris = drawn(&doc, h);
        let (lo, hi) = ((3.0, 3.0), (7.0, 7.0));
        assert_matches(&tris, (0.0, 0.0), (10.0, 10.0), (1.0, 5.0), |x, y| match off(x, y, lo, hi) {
            0.0 => Some(5.0),
            d if d >= 0.002 => Some(base(x, y)),
            _ => Some(f64::NAN),
        });
        assert!((plan_area(&tris) - 100.0).abs() < 1e-6);
    }

    /// A pasted ring: the ring replaces the plane; in its hole, where the
    /// pasted surface has no triangles, the plane is kept.
    #[test]
    fn a_paste_with_a_hole_keeps_the_base_in_the_hole() {
        let mut doc = drawing();
        let v: Vec<Vector3> = [(2.0, 2.0), (8.0, 2.0), (8.0, 8.0), (2.0, 8.0), (4.0, 4.0), (6.0, 4.0), (6.0, 6.0), (4.0, 6.0)].iter().map(|(x, y)| Vector3::new(*x, *y, 5.0)).collect();
        let t = [[0, 1, 5], [0, 5, 4], [1, 2, 6], [1, 6, 5], [2, 3, 7], [2, 7, 6], [3, 0, 4], [3, 4, 7]];
        let ring = add_tin_surface_from_triangles(&mut doc, "RING", &v, &t, &[false; 8], None).unwrap();
        let h = pasted_onto(&mut doc, &grid_points((0.0, 0.0), (10.0, 10.0), 10, |_, _| 0.0), &[ring], &[]);
        let tris = drawn(&doc, h);
        assert_matches(&tris, (0.0, 0.0), (10.0, 10.0), (0.0, 5.0), |x, y| {
            let (outer, hole) = (off(x, y, (2.0, 2.0), (8.0, 8.0)), off(x, y, (4.0, 4.0), (6.0, 6.0)));
            // How far inside the hole's edge.
            let inside_hole = (x - 4.0).min(6.0 - x).min(y - 4.0).min(6.0 - y);
            if outer == 0.0 && (hole > 0.0 || inside_hole == 0.0) {
                Some(5.0)
            } else if outer >= 0.002 || inside_hole >= 0.002 {
                Some(0.0)
            } else {
                Some(f64::NAN)
            }
        });
        assert!((plan_area(&tris) - 100.0).abs() < 1e-6);
    }

    /// A paste partly outside the base: the result covers both, the pasted
    /// surface wherever it is, the base elsewhere, nothing outside both.
    #[test]
    fn a_paste_partly_outside_the_base_extends_it() {
        let mut doc = drawing();
        let sq = square(&mut doc, "SQ", (8.0, 3.0), (12.0, 7.0), |_, _| 5.0);
        let h = pasted_onto(&mut doc, &grid_points((0.0, 0.0), (10.0, 10.0), 10, |_, _| 0.0), &[sq], &[]);
        let tris = drawn(&doc, h);
        assert_matches(&tris, (-1.0, -1.0), (13.0, 11.0), (0.0, 5.0), |x, y| {
            let (base, pasted) = (off(x, y, (0.0, 0.0), (10.0, 10.0)), off(x, y, (8.0, 3.0), (12.0, 7.0)));
            if pasted == 0.0 {
                Some(5.0)
            } else if base > 0.0 {
                None
            } else if pasted >= 0.002 {
                Some(0.0)
            } else {
                Some(f64::NAN)
            }
        });
        assert!((plan_area(&tris) - (100.0 + 8.0)).abs() < 1e-6);
    }

    /// The wall is 1 mm wide and straight: the pasted surface's elevation on
    /// its edge, the base's 1 mm outside, halfway between at 0.5 mm (to the
    /// grid: the wall's foot is rounded to 0.06 micrometres).
    #[test]
    fn the_wall_at_the_paste_edge_is_1_mm_wide() {
        let mut doc = drawing();
        let sq = square(&mut doc, "SQ", (3.0, 3.0), (7.0, 7.0), |_, _| 1.0);
        let h = pasted_onto(&mut doc, &grid_points((0.0, 0.0), (10.0, 10.0), 10, |_, _| 0.0), &[sq], &[]);
        let tris = drawn(&doc, h);
        for (x, z) in [(7.0, 1.0), (7.00025, 0.75), (7.0005, 0.5), (7.001, 0.0), (7.0011, 0.0), (6.9999, 1.0)] {
            let got = elevation(&tris, x, 5.0).unwrap();
            assert!((got - z).abs() < 1e-4, "at x = {x}: {got}, expected {z}");
        }
    }

    /// In a millimetre drawing the wall is still 1 mm: 1 drawing unit.
    #[test]
    fn the_wall_is_1_mm_in_a_millimetre_drawing() {
        let mut doc = drawing();
        doc.header.insertion_units = 4;
        let sq = square(&mut doc, "SQ", (3000.0, 3000.0), (7000.0, 7000.0), |_, _| 1000.0);
        let h = pasted_onto(&mut doc, &grid_points((0.0, 0.0), (10_000.0, 10_000.0), 10, |_, _| 0.0), &[sq], &[]);
        let tris = drawn(&doc, h);
        for (x, z) in [(7000.0, 1000.0), (7000.5, 500.0), (7001.0, 0.0), (7002.0, 0.0)] {
            let got = elevation(&tris, x, 5000.0).unwrap();
            assert!((got - z).abs() < 0.1, "at x = {x}: {got}, expected {z}");
        }
    }

    /// Definitions after the paste apply to the pasted result.
    #[test]
    fn a_definition_after_the_paste_applies_to_the_result() {
        let mut doc = drawing();
        let sq = square(&mut doc, "SQ", (3.0, 3.0), (7.0, 7.0), |_, _| 5.0);
        let raise = TinDefinition { operation: TinOperation::Raise(2.0), id: [0; 16], texts: Vec::new(), sources: Vec::new() };
        let h = pasted_onto(&mut doc, &grid_points((0.0, 0.0), (10.0, 10.0), 10, |_, _| 0.0), &[sq], &[raise]);
        let tris = drawn(&doc, h);
        assert!((elevation(&tris, 5.0, 5.0).unwrap() - 7.0).abs() < 1e-9);
        assert!((elevation(&tris, 1.0, 1.0).unwrap() - 2.0).abs() < 1e-9);
    }

    /// A surface with a paste definition round trips through DWG: the
    /// definition (its pasted surface's name and handle) and the pasted
    /// triangulation.
    #[test]
    fn a_surface_with_a_paste_round_trips() {
        use crate::io::dwg::{DwgReader, DwgWriter};
        let mut doc = drawing();
        let sq = square(&mut doc, "SQ", (3.0, 3.0), (7.0, 7.0), |_, _| 5.0);
        let h = pasted_onto(&mut doc, &grid_points((0.0, 0.0), (10.0, 10.0), 10, |_, _| 0.0), &[sq], &[]);
        let path = std::env::temp_dir().join(format!("civil-paste-{}.dwg", std::process::id()));
        DwgWriter::write_to_file(&path, &doc).unwrap();
        let back = DwgReader::from_file(&path).unwrap().read().unwrap();
        let _ = std::fs::remove_file(&path);
        assert_eq!(drawn(&back, h), drawn(&doc, h));
        let Some(EntityType::Extended(x)) = back.get_entity(h) else { panic!() };
        let ExtendedEntityData::Arch(a) = &x.data else { panic!() };
        let (defs, _) = a.tin_definitions().unwrap();
        assert_eq!(defs[1].operation, TinOperation::PasteSurface);
        assert_eq!(defs[1].sources, vec![sq.value()]);
        assert_eq!(defs[1].texts, vec!["SQ".to_string()]);
        assert!((elevation(&drawn(&back, h), 5.0, 5.0).unwrap() - 5.0).abs() < 1e-9);
    }

    fn points_def(points: Vec<Vector3>) -> TinDefinition {
        TinDefinition { operation: TinOperation::AddPoints(points), id: [0; 16], texts: Vec::new(), sources: Vec::new() }
    }

    /// The test stack: original ground (a sloping plane over 0-10), a
    /// stripping square over 2-8 at -0.3 and a pickup square over 4-6 at 1,
    /// the two squares as point surfaces, so they can change.
    fn stack(doc: &mut CadDocument) -> (Handle, Handle, Handle) {
        let og = add_tin_surface(doc, "OG", &grid_points((0.0, 0.0), (10.0, 10.0), 10, |x, _| 0.1 * x), None).unwrap();
        let strip = add_tin_surface(doc, "STRIP", &grid_points((2.0, 2.0), (8.0, 8.0), 1, |_, _| -0.3), None).unwrap();
        let pick = add_tin_surface(doc, "PICKUP", &grid_points((4.0, 4.0), (6.0, 6.0), 1, |_, _| 1.0), None).unwrap();
        (og, strip, pick)
    }

    /// The stack's expected elevation with the pickup at `top`, and the
    /// wall's bounds: the last member wherever it is, with a wall within
    /// 2 mm outside the edges of the ones above.
    fn expected_stack(top: f64, strip: f64) -> impl Fn(f64, f64) -> Option<f64> {
        move |x, y| {
            let (s, p) = (off(x, y, (2.0, 2.0), (8.0, 8.0)), off(x, y, (4.0, 4.0), (6.0, 6.0)));
            if p == 0.0 {
                Some(top)
            } else if s == 0.0 && p >= 0.002 {
                Some(strip)
            } else if s >= 0.002 {
                Some(0.1 * x)
            } else {
                Some(f64::NAN)
            }
        }
    }

    /// Original ground, then stripping, then today's pickup: the last
    /// member wins wherever it has triangles, the ones before it elsewhere.
    #[test]
    fn a_composite_keeps_the_last_member_wherever_it_is() {
        let mut doc = drawing();
        let (og, strip, pick) = stack(&mut doc);
        let h = add_tin_surface_composite(&mut doc, "COMPOSITE", &[og, strip, pick], None).unwrap();
        let tris = drawn(&doc, h);
        assert_matches(&tris, (0.0, 0.0), (10.0, 10.0), (-0.3, 1.0), expected_stack(1.0, -0.3));
        assert!((plan_area(&tris) - 100.0).abs() < 1e-6);
        let Some(EntityType::Extended(x)) = doc.get_entity(h) else { panic!() };
        let ExtendedEntityData::Arch(a) = &x.data else { panic!() };
        let (defs, auto) = a.tin_definitions().unwrap();
        assert!(auto, "a composite rebuilds itself when a member changes");
        assert_eq!(defs.iter().map(|d| (d.operation.clone(), d.sources.clone(), d.texts.clone())).collect::<Vec<_>>(), [(og, "OG"), (strip, "STRIP"), (pick, "PICKUP")].map(|(h, n)| (TinOperation::PasteSurface, vec![h.value()], vec![n.to_string()])).to_vec());
    }

    /// The order matters: the stripping given last covers the pickup.
    #[test]
    fn the_order_of_the_members_matters() {
        let mut doc = drawing();
        let (og, strip, pick) = stack(&mut doc);
        let h = add_tin_surface_composite(&mut doc, "COMPOSITE", &[og, pick, strip], None).unwrap();
        let tris = drawn(&doc, h);
        assert!((elevation(&tris, 5.0, 5.0).unwrap() + 0.3).abs() < 1e-9);
        assert!((elevation(&tris, 1.0, 5.0).unwrap() - 0.1).abs() < 1e-9);
    }

    /// A member changes (the pickup is surveyed again, 1 m higher): the
    /// composite keeps its stored triangles until it is rebuilt, then
    /// follows the member, keeping its name and layer.
    #[test]
    fn a_composite_rebuilds_when_a_member_changes() {
        let mut doc = drawing();
        let (og, strip, pick) = stack(&mut doc);
        let h = add_tin_surface_composite(&mut doc, "COMPOSITE", &[og, strip, pick], None).unwrap();
        set_tin_surface_definitions(&mut doc, pick, &[points_def(grid_points((4.0, 4.0), (6.0, 6.0), 1, |_, _| 2.0))], false).unwrap();
        assert!((elevation(&drawn(&doc, pick), 5.0, 5.0).unwrap() - 2.0).abs() < 1e-9);
        assert!((elevation(&drawn(&doc, h), 5.0, 5.0).unwrap() - 1.0).abs() < 1e-9);
        assert_eq!(rebuild_surfaces_pasting(&mut doc, pick).unwrap(), vec![h]);
        assert_matches(&drawn(&doc, h), (0.0, 0.0), (10.0, 10.0), (-0.3, 2.0), expected_stack(2.0, -0.3));
        assert_eq!(name(&doc, h), "COMPOSITE");
        let Some(EntityType::Extended(x)) = doc.get_entity(h) else { panic!() };
        assert_eq!(x.common.layer, "0");
    }

    /// Today's pickup is added on top of the stack.
    #[test]
    fn a_member_is_added_on_top() {
        let mut doc = drawing();
        let (og, strip, pick) = stack(&mut doc);
        let h = add_tin_surface_composite(&mut doc, "COMPOSITE", &[og, strip], None).unwrap();
        assert!((elevation(&drawn(&doc, h), 5.0, 5.0).unwrap() + 0.3).abs() < 1e-9);
        let defs = [og, strip, pick].map(|m| paste(&doc, m));
        set_tin_surface_definitions(&mut doc, h, &defs, true).unwrap();
        assert_matches(&drawn(&doc, h), (0.0, 0.0), (10.0, 10.0), (-0.3, 1.0), expected_stack(1.0, -0.3));
    }

    /// A composite pasting a composite: a change to the inner one's member
    /// rebuilds the inner one, then the outer one.
    #[test]
    fn a_composite_of_composites_rebuilds_in_order() {
        let mut doc = drawing();
        let (og, strip, pick) = stack(&mut doc);
        let inner = add_tin_surface_composite(&mut doc, "INNER", &[og, strip], None).unwrap();
        let outer = add_tin_surface_composite(&mut doc, "OUTER", &[inner, pick], None).unwrap();
        set_tin_surface_definitions(&mut doc, strip, &[points_def(grid_points((2.0, 2.0), (8.0, 8.0), 1, |_, _| -0.5))], false).unwrap();
        assert_eq!(rebuild_surfaces_pasting(&mut doc, strip).unwrap(), vec![inner, outer]);
        assert_matches(&drawn(&doc, outer), (0.0, 0.0), (10.0, 10.0), (-0.5, 1.0), expected_stack(1.0, -0.5));
    }

    /// Surfaces that would paste each other, a member given twice, no
    /// members, or a member that is not a surface: refused.
    #[test]
    fn bad_composites_are_refused() {
        let mut doc = drawing();
        let (og, strip, _) = stack(&mut doc);
        let nothing = doc.allocate_handle();
        assert!(add_tin_surface_composite(&mut doc, "C", &[], None).is_err());
        assert!(add_tin_surface_composite(&mut doc, "C", &[og, og], None).is_err());
        assert!(add_tin_surface_composite(&mut doc, "C", &[og, nothing], None).is_err());
        let inner = add_tin_surface_composite(&mut doc, "INNER", &[og, strip], None).unwrap();
        let outer = add_tin_surface_composite(&mut doc, "OUTER", &[inner], None).unwrap();
        let before = drawn(&doc, inner);
        let cycle = [paste(&doc, og), paste(&doc, outer)];
        assert!(set_tin_surface_definitions(&mut doc, inner, &cycle, true).is_err());
        let itself = [paste(&doc, inner)];
        assert!(set_tin_surface_definitions(&mut doc, inner, &itself, true).is_err());
        assert_eq!(drawn(&doc, inner), before);
    }

    /// A surface that does not rebuild itself is left as it is.
    #[test]
    fn a_surface_without_auto_rebuild_is_left_as_it_is() {
        let mut doc = drawing();
        let (og, _, pick) = stack(&mut doc);
        let defs = [paste(&doc, og), paste(&doc, pick)];
        let fixed = add_tin_surface_with(&mut doc, "FIXED", &defs, false, None).unwrap();
        let auto = add_tin_surface_with(&mut doc, "AUTO", &defs, true, None).unwrap();
        set_tin_surface_definitions(&mut doc, pick, &[points_def(grid_points((4.0, 4.0), (6.0, 6.0), 1, |_, _| 2.0))], false).unwrap();
        assert_eq!(rebuild_surfaces_pasting(&mut doc, pick).unwrap(), vec![auto]);
        assert!((elevation(&drawn(&doc, fixed), 5.0, 5.0).unwrap() - 1.0).abs() < 1e-9);
        assert!((elevation(&drawn(&doc, auto), 5.0, 5.0).unwrap() - 2.0).abs() < 1e-9);
    }

    /// A surface whose triangles are stored, not built (a snapshot, as
    /// from a LandXML file), cannot be rebuilt; it can still be a member.
    #[test]
    fn a_surface_of_stored_triangles_is_not_rebuilt() {
        let mut doc = drawing();
        let sq = square(&mut doc, "SQ", (3.0, 3.0), (7.0, 7.0), |_, _| 5.0);
        assert!(rebuild_tin_surface(&mut doc, sq).is_err());
        let (og, _, _) = stack(&mut doc);
        let h = add_tin_surface_composite(&mut doc, "C", &[og, sq], None).unwrap();
        assert!(rebuild_tin_surface(&mut doc, h).is_ok());
        assert!((elevation(&drawn(&doc, h), 5.0, 5.0).unwrap() - 5.0).abs() < 1e-9);
    }

    /// A composite round trips through DWG, and the read drawing rebuilds
    /// it to the same triangles.
    #[test]
    fn a_composite_round_trips_and_rebuilds_after_reading() {
        use crate::io::dwg::{DwgReader, DwgWriter};
        let mut doc = drawing();
        let (og, strip, pick) = stack(&mut doc);
        let h = add_tin_surface_composite(&mut doc, "COMPOSITE", &[og, strip, pick], None).unwrap();
        let path = std::env::temp_dir().join(format!("civil-composite-{}.dwg", std::process::id()));
        DwgWriter::write_to_file(&path, &doc).unwrap();
        let mut back = DwgReader::from_file(&path).unwrap().read().unwrap();
        let _ = std::fs::remove_file(&path);
        assert_eq!(drawn(&back, h), drawn(&doc, h));
        rebuild_tin_surface(&mut back, h).unwrap();
        assert_eq!(drawn(&back, h), drawn(&doc, h));
        assert_eq!(name(&back, h), "COMPOSITE");
    }
}
