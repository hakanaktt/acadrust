//! Annotation entities as AutoCAD displays them: TOLERANCE, MLINE, LEADER,
//! MLEADER, and TABLE and DIMENSION that have no stored graphics block.
//!
//! EXPLODE ([`EntityType::explode`]) answers a different question, what the
//! command leaves in the drawing, and has no styles or fonts to work with.
//! Each entity is turned here into simpler entities (lines, arcs, solids,
//! text, inserts) that are then drawn like any other, under the entity's own
//! handle.

use super::*;
use crate::entities::modification::explode as ex;
use crate::entities::{EntityCommon, Line};
use crate::tables::DimStyle;
use crate::types::Color;

mod arrows;
mod dimension;
mod gdt;
mod leader;
mod mleader;
mod mline;
mod table;
mod tolerance;

impl Compiler<'_> {
    /// Draws `entity` when it is one of the annotation entities built here.
    /// `false` leaves it to the caller.
    pub(super) fn draw_annotation(
        &mut self,
        entity: &EntityType,
        frame: &Frame,
        transform: &Transform,
        path: &[Handle],
        source: &EntityRef,
    ) -> bool {
        let parts = match entity {
            EntityType::Tolerance(tolerance) => self.tolerance_parts(tolerance),
            EntityType::MLine(mline) => self.mline_parts(mline),
            EntityType::Leader(leader) => self.leader_parts(leader),
            EntityType::Table(table) => self.table_parts(table),
            EntityType::Dimension(dimension) => {
                if self.draw_dimension_block(dimension, frame, transform, path) {
                    return true;
                }
                return self.draw_built_dimension(entity, dimension, frame, transform, path);
            }
            _ => return false,
        };
        if parts.is_empty() {
            // Nothing to show, in AutoCAD either: no box in its place.
            self.scene.skipped.push(SkippedEntity {
                kind: kind_of(entity).to_string(),
                reason: "nothing to draw".to_string(),
                source: source.clone(),
            });
            return true;
        }
        self.draw_parts(entity, parts, frame, transform, path);
        true
    }

    /// Draws the entities that make up the picture of `entity`, under its
    /// handle and its draw order.
    fn draw_parts(
        &mut self,
        entity: &EntityType,
        mut parts: Vec<EntityType>,
        frame: &Frame,
        transform: &Transform,
        path: &[Handle],
    ) {
        let handle = entity.common().handle;
        // DIMLTYPE, DIMLTEX1 and DIMLTEX2 come as handles.
        self.doc.name_linetypes(&mut parts);
        for part in &mut parts {
            if part.common().handle.is_null() {
                part.common_mut().handle = handle;
            }
        }
        for part in &parts {
            self.draw_inner(part, frame, transform, path);
        }
    }

    /// The dimension style `name` with the overrides an entity carries in
    /// its `DSTYLE` extended data.
    fn dimension_style(
        &self,
        name: &str,
        handle: Option<Handle>,
        xdata: &crate::xdata::ExtendedData,
    ) -> Option<DimStyle> {
        let doc = self.doc;
        let style = doc.dim_styles.get(name).or_else(|| {
            let handle = handle.filter(|handle| !handle.is_null())?;
            doc.dim_styles.iter().find(|style| style.handle == handle)
        })?;
        Some(doc.dim_style_in_effect(style, xdata))
    }

    /// The name of a dimension style's text style, and its fixed height when
    /// it has one (which then is the text's height, whatever DIMTXT says).
    fn dimension_text_style(&self, style: Option<&DimStyle>) -> (String, Option<f64>) {
        let doc = self.doc;
        let found = style.and_then(|style| {
            doc.text_styles
                .iter()
                .find(|text| {
                    !style.dimtxsty_handle.is_null() && text.handle == style.dimtxsty_handle
                })
                .or_else(|| doc.text_styles.get(&style.dimtxsty))
        });
        match found {
            Some(text) => (text.name.clone(), Some(text.height).filter(|h| *h > 0.0)),
            None => ("Standard".to_string(), None),
        }
    }

    /// The width `text` is drawn with.
    fn drawn_width(&mut self, text: &Text) -> f64 {
        self.text_advance(text) / self.cap_ratio(&text.style)
    }
}

/// A world point in the object coordinate system of `normal`.
fn to_ocs(normal: Vector3, point: Vector3) -> Vector3 {
    if normal.z > 1.0 - 1e-12 {
        return point;
    }
    Matrix3::arbitrary_axis(normal).transpose() * point
}

/// A usable unit normal: +Z when the stored one has no length.
fn unit_normal(normal: Vector3) -> Vector3 {
    if normal.length_squared() > 1e-20 {
        normal.normalize()
    } else {
        Vector3::UNIT_Z
    }
}

/// `common` in `color`; ByBlock leaves the entity's own colour.
fn colored(common: &EntityCommon, color: Color) -> EntityCommon {
    let mut own = ex::inherit_common(common);
    if color != Color::ByBlock {
        own.color = color;
        own.color_name = None;
        own.color_book_handle = None;
    }
    own
}

/// A colour of a dimension style: its true colour when it has one, else its
/// index.
fn style_color(index: i16, exact: Option<Color>) -> Color {
    exact.unwrap_or_else(|| Color::from_index(index))
}

fn line_part(start: Vector3, end: Vector3, common: &EntityCommon) -> EntityType {
    let mut line = Line::from_points(start, end);
    line.common = ex::inherit_common(common);
    EntityType::Line(line)
}

/// A filled quadrilateral or triangle, corner after corner round the
/// outline, given in world coordinates.
fn solid_part(corners: &[Vector3], normal: Vector3, common: &EntityCommon) -> EntityType {
    let at = |index: usize| to_ocs(normal, corners[index.min(corners.len() - 1)]);
    // A SOLID lists its third and fourth corners crosswise.
    let mut solid = crate::entities::Solid::new(at(0), at(1), at(3), at(2));
    solid.normal = normal;
    solid.common = ex::inherit_common(common);
    EntityType::Solid(Box::new(solid))
}

/// The clamped cubic through `points`, as a SPLINE: knots at the chord
/// lengths, the ends free (no curvature) unless a tangent is given. `None`
/// when two points in a row coincide or there are fewer than three.
fn fitted_spline(
    points: &[Vector3],
    start_tangent: Vector3,
    end_tangent: Vector3,
    common: &EntityCommon,
) -> Option<EntityType> {
    if points.len() < 3 {
        return None;
    }
    let mut fit = crate::entities::Spline::from_fit_points(points.to_vec());
    fit.degree = 3;
    fit.begin_tangent = start_tangent;
    fit.end_tangent = end_tangent;
    let curve = fit.interpolate_fit_cubic()?;
    let mut spline = crate::entities::Spline::from_control_points(3, curve.points);
    spline.knots = curve.knots;
    spline.common = ex::inherit_common(common);
    Some(EntityType::Spline(Box::new(spline)))
}
