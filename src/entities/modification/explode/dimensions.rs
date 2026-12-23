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

/// A decimal number with `decimals` places and `separator` for the point,
/// its leading zero (`0.5` as `.5`) or its trailing zeros left out on request.
fn format_decimal(
    value: f64,
    decimals: i16,
    separator: char,
    leading: bool,
    trailing: bool,
) -> String {
    let decimals = decimals.clamp(0, 12) as usize;
    let mut text = format!("{value:.decimals$}");
    if trailing && text.contains('.') {
        text = text.trim_end_matches('0').trim_end_matches('.').to_owned();
        if text.is_empty() || text == "-" {
            text = "0".to_owned();
        }
    }
    if leading {
        if let Some(rest) = text.strip_prefix("0.") {
            text = format!(".{rest}");
        } else if let Some(rest) = text.strip_prefix("-0.") {
            text = format!("-.{rest}");
        }
    }
    if separator != '.' {
        text = text.replace('.', &separator.to_string());
    }
    text
}

/// DIMDSEP: a comma, or the point.
fn decimal_separator(style: &DimStyle) -> char {
    if style.dimdsep == 44 {
        ','
    } else {
        '.'
    }
}

/// Text `DIMTFAC` times as high as the dimension's: fractions, tolerances.
fn small(text: &str, style: &DimStyle) -> String {
    let factor = style.dimtfac;
    if factor.is_finite() && factor > 0.0 && (factor - 1.0).abs() > 1.0e-9 {
        format!("{{\\H{factor}x;{text}}}")
    } else {
        text.to_owned()
    }
}

/// Feet and inches of `whole` inches as DIMZIN's low two bits show them: 0
/// leaves out zero feet and exactly zero inches, 1 keeps both, 2 keeps zero
/// feet, 3 keeps zero inches. `inches` is the inches as text (with their
/// fraction or decimals), `none` whether they are exactly zero.
fn feet_and_inches(feet: u64, inches: &str, none: bool, zin: i16) -> String {
    let zero_feet = matches!(zin & 3, 1 | 2);
    let zero_inches = matches!(zin & 3, 1 | 3);
    let shows_feet = feet != 0 || zero_feet;
    let shows_inches = !none || zero_inches || !shows_feet;
    match (shows_feet, shows_inches) {
        (true, true) => format!("{feet}'-{inches}\""),
        (true, false) => format!("{feet}'"),
        _ => format!("{inches}\""),
    }
}

/// A length in inches and a fraction of an inch no finer than `1/2^decimals`,
/// after the feet when `feet` (architectural units). DIMFRAC stacks the
/// fraction (0 with a horizontal bar, 1 with a diagonal one) or leaves it on
/// the line (2).
fn format_fractional(value: f64, decimals: i16, zin: i16, feet: bool, style: &DimStyle) -> String {
    let parts = 1_u64 << decimals.clamp(0, 8);
    let ticks = (value.abs() * parts as f64).round() as u64;
    let whole = ticks / parts;
    let (mut over, mut under) = (ticks % parts, parts);
    while over != 0 && over % 2 == 0 {
        over /= 2;
        under /= 2;
    }
    let (feet_count, inches) = if feet { (whole / 12, whole % 12) } else { (0, whole) };
    let shows_feet = feet && (feet_count != 0 || matches!(zin & 3, 1 | 2));
    let mut text = String::new();
    // Zero inches are written before a fraction only after the feet.
    if inches != 0 || over == 0 || shows_feet {
        text = inches.to_string();
    }
    if over != 0 {
        match style.dimfrac {
            2 if text.is_empty() => text = format!("{over}/{under}"),
            2 => text = format!("{text} {over}/{under}"),
            1 => text.push_str(&small(&format!("\\S{over}#{under};"), style)),
            _ => text.push_str(&small(&format!("\\S{over}/{under};"), style)),
        }
    }
    if feet {
        text = feet_and_inches(feet_count, &text, inches == 0 && over == 0, zin);
    }
    if value < 0.0 && ticks != 0 {
        text.insert(0, '-');
    }
    text
}

