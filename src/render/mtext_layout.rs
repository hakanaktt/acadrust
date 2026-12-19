//! MTEXT laid out as it is displayed.
//!
//! [`layout`] turns the text of an MTEXT into runs of one face on one
//! baseline, the rules of its underlines, overlines, strike-throughs and
//! fraction bars, and the box they stand in. Lines break where the fonts the
//! runs are drawn in say they do: every advance comes from a [`Measure`].
//! `EntityType::explode` keeps its own, rougher layout: EXPLODE has no fonts.
//!
//! Coordinates are in the MTEXT's own frame: x along the text, y up, the
//! insertion point at the origin.
//!
//! # Text that runs down the page
//!
//! An MTEXT whose drawing direction is top to bottom (or by a vertical text
//! style), in an SHX font with vertical forms, is laid out by
//! [`layout_down`]: each line is a column of characters, one under the
//! other, and the columns follow one another from left to right. AutoCAD's
//! own measures for such text are not documented and no drawing at hand has
//! one, so these are assumptions: a column is one text height wide, columns
//! are a line pitch apart (5/3 of the text height times the line spacing
//! factor), a column is not broken at the defined width, and a stack is
//! written out with its slash. The attachment point places the box of all
//! the columns as it places the box of lines.

use crate::entities::mtext_format::{
    parse_mtext, MTextColor, MTextFont, MTextLineAlignment, MTextLineSpacing,
    MTextParagraphAlignment, MTextScalar, SpanProperties, StackingData, StackingType, TabStop,
};
use crate::entities::{AttachmentPoint, LineSpacingStyle, MText};
use crate::types::Color;

/// Underline, in text heights above the baseline.
pub(crate) const UNDERLINE_Y: f64 = -0.2;
/// Overline, in text heights above the baseline.
pub(crate) const OVERLINE_Y: f64 = 1.2;
/// Strike-through, in text heights above the baseline.
pub(crate) const STRIKE_Y: f64 = 0.5;
/// Default baseline-to-baseline pitch in text heights ("3-on-5").
const PITCH: f64 = 5.0 / 3.0;
/// Default tab stops, in text heights.
const TAB_GRID: f64 = 4.0;

/// What a string measures in a font, in text heights at width factor 1.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct Extent {
    /// Advance of each character.
    pub advances: Vec<f64>,
    /// Highest and lowest ink over the baseline; 0 and 0 without ink.
    pub top: f64,
    pub bottom: f64,
}

/// The fonts of the MTEXT being laid out.
pub(crate) trait Measure {
    /// `text` in `font`, or in the font of the MTEXT's text style for `None`.
    fn extent(&mut self, font: Option<&MTextFont>, text: &str) -> Extent;

    /// How far each character of `text` moves the pen down the page in
    /// `font`, for text that runs down it, in text heights.
    fn drops(&mut self, font: Option<&MTextFont>, text: &str) -> Vec<f64>;
}

/// What the text style gives a run that sets none of its own.
#[derive(Debug, Clone, Copy)]
pub(crate) struct StyleDefaults {
    pub width_factor: f64,
    /// Radians.
    pub oblique: f64,
    /// The text runs down the page, in a font that can: see the module's
    /// notes.
    pub down: bool,
}

/// Characters of one face on one baseline.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Run {
    pub text: String,
    /// Start of the baseline.
    pub x: f64,
    pub y: f64,
    pub height: f64,
    pub width_factor: f64,
    /// Radians.
    pub oblique: f64,
    /// Advance of the run.
    pub width: f64,
    /// `\f` or `\F` font; `None` for the text style's.
    pub font: Option<MTextFont>,
    /// `\C` or `\c` colour; `None` for the entity's.
    pub color: Option<Color>,
    /// The run goes down the page: `x` and `y` are the top centre of its
    /// first character and `width` is how far down it reaches.
    pub down: bool,
}

/// A straight stroke: an underline, overline, strike-through or fraction bar.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Rule {
    pub from: [f64; 2],
    pub to: [f64; 2],
    pub color: Option<Color>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct Layout {
    pub runs: Vec<Run>,
    pub rules: Vec<Rule>,
    /// Left, bottom, right and top of the text box: the defined width (or the
    /// longest line without one), from the top of the first line to the
    /// lowest ink of the last.
    pub bounds: [f64; 4],
}

#[derive(Clone, PartialEq)]
struct Face {
    font: Option<MTextFont>,
    height: f64,
    width_factor: f64,
    oblique: f64,
    tracking: f64,
    color: Option<Color>,
    underline: bool,
    overline: bool,
    strike: bool,
    align: MTextLineAlignment,
}

impl Face {
    fn of(properties: &SpanProperties, base_height: f64, style: StyleDefaults) -> Self {
        let height = match properties.height {
            Some(MTextScalar::Factor(factor)) => base_height * factor,
            Some(MTextScalar::Absolute(value)) => value,
            None => base_height,
        };
        let color = match (properties.color_rgb, properties.color) {
            (Some((r, g, b)), _) => Some(Color::Rgb { r, g, b }),
            (None, Some(MTextColor::Index(index))) => Some(Color::from_index(index as i16)),
            (None, Some(MTextColor::TrueColor(value))) => {
                Some(Color::from_true_color_value(value as i32))
            }
            (None, Some(MTextColor::ByLayer)) => Some(Color::ByLayer),
            (None, Some(MTextColor::ByBlock)) => Some(Color::ByBlock),
            (None, Some(MTextColor::None) | None) => None,
        };
        Self {
            font: properties
                .font
                .clone()
                .filter(|font| !font.name.trim().is_empty()),
            height: if height > 1e-12 { height } else { base_height },
            width_factor: properties
                .width_factor
                .filter(|factor| *factor > 1e-9)
                .unwrap_or(style.width_factor),
            oblique: properties
                .oblique_angle
                .map_or(style.oblique, f64::to_radians),
            tracking: properties
                .tracking
                .filter(|tracking| *tracking > 1e-3)
                .unwrap_or(1.0),
            color,
            underline: properties.underline(),
            overline: properties.overline(),
            strike: properties.strikethrough(),
            align: properties.line_align.unwrap_or_default(),
        }
    }

    /// `text` at this face's size: its advances in drawing units, and its ink.
    fn measure(&self, measure: &mut dyn Measure, text: &str) -> Extent {
        let mut extent = measure.extent(self.font.as_ref(), text);
        let along = self.height * self.width_factor * self.tracking;
        for advance in &mut extent.advances {
            *advance *= along;
        }
        extent.top *= self.height;
        extent.bottom *= self.height;
        extent
    }
}

/// The two halves of a `\S` stack, placed from its left end on the baseline.
struct Stack {
    /// Text, x, baseline height and advance of each half that has text.
    parts: Vec<(String, f64, f64, f64)>,
    /// The fraction bar or slash.
    rule: Option<([f64; 2], [f64; 2])>,
}

enum Kind {
    Text,
    Space,
    Tab,
    Stack(Stack),
}

struct Atom {
    kind: Kind,
    face: usize,
    text: String,
    advances: Vec<f64>,
    width: f64,
    /// Ink over the baseline of the atom.
    top: f64,
    bottom: f64,
    /// A line may break before it.
    breakable: bool,
    x: f64,
    /// Baseline over the baseline of the line (`\A`).
    lift: f64,
}

#[derive(Clone, Copy, PartialEq)]
enum Align {
    Left,
    Center,
    Right,
    Justified,
    Distributed,
}

/// Paragraph settings, kept until a later `\p` changes them.
#[derive(Clone)]
struct Paragraph {
    first: f64,
    left: f64,
    right: f64,
    stops: Vec<TabStop>,
    in_heights: bool,
    align: Option<Align>,
    spacing: MTextLineSpacing,
    before: f64,
    after: f64,
}

