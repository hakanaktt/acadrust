use super::*;

/// Wraps one paragraph at `width` using an average character width.
pub(super) fn wrap_paragraph(text: &str, width: f64, char_width: f64) -> Vec<String> {
    if width <= 0.0 || char_width <= 0.0 {
        return vec![text.to_string()];
    }
    let max_chars = ((width / char_width).floor() as usize).max(1);
    let mut lines = Vec::new();
    let mut line = String::new();
    for word in text.split(' ') {
        let candidate = if line.is_empty() {
            word.to_string()
        } else {
            format!("{line} {word}")
        };
        if candidate.chars().count() > max_chars && !line.is_empty() {
            lines.push(std::mem::take(&mut line));
            line = word.to_string();
        } else {
            line = candidate;
        }
    }
    lines.push(line);
    lines
}

pub(super) fn mtext_axes(mtext: &MText) -> (Vector3, Vector3) {
    let normal = if mtext.normal.length_squared() > 1e-20 {
        mtext.normal.normalize()
    } else {
        Vector3::UNIT_Z
    };
    let raw_x = mtext.x_direction();
    let projected = raw_x - normal * raw_x.dot(&normal);
    let x_axis = if projected.length_squared() > 1e-20 {
        projected.normalize()
    } else {
        (Matrix3::arbitrary_axis(normal) * Vector3::UNIT_X).normalize()
    };
    let y_axis = normal.cross(&x_axis).normalize();
    (x_axis, y_axis)
}

/// The way to the object coordinates of the plane an MTEXT stands in, and the angle its lines, along `x_axis`, have
/// there: a TEXT keeps its place and its angle in them.
fn object_plane(mtext: &MText, x_axis: Vector3) -> (Matrix3, f64) {
    if mtext.normal == Vector3::UNIT_Z || mtext.normal.length_squared() <= 1e-20 {
        return (Matrix3::identity(), mtext.rotation);
    }
    let to_object = Matrix3::arbitrary_axis(mtext.normal).transpose();
    let along = to_object * x_axis;
    (to_object, along.y.atan2(along.x))
}

pub(super) fn mtext_column_layout(
    mtext: &MText,
    line_count: usize,
    line_index: usize,
) -> (usize, usize) {
    let columns = if mtext.column_data.column_type == 0 {
        1
    } else {
        (mtext.column_data.column_count.max(1) as usize).max(1)
    };
    if columns == 1 || line_count == 0 {
        return (0, line_index);
    }
    let lines_per_column = line_count.div_ceil(columns).max(1);
    let mut column = (line_index / lines_per_column).min(columns - 1);
    if mtext.column_data.flow_reversed {
        column = columns - 1 - column;
    }
    (column, line_index % lines_per_column)
}

pub(super) fn explode_mtext(mtext: &MText) -> Vec<EntityType> {
    let formatted = mtext_format::parse_mtext(&mtext.value, false);
    if uses_formatted_layout(&formatted) {
        return explode_formatted_mtext(mtext, &formatted);
    }
    // One TEXT per line: formatting codes removed, paragraphs and (approximate)
    // word wrapping at the reference rectangle width, aligned by the attachment point.
    let plain = mtext_format::parse_mtext(&mtext.value, true).to_plain_text();
    let height = if mtext.height > 0.0 {
        mtext.height
    } else {
        1.0
    };
    // average character width of typical CAD fonts
    let char_width = height * 0.6;
    let lines: Vec<String> = plain
        .split('\n')
        .flat_map(|paragraph| wrap_paragraph(paragraph, mtext.rectangle_width, char_width))
        .collect();
    let factor = if mtext.line_spacing_factor > 0.0 {
        mtext.line_spacing_factor
    } else {
        1.0
    };
    let spacing = height * 5.0 / 3.0 * factor;
    let total = height + spacing * (lines.len().saturating_sub(1)) as f64;
    let attachment = mtext.attachment_point as i32;
    let column = (attachment - 1).rem_euclid(3);
    let row = (attachment - 1).div_euclid(3).clamp(0, 2);
    // baseline of the first line, measured from the insertion point (y up)
    let first = match row {
        0 => -height,
        1 => -height + total / 2.0,
        _ => -height + total,
    };
    let (x_axis, y_axis) = mtext_axes(mtext);
    let (to_object, rotation) = object_plane(mtext, x_axis);
    let column_width = (mtext.rectangle_width + mtext.column_data.gutter).max(0.0);
    let horizontal = match column {
        0 => TextHorizontalAlignment::Left,
        1 => TextHorizontalAlignment::Center,
        _ => TextHorizontalAlignment::Right,
    };
    let line_count = lines.len();
    lines
        .into_iter()
        .enumerate()
        .filter(|(_, line)| !line.trim().is_empty())
        .map(|(i, line)| {
            let (column_index, row_index) = mtext_column_layout(mtext, line_count, i);
            let y = first - spacing * row_index as f64;
            let column_offset = x_axis * (column_width * column_index as f64);
            let point = to_object * (mtext.insertion_point + column_offset + y_axis * y);
            EntityType::Text(Box::new(Text {
                common: inherit_common(&mtext.common),
                value: line,
                insertion_point: point,
                alignment_point: (column != 0).then_some(point),
                height,
                rotation,
                width_factor: 1.0,
                oblique_angle: 0.0,
                style: mtext.style.clone(),
                horizontal_alignment: horizontal,
                vertical_alignment: TextVerticalAlignment::Baseline,
                normal: mtext.normal,
                thickness: 0.0,
                generation_flags: 0,
            }))
        })
        .collect()
}

