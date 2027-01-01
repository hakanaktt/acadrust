//! TOLERANCE: the feature control frame.
//!
//! The text of the entity lists the frame's lines (`^J` or a line feed
//! between them) and each line's boxes (`%%v` between them); `{\Fgdt;x}`
//! switches to the GDT font, whose lowercase letters are the symbols. The
//! dimension style gives the text height (DIMTXT), the space between the
//! text and the frame (DIMGAP), the scale (DIMSCALE), the colours (DIMCLRD
//! for the frame, DIMCLRT for the text) and the text style (DIMTXSTY).
//! A box is as wide as what it holds plus the gap on either side; the lines
//! stack downwards from the first, whose left end is centred on the
//! insertion point. Two lines with the same geometric characteristic share
//! its box.

use super::*;
use crate::entities::Tolerance;
use crate::types::LineWeight;

/// One piece of a box: text in the dimension text style, or a symbol of the
/// GDT font.
#[derive(Debug, Clone, PartialEq)]
enum Run {
    Text(String),
    Symbol(char),
}

/// The lines of a frame, each a list of boxes, each a list of runs. Empty
/// boxes and empty lines are left out, as AutoCAD leaves them out.
fn parse_frame(text: &str) -> Vec<Vec<Vec<Run>>> {
    text.replace("^J", "\n")
        .replace("^j", "\n")
        .lines()
        .map(|line| {
            line.replace("%%V", "%%v")
                .split("%%v")
                .map(parse_box)
                .filter(|runs| !runs.is_empty())
                .collect::<Vec<_>>()
        })
        .filter(|boxes| !boxes.is_empty())
        .collect()
}

fn parse_box(field: &str) -> Vec<Run> {
    let mut runs: Vec<Run> = Vec::new();
    // Whether the GDT font is selected, and what was selected outside each
    // open brace.
    let mut symbols = false;
    let mut outer = Vec::new();
    let mut rest = field;
    loop {
        let switch = rest
            .strip_prefix("\\F")
            .or_else(|| rest.strip_prefix("\\f"));
        if let Some((font, after)) = switch.and_then(|after| after.split_once(';')) {
            let name = font.split('|').next().unwrap_or(font).trim();
            symbols = name.eq_ignore_ascii_case("gdt") || name.eq_ignore_ascii_case("gdt.shx");
            rest = after;
            continue;
        }
        let mut chars = rest.chars();
        let Some(ch) = chars.next() else {
            break;
        };
        rest = chars.as_str();
        match ch {
            '{' => outer.push(symbols),
            '}' => symbols = outer.pop().unwrap_or(false),
            _ if symbols && ch.is_ascii_lowercase() => runs.push(Run::Symbol(ch)),
            _ => match runs.last_mut() {
                Some(Run::Text(text)) => text.push(ch),
                _ => runs.push(Run::Text(ch.to_string())),
            },
        }
    }
    for run in &mut runs {
        if let Run::Text(text) = run {
            *text = crate::entities::mtext_format::decode_single_line(text).text;
        }
    }
    runs.retain(|run| !matches!(run, Run::Text(text) if text.trim().is_empty()));
    runs
}

/// A run with its strokes or text and the width it takes.
enum Placed {
    Text(String, f64),
    Symbol(Vec<Vec<Vector2>>, f64),
}

impl Placed {
    fn width(&self) -> f64 {
        match self {
            Placed::Text(_, width) | Placed::Symbol(_, width) => *width,
        }
    }
}

