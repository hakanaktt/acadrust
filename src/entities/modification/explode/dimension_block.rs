//! The content of a dimension's graphics block (`*D`) as ACAD writes it: the
//! parts on the dimension's layer in the style's colours, ByBlock where the
//! style says ByBlock, and the definition points on `Defpoints`.

use super::*;

/// An arrowhead of a dimension block.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum DimensionArrow {
    /// The default closed filled arrow: a SOLID.
    Closed,
    /// `_None`: nothing.
    Suppressed,
    /// A tick block such as `_Oblique`, inserted at the tip, DIMASZ in size.
    Tick(String),
}

type Built = Result<Vec<EntityType>, &'static str>;

/// The entities of `dim`'s block, `style` being its style with the
/// dimension's overrides applied and `arrows` its first and second arrows.
/// `ink` measures the text; `None` from it falls back to nominal widths.
pub(crate) fn dimension_block_entities(
    dim: &Dimension,
    style: &DimStyle,
    arrows: &[DimensionArrow; 2],
    ink: TextInk<'_>,
) -> Built {
    if style.dimtsz > 0.0 {
        return Err("tick marks drawn by DIMTSZ are not built");
    }
    let mut dim = dim.clone();
    let common = &mut dim.base_mut().common;
    common.color = Color::ByBlock;
    common.color_name = None;
    common.color_book_handle = None;
    common.line_weight = LineWeight::ByBlock;
    common.transparency = Transparency::ByBlock;
    common.linetype = String::new();
    common.linetype_handle = None;
    let flat = dim.base().normal.distance(&Vector3::UNIT_Z) <= 1.0e-9;
    let ticks = arrows.iter().any(|a| matches!(a, DimensionArrow::Tick(_)));
    let mut parts = match &dim {
        Dimension::Linear(_) | Dimension::Aligned(_) => {
            if ticks && !flat {
                return Err("tick arrows off the XY plane are not built");
            }
            linear(&dim, style, arrows, ink)
        }
        Dimension::Angular2Ln(_)
        | Dimension::Angular3Pt(_)
        | Dimension::Radius(_)
        | Dimension::Diameter(_)
            if !flat =>
        {
            Err("a dimension off the XY plane is not built")
        }
        _ if ticks => Err("tick arrows are built for linear and aligned dimensions only"),
        Dimension::Angular2Ln(d) => angular(
            AngularFrame::of(d)?,
            [(d.first_point, d.second_point), (d.angle_vertex, d.definition_point)],
            &dim,
            style,
            arrows,
            ink,
        ),
        // The extension lines of a three-point angle start at its points.
        Dimension::Angular3Pt(d) => angular(
            AngularFrame::of_points(d)?,
            [(d.first_point, d.first_point), (d.second_point, d.second_point)],
            &dim,
            style,
            arrows,
            ink,
        ),
        Dimension::Radius(d) => {
            radial(&dim, style, d.angle_vertex, d.definition_point, None, arrows, ink)
        }
        Dimension::Diameter(d) => radial(
            &dim,
            style,
            d.center(),
            d.angle_vertex,
            Some(d.definition_point),
            arrows,
            ink,
        ),
        _ => Err("only linear, aligned, angular, radius and diameter blocks are built"),
    }?;
    // Arrows and text carry no lineweight of their own. The text's extents
    // (groups 42 and 43) are written as ACAD writes them, with the width its
    // place was worked out from.
    for part in &mut parts {
        if matches!(part, EntityType::Solid(_) | EntityType::MText(_)) {
            part.common_mut().line_weight = LineWeight::ByLayer;
        }
        if let EntityType::MText(text) = part {
            let (width, height) = measured(&mut *ink, &text.value, text.height, style);
            text.extents_width = width;
            text.extents_height = height;
        }
    }
    let base = dim.base();
    let points: Vec<Vector3> = match &dim {
        Dimension::Linear(d) => vec![d.first_point, d.second_point, d.definition_point],
        Dimension::Aligned(d) => vec![d.first_point, d.second_point, d.definition_point],
        Dimension::Angular2Ln(d) => vec![
            AngularFrame::of(d).map_or(d.dimension_arc, |frame| frame.arc_point(base)),
            d.first_point,
            d.angle_vertex,
            d.second_point,
            d.definition_point,
        ],
        Dimension::Angular3Pt(d) => vec![
            AngularFrame::of_points(d).map_or(d.definition_point, |frame| frame.arc_point(base)),
            d.first_point,
            d.second_point,
            d.angle_vertex,
        ],
        Dimension::Radius(d) => vec![d.definition_point, d.angle_vertex],
        Dimension::Diameter(d) => vec![d.angle_vertex, d.definition_point],
        _ => Vec::new(),
    };
    for location in points {
        let mut common = inherit_common(&base.common);
        common.layer = "Defpoints".to_owned();
        common.layer_handle = None;
        common.line_weight = LineWeight::ByLayer;
        parts.push(EntityType::Point(Point {
            common,
            location,
            thickness: 0.0,
            normal: base.normal,
            x_axis_angle: 0.0,
        }));
    }
    Ok(parts)
}

