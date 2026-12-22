use super::*;

pub(super) fn explode_leader(leader: &Leader) -> Vec<EntityType> {
    explode_leader_hooked(leader, leader_hook_size(leader, None))
}

/// How long the hook line of `leader` is: one arrow, DIMASZ times DIMSCALE
/// of its dimension style with the leader's own `DSTYLE` overrides. Without
/// the style, the arrow size an R13/R14 record stored, else 0.18.
pub(crate) fn leader_hook_size(leader: &Leader, style: Option<&DimStyle>) -> f64 {
    match style {
        Some(style) => {
            let overridden = style.with_overrides(&leader.common.extended_data);
            let style = overridden.as_ref().unwrap_or(style);
            (style.dimasz * dimension_scale(style)).abs()
        }
        None if leader.arrow_size > 1e-9 => leader.arrow_size,
        None => 0.18,
    }
}

/// The vertices of `leader` with the point its hook line starts at, when it
/// has one `hook_size` long, before the last: the last segment runs to that
/// point and the hook from there to the last vertex.
fn hooked_path(leader: &Leader, hook_size: f64) -> Vec<Vector3> {
    let mut path = leader.vertices.clone();
    if let Some(start) = leader.hookline_start(hook_size) {
        let at = path.len() - 1;
        path.insert(at, start);
    }
    path
}

/// [`explode_leader`] with a hook line `hook_size` long.
pub(crate) fn explode_leader_hooked(leader: &Leader, hook_size: f64) -> Vec<EntityType> {
    let n = leader.vertices.len();
    if n < 2 {
        return Vec::new();
    }
    let size = if leader.arrow_size > 1e-9 {
        leader.arrow_size
    } else {
        0.18
    };
    let mut path = hooked_path(leader, hook_size);
    let mut result = Vec::new();
    if leader.arrow_enabled {
        let arrow = dimension_arrow(path[0], path[1], size, &leader.common, leader.normal);
        let direction = (path[1] - path[0]).normalize();
        if direction.length_squared() > 1e-20 {
            path[0] = path[0] + direction * size;
        }
        result.push(arrow);
    }
    if path.len() < 2 {
        return result;
    }
    match leader.path_type {
        LeaderPathType::Spline if path.len() >= 3 => {
            let mut spline = Spline::from_control_points((path.len().min(4) - 1) as i32, path);
            spline.common = inherit_common(&leader.common);
            spline.normal = leader.normal;
            result.push(EntityType::Spline(Box::new(spline)));
        }
        _ => {
            let mut polyline = LwPolyline::new();
            polyline.common = inherit_common(&leader.common);
            polyline.normal = leader.normal;
            for point in path {
                polyline.add_point(Vector2::new(point.x, point.y));
            }
            result.push(EntityType::LwPolyline(polyline));
        }
    }
    result
}

pub(super) fn flatten_leader(leader: &Leader) -> Vec<EntityType> {
    hooked_path(leader, leader_hook_size(leader, None))
        .windows(2)
        .map(|pair| line_entity(pair[0], pair[1], 0.0, leader.normal, &leader.common))
        .collect()
}

/// Length-to-half-width ratio of ACAD's default `_ClosedFilled` arrowhead:
/// a unit-long triangle whose base spans `[-1/6, 1/6]`.
const CLOSED_FILLED_HALF_WIDTH: f64 = 1.0 / 6.0;

/// The arrowhead block a leader line uses: its own when it overrides the
/// entity's, the entity's otherwise. A null handle is how a file says "no
/// block": the default `_ClosedFilled` arrowhead.
fn line_arrowhead_handle(ml: &MultiLeader, line: &LeaderLine) -> Option<Handle> {
    if line
        .override_flags
        .contains(LeaderLinePropertyOverrideFlags::ARROWHEAD)
    {
        line.arrowhead_handle
    } else {
        ml.arrowhead_handle
    }
}

/// The arrowhead size a leader line uses, already scaled by the annotation.
pub(crate) fn line_arrowhead_size(ml: &MultiLeader, line: &LeaderLine) -> f64 {
    if line
        .override_flags
        .contains(LeaderLinePropertyOverrideFlags::ARROWHEAD_SIZE)
    {
        line.arrowhead_size
    } else {
        ml.context.arrowhead_size
    }
}

/// A leader line's full path: its own vertices, arrow tip first, then the
/// root's connection point, where the landing starts. ACAD stores that last
/// point on the root only, so a straight leader is a single-vertex line.
/// Without a landing the line goes on to where that would end, at the content.
pub(crate) fn leader_line_path(ml: &MultiLeader, root: &LeaderRoot, line: &LeaderLine) -> Vec<Vector3> {
    let mut path = line.points.clone();
    let end = match ml.enable_dogleg {
        true => root.connection_point,
        false => landing_end(root).unwrap_or(root.connection_point),
    };

    if path
        .last()
        .is_some_and(|last| last.distance(&end) > f64::EPSILON)
    {
        path.push(end);
    }

    path
}

