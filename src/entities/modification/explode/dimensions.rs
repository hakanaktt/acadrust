use super::*;

/// The factor DIMSCALE puts on a style's sizes. 0 asks for the scale to be
/// worked out, which in model space is 1.
pub(crate) fn dimension_scale(style: &DimStyle) -> f64 {
    if style.dimscale.is_finite() && style.dimscale != 0.0 {
        style.dimscale.abs()
    } else {
        1.0
    }
}

pub(super) fn format_dimension_value(dim: &Dimension, style: &DimStyle) -> String {
    let is_angular = dim.base().is_angular();
    let mut value = dim.measurement();
    if !is_angular {
        value *= style.dimlfac;
    }
    if style.dimrnd.is_finite() && style.dimrnd > 0.0 {
        value = (value / style.dimrnd).round() * style.dimrnd;
    }
    let decimals = if is_angular {
        style.dimadec.clamp(0, 12) as usize
    } else {
        style.dimdec.clamp(0, 12) as usize
    };
    let mut text = format!("{value:.decimals$}");
    if style.dimdsep == 44 {
        text = text.replace('.', ",");
    }
    // DIMAZIN counts 1 leading, 2 trailing; DIMZIN's decimal bits are 4 and 8
    // (its low two bits are about feet and inches).
    let (leading, trailing) = if is_angular {
        (style.dimazin & 1 != 0, style.dimazin & 2 != 0)
    } else {
        (style.dimzin & 4 != 0, style.dimzin & 8 != 0)
    };
    if leading {
        if let Some(index) = text.find("0.") {
            if index == 0 {
                text.remove(0);
            } else if index == 1 && text.starts_with('-') {
                text.remove(1);
            }
        }
        if let Some(index) = text.find("0,") {
            if index == 0 {
                text.remove(0);
            } else if index == 1 && text.starts_with('-') {
                text.remove(1);
            }
        }
    }
    if trailing {
        let separator = if style.dimdsep == 44 { ',' } else { '.' };
        if let Some(index) = text.find(separator) {
            let trimmed = text.trim_end_matches('0');
            text = trimmed.trim_end_matches(separator).to_owned();
            if text.is_empty() || text == "-" {
                text = "0".to_owned();
            } else if index >= text.len() && text.ends_with(separator) {
                text.pop();
            }
        }
    }
    // DIMPOST is for lengths; an angle takes the degree sign.
    if is_angular {
        text.push('\u{b0}');
        return text;
    }
    let postfix = &style.dimpost;
    // ACAD signs a radius or diameter only when DIMPOST holds no `<>`: an
    // empty DIMPOST gives `R5`, a DIMPOST of `<>` gives `5`.
    if !postfix.contains("<>") {
        match dim {
            Dimension::Radius(_) | Dimension::LargeRadial(_) => text.insert(0, 'R'),
            Dimension::Diameter(_) => text.insert(0, '\u{2205}'),
            _ => {}
        }
    }
    if postfix.is_empty() {
        return text;
    }
    if postfix.contains("<>") {
        postfix.replace("<>", &text)
    } else {
        format!("{text}{postfix}")
    }
}

pub(super) fn dimension_text_value(dim: &Dimension, style: Option<&DimStyle>) -> Option<String> {
    let base = dim.base();
    let Some(override_text) = base.text_override() else {
        return Some(
            style
                .map(|style| format_dimension_value(dim, style))
                .unwrap_or_else(|| format!("{:.4}", dim.measurement())),
        );
    };
    // A single space is ACAD's documented text suppression convention.
    if override_text == " " {
        return None;
    }
    let formatted = style
        .map(|style| format_dimension_value(dim, style))
        .unwrap_or_else(|| format!("{:.4}", dim.measurement()));
    // `\X` sends what follows below the dimension line: a second line of text
    // centred on the line.
    Some(override_text.replace("<>", &formatted).replacen("\\X", "\\P", 1))
}

pub(super) fn dimension_extension_points(
    measured: Vector3,
    projected: Vector3,
    style: &DimStyle,
) -> (Vector3, Vector3) {
    let delta = projected - measured;
    let direction = if delta.length_squared() > 1.0e-20 {
        delta.normalize()
    } else {
        Vector3::ZERO
    };
    let scale = dimension_scale(style);
    let start = measured + direction * (style.dimexo.max(0.0) * scale);
    let end = if style.dimfxlon {
        start + direction * (style.dimfxl.max(0.0) * scale)
    } else {
        projected + direction * (style.dimexe.max(0.0) * scale)
    };
    (start, end)
}