struct Line {
    atoms: Vec<Atom>,
    /// The margin it starts at.
    start: f64,
    right: f64,
    /// Broken by the width, not by its paragraph's end.
    wrapped: bool,
    align: Align,
    spacing: MTextLineSpacing,
    before: f64,
    after: f64,
    /// Height of its characters, of the line before it when it has none.
    cap: f64,
    /// Highest ink over the baseline, at least `cap`.
    ascent: f64,
    /// Lowest ink under the baseline.
    descent: f64,
    starts_column: bool,
    column: usize,
    y: f64,
}

/// Lays `mtext` out. `style` is its text style's width factor and oblique.
pub(crate) fn layout(mtext: &MText, style: StyleDefaults, measure: &mut dyn Measure) -> Layout {
    let base_height = if mtext.height > 0.0 {
        mtext.height
    } else {
        1.0
    };
    if style.down {
        return layout_down(mtext, base_height, style, measure);
    }
    let document = parse_mtext(&mtext.value, false);
    let columns = Columns::of(mtext);
    let width = columns.width.max(0.0);

    let mut faces: Vec<Face> = Vec::new();
    let mut lines: Vec<Line> = Vec::new();
    let mut paragraph = Paragraph {
        first: 0.0,
        left: 0.0,
        right: 0.0,
        stops: Vec::new(),
        in_heights: false,
        align: None,
        spacing: MTextLineSpacing::Default,
        before: 0.0,
        after: 0.0,
    };
    let default_align = match mtext.attachment_point {
        AttachmentPoint::TopLeft | AttachmentPoint::MiddleLeft | AttachmentPoint::BottomLeft => {
            Align::Left
        }
        AttachmentPoint::TopCenter
        | AttachmentPoint::MiddleCenter
        | AttachmentPoint::BottomCenter => Align::Center,
        AttachmentPoint::TopRight | AttachmentPoint::MiddleRight | AttachmentPoint::BottomRight => {
            Align::Right
        }
    };
    let mut last_cap = base_height;
    for source in &document.paragraphs {
        paragraph.apply(&source.properties, base_height);
        let mut atoms = Vec::new();
        for span in &source.spans {
            let face = Face::of(&span.properties, base_height, style);
            let index = match faces.iter().position(|known| *known == face) {
                Some(index) => index,
                None => {
                    faces.push(face);
                    faces.len() - 1
                }
            };
            match &span.stacking {
                Some(stacking) => {
                    atoms.push(stack_atom(stacking, index, &faces[index], measure));
                }
                None => text_atoms(&span.text, index, &faces[index], measure, &mut atoms),
            }
        }
        let empty_cap = Face::of(&source.end_properties, base_height, style).height;
        let broken = break_lines(atoms, &paragraph, width, base_height);
        let count = broken.len();
        for (index, (mut atoms, start, wrapped)) in broken.into_iter().enumerate() {
            let (cap, ascent, descent) = line_metrics(&mut atoms, &faces, empty_cap, &mut last_cap);
            lines.push(Line {
                atoms,
                start,
                right: paragraph.right,
                wrapped,
                align: paragraph.align.unwrap_or(default_align),
                spacing: paragraph.spacing,
                before: if index == 0 { paragraph.before } else { 0.0 },
                after: if index + 1 == count {
                    paragraph.after
                } else {
                    0.0
                },
                cap,
                ascent,
                descent,
                starts_column: index == 0 && source.starts_column,
                column: 0,
                y: 0.0,
            });
        }
    }
    if lines.is_empty() {
        return Layout::default();
    }

    let exact = mtext.line_spacing_style == LineSpacingStyle::Exactly;
    let factor = if mtext.line_spacing_factor > 0.0 {
        mtext.line_spacing_factor
    } else {
        1.0
    };
    let slots: Vec<Slot> = lines
        .iter()
        .map(|line| Slot::of(line, base_height, factor, exact))
        .collect();
    let column_count = columns.flow(&mut lines, &slots);

    // Baselines, each column from its top.
    let mut depth = vec![0.0_f64; column_count];
    let mut previous: Vec<Option<usize>> = vec![None; column_count];
    for index in 0..lines.len() {
        let column = lines[index].column;
        depth[column] += match previous[column] {
            None => lines[index].before + slots[index].first,
            Some(above) => {
                slots[above].below + lines[above].after + lines[index].before + slots[index].above
            }
        };
        previous[column] = Some(index);
        lines[index].y = -depth[column];
    }
    // The box ends at the ink of the lowest line: a descender there counts,
    // one further up does not.
    let bottom = lines
        .iter()
        .map(|line| line.y - line.descent)
        .fold(f64::INFINITY, f64::min);
    let rise = match mtext.attachment_point {
        AttachmentPoint::TopLeft | AttachmentPoint::TopCenter | AttachmentPoint::TopRight => 0.0,
        AttachmentPoint::MiddleLeft
        | AttachmentPoint::MiddleCenter
        | AttachmentPoint::MiddleRight => -bottom / 2.0,
        AttachmentPoint::BottomLeft
        | AttachmentPoint::BottomCenter
        | AttachmentPoint::BottomRight => -bottom,
    };

    // Without a defined width the box is as wide as its longest line.
    let ink_end = |line: &Line| {
        line.atoms
            .iter()
            .rev()
            .find(|atom| !matches!(atom.kind, Kind::Space))
            .map_or(line.start, |atom| atom.x + atom.width)
    };
    let column_width = if width > 0.0 {
        width
    } else {
        lines
            .iter()
            .map(|line| ink_end(line) + line.right)
            .fold(0.0, f64::max)
    };
    let pitch = column_width + columns.gutter;
    let total_width = column_width + pitch * (column_count - 1) as f64;
    let box_left = match default_align {
        Align::Center => -total_width / 2.0,
        Align::Right => -total_width,
        _ => 0.0,
    };

    let mut out = Layout::default();
    let (mut ink_left, mut ink_right) = (f64::INFINITY, f64::NEG_INFINITY);
    for line in &mut lines {
        let end = ink_end(line);
        let free = column_width - line.right - end;
        match line.align {
            Align::Left => {}
            Align::Center => shift(&mut line.atoms, free / 2.0),
            Align::Right => shift(&mut line.atoms, free),
            Align::Justified if line.wrapped => spread(&mut line.atoms, free),
            Align::Distributed => spread(&mut line.atoms, free),
            Align::Justified => {}
        }
        let slot = if columns.reversed {
            column_count - 1 - line.column
        } else {
            line.column
        };
        let origin = [box_left + pitch * slot as f64, line.y + rise];
        if let Some(first) = line.atoms.first() {
            ink_left = ink_left.min(origin[0] + first.x);
            ink_right = ink_right.max(origin[0] + ink_end(line));
        }
        emit_line(line, &faces, origin, &mut out);
    }
    out.bounds = [
        box_left.min(ink_left),
        bottom + rise,
        (box_left + total_width).max(ink_right),
        rise,
    ];
    out
}