/// The dimension's common data in a style colour, lineweight and, when the
/// style names one, linetype.
fn styled(
    common: &EntityCommon,
    index: i16,
    exact: Option<Color>,
    weight: i16,
    linetype: Handle,
) -> EntityCommon {
    let mut own = common.clone();
    own.color = exact.unwrap_or_else(|| Color::from_index(index));
    own.line_weight = LineWeight::from_value(weight);
    if !linetype.is_null() {
        in_linetype(&mut own, linetype);
    }
    own
}

/// The dimension line's part: DIMCLRD, DIMLWD and DIMLTYPE.
fn line_part(common: &EntityCommon, style: &DimStyle) -> EntityCommon {
    styled(
        common,
        style.dimclrd,
        style.dimclrd_true_color,
        style.dimlwd,
        style.dimltex_handle,
    )
}

/// The first (`second` false) or second extension line's part: DIMCLRE,
/// DIMLWE and DIMLTEX1 or DIMLTEX2.
fn extension_part(common: &EntityCommon, style: &DimStyle, second: bool) -> EntityCommon {
    let linetype = if second {
        style.dimltex2_handle
    } else {
        style.dimltex1_handle
    };
    styled(
        common,
        style.dimclre,
        style.dimclre_true_color,
        style.dimlwe,
        linetype,
    )
}

/// The dimension's text, coloured DIMCLRT; `None` when it is suppressed.
fn text_part(
    dim: &Dimension,
    style: &DimStyle,
    rotation: Option<f64>,
    at: Vector3,
) -> Option<EntityType> {
    let base = dim.base();
    let value = dimension_text_value(dim, Some(style))?;
    let mut text = dimension_mtext(base, value, Some(style), at);
    let colour = style
        .dimclrt_true_color
        .unwrap_or_else(|| Color::from_index(style.dimclrt));
    text.common_mut().color = colour;
    if let (EntityType::MText(m), Some(rotation)) = (&mut text, rotation) {
        m.rotation = rotation;
    }
    Some(text)
}

/// Width and height of text `height` high, from character counts: there are
/// no fonts here to measure it with.
fn text_size(value: &str, height: f64) -> (f64, f64) {
    let value = value.strip_prefix("\\A1;").unwrap_or(value);
    let value = value
        .replace("\\U+00B0", "\u{b0}")
        .replace("\\U+2205", "\u{2205}");
    let value = value.as_str();
    let lines = value.split("\\P");
    let count = lines.clone().count() as f64;
    let widest = lines
        .map(crate::entities::text::estimated_width_in_heights)
        .fold(0.0, f64::max);
    (widest * height, height * count)
}

