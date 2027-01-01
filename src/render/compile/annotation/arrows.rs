//! Arrowheads of leaders and dimensions.
//!
//! A dimension style names an arrowhead by a block (DIMLDRBLK, DIMBLK...):
//! none for the closed filled arrow, a block AutoCAD defines on demand for
//! its other standard arrowheads (`_Dot`, `_Open`, `_ArchTick`...), or a
//! block of the user's. A block that is in the drawing is inserted, one
//! DIMASZ to its unit, its +X pointing out of the line's end; a standard
//! arrowhead whose block is missing or empty is drawn from its definition
//! here, which is the content AutoCAD gives that block.

use super::*;
use crate::entities::{Arc, Circle};

/// Where an arrowhead stands: its tip, the unit direction it points in (out
/// of the line it ends), the plane's normal and the arrow size.
pub(super) struct ArrowPlace {
    pub tip: Vector3,
    pub pointing: Vector3,
    pub normal: Vector3,
    pub size: f64,
}

impl ArrowPlace {
    /// A point of the arrowhead's unit definition (tip at the origin, the
    /// line coming in along -X) in the drawing.
    fn at(&self, x: f64, y: f64) -> Vector3 {
        let across = self.normal.cross(&self.pointing);
        self.tip + self.pointing * (x * self.size) + across * (y * self.size)
    }

    /// The angle of the unit definition's +X in the plane's coordinates.
    fn rotation(&self) -> f64 {
        let turned = to_ocs(self.normal, self.pointing);
        turned.y.atan2(turned.x)
    }
}

/// The standard arrowhead `name` (with or without its leading underscore; an
/// empty name is the closed filled arrow) and how much of the line it
/// replaces, in arrow sizes: 1 where the line stops at the arrowhead's back,
/// 0 where it runs on to the tip. `None` for a name that is not a standard
/// arrowhead.
pub(super) fn standard_arrowhead(
    name: &str,
    place: &ArrowPlace,
    common: &EntityCommon,
) -> Option<(Vec<EntityType>, f64)> {
    // The xref prefix belongs to the block lookup, not the arrow type.
    let bare = name.rsplit_once('|').map_or(name, |(_, own)| own).trim();
    let bare = bare.strip_prefix('_').unwrap_or(bare).to_ascii_lowercase();
    let at = |x: f64, y: f64| place.at(x, y);
    let chain = |points: &[(f64, f64)]| -> Vec<EntityType> {
        points
            .windows(2)
            .map(|pair| line_part(at(pair[0].0, pair[0].1), at(pair[1].0, pair[1].1), common))
            .collect()
    };
    let filled = |points: &[(f64, f64)]| {
        let corners: Vec<Vector3> = points.iter().map(|(x, y)| at(*x, *y)).collect();
        solid_part(&corners, place.normal, common)
    };
    let ring = |radius: f64| {
        EntityType::Circle(Circle {
            common: ex::inherit_common(common),
            center: to_ocs(place.normal, place.tip),
            radius: radius * place.size,
            thickness: 0.0,
            normal: place.normal,
        })
    };
    let disc = |radius: f64| -> Vec<EntityType> {
        let rim = |step: usize| {
            let angle = std::f64::consts::TAU * step as f64 / 48.0;
            at(radius * angle.cos(), radius * angle.sin())
        };
        (0..48)
            .map(|step| solid_part(&[place.tip, rim(step), rim(step + 1)], place.normal, common))
            .collect()
    };
    // The stub of line some arrowheads carry from their back to one arrow
    // size behind the tip.
    let tail = |from: f64| chain(&[(from, 0.0), (-1.0, 0.0)]);
    let triangle = [(0.0, 0.0), (-1.0, 1.0 / 6.0), (-1.0, -1.0 / 6.0)];
    let outline = [triangle[0], triangle[1], triangle[2], triangle[0]];
    let square = [(-0.5, -0.5), (0.5, -0.5), (0.5, 0.5), (-0.5, 0.5)];
    let datum = [(0.0, 0.577_350_269), (-1.0, 0.0), (0.0, -0.577_350_269)];
    let open = |spread: f64, depth: f64| chain(&[(-depth, spread), (0.0, 0.0), (-depth, -spread)]);
    Some(match bare.as_str() {
        "" | "." | "closedfilled" => (vec![filled(&triangle)], 1.0),
        "closedblank" => (chain(&outline), 1.0),
        "closed" => (chain(&outline), 0.0),
        "dot" => {
            let mut parts = disc(0.5);
            parts.extend(tail(-0.5));
            (parts, 1.0)
        }
        "dotsmall" => (disc(0.125), 0.0),
        "dotblank" => {
            let mut parts = vec![ring(0.5)];
            parts.extend(tail(-0.5));
            (parts, 1.0)
        }
        "origin" => {
            let mut parts = vec![ring(0.5)];
            parts.extend(tail(0.0));
            (parts, 1.0)
        }
        "origin2" => {
            let mut parts = vec![ring(0.5), ring(0.25)];
            parts.extend(tail(-0.5));
            (parts, 1.0)
        }
        "open" => (open(1.0 / 6.0, 1.0), 0.0),
        "open90" => (open(0.5, 0.5), 0.0),
        "open30" => (open(0.267_949_192, 1.0), 0.0),
        "small" => (vec![ring(0.25)], 0.0),
        "none" => (Vec::new(), 0.0),
        "oblique" => (chain(&[(-0.5, -0.5), (0.5, 0.5)]), 0.0),
        // A stroke 0.15 wide.
        "archtick" => (
            vec![filled(&[
                (-0.5 + 0.053, -0.5 - 0.053),
                (0.5 + 0.053, 0.5 - 0.053),
                (0.5 - 0.053, 0.5 + 0.053),
                (-0.5 - 0.053, -0.5 + 0.053),
            ])],
            0.0,
        ),
        "boxfilled" => {
            let mut parts = vec![filled(&square)];
            parts.extend(tail(-0.5));
            (parts, 1.0)
        }
        "boxblank" => {
            let mut parts = chain(&[square[0], square[1], square[2], square[3], square[0]]);
            parts.extend(tail(-0.5));
            (parts, 1.0)
        }
        "datumfilled" => (vec![filled(&datum)], 1.0),
        "datumblank" => (chain(&[datum[0], datum[1], datum[2], datum[0]]), 1.0),
        // Two arcs meeting on the tip.
        "integral" => {
            let rotation = place.rotation();
            let arc = |x: f64, from: f64, to: f64| {
                EntityType::Arc(Arc {
                    common: ex::inherit_common(common),
                    center: to_ocs(place.normal, at(x, 0.0)),
                    radius: 0.45 * place.size,
                    start_angle: rotation + from.to_radians(),
                    end_angle: rotation + to.to_radians(),
                    thickness: 0.0,
                    normal: place.normal,
                })
            };
            (vec![arc(0.45, 105.0, 180.0), arc(-0.45, 285.0, 360.0)], 0.0)
        }
        _ => return None,
    })
}