/// A length in the units `unit` names (DIMLUNIT: 1 scientific, 2 decimal, 3
/// engineering, 4 architectural, 5 fractional), to `decimals` places, with
/// the zeros `zin` (DIMZIN's bits) leaves out.
fn format_length(value: f64, unit: i16, decimals: i16, zin: i16, style: &DimStyle) -> String {
    let separator = decimal_separator(style);
    let (leading, trailing) = (zin & 4 != 0, zin & 8 != 0);
    let places = decimals.clamp(0, 12);
    match unit {
        1 => {
            let mut exponent = if value == 0.0 {
                0
            } else {
                value.abs().log10().floor() as i32
            };
            let mut mantissa = value / 10_f64.powi(exponent);
            // 9.996 at two places is 1.00E+01, not 10.00E+00.
            let rounded = format!("{:.*}", places as usize, mantissa.abs());
            if rounded.starts_with("10") {
                exponent += 1;
                mantissa /= 10.0;
            }
            let sign = if exponent < 0 { '-' } else { '+' };
            format!(
                "{}E{sign}{:02}",
                format_decimal(mantissa, places, separator, false, trailing),
                exponent.abs()
            )
        }
        3 => {
            let scale = 10_f64.powi(i32::from(places));
            let total = (value.abs() * scale).round() / scale;
            let feet = (total / 12.0).floor();
            let inches = total - feet * 12.0;
            let text = format_decimal(inches, places, separator, leading, trailing);
            let mut text = feet_and_inches(feet as u64, &text, inches == 0.0, zin);
            if value < 0.0 && total != 0.0 {
                text.insert(0, '-');
            }
            text
        }
        4 => format_fractional(value, decimals, zin, true, style),
        5 => format_fractional(value, decimals, zin, false, style),
        _ => format_decimal(value, places, separator, leading, trailing),
    }
}

/// An angle of `degrees` in the units DIMAUNIT names: decimal degrees,
/// degrees with minutes and seconds, gradians or radians, DIMADEC precise.
fn format_angle(degrees: f64, decimals: i16, style: &DimStyle) -> String {
    let separator = decimal_separator(style);
    // DIMAZIN counts 1 leading, 2 trailing.
    let (leading, trailing) = (style.dimazin & 1 != 0, style.dimazin & 2 != 0);
    let decimal = |value: f64| format_decimal(value, decimals, separator, leading, trailing);
    match style.dimaunit {
        1 => {
            let places = decimals.clamp(0, 12);
            if places == 0 {
                return format!("{}\u{b0}", degrees.round());
            }
            if places <= 2 {
                let minutes = (degrees.abs() * 60.0).round() as u64;
                let sign = if degrees < 0.0 && minutes != 0 { "-" } else { "" };
                return format!("{sign}{}\u{b0}{}'", minutes / 60, minutes % 60);
            }
            let scale = 10_f64.powi(i32::from(places - 4).max(0));
            let seconds = (degrees.abs() * 3600.0 * scale).round() / scale;
            let whole = (seconds / 3600.0).floor();
            let minutes = ((seconds - whole * 3600.0) / 60.0).floor();
            let rest = seconds - whole * 3600.0 - minutes * 60.0;
            let sign = if degrees < 0.0 && seconds != 0.0 { "-" } else { "" };
            format!(
                "{sign}{whole}\u{b0}{minutes}'{}\"",
                format_decimal(rest, (places - 4).max(0), separator, false, false)
            )
        }
        2 => format!("{}g", decimal(degrees * 10.0 / 9.0)),
        3 => format!("{}r", decimal(degrees.to_radians())),
        // An angle takes the degree sign.
        _ => format!("{}\u{b0}", decimal(degrees)),
    }
}