/// Width and height of the dimension's `value` at `height`, as `ink`
/// measures it in the style's text style, else from character counts.
fn measured(ink: TextInk<'_>, value: &str, height: f64, style: &DimStyle) -> (f64, f64) {
    let mut probe = MText::with_value(value.to_owned(), Vector3::ZERO)
        .with_height(height)
        .with_width(0.0);
    probe.style = style.dimtxsty.clone();
    ink(&probe).unwrap_or_else(|| text_size(value, height))
}

/// The unit vector a text turned `rotation` reads up along.
fn up(rotation: f64) -> Vector3 {
    Vector3::new(-rotation.sin(), rotation.cos(), 0.0)
}

/// An arrow pointing at `tip` from `toward`. ACAD draws some arrows as its
/// arrow block mirrored, which lists a closed arrow's base corners the other
/// way round: `mirrored` says which.
fn arrow_part(
    kind: &DimensionArrow,
    tip: Vector3,
    toward: Vector3,
    size: f64,
    common: &EntityCommon,
    normal: Vector3,
    mirrored: bool,
) -> Option<EntityType> {
    if size <= 0.0 {
        return None;
    }
    match kind {
        DimensionArrow::Closed => match dimension_style_arrow(tip, toward, size, common, normal) {
            EntityType::Solid(mut solid) if mirrored => {
                std::mem::swap(&mut solid.first_corner, &mut solid.second_corner);
                Some(EntityType::Solid(solid))
            }
            other => Some(other),
        },
        DimensionArrow::Suppressed => None,
        DimensionArrow::Tick(name) => {
            let away = tip - toward;
            let mut insert = Insert::new(name.clone(), tip).with_uniform_scale(size);
            insert.common = inherit_common(common);
            insert.rotation = away.y.atan2(away.x);
            insert.normal = normal;
            Some(EntityType::Insert(Box::new(insert)))
        }
    }
}

/// Linear and aligned: the exploded dimension, with the arrows as the style
/// names them. A tick leaves the dimension line whole to its tip and DIMDLE
/// past it; no arrow leaves it whole to the tip.
fn linear(
    dim: &Dimension,
    style: &DimStyle,
    arrows: &[DimensionArrow; 2],
    ink: TextInk<'_>,
) -> Built {
    let base = dim.base();
    let (first, second, on_line, direction) = match dim {
        Dimension::Linear(d) => (
            d.first_point,
            d.second_point,
            d.definition_point,
            Matrix3::arbitrary_axis(base.normal)
                * Vector3::new(d.rotation.cos(), d.rotation.sin(), 0.0),
        ),
        Dimension::Aligned(d) => (
            d.first_point,
            d.second_point,
            d.definition_point,
            d.second_point - d.first_point,
        ),
        _ => return Err("not a linear dimension"),
    };
    let direction = direction.normalize();
    if direction.length_squared() <= 1.0e-20 {
        return Err("the dimension has no direction");
    }
    let project = |point: Vector3| on_line + direction * (point - on_line).dot(&direction);
    let tips = [project(first), project(second)];
    let scale = dimension_scale(style);
    let size = (style.dimasz * scale).abs();
    let reach = size.min(tips[0].distance(&tips[1]) * 0.5);
    let mut ink = |text: &MText| ink(text).or_else(|| Some(text_size(&text.value, text.height)));
    let mut parts: Vec<EntityType> = explode_dimension_measured(dim, Some(style), &mut ink)
        .into_iter()
        .filter(|part| !matches!(part, EntityType::Solid(_)))
        .collect();
    // Text clear of the line leaves the line in one piece, not two halves
    // meeting under the text.
    let mut index = 1;
    while index < parts.len() {
        if let (EntityType::Line(a), EntityType::Line(b)) = (&parts[index - 1], &parts[index]) {
            let near = 1.0e-9 * a.end.length().max(1.0);
            let along = (a.end - a.start).normalize().dot(&(b.end - b.start).normalize());
            if a.end.distance(&b.start) <= near && along > 1.0 - 1.0e-12 {
                let end = b.end;
                parts.remove(index);
                if let EntityType::Line(a) = &mut parts[index - 1] {
                    a.end = end;
                }
                continue;
            }
        }
        index += 1;
    }
    let line_common = line_part(&base.common, style);
    let mut heads = Vec::new();
    for (index, kind) in arrows.iter().enumerate() {
        let (tip, toward) = (tips[index], tips[1 - index]);
        let inward = (toward - tip).normalize();
        let end = match kind {
            DimensionArrow::Closed if size > 0.0 => None,
            DimensionArrow::Tick(_) => Some(tip - inward * (style.dimdle * scale).abs()),
            _ => Some(tip),
        };
        if let Some(end) = end {
            let limit = tip + inward * reach;
            let near = 1.0e-9 * limit.length().max(1.0);
            for part in &mut parts {
                if let EntityType::Line(line) = part {
                    for point in [&mut line.start, &mut line.end] {
                        if point.distance(&limit) <= near {
                            *point = end;
                        }
                    }
                }
            }
        }
        // The second arrow is the first one mirrored.
        heads.extend(arrow_part(kind, tip, toward, size, &line_common, base.normal, index == 1));
    }
    let at = parts
        .iter()
        .position(|part| matches!(part, EntityType::MText(_)))
        .unwrap_or(parts.len());
    parts.splice(at..at, heads);
    Ok(parts)
}

