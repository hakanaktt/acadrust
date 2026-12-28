//! A SOLID whose corners cross over fills as two triangles meeting at the
//! crossing (a valve symbol), not as a fan over the ring.
#![cfg(feature = "render")]

use acadrust::entities::{EntityType, Solid};
use acadrust::render::{compile, CompileOptions};
use acadrust::types::Vector3;
use acadrust::CadDocument;

/// The filled triangles' total area, and whether they cover `at`.
fn filled(corners: [(f64, f64); 4], at: (f64, f64)) -> (f64, bool) {
    let [a, b, c, d] = corners.map(|(x, y)| Vector3::new(x, y, 0.0));
    let mut doc = CadDocument::new();
    doc.add_entity(EntityType::Solid(Box::new(Solid::new(a, b, c, d)))).unwrap();
    let scene = compile(&doc, &CompileOptions::default());
    let side = |p: Vector3, q: Vector3| (q.x - p.x) * (at.1 - p.y) - (q.y - p.y) * (at.0 - p.x);
    scene
        .fills
        .iter()
        .flat_map(|fill| fill.triangles.as_chunks::<3>().0.iter())
        .fold((0.0, false), |(area, covered), t| {
            let sides = [side(t[0], t[1]), side(t[1], t[2]), side(t[2], t[0])];
            let inside = sides.iter().all(|s| *s > 0.0) || sides.iter().all(|s| *s < 0.0);
            (area + (t[1] - t[0]).cross(&(t[2] - t[0])).length() / 2.0, covered || inside)
        })
}

#[test]
fn crossed_corners_make_a_bow_tie() {
    // Drawn 1-2-4-3, these cross: the triangles stand left and right.
    let corners = [(1.0, -1.0), (1.0, 1.0), (-1.0, 1.0), (-1.0, -1.0)];
    let (area, above) = filled(corners, (0.05, 0.8));
    assert!((area - 2.0).abs() < 1e-9, "filled {area}");
    assert!(!above, "the gap above the crossing is filled");
    assert!(filled(corners, (0.8, 0.05)).1);
    assert!(filled(corners, (-0.8, 0.05)).1);
}

#[test]
fn the_usual_corner_order_is_still_a_square() {
    let (area, covered) = filled([(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)], (0.1, 0.8));
    assert!((area - 4.0).abs() < 1e-9, "filled {area}");
    assert!(covered);
}