pub(super) fn styled_dimension_line_segments(
    first: Vector3,
    second: Vector3,
    text_middle: Vector3,
    arrow_size: f64,
    gap: f64,
) -> Vec<(Vector3, Vector3)> {
    let axis = second - first;
    let length = axis.length();
    if length <= 1.0e-20 {
        return Vec::new();
    }
    let direction = axis / length;
    let projection = (text_middle - first).dot(&direction);
    let first_limit = first + direction * arrow_size.min(length * 0.5);
    let second_limit = second - direction * arrow_size.min(length * 0.5);
    let mut result = Vec::new();
    if projection > 0.0 && projection < length {
        let center = first + direction * projection;
        let half_gap = gap.max(0.0);
        let left = center - direction * half_gap;
        let right = center + direction * half_gap;
        // Text wider than what is left of the line hides that side of it.
        if (left - first_limit).dot(&direction) > 1.0e-12 {
            result.push((first_limit, left));
        }
        if (second_limit - right).dot(&direction) > 1.0e-12 {
            result.push((right, second_limit));
        }
    } else if projection >= length {
        if first_limit.distance(&second_limit) > 1.0e-12 {
            result.push((first_limit, second_limit));
        }
        let outside_end = second + direction * arrow_size;
        if second.distance(&outside_end) > 1.0e-12 {
            result.push((second, outside_end));
        }
    } else {
        if first_limit.distance(&second_limit) > 1.0e-12 {
            result.push((first_limit, second_limit));
        }
        let outside_start = first - direction * arrow_size;
        if outside_start.distance(&first) > 1.0e-12 {
            result.push((outside_start, first));
        }
    }
    result
}

fn midpoint(first: Vector3, second: Vector3) -> Vector3 {
    (first + second) * 0.5
}

fn angular_text_point(vertex: Vector3, first: Vector3, second: Vector3) -> Vector3 {
    let first_direction = first - vertex;
    let second_direction = second - vertex;
    let first_length = first_direction.length();
    let second_length = second_direction.length();
    if first_length <= 1.0e-12 || second_length <= 1.0e-12 {
        return midpoint(first, second);
    }
    let bisector = first_direction / first_length + second_direction / second_length;
    let bisector_length = bisector.length();
    if bisector_length <= 1.0e-12 {
        return midpoint(first, second);
    }
    let radius = first_length.min(second_length);
    vertex + bisector / bisector_length * radius
}

fn default_dimension_text_point(dim: &Dimension) -> Vector3 {
    match dim {
        Dimension::Linear(d) => {
            let direction = Matrix3::arbitrary_axis(d.base.normal)
                * Vector3::new(d.rotation.cos(), d.rotation.sin(), 0.0);
            let direction = direction.normalize();
            if direction.length_squared() <= 1.0e-20 {
                midpoint(d.first_point, d.second_point)
            } else {
                let project = |point: Vector3| {
                    d.definition_point + direction * (point - d.definition_point).dot(&direction)
                };
                midpoint(project(d.first_point), project(d.second_point))
            }
        }
        Dimension::Aligned(d) => {
            let direction = (d.second_point - d.first_point).normalize();
            if direction.length_squared() <= 1.0e-20 {
                midpoint(d.first_point, d.second_point)
            } else {
                let project = |point: Vector3| {
                    d.definition_point + direction * (point - d.definition_point).dot(&direction)
                };
                midpoint(project(d.first_point), project(d.second_point))
            }
        }
        Dimension::Radius(d) => midpoint(d.angle_vertex, d.definition_point),
        Dimension::Diameter(d) => midpoint(d.angle_vertex, d.definition_point),
        Dimension::Angular2Ln(d) => {
            angular_text_point(d.angle_vertex, d.second_point, d.definition_point)
        }
        Dimension::Angular3Pt(d) => {
            angular_text_point(d.angle_vertex, d.first_point, d.second_point)
        }
        Dimension::Ordinate(d) => d.leader_endpoint,
        Dimension::Arc(d) => {
            let first = d.first_extension_point - d.center_point;
            let second = d.second_extension_point - d.center_point;
            let radius = (first.length() + second.length()) * 0.5;
            let bisector = first.normalize() + second.normalize();
            if radius > 1.0e-12 && bisector.length_squared() > 1.0e-20 {
                d.center_point + bisector.normalize() * radius
            } else {
                midpoint(d.first_extension_point, d.second_extension_point)
            }
        }
        Dimension::LargeRadial(d) => midpoint(d.jog_point, d.chord_point),
    }
}

