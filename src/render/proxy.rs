//! Proxy graphics: the stored picture of an entity whose class is not known.
//!
//! A proxy entity, or an entity of an object enabler that is not loaded,
//! carries a metafile of what its application drew last: primitives
//! (circles, arcs, polylines, polygons, meshes, shells, text, infinite
//! lines) between records that set the current traits (colour, layer,
//! linetype, lineweight, linetype scale, thickness, fill) and push or pop a
//! model transform. AutoCAD plays the stream in order: a trait holds for
//! every primitive after it, a transform for those inside its push and pop.
//!
//! [`proxy_items`] plays a decoded stream into temporary native entities
//! (and texts and faces) with the traits in their common data, so that each
//! is drawn by the code of its own kind. What is not drawn is reported: clip
//! boundaries (types 27 and 28, kept as bytes by the decoder), the face and
//! edge data after a mesh or shell (colours and edge visibility, kept as
//! bytes too) and record types the decoder does not know.

use crate::document::CadDocument;
use crate::entities::{
    BoundaryEdge, BoundaryPath, CheckedProxyGraphicRecord, Ellipse, EntityCommon, EntityType,
    Hatch, Line, LwPolyline, LwVertex, PolylineEdge, Polyline3D, ProxyGraphicCommand, Ray, XLine,
};
use crate::types::{Color, LineWeight, Matrix3, Matrix4, Vector2, Vector3};

/// A text of the stream, placed in world coordinates.
#[derive(Debug, Clone)]
pub(crate) struct ProxyText {
    pub text: String,
    pub position: Vector3,
    pub normal: Vector3,
    pub direction: Vector3,
    pub height: f64,
    pub width_factor: f64,
    pub oblique: f64,
    pub backward: bool,
    pub upside_down: bool,
    /// The font file the record names; empty when it names none.
    pub font_file: String,
}

#[derive(Debug, Clone)]
pub(crate) enum ProxyItem {
    /// Drawn as the entity it is.
    Entity(Box<EntityType>),
    Text(ProxyText),
    /// The faces of a shell: filled, or their edges.
    Faces { rings: Vec<Vec<Vector3>>, fill: bool },
}

/// One primitive with the state it was drawn in.
#[derive(Debug, Clone)]
pub(crate) struct Placed {
    pub item: ProxyItem,
    /// The entity's common data with the current traits.
    pub common: EntityCommon,
    /// The model transform in force, when one was pushed.
    pub matrix: Option<Matrix4>,
    /// The thickness trait as a vector, for primitives that have a normal.
    pub extrude: Option<Vector3>,
}

#[derive(Debug, Default)]
pub(crate) struct ProxyDrawing {
    pub items: Vec<Placed>,
    /// Record types that were met and are not drawn, each once, in order.
    pub undrawn: Vec<u32>,
}

fn boxed(entity: EntityType) -> ProxyItem {
    ProxyItem::Entity(Box::new(entity))
}

fn unit(vector: Vector3) -> Option<Vector3> {
    let length = vector.length();
    (length.is_finite() && length > 1e-12).then(|| vector / length)
}

fn matrix_of(values: &[f64]) -> Option<Matrix4> {
    if values.len() != 16 || values.iter().any(|value| !value.is_finite()) {
        return None;
    }
    let mut matrix = Matrix4::zero();
    for row in 0..4 {
        matrix.m[row].copy_from_slice(&values[row * 4..row * 4 + 4]);
    }
    Some(matrix)
}

fn doubles(bytes: &[u8]) -> Vec<f64> {
    bytes
        .as_chunks::<8>().0.iter()
        .map(|chunk| {
            let mut raw = [0u8; 8];
            raw.copy_from_slice(chunk);
            f64::from_le_bytes(raw)
        })
        .collect()
}

/// An arc of a circle as an ELLIPSE (which is placed in world coordinates):
/// from `start`, a point on the circle, by `sweep` about `normal`.
fn arc_entity(common: &EntityCommon, center: Vector3, start: Vector3, normal: Vector3, sweep: f64) -> Option<EntityType> {
    let normal = unit(normal)?;
    let radius = start - center;
    if !(radius.length() > 1e-12 && sweep.is_finite() && sweep.abs() > 1e-12) {
        return None;
    }
    let mut ellipse = Ellipse::new();
    ellipse.common = common.clone();
    ellipse.center = center;
    ellipse.major_axis = radius;
    ellipse.minor_axis_ratio = 1.0;
    // A clockwise arc is a counter-clockwise one about the opposite normal.
    ellipse.normal = if sweep < 0.0 { -normal } else { normal };
    ellipse.start_parameter = 0.0;
    ellipse.end_parameter = sweep.abs().min(std::f64::consts::TAU);
    Some(EntityType::Ellipse(Box::new(ellipse)))
}

