//! AutoCAD alignment-A linetype fitting.
//!
//! An open curve starts and ends with a dash: as many whole repeats as fit
//! are centred on it, at least half of the pattern's first dash stands at
//! each end, and the two end dashes are lengthened to reach the ends. The
//! pattern keeps its lengths. A curve shorter than one repeat is continuous.
//! A closed curve has no ends: the pattern is stretched so that a whole
//! number of repeats goes round it.

use crate::types::Vector3;

/// Most pattern repeats fitted along one curve.
///
/// A denser pattern is drawn as one continuous run. Its dashes are far below
/// a pixel at any zoom that shows the whole curve, and without a bound a small
/// `LTSCALE` on a long polyline emits millions of strokes: a continuous line
/// is also what such a pattern looks like on screen.
pub(crate) const MAX_PATTERN_REPEATS: f64 = 50_000.0;

/// How a pattern lies on a curve.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Fit {
    /// One continuous run: no pattern, an open curve shorter than one repeat,
    /// or a pattern too dense to draw (see [`MAX_PATTERN_REPEATS`]).
    Continuous,
    /// An open curve. The first of `repeats` repeats starts at arc length
    /// `origin` and the pattern's first element follows the last repeat, so
    /// that both ends show it. A negative `origin` cuts the first dash at the
    /// curve start (never below its half); a positive one leaves a stretch
    /// before the pattern that the lengthened first dash covers, as the last
    /// dash covers the same stretch at the far end.
    Open { origin: f64, repeats: usize },
    /// A closed curve: `repeats` repeats, their lengths multiplied by
    /// `stretch` to go round it exactly.
    Closed { stretch: f64, repeats: usize },
}

/// Fit `elements` (signed: positive a dash, negative a gap, zero a dot) on a
/// curve of `length`.
pub(crate) fn fit(length: f64, elements: &[f64], closed: bool) -> Fit {
    let period: f64 = elements.iter().map(|element| element.abs()).sum();
    if length <= 1e-9 || elements.is_empty() || period <= 1e-12 {
        return Fit::Continuous;
    }
    if closed {
        let repeats = (length / period).round().max(1.0);
        if repeats > MAX_PATTERN_REPEATS {
            return Fit::Continuous;
        }
        return Fit::Closed {
            stretch: length / (repeats * period),
            repeats: repeats as usize,
        };
    }
    // A repeat that fits to within rounding fits.
    let repeats = (length / period * (1.0 + 1e-12)).floor();
    if repeats < 1.0 || repeats > MAX_PATTERN_REPEATS {
        return Fit::Continuous;
    }
    let lead = ((length - repeats * period) * 0.5).max(0.0);
    Fit::Open {
        origin: lead - end_element(elements) * 0.5,
        repeats: repeats as usize,
    }
}

/// Length of the dash that an open curve shows at each end: the pattern's
/// first element when it is a dash, nothing for a dot or a gap.
fn end_element(elements: &[f64]) -> f64 {
    elements.first().copied().unwrap_or(0.0).max(0.0)
}

/// The dashes and dots of `elements` on a curve of `length`, in arc length
/// from its start.
pub(crate) fn fit_runs(length: f64, elements: &[f64], closed: bool) -> Vec<Run> {
    if length <= 1e-9 {
        return Vec::new();
    }
    let mut runs = Vec::new();
    match fit(length, elements, closed) {
        Fit::Continuous => runs.push(Run::Dash {
            start: 0.0,
            end: length,
        }),
        Fit::Closed { stretch, repeats } => {
            let mut cursor = 0.0;
            for _ in 0..repeats {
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
        }
        Fit::Open { origin, repeats } => {
            let push = |runs: &mut Vec<Run>, element: f64, at: f64| {
                if element > 0.0 {
                    let (start, end) = (at.max(0.0), (at + element).min(length));
                    if end - start > 1e-9 {
                        push_dash(runs, start, end);
                    }
                } else if element == 0.0 && at >= -1e-9 && at <= length + 1e-9 {
                    runs.push(Run::Dot {
                        at: at.clamp(0.0, length),
                    });
                }
            };
            // The lengthened first dash.
            if origin > 1e-9 {
                push_dash(&mut runs, 0.0, origin);
            }
            let mut cursor = origin;
            for _ in 0..repeats {
                for element in elements {
                    push(&mut runs, *element, cursor);
                    cursor += element.abs();
                }
            }
            // The first element once more, then the lengthened last dash.
            let first = elements.first().copied().unwrap_or(-1.0);
            if first >= 0.0 {
                push(&mut runs, first, cursor);
                cursor += first;
            }
            if length - cursor > 1e-9 {
                push_dash(&mut runs, cursor, length);
            }
        }
    }
    runs
}

/// Add the dash `start..end`, joined to the last run when it continues it.
fn push_dash(runs: &mut Vec<Run>, start: f64, end: f64) {
    if let Some(Run::Dash { end: last, .. }) = runs.last_mut() {
        if (*last - start).abs() <= 1e-9 {
            *last = end;
            return;
        }
    }
    runs.push(Run::Dash { start, end });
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
/// exactly at the far end of the stroke is drawn only when it closes a repeat:
/// a dot that would open the next repeat there is left out. Where an open
/// curve ends with such a dot, the compiler emits it as a stroke of its own.
///
/// With the `stretch` and `phase` of a stroke the compiler emitted with its
/// pattern, the result is the list of runs that
/// [`LinetypeMode::Cut`](super::LinetypeMode::Cut) turns into strokes along
/// that stroke. The lengthened part of the end dashes of an open curve is not
/// among them: it lies outside the patterned stroke, in the solid strokes the
/// compiler emits before and after it. A GPU consumer can use the result as
/// the reference for its fragment shader. Runs are clamped to `[0, length]`.
/// A pattern that cannot be drawn (no element, a period or stretch that is
/// not positive, or more repeats than the compiler would fit) gives one dash
/// over the whole stroke.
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
    for pair in points.windows(2) {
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
                        pieces.push(SegmentPiece::Dash {
                            start: point_at(start, delta, (from - origin) / length),
                            end: point_at(start, delta, (to - origin) / length),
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
    Dash { start: Vector3, end: Vector3 },
    Dot(Vector3),
}

fn point_at(start: Vector3, delta: Vector3, t: f64) -> Vector3 {
    start + delta * t
}

/// The part of polyline `points` from arc length `from` to `to`.
pub(crate) fn polyline_range(points: &[Vector3], from: f64, to: f64) -> Vec<Vector3> {
    let mut out: Vec<Vector3> = Vec::new();
    let mut origin = 0.0;
    for pair in points.windows(2) {
        let delta = pair[1] - pair[0];
        let length = delta.length();
        let end = origin + length;
        if length > 1e-12 && end >= from && origin <= to {
            let low = ((from - origin) / length).clamp(0.0, 1.0);
            let high = ((to - origin) / length).clamp(0.0, 1.0);
            if out.is_empty() {
                out.push(point_at(pair[0], delta, low));
            }
            if high > low {
                out.push(point_at(pair[0], delta, high));
            }
        }
        origin = end;
    }
    out
}

pub(crate) fn polyline_length(points: &[Vector3]) -> f64 {
    points
        .windows(2)
        .map(|pair| (pair[1] - pair[0]).length())
        .sum()
}