/// Lays out an MTEXT whose text runs down the page: a column a line, from
/// left to right. The module's notes say what is assumed.
fn layout_down(
    mtext: &MText,
    base_height: f64,
    style: StyleDefaults,
    measure: &mut dyn Measure,
) -> Layout {
    let document = parse_mtext(&mtext.value, false);
    let factor = if mtext.line_spacing_factor > 0.0 {
        mtext.line_spacing_factor
    } else {
        1.0
    };
    let pitch = factor * PITCH * base_height;
    // Each column: the face, the text and the length of its parts.
    let mut columns: Vec<Vec<(Face, String, f64)>> = Vec::new();
    for paragraph in &document.paragraphs {
        let mut column = Vec::new();
        for span in &paragraph.spans {
            let face = Face::of(&span.properties, base_height, style);
            let text = match &span.stacking {
                Some(stack) => format!("{}/{}", stack.numerator, stack.denominator),
                None => span.text.replace(['\t', '\u{a0}'], " "),
            };
            let drops = measure.drops(face.font.as_ref(), &text);
            let length = drops.iter().sum::<f64>() * face.height;
            column.push((face, text, length));
        }
        columns.push(column);
    }
    let length_of = |column: &Vec<(Face, String, f64)>| column.iter().map(|part| part.2).sum();
    let height = columns.iter().map(length_of).fold(0.0, f64::max);
    if height <= 0.0 {
        return Layout::default();
    }
    let width = base_height + pitch * (columns.len() - 1) as f64;
    let (left, top) = match mtext.attachment_point {
        AttachmentPoint::TopLeft => (0.0, 0.0),
        AttachmentPoint::TopCenter => (-width / 2.0, 0.0),
        AttachmentPoint::TopRight => (-width, 0.0),
        AttachmentPoint::MiddleLeft => (0.0, height / 2.0),
        AttachmentPoint::MiddleCenter => (-width / 2.0, height / 2.0),
        AttachmentPoint::MiddleRight => (-width, height / 2.0),
        AttachmentPoint::BottomLeft => (0.0, height),
        AttachmentPoint::BottomCenter => (-width / 2.0, height),
        AttachmentPoint::BottomRight => (-width, height),
    };
    let mut out = Layout::default();
    for (index, column) in columns.into_iter().enumerate() {
        let x = left + base_height / 2.0 + pitch * index as f64;
        let mut y = top;
        for (face, text, length) in column {
            if !text.trim().is_empty() {
                out.runs.push(Run {
                    text,
                    x,
                    y,
                    height: face.height,
                    width_factor: face.width_factor,
                    oblique: face.oblique,
                    width: length,
                    font: face.font,
                    color: face.color,
                    down: true,
                });
            }
            y -= length;
        }
    }
    out.bounds = [left, top - height, left + width, top];
    out
}

impl Paragraph {
    /// Takes what a `\p` code sets; the rest stays as it was.
    fn apply(
        &mut self,
        properties: &crate::entities::mtext_format::ParagraphProperties,
        base_height: f64,
    ) {
        self.in_heights |= properties.in_text_heights;
        let unit = if self.in_heights { base_height } else { 1.0 };
        self.first = properties
            .first_line_indent
            .map_or(self.first, |v| v * unit);
        self.left = properties.left_margin.map_or(self.left, |v| v * unit);
        self.right = properties.right_margin.map_or(self.right, |v| v * unit);
        if !properties.tab_stops.is_empty() {
            let scaled = |stop: &TabStop| match *stop {
                TabStop::Left(p) => TabStop::Left(p * unit),
                TabStop::Center(p) => TabStop::Center(p * unit),
                TabStop::Right(p) => TabStop::Right(p * unit),
                TabStop::Decimal(p) => TabStop::Decimal(p * unit),
                TabStop::DecimalWithCharacter {
                    position,
                    character,
                } => TabStop::DecimalWithCharacter {
                    position: position * unit,
                    character,
                },
            };
            self.stops = properties
                .tab_stops
                .iter()
                .map(scaled)
                .filter(|stop| stop.position() > 0.0)
                .collect();
            self.stops
                .sort_by(|a, b| a.position().total_cmp(&b.position()));
        }
        match properties.alignment {
            Some(MTextParagraphAlignment::Default) => self.align = None,
            Some(MTextParagraphAlignment::Left) => self.align = Some(Align::Left),
            Some(MTextParagraphAlignment::Center) => self.align = Some(Align::Center),
            Some(MTextParagraphAlignment::Right) => self.align = Some(Align::Right),
            Some(MTextParagraphAlignment::Justified) => self.align = Some(Align::Justified),
            Some(MTextParagraphAlignment::Distributed) => self.align = Some(Align::Distributed),
            None => {}
        }
        if let Some(spacing) = properties.line_spacing {
            self.spacing = spacing;
        }
        self.before = properties
            .spacing_before_distance(base_height)
            .unwrap_or(self.before);
        self.after = properties
            .spacing_after_distance(base_height)
            .unwrap_or(self.after);
    }
}

/// Splits a span into words, runs of spaces and tabs. A word may break after
/// a hyphen between two letters or digits; `\~` (a no-break space) is part
/// of its word and drawn as a space.
fn text_atoms(
    text: &str,
    face_index: usize,
    face: &Face,
    measure: &mut dyn Measure,
    out: &mut Vec<Atom>,
) {
    let chars: Vec<char> = text.chars().collect();
    let mut at = 0;
    while at < chars.len() {
        let first = chars[at];
        let mut end = at + 1;
        let kind = match first {
            '\t' => Kind::Tab,
            ' ' => {
                while end < chars.len() && chars[end] == ' ' {
                    end += 1;
                }
                Kind::Space
            }
            _ => {
                while end < chars.len() && !matches!(chars[end], ' ' | '\t') {
                    let hyphen = chars[end - 1] == '-'
                        && end >= at + 2
                        && chars[end - 2].is_alphanumeric()
                        && chars[end].is_alphanumeric();
                    if hyphen {
                        break;
                    }
                    end += 1;
                }
                Kind::Text
            }
        };
        let text: String = chars[at..end]
            .iter()
            .map(|ch| if *ch == '\u{a0}' { ' ' } else { *ch })
            .collect();
        let extent = if matches!(kind, Kind::Tab) {
            Extent::default()
        } else {
            face.measure(measure, &text)
        };
        // After a space or a tab, and after the hyphen this word was cut at.
        let breakable = match out.last() {
            None => true,
            Some(before) => match before.kind {
                Kind::Space | Kind::Tab => true,
                Kind::Stack(_) => false,
                Kind::Text => at > 0 && before.face == face_index && before.text.ends_with('-'),
            },
        };
        out.push(Atom {
            kind,
            face: face_index,
            width: extent.advances.iter().sum(),
            advances: extent.advances,
            top: extent.top,
            bottom: extent.bottom,
            text,
            breakable,
            x: 0.0,
            lift: 0.0,
        });
        at = end;
    }
}