/// Centre and normal of the circle through three points.
fn circle_through(points: &[Vector3; 3]) -> Option<(Vector3, Vector3)> {
    let (a, b) = (points[1] - points[0], points[2] - points[0]);
    let normal = a.cross(&b);
    let area = normal.length_squared();
    if !(area.is_finite() && area > 1e-24) {
        return None;
    }
    // The centre lies at p0 + (|a|² b - |b|² a) x (a x b) / (2 |a x b|²).
    let center = points[0] + (b * a.length_squared() - a * b.length_squared()).cross(&normal) / (2.0 * area);
    Some((center, unit(normal)?))
}

fn line(common: &EntityCommon, start: Vector3, end: Vector3) -> EntityType {
    let mut line = Line::from_coords(start.x, start.y, start.z, end.x, end.y, end.z);
    line.common = common.clone();
    EntityType::Line(line)
}

fn polyline(common: &EntityCommon, points: &[Vector3], closed: bool) -> EntityType {
    let mut poly = Polyline3D::from_points(points.to_vec());
    poly.common = common.clone();
    poly.flags.closed = closed;
    // The dashes of a linetype run on over the vertices.
    poly.flags.linetype_continuous = true;
    EntityType::Polyline3D(Box::new(poly))
}

/// A planar polygon as a solid fill.
fn filled_polygon(common: &EntityCommon, points: &[Vector3]) -> Option<EntityType> {
    let mut normal = Vector3::ZERO;
    for index in 0..points.len() {
        let (a, b) = (points[index], points[(index + 1) % points.len()]);
        normal = normal + Vector3::new((a.y - b.y) * (a.z + b.z), (a.z - b.z) * (a.x + b.x), (a.x - b.x) * (a.y + b.y));
    }
    let normal = unit(normal)?;
    let to_plane = Matrix3::arbitrary_axis(normal).transpose();
    let local: Vec<Vector3> = points.iter().map(|point| to_plane * *point).collect();
    let mut hatch = Hatch::solid();
    hatch.common = common.clone();
    hatch.normal = normal;
    hatch.elevation = local.first()?.z;
    let mut path = BoundaryPath::new();
    path.add_edge(BoundaryEdge::Polyline(PolylineEdge::new(
        local.iter().map(|point| Vector2::new(point.x, point.y)).collect(),
        true,
    )));
    hatch.paths.push(path);
    Some(EntityType::Hatch(Box::new(hatch)))
}

/// The colour of a type 22 record: the method in the top byte (0xC0 by
/// layer, 0xC1 by block, 0xC2 red green blue, 0xC3 a colour index).
fn encoded_color(value: u32) -> Option<Color> {
    let [method, r, g, b] = value.to_be_bytes();
    match method {
        0xC0 => Some(Color::ByLayer),
        0xC1 => Some(Color::ByBlock),
        0xC2 => Some(Color::from_rgb(r, g, b)),
        0xC3 => Some(index_color(u32::from(b))),
        _ => None,
    }
}

fn index_color(index: u32) -> Color {
    match index {
        0 => Color::ByBlock,
        256 => Color::ByLayer,
        _ => u8::try_from(index).map_or(Color::ByLayer, Color::Index),
    }
}