/// The normal of the plane a multileader stands in: that of its content or, without one, of its leaders.
pub(crate) fn plane_normal(ml: &MultiLeader) -> Vector3 {
    let context = &ml.context;
    // An empty text can keep a normal that means nothing.
    let content = if context.has_text_contents && !context.text_string.is_empty() {
        context.text_normal
    } else if context.has_block_contents {
        context.block_content_normal
    } else {
        Vector3::ZERO
    };
    let leaders = context.base_direction.cross(&context.base_vertical);
    let mut normals = [content, leaders].into_iter().filter(|normal| normal.length() > 1e-10);
    normals.next().map_or(Vector3::UNIT_Z, |normal| normal.normalize())
}

/// Where an arrowhead stands at the start of `path`: its point, the way it
/// points, away from the second vertex, and its base, one size back.
///
/// No arrowhead when the size is not positive or when the first segment is
/// shorter than the arrow itself, which is also what keeps the shaft from
/// being trimmed past its own end.
fn arrowhead_place(path: &[Vector3], size: f64) -> Option<(Vector3, Vector3, Vector3)> {
    let (tip, next) = (*path.first()?, *path.get(1)?);
    let first_segment = tip - next;
    let length = first_segment.length();

    if size <= 0.0 || length < size {
        return None;
    }

    let direction = first_segment * (1.0 / length);
    Some((tip, direction, tip - direction * size))
}

/// The default `_ClosedFilled` arrowhead at the start of `path`, and the
/// point where the shaft now starts. It lies in the plane with this normal.
pub(super) fn closed_filled_arrowhead(
    path: &[Vector3],
    size: f64,
    common: &EntityCommon,
    normal: Vector3,
) -> Option<(EntityType, Vector3)> {
    let (tip, direction, base) = arrowhead_place(path, size)?;
    let side = normal.cross(&direction) * (size * CLOSED_FILLED_HALF_WIDTH);
    // A SOLID keeps its corners in the object coordinates of its plane.
    let to_object = Matrix3::arbitrary_axis(normal).transpose();
    let [tip, left, right] = [tip, base + side, base - side].map(|corner| to_object * corner);
    let mut solid = Solid::triangle(tip, left, right).with_normal(normal);
    solid.common = inherit_common(common);

    Some((EntityType::Solid(Box::new(solid)), base))
}

/// The name of the block with a handle. Only a drawing can tell.
pub(crate) type BlockName<'a> = &'a dyn Fn(Handle) -> Option<String>;

/// The arrow blocks a leader line runs through, to their point. It starts at
/// the base of any other.
const RUN_THROUGH: [&str; 6] = ["_ArchTick", "_DotSmall", "_Integral", "_None", "_Oblique", "_Small"];

/// The block with this name as an arrowhead at the start of `path`, and the
/// point where the shaft now starts.
fn block_arrowhead(
    path: &[Vector3],
    size: f64,
    common: &EntityCommon,
    normal: Vector3,
    name: String,
) -> Option<(EntityType, Vector3)> {
    let (tip, direction, base) = arrowhead_place(path, size)?;
    // A block of an external reference is `xref|name`.
    let own = name.rsplit('|').next().unwrap_or(&name);
    let runs_through = RUN_THROUGH.iter().any(|arrow| arrow.eq_ignore_ascii_case(own));
    let to_object = Matrix3::arbitrary_axis(normal).transpose();
    let along = to_object * direction;
    let mut insert = Insert::new(name, to_object * tip)
        .with_uniform_scale(size)
        .with_rotation(along.y.atan2(along.x))
        .with_normal(normal);
    insert.common = inherit_common(common);

    Some((EntityType::Insert(Box::new(insert)), if runs_through { tip } else { base }))
}

/// Where a landing ends: from the connection point, along the root's
/// direction, for the landing distance. Nothing when it has no length or no
/// direction.
fn landing_end(root: &LeaderRoot) -> Option<Vector3> {
    let direction_length = root.direction.length();

    if root.landing_distance <= 0.0 || direction_length <= f64::EPSILON {
        return None;
    }

    Some(root.connection_point + root.direction * (root.landing_distance / direction_length))
}

/// The landing. Nothing when the dogleg is disabled.
pub(super) fn landing_line(ml: &MultiLeader, root: &LeaderRoot) -> Option<EntityType> {
    let end = landing_end(root).filter(|_| ml.enable_dogleg)?;

    Some(line_entity(
        root.connection_point,
        end,
        0.0,
        Vector3::UNIT_Z,
        &leader_common(ml, None),
    ))
}