/// Explode a dimension with an optional DIMSTYLE table entry.
///
/// The detached [`EntityType::explode`] API has no document/table context and
/// therefore retains its historical defaults. [`CadDocument::explode_entity`]
/// supplies the resolved style through this function so offsets, precision,
/// suppression flags, and text height follow the drawing's DIMSTYLE.
pub(crate) fn explode_dimension_with_style(
    dim: &Dimension,
    style: Option<&DimStyle>,
) -> Vec<EntityType> {
    explode_dimension_measured(dim, style, &mut |_| None)
}

/// Measures the ink of a dimension's text, laid out unturned: its width and
/// height. `None` when the caller has no fonts to measure with.
pub(crate) type TextInk<'a> = &'a mut dyn FnMut(&MText) -> Option<(f64, f64)>;

/// [`explode_dimension_with_style`], with the dimension line broken for the
/// text as `ink` measures it.
pub(crate) fn explode_dimension_measured(
    dim: &Dimension,
    style: Option<&DimStyle>,
    ink: TextInk<'_>,
) -> Vec<EntityType> {
    // Simplified decomposition: produce extension lines, dimension line,
    // and a text entity with the measurement value.
    let base = dim.base();
    let common = &base.common;
    // What this one dimension overrides (its `DSTYLE` extended data) wins
    // over the style it names.
    let overridden = style
        .cloned()
        .unwrap_or_else(DimStyle::standard)
        .with_overrides(&common.extended_data);
    let style = overridden.as_ref().or(style);

    // DIMCLRE, DIMCLRD and DIMCLRT, and DIMLWE and DIMLWD; ByBlock is the
    // dimension's own colour or lineweight.
    let coloured = |index: fn(&DimStyle) -> i16, exact: fn(&DimStyle) -> Option<Color>| {
        style
            .map(|style| exact(style).unwrap_or_else(|| Color::from_index(index(style))))
            .filter(|color| *color != Color::ByBlock)
    };
    // DIMLTYPE, DIMLTEX1 and DIMLTEX2 are handles: the part carries the
    // handle, and the caller that has the drawing names the linetype.
    let part = |color: Option<Color>,
                weight: fn(&DimStyle) -> i16,
                linetype: fn(&DimStyle) -> Handle| {
        let weight = style
            .map(|style| LineWeight::from_value(weight(style)))
            .filter(|weight| *weight != LineWeight::ByBlock);
        let linetype = style.map(linetype).filter(|handle| !handle.is_null());
        if color.is_none() && weight.is_none() && linetype.is_none() {
            return None;
        }
        let mut own = common.clone();
        if let Some(linetype) = linetype {
            in_linetype(&mut own, linetype);
        }
        if let Some(color) = color {
            own.color = color;
            own.color_name = None;
            own.color_book_handle = None;
        }
        if let Some(weight) = weight {
            own.line_weight = weight;
        }
        Some(own)
    };
    let extension_colour = coloured(|s| s.dimclre, |s| s.dimclre_true_color);
    let first_extension_part = part(extension_colour, |s| s.dimlwe, |s| s.dimltex1_handle);
    let first_extension_common = first_extension_part.as_ref().unwrap_or(common);
    let second_extension_part = part(extension_colour, |s| s.dimlwe, |s| s.dimltex2_handle);
    let second_extension_common = second_extension_part.as_ref().unwrap_or(common);
    let line_part = part(
        coloured(|s| s.dimclrd, |s| s.dimclrd_true_color),
        |s| s.dimlwd,
        |s| s.dimltex_handle,
    );
    let line_common = line_part.as_ref().unwrap_or(common);
    let text_colour = coloured(|s| s.dimclrt, |s| s.dimclrt_true_color);

    let text_value = dimension_text_value(dim, style);
    let style_scale = style.map(dimension_scale).unwrap_or(1.0);
    let arrow_size = style
        .map(|style| (style.dimasz * style_scale).abs())
        .filter(|size| size.is_finite())
        .unwrap_or(2.5);
    let dimension_gap = style
        .map(|style| (style.dimgap * style_scale).abs())
        .filter(|gap| gap.is_finite())
        .unwrap_or(0.0);

    let mut result = Vec::new();
    let mut arrows = Vec::new();
    let mut text_middle_point = base.text_middle_point;
    if !base.text_user_positioned {
        text_middle_point = default_dimension_text_point(dim);
    }

    // DIMTAD: text nobody has placed sits clear of the dimension line, and the
    // line runs unbroken under it, and between the two halves of text split
    // by `\X`.
    let placement = style
        .filter(|_| !base.text_user_positioned)
        .and_then(|style| text_beside_line(dim, style, text_value.as_deref()));
    let straddles = !base.text_user_positioned
        && base.text_override().is_some_and(|t| t.contains("\\X"));
    let split_beside = straddles && style.is_some_and(|style| style.dimtad != 0);
    let measured = style
        .filter(|_| placement.is_none() && !split_beside)
        .and_then(|style| text_break(dim, style, text_value.as_deref()?, text_middle_point, ink));
    let line_gap = if let Some(measured) = measured {
        measured
    } else if placement.is_some() || straddles {
        0.0
    } else {
        // No fonts to measure with: DIMGAP, and on a slope an estimate of how
        // far horizontal text reaches.
        let reach = style
            .filter(|_| !base.text_user_positioned)
            .and_then(|style| horizontal_text_reach(dim, style, text_value.as_deref()));
        dimension_gap + reach.unwrap_or(0.0)
    };
    let text_rotation = style.and_then(|style| aligned_text_rotation(dim, style));

    // Dimension geometry is defined by two measured points and a point on the
    // dimension line.  Project each measured point onto that line so the
    // exploded extension and dimension lines meet at their endpoints.
    let projected_pair =
        |first: Vector3, second: Vector3, on_line: Vector3, line_direction: Vector3| {
            let direction = line_direction.normalize();
            if direction.length_squared() <= 1e-20 {
                return (first, second);
            }
            let project = |point: Vector3| {
                let offset = point - on_line;
                on_line + direction * offset.dot(&direction)
            };
            (project(first), project(second))
        };

    match dim {
        Dimension::Linear(d) => {
            let direction = Matrix3::arbitrary_axis(base.normal)
                * Vector3::new(d.rotation.cos(), d.rotation.sin(), 0.0);
            let (first_on_line, second_on_line) =
                projected_pair(d.first_point, d.second_point, d.definition_point, direction);
            if let Some(style) = style {
                if !style.dimse1 {
                    let (start, end) =
                        dimension_extension_points(d.first_point, first_on_line, style);
                    result.push(line_entity(start, end, 0.0, base.normal, first_extension_common));
                }
                if !style.dimse2 {
                    let (start, end) =
                        dimension_extension_points(d.second_point, second_on_line, style);
                    result.push(line_entity(start, end, 0.0, base.normal, second_extension_common));
                }
                if !style.dimsd1 || !style.dimsd2 {
                    for (start, end) in styled_dimension_line_segments(
                        first_on_line,
                        second_on_line,
                        text_middle_point,
                        arrow_size,
                        line_gap,
                    ) {
                        result.push(line_entity(start, end, 0.0, base.normal, line_common));
                    }
                }
            } else {
                result.push(line_entity(
                    d.first_point,
                    first_on_line,
                    0.0,
                    base.normal,
                    common,
                ));
                result.push(line_entity(
                    d.second_point,
                    second_on_line,
                    0.0,
                    base.normal,
                    common,
                ));
                // ACAD leaves a text gap in the dimension line.  Emit the two
                // visible portions around the text location.
                let axis = second_on_line - first_on_line;
                let t = if axis.length_squared() > 1e-20 {
                    ((text_middle_point - first_on_line).dot(&axis) / axis.length_squared())
                        .clamp(0.0, 1.0)
                } else {
                    0.5
                };
                let split = first_on_line + axis * t;
                result.push(line_entity(first_on_line, split, 0.0, base.normal, common));
                result.push(line_entity(split, second_on_line, 0.0, base.normal, common));
            }
            arrows.push((first_on_line, second_on_line));
            arrows.push((second_on_line, first_on_line));
        }
        Dimension::Aligned(d) => {
            let (first_on_line, second_on_line) = projected_pair(
                d.first_point,
                d.second_point,
                d.definition_point,
                d.second_point - d.first_point,
            );
            if let Some(style) = style {
                if !style.dimse1 {
                    let (start, end) =
                        dimension_extension_points(d.first_point, first_on_line, style);
                    result.push(line_entity(start, end, 0.0, base.normal, first_extension_common));
                }
                if !style.dimse2 {
                    let (start, end) =
                        dimension_extension_points(d.second_point, second_on_line, style);
                    result.push(line_entity(start, end, 0.0, base.normal, second_extension_common));
                }
                if !style.dimsd1 || !style.dimsd2 {
                    for (start, end) in styled_dimension_line_segments(
                        first_on_line,
                        second_on_line,
                        text_middle_point,
                        arrow_size,
                        line_gap,
                    ) {
                        result.push(line_entity(start, end, 0.0, base.normal, line_common));
                    }
                }
            } else {
                result.push(line_entity(
                    d.first_point,
                    first_on_line,
                    0.0,
                    base.normal,
                    common,
                ));
                result.push(line_entity(
                    d.second_point,
                    second_on_line,
                    0.0,
                    base.normal,
                    common,
                ));
                // Keep the measured alignment and split the dimension line at
                // the text location, matching ACAD's five LINE result.
                result.push(line_entity(
                    d.first_point,
                    d.second_point,
                    0.0,
                    base.normal,
                    common,
                ));
                let axis = second_on_line - first_on_line;
                let t = if axis.length_squared() > 1e-20 {
                    ((text_middle_point - first_on_line).dot(&axis) / axis.length_squared())
                        .clamp(0.0, 1.0)
                } else {
                    0.5
                };
                let split = first_on_line + axis * t;
                result.push(line_entity(first_on_line, split, 0.0, base.normal, common));
                result.push(line_entity(split, second_on_line, 0.0, base.normal, common));
            }
            arrows.push((first_on_line, second_on_line));
            arrows.push((second_on_line, first_on_line));
        }
        Dimension::Radius(d) => {
            result.push(line_entity(
                d.angle_vertex,
                d.definition_point,
                0.0,
                base.normal,
                common,
            ));
        }
        Dimension::Diameter(d) => {
            result.push(line_entity(
                d.angle_vertex,
                d.definition_point,
                0.0,
                base.normal,
                common,
            ));
        }
        Dimension::Angular2Ln(d) => {
            result.push(line_entity(
                d.angle_vertex,
                d.first_point,
                0.0,
                base.normal,
                common,
            ));
            result.push(line_entity(
                d.angle_vertex,
                d.second_point,
                0.0,
                base.normal,
                common,
            ));
        }
        Dimension::Angular3Pt(d) => {
            result.push(line_entity(
                d.angle_vertex,
                d.first_point,
                0.0,
                base.normal,
                common,
            ));
            result.push(line_entity(
                d.angle_vertex,
                d.second_point,
                0.0,
                base.normal,
                common,
            ));
            let v1 = d.first_point - d.angle_vertex;
            let v2 = d.second_point - d.angle_vertex;
            let radius = (d.definition_point - d.angle_vertex).length();
            if radius > 1.0e-12 && v1.length_squared() > 1.0e-24 && v2.length_squared() > 1.0e-24 {
                let tau = std::f64::consts::TAU;
                let normal = if base.normal.length_squared() > 1.0e-24 {
                    base.normal.normalize()
                } else {
                    Vector3::UNIT_Z
                };
                let basis = Matrix3::arbitrary_axis(normal);
                let ax = basis * Vector3::UNIT_X;
                let ay = basis * Vector3::UNIT_Y;
                let angle_of = |v: Vector3| v.dot(&ay).atan2(v.dot(&ax)).rem_euclid(tau);
                let a1 = angle_of(v1);
                let a2 = angle_of(v2);
                let a_def = angle_of(d.definition_point - d.angle_vertex);
                let mut bounds = [a1, (a1 + PI).rem_euclid(tau), a2, (a2 + PI).rem_euclid(tau)];
                bounds.sort_by(f64::total_cmp);
                let sector = (0..bounds.len()).find_map(|i| {
                    let start = bounds[i];
                    let end = if i + 1 < bounds.len() { bounds[i + 1] } else { bounds[0] + tau };
                    let sel = if a_def + 1.0e-12 < start { a_def + tau } else { a_def };
                    (end - start > 1.0e-12 && sel >= start - 1.0e-12 && sel <= end + 1.0e-12)
                        .then_some((start, end))
                });
                if let Some((start, end)) = sector {
                    let mut arc = Arc::from_center_radius_angles(
                        d.angle_vertex,
                        radius,
                        start,
                        end.rem_euclid(tau),
                    );
                    arc.common = inherit_common(line_common);
                    arc.normal = normal;
                    result.push(EntityType::Arc(arc));
                    let dir_at = |a: f64| ax * a.cos() + ay * a.sin();
                    let tip_start = d.angle_vertex + dir_at(start) * radius;
                    let tan_start = ax * (-start.sin()) + ay * start.cos();
                    arrows.push((tip_start, tip_start + tan_start * radius));
                    let tip_end = d.angle_vertex + dir_at(end) * radius;
                    let tan_back_end = ax * end.sin() + ay * (-end.cos());
                    arrows.push((tip_end, tip_end + tan_back_end * radius));
                }
            }
        }
        Dimension::Ordinate(d) => {
            let points = d.leader_polyline(0.0, 0.0, None);
            for pair in points.windows(2) {
                if (pair[1] - pair[0]).length() > 1e-12 {
                    result.push(line_entity(pair[0], pair[1], 0.0, base.normal, common));
                }
            }
        }
        Dimension::Arc(d) => {
            result.push(line_entity(
                d.center_point,
                d.first_extension_point,
                0.0,
                base.normal,
                common,
            ));
            result.push(line_entity(
                d.center_point,
                d.second_extension_point,
                0.0,
                base.normal,
                common,
            ));
            if d.has_leader {
                result.push(line_entity(
                    d.first_leader_point,
                    d.second_leader_point,
                    0.0,
                    base.normal,
                    common,
                ));
            }
        }
        Dimension::LargeRadial(d) => {
            result.push(line_entity(
                d.definition_point,
                d.jog_point,
                0.0,
                base.normal,
                common,
            ));
            result.push(line_entity(
                d.jog_point,
                d.chord_point,
                0.0,
                base.normal,
                common,
            ));
        }
    }

    for (index, (tip, toward)) in arrows.into_iter().enumerate() {
        // A named _NONE arrow block suppresses the corresponding arrowhead;
        // custom block geometry still requires document block context and is
        // handled by the regular default arrow fallback here.
        let arrow_suppressed = style.is_some_and(|style| {
            (index == 0 && style.dimblk1_name.eq_ignore_ascii_case("_none"))
                || (index == 1 && style.dimblk2_name.eq_ignore_ascii_case("_none"))
        });
        // DIMASZ 0: no arrowheads.
        if !arrow_suppressed && arrow_size > 0.0 {
            result.push(dimension_style_arrow(
                tip,
                toward,
                arrow_size,
                line_common,
                base.normal,
            ));
        }
    }
    if let Some(text_value) = text_value {
        let at = text_middle_point + placement.unwrap_or(Vector3::ZERO);
        let mut text = dimension_mtext(base, text_value, style, at);
        if let Some(color) = text_colour {
            let part = text.common_mut();
            part.color = color;
            part.color_name = None;
            part.color_book_handle = None;
        }
        if let (EntityType::MText(m), Some(rotation)) = (&mut text, text_rotation) {
            m.rotation = rotation;
        }
        result.push(text);
    }

    result
}

