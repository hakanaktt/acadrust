//! MLINE: every element of its MLINESTYLE, with the style's caps, joints and
//! fill.
//!
//! Where an element runs is stored with the entity, per vertex and element
//! (DXF group 41): how far along the vertex's miter direction the element
//! crosses it, then where along the segment the element starts, and after
//! that the ends and starts of the pieces MLEDIT has left of it. Those are
//! used as they are; a multiline built in code, without them, gets the
//! style's offsets, moved by the justification, times the scale, on the
//! miter.

use super::*;
use crate::entities::{Arc, MLine, MLineFlags, MLineJustification, MLineVertex};
use crate::objects::{MLineStyle, ObjectType};

/// The pieces of a segment `length` long that its parameters leave drawn:
/// from the first value to the second, from the third to the fourth, and so
/// on, the last one running to the end of the segment when it is not closed.
fn drawn_pieces(parameters: &[f64], length: f64) -> Vec<(f64, f64)> {
    if parameters.is_empty() {
        return vec![(0.0, length)];
    }
    parameters
        .chunks(2)
        .filter_map(|pair| {
            let start = pair[0].clamp(0.0, length);
            let end = pair.get(1).copied().unwrap_or(length).clamp(0.0, length);
            (end - start > 1e-9).then_some((start, end))
        })
        .collect()
}

/// What `cuts` (pairs of where a gap starts and ends) leave of a segment
/// `length` long.
fn uncut_pieces(cuts: &[f64], length: f64) -> Vec<(f64, f64)> {
    let mut gaps = drawn_pieces(cuts, length);
    if cuts.is_empty() {
        gaps.clear();
    }
    gaps.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut pieces = Vec::new();
    let mut from = 0.0;
    for (start, end) in gaps {
        if start - from > 1e-9 {
            pieces.push((from, start));
        }
        from = f64::max(from, end);
    }
    if length - from > 1e-9 {
        pieces.push((from, length));
    }
    pieces
}

