//! AutoCAD alignment-A linetype fitting.
//!
//! The pattern is stretched so a whole number of repeats covers the polyline
//! and a dash lands on each end.

use crate::types::Vector3;

/// Most pattern repeats fitted along one curve.
///
/// A denser pattern is drawn as one continuous run. Its dashes are far below
/// a pixel at any zoom that shows the whole curve, and without a bound a small
/// `LTSCALE` on a long polyline emits millions of strokes: a continuous line
/// is also what such a pattern looks like on screen.
pub(crate) const MAX_PATTERN_REPEATS: f64 = 50_000.0;

/// Whole pattern repeats that fit `length`, or `None` when the pattern is too
/// dense to draw (see [`MAX_PATTERN_REPEATS`]).
pub(crate) fn pattern_repeats(length: f64, period: f64) -> Option<f64> {
    let repeats = (length / period).round().max(1.0);
    (repeats <= MAX_PATTERN_REPEATS).then_some(repeats)
}

/// Signed pattern element. Positive is a dash, negative a gap, zero a dot.
pub(crate) fn fit_runs(length: f64, elements: &[f64]) -> Vec<Run> {
    if length <= 1e-9 {
        return Vec::new();
    }
    let period: f64 = elements.iter().map(|element| element.abs()).sum();
    let repeats = match pattern_repeats(length, period) {
        Some(repeats) if !elements.is_empty() && period > 1e-12 => repeats,
        _ => {
            return vec![Run::Dash {
                start: 0.0,
                end: length,
            }]
        }
    };
    let stretch = length / (repeats * period);
    let mut runs = Vec::new();
    let mut cursor = 0.0;
    for _ in 0..repeats as usize {
        for element in elements {
            let span = element.abs() * stretch;
            if *element > 0.0 {
                runs.push(Run::Dash {
                    start: cursor,
                    end: cursor + span,
                });
            } else if *element == 0.0 {
                runs.push(Run::Dot { at: cursor });
            }
            cursor += span;
        }
    }
    runs
}

/// Stretch [`fit_runs`] gives `elements` over `length`, or `None` when it
/// draws the curve as one continuous run (or nothing, for a curve too short).
pub(crate) fn fit_stretch(length: f64, elements: &[f64]) -> Option<f64> {
    if length <= 1e-9 || elements.is_empty() {
        return None;
    }
    let period: f64 = elements.iter().map(|element| element.abs()).sum();
    if period <= 1e-12 {
        return None;
    }
    let repeats = pattern_repeats(length, period)?;
    Some(length / (repeats * period))
}

/// Runs of a linetype pattern along a stroke of `length`, for a stroke that
/// carries its pattern instead of being cut into dashes (see
/// [`LinetypeMode::Pattern`](super::LinetypeMode::Pattern) and
/// [`StrokePattern`](super::StrokePattern)).
///
/// `elements` are signed and in drawing units: positive is a dash, negative a
/// gap, zero a dot ([`Scene::patterns`](super::Scene::patterns)). The point at
/// arc length `s` lies in the element that holds
/// `((phase + s) / stretch) mod period`, where `period` is the sum of the
/// absolute element lengths. Repeats start with the first element, so a dot
/// exactly at the far end of the stroke is drawn only when it closes a repeat,
/// as in the dashes the compiler cuts itself.
///
/// With the `stretch` and `phase` of a stroke the compiler emitted whole, the
/// result is the list of runs that [`LinetypeMode::Cut`](super::LinetypeMode::Cut)
/// turns into strokes. A GPU consumer can use it as the reference for its
/// fragment shader. Runs are clamped to `[0, length]`. A pattern that cannot
/// be drawn (no element, a period or stretch that is not positive, or more
/// repeats than the compiler would fit) gives one dash over the whole stroke.
pub fn pattern_runs(length: f64, elements: &[f64], stretch: f64, phase: f64) -> Vec<Run> {
    if length.is_nan() || length <= 1e-9 {
        return Vec::new();
    }
    let period: f64 = elements.iter().map(|element| element.abs()).sum();
    let scaled = period * stretch;
    let continuous = vec![Run::Dash {
        start: 0.0,
        end: length,
    }];
    if elements.is_empty()
        || period.is_nan()
        || period <= 1e-12
        || stretch.is_nan()
        || stretch <= 0.0
        || !scaled.is_finite()
        || !phase.is_finite()
        || length / scaled > MAX_PATTERN_REPEATS + 2.0
    {
        return continuous;
    }
    let mut runs = Vec::new();
    // Start of the repeat that holds the start of the stroke.
    let mut cursor = -phase.rem_euclid(scaled);
    'repeats: loop {
        for (index, element) in elements.iter().enumerate() {
            if cursor > length + 1e-9 || (index == 0 && cursor >= length - 1e-9) {
                break 'repeats;
            }
            let span = element.abs() * stretch;
            if *element > 0.0 {
                let from = cursor.max(0.0);
                let to = (cursor + span).min(length);
                let whole = cursor >= 0.0 && cursor + span <= length;
                // A clamped end keeps no sliver of a dash cut at the stroke end.
                if to - from > 1e-9 || (whole && to > from) {
                    runs.push(Run::Dash {
                        start: from,
                        end: to,
                    });
                }
            } else if *element == 0.0 && cursor >= -1e-9 {
                runs.push(Run::Dot {
                    at: cursor.clamp(0.0, length),
                });
            }
            cursor += span;
        }
    }
    runs
}