/// The direction a linear or aligned dimension's line is read in: left to
/// right, or upwards when it is vertical.
fn reading_direction(dim: &Dimension) -> Option<Vector3> {
    let direction = match dim {
        Dimension::Linear(d) => {
            Matrix3::arbitrary_axis(d.base.normal) * Vector3::new(d.rotation.cos(), d.rotation.sin(), 0.0)
        }
        Dimension::Aligned(d) => d.second_point - d.first_point,
        _ => return None,
    };
    if direction.length_squared() <= 1.0e-20 {
        return None;
    }
    let d = direction.normalize();
    let backwards = if d.x.abs() < 1.0e-9 { d.y < 0.0 } else { d.x < 0.0 };
    Some(if backwards { d * -1.0 } else { d })
}

/// How far text with DIMTAD set moves off the middle of the dimension line.
fn text_beside_line(dim: &Dimension, style: &DimStyle, text: Option<&str>) -> Option<Vector3> {
    let side = match style.dimtad {
        1..=3 => 1.0,
        4 => -1.0,
        _ => return None,
    };
    let text = text?;
    if dim.base().text_override().is_some_and(|t| t.contains("\\X")) {
        return None;
    }
    let d = reading_direction(dim)?;
    // Text kept horizontal (DIMTIH) is only lifted off a horizontal line.
    if style.dimtih && d.y.abs() > 1.0e-9 {
        return None;
    }
    let scale = dimension_scale(style);
    let height = style.dimtxt.abs() * scale;
    let lines = text.matches("\\P").count() as f64;
    let offset = style.dimgap.abs() * scale + height * (0.5 + lines * 5.0 / 6.0);
    offset.is_finite().then(|| Vector3::new(-d.y, d.x, 0.0) * (offset * side))
}