impl Compiler<'_> {
    fn mline_style(&self, mline: &MLine) -> Option<&MLineStyle> {
        let doc = self.doc;
        let by_handle = mline
            .style_handle
            .and_then(|handle| doc.objects.get(&handle))
            .and_then(|object| match object {
                ObjectType::MLineStyle(style) => Some(style),
                _ => None,
            });
        by_handle.or_else(|| {
            // More than one style can carry a name only by a broken file:
            // the lowest handle is the one a reader would have met first.
            doc.objects
                .values()
                .filter_map(|object| match object {
                    ObjectType::MLineStyle(style)
                        if style.name.eq_ignore_ascii_case(&mline.style_name) =>
                    {
                        Some(style)
                    }
                    _ => None,
                })
                .min_by_key(|style| style.handle.value())
        })
    }

    /// The lines, caps, joints and fill of a multiline.
    pub(super) fn mline_parts(&self, mline: &MLine) -> Vec<EntityType> {
        let standard = MLineStyle::standard();
        let style = self.mline_style(mline).unwrap_or(&standard);
        let count = mline.vertices.len();
        if count < 2 || style.elements.is_empty() {
            return Vec::new();
        }
        let normal = unit_normal(mline.normal);
        let offsets: Vec<f64> = style
            .elements
            .iter()
            .map(|element| element.offset)
            .collect();
        let highest = offsets.iter().copied().fold(f64::MIN, f64::max);
        let lowest = offsets.iter().copied().fold(f64::MAX, f64::min);
        // Top puts the highest element on the vertices, bottom the lowest.
        let shift = match mline.justification {
            MLineJustification::Top => -highest,
            MLineJustification::Zero => 0.0,
            MLineJustification::Bottom => -lowest,
        };
        let side_of = |vertex: &MLineVertex| {
            let side = normal.cross(&vertex.direction);
            if side.length_squared() > 1e-20 {
                side.normalize()
            } else {
                Vector3::ZERO
            }
        };
        let miter_of = |vertex: &MLineVertex| {
            if vertex.miter.length_squared() > 1e-20 {
                vertex.miter.normalize()
            } else {
                side_of(vertex)
            }
        };
        // Where element `element` crosses the miter of vertex `index`.
        let point = |index: usize, element: usize| {
            let vertex = &mline.vertices[index];
            let miter = miter_of(vertex);
            let stored = vertex
                .segments
                .get(element)
                .and_then(|segment| segment.parameters.first())
                .copied();
            let reach = stored.unwrap_or_else(|| {
                let offset = (offsets[element] + shift) * mline.scale_factor;
                let slant = miter.dot(&side_of(vertex));
                if slant.abs() > 1e-6 {
                    offset / slant
                } else {
                    offset
                }
            });
            vertex.position + miter * reach
        };
        let closed = mline.is_closed() && count > 2;
        let segments = if closed { count } else { count - 1 };
        let outer = |wanted: f64| {
            offsets
                .iter()
                .position(|offset| (*offset - wanted).abs() <= f64::EPSILON)
                .unwrap_or(0)
        };
        let (low, high) = (outer(lowest), outer(highest));

        // Joints and caps are drawn in the layer's colour and linetype.
        let mut plain = ex::inherit_common(&mline.common);
        plain.color = Color::ByLayer;
        plain.color_name = None;
        plain.color_book_handle = None;
        plain.linetype = "ByLayer".to_string();
        plain.linetype_handle = None;

        let starts = !closed && !mline.flags.contains(MLineFlags::NO_START_CAPS);
        let ends = !closed && !mline.flags.contains(MLineFlags::NO_END_CAPS);
        // A cap of half circles: the pairs of elements each one joins.
        let mut by_offset: Vec<usize> = (0..offsets.len()).collect();
        by_offset.sort_by(|a, b| offsets[*a].total_cmp(&offsets[*b]));
        let arc_pairs = |round: bool, inner: bool| {
            let last = by_offset.len() - 1;
            (0..by_offset.len() / 2)
                .filter(|pair| if *pair == 0 { round } else { inner })
                .map(|pair| (by_offset[pair], by_offset[last - pair]))
                .collect::<Vec<_>>()
        };
        let flags = style.flags;
        let caps = [
            (
                starts,
                0,
                -1.0,
                arc_pairs(flags.start_round_cap, flags.start_inner_arcs_cap),
            ),
            (
                ends,
                count - 1,
                1.0,
                arc_pairs(flags.end_round_cap, flags.end_inner_arcs_cap),
            ),
        ];
        // The half circle on the ends of two elements at a vertex, bulging
        // along `outward` times the vertex's direction: its centre, radius,
        // and the angles (in the multiline's plane) it runs between.
        let cap_arc = |index: usize, pair: (usize, usize), outward: f64| {
            let (a, b) = (point(index, pair.0), point(index, pair.1));
            let center = (a + b) * 0.5;
            let radius = a.distance(&b) * 0.5;
            if radius <= 1e-12 {
                return None;
            }
            let bulge = mline.vertices[index].direction * outward;
            // Counter-clockwise from the end that has the bulge on its left.
            let (from, to) = if normal.cross(&(a - center)).dot(&bulge) > 0.0 {
                (a, b)
            } else {
                (b, a)
            };
            let angle = |end: Vector3| {
                let arm = to_ocs(normal, end - center);
                arm.y.atan2(arm.x)
            };
            Some((center, radius, angle(from), angle(to)))
        };

        let mut parts = Vec::new();
        if style.flags.fill_on && self.doc.header.fill_mode && offsets.len() >= 2 {
            let common = colored(&mline.common, style.fill_color);
            for index in 0..segments {
                let next = (index + 1) % count;
                let vertex = &mline.vertices[index];
                let axis = mline.vertices[next].position - vertex.position;
                let length = axis.length();
                if length <= 1e-12 {
                    continue;
                }
                let along = axis * (1.0 / length);
                let cuts = vertex
                    .segments
                    .first()
                    .map_or(&[][..], |segment| segment.area_fill_parameters.as_slice());
                // An edge of the fill: on the element's line, at the mitered
                // corner where the piece reaches the end of the segment.
                let edge = |element: usize, distance: f64| {
                    if distance <= 1e-9 {
                        point(index, element)
                    } else if distance >= length - 1e-9 {
                        point(next, element)
                    } else {
                        let start = point(index, element);
                        start + along * (distance - (start - vertex.position).dot(&along))
                    }
                };
                for (from, to) in uncut_pieces(cuts, length) {
                    parts.push(solid_part(
                        &[
                            edge(low, from),
                            edge(low, to),
                            edge(high, to),
                            edge(high, from),
                        ],
                        normal,
                        &common,
                    ));
                }
            }
            // The fill reaches under a round cap.
            for (shown, index, outward, pairs) in &caps {
                let Some((center, radius, from, to)) = pairs
                    .first()
                    .filter(|pair| {
                        *shown && **pair == (by_offset[0], by_offset[by_offset.len() - 1])
                    })
                    .and_then(|pair| cap_arc(*index, *pair, *outward))
                else {
                    continue;
                };
                let sweep = (to - from).rem_euclid(std::f64::consts::TAU);
                let basis = Matrix3::arbitrary_axis(normal);
                let rim = |step: usize| {
                    let angle = from + sweep * step as f64 / 16.0;
                    center + basis * Vector3::new(angle.cos(), angle.sin(), 0.0) * radius
                };
                for step in 0..16 {
                    parts.push(solid_part(
                        &[center, rim(step), rim(step + 1)],
                        normal,
                        &common,
                    ));
                }
            }
        }

        for (element, definition) in style.elements.iter().enumerate() {
            let mut common = colored(&mline.common, definition.color);
            let linetype = definition.linetype.trim();
            if !linetype.is_empty() && !linetype.eq_ignore_ascii_case("ByBlock") {
                common.linetype = if linetype.eq_ignore_ascii_case("ByLayer") {
                    "ByLayer".to_string()
                } else {
                    linetype.to_string()
                };
                common.linetype_handle = None;
            }
            for (index, vertex) in mline.vertices.iter().enumerate().take(segments) {
                let (start, end) = (point(index, element), point((index + 1) % count, element));
                let length = start.distance(&end);
                if length <= 1e-12 {
                    continue;
                }
                let along = (end - start) * (1.0 / length);
                let stored = vertex
                    .segments
                    .get(element)
                    .map_or(&[][..], |segment| segment.parameters.as_slice());
                // After the miter distance: where the element starts and stops.
                for (from, to) in drawn_pieces(stored.get(1..).unwrap_or(&[]), length) {
                    parts.push(line_part(start + along * from, start + along * to, &common));
                }
            }
        }

        if style.flags.display_joints && low != high {
            let joints = if closed { 0..count } else { 1..count - 1 };
            for index in joints {
                parts.push(line_part(point(index, low), point(index, high), &plain));
            }
        }
        let square = [flags.start_square_cap, flags.end_square_cap];
        for ((shown, index, outward, pairs), square) in caps.iter().zip(square) {
            if !*shown {
                continue;
            }
            if square && low != high {
                parts.push(line_part(point(*index, low), point(*index, high), &plain));
            }
            for pair in pairs {
                let Some((center, radius, from, to)) = cap_arc(*index, *pair, *outward) else {
                    continue;
                };
                parts.push(EntityType::Arc(Arc {
                    common: ex::inherit_common(&plain),
                    center: to_ocs(normal, center),
                    radius,
                    start_angle: from,
                    end_angle: to,
                    thickness: 0.0,
                    normal,
                }));
            }
        }
        parts
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn element_parameters_list_where_it_starts_and_stops() {
        assert_eq!(drawn_pieces(&[], 10.0), vec![(0.0, 10.0)]);
        assert_eq!(drawn_pieces(&[0.0], 10.0), vec![(0.0, 10.0)]);
        assert_eq!(drawn_pieces(&[2.5], 10.0), vec![(2.5, 10.0)]);
        assert_eq!(
            drawn_pieces(&[0.0, 3.0, 5.0], 10.0),
            vec![(0.0, 3.0), (5.0, 10.0)]
        );
        // An element cut away whole is stored as a piece of no length.
        assert!(drawn_pieces(&[0.0, 0.0], 10.0).is_empty());
    }

    #[test]
    fn fill_parameters_list_the_gaps() {
        assert_eq!(uncut_pieces(&[], 10.0), vec![(0.0, 10.0)]);
        assert_eq!(
            uncut_pieces(&[3.0, 5.0], 10.0),
            vec![(0.0, 3.0), (5.0, 10.0)]
        );
        assert_eq!(uncut_pieces(&[0.0, 0.0], 10.0), vec![(0.0, 10.0)]);
    }
}
