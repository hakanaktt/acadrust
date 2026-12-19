//! Standard hatch pattern definitions, for a HATCH stored without its
//! definition lines, and what a pattern too dense to draw is replaced by.
//!
//! A DWG or DXF hatch normally carries the lines of its pattern, already
//! rotated and scaled. Some writers leave them out and store the pattern
//! name only. The definitions here are the line families of the patterns
//! of AutoCAD's `acad.pat`, written from the values of its published
//! format (`angle, x-origin, y-origin, delta-x, delta-y, dash...` per line
//! family, lengths in inches; `acadiso.pat` holds the same patterns at
//! 25.4 times the size):
//!
//! | name | lines |
//! |---|---|
//! | `ANSI31` … `ANSI38` | the eight ANSI section patterns |
//! | `LINE`, `NET`, `NET3` | parallel lines, a square grid, a triangular grid |
//! | `DOTS` | a grid of dots |
//! | `_USER` (pattern type user-defined) | lines at the hatch angle, the hatch scale apart, crossed when double |
//!
//! Every other pattern of a pattern file comes from the caller:
//! [`parse_hatch_patterns`] reads the text of a `.pat` file (`acad.pat`,
//! `acadiso.pat`, a custom one) and
//! [`CompileOptions::hatch_patterns`](super::CompileOptions::hatch_patterns)
//! takes the result. A supplied definition wins over the one here of the
//! same name. A name without stored lines and without a definition draws
//! its boundary and is listed under `Scene::fallbacks`.

use crate::entities::{Hatch, HatchPatternLine, HatchPatternType};
use crate::types::Vector2;