impl Compiler<'_> {
    /// `gdt.shx` from the caller's fonts, read once.
    fn gdt_font(&mut self) -> Option<&crate::render::shx::ShapeFont> {
        if self.gdt_font.is_none() {
            let font = self
                .library
                .locate("gdt.shx")
                .and_then(|found| self.library.shx(&found.name))
                .map(crate::render::shx::ShapeFont::by_number);
            self.gdt_font = Some(font);
        }
        self.gdt_font.as_ref()?.as_ref()
    }

    /// The strokes of GDT symbol `letter` and its advance, in text heights:
    /// from `gdt.shx` when the caller supplied it, else the built-in symbol.
    fn gdt_symbol(&mut self, letter: char) -> Option<(Vec<Vec<Vector2>>, f64)> {
        if let Some(font) = self.gdt_font() {
            if font.contains_number(letter as u16) {
                let above = font.above();
                let (chains, advance) = font.glyph_for_char(letter);
                let chains = chains
                    .into_iter()
                    .map(|chain| chain.into_iter().map(|p| p * (1.0 / above)).collect())
                    .collect();
                return Some((chains, advance / above));
            }
        }
        gdt::symbol(letter)
    }

    /// The frame, symbols and text of a feature control frame.
    pub(super) fn tolerance_parts(&mut self, tolerance: &Tolerance) -> Vec<EntityType> {
        let rows = parse_frame(&tolerance.text);
        if rows.is_empty() {
            return Vec::new();
        }
        let style = self.dimension_style(
            &tolerance.dimension_style_name,
            tolerance.dimension_style_handle,
            &tolerance.common.extended_data,
        );
        let style = style.as_ref();
        let (text_style, fixed_height) = self.dimension_text_style(style);
        let scale = style.map_or(1.0, ex::dimension_scale);
        // Without a style the sizes an R13 or R14 record stores with the
        // entity stand in, and without those DIMTXT and DIMGAP of the
        // standard style.
        let positive = |value: f64| value.is_finite() && value > 1e-12;
        let stored = Some(tolerance.text_height).filter(|height| positive(*height));
        let height = fixed_height.unwrap_or_else(|| {
            style
                .map(|style| style.dimtxt.abs() * scale)
                .filter(|height| positive(*height))
                .or(stored)
                .unwrap_or(0.18)
        });
        let gap = match (style, stored) {
            (Some(style), _) => (style.dimgap * scale).abs(),
            (None, Some(_)) if tolerance.dimension_gap.is_finite() => {
                tolerance.dimension_gap.abs()
            }
            (None, _) => 0.09,
        };
        let frame_color = style.map_or(Color::ByBlock, |s| {
            style_color(s.dimclrd, s.dimclrd_true_color)
        });
        let text_color = style.map_or(Color::ByBlock, |s| {
            style_color(s.dimclrt, s.dimclrt_true_color)
        });
        let mut frame_common = colored(&tolerance.common, frame_color);
        if let Some(weight) = style
            .map(|style| LineWeight::from_value(style.dimlwd))
            .filter(|weight| *weight != LineWeight::ByBlock)
        {
            frame_common.line_weight = weight;
        }
        let text_common = colored(&tolerance.common, text_color);

        let normal = unit_normal(tolerance.normal);
        let along = if tolerance.direction.length_squared() > 1e-20 {
            tolerance.direction.normalize()
        } else {
            Matrix3::arbitrary_axis(normal) * Vector3::UNIT_X
        };
        let across = normal.cross(&along).normalize();
        let origin = tolerance.insertion_point;
        let at = |x: f64, y: f64| origin + along * x + across * y;
        let turned = to_ocs(normal, along);
        let rotation = turned.y.atan2(turned.x);

        // Each line's boxes: what they hold and where they end.
        let mut probe = Text::with_value(String::new(), Vector3::ZERO).with_height(height);
        probe.style.clone_from(&text_style);
        let mut lines: Vec<Vec<(Vec<Placed>, f64)>> = Vec::with_capacity(rows.len());
        for row in &rows {
            let mut end = 0.0;
            let mut boxes = Vec::with_capacity(row.len());
            for runs in row {
                let mut placed = Vec::with_capacity(runs.len());
                for run in runs {
                    let symbol = match run {
                        Run::Symbol(letter) => self.gdt_symbol(*letter).map(|s| (s, *letter)),
                        Run::Text(_) => None,
                    };
                    placed.push(match (symbol, run) {
                        (Some(((chains, advance), _)), _) => {
                            Placed::Symbol(chains, advance * height)
                        }
                        (None, Run::Text(text)) => {
                            probe.value.clone_from(text);
                            Placed::Text(text.clone(), self.drawn_width(&probe))
                        }
                        // A letter with no symbol is a letter.
                        (None, Run::Symbol(letter)) => {
                            probe.value = letter.to_string();
                            Placed::Text(letter.to_string(), self.drawn_width(&probe))
                        }
                    });
                }
                end += placed.iter().map(Placed::width).sum::<f64>() + 2.0 * gap;
                boxes.push((placed, end));
            }
            lines.push(boxes);
        }
        let width_of = |line: &[(Vec<Placed>, f64)]| line.last().map_or(0.0, |last| last.1);
        // Two lines with the same characteristic: one box for it over both.
        let lone_symbol = |row: &[Vec<Run>]| match row.first().map(Vec::as_slice) {
            Some([Run::Symbol(letter)]) => Some(*letter),
            _ => None,
        };
        let shared = rows.len() >= 2
            && lone_symbol(&rows[0]).is_some()
            && lone_symbol(&rows[0]) == lone_symbol(&rows[1]);

        let tall = height + 2.0 * gap;
        let top_of = |row: usize| height / 2.0 + gap - tall * row as f64;
        let mut parts = Vec::new();
        let mut rule = |from: (f64, f64), to: (f64, f64)| {
            parts.push(line_part(at(from.0, from.1), at(to.0, to.1), &frame_common));
        };
        rule((0.0, top_of(0)), (width_of(&lines[0]), top_of(0)));
        for (row, line) in lines.iter().enumerate() {
            let (top, bottom) = (top_of(row), top_of(row + 1));
            // The line under this one: as long as the longer of the two it
            // lies between, and not through a shared box.
            let below = lines.get(row + 1).map_or(0.0, |next| width_of(next));
            let start = if shared && row == 0 { line[0].1 } else { 0.0 };
            rule((start, bottom), (width_of(line).max(below), bottom));
            rule((0.0, top), (0.0, bottom));
            for (_, end) in line {
                rule((*end, top), (*end, bottom));
            }
        }

        for (row, line) in lines.iter().enumerate() {
            let mut baseline = top_of(row + 1) + gap;
            let mut left = 0.0;
            for (index, (placed, end)) in line.iter().enumerate() {
                let mut x = left + gap;
                left = *end;
                if shared && index == 0 {
                    if row == 1 {
                        continue;
                    }
                    baseline -= tall / 2.0;
                }
                for run in placed {
                    match run {
                        Placed::Symbol(chains, _) => {
                            for chain in chains {
                                let mut points = chain
                                    .iter()
                                    .map(|p| at(x + p.x * height, baseline + p.y * height));
                                let Some(mut from) = points.next() else {
                                    continue;
                                };
                                for to in points {
                                    parts.push(line_part(from, to, &text_common));
                                    from = to;
                                }
                            }
                        }
                        Placed::Text(value, _) => {
                            let mut text =
                                Text::with_value(value.clone(), to_ocs(normal, at(x, baseline)))
                                    .with_height(height);
                            text.style.clone_from(&text_style);
                            text.rotation = rotation;
                            text.normal = normal;
                            text.common = ex::inherit_common(&text_common);
                            parts.push(EntityType::Text(Box::new(text)));
                        }
                    }
                    x += run.width();
                }
                if shared && index == 0 {
                    baseline += tall / 2.0;
                }
            }
        }
        parts
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(value: &str) -> Run {
        Run::Text(value.to_string())
    }

    #[test]
    fn frame_text_splits_into_lines_boxes_and_runs() {
        let rows = parse_frame("{\\Fgdt;j}%%v{\\Fgdt;n}0.05{\\Fgdt;m}%%vA%%v%%v^J{\\Fgdt;p}");
        assert_eq!(
            rows,
            vec![
                vec![
                    vec![Run::Symbol('j')],
                    vec![Run::Symbol('n'), text("0.05"), Run::Symbol('m')],
                    vec![text("A")],
                ],
                vec![vec![Run::Symbol('p')]],
            ]
        );
    }

    #[test]
    fn a_line_feed_separates_lines_and_empty_ones_are_dropped() {
        let rows = parse_frame("%%v%%v\n.5\n5");
        assert_eq!(rows, vec![vec![vec![text(".5")]], vec![vec![text("5")]]]);
        assert!(parse_frame("%%v%%v%%v").is_empty());
    }

    /// What the strokes of a symbol look like: how many chains, how many of
    /// them closed, and how many straight ones lie level, upright or slanted.
    #[derive(Debug, PartialEq)]
    struct Look {
        chains: usize,
        closed: usize,
        level: usize,
        upright: usize,
        slanted: usize,
    }

    fn look(letter: char) -> Look {
        let (chains, _) = gdt::symbol(letter).expect("a symbol");
        let mut look = Look {
            chains: chains.len(),
            closed: 0,
            level: 0,
            upright: 0,
            slanted: 0,
        };
        for chain in &chains {
            let (first, last) = (chain[0], chain[chain.len() - 1]);
            if chain.len() > 2 && (first - last).length() < 1e-9 {
                look.closed += 1;
            } else if chain.len() == 2 {
                let across = (first.x - last.x).abs();
                let up = (first.y - last.y).abs();
                if up < 1e-9 {
                    look.level += 1;
                } else if across < 1e-9 {
                    look.upright += 1;
                } else {
                    look.slanted += 1;
                }
            }
        }
        look
    }

    /// The symbol in the first box of a helper's string.
    fn characteristic(text: &str) -> char {
        match parse_frame(text).first().and_then(|row| row.first()) {
            Some(runs) => match runs.as_slice() {
                [Run::Symbol(letter)] => *letter,
                other => panic!("{text}: the first box holds {other:?}"),
            },
            None => panic!("{text}: no box"),
        }
    }

    #[test]
    fn each_helper_draws_the_symbol_its_name_says() {
        let shape = |chains, closed, level, upright, slanted| Look {
            chains,
            closed,
            level,
            upright,
            slanted,
        };
        let cases = [
            // A circle crossed by a level and an upright line.
            (
                "position",
                Tolerance::position_tolerance(0.5, Some("A"), None, None),
                shape(3, 1, 1, 1, 0),
            ),
            // A parallelogram.
            ("flatness", Tolerance::flatness_tolerance(0.1), shape(1, 1, 0, 0, 0)),
            // An upright line standing on a level one.
            (
                "perpendicularity",
                Tolerance::perpendicularity_tolerance(0.1, "A"),
                shape(2, 0, 1, 1, 0),
            ),
            // Two slanted lines.
            (
                "parallelism",
                Tolerance::parallelism_tolerance(0.1, "A"),
                shape(2, 0, 0, 0, 2),
            ),
            // Two circles about one centre.
            (
                "concentricity",
                Tolerance::concentricity_tolerance(0.1, "A"),
                shape(2, 2, 0, 0, 0),
            ),
            // Three level lines.
            (
                "symmetry",
                Tolerance::symmetry_tolerance(0.1, "A"),
                shape(3, 0, 3, 0, 0),
            ),
            // One arrow: its slanted shaft and its head.
            (
                "circular runout",
                Tolerance::runout_tolerance(0.1, "A", false),
                shape(2, 1, 0, 0, 1),
            ),
            // A circle between two slanted lines.
            (
                "cylindricity",
                Tolerance::cylindricity_tolerance(0.1),
                shape(3, 1, 0, 0, 2),
            ),
            // One level line.
            (
                "straightness",
                Tolerance::straightness_tolerance(0.1),
                shape(1, 0, 1, 0, 0),
            ),
            // One circle.
            (
                "circularity",
                Tolerance::circularity_tolerance(0.1),
                shape(1, 1, 0, 0, 0),
            ),
        ];
        for (name, text, wanted) in cases {
            assert_eq!(look(characteristic(&text)), wanted, "{name}: {text}");
        }
        // Total runout is two arrows on a level line; the two profiles are an
        // open arc (of a line) and the same arc closed (of a surface).
        let total = look(characteristic(&Tolerance::runout_tolerance(0.1, "A", true)));
        assert_eq!((total.closed, total.slanted), (2, 2), "total runout");
        let line = look(characteristic(&Tolerance::line_profile_tolerance(0.1, None)));
        assert_eq!((line.chains, line.closed), (1, 0), "profile of a line");
        let surface = look(characteristic(&Tolerance::surface_profile_tolerance(0.1, None)));
        assert_eq!((surface.chains, surface.closed), (1, 1), "profile of a surface");
        // Flatness and circularity are both one closed chain: the
        // parallelogram has four corners, the circle many points.
        let corners = |letter| gdt::symbol(letter).unwrap().0[0].len();
        assert_eq!(corners(characteristic(&Tolerance::flatness_tolerance(0.1))), 5);
        assert!(corners(characteristic(&Tolerance::circularity_tolerance(0.1))) > 12);
    }

    #[test]
    fn the_symbol_constants_are_the_letters_of_the_gdt_font() {
        use crate::entities::{gdt_shapes, gdt_symbols};
        assert_eq!(look(gdt_symbols::ANGULARITY).chains, 1);
        assert_eq!(look(gdt_symbols::DIAMETER).closed, 1);
        assert_eq!(look(gdt_symbols::POSITION), look('j'));
        assert_eq!(look(gdt_symbols::PERPENDICULARITY), look('b'));
        assert_eq!(gdt_shapes::POSITION, gdt_symbols::POSITION as i32);
        assert_eq!(gdt_shapes::STRAIGHTNESS, gdt_symbols::STRAIGHTNESS as i32);
        assert_eq!(gdt_shapes::CYLINDRICITY, gdt_symbols::CYLINDRICITY as i32);
        for letter in [
            gdt_symbols::LMC,
            gdt_symbols::MMC,
            gdt_symbols::RFS,
            gdt_symbols::PROJECTED_TOLERANCE_ZONE,
        ] {
            // A letter in a ring.
            assert!(look(letter).closed >= 1, "{letter}");
        }
    }

    #[test]
    fn only_lowercase_letters_of_the_gdt_font_are_symbols() {
        assert_eq!(
            parse_box("{\\fGDT|b0|i0;n}12 A{\\Farial;j}"),
            vec![Run::Symbol('n'), text("12 Aj")]
        );
        assert_eq!(parse_box("{\\Fgdt;A1}"), vec![text("A1")]);
        assert_eq!(parse_box("%%c5"), vec![text("\u{d8}5")]);
    }
}