/// Play `records` with the common data `base` of the entity that stores
/// them. Layer and linetype indices count the rows of the drawing's tables
/// in their stored order.
pub(crate) fn proxy_items(
    records: &[CheckedProxyGraphicRecord],
    base: &EntityCommon,
    doc: &CadDocument,
) -> ProxyDrawing {
    use ProxyGraphicCommand as C;
    let mut drawing = ProxyDrawing::default();
    let mut common = base.clone();
    // The stream is not copied into every primitive.
    common.graphic_data = None;
    let mut fill = false;
    let mut thickness = 0.0_f64;
    let mut stack: Vec<Matrix4> = Vec::new();
    let undrawn = |drawing: &mut ProxyDrawing, kind: u32| {
        if !drawing.undrawn.contains(&kind) {
            drawing.undrawn.push(kind);
        }
    };
    let decode_text = |bytes: &[u8]| -> String {
        let bytes = bytes.split(|byte| *byte == 0).next().unwrap_or_default();
        match crate::io::dxf::code_page::encoding_from_code_page(&doc.header.code_page) {
            Some(encoding) => encoding.decode_without_bom_handling(bytes).0.into_owned(),
            None => String::from_utf8_lossy(bytes).into_owned(),
        }
    };
    for record in records {
        let matrix = stack.last().copied();
        let mut push = |drawing: &mut ProxyDrawing, item: ProxyItem, normal: Option<Vector3>| {
            let extrude = normal
                .and_then(unit)
                .filter(|_| thickness.abs() > 1e-12)
                .map(|normal| normal * thickness);
            drawing.items.push(Placed {
                item,
                common: common.clone(),
                matrix,
                extrude,
            });
        };
        let command = match record {
            CheckedProxyGraphicRecord::FillOff => {
                fill = false;
                continue;
            }
            CheckedProxyGraphicRecord::UnicodeText(text) => {
                push(
                    &mut drawing,
                    ProxyItem::Text(ProxyText {
                        text: text.text.clone(),
                        position: text.position,
                        normal: text.normal,
                        direction: text.direction,
                        height: text.height,
                        width_factor: text.width_factor,
                        oblique: text.oblique_angle,
                        backward: false,
                        upside_down: false,
                        font_file: String::new(),
                    }),
                    None,
                );
                continue;
            }
            CheckedProxyGraphicRecord::Unknown { record_type, .. } => {
                undrawn(&mut drawing, *record_type);
                continue;
            }
            CheckedProxyGraphicRecord::Command(command) => command,
        };
        match command {
            C::Extents(_) | C::SelectionMarker(_) | C::PlotStyleName(_) | C::Compatibility51Zero => {}
            C::Circle { center, radius, normal } => {
                let Some(axis) = unit(*normal) else { continue };
                let start = *center + Matrix3::arbitrary_axis(axis) * Vector3::UNIT_X * *radius;
                if let Some(entity) = arc_entity(&common, *center, start, axis, std::f64::consts::TAU) {
                    push(&mut drawing, boxed(entity), Some(axis));
                }
            }
            C::Circle3(points) => {
                if let Some((center, normal)) = circle_through(points) {
                    if let Some(entity) = arc_entity(&common, center, points[0], normal, std::f64::consts::TAU) {
                        push(&mut drawing, boxed(entity), Some(normal));
                    }
                }
            }
            C::CircularArc { center, radius, normal, start_direction, sweep_angle, arc_type } => {
                let (Some(axis), Some(toward)) = (unit(*normal), unit(*start_direction)) else {
                    continue;
                };
                let start = *center + toward * *radius;
                let Some(entity) = arc_entity(&common, *center, start, axis, *sweep_angle) else {
                    continue;
                };
                push(&mut drawing, boxed(entity), Some(axis));
                let (sin, cos) = sweep_angle.sin_cos();
                let end = *center + (toward * cos + axis.cross(&toward) * sin) * *radius;
                arc_closure(&mut drawing, &mut push, &common, *arc_type, *center, start, end);
            }
            C::CircularArc3 { points, arc_type } => {
                let Some((center, normal)) = circle_through(points) else {
                    // Three points in line: the two segments.
                    push(&mut drawing, boxed(polyline(&common, points, false)), None);
                    continue;
                };
                // The arc runs from the first point through the second to
                // the third, about the normal of that turn.
                let angle = |point: Vector3| {
                    let (a, b) = (points[0] - center, point - center);
                    let angle = a.cross(&b).dot(&normal).atan2(a.dot(&b));
                    if angle < 0.0 { angle + std::f64::consts::TAU } else { angle }
                };
                let sweep = angle(points[2]);
                if let Some(entity) = arc_entity(&common, center, points[0], normal, sweep) {
                    push(&mut drawing, boxed(entity), Some(normal));
                }
                arc_closure(&mut drawing, &mut push, &common, *arc_type, center, points[0], points[2]);
            }
            C::Polyline(points) => {
                if points.len() >= 2 {
                    push(&mut drawing, boxed(polyline(&common, points, false)), None);
                }
            }
            C::PolylineWithNormal { vertices, normal } => {
                if vertices.len() >= 2 {
                    push(&mut drawing, boxed(polyline(&common, vertices, false)), Some(*normal));
                }
            }
            C::Polygon(points) => {
                if points.len() < 2 {
                    continue;
                }
                let filled = if fill && points.len() >= 3 { filled_polygon(&common, points) } else { None };
                let entity = filled.unwrap_or_else(|| polyline(&common, points, true));
                push(&mut drawing, boxed(entity), None);
            }
            C::LwPolyline(source) => {
                let mut poly = LwPolyline::new();
                poly.common = common.clone();
                poly.is_closed = source.is_closed();
                poly.constant_width = source.const_width.unwrap_or(0.0);
                poly.elevation = source.elevation.unwrap_or(0.0);
                poly.thickness = source.thickness.unwrap_or(0.0);
                if let Some(normal) = source.extrusion.and_then(unit) {
                    poly.normal = normal;
                }
                poly.vertices = source
                    .points
                    .iter()
                    .enumerate()
                    .map(|(index, point)| {
                        let mut vertex = LwVertex::new(Vector2::new(point[0], point[1]));
                        vertex.bulge = source.bulges.get(index).copied().unwrap_or(0.0);
                        if let Some(widths) = source.widths.get(index) {
                            vertex.start_width = widths[0];
                            vertex.end_width = widths[1];
                        }
                        vertex
                    })
                    .collect();
                // Its own thickness is extruded where it is drawn.
                let normal = (poly.thickness.abs() <= 1e-12).then_some(poly.normal);
                push(&mut drawing, boxed(EntityType::LwPolyline(poly)), normal);
            }
            C::Mesh { rows, columns, vertices, traits } => {
                let (Ok(m), Ok(n)) = (i16::try_from(*rows), i16::try_from(*columns)) else {
                    continue;
                };
                let mut mesh = crate::entities::polygon_mesh::PolygonMesh::new();
                mesh.common = common.clone();
                mesh.m_vertex_count = m;
                mesh.n_vertex_count = n;
                mesh.vertices = vertices
                    .iter()
                    .map(|point| crate::entities::polygon_mesh::PolygonMeshVertex::at(*point))
                    .collect();
                push(&mut drawing, boxed(EntityType::PolygonMesh(mesh)), None);
                if !traits.is_empty() {
                    undrawn(&mut drawing, 8);
                }
            }
            C::Shell { vertices, face_list, traits } => {
                let mut rings = Vec::new();
                let mut at = 0;
                while at < face_list.len() {
                    let count = face_list[at].unsigned_abs() as usize;
                    let hole = face_list[at] < 0;
                    let Some(indices) = face_list.get(at + 1..at + 1 + count) else {
                        break;
                    };
                    at += 1 + count;
                    let ring: Option<Vec<Vector3>> = indices
                        .iter()
                        .map(|index| usize::try_from(*index).ok().and_then(|index| vertices.get(index)).copied())
                        .collect();
                    match ring {
                        // A hole in the face before it: its edges show, and
                        // a filled shell is listed as approximated.
                        Some(ring) if hole && fill => {
                            push(&mut drawing, boxed(polyline(&common, &ring, true)), None);
                            undrawn(&mut drawing, 9);
                        }
                        Some(ring) if ring.len() >= 2 => rings.push(ring),
                        _ => {}
                    }
                }
                if !rings.is_empty() {
                    push(&mut drawing, ProxyItem::Faces { rings, fill }, None);
                }
                if !traits.is_empty() {
                    undrawn(&mut drawing, 9);
                }
            }
            C::XLine(points) => {
                let mut xline = XLine::from_points(points[0], points[1]);
                xline.common = common.clone();
                push(&mut drawing, boxed(EntityType::XLine(xline)), None);
            }
            C::Ray(points) => {
                let mut ray = Ray::from_points(points[0], points[1]);
                ray.common = common.clone();
                push(&mut drawing, boxed(EntityType::Ray(ray)), None);
            }
            C::StyledUnicodeText(text) => push(
                &mut drawing,
                ProxyItem::Text(ProxyText {
                    text: text.text.clone(),
                    position: text.position,
                    normal: text.normal,
                    direction: text.direction,
                    height: text.height,
                    width_factor: text.width_factor,
                    oblique: text.oblique_angle,
                    backward: text.text_flags[0],
                    upside_down: text.text_flags[1],
                    font_file: text.font_file.clone(),
                }),
                None,
            ),
            C::LegacyText(text) => {
                let styling = text.styling.as_ref();
                push(
                    &mut drawing,
                    ProxyItem::Text(ProxyText {
                        text: decode_text(&text.text),
                        position: text.position,
                        normal: text.normal,
                        direction: text.direction,
                        height: text.height,
                        width_factor: text.width_factor,
                        oblique: text.oblique_angle,
                        backward: styling.is_some_and(|style| style.text_flags[0]),
                        upside_down: styling.is_some_and(|style| style.text_flags[1]),
                        font_file: styling.map(|style| decode_text(&style.font_file)).unwrap_or_default(),
                    }),
                    None,
                );
            }
            C::ColorIndex(index) => {
                common.color = index_color(*index);
                common.color_name = None;
                common.color_book_handle = None;
            }
            C::EncodedColor(value) => {
                if let Some(color) = encoded_color(*value) {
                    common.color = color;
                    common.color_name = None;
                    common.color_book_handle = None;
                }
            }
            C::LayerIndex(index) => {
                if let Some(layer) = doc.layers.iter().nth(*index as usize) {
                    common.layer = layer.name.clone();
                    common.layer_handle = None;
                }
            }
            C::LineTypeIndex(index) => {
                let name = match index {
                    32767 => Some("ByLayer".to_string()),
                    32766 => Some("ByBlock".to_string()),
                    _ => doc.line_types.iter().nth(*index as usize).map(|linetype| linetype.name.clone()),
                };
                if let Some(name) = name {
                    common.linetype = name;
                    common.linetype_handle = None;
                }
            }
            C::LineWeight(value) => {
                if let Ok(value) = i16::try_from(*value) {
                    common.line_weight = LineWeight::from_value(value);
                }
            }
            C::LineTypeScale(scale) => {
                if scale.is_finite() && *scale > 0.0 {
                    common.linetype_scale = *scale;
                }
            }
            C::Thickness(value) => thickness = if value.is_finite() { *value } else { 0.0 },
            C::Fill(on) => fill = *on,
            C::PushTransform(values) => {
                let own = matrix_of(values).unwrap_or_else(Matrix4::identity);
                stack.push(stack.last().map_or(own, |outer| *outer * own));
            }
            C::PushTransform2(bytes) => {
                // The second form: a matrix, or the normal of a plane (the
                // arbitrary-axis frame of that normal).
                let values = doubles(bytes);
                let own = match values.len() {
                    16 if bytes.len() == 128 => matrix_of(&values),
                    3 if bytes.len() == 24 => unit(Vector3::new(values[0], values[1], values[2]))
                        .map(|normal| Matrix4::from_matrix3(Matrix3::arbitrary_axis(normal))),
                    _ => None,
                };
                if own.is_none() {
                    undrawn(&mut drawing, 30);
                }
                let own = own.unwrap_or_else(Matrix4::identity);
                stack.push(stack.last().map_or(own, |outer| *outer * own));
            }
            C::PopTransform => {
                stack.pop();
            }
            // The boundary is kept as bytes: what is inside is drawn unclipped.
            C::PushClip(_) => undrawn(&mut drawing, 27),
            C::PopClip => {}
        }
    }
    drawing
}