/// A `\S` stack. Its halves are as high as the run they stand in (a smaller
/// fraction says so itself, `\H0.7x;\S1/2;`): the lower half on the baseline,
/// the upper a third of a height over the lower one's ink, the bar halfway
/// between them. A fraction centres the halves over the bar, a decimal stack
/// lines up the decimal points, a tolerance starts both at the left. In a
/// diagonal stack the upper half stands one ink height up and the lower one
/// follows it, with the slash between.
fn stack_atom(
    stacking: &StackingData,
    face_index: usize,
    face: &Face,
    measure: &mut dyn Measure,
) -> Atom {
    let upper = face.measure(measure, &stacking.numerator);
    let lower = face.measure(measure, &stacking.denominator);
    let (upper_width, lower_width): (f64, f64) =
        (upper.advances.iter().sum(), lower.advances.iter().sum());
    let height = face.height;
    let has = |text: &str| !text.trim().is_empty();
    let lower_top = if has(&stacking.denominator) && lower.top > 0.0 {
        lower.top
    } else {
        height
    };
    let diagonal = stacking.stacking_type == StackingType::Diagonal;
    let gap = if diagonal { 0.0 } else { height / 3.0 };
    let raise = lower_top + gap - upper.bottom.min(0.0);
    let upper_top = if upper.top > 0.0 { upper.top } else { height };
    let (width, upper_x, lower_x) = match stacking.stacking_type {
        StackingType::Diagonal => {
            let slash = height * 0.5;
            (upper_width + slash + lower_width, 0.0, upper_width + slash)
        }
        StackingType::Horizontal => {
            let width = upper_width.max(lower_width);
            (
                width,
                (width - upper_width) / 2.0,
                (width - lower_width) / 2.0,
            )
        }
        StackingType::Limit => (upper_width.max(lower_width), 0.0, 0.0),
        StackingType::Decimal => {
            let before = |text: &str, extent: &Extent| -> f64 {
                let point = text
                    .chars()
                    .position(|ch| matches!(ch, '.' | ','))
                    .unwrap_or(extent.advances.len());
                extent.advances.iter().take(point).sum()
            };
            let (upper_before, lower_before) = (
                before(&stacking.numerator, &upper),
                before(&stacking.denominator, &lower),
            );
            let lead = upper_before.max(lower_before);
            (
                lead + (upper_width - upper_before).max(lower_width - lower_before),
                lead - upper_before,
                lead - lower_before,
            )
        }
    };
    // A tolerance without an upper half is a subscript, hung under the baseline.
    let subscript = stacking.stacking_type == StackingType::Limit && !has(&stacking.numerator);
    let lower_y = if subscript { -raise / 2.0 } else { 0.0 };
    let mut parts = Vec::new();
    if has(&stacking.denominator) {
        parts.push((stacking.denominator.clone(), lower_x, lower_y, lower_width));
    }
    if has(&stacking.numerator) {
        parts.push((stacking.numerator.clone(), upper_x, raise, upper_width));
    }
    let rule = match stacking.stacking_type {
        StackingType::Horizontal => {
            let y = lower_top + gap / 2.0;
            Some(([0.0, y], [width, y]))
        }
        StackingType::Diagonal => Some((
            [upper_width + height * 0.1, 0.0],
            [upper_width + height * 0.4, raise + upper_top],
        )),
        StackingType::Limit | StackingType::Decimal => None,
    };
    let top = if has(&stacking.numerator) {
        raise + upper_top
    } else {
        lower_y + lower_top
    };
    let bottom = (lower_y + lower.bottom.min(0.0)).min(0.0);
    Atom {
        kind: Kind::Stack(Stack { parts, rule }),
        face: face_index,
        text: String::new(),
        advances: Vec::new(),
        width,
        top,
        bottom,
        breakable: false,
        x: 0.0,
        lift: 0.0,
    }
}

/// The next tab stop after `x`: a set one, else the next of the default grid
/// from the left margin.
fn next_tab(x: f64, paragraph: &Paragraph, base_height: f64) -> TabStop {
    if let Some(stop) = paragraph
        .stops
        .iter()
        .find(|stop| stop.position() > x + 1e-9)
    {
        return *stop;
    }
    if x < paragraph.left - 1e-9 {
        return TabStop::Left(paragraph.left);
    }
    let step = TAB_GRID * base_height;
    let count = ((x - paragraph.left) / step + 1e-9).floor() + 1.0;
    TabStop::Left(paragraph.left + count * step)
}

/// Sets the atoms of a paragraph on lines: each with its atoms placed along
/// it, the margin it starts at and whether the width broke it. A line breaks
/// before the word that would pass `width` less the right margin (never with
/// a width of 0), and a word longer than a line stays whole.
fn break_lines(
    atoms: Vec<Atom>,
    paragraph: &Paragraph,
    width: f64,
    base_height: f64,
) -> Vec<(Vec<Atom>, f64, bool)> {
    let limit = if width > 0.0 {
        (width - paragraph.right).max(0.0)
    } else {
        0.0
    };
    // The text after a centre, right or decimal tab, moved onto its stop
    // once it is whole.
    fn settle(line: &mut [Atom], group: &mut Option<(usize, TabStop)>, x: &mut f64) {
        let Some((from, stop)) = group.take() else {
            return;
        };
        let position = stop.position();
        let atoms = &mut line[from..];
        let end = atoms
            .iter()
            .rev()
            .find(|atom| !matches!(atom.kind, Kind::Space))
            .map_or(position, |atom| atom.x + atom.width);
        let back = match stop {
            TabStop::Left(_) => 0.0,
            TabStop::Center(_) => (end - position) / 2.0,
            TabStop::Right(_) => end - position,
            TabStop::Decimal(_) | TabStop::DecimalWithCharacter { .. } => {
                let mark = match stop {
                    TabStop::DecimalWithCharacter { character, .. } => character,
                    _ => '.',
                };
                atoms
                    .iter()
                    .find_map(|atom| {
                        let at = atom.text.chars().position(|ch| ch == mark)?;
                        Some(atom.x + atom.advances.iter().take(at).sum::<f64>() - position)
                    })
                    .unwrap_or(end - position)
            }
        };
        shift(atoms, -back);
        *x -= back;
    }

    let mut lines = Vec::new();
    let mut start = paragraph.left + paragraph.first;
    let mut line: Vec<Atom> = Vec::new();
    let mut x = start;
    let mut ink = false;
    let mut group: Option<(usize, TabStop)> = None;
    let mut atoms = atoms.into_iter().peekable();
    while let Some(mut atom) = atoms.next() {
        match atom.kind {
            Kind::Tab => {
                settle(&mut line, &mut group, &mut x);
                let stop = next_tab(x, paragraph, base_height);
                atom.x = x;
                atom.width = (stop.position() - x).max(0.0);
                x = stop.position();
                line.push(atom);
                if !matches!(stop, TabStop::Left(_)) {
                    group = Some((line.len(), stop));
                }
            }
            Kind::Space => {
                atom.x = x;
                x += atom.width;
                line.push(atom);
            }
            Kind::Text | Kind::Stack(_) => {
                // The word: this atom and what follows it without a break.
                let mut word = vec![atom];
                while let Some(next) = atoms.next_if(|next| {
                    matches!(next.kind, Kind::Text | Kind::Stack(_)) && !next.breakable
                }) {
                    word.push(next);
                }
                let word_width: f64 = word.iter().map(|atom| atom.width).sum();
                if limit > 0.0 && ink && word[0].breakable && x + word_width > limit + 1e-9 {
                    settle(&mut line, &mut group, &mut x);
                    lines.push((std::mem::take(&mut line), start, true));
                    start = paragraph.left;
                    x = start;
                }
                for mut atom in word {
                    atom.x = x;
                    x += atom.width;
                    line.push(atom);
                }
                ink = true;
            }
        }
    }
    settle(&mut line, &mut group, &mut x);
    lines.push((line, start, false));
    lines
}

/// Character height, highest and lowest ink of a line, and the lift `\A`
/// gives each atom: bottom, middle or top of the tallest thing on the line.
fn line_metrics(
    atoms: &mut [Atom],
    faces: &[Face],
    empty_cap: f64,
    last_cap: &mut f64,
) -> (f64, f64, f64) {
    let inked = |atom: &&mut Atom| matches!(atom.kind, Kind::Text | Kind::Stack(_));
    let mut cap = 0.0_f64;
    let mut tallest = 0.0_f64;
    for atom in atoms.iter_mut().filter(inked) {
        let height = faces[atom.face].height;
        if matches!(atom.kind, Kind::Text) {
            cap = cap.max(height);
            tallest = tallest.max(height);
        } else {
            tallest = tallest.max(atom.top);
        }
    }
    if cap <= 0.0 {
        cap = if tallest > 0.0 {
            // Only stacks: they stand in the line of their own run.
            atoms
                .iter()
                .map(|atom| faces[atom.face].height)
                .fold(0.0, f64::max)
        } else if atoms.is_empty() {
            empty_cap
        } else {
            *last_cap
        };
    }
    *last_cap = cap;
    let tallest = tallest.max(cap);
    let (mut ascent, mut descent) = (cap, 0.0_f64);
    for atom in atoms.iter_mut().filter(inked) {
        let own = match atom.kind {
            Kind::Stack(_) => atom.top,
            _ => faces[atom.face].height,
        };
        atom.lift = match faces[atom.face].align {
            MTextLineAlignment::Bottom => 0.0,
            MTextLineAlignment::Middle => (tallest - own) / 2.0,
            MTextLineAlignment::Top => tallest - own,
        };
        ascent = ascent.max(atom.lift + atom.top);
        descent = descent.max(-(atom.lift + atom.bottom));
    }
    (cap, ascent, descent)
}