pub(super) fn explode_formatted_mtext(
    mtext: &MText,
    document: &mtext_format::MTextDocument,
) -> Vec<EntityType> {
    use crate::entities::mtext_format::MTextColor;
    let base_height = if mtext.height > 0.0 {
        mtext.height
    } else {
        1.0
    };
    let spacing = base_height * 5.0 / 3.0
        * if mtext.line_spacing_factor > 0.0 {
            mtext.line_spacing_factor
        } else {
            1.0
        };
    let (x_axis, y_axis) = mtext_axes(mtext);
    let (to_object, rotation) = object_plane(mtext, x_axis);
    let column_width = (mtext.rectangle_width + mtext.column_data.gutter).max(0.0);
    let lines = wrap_formatted_paragraphs(document, mtext.rectangle_width, base_height);
    let mut result = Vec::new();
    for (line_index, line) in lines.iter().enumerate() {
        let (column_index, row_index) = mtext_column_layout(mtext, lines.len(), line_index);
        let y = -(row_index as f64) * spacing - base_height;
        let column_offset = x_axis * (column_width * column_index as f64);
        for piece in line {
            let span = piece.span;
            let height = span_height(span, base_height);
            let width_factor = span.properties.width_factor.unwrap_or(1.0).max(1e-9);
            let point = to_object
                * (mtext.insertion_point + column_offset + y_axis * y + x_axis * piece.x);
            let mut text = Text {
                common: inherit_common(&mtext.common),
                value: piece.text.clone(),
                insertion_point: point,
                alignment_point: None,
                height,
                rotation,
                width_factor,
                oblique_angle: span.properties.oblique_angle.unwrap_or(0.0).to_radians(),
                style: mtext.style.clone(),
                horizontal_alignment: TextHorizontalAlignment::Left,
                vertical_alignment: TextVerticalAlignment::Baseline,
                normal: mtext.normal,
                thickness: 0.0,
                generation_flags: 0,
            };
            if let Some(font) = span.properties.font.as_ref() {
                if !font.name.is_empty() {
                    text.style = font.name.clone();
                }
            }
            if let Some(color) = span.properties.color {
                text.common.color = match color {
                    MTextColor::Index(index) => Color::from_index(index as i16),
                    MTextColor::TrueColor(value) => Color::from_true_color_value(value as i32),
                    MTextColor::ByLayer => Color::ByLayer,
                    MTextColor::ByBlock => Color::ByBlock,
                    MTextColor::None => text.common.color,
                };
            }
            if let Some((r, g, b)) = span.properties.color_rgb {
                text.common.color = Color::Rgb { r, g, b };
            }
            result.push(EntityType::Text(Box::new(text)));
        }
    }
    result
}

fn span_height(span: &mtext_format::MTextSpan, base_height: f64) -> f64 {
    use crate::entities::mtext_format::MTextScalar;
    match span.properties.height {
        Some(MTextScalar::Factor(factor)) => (base_height * factor).max(1e-9),
        Some(MTextScalar::Absolute(value)) => value.max(1e-9),
        None => base_height,
    }
}

/// A run of one span's text on one wrapped line, `x` from the MTEXT's left
/// edge. `tab`: the run starts at a tab stop.
struct LinePiece<'a> {
    span: &'a mtext_format::MTextSpan,
    text: String,
    x: f64,
    #[cfg_attr(not(feature = "render-compile"), expect(dead_code, reason = "read by `mtext_tab_starts`, which only the renderer calls"))]
    tab: bool,
}

/// The next tab stop after `x`: a set stop, else the left margin when `x` is
/// short of it (a hanging indent), else the next multiple of four heights.
fn next_tab(x: f64, stops: &[f64], left: f64, base_height: f64) -> f64 {
    stops.iter().copied().find(|stop| *stop > x + 1e-9).unwrap_or_else(|| {
        if x < left - 1e-9 {
            left
        } else {
            let step = 4.0 * base_height;
            ((x / step + 1e-9).floor() + 1.0) * step
        }
    })
}

/// Whether the paragraphs need the formatted layout for their indents,
/// margins or tabs.
fn has_paragraph_layout(document: &mtext_format::MTextDocument) -> bool {
    document.paragraphs.iter().any(|paragraph| {
        let props = &paragraph.properties;
        props.first_line_indent.is_some_and(|v| v != 0.0)
            || props.left_margin.is_some_and(|v| v != 0.0)
            || props.right_margin.is_some_and(|v| v != 0.0)
            || props.tab_stops.iter().any(|stop| stop.position() != 0.0)
            || paragraph.spans.iter().any(|span| span.text.contains('\t'))
    })
}