pub(crate) fn emit_broken_leader_segment(
    start: Vector3,
    end: Vector3,
    breaks: &[StartEndPointPair],
    common: &EntityCommon,
    result: &mut Vec<EntityType>,
) {
    let delta = end - start;
    let length_squared = delta.length_squared();
    if length_squared <= 1e-20 {
        return;
    }
    let mut intervals: Vec<(f64, f64)> = breaks
        .iter()
        .filter_map(|pair| {
            let project =
                |point: Vector3| ((point - start).dot(&delta) / length_squared).clamp(0.0, 1.0);
            let a = project(pair.start_point);
            let b = project(pair.end_point);
            let (lo, hi) = if a <= b { (a, b) } else { (b, a) };
            (hi - lo > 1e-12).then_some((lo, hi))
        })
        .collect();
    intervals.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut cursor = 0.0;
    for (start_break, end_break) in intervals {
        if start_break > cursor + 1e-12 {
            result.push(line_entity(
                start + delta * cursor,
                start + delta * start_break,
                0.0,
                Vector3::UNIT_Z,
                common,
            ));
        }
        cursor = cursor.max(end_break);
    }
    if cursor < 1.0 - 1e-12 {
        result.push(line_entity(
            start + delta * cursor,
            end,
            0.0,
            Vector3::UNIT_Z,
            common,
        ));
    }
}

pub(crate) fn leader_line_breaks(
    line: &LeaderLine,
    segment_index: usize,
) -> Vec<StartEndPointPair> {
    let mut breaks: Vec<_> = line
        .break_infos
        .iter()
        .filter(|info| info.segment_index == segment_index as i32)
        .flat_map(|info| info.break_points.iter().copied())
        .collect();
    if breaks.is_empty() && segment_index as i32 == line.segment_index {
        breaks.extend(line.break_points.iter().copied());
    }
    breaks
}

/// What a leader's lines and arrowheads are drawn with: the leader line
/// colour and weight (a line's own where it overrides them), not the
/// entity's. ByBlock leaves the entity's.
pub(crate) fn leader_common(ml: &MultiLeader, line: Option<&LeaderLine>) -> EntityCommon {
    let mut common = ml.common.clone();
    let color = line
        .filter(|line| line.override_flags.contains(LeaderLinePropertyOverrideFlags::LINE_COLOR))
        .map_or(ml.line_color, |line| line.line_color);
    if color != Color::ByBlock {
        common.color = color;
        common.color_name = None;
        common.color_book_handle = None;
    }
    let weight = line
        .filter(|line| line.override_flags.contains(LeaderLinePropertyOverrideFlags::LINE_WEIGHT))
        .map_or(ml.line_weight, |line| line.line_weight);
    if weight != LineWeight::ByBlock {
        common.line_weight = weight;
    }
    common
}

/// Explode one leader line: its arrowhead (one that is a block only where
/// `block_name` knows it) and its segments.
pub(super) fn explode_leader_line(
    ml: &MultiLeader,
    root: &LeaderRoot,
    line: &LeaderLine,
    block_name: BlockName<'_>,
    result: &mut Vec<EntityType>,
) {
    let common = leader_common(ml, Some(line));
    let mut path = leader_line_path(ml, root, line);
    let (size, normal) = (line_arrowhead_size(ml, line), plane_normal(ml));
    let arrowhead = match line_arrowhead_handle(ml, line).filter(|handle| !handle.is_null()) {
        Some(handle) => block_name(handle)
            .and_then(|name| block_arrowhead(&path, size, &common, normal, name)),
        None => closed_filled_arrowhead(&path, size, &common, normal),
    };

    if let Some((arrowhead, start)) = arrowhead {
        result.push(arrowhead);
        path[0] = start;
    }

    if line.path_type == MultiLeaderPathType::Spline && path.len() >= 3 {
        let mut spline = Spline::from_control_points((path.len().min(4) - 1) as i32, path);
        spline.common = inherit_common(&common);
        result.push(EntityType::Spline(Box::new(spline)));
    } else {
        for (segment_index, pair) in path.windows(2).enumerate() {
            let breaks = leader_line_breaks(line, segment_index);
            emit_broken_leader_segment(pair[0], pair[1], &breaks, &common, result);
        }
    }
}

