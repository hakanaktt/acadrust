//! DIMENSION whose `*D` block is missing or empty: its graphics built from
//! the dimension and its style, as AutoCAD would regenerate them.
//!
//! The builder of dimension blocks
//! ([`CadDocument::build_dimension_block`](crate::document::CadDocument::build_dimension_block))
//! does the work where it can: angular, radius and diameter dimensions. A
//! three-point angular dimension and an arc length dimension are given to it
//! as the two-line angular dimension with the same picture. Linear and
//! aligned dimensions, whose block is their exploded form, and what the
//! builder refuses are drawn from the dimension's exploded form.
//! Arrowheads other than the closed filled one are then put in the place of
//! the closed ones.

use super::arrows::ArrowPlace;
use super::*;
use crate::entities::{Arc, Dimension, DimensionAngular2Ln, DimensionType};
use ex::DimensionArrow;

/// An arrowhead of a dimension: what the builder makes of it, and the block
/// handle and name that select it.
type NamedArrow = (DimensionArrow, Handle, String);

fn is_closed_filled(name: &str) -> bool {
    let bare = name.trim();
    let bare = bare.strip_prefix('_').unwrap_or(bare);
    bare.is_empty() || bare == "." || bare.eq_ignore_ascii_case("closedfilled")
}

impl Compiler<'_> {
    /// The style a dimension is built with: the child of its style for its
    /// kind when the drawing has one (`<style>$0` linear, `$2` angular, `$3`
    /// diameter, `$4` radius, `$6` ordinate), the dimension's own overrides
    /// on top, and a fixed text style height as the text height.
    fn built_dimension_style(&self, dimension: &Dimension) -> DimStyle {
        let doc = self.doc;
        let base = dimension.base();
        let family = match dimension {
            Dimension::Linear(_) | Dimension::Aligned(_) => Some(0),
            Dimension::Angular2Ln(_) | Dimension::Angular3Pt(_) => Some(2),
            Dimension::Diameter(_) => Some(3),
            Dimension::Radius(_) | Dimension::LargeRadial(_) => Some(4),
            Dimension::Ordinate(_) => Some(6),
            Dimension::Arc(_) => None,
        };
        let named = family
            .filter(|_| !base.style_name.contains('$'))
            .and_then(|kind| doc.dim_styles.get(&format!("{}${kind}", base.style_name)))
            .or_else(|| doc.dim_styles.get(&base.style_name))
            .cloned()
            .unwrap_or_else(DimStyle::standard);
        let mut style = doc.dim_style_in_effect(&named, &base.common.extended_data);
        if let (_, Some(height)) = self.dimension_text_style(Some(&style)) {
            // A fixed height is the text's size as it stands, not scaled.
            style.dimtxt = height / ex::dimension_scale(&style);
        }
        style
    }

    /// The first and second arrowhead a style names.
    fn dimension_arrows(&self, style: &DimStyle) -> [NamedArrow; 2] {
        let doc = self.doc;
        let one = |handle: Handle, name: &str| -> NamedArrow {
            let record = doc
                .block_records
                .iter()
                .find(|record| !handle.is_null() && record.handle == handle);
            let name = record.map_or_else(|| name.trim().to_owned(), |record| record.name.clone());
            let bare = name.strip_prefix('_').unwrap_or(&name);
            let built = if bare.eq_ignore_ascii_case("none") {
                DimensionArrow::Suppressed
            } else {
                DimensionArrow::Closed
            };
            (built, handle, name)
        };
        if style.dimsah {
            [
                one(style.dimblk1, doc.dimension_style_arrow(style, 1)),
                one(style.dimblk2, doc.dimension_style_arrow(style, 2)),
            ]
        } else {
            let both = one(style.dimblk, doc.dimension_style_arrow(style, 0));
            [both.clone(), both]
        }
    }

    /// The parts of a built dimension with each closed arrow replaced by the
    /// arrowhead the style names for it.
    fn with_named_arrows(
        &self,
        parts: Vec<EntityType>,
        arrows: &[NamedArrow; 2],
        style: &DimStyle,
        normal: Vector3,
    ) -> Vec<EntityType> {
        if arrows.iter().all(|(_, _, name)| is_closed_filled(name)) {
            return parts;
        }
        let scale = ex::dimension_scale(style);
        let size = (style.dimasz * scale).abs();
        // The arrows that were built, in the order they were asked for.
        let mut drawn = arrows
            .iter()
            .filter(|(built, _, _)| *built == DimensionArrow::Closed);
        let mut last = None;
        let mut out = Vec::with_capacity(parts.len());
        for part in parts {
            let EntityType::Solid(solid) = &part else {
                out.push(part);
                continue;
            };
            // A radial dimension has one arrow for both names.
            let Some((_, handle, name)) = drawn.next().or(last) else {
                out.push(part);
                continue;
            };
            last = Some(&arrows[1]);
            if is_closed_filled(name) {
                out.push(part);
                continue;
            }
            // The closed arrow lists the two corners of its back, then its tip.
            let tip = solid.third_corner;
            let back = (solid.first_corner + solid.second_corner) * 0.5;
            if tip.distance(&back) <= 1e-12 {
                continue;
            }
            let pointing = (tip - back).normalize();
            let place = ArrowPlace {
                tip,
                pointing,
                normal,
                size,
            };
            let (arrow, trim) = self.arrowhead(*handle, name, &place, &solid.common);
            out.extend(arrow);
            if trim == 0.0 {
                // The line runs to the tip, and DIMDLE past a tick.
                let bare = name.strip_prefix('_').unwrap_or(name).to_ascii_lowercase();
                let past = if matches!(bare.as_str(), "oblique" | "archtick") {
                    (style.dimdle * scale).abs()
                } else {
                    0.0
                };
                out.push(line_part(back, tip + pointing * past, &solid.common));
            }
        }
        out
    }

    /// Draws a dimension from its own data. `false` when there is nothing
    /// to draw.
    pub(super) fn draw_built_dimension(
        &mut self,
        entity: &EntityType,
        dimension: &Dimension,
        frame: &Frame,
        transform: &Transform,
        path: &[Handle],
    ) -> bool {
        let style = self.built_dimension_style(dimension);
        let arrows = self.dimension_arrows(&style);
        let base = dimension.base();
        let normal = unit_normal(base.normal);
        // The two-line angular dimension that looks the same.
        let two_lines = |vertex: Vector3, first: Vector3, second: Vector3, arc: Vector3| {
            let mut angular = DimensionAngular2Ln::new(vertex, first, second);
            angular.dimension_arc = arc;
            angular.base = base.clone();
            angular.base.dimension_type = DimensionType::Angular;
            angular
        };
        let stand_in = match dimension {
            Dimension::Angular3Pt(d) => Some(two_lines(
                d.angle_vertex,
                d.first_point,
                d.second_point,
                d.definition_point,
            )),
            Dimension::Arc(d) => {
                // The same arc and extension lines; the text is the length.
                let mut angular = two_lines(
                    d.center_point,
                    d.first_extension_point,
                    d.second_extension_point,
                    d.definition_point,
                );
                let length = ex::dimension_text_value(dimension, Some(&style));
                angular
                    .base
                    .set_text_override(Some(length.unwrap_or_else(|| " ".to_string())));
                Some(angular)
            }
            _ => None,
        }
        .map(Dimension::Angular2Ln);
        let subject = stand_in.as_ref().unwrap_or(dimension);
        let wanted = [arrows[0].0.clone(), arrows[1].0.clone()];
        // A linear or aligned dimension's block is its exploded form with the
        // two halves of an unbroken dimension line joined: drawn as exploded.
        let built = if matches!(subject, Dimension::Linear(_) | Dimension::Aligned(_)) {
            Err("drawn from the exploded dimension")
        } else {
            ex::dimension_block_entities(subject, &style, &wanted, &mut |text| {
                self.mtext_ink_size(text)
            })
        };
        match built {
            Ok(mut parts) if !parts.is_empty() => {
                // The block's definition points are for editing, not part of
                // the picture built here.
                parts.retain(|part| !matches!(part, EntityType::Point(_)));
                if let Dimension::Arc(_) = dimension {
                    let symbol = self.arc_length_symbol(&parts, &style, normal);
                    parts.extend(symbol);
                }
                let parts = self.with_named_arrows(parts, &arrows, &style, normal);
                // Built as the block's content: ByBlock is the dimension's own.
                let inside = Frame::from_insert(self.doc, frame, &base.common);
                self.draw_parts(entity, parts, &inside, transform, path);
                true
            }
            _ => {
                let parts = ex::explode_dimension_measured(dimension, Some(&style), &mut |text| {
                    self.mtext_ink_size(text)
                });
                if parts.is_empty() {
                    return false;
                }
                let parts = self.with_named_arrows(parts, &arrows, &style, normal);
                self.draw_parts(entity, parts, frame, transform, path);
                true
            }
        }
    }

    /// The arc DIMARCSYM puts before (0) or above (1) the text of an arc
    /// length dimension: half a circle, half the text height in radius.
    fn arc_length_symbol(
        &mut self,
        parts: &[EntityType],
        style: &DimStyle,
        normal: Vector3,
    ) -> Option<EntityType> {
        if !matches!(style.dimarcsym, 0 | 1) {
            return None;
        }
        let text = parts.iter().find_map(|part| match part {
            EntityType::MText(text) => Some(text),
            _ => None,
        })?;
        let (width, height) = self.mtext_ink_size(text)?;
        let (along, up) = mtext_text_axes(text);
        let radius = text.height.abs() * 0.5;
        // The text hangs from its middle.
        let center = if style.dimarcsym == 0 {
            text.insertion_point - along * (width * 0.5 + radius * 1.4) - up * (height * 0.5)
        } else {
            text.insertion_point + up * (height * 0.5 + radius * 0.4)
        };
        let turned = to_ocs(normal, along);
        let rotation = turned.y.atan2(turned.x);
        Some(EntityType::Arc(Arc {
            common: ex::inherit_common(&text.common),
            center: to_ocs(normal, center),
            radius,
            start_angle: rotation,
            end_angle: rotation + std::f64::consts::PI,
            thickness: 0.0,
            normal,
        }))
    }
}