/// Which of the TEXT parts `explode` makes of this MTEXT start at a tab
/// stop, in their order: a renderer that measures the runs again moves those
/// to the stop instead of packing them after the run before.
#[cfg(feature = "render-compile")]
pub(crate) fn mtext_tab_starts(mtext: &MText) -> Vec<bool> {
    let formatted = mtext_format::parse_mtext(&mtext.value, false);
    if !uses_formatted_layout(&formatted) {
        return Vec::new();
    }
    let base_height = if mtext.height > 0.0 { mtext.height } else { 1.0 };
    wrap_formatted_paragraphs(&formatted, mtext.rectangle_width, base_height)
        .iter()
        .flatten()
        .map(|piece| piece.tab)
        .collect()
}

fn uses_formatted_layout(document: &mtext_format::MTextDocument) -> bool {
    has_paragraph_layout(document)
        || document.paragraphs.iter().any(|paragraph| {
            paragraph.spans.len() > 1 || paragraph.spans.iter().any(|span| !span.is_plain())
        })
}

/// Lays the paragraphs out in lines, breaking at spaces once a line passes
/// `width` (no wrapping when it is 0), each span measured with its own
/// height and width factor at the average character width `explode_mtext`
/// wraps plain text with (#1082). A paragraph's first line starts at its
/// left margin plus its first-line indent, the others at the left margin,
/// and the right margin narrows the wrap width; a tab moves to the next tab
/// stop. Indents, margins and stops hold for later paragraphs until a code
/// changes them, and once one code says `x` they are all in text heights.
fn wrap_formatted_paragraphs(
    document: &mtext_format::MTextDocument,
    width: f64,
    base_height: f64,
) -> Vec<Vec<LinePiece<'_>>> {
    let mut lines = Vec::new();
    let (mut first, mut left, mut right) = (0.0, 0.0, 0.0);
    let mut stops: Vec<f64> = Vec::new();
    let mut in_heights = false;
    for paragraph in &document.paragraphs {
        let props = &paragraph.properties;
        in_heights |= props.in_text_heights;
        let unit = if in_heights { base_height } else { 1.0 };
        first = props.first_line_indent.map_or(first, |v| v * unit);
        left = props.left_margin.map_or(left, |v| v * unit);
        right = props.right_margin.map_or(right, |v| v * unit);
        if !props.tab_stops.is_empty() {
            stops = props
                .tab_stops
                .iter()
                .map(|stop| stop.position() * unit)
                .filter(|stop| *stop > 0.0)
                .collect();
            stops.sort_by(f64::total_cmp);
        }
        let limit = if width > 0.0 { (width - right).max(0.0) } else { 0.0 };
        let mut origin = left + first;
        let mut line = Vec::new();
        let mut advance = origin;
        // A line breaks only at a space, also where one span ends with it.
        let mut after_space = false;
        // The next run starts at a tab stop.
        let mut tab = false;
        for span in &paragraph.spans {
            let value = span
                .stacking
                .as_ref()
                .map(|stack| stack.to_plain_text())
                .unwrap_or_else(|| span.text.clone());
            if value.is_empty() {
                continue;
            }
            let char_width = span_height(span, base_height)
                * 0.6
                * span.properties.width_factor.unwrap_or(1.0).max(1e-9);
            for (segment_index, segment) in value.split('\t').enumerate() {
                if segment_index > 0 {
                    advance = next_tab(advance, &stops, left, base_height);
                    tab = true;
                    after_space = true;
                }
                if segment.is_empty() {
                    continue;
                }
                if limit <= 0.0 || span.stacking.is_some() {
                    line.push(LinePiece {
                        span,
                        x: advance,
                        text: segment.to_string(),
                        tab: std::mem::take(&mut tab),
                    });
                    advance += segment.chars().count() as f64 * char_width;
                    after_space = segment.ends_with(' ');
                    continue;
                }
                let mut run = String::new();
                let mut run_x = advance;
                let mut run_tab = false;
                for (index, word) in segment.split(' ').enumerate() {
                    let token = if index == 0 { word.to_string() } else { format!(" {word}") };
                    let token_width = token.chars().count() as f64 * char_width;
                    let breakable = index > 0 || after_space;
                    if breakable
                        && advance > origin + 1e-9
                        && !word.is_empty()
                        && advance + token_width > limit
                    {
                        if !run.trim().is_empty() {
                            line.push(LinePiece {
                                span,
                                x: run_x,
                                text: std::mem::take(&mut run),
                                tab: std::mem::take(&mut run_tab),
                            });
                        }
                        lines.push(std::mem::take(&mut line));
                        origin = left;
                        run = word.to_string();
                        run_x = left;
                        run_tab = false;
                        tab = false;
                        advance = left + word.chars().count() as f64 * char_width;
                    } else {
                        if run.is_empty() {
                            run_x = advance;
                            run_tab = std::mem::take(&mut tab);
                        }
                        run.push_str(&token);
                        advance += token_width;
                    }
                }
                after_space = segment.ends_with(' ');
                if !run.is_empty() {
                    line.push(LinePiece { span, x: run_x, text: run, tab: run_tab });
                }
            }
        }
        lines.push(line);
    }
    lines
}