/// The closing lines of a sector (type 1: the two radii) or of a chord arc
/// (type 2: the chord).
fn arc_closure(
    drawing: &mut ProxyDrawing,
    push: &mut impl FnMut(&mut ProxyDrawing, ProxyItem, Option<Vector3>),
    common: &EntityCommon,
    arc_type: i32,
    center: Vector3,
    start: Vector3,
    end: Vector3,
) {
    match arc_type {
        1 => push(drawing, boxed(polyline(common, &[start, center, end], false)), None),
        2 => push(drawing, boxed(line(common, start, end)), None),
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn circle_through_three_points_finds_centre_and_normal() {
        let (center, normal) = circle_through(&[
            Vector3::new(3.0, 1.0, 5.0),
            Vector3::new(1.0, 3.0, 5.0),
            Vector3::new(-1.0, 1.0, 5.0),
        ])
        .unwrap();
        assert!((center - Vector3::new(1.0, 1.0, 5.0)).length() < 1e-12, "{center:?}");
        assert!((normal - Vector3::new(0.0, 0.0, 1.0)).length() < 1e-12);
        assert!(circle_through(&[Vector3::ZERO, Vector3::UNIT_X, Vector3::UNIT_X * 2.0]).is_none());
    }

    #[test]
    fn encoded_colours_decode_by_their_method_byte() {
        assert_eq!(encoded_color(0xC000_0000), Some(Color::ByLayer));
        assert_eq!(encoded_color(0xC100_0000), Some(Color::ByBlock));
        assert_eq!(encoded_color(0xC2FF_8001), Some(Color::from_rgb(255, 128, 1)));
        assert_eq!(encoded_color(0xC300_0005), Some(Color::Index(5)));
        assert_eq!(encoded_color(0x0000_0005), None);
    }
}