/// One run of a linetype pattern along a stroke, in arc length from the
/// stroke start. See [`pattern_runs`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Run {
    /// A drawn dash from `start` to `end`.
    Dash { start: f64, end: f64 },
    /// A zero-length dash: a dot at `at`.
    Dot { at: f64 },
}

/// Slice fitted runs back onto a polyline of `lengths` that sum to the
/// length the runs were fitted against.
pub(crate) fn runs_on_segments(points: &[Vector3], runs: &[Run]) -> Vec<SegmentPiece> {
    let mut pieces = Vec::new();
    if points.len() < 2 {
        return pieces;
    }
    let mut origin = 0.0;
    let mut cursor = 0usize;
    for (step, pair) in points.windows(2).enumerate() {
        let start = pair[0];
        let end = pair[1];
        let delta = end - start;
        let length = delta.length();
        if length <= 1e-12 {
            origin += length;
            continue;
        }
        let seg_end = origin + length;
        while let Some(run) = runs.get(cursor) {
            let before = match *run {
                Run::Dash { end, .. } => end <= origin,
                Run::Dot { at } => at < origin - 1e-9,
            };
            if !before {
                break;
            }
            cursor += 1;
        }
        for run in &runs[cursor..] {
            let run_start = match *run {
                Run::Dash { start, .. } => start,
                Run::Dot { at } => at,
            };
            if run_start > seg_end + 1e-9 {
                break;
            }
            match *run {
                Run::Dash { start: a, end: b } => {
                    let from = a.max(origin);
                    let to = b.min(seg_end);
                    if to - from > 1e-9 {
                        let along = ((from - origin) / length, (to - origin) / length);
                        pieces.push(SegmentPiece::Dash {
                            start: point_at(start, delta, along.0),
                            end: point_at(start, delta, along.1),
                            step,
                            along,
                        });
                    }
                }
                Run::Dot { at } => {
                    if (at - origin) >= -1e-9 && at < seg_end + 1e-9 {
                        let point =
                            point_at(start, delta, ((at - origin) / length).clamp(0.0, 1.0));
                        pieces.push(SegmentPiece::Dot(point));
                    }
                }
            }
        }
        origin = seg_end;
    }
    pieces
}

#[derive(Debug, Clone, Copy)]
pub(crate) enum SegmentPiece {
    Dash {
        start: Vector3,
        end: Vector3,
        /// Which of `points.windows(2)` the piece lies on.
        step: usize,
        /// Where on that step it starts and ends, from 0 to 1.
        along: (f64, f64),
    },
    Dot(Vector3),
}

fn point_at(start: Vector3, delta: Vector3, t: f64) -> Vector3 {
    start + delta * t
}

pub(crate) fn polyline_length(points: &[Vector3]) -> f64 {
    points
        .windows(2)
        .map(|pair| (pair[1] - pair[0]).length())
        .sum()
}
