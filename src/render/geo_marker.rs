//! The geographic marker: the pin AutoCAD shows in model space on the design
//! point of a drawing that has a geographic location (a `GEODATA` object),
//! while `GEOMARKERVISIBILITY` is 1.
//!
//! AutoCAD's marker is a glyph of a fixed size on screen and no object: it
//! is not selected, plotted or counted in the extents. A scene has no screen,
//! so the pin here is sized like a point figure, 5 % of a view height, and is
//! left out where it would lie outside what the drawing draws
//! ([`CompileOptions::geo_marker`](super::CompileOptions::geo_marker)).

use std::sync::Arc;

use crate::document::CadDocument;
use crate::objects::{GeoData, ObjectType};
use crate::types::Vector3;

use super::scene::{DrawPath, EntityRef, Scene, SkippedEntity, Stroke, Style};

/// Height of the pin as a share of the view height: that of a point figure
/// at `PDSIZE` 0.
const SHARE: f64 = 0.05;

/// Colour of the pin: a red that reads on a dark and on a light background.
const RGB: [u8; 3] = [214, 64, 54];

/// The `GEODATA` object of the drawing's model space: the one with the
/// lowest handle, should a file hold more than one.
fn geodata(doc: &CadDocument) -> Option<&GeoData> {
    let model = doc
        .block_records
        .get("*Model_Space")
        .map(|record| record.handle);
    doc.objects
        .values()
        .filter_map(|object| match object {
            ObjectType::GeoData(geodata) => Some(&**geodata),
            _ => None,
        })
        .filter(|geodata| geodata.host_block.is_null() || Some(geodata.host_block) == model)
        .min_by_key(|geodata| geodata.handle.value())
}

/// `GEOMARKERVISIBILITY`: on unless the drawing's variables say 0.
fn visible(doc: &CadDocument) -> bool {
    doc.drawing_variable("GEOMARKERVISIBILITY")
        .and_then(|value| value.trim().parse::<i32>().ok())
        != Some(0)
}

/// The outline of the pin with its tip at the origin, `height` high: a round
/// head on a point, and the hole of the head, each a ring without its
/// closing point.
fn outline(height: f64) -> [Vec<(f64, f64)>; 2] {
    let radius = 0.3 * height;
    let centre = height - radius;
    // The sides run from the tip to where they touch the head.
    let reach = (radius / centre).acos();
    let (from, to) = (
        -std::f64::consts::FRAC_PI_2 + reach,
        3.0 * std::f64::consts::FRAC_PI_2 - reach,
    );
    const CHORDS: usize = 32;
    let mut body = vec![(0.0, 0.0)];
    body.extend((0..=CHORDS).map(|step| {
        let angle = from + (to - from) * step as f64 / CHORDS as f64;
        (radius * angle.cos(), centre + radius * angle.sin())
    }));
    let hole = (0..CHORDS)
        .map(|step| {
            let angle = std::f64::consts::TAU * step as f64 / CHORDS as f64;
            (
                0.4 * radius * angle.cos(),
                centre + 0.4 * radius * angle.sin(),
            )
        })
        .collect();
    [body, hole]
}

/// Adds the marker of `doc` to its compiled model space.
///
/// `view_height` is the caller's
/// ([`CompileOptions::point_view_height`](super::CompileOptions::point_view_height));
/// without it the pin is sized by the extents of what was drawn, and in an
/// empty drawing by `stored_height`, the height of the extents the drawing
/// stores.
pub(crate) fn draw(
    scene: &mut Scene,
    doc: &CadDocument,
    view_height: Option<f64>,
    stored_height: f64,
) {
    let Some(geodata) = geodata(doc) else {
        return;
    };
    if !visible(doc) {
        return;
    }
    let at = geodata.design_point;
    if !(at.x.is_finite() && at.y.is_finite() && at.z.is_finite()) {
        return;
    }
    let source = EntityRef {
        handle: geodata.handle,
        insert_path: Arc::from([]),
    };
    let bounds = scene.bounds_min_max();
    let height = SHARE
        * view_height.unwrap_or_else(|| match bounds {
            Some((min, max)) if (max.y - min.y).max(max.x - min.x) > 1e-9 => {
                (max.y - min.y).max((max.x - min.x) * 0.75)
            }
            _ => stored_height,
        });
    if !(height.is_finite() && height > 0.0) {
        return;
    }
    if let Some((min, max)) = bounds {
        let inside = at.x >= min.x - height
            && at.x <= max.x + height
            && at.y >= min.y - height
            && at.y <= max.y + height;
        if !inside {
            scene.skipped.push(SkippedEntity {
                kind: "GeoData".to_string(),
                reason: "geographic marker lies outside the drawing extents".to_string(),
                source,
            });
            return;
        }
    }
    let style = Arc::new(Style {
        layer: String::new(),
        aci7: false,
        rgb: RGB,
        opacity: 1.0,
        lineweight_mm: 0.0,
        cosmetic: true,
        sheet: false,
    });
    // Above everything the drawing draws.
    let order = scene
        .strokes
        .iter()
        .map(|stroke| stroke.order)
        .chain(scene.fills.iter().map(|fill| fill.order))
        .max()
        .unwrap_or(0)
        .saturating_add(1);
    for ring in outline(height) {
        // Each ring ends on its first point: a chain that closes itself.
        let first = ring.first().copied();
        scene.strokes.push(Stroke {
            points: ring
                .into_iter()
                .chain(first)
                .map(|(x, y)| Vector3::new(at.x + x, at.y + y, at.z))
                .collect(),
            closed: false,
            dot: false,
            style: Arc::clone(&style),
            source: source.clone(),
            path: DrawPath::Dedicated,
            curves: Vec::new(),
            pattern: None,
            order,
        });
    }
}