impl Compiler<'_> {
    /// The arrowhead that block `handle` (null for the closed filled arrow)
    /// or, without a handle, `name` selects, standing at `place` in the
    /// properties of `common`; and how much of the line it replaces, in
    /// arrow sizes.
    pub(super) fn arrowhead(
        &self,
        handle: Handle,
        name: &str,
        place: &ArrowPlace,
        common: &EntityCommon,
    ) -> (Vec<EntityType>, f64) {
        if place.size <= 0.0 {
            return (Vec::new(), 0.0);
        }
        let doc = self.doc;
        let record = doc
            .block_records
            .iter()
            .find(|record| !handle.is_null() && record.handle == handle)
            .or_else(|| {
                let name = name.trim();
                (!name.is_empty())
                    .then(|| doc.block_records.get(name))
                    .flatten()
            });
        let name = record.map_or(name, |record| record.name.as_str());
        let standard = standard_arrowhead(name, place, common);
        match record.filter(|record| !record.entity_handles.is_empty()) {
            Some(record) => {
                let mut insert = Insert::new(record.name.clone(), to_ocs(place.normal, place.tip))
                    .with_uniform_scale(place.size);
                insert.common = ex::inherit_common(common);
                insert.rotation = place.rotation();
                insert.normal = place.normal;
                // A block of the user's replaces one arrow size of the line,
                // like the standard arrowheads that carry their own stub.
                let trim = standard.map_or(1.0, |(_, trim)| trim);
                (vec![EntityType::Insert(Box::new(insert))], trim)
            }
            None => standard.unwrap_or_else(|| {
                standard_arrowhead("", place, common).unwrap_or((Vec::new(), 0.0))
            }),
        }
    }
}