fn cross(a: Vector3, b: Vector3) -> f64 {
    a.x * b.y - a.y * b.x
}

/// The angle of `direction`, turned to read left to right.
fn reading(angle: f64) -> f64 {
    let mut angle = angle.rem_euclid(2.0 * PI);
    if angle > PI * 0.5 + 1.0e-9 && angle <= PI * 1.5 + 1.0e-9 {
        angle -= PI;
    }
    angle
}

/// Angular between two lines: the arc through the arc point between the two
/// lines, broken at text standing on it (DIMTAD 0), extension lines where
/// the arc misses a line.
/// Where an angular two-line dimension's arc lies: its centre at the lines'
/// vertex, the rays from it whose sector holds the arc point, and the arc's
/// radius, start angle and sweep.
struct AngularFrame {
    vertex: Vector3,
    rays: [Vector3; 2],
    radius: f64,
    start: f64,
    sweep: f64,
    /// Which ray the arc starts on (the first or the second line's).
    arrow_order: [usize; 2],
}

impl AngularFrame {
    fn of(d: &DimensionAngular2Ln) -> Result<Self, &'static str> {
        let first = d.second_point - d.first_point;
        let second = d.definition_point - d.angle_vertex;
        let det = cross(first, second);
        if det.abs() <= 1.0e-12 * first.length() * second.length() {
            return Err("the dimension's lines are parallel");
        }
        let vertex = d.first_point + first * (cross(d.angle_vertex - d.first_point, second) / det);
        let vertex = Vector3::new(vertex.x, vertex.y, d.angle_vertex.z);
        let arc = d.dimension_arc - vertex;
        let radius = arc.x.hypot(arc.y);
        if radius <= 1.0e-12 {
            return Err("the arc point is the lines' vertex");
        }
        let toward = |line: Vector3, along: f64| {
            let unit = Vector3::new(line.x, line.y, 0.0).normalize();
            if along < 0.0 {
                unit * -1.0
            } else {
                unit
            }
        };
        let rays = [
            toward(first, cross(arc, second) / det),
            toward(second, cross(first, arc) / det),
        ];
        let sweep = rays[0].dot(&rays[1]).clamp(-1.0, 1.0).acos();
        let (start_ray, arrow_order) = if cross(rays[0], rays[1]) >= 0.0 {
            (rays[0], [0, 1])
        } else {
            (rays[1], [1, 0])
        };
        Ok(Self {
            vertex,
            rays,
            radius,
            start: start_ray.y.atan2(start_ray.x),
            sweep,
            arrow_order,
        })
    }

    /// A three-point angle: the rays from the vertex through its two
    /// points, and of the two sectors between them the one the arc point
    /// lies in, more than half a turn when it lies outside the smaller one.
    fn of_points(d: &DimensionAngular3Pt) -> Result<Self, &'static str> {
        let vertex = d.angle_vertex;
        let flat = |v: Vector3| Vector3::new(v.x, v.y, 0.0);
        let first = flat(d.first_point - vertex);
        let second = flat(d.second_point - vertex);
        let arc = flat(d.definition_point - vertex);
        if first.length() <= 1.0e-12 || second.length() <= 1.0e-12 {
            return Err("a point of the angle is its vertex");
        }
        let radius = arc.length();
        if radius <= 1.0e-12 {
            return Err("the arc point is the angle's vertex");
        }
        let rays = [first.normalize(), second.normalize()];
        let angle = |v: Vector3| v.y.atan2(v.x);
        let (a, b) = (angle(rays[0]), angle(rays[1]));
        let between = (b - a).rem_euclid(2.0 * PI);
        if between <= 1.0e-12 {
            return Err("the angle's points lie on one ray");
        }
        let (start, sweep, arrow_order) = if (angle(arc) - a).rem_euclid(2.0 * PI) <= between {
            (a, between, [0, 1])
        } else {
            (b, 2.0 * PI - between, [1, 0])
        };
        Ok(Self {
            vertex,
            rays,
            radius,
            start,
            sweep,
            arrow_order,
        })
    }

    fn at(&self, angle: f64) -> Vector3 {
        self.vertex + Vector3::new(angle.cos(), angle.sin(), 0.0) * self.radius
    }

    /// The arc point ACAD draws on Defpoints: a third of the arc from its
    /// start, or two thirds when the text was moved to the first half.
    fn arc_point(&self, base: &DimensionBase) -> Vector3 {
        let middle = self.start + self.sweep * 0.5;
        let text = base.text_middle_point - self.vertex;
        let off_middle = (text.y.atan2(text.x) - middle + PI).rem_euclid(2.0 * PI) - PI;
        let before = base.text_user_positioned && off_middle < -1.0e-6;
        self.at(self.start + self.sweep * if before { 2.0 } else { 1.0 } / 3.0)
    }
}