/// The measurement of `dim` in its primary units: the value with DIMPOST
/// round it (and `R` or the diameter sign before a radius or diameter),
/// then its tolerance (DIMTOL), or its two limits (DIMLIM) in its place.
fn primary_text(dim: &Dimension, style: &DimStyle) -> String {
    let is_angular = dim.base().is_angular();
    let mut value = dim.measurement();
    if !is_angular {
        value *= style.dimlfac;
    }
    if style.dimrnd.is_finite() && style.dimrnd > 0.0 {
        value = (value / style.dimrnd).round() * style.dimrnd;
    }
    let number = |value: f64, decimals: i16, zin: i16| {
        if is_angular {
            format_angle(value, decimals, style)
        } else {
            format_length(value, style.dimlunit, decimals, zin, style)
        }
    };
    let (decimals, zin) = if is_angular {
        (style.dimadec, 0)
    } else {
        (style.dimdec, style.dimzin)
    };
    // A tolerance value: DIMTDEC places, DIMTZIN's zeros.
    let deviation = |value: f64| {
        if is_angular {
            let separator = decimal_separator(style);
            let (leading, trailing) = (style.dimtzin & 4 != 0, style.dimtzin & 8 != 0);
            format_decimal(value, style.dimtdec, separator, leading, trailing)
        } else {
            format_length(value, style.dimlunit, style.dimtdec, style.dimtzin, style)
        }
    };
    let mut text = if style.dimlim {
        small(
            &format!(
                "\\S{}^{};",
                deviation(value + style.dimtp),
                deviation(value - style.dimtm)
            ),
            style,
        )
    } else {
        number(value, decimals, zin)
    };
    // DIMPOST is for lengths.
    if !is_angular {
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
        if postfix.contains("<>") {
            text = postfix.replace("<>", &text);
        } else {
            text.push_str(postfix);
        }
    }
    if style.dimtol && !style.dimlim {
        let (plus, minus) = (style.dimtp, style.dimtm);
        if (plus - minus).abs() <= 1.0e-12 {
            if plus != 0.0 {
                text.push('\u{b1}');
                text.push_str(&deviation(plus.abs()));
            }
        } else {
            let upper = if plus < 0.0 { '-' } else { '+' };
            let lower = if minus < 0.0 { '+' } else { '-' };
            text.push_str(&small(
                &format!(
                    "\\S{upper}{}^{lower}{};",
                    deviation(plus.abs()),
                    deviation(minus.abs())
                ),
                style,
            ));
        }
    }
    text
}

/// The measurement of `dim` in the alternate units (DIMALTF times the
/// length, in DIMALTU units, DIMALTD precise) with DIMAPOST round it. `None`
/// for an angle, which has none.
fn alternate_text(dim: &Dimension, style: &DimStyle) -> Option<String> {
    if dim.base().is_angular() {
        return None;
    }
    let mut value = dim.measurement() * style.dimlfac * style.dimaltf;
    if style.dimaltrnd.is_finite() && style.dimaltrnd > 0.0 {
        value = (value / style.dimaltrnd).round() * style.dimaltrnd;
    }
    // DIMALTU 6 and 7 are architectural and fractional again (not stacked).
    let unit = match style.dimaltu {
        6 => 4,
        7 => 5,
        unit => unit,
    };
    let text = format_length(value, unit, style.dimaltd, style.dimaltz, style);
    let postfix = &style.dimapost;
    Some(if postfix.contains("[]") {
        postfix.replace("[]", &text)
    } else {
        format!("{text}{postfix}")
    })
}

/// The text a dimension shows for its measurement: the primary units, and
/// with DIMALT the alternate units after them in square brackets.
pub(super) fn format_dimension_value(dim: &Dimension, style: &DimStyle) -> String {
    let primary = primary_text(dim, style);
    match alternate_text(dim, style).filter(|_| style.dimalt) {
        Some(alternate) => format!("{primary} [{alternate}]"),
        None => primary,
    }
}