/// One line family of a pattern file: angle in degrees, origin, the offset
/// to the next line along (`delta-x`) and across (`delta-y`) the line, and
/// the dashes (negative: a gap, zero: a dot).
type Family = (f64, (f64, f64), (f64, f64), &'static [f64]);

const ANSI31: &[Family] = &[(45.0, (0.0, 0.0), (0.0, 0.125), &[])];
const ANSI32: &[Family] = &[
    (45.0, (0.0, 0.0), (0.0, 0.375), &[]),
    (45.0, (0.176_776_695, 0.0), (0.0, 0.375), &[]),
];
const ANSI33: &[Family] = &[
    (45.0, (0.0, 0.0), (0.0, 0.25), &[]),
    (45.0, (0.176_776_695, 0.0), (0.0, 0.25), &[0.125, -0.0625]),
];
const ANSI34: &[Family] = &[
    (45.0, (0.0, 0.0), (0.0, 0.75), &[]),
    (45.0, (0.176_776_695, 0.0), (0.0, 0.75), &[]),
    (45.0, (0.353_553_391, 0.0), (0.0, 0.75), &[]),
    (45.0, (0.530_330_086, 0.0), (0.0, 0.75), &[]),
];
const ANSI35: &[Family] = &[
    (45.0, (0.0, 0.0), (0.0, 0.25), &[]),
    (
        45.0,
        (0.176_776_695, 0.0),
        (0.0, 0.25),
        &[0.3125, -0.0625, 0.0, -0.0625],
    ),
];
const ANSI36: &[Family] = &[(
    45.0,
    (0.0, 0.0),
    (0.21875, 0.125),
    &[0.3125, -0.0625, 0.0, -0.0625],
)];
const ANSI37: &[Family] = &[
    (45.0, (0.0, 0.0), (0.0, 0.125), &[]),
    (135.0, (0.0, 0.0), (0.0, 0.125), &[]),
];
const ANSI38: &[Family] = &[
    (45.0, (0.0, 0.0), (0.0, 0.125), &[]),
    (135.0, (0.0, 0.0), (0.25, 0.125), &[0.3125, -0.1875]),
];
const LINE: &[Family] = &[(0.0, (0.0, 0.0), (0.0, 0.125), &[])];
const NET: &[Family] = &[
    (0.0, (0.0, 0.0), (0.0, 0.125), &[]),
    (90.0, (0.0, 0.0), (0.0, 0.125), &[]),
];
const NET3: &[Family] = &[
    (0.0, (0.0, 0.0), (0.0, 0.125), &[]),
    (60.0, (0.0, 0.0), (0.0, 0.125), &[]),
    (120.0, (0.0, 0.0), (0.0, 0.125), &[]),
];
const DOTS: &[Family] = &[(0.0, (0.0, 0.0), (0.03125, 0.0625), &[0.0, -0.0625])];

/// A hatch pattern as a pattern file (`.pat`) defines it, from
/// [`parse_hatch_patterns`].
#[derive(Debug, Clone, PartialEq)]
pub struct HatchPatternDefinition {
    /// The name after the `*`, as written.
    pub name: String,
    /// The text after the name's comma. Empty when there is none.
    pub description: String,
    /// The line families at pattern scale 1 and pattern angle 0, in the
    /// units of the file, as a HATCH stores them: angle in radians, base
    /// point, and the offset to the next line in drawing coordinates.
    pub lines: Vec<HatchPatternLine>,
}

/// Read the text of a hatch pattern file (`acad.pat`, `acadiso.pat`, or a
/// custom one).
///
/// A pattern starts with `*name[, description]`; each following line is one
/// line family: `angle, x-origin, y-origin, delta-x, delta-y[, dash, ...]`,
/// the angle in degrees, `delta-x` along the line and `delta-y` across it, a
/// negative dash a gap and a zero one a dot. A `;` starts a comment. A family
/// line that does not hold five numbers, one before the first header, and a
/// pattern without a family are left out. Lengths stay in the units of the
/// file: supply the file that suits the drawing (`acadiso.pat` for a metric
/// one), as AutoCAD picks it by `MEASUREMENT`. A UTF-8 byte order mark at
/// the start of the text is skipped.
pub fn parse_hatch_patterns(text: &str) -> Vec<HatchPatternDefinition> {
    let mut patterns: Vec<HatchPatternDefinition> = Vec::new();
    // A file saved as UTF-8 with a byte order mark: the mark is no part of
    // the first line.
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    for line in text.lines() {
        let line = line.split(';').next().unwrap_or_default().trim();
        if line.is_empty() {
            continue;
        }
        if let Some(header) = line.strip_prefix('*') {
            let (name, description) = header.split_once(',').unwrap_or((header, ""));
            patterns.push(HatchPatternDefinition {
                name: name.trim().to_string(),
                description: description.trim().to_string(),
                lines: Vec::new(),
            });
            continue;
        }
        let Some(pattern) = patterns.last_mut() else {
            continue;
        };
        let numbers: Option<Vec<f64>> = line
            .split(',')
            .map(str::trim)
            .filter(|field| !field.is_empty())
            .map(|field| field.parse::<f64>().ok().filter(|value| value.is_finite()))
            .collect();
        let Some(numbers) = numbers.filter(|numbers| numbers.len() >= 5) else {
            continue;
        };
        pattern.lines.push(family_line(
            numbers[0],
            (numbers[1], numbers[2]),
            (numbers[3], numbers[4]),
            &numbers[5..],
            0.0,
            1.0,
        ));
    }
    patterns.retain(|pattern| !pattern.name.is_empty() && !pattern.lines.is_empty());
    patterns
}

/// One line family of a pattern file as a HATCH stores it at pattern angle
/// `angle` (radians) and scale `size`.
fn family_line(
    degrees: f64,
    origin: (f64, f64),
    delta: (f64, f64),
    dashes: &[f64],
    angle: f64,
    size: f64,
) -> HatchPatternLine {
    let turn = |x: f64, y: f64, by: f64| {
        let (sin, cos) = by.sin_cos();
        Vector2::new((x * cos - y * sin) * size, (x * sin + y * cos) * size)
    };
    let own = degrees.to_radians();
    HatchPatternLine {
        angle: own + angle,
        base_point: turn(origin.0, origin.1, angle),
        // The offset of a file is given in the line's own frame.
        offset: turn(delta.0, delta.1, own + angle),
        dash_lengths: dashes.iter().map(|dash| dash * size).collect(),
    }
}

/// The names [`standard_lines`] has a definition for, besides a
/// user-defined hatch.
pub(crate) const STANDARD_PATTERNS: &[(&str, &[Family])] = &[
    ("ANSI31", ANSI31),
    ("ANSI32", ANSI32),
    ("ANSI33", ANSI33),
    ("ANSI34", ANSI34),
    ("ANSI35", ANSI35),
    ("ANSI36", ANSI36),
    ("ANSI37", ANSI37),
    ("ANSI38", ANSI38),
    ("LINE", LINE),
    ("NET", NET),
    ("NET3", NET3),
    ("DOTS", DOTS),
];

/// The definition lines of a hatch stored without any, rotated by its
/// pattern angle and scaled by its pattern scale as a file stores them.
/// A pattern of `supplied` with the hatch's name is used as its file gives
/// it; else the built-in one, where `metric` picks the sizes of
/// `acadiso.pat` (`MEASUREMENT` 1). `None` for a name without a definition.
pub(crate) fn standard_lines(
    hatch: &Hatch,
    metric: bool,
    supplied: &[HatchPatternDefinition],
) -> Option<Vec<HatchPatternLine>> {
    let scale = if hatch.pattern_scale.is_finite() && hatch.pattern_scale > 0.0 {
        hatch.pattern_scale
    } else {
        1.0
    };
    let angle = if hatch.pattern_angle.is_finite() {
        hatch.pattern_angle
    } else {
        0.0
    };
    if hatch.pattern_type == HatchPatternType::UserDefined {
        // A user-defined hatch: its scale is the spacing of the lines.
        let family = |turn: f64| {
            let at = angle + turn;
            HatchPatternLine {
                angle: at,
                base_point: Vector2::ZERO,
                offset: Vector2::new(-at.sin() * scale, at.cos() * scale),
                dash_lengths: Vec::new(),
            }
        };
        let mut lines = vec![family(0.0)];
        if hatch.is_double {
            lines.push(family(std::f64::consts::FRAC_PI_2));
        }
        return Some(lines);
    }
    // A name may carry a style suffix (`ANSI31,_O`).
    let name = hatch
        .pattern
        .name
        .split(',')
        .next()
        .unwrap_or_default()
        .trim();
    if let Some(pattern) = supplied
        .iter()
        .find(|pattern| pattern.name.eq_ignore_ascii_case(name))
    {
        let turn = |point: Vector2| {
            let (sin, cos) = angle.sin_cos();
            Vector2::new(
                (point.x * cos - point.y * sin) * scale,
                (point.x * sin + point.y * cos) * scale,
            )
        };
        return Some(
            pattern
                .lines
                .iter()
                .map(|line| HatchPatternLine {
                    angle: line.angle + angle,
                    base_point: turn(line.base_point),
                    offset: turn(line.offset),
                    dash_lengths: line.dash_lengths.iter().map(|dash| dash * scale).collect(),
                })
                .collect(),
        );
    }
    let families = STANDARD_PATTERNS
        .iter()
        .find(|(known, _)| known.eq_ignore_ascii_case(name))?
        .1;
    let size = scale * if metric { 25.4 } else { 1.0 };
    Some(
        families
            .iter()
            .map(|&(degrees, origin, delta, dashes)| {
                family_line(degrees, origin, delta, dashes, angle, size)
            })
            .collect(),
    )
}

/// Whether the loops of `hatch` hold any area. A hatch whose boundary is a
/// single line or a point has nothing to fill: AutoCAD draws nothing for it.
pub(crate) fn encloses_area(hatch: &Hatch) -> bool {
    let mut extent = 0.0_f64;
    let mut area = 0.0_f64;
    for path in &hatch.paths {
        let ring = super::curves::path_ring_with(hatch, path, f64::MAX);
        let mut doubled = 0.0;
        for (index, point) in ring.iter().enumerate() {
            let next = ring[(index + 1) % ring.len()];
            doubled += point.x * next.y - next.x * point.y;
            extent = extent.max((next.x - point.x).hypot(next.y - point.y));
        }
        area = area.max(doubled.abs() / 2.0);
    }
    area > extent * extent * 1e-12 && area > 0.0
}

/// Opacity of the fill that stands in for continuous pattern lines too dense
/// to draw: a dense hatch reads as a tone, not as black.
pub(crate) const DENSE_TONE: f32 = 0.35;

/// How opaque the fill standing in for the pattern of `hatch` is:
/// [`DENSE_TONE`] times the share of its lines that is ink (the dashes of a
/// family over its whole repeat, a dot counting as nothing), the families
/// weighted by how close their lines lie.
///
/// The width of a line on screen is not known when the scene is compiled,
/// so the spacing of the lines does not enter: only the dashes do.
pub(crate) fn dense_tone(hatch: &Hatch) -> f32 {
    let (mut ink, mut lines) = (0.0_f64, 0.0_f64);
    for line in &hatch.pattern.lines {
        let across = (line.offset.y * line.angle.cos() - line.offset.x * line.angle.sin()).abs();
        if !(across.is_finite() && across > 1e-12) {
            continue;
        }
        let dashes: Vec<f64> = line
            .dash_lengths
            .iter()
            .copied()
            .filter(|dash| dash.is_finite())
            .collect();
        let repeat: f64 = dashes.iter().map(|dash| dash.abs()).sum();
        let coverage = if repeat > 1e-12 {
            dashes.iter().filter(|dash| **dash > 0.0).sum::<f64>() / repeat
        } else {
            1.0
        };
        ink += coverage / across;
        lines += 1.0 / across;
    }
    if lines > 0.0 {
        DENSE_TONE * (ink / lines) as f32
    } else {
        DENSE_TONE
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::entities::HatchPattern;

    fn named(name: &str) -> Hatch {
        Hatch::with_pattern(HatchPattern::new(name))
    }

    #[test]
    fn a_byte_order_mark_before_the_first_pattern_is_skipped() {
        let text = "\u{feff}*BRICKS, a wall\n0, 0,0, 0,8\n*DASH\n0, 0,0, 0,4, 2,-2\n";
        let patterns = parse_hatch_patterns(text);
        let names: Vec<&str> = patterns.iter().map(|pattern| pattern.name.as_str()).collect();
        assert_eq!(names, ["BRICKS", "DASH"]);
        assert_eq!(patterns[0].lines.len(), 1);
        assert_eq!(patterns, parse_hatch_patterns(text.trim_start_matches('\u{feff}')));
    }

    #[test]
    fn every_listed_name_has_lines_and_unknown_ones_have_none() {
        for (name, families) in STANDARD_PATTERNS {
            let lines = standard_lines(&named(name), false, &[]).unwrap();
            assert_eq!(lines.len(), families.len(), "{name}");
            assert!(
                lines.iter().all(|line| line.offset.length() > 0.0),
                "{name}"
            );
        }
        assert!(standard_lines(&named("ansi31,_O"), false, &[]).is_some());
        assert!(standard_lines(&named("AR-CONC"), false, &[]).is_none());
    }

    #[test]
    fn ansi31_is_scaled_turned_and_metric() {
        let mut hatch = named("ANSI31");
        hatch.pattern_scale = 2.0;
        hatch.pattern_angle = std::f64::consts::FRAC_PI_4;
        let line = &standard_lines(&hatch, false, &[]).unwrap()[0];
        // 45° of its own and 45° of the hatch: vertical lines, a quarter
        // of a unit apart, towards -x.
        assert!((line.angle - std::f64::consts::FRAC_PI_2).abs() < 1e-12);
        assert!((line.offset.x + 0.25).abs() < 1e-12 && line.offset.y.abs() < 1e-12);
        let metric = &standard_lines(&hatch, true, &[]).unwrap()[0];
        assert!((metric.offset.x + 0.25 * 25.4).abs() < 1e-9);
    }

    #[test]
    fn a_pattern_file_is_parsed_and_wins_over_the_built_in_pattern() {
        let file = "; a comment\n45, 0,0, 0,1 ; before any header\n\
                    *ansi31, wider than the standard one\n45, 0,0, 0,2\n\
                    *Brick,\n0, 0,0, 0,8\n90, 0,0, 8,8, 8,-8 ; dashed\nnot, a, family\n\
                    *EMPTY, no family\n";
        let patterns = parse_hatch_patterns(file);
        let names: Vec<&str> = patterns.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(names, ["ansi31", "Brick"]);
        assert_eq!(patterns[0].description, "wider than the standard one");
        let brick = &patterns[1].lines;
        assert_eq!(brick.len(), 2);
        assert_eq!(brick[1].dash_lengths, [8.0, -8.0]);
        // 8 along a vertical line and 8 across it, to its left.
        assert!((brick[1].offset.x + 8.0).abs() < 1e-12 && (brick[1].offset.y - 8.0).abs() < 1e-12);

        // The file's ANSI31 replaces the built-in one, in the file's own units.
        let mut hatch = named("ANSI31");
        hatch.pattern_scale = 3.0;
        let built_in = standard_lines(&hatch, true, &[]).unwrap();
        assert!((built_in[0].offset.length() - 0.125 * 25.4 * 3.0).abs() < 1e-9);
        let supplied = standard_lines(&hatch, true, &patterns).unwrap();
        assert!((supplied[0].offset.length() - 6.0).abs() < 1e-12);
        // A name only the file has, scaled and turned by the hatch.
        let mut brick = named("BRICK");
        brick.pattern_scale = 0.5;
        brick.pattern_angle = std::f64::consts::FRAC_PI_2;
        let lines = standard_lines(&brick, false, &patterns).unwrap();
        assert!((lines[0].angle - std::f64::consts::FRAC_PI_2).abs() < 1e-12);
        assert!((lines[0].offset.x + 4.0).abs() < 1e-12 && lines[0].offset.y.abs() < 1e-12);
        assert_eq!(lines[1].dash_lengths, [4.0, -4.0]);
    }

    #[test]
    fn dashed_families_lighten_the_dense_tone() {
        let mut hatch = named("ANSI33");
        hatch.pattern.lines = standard_lines(&hatch, false, &[]).unwrap();
        // One continuous family and one dashed two thirds, as close.
        let expected = DENSE_TONE * ((1.0 + 2.0 / 3.0) / 2.0);
        assert!((dense_tone(&hatch) - expected).abs() < 1e-6);
    }
}