/// Angular between two lines: the arc through the arc point between the two
/// lines, broken at text standing on it (DIMTAD 0), extension lines where
/// the arc misses a line.
fn angular(
    frame: AngularFrame,
    lines: [(Vector3, Vector3); 2],
    dim: &Dimension,
    style: &DimStyle,
    arrows: &[DimensionArrow; 2],
    ink: TextInk<'_>,
) -> Built {
    let base = dim.base();
    let AngularFrame {
        vertex,
        rays,
        radius,
        start,
        sweep,
        arrow_order,
    } = frame;
    let end = start + sweep;
    let at = |angle: f64| frame.at(angle);

    let scale = dimension_scale(style);
    let size = (style.dimasz * scale).abs();
    let gap = (style.dimgap * scale).abs();
    let height = (style.dimtxt * scale).abs();
    let line_common = line_part(&base.common, style);
    let extension_commons = [
        extension_part(&base.common, style, false),
        extension_part(&base.common, style, true),
    ];
    let mut parts = Vec::new();

    // Extension lines, from DIMEXO off the line's nearer end to DIMEXE past
    // the arc.
    let suppressed = [style.dimse1, style.dimse2];
    for index in 0..2 {
        if suppressed[index] {
            continue;
        }
        let ray = rays[index];
        let (p, q) = lines[index];
        let (near, far) = {
            let (a, b) = ((p - vertex).dot(&ray), (q - vertex).dot(&ray));
            (a.min(b), a.max(b))
        };
        let (exo, exe) = (style.dimexo.max(0.0) * scale, style.dimexe.max(0.0) * scale);
        let span = if radius > far + 1.0e-9 {
            Some((far + exo, radius + exe))
        } else if radius < near - 1.0e-9 {
            Some((near - exo, radius - exe))
        } else {
            None
        };
        if let Some((from, to)) = span {
            parts.push(line_entity(
                vertex + ray * from,
                vertex + ray * to,
                0.0,
                base.normal,
                &extension_commons[index],
            ));
        }
    }

    // The arc, short of each closed arrow by the arrow's length.
    let step = size / radius;
    let cut = |kind: &DimensionArrow| {
        if matches!(kind, DimensionArrow::Closed) {
            step
        } else {
            0.0
        }
    };
    let low = start + cut(&arrows[arrow_order[0]]);
    let high = end - cut(&arrows[arrow_order[1]]);
    let text = dimension_text_value(dim, Some(style));
    let turn = |angle: f64| {
        if style.dimtih || base.text_rotation.abs() > 1.0e-12 {
            None
        } else {
            Some(reading(angle + PI * 0.5))
        }
    };
    let size_of = |ink: TextInk<'_>, text: &str| measured(ink, text, height, style);
    // Text nobody placed stands halfway along the arc: on it, or with
    // DIMTAD clear of it by DIMGAP on the side the text reads up to.
    let (text_angle, text_at) = if base.text_user_positioned {
        let mid = base.text_middle_point - vertex;
        (start + (mid.y.atan2(mid.x) - start).rem_euclid(2.0 * PI), base.text_middle_point)
    } else {
        let angle = start + sweep * 0.5;
        let on_arc = at(angle);
        let place = match &text {
            Some(text) if style.dimtad != 0 => {
                let rotation = turn(angle).unwrap_or(base.text_rotation);
                let (_, tall) = size_of(&mut *ink, text);
                on_arc + up(rotation) * (gap + tall * 0.5)
            }
            _ => on_arc,
        };
        (angle, place)
    };
    let mut pieces = vec![(low, high)];
    if let Some(text) = &text {
        if style.dimtad == 0 && text_angle > low && text_angle < high {
            let (width, ink) = size_of(&mut *ink, text);
            let rotation = turn(text_angle).unwrap_or(base.text_rotation);
            let along = (text_angle + PI * 0.5 - rotation).cos().abs();
            let across = (text_angle + PI * 0.5 - rotation).sin().abs();
            let reach = ((ink * 0.5 + gap) / across).min((width * 0.5 + gap) / along);
            let half = reach / radius;
            pieces = vec![(low, text_angle - half), (text_angle + half, high)];
        }
    }
    for (from, to) in pieces {
        if to - from > 1.0e-12 {
            parts.push(EntityType::Arc(Arc {
                common: inherit_common(&line_common),
                center: vertex,
                radius,
                start_angle: normalize_angle(from),
                end_angle: normalize_angle(to),
                thickness: 0.0,
                normal: base.normal,
            }));
        }
    }
    let ends = [(start, start + step), (end, end - step)];
    for (slot, (tip, toward)) in arrow_order.iter().zip(ends) {
        parts.extend(arrow_part(
            &arrows[*slot],
            at(tip),
            at(toward),
            size,
            &line_common,
            base.normal,
            // Both arrows of an angular dimension are mirrored.
            true,
        ));
    }
    parts.extend(text_part(dim, style, turn(text_angle), text_at));
    Ok(parts)
}

