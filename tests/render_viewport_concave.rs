//! A viewport clipped by an L shaped boundary shows what lies in the L,
//! both arms of it, and nothing in the notch.
#![cfg(feature = "render")]

use acadrust::entities::{EntityType, Line, LwPolyline, Viewport};
use acadrust::render::{compile, CompileOptions, DisplaySpace};
use acadrust::types::{Vector2, Vector3};
use acadrust::CadDocument;

/// The L: a 20 by 20 square about the sheet's origin without its upper right
/// quarter.
const BOUNDARY: [(f64, f64); 6] = [
    (-10.0, -10.0),
    (10.0, -10.0),
    (10.0, 0.0),
    (0.0, 0.0),
    (0.0, 10.0),
    (-10.0, 10.0),
];

/// The x ranges drawn, at paper scale 1, of a level model line at height `y`
/// seen through the L.
fn drawn_at(y: f64) -> Vec<(f64, f64)> {
    let mut doc = CadDocument::new();
    let line = doc
        .add_entity(EntityType::Line(Line::from_coords(
            -30.0, y, 0.0, 30.0, y, 0.0,
        )))
        .unwrap();

    let mut boundary =
        LwPolyline::from_points(BOUNDARY.iter().map(|&(x, y)| Vector2::new(x, y)).collect());
    boundary.is_closed = true;
    let boundary = doc
        .add_entity_to_layout(EntityType::LwPolyline(boundary), "Layout1")
        .unwrap();

    let mut viewport = Viewport::new();
    viewport.id = 2;
    viewport.width = 20.0;
    viewport.height = 20.0;
    viewport.view_height = 20.0;
    viewport.view_direction = Vector3::new(0.0, 0.0, 1.0);
    viewport.clip_boundary_handle = boundary;
    doc.add_entity_to_layout(EntityType::Viewport(Box::new(viewport)), "Layout1")
        .unwrap();

    let options = CompileOptions {
        space: DisplaySpace::Layout("Layout1".to_string()),
        ..CompileOptions::default()
    };
    let mut ranges: Vec<(f64, f64)> = compile(&doc, &options)
        .strokes
        .iter()
        .filter(|s| s.source.handle == line)
        .map(|s| {
            let xs = s.points.iter().map(|p| p.x);
            let low = xs.clone().fold(f64::MAX, f64::min);
            (low, xs.fold(f64::MIN, f64::max))
        })
        .collect();
    ranges.sort_by(|a, b| a.0.total_cmp(&b.0));
    // Pieces that touch are one stretch of line.
    ranges.dedup_by(|next, last| {
        let touching = next.0 <= last.1 + 1e-6;
        if touching {
            last.1 = last.1.max(next.1);
        }
        touching
    });
    ranges
}

fn assert_range(found: &[(f64, f64)], from: f64, to: f64) {
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(
        (found[0].0 - from).abs() < 1e-6 && (found[0].1 - to).abs() < 1e-6,
        "{found:?}, expected {from} to {to}"
    );
}

#[test]
fn the_lower_arm_shows_the_whole_width() {
    assert_range(&drawn_at(-5.0), -10.0, 10.0);
}

#[test]
fn the_upper_arm_shows_up_to_the_notch() {
    assert_range(&drawn_at(5.0), -10.0, 0.0);
}