/// How far horizontal text (DIMTIH) reaches, either side of its middle, along
/// a dimension line that is not horizontal.
fn horizontal_text_reach(dim: &Dimension, style: &DimStyle, text: Option<&str>) -> Option<f64> {
    if !style.dimtih || dim.base().text_rotation.abs() > 1.0e-12 {
        return None;
    }
    let text = text?;
    let d = reading_direction(dim)?;
    if d.y.abs() <= 1.0e-9 {
        return None;
    }
    let height = style.dimtxt.abs() * dimension_scale(style);
    let lines = text.matches("\\P").count() as f64;
    let widest = text
        .split("\\P")
        .map(crate::entities::text::estimated_width_in_heights)
        .fold(0.0, f64::max);
    let reach = (height * (0.5 + lines * 5.0 / 6.0) / d.y.abs())
        .min(height * widest * 0.5 / d.x.abs());
    reach.is_finite().then_some(reach)
}

/// How far the dimension line is broken either side of text standing at
/// `middle`: to where it leaves the box of the text's ink, DIMGAP off it.
fn text_break(
    dim: &Dimension,
    style: &DimStyle,
    text: &str,
    middle: Vector3,
    ink: TextInk<'_>,
) -> Option<f64> {
    let base = dim.base();
    let d = reading_direction(dim)?;
    let scale = dimension_scale(style);
    let gap = style.dimgap.abs() * scale;
    let mut size = |value: &str| {
        let EntityType::MText(mut probe) =
            dimension_mtext(base, value.to_owned(), Some(style), Vector3::ZERO)
        else {
            return None;
        };
        probe.rotation = 0.0;
        probe.normal = Vector3::UNIT_Z;
        ink(&probe)
    };
    let (width, mut height) = size(text)?;
    // Split text is as wide as its wider half, but only as tall as its first.
    if base.text_override().is_some_and(|t| t.contains("\\X")) {
        height = size(text.split("\\P").next().unwrap_or(text))?.1;
    }
    let turn = if base.text_rotation.abs() > 1.0e-12 {
        base.text_rotation
    } else {
        aligned_text_rotation(dim, style).unwrap_or(0.0)
    };
    let (sin, cos) = turn.sin_cos();
    let along = (d.x * cos + d.y * sin).abs();
    let across = (d.y * cos - d.x * sin).abs();
    if base.text_user_positioned {
        // Text moved off the line leaves it whole, from about half the gap on.
        let on = match dim {
            Dimension::Linear(l) => l.definition_point,
            Dimension::Aligned(a) => a.definition_point,
            _ => return None,
        };
        let off = ((middle.x - on.x) * -d.y + (middle.y - on.y) * d.x).abs();
        if off >= (height + gap) * 0.5 * along + (width + gap) * 0.5 * across {
            return Some(0.0);
        }
    }
    let reach = ((height * 0.5 + gap) / across).min((width * 0.5 + gap) / along);
    reach.is_finite().then_some(reach)
}

/// Text that follows its dimension line (DIMTIH off) takes the line's angle.
fn aligned_text_rotation(dim: &Dimension, style: &DimStyle) -> Option<f64> {
    if style.dimtih || dim.base().text_rotation.abs() > 1.0e-12 {
        return None;
    }
    reading_direction(dim).map(|d| d.y.atan2(d.x))
}

pub(super) fn explode_dimension(dim: &Dimension) -> Vec<EntityType> {
    explode_dimension_with_style(dim, None)
}