/// Where a line's baseline lies in the room the line takes.
struct Slot {
    /// From the top of the room to the baseline, under another line.
    above: f64,
    /// The same at the top of a column.
    first: f64,
    /// From the baseline to the bottom of the room.
    below: f64,
}

impl Slot {
    /// `factor` and `exact` are the entity's line spacing; a paragraph's own
    /// (`\ps…`) goes before them.
    ///
    /// At least (the default): the top of a line's characters lies
    /// `factor × (4 × its height + the entity's height) / 3` under the top of
    /// the line before, and ink over the characters (an accent, a stack)
    /// pushes its own line down. Exactly: the baselines are
    /// `factor × 5/3 × the entity's height` apart whatever the lines hold.
    fn of(line: &Line, base: f64, factor: f64, exact: bool) -> Self {
        let leading = |factor: f64| factor * (4.0 * line.cap + base) / 3.0 - line.cap;
        match line.spacing {
            MTextLineSpacing::Exact(n) if n > 0.0 => Slot {
                above: n * base,
                first: n * base,
                below: n * base * (PITCH - 1.0),
            },
            MTextLineSpacing::AtLeast(n) if n > 0.0 => {
                let room = (n * base).max(line.cap);
                let above = ((4.0 * room - line.cap) / 3.0).max(line.ascent);
                Slot {
                    above,
                    first: above,
                    below: room * PITCH - (4.0 * room - line.cap) / 3.0,
                }
            }
            MTextLineSpacing::Multiple(n) if n > 0.0 => Slot {
                above: line.ascent,
                first: line.ascent,
                below: leading(n),
            },
            _ if exact => Slot {
                above: base,
                first: line.cap,
                below: factor * base * PITCH - base,
            },
            _ => Slot {
                above: line.ascent,
                first: line.ascent,
                below: leading(factor) + (factor - 1.0) * (line.ascent - line.cap),
            },
        }
    }
}

/// The columns of an MTEXT: one when it has none.
struct Columns {
    /// Width of a column; 0 without a defined width.
    width: f64,
    gutter: f64,
    count: usize,
    /// More columns are added as the text asks for them.
    grows: bool,
    reversed: bool,
    /// Height of each column, of all of them when there is one; empty when
    /// no height is known.
    heights: Vec<f64>,
}

impl Columns {
    fn of(mtext: &MText) -> Self {
        let data = &mtext.column_data;
        if data.column_type == 0 {
            return Self {
                width: mtext.rectangle_width,
                gutter: 0.0,
                count: 1,
                grows: false,
                reversed: false,
                heights: Vec::new(),
            };
        }
        let manual = data.column_type == 2 && !data.auto_height && !data.heights.is_empty();
        let heights = if manual {
            data.heights.clone()
        } else {
            mtext
                .rectangle_height
                .filter(|height| *height > 0.0)
                .into_iter()
                .collect()
        };
        Self {
            width: if data.width > 0.0 {
                data.width
            } else {
                mtext.rectangle_width
            },
            gutter: data.gutter.max(0.0),
            count: if manual {
                heights.len()
            } else {
                data.column_count.max(1) as usize
            },
            grows: data.column_type == 2 && !manual,
            reversed: data.flow_reversed,
            heights,
        }
    }

    /// Gives every line its column and returns how many there are. A column
    /// takes lines down to its height; without a height the lines are dealt
    /// out evenly. `\N` starts the next column.
    fn flow(&self, lines: &mut [Line], slots: &[Slot]) -> usize {
        if self.count <= 1 && !self.grows {
            return 1;
        }
        let limit = |column: usize| {
            self.heights
                .get(column)
                .or(self.heights.last())
                .copied()
                .filter(|height| *height > 0.0)
        };
        let last = |column: usize| !self.grows && column + 1 >= self.count;
        let breaks = lines.iter().filter(|line| line.starts_column).count();
        let even = lines
            .len()
            .saturating_sub(breaks)
            .div_ceil(self.count)
            .max(1);
        let (mut column, mut depth, mut held) = (0_usize, 0.0_f64, 0_usize);
        let mut above: Option<usize> = None;
        for index in 0..lines.len() {
            let step = match above {
                None => lines[index].before + slots[index].first,
                Some(a) => {
                    slots[a].below + lines[a].after + lines[index].before + slots[index].above
                }
            };
            let full = match limit(column) {
                Some(height) => held > 0 && depth + step > height + 1e-9,
                None => breaks == 0 && held >= even,
            };
            if (lines[index].starts_column || full) && !last(column) && index > 0 {
                column += 1;
                depth = lines[index].before + slots[index].first;
                held = 0;
            } else {
                depth += step;
            }
            lines[index].column = column;
            held += 1;
            above = Some(index);
        }
        (column + 1).max(self.count)
    }
}

fn shift(atoms: &mut [Atom], by: f64) {
    for atom in atoms {
        atom.x += by;
    }
}

/// Widens the spaces between the words of a line by `free` in all.
fn spread(atoms: &mut [Atom], free: f64) {
    let last_ink = atoms
        .iter()
        .rposition(|atom| !matches!(atom.kind, Kind::Space | Kind::Tab));
    let first_ink = atoms
        .iter()
        .position(|atom| !matches!(atom.kind, Kind::Space | Kind::Tab));
    let (Some(first), Some(last)) = (first_ink, last_ink) else {
        return;
    };
    let gaps = atoms[first..last]
        .iter()
        .filter(|atom| matches!(atom.kind, Kind::Space))
        .count();
    if gaps == 0 || free <= 1e-9 {
        return;
    }
    let each = free / gaps as f64;
    let mut moved = 0.0;
    for (index, atom) in atoms.iter_mut().enumerate() {
        atom.x += moved;
        if index >= first && index < last && matches!(atom.kind, Kind::Space) {
            atom.width += each;
            moved += each;
        }
    }
}

