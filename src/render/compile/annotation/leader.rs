//! LEADER: its line through all vertices (in space, not flattened), fitted
//! as a spline when it is a spline leader, its arrowhead from the dimension
//! style (DIMLDRBLK, DIMASZ times DIMSCALE) and its hook line.

use super::arrows::ArrowPlace;
use super::*;
use crate::entities::{Leader, LeaderPathType, Polyline3D};
use crate::types::LineWeight;

/// A run of straight segments through `points`.
pub(super) fn path_part(points: Vec<Vector3>, common: &EntityCommon) -> EntityType {
    let mut path = Polyline3D::from_points(points);
    path.common = ex::inherit_common(common);
    EntityType::Polyline3D(Box::new(path))
}

impl Compiler<'_> {
    pub(super) fn leader_parts(&mut self, leader: &Leader) -> Vec<EntityType> {
        if leader.vertices.len() < 2 {
            return Vec::new();
        }
        let style =
            self.dimension_style(&leader.dimension_style, None, &leader.common.extended_data);
        let style = style.as_ref();
        let scale = style.map_or(1.0, ex::dimension_scale);
        let size = match style {
            // The representation already carries DIMASZ at its annotation scale.
            _ if self.representing == Some((self.doc_id, leader.common.handle)) => leader.arrow_size,
            Some(style) => (style.dimasz * scale).abs(),
            None if leader.arrow_size > 1e-9 => leader.arrow_size,
            None => 0.18,
        };
        // The line and its arrowhead are the dimension line's: DIMCLRD, DIMLWD.
        let mut common = colored(
            &leader.common,
            style.map_or(Color::ByBlock, |s| {
                style_color(s.dimclrd, s.dimclrd_true_color)
            }),
        );
        if let Some(weight) = style
            .map(|style| LineWeight::from_value(style.dimlwd))
            .filter(|weight| *weight != LineWeight::ByBlock)
        {
            common.line_weight = weight;
        }
        let normal = unit_normal(leader.normal);
        let mut path = leader.vertices.clone();
        let spline = leader.path_type == LeaderPathType::Spline && path.len() >= 3;
        let mut parts = Vec::new();
        // The hook line ends at the last vertex: the last segment runs to
        // where the hook starts, one arrow before it along the horizontal
        // direction.
        let last = path[path.len() - 1];
        let hook = if spline {
            None
        } else {
            leader.hookline_start(size)
        };
        if let Some(start) = hook {
            let at = path.len() - 1;
            path.insert(at, start);
        }

        let first = path[1] - path[0];
        let reach = first.length();
        // No arrowhead on a first segment shorter than two of it.
        if leader.arrow_enabled && size > 0.0 && reach >= 2.0 * size - 1e-9 {
            let pointing = first * (-1.0 / reach);
            let place = ArrowPlace {
                tip: path[0],
                pointing,
                normal,
                size,
            };
            let block = style.map_or(Handle::NULL, |style| style.dimldrblk);
            let (arrow, trim) = self.arrowhead(block, "", &place, &common);
            parts.extend(arrow);
            if !spline {
                path[0] = path[0] - pointing * (trim * size);
            }
        }

        let fitted = spline
            .then(|| fitted_spline(&path, Vector3::ZERO, Vector3::ZERO, &common))
            .flatten();
        parts.push(fitted.unwrap_or_else(|| path_part(path, &common)));

        if let Some(start) = hook {
            // Toward the annotation: the way the hook runs.
            let toward = last - start;
            let along = toward * (1.0 / toward.length().max(1e-300));
            let mut length = 0.0_f64;
            // Text above the line (DIMTAD) stands on the hook line, which
            // then runs on under it to its far end.
            if style.is_some_and(|style| style.dimtad != 0) {
                let doc = self.doc;
                let annotation = match doc.get_entity(leader.annotation_handle) {
                    Some(EntityType::MText(text)) => {
                        let width = self
                            .mtext_ink_size(text)
                            .map_or(text.extents_width, |(width, _)| width);
                        Some((text.insertion_point, width))
                    }
                    _ => None,
                };
                let (from, width) = annotation.unwrap_or((last, leader.text_width));
                if width > 0.0 {
                    length = (from - last).dot(&along).max(0.0) + width;
                }
            }
            if length > 0.0 {
                parts.push(line_part(last, last + along * length, &common));
            }
        }
        parts
    }
}