/// Radius and diameter: one arrow at `tip` on the curve, its leader to the
/// text (with a DIMASZ landing under horizontal text), and DIMCEN's centre
/// mark when the text is outside. `far` is a diameter's other chord point.
fn radial(
    dim: &Dimension,
    style: &DimStyle,
    center: Vector3,
    tip: Vector3,
    far: Option<Vector3>,
    arrows: &[DimensionArrow; 2],
    ink: TextInk<'_>,
) -> Built {
    let base = dim.base();
    // Which of the two arrows a radial dimension draws is not settled here.
    if arrows[0] != arrows[1] {
        return Err("a radial dimension with two different arrows is not built");
    }
    let radius = Vector3::new(tip.x - center.x, tip.y - center.y, 0.0);
    if radius.length() <= 1.0e-12 {
        return Err("the dimension has no radius");
    }
    let unit = radius.normalize();
    let mut text_at = base.text_middle_point;
    let outside = (text_at - center).length() > radius.length();
    let horizontal = if outside { style.dimtoh } else { style.dimtih };
    let scale = dimension_scale(style);
    let size = (style.dimasz * scale).abs();
    let gap = (style.dimgap * scale).abs();
    let height = (style.dimtxt * scale).abs();
    let outward = if outside { unit } else { unit * -1.0 };
    let arrow_base = tip + outward * size;
    let line_common = line_part(&base.common, style);
    let value = dimension_text_value(dim, Some(style)).unwrap_or_default();
    let (width, tall) = measured(ink, &value, height, style);
    let mut parts = Vec::new();
    let mut rotation = None;
    if horizontal {
        if style.dimtad != 0 {
            return Err("horizontal radial text off its landing (DIMTAD) is not built");
        }
        let side = if text_at.x >= arrow_base.x { 1.0 } else { -1.0 };
        let landing = text_at - Vector3::new(side * (width * 0.5 + gap), 0.0, 0.0);
        let elbow = landing - Vector3::new(side * size, 0.0, 0.0);
        parts.push(line_entity(landing, elbow, 0.0, base.normal, &line_common));
        parts.push(line_entity(elbow, arrow_base, 0.0, base.normal, &line_common));
    } else {
        if !outside {
            return Err("radial text along its leader is built only outside the curve");
        }
        let turned = reading(unit.y.atan2(unit.x));
        if !base.text_user_positioned {
            // ACAD starts the text two arrows and DIMGAP past the tip, and
            // with DIMTAD sets it clear of the leader on its upper side.
            text_at = tip + outward * (2.0 * size + gap + width * 0.5);
            if style.dimtad != 0 {
                text_at = text_at + up(turned) * (gap + tall * 0.5);
            }
        }
        let along = (text_at - tip).dot(&outward);
        // Text on the leader (DIMTAD 0) ends it DIMGAP short of the text;
        // text above it has the leader run on under it.
        let reach = if style.dimtad == 0 {
            along - width * 0.5 - gap
        } else {
            along + width * 0.5 + gap
        };
        if reach > size {
            parts.push(line_entity(arrow_base, tip + outward * reach, 0.0, base.normal, &line_common));
        }
        rotation = Some(turned);
    }
    if base.text_rotation.abs() > 1.0e-12 {
        rotation = None;
    }
    parts.extend(text_part(dim, style, rotation, text_at));
    if outside && style.dimtofl {
        if far.is_some() {
            return Err("a diameter's line inside the circle (DIMTOFL) is not built");
        }
        parts.push(line_entity(center, tip, 0.0, base.normal, &line_common));
    } else if outside && style.dimcen != 0.0 {
        if style.dimcen < 0.0 {
            return Err("centre lines (negative DIMCEN) are not built");
        }
        let mark = style.dimcen * scale;
        for offset in [Vector3::new(mark, 0.0, 0.0), Vector3::new(0.0, mark, 0.0)] {
            parts.push(line_entity(
                center - offset,
                center + offset,
                0.0,
                base.normal,
                &line_common,
            ));
        }
    }
    // A diameter's arrow is mirrored, a radius's is not.
    let mirrored = far.is_some();
    parts.extend(arrow_part(&arrows[0], tip, arrow_base, size, &line_common, base.normal, mirrored));
    Ok(parts)
}