/// The text a dimension shows: its measurement as the style writes it, or
/// its text override with `<>` and `[]` filled in. `None` when the override
/// suppresses the text.
pub(crate) fn dimension_text_value(dim: &Dimension, style: Option<&DimStyle>) -> Option<String> {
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
    // `<>` stands for the measurement, `[]` for it in the alternate units.
    let formatted = style
        .map(|style| primary_text(dim, style))
        .unwrap_or_else(|| format!("{:.4}", dim.measurement()));
    let alternate = style
        .and_then(|style| alternate_text(dim, style))
        .unwrap_or_default();
    // `\X` sends what follows below the dimension line: a second line of text
    // centred on the line.
    Some(
        override_text
            .replace("<>", &formatted)
            .replace("[]", &alternate)
            .replacen("\\X", "\\P", 1),
    )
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

/// The direction an ordinate dimension's leader leaves its feature in (the
/// axis the ordinate is not measured on, toward the leader's end) and the
/// axis across it.
fn ordinate_axes(d: &DimensionOrdinate) -> (Vector3, Vector3) {
    let (x_axis, y_axis) = d.local_axes();
    let (main, across) = if d.is_ordinate_type_x {
        (y_axis, x_axis)
    } else {
        (x_axis, y_axis)
    };
    if (d.leader_endpoint - d.feature_location).dot(&main) < 0.0 {
        (main * -1.0, across)
    } else {
        (main, across)
    }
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
    // A radius or diameter stores where its text stands whether or not the
    // user moved it: the leader runs to it.
    let radial = matches!(
        dim,
        Dimension::Radius(_) | Dimension::Diameter(_) | Dimension::LargeRadial(_)
    );
    let stored = radial && base.text_middle_point.length_squared() > 1.0e-20;
    if !base.text_user_positioned && !stored {
        text_middle_point = default_dimension_text_point(dim);
    }
    // DIMTSZ draws oblique strokes for arrowheads, and the dimension line
    // then runs to its ends.
    let tick = style
        .map(|style| (style.dimtsz * style_scale).abs())
        .filter(|tick| tick.is_finite() && *tick > 0.0);
    let line_trim = if tick.is_some() { 0.0 } else { arrow_size };
    // How far text reaches either side of its middle, for a leader that
    // stops short of it.
    let text_reach = text_value.as_deref().map_or(0.0, |text| {
        let height = style.map_or(2.5, |style| (style.dimtxt * style_scale).abs());
        let widest = text
            .split("\\P")
            .map(crate::entities::text::estimated_width_in_heights)
            .fold(0.0, f64::max);
        widest * height * 0.5 + dimension_gap
    });
    // DIMCEN: a centre mark (positive) or centre lines (negative) of a
    // radius or diameter whose text stands outside the curve.
    let center_mark = |center: Vector3, radius: f64, result: &mut Vec<EntityType>| {
        let Some(mark) = style.map(|style| style.dimcen * style_scale).filter(|m| *m != 0.0) else {
            return;
        };
        let size = mark.abs();
        let basis = Matrix3::arbitrary_axis(base.normal);
        for axis in [basis * Vector3::UNIT_X, basis * Vector3::UNIT_Y] {
            result.push(line_entity(
                center - axis * size,
                center + axis * size,
                0.0,
                base.normal,
                line_common,
            ));
            if mark < 0.0 && radius > 2.0 * size {
                for side in [-1.0, 1.0] {
                    result.push(line_entity(
                        center + axis * (side * 2.0 * size),
                        center + axis * (side * (radius + size)),
                        0.0,
                        base.normal,
                        line_common,
                    ));
                }
            }
        }
    };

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
    let mut text_rotation = style.and_then(|style| aligned_text_rotation(dim, style));
    if let Dimension::Ordinate(d) = dim {
        // Ordinate text reads along its leader unless the style keeps text
        // horizontal, and stands where the drawing stores it, else in line
        // with the leader past its end.
        let (main, _) = ordinate_axes(d);
        if style.is_some_and(|style| !style.dimtoh) && base.text_rotation.abs() <= 1.0e-12 {
            let flat = Matrix3::arbitrary_axis(base.normal).transpose() * main;
            let mut angle = flat.y.atan2(flat.x);
            if angle > PI * 0.5 + 1.0e-9 || angle <= -PI * 0.5 + 1.0e-9 {
                angle += PI;
            }
            text_rotation = Some(angle.rem_euclid(2.0 * PI));
        }
        if base.text_middle_point.length_squared() > 1.0e-20 {
            text_middle_point = base.text_middle_point;
        } else if !base.text_user_positioned {
            text_middle_point = d.leader_endpoint + main * text_reach;
        }
        // Text above the line (DIMTAD) stands clear of the leader, on the
        // side it reads up to.
        if let (Some(angle), Some(style)) = (text_rotation, style.filter(|s| s.dimtad != 0)) {
            let up = Matrix3::arbitrary_axis(base.normal) * Vector3::new(-angle.sin(), angle.cos(), 0.0);
            let lift = dimension_gap + (style.dimtxt * style_scale).abs() * 0.5;
            text_middle_point = text_middle_point + up * lift;
        }
    }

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
                        line_trim,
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
                        line_trim,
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
            let (center, tip) = (d.angle_vertex, d.definition_point);
            let radius = center.distance(&tip);
            if radius > 1.0e-12 {
                let outward = (tip - center) * (1.0 / radius);
                if center.distance(&text_middle_point) > radius {
                    // The arrow touches the curve from outside, its leader
                    // running on to the text.
                    let reach = (text_middle_point - tip).dot(&outward) - text_reach;
                    if reach > arrow_size {
                        result.push(line_entity(
                            tip + outward * arrow_size,
                            tip + outward * reach,
                            0.0,
                            base.normal,
                            line_common,
                        ));
                    }
                    center_mark(center, radius, &mut result);
                    arrows.push((tip, tip + outward));
                } else {
                    // From the centre out to the curve, the text on the line.
                    result.push(line_entity(
                        center,
                        tip - outward * arrow_size.min(radius),
                        0.0,
                        base.normal,
                        line_common,
                    ));
                    arrows.push((tip, center));
                }
            }
        }
        Dimension::Diameter(d) => {
            let (near, far) = (d.angle_vertex, d.definition_point);
            let center = midpoint(near, far);
            let radius = center.distance(&near);
            if radius > 1.0e-12 {
                let outward = (near - center) * (1.0 / radius);
                if center.distance(&text_middle_point) > radius {
                    let reach = (text_middle_point - near).dot(&outward) - text_reach;
                    if reach > arrow_size {
                        result.push(line_entity(
                            near + outward * arrow_size,
                            near + outward * reach,
                            0.0,
                            base.normal,
                            line_common,
                        ));
                    }
                    arrows.push((near, near + outward));
                    if style.is_some_and(|style| style.dimtofl) {
                        // A line across the circle, the far arrow outside too.
                        result.push(line_entity(near, far, 0.0, base.normal, line_common));
                        arrows.push((far, far - outward));
                    } else {
                        center_mark(center, radius, &mut result);
                    }
                } else {
                    // Across the circle, an arrow inside at each end.
                    let trim = arrow_size.min(radius);
                    result.push(line_entity(
                        near - outward * trim,
                        far + outward * trim,
                        0.0,
                        base.normal,
                        line_common,
                    ));
                    arrows.push((near, far));
                    arrows.push((far, near));
                }
            }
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
        }
        Dimension::Ordinate(d) => {
            // Out from the feature along the axis the ordinate is not
            // measured on; where the leader's end lies to one side, across
            // to it over two arrow lengths, ending two arrow lengths before
            // that end; then on to it, and with text above the line (DIMTAD)
            // under the text.
            let (main, across) = ordinate_axes(d);
            let delta = d.leader_endpoint - d.feature_location;
            let (run, offset) = (delta.dot(&main), delta.dot(&across));
            let start = d.feature_location
                + main * style.map_or(0.0, |style| style.dimexo.max(0.0) * style_scale).min(run);
            let mut points = vec![start];
            if offset.abs() > 1.0e-9 {
                let jog = (2.0 * arrow_size).min(run / 3.0);
                points.push(d.feature_location + main * (run - 2.0 * jog));
                points.push(d.feature_location + main * (run - jog) + across * offset);
            }
            let above = style.is_some_and(|style| style.dimtad != 0);
            points.push(d.leader_endpoint + main * if above { 2.0 * text_reach } else { 0.0 });
            for pair in points.windows(2) {
                if (pair[1] - pair[0]).length() > 1e-12 {
                    result.push(line_entity(pair[0], pair[1], 0.0, base.normal, line_common));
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
            // From the override centre along a line parallel to the radius,
            // across the jog (DIMJOGANG to the radius) and down the radius to
            // the arrow on the curve.
            let tip = d.chord_point;
            let radial = tip - d.definition_point;
            let length = radial.length();
            if length > 1.0e-12 {
                let outward = radial * (1.0 / length);
                let side = base.normal.normalize().cross(&outward);
                let offset = (d.override_center - tip).dot(&side);
                let at_jog = (d.jog_point - tip).dot(&outward);
                let angle = if d.jog_angle.abs() > 1.0e-9 {
                    d.jog_angle
                } else {
                    style.map_or(std::f64::consts::FRAC_PI_4, |style| style.dimjogang)
                };
                let slant = angle.tan().abs();
                let run = if slant > 1.0e-9 { offset.abs() / slant } else { 0.0 };
                // The jog is centred on the jog point, half its run each way.
                let upper = tip + outward * (at_jog + run * 0.5);
                let lower = tip + outward * (at_jog - run * 0.5) + side * offset;
                let start = tip - outward * arrow_size.min(length);
                for (from, to) in [(start, upper), (upper, lower), (lower, d.override_center)] {
                    if from.distance(&to) > 1.0e-12 {
                        result.push(line_entity(from, to, 0.0, base.normal, line_common));
                    }
                }
                arrows.push((tip, tip - outward));
            }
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
        if let Some(tick) = tick {
            // An oblique stroke through the end of the dimension line, which
            // DIMDLE carries on past it.
            let inward = (toward - tip).normalize();
            let across = base.normal.normalize().cross(&inward);
            let reach = (inward + across) * tick;
            result.push(line_entity(tip - reach, tip + reach, 0.0, base.normal, line_common));
            let past = style.map_or(0.0, |style| (style.dimdle * style_scale).abs());
            if past > 0.0 {
                result.push(line_entity(tip, tip - inward * past, 0.0, base.normal, line_common));
            }
            continue;
        }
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