pub(crate) fn explode_multileader(ml: &MultiLeader, block_name: BlockName<'_>) -> Vec<EntityType> {
    // Decompose MultiLeader the way ACAD's EXPLODE does: per leader line,
    // the arrowhead and the segments down to the root's connection point;
    // per root, the landing; then the text.
    let mut result = Vec::new();

    if ml.path_type != MultiLeaderPathType::Invisible {
        for root in &ml.context.leader_roots {
            for line in &root.lines {
                explode_leader_line(ml, root, line, block_name, &mut result);
            }

            result.extend(landing_line(ml, root));
        }
    }

    result.extend(multileader_text(ml).map(|text| EntityType::MText(Box::new(text))));

    result
}

/// The text content of a multileader as the MTEXT it shows: in the text's
/// colour (ByBlock leaves the entity's), hanging from the side of its text
/// point that the leader holds it by, and wrapped at the stored text width
/// only when the context's word break (DXF 295) is on: with it off the text
/// keeps its own lines, as AutoCAD shows it. `None` when it has no text.
pub(crate) fn multileader_text(ml: &MultiLeader) -> Option<MText> {
    if !ml.context.has_text_contents || ml.context.text_string.is_empty() {
        return None;
    }
    // The text has its own colour; ByBlock leaves the entity's.
    let mut common = inherit_common(&ml.common);
    if ml.context.text_color != Color::ByBlock {
        common.color = ml.context.text_color;
        common.color_name = None;
        common.color_book_handle = None;
    }
    let mut text = MText {
        common,
        value: ml.context.text_string.clone(),
        insertion_point: ml.context.text_location,
        height: ml.context.text_height,
        // Word break off: the stored width is no wrap width (AutoCAD keeps
        // the lines of such text whatever the width says).
        rectangle_width: if ml.context.word_break {
            ml.context.text_width
        } else {
            0.0
        },
        rectangle_height: None,
        style: "Standard".to_string(),
        attachment_point: text_hangs_from(ml),
        drawing_direction: DrawingDirection::LeftToRight,
        line_spacing_factor: ml.context.line_spacing_factor,
        normal: plane_normal(ml),
        ..MText::new()
    };
    text.set_x_direction(text_direction(ml));
    Some(text)
}

/// Which side of its text point the text lies: a leader pointing left often holds the right-hand end of its text,
/// and the words run back from there. Centred only when the alignment says so too, as centre is also this field's
/// default.
fn text_hangs_from(ml: &MultiLeader) -> AttachmentPoint {
    match ml.context.text_attachment_point {
        TextAttachmentPointType::TopRight
        | TextAttachmentPointType::MiddleRight
        | TextAttachmentPointType::BottomRight => AttachmentPoint::TopRight,
        TextAttachmentPointType::TopCenter
        | TextAttachmentPointType::MiddleCenter
        | TextAttachmentPointType::BottomCenter
            if ml.context.text_alignment == TextAlignmentType::Center =>
        {
            AttachmentPoint::TopCenter
        }
        _ => AttachmentPoint::TopLeft,
    }
}

/// The way a multileader's text runs. A drawing keeps it as a direction, and
/// the rotation beside it can stay zero for a leader placed in a turned view.
/// A direction left at +X says nothing, so the rotation, an angle in the plane
/// of the text, is used then.
fn text_direction(ml: &MultiLeader) -> Vector3 {
    let along = ml.context.text_direction;
    if along.y.abs() > 1e-9 || along.z.abs() > 1e-9 || along.x < -1e-9 {
        return along;
    }
    let angle = ml.context.text_rotation;
    Matrix3::arbitrary_axis(plane_normal(ml)) * Vector3::new(angle.cos(), angle.sin(), 0.0)
}

pub(crate) fn explode_multileader_native(
    ml: &MultiLeader,
    block_name: BlockName<'_>,
) -> Vec<EntityType> {
    let landing_points: Vec<Vector3> = ml
        .context
        .leader_roots
        .iter()
        .map(|root| root.connection_point)
        .collect();
    let mut result = Vec::new();
    for part in explode_multileader(ml, block_name) {
        match part {
            EntityType::Solid(solid) => {
                let mut polyline = LwPolyline::new();
                polyline.common = solid.common.clone();
                (polyline.normal, polyline.elevation) = (solid.normal, solid.first_corner.z);
                polyline.add_point(Vector2::new(solid.first_corner.x, solid.first_corner.y));
                polyline.add_point(Vector2::new(solid.second_corner.x, solid.second_corner.y));
                polyline.add_point(Vector2::new(solid.third_corner.x, solid.third_corner.y));
                polyline.close();
                result.push(EntityType::LwPolyline(polyline));
            }
            EntityType::Line(line)
                if landing_points
                    .iter()
                    .any(|point| line.start.distance(point) <= 1e-9) => {}
            other => result.push(other),
        }
    }
    result
}