/// The runs and rules of a line whose baseline starts at `origin`.
fn emit_line(line: &Line, faces: &[Face], origin: [f64; 2], out: &mut Layout) {
    let last_ink = line
        .atoms
        .iter()
        .rposition(|atom| !matches!(atom.kind, Kind::Space | Kind::Tab));
    let Some(last_ink) = last_ink else {
        return;
    };
    // Spaces the width broke the line at draw nothing, not even a line.
    let drawn = if line.wrapped {
        &line.atoms[..=last_ink]
    } else {
        &line.atoms[..]
    };
    let run_of = |face: &Face, text: &str, x: f64, y: f64, width: f64| Run {
        text: text.to_string(),
        x,
        y,
        height: face.height,
        width_factor: face.width_factor,
        oblique: face.oblique,
        width,
        font: face.font.clone(),
        color: face.color,
        down: false,
    };
    // Open run: face, lift, start, end, text.
    let mut open: Option<(usize, f64, f64, f64, String)> = None;
    let close = |open: &mut Option<(usize, f64, f64, f64, String)>, out: &mut Layout| {
        if let Some((face, lift, start, end, text)) = open.take() {
            if !text.trim().is_empty() {
                out.runs.push(run_of(
                    &faces[face],
                    text.trim_end(),
                    origin[0] + start,
                    origin[1] + lift,
                    end - start,
                ));
            }
        }
    };
    for atom in &line.atoms[..=last_ink] {
        let face = &faces[atom.face];
        match &atom.kind {
            Kind::Tab => close(&mut open, out),
            Kind::Stack(stack) => {
                close(&mut open, out);
                let (x, y) = (origin[0] + atom.x, origin[1] + atom.lift);
                for (text, dx, dy, width) in &stack.parts {
                    out.runs.push(run_of(face, text, x + dx, y + dy, *width));
                }
                if let Some((from, to)) = stack.rule {
                    out.rules.push(Rule {
                        from: [x + from[0], y + from[1]],
                        to: [x + to[0], y + to[1]],
                        color: face.color,
                    });
                }
            }
            // Tracked characters stand on their own: a run has one pitch.
            Kind::Text | Kind::Space if (face.tracking - 1.0).abs() > 1e-9 => {
                close(&mut open, out);
                let mut x = origin[0] + atom.x;
                for (ch, advance) in atom.text.chars().zip(&atom.advances) {
                    if !ch.is_whitespace() {
                        let mut text = String::new();
                        text.push(ch);
                        out.runs
                            .push(run_of(face, &text, x, origin[1] + atom.lift, *advance));
                    }
                    x += advance;
                }
            }
            Kind::Text | Kind::Space => {
                // A space widened to justify the line is not the font's:
                // the word after it starts a run of its own.
                if (atom.width - atom.advances.iter().sum::<f64>()).abs() > 1e-9 {
                    close(&mut open, out);
                    continue;
                }
                let joins = open.as_ref().is_some_and(|(face, lift, _, end, _)| {
                    *face == atom.face
                        && (lift - atom.lift).abs() < 1e-9
                        && (end - atom.x).abs() < 1e-9
                });
                if !joins {
                    close(&mut open, out);
                }
                match &mut open {
                    Some((_, _, _, end, text)) => {
                        text.push_str(&atom.text);
                        *end = atom.x + atom.width;
                    }
                    None => {
                        open = Some((
                            atom.face,
                            atom.lift,
                            atom.x,
                            atom.x + atom.width,
                            atom.text.clone(),
                        ));
                    }
                }
            }
        }
    }
    close(&mut open, out);

    // Underlines, overlines and strike-throughs run on from atom to atom,
    // spaces and tabs between words included, while face and height hold.
    for (wanted, level) in [
        (0_usize, UNDERLINE_Y),
        (1_usize, OVERLINE_Y),
        (2_usize, STRIKE_Y),
    ] {
        // Start, end, height of the line and colour.
        let mut rule: Option<(f64, f64, f64, Option<Color>)> = None;
        let finish = |rule: &mut Option<(f64, f64, f64, Option<Color>)>, out: &mut Layout| {
            if let Some((start, end, y, color)) = rule.take() {
                if end - start > 1e-12 {
                    out.rules.push(Rule {
                        from: [origin[0] + start, origin[1] + y],
                        to: [origin[0] + end, origin[1] + y],
                        color,
                    });
                }
            }
        };
        for atom in drawn {
            let face = &faces[atom.face];
            let on = match wanted {
                0 => face.underline,
                1 => face.overline,
                _ => face.strike,
            };
            if !on {
                finish(&mut rule, out);
                continue;
            }
            let y = atom.lift + level * face.height;
            let end = atom.x + atom.width;
            match &mut rule {
                Some((_, last, at, color))
                    if (*at - y).abs() < 1e-9
                        && *color == face.color
                        && (*last - atom.x).abs() < 1e-9 =>
                {
                    *last = end;
                }
                _ => {
                    finish(&mut rule, out);
                    rule = Some((atom.x, end, y, face.color));
                }
            }
        }
        finish(&mut rule, out);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::Vector3;

    /// Every character is one text height wide and one high; `g` hangs a
    /// quarter under the baseline and `Á` rises a quarter over the capitals.
    struct Square;

    impl Measure for Square {
        fn drops(&mut self, _font: Option<&MTextFont>, text: &str) -> Vec<f64> {
            text.chars().map(|_| 1.5).collect()
        }

        fn extent(&mut self, _font: Option<&MTextFont>, text: &str) -> Extent {
            let inked = text.chars().any(|ch| !ch.is_whitespace());
            Extent {
                advances: text.chars().map(|_| 1.0).collect(),
                top: match (inked, text.contains('Á')) {
                    (false, _) => 0.0,
                    (true, false) => 1.0,
                    (true, true) => 1.25,
                },
                bottom: if text.contains('g') { -0.25 } else { 0.0 },
            }
        }
    }

    fn mtext(value: &str, width: f64) -> MText {
        let mut mtext = MText::with_value(value, Vector3::ZERO).with_height(1.0);
        mtext.rectangle_width = width;
        mtext
    }

    fn laid(mtext: &MText) -> Layout {
        let style = StyleDefaults {
            width_factor: 1.0,
            oblique: 0.0,
            down: false,
        };
        layout(mtext, style, &mut Square)
    }

    /// Text, x and y of each run, rounded to thousandths.
    fn runs(layout: &Layout) -> Vec<(String, f64, f64)> {
        let round = |v: f64| (v * 1000.0).round() / 1000.0;
        layout
            .runs
            .iter()
            .map(|run| (run.text.clone(), round(run.x), round(run.y)))
            .collect()
    }

    fn lines_of(value: &str, width: f64) -> Vec<String> {
        laid(&mtext(value, width))
            .runs
            .into_iter()
            .map(|run| run.text)
            .collect()
    }

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-9
    }

    #[test]
    fn text_running_down_stands_in_columns_under_the_attachment_point() {
        use AttachmentPoint as At;
        // Two columns of two and one character: each character drops 1.5,
        // the columns are 5/3 apart and one wide.
        let down = StyleDefaults {
            width_factor: 1.0,
            oblique: 0.0,
            down: true,
        };
        for (attachment, left, top) in [
            (At::TopLeft, 0.0, 0.0),
            (At::MiddleCenter, -(1.0 + 5.0 / 3.0) / 2.0, 1.5),
            (At::BottomRight, -(1.0 + 5.0 / 3.0), 3.0),
        ] {
            let mut mtext = mtext(r"AB\P{\C1;C}", 0.0);
            mtext.attachment_point = attachment;
            let layout = layout(&mtext, down, &mut Square);
            let at: Vec<(&str, f64, f64, f64)> = layout
                .runs
                .iter()
                .map(|run| (run.text.as_str(), run.x, run.y, run.width))
                .collect();
            assert_eq!(at.len(), 2, "{attachment:?}");
            assert!(layout.runs.iter().all(|run| run.down));
            assert_eq!(at[0].0, "AB");
            assert!(close(at[0].1, left + 0.5) && close(at[0].2, top) && close(at[0].3, 3.0));
            assert_eq!(at[1].0, "C");
            assert!(close(at[1].1, left + 0.5 + 5.0 / 3.0) && close(at[1].2, top));
            let [l, b, r, t] = layout.bounds;
            assert!(close(l, left) && close(r, left + 1.0 + 5.0 / 3.0), "{attachment:?}");
            assert!(close(t, top) && close(b, top - 3.0), "{attachment:?}");
        }
        assert!(layout(&mtext("", 0.0), down, &mut Square).runs.is_empty());
    }

    #[test]
    fn every_attachment_places_plain_and_formatted_text() {
        use AttachmentPoint as At;
        const PITCH: f64 = 5.0 / 3.0;
        // Two lines, two characters wide: the first and last baseline and
        // the left end of both, by attachment.
        let cases = [
            (At::TopLeft, 0.0, -1.0),
            (At::TopCenter, -1.0, -1.0),
            (At::TopRight, -2.0, -1.0),
            (At::MiddleLeft, 0.0, (1.0 + PITCH) / 2.0 - 1.0),
            (At::MiddleCenter, -1.0, (1.0 + PITCH) / 2.0 - 1.0),
            (At::MiddleRight, -2.0, (1.0 + PITCH) / 2.0 - 1.0),
            (At::BottomLeft, 0.0, PITCH),
            (At::BottomCenter, -1.0, PITCH),
            (At::BottomRight, -2.0, PITCH),
        ];
        for value in [r"AB\PCD", r"{\C1;AB}\P{\LCD}"] {
            for (attachment, x, first) in cases {
                let mut mtext = mtext(value, 0.0);
                mtext.attachment_point = attachment;
                let layout = laid(&mtext);
                let at = runs(&layout);
                assert_eq!(at.len(), 2, "{value} {attachment:?}");
                for (run, y) in at.iter().zip([first, first - PITCH]) {
                    assert!(
                        close(run.1, x) && (run.2 - y).abs() < 2e-3,
                        "{value} {attachment:?}: {run:?}, not at ({x}, {y})"
                    );
                }
                let [left, bottom, right, top] = layout.bounds;
                assert!(
                    close(left, x) && close(right, x + 2.0),
                    "{:?}",
                    layout.bounds
                );
                assert!(close(top - first, 1.0), "{value} {attachment:?}");
                assert!(close(bottom, first - PITCH), "{value} {attachment:?}");
            }
        }
    }

    #[test]
    fn lines_are_aligned_inside_the_defined_width() {
        use AttachmentPoint as At;
        for (attachment, x) in [
            (At::TopLeft, 0.0),
            (At::TopCenter, -1.0),
            (At::TopRight, -2.0),
        ] {
            let mut mtext = mtext("AB", 10.0);
            mtext.attachment_point = attachment;
            let layout = laid(&mtext);
            assert!(
                close(layout.runs[0].x, x),
                "{attachment:?}: {:?}",
                layout.runs
            );
        }
        // The box of a centred MTEXT lies about its point, a right one left of it.
        let mut centred = mtext("AB", 10.0);
        centred.attachment_point = At::MiddleCenter;
        assert_eq!(laid(&centred).bounds[0], -5.0);
        assert_eq!(laid(&centred).bounds[2], 5.0);
    }

    #[test]
    fn a_line_breaks_at_the_space_before_the_word_that_does_not_fit() {
        assert_eq!(lines_of("AA BBB CC D", 5.5), ["AA", "BBB", "CC D"]);
        // The space the line broke at takes no room on either line.
        assert_eq!(lines_of("AAA BBB", 3.0), ["AAA", "BBB"]);
    }

    #[test]
    fn a_word_longer_than_the_width_stays_whole() {
        assert_eq!(lines_of("AAAAAAAA B", 3.0), ["AAAAAAAA", "B"]);
    }

    #[test]
    fn a_width_of_zero_never_wraps() {
        assert_eq!(lines_of("AA BBB CC D", 0.0), ["AA BBB CC D"]);
    }

    #[test]
    fn a_no_break_space_keeps_its_words_together() {
        assert_eq!(lines_of(r"AA\~BB CC", 4.5), ["AA BB", "CC"]);
    }

    #[test]
    fn a_word_may_break_after_a_hyphen() {
        assert_eq!(lines_of("AAA-BBB", 5.0), ["AAA-", "BBB"]);
        // A sign is not a hyphen.
        assert_eq!(lines_of("AAA -5", 5.0), ["AAA", "-5"]);
    }

    #[test]
    fn width_height_and_tracking_of_a_run_count_in_the_wrap() {
        // BB is 2 wide, 4 with each of the codes: 7 with the rest, over 6.
        for code in [r"\W2;", r"\H2x;", r"\T2;"] {
            let lines = laid(&mtext(&format!("AA {{{code}BB}}"), 6.0));
            let first = lines.runs[0].y;
            assert!(
                lines.runs.iter().any(|run| run.y < first - 1.0),
                "{code}: {:?}",
                runs(&lines)
            );
        }
        assert_eq!(lines_of("AA BB", 6.0), ["AA BB"]);
    }

    #[test]
    fn tracked_characters_stand_at_their_own_pitch() {
        let layout = laid(&mtext(r"\T2;AB", 0.0));
        assert_eq!(
            runs(&layout),
            [("A".to_string(), 0.0, -1.0), ("B".to_string(), 2.0, -1.0)]
        );
    }

    #[test]
    fn paragraphs_and_column_breaks_start_new_lines() {
        assert_eq!(lines_of("A\\PB\nC", 0.0), ["A", "B", "C"]);
        assert_eq!(lines_of(r"A\NB", 0.0), ["A", "B"]);
    }

    #[test]
    fn underline_overline_and_strike_run_across_the_spaces_of_their_run() {
        for (code, level) in [(r"\L", UNDERLINE_Y), (r"\O", OVERLINE_Y), (r"\K", STRIKE_Y)] {
            let off = code.to_lowercase();
            let layout = laid(&mtext(&format!("{code}AB CD{off} EF"), 0.0));
            assert_eq!(layout.rules.len(), 1, "{code}");
            let rule = &layout.rules[0];
            assert!(
                close(rule.from[0], 0.0) && close(rule.to[0], 5.0),
                "{rule:?}"
            );
            assert!(close(rule.from[1], -1.0 + level) && close(rule.to[1], -1.0 + level));
        }
    }

    #[test]
    fn a_rule_takes_the_colour_of_its_run() {
        let layout = laid(&mtext(r"{\C1;\LAB}", 0.0));
        assert_eq!(layout.rules[0].color, Some(Color::from_index(1)));
        assert_eq!(layout.runs[0].color, Some(Color::from_index(1)));
    }

    #[test]
    fn a_fraction_stacks_its_halves_about_a_bar() {
        let layout = laid(&mtext(r"\S12/3;", 0.0));
        // The stack is the tallest thing on the line: 7/3 over the baseline.
        let base: f64 = -7.0 / 3.0;
        let at = runs(&layout);
        assert!(at.contains(&("3".to_string(), 0.5, (base * 1000.0).round() / 1000.0)));
        assert!(at.contains(&("12".to_string(), 0.0, -1.0)), "{at:?}");
        let bar = &layout.rules[0];
        assert!(close(bar.from[0], 0.0) && close(bar.to[0], 2.0), "{bar:?}");
        assert!(close(bar.from[1], base + 7.0 / 6.0) && close(bar.to[1], bar.from[1]));
    }

    #[test]
    fn a_tolerance_stack_has_no_bar_and_starts_both_halves_left() {
        let layout = laid(&mtext(r"\S+12^-3;", 0.0));
        assert!(layout.rules.is_empty());
        assert!(
            layout.runs.iter().all(|run| close(run.x, 0.0)),
            "{:?}",
            runs(&layout)
        );
        assert_eq!(layout.runs.len(), 2);
    }

    #[test]
    fn a_diagonal_stack_puts_the_lower_half_after_the_upper() {
        let layout = laid(&mtext(r"\S1#2;", 0.0));
        let upper = layout.runs.iter().find(|run| run.text == "1").unwrap();
        let lower = layout.runs.iter().find(|run| run.text == "2").unwrap();
        assert!(lower.x >= upper.x + 1.0 && close(upper.y - lower.y, 1.0));
        let slash = &layout.rules[0];
        assert!(
            slash.to[0] > slash.from[0] && slash.to[1] > slash.from[1],
            "{slash:?}"
        );
    }

    #[test]
    fn a_stack_is_as_high_as_its_run() {
        let layout = laid(&mtext(r"A{\H0.7x;\S1/2;}", 0.0));
        let half = layout.runs.iter().find(|run| run.text == "1").unwrap();
        assert!(close(half.height, 0.7), "{half:?}");
    }

    #[test]
    fn line_alignment_moves_the_text_beside_a_stack() {
        // The stack (7/3 high) stays on the baseline; the text is centred on it.
        let layout = laid(&mtext(r"\A1;A\S1/2;", 0.0));
        let text = layout.runs.iter().find(|run| run.text == "A").unwrap();
        let lower = layout.runs.iter().find(|run| run.text == "2").unwrap();
        assert!(
            close(text.y - lower.y, (7.0 / 3.0 - 1.0) / 2.0),
            "{:?}",
            runs(&layout)
        );
    }

    #[test]
    fn paragraph_alignment_goes_before_the_attachment() {
        for (code, x) in [("qc", 4.0), ("qr", 8.0), ("ql", 0.0)] {
            let layout = laid(&mtext(&format!(r"\p{code};AB"), 10.0));
            assert!(close(layout.runs[0].x, x), "{code}: {:?}", runs(&layout));
        }
    }

    #[test]
    fn a_justified_line_reaches_both_margins_but_the_last() {
        let layout = laid(&mtext(r"\pqj;AA BB CC DD", 7.0));
        // "AA BB" (5 wide) is spread to 7, "CC DD" ends the paragraph.
        assert_eq!(
            runs(&layout)[..2],
            [("AA".to_string(), 0.0, -1.0), ("BB".to_string(), 5.0, -1.0)]
        );
        assert_eq!(layout.runs[2].text, "CC DD");
    }

    #[test]
    fn indents_and_margins_shape_the_paragraph() {
        // First line at left + indent, the next at the left margin, both
        // short of the right one.
        let layout = laid(&mtext(r"\pi2,l1,r1;AA BB", 6.0));
        assert_eq!(
            runs(&layout),
            [
                ("AA".to_string(), 3.0, -1.0),
                ("BB".to_string(), 1.0, -1.0 - 5.0 / 3.0),
            ]
            .map(|(text, x, y): (String, f64, f64)| (
                text,
                x,
                (y * 1000.0).round() / 1000.0
            ))
        );
    }

    #[test]
    fn tabs_move_to_their_stops() {
        let x_of = |value: &str, text: &str| {
            let layout = laid(&mtext(value, 0.0));
            layout.runs.iter().find(|run| run.text == text).unwrap().x
        };
        assert!(close(x_of("\\pt5;A\tBB", "BB"), 5.0));
        assert!(close(x_of(r"\pt5;A^IBB", "BB"), 5.0));
        assert!(close(x_of("\\ptc5;A\tBB", "BB"), 4.0));
        assert!(close(x_of("\\ptr5;A\tBB", "BB"), 3.0));
        assert!(close(x_of("\\ptD5;A\t1.25", "1.25"), 4.0));
        // Without stops: every four text heights.
        assert!(close(x_of("A\tBB", "BB"), 4.0));
        // A hanging list: the text after the number stands at the left margin.
        assert!(close(x_of("\\pi-3,l3,t3;1.\tBB", "BB"), 3.0));
    }

    #[test]
    fn at_least_spacing_grows_for_a_taller_line_and_exact_does_not() {
        let value = r"A\P{\H2x;B}\PC";
        let ys = |style: LineSpacingStyle, factor: f64| -> Vec<f64> {
            let mut mtext = mtext(value, 0.0);
            mtext.line_spacing_style = style;
            mtext.line_spacing_factor = factor;
            laid(&mtext).runs.iter().map(|run| run.y).collect()
        };
        // Top to top: (4 × the line's height + the text height) / 3.
        let grown = ys(LineSpacingStyle::AtLeast, 1.0);
        let expected = [-1.0, -5.0 / 3.0 - 2.0, -5.0 / 3.0 - 3.0 - 1.0];
        assert!(
            grown.iter().zip(expected).all(|(a, b)| close(*a, b)),
            "{grown:?}"
        );
        let fixed = ys(LineSpacingStyle::Exactly, 1.0);
        let expected = [-1.0, -1.0 - 5.0 / 3.0, -1.0 - 10.0 / 3.0];
        assert!(
            fixed.iter().zip(expected).all(|(a, b)| close(*a, b)),
            "{fixed:?}"
        );
        let double = ys(LineSpacingStyle::Exactly, 2.0);
        assert!(close(double[0] - double[1], 10.0 / 3.0), "{double:?}");
    }

    #[test]
    fn paragraph_line_spacing_and_space_around_a_paragraph() {
        let ys = |value: &str| -> Vec<f64> {
            laid(&mtext(value, 0.0))
                .runs
                .iter()
                .map(|run| run.y)
                .collect()
        };
        // Exactly twice: baselines 10/3 apart, the first two heights down.
        let exact = ys(r"\pse2;A\PB");
        assert!(
            close(exact[0], -2.0) && close(exact[0] - exact[1], 10.0 / 3.0),
            "{exact:?}"
        );
        let multiple = ys(r"\psm2;A\PB");
        assert!(close(multiple[0] - multiple[1], 10.0 / 3.0), "{multiple:?}");
        // One height before each paragraph, half a height after.
        let spaced = ys(r"\pb1,a0.5;A\PB");
        assert!(close(spaced[0], -2.0), "{spaced:?}");
        assert!(close(spaced[0] - spaced[1], 5.0 / 3.0 + 1.5), "{spaced:?}");
    }

    #[test]
    fn ink_over_the_capitals_lowers_its_line_and_a_descender_ends_the_box() {
        let accent = laid(&mtext("Á", 0.0));
        assert!(close(accent.runs[0].y, -1.25), "{:?}", runs(&accent));
        let mut hanging = mtext(r"Ag", 0.0);
        hanging.attachment_point = AttachmentPoint::BottomLeft;
        let layout = laid(&hanging);
        assert!(close(layout.runs[0].y, 0.25), "{:?}", runs(&layout));
        assert!(close(layout.bounds[1], 0.0) && close(layout.bounds[3], 1.25));
    }

    #[test]
    fn static_columns_stand_a_width_and_a_gutter_apart() {
        let mut mtext = mtext(r"A\PB\PC\PD", 10.0);
        mtext.column_data.column_type = 1;
        mtext.column_data.column_count = 2;
        mtext.column_data.width = 10.0;
        mtext.column_data.gutter = 2.0;
        let flow = |mtext: &MText| -> Vec<(String, f64, f64)> { runs(&laid(mtext)) };
        // No height: the lines are dealt out evenly.
        let even = flow(&mtext);
        assert_eq!(even[2], ("C".to_string(), 12.0, -1.0), "{even:?}");
        assert_eq!(even[3].1, 12.0);
        // A height of 3 holds one line (the second baseline is 2.67 down,
        // the third 4.33).
        mtext.rectangle_height = Some(3.0);
        let by_height = flow(&mtext);
        assert_eq!(
            by_height.iter().map(|run| run.1).collect::<Vec<_>>(),
            [0.0, 0.0, 12.0, 12.0]
        );
        mtext.column_data.flow_reversed = true;
        let reversed = flow(&mtext);
        assert_eq!(reversed[0].1, 12.0);
        assert_eq!(reversed[2].1, 0.0);
        assert_eq!(laid(&mtext).bounds[2], 22.0);
    }

    #[test]
    fn a_column_break_starts_the_next_column() {
        let mut mtext = mtext(r"A\NB", 10.0);
        mtext.column_data.column_type = 2;
        mtext.column_data.column_count = 2;
        mtext.column_data.auto_height = true;
        mtext.column_data.width = 10.0;
        mtext.column_data.gutter = 1.0;
        assert_eq!(
            runs(&laid(&mtext)),
            [("A".to_string(), 0.0, -1.0), ("B".to_string(), 11.0, -1.0)]
        );
    }

    #[test]
    fn dynamic_columns_take_their_own_heights() {
        let mut mtext = mtext(r"A\PB\PC\PD", 10.0);
        mtext.column_data.column_type = 2;
        mtext.column_data.width = 10.0;
        mtext.column_data.heights = vec![1.5, 3.0];
        let xs: Vec<f64> = laid(&mtext).runs.iter().map(|run| run.x).collect();
        assert_eq!(xs, [0.0, 10.0, 10.0, 10.0]);
    }

    #[test]
    fn an_empty_mtext_has_no_layout() {
        assert_eq!(laid(&mtext("", 10.0)), Layout::default());
        assert!(laid(&mtext(r"\P ", 10.0)).runs.is_empty());
    }
}
