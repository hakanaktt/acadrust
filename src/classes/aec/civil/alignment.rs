//! Horizontal alignment geometry.
//!
//! An alignment body stores design elements and their constraints, not the
//! solved geometry. Each element record opens with
//!
//! ```text
//! BL type (257 line, 258 arc, 259 spiral, 260 spiral-curve-spiral,
//!          261 spiral-line-spiral, 266 spiral-spiral-curve, 269 two
//!          spiral-curve-spirals)
//! BS 2 (0 in some Civil 3D 2013 alignments), B
//! line:  BS constraint
//! other: B, BD design speed, BD, BS n, n x BD, BL constraint (none for
//!        269), B (arcs only)
//! BS id, BS previous id, BS next id
//! ```
//!
//! followed by the constraint's parameters:
//!
//! | type/constraint | parameters | geometry |
//! |---|---|---|
//! | 257/0 | 2RD start, 2RD end | fixed line |
//! | 257/5 | BD length | line continuing the previous element |
//! | 257/6 | BD length | line ending where the next element starts, along it |
//! | 257/9 | — | line tangent to the curves before and after it |
//! | 257/10 | BD, BS, BS, 2BD, BD, BD, 2BD first point, BL, 3 x BS, 2BD second point | line through two points |
//! | 258/0 | 2RD centre, BD radius | whole circle |
//! | 258/1 | 2RD centre, 2RD start | whole circle |
//! | 258/2 | 2RD start, mid, end | fixed arc |
//! | 258/9 | 2RD start | arc from the start point, ending tangent to the next element |
//! | 258/21 | BD radius, BD length, B clockwise | arc continuing the previous element |
//! | 258/13 | BD radius, 2RD end | arc from the previous line, through the end point |
//! | 258/15 | BD radius, 2RD start | arc from the start point onto the next line |
//! | 258/29, 258/30 | BD radius | arc fitted between two lines, or a line and a fixed arc |
//! | 259/0 | BL type, B cw, 2RD start, 2RD direction, BD length, BD radius | spiral from a stored point |
//! | 259/1 | BL type, B cw, BD radius, BD length | spiral from the previous curvature to zero |
//! | 260/0 | BL, BD spiral in, BD radius, BD spiral out | spiral-curve-spiral fitted between two lines |
//! | 260/6 | BL, BD spiral, BD radius, BD arc length, B cw | spiral from the previous curvature, then arc |
//! | 260/7 | BL, BD radius, BD arc length, BD spiral, B cw | arc then spiral ending at the next line's first point |
//! | 260/14 | — | spiral from the previous curvature to zero, tangent to the next line |
//! | 261/5 | — | spiral-line-spiral fitted between the previous and next curves |
//! | 267/3 | BL n, n x (BL, BL count, count x 2RD) | points joined in order |
//! | 266/1 | BL, BD spiral out, BD spiral in, BD radius, 2RD end | spiral to zero, reverse spiral, arc ending at the stored point |
//! | 269 | BL, BS, BD, 3 x BD, 3 x BD, BD first arc | reverse spiral-curve-spirals from the previous line to the next |
//!
//! Turn flags are 0 for left, 1 for right; where a record has none the turn
//! follows from the geometry that has to be met.

use super::bits::Bits;
use crate::types::Vector2;
use std::f64::consts::{PI, TAU};

/// One design element of an alignment.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct AlignmentElement {
    pub id: i16,
    /// Previous element id, 0 at the start.
    pub previous: i16,
    /// Next element id, 0 at the end.
    pub next: i16,
    pub kind: AlignmentElementKind,
}

#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum AlignmentElementKind {
    /// Line through two points.
    FixedLine { start: Vector2, end: Vector2 },
    /// Line continuing the previous element.
    FloatingLine { length: f64 },
    /// Line of `length` ending where the next element starts, along it.
    FloatingLineOnNext { length: f64 },
    /// Arc from `start`, ending tangent to the start of the next element.
    FloatingArcOnNext { start: Vector2 },
    /// Line tangent to the fixed arcs before and after it.
    FreeLine,
    /// Arc through start, mid, and end points.
    FixedArc { start: Vector2, mid: Vector2, end: Vector2 },
    /// Arc continuing the previous element.
    FloatingArc { radius: f64, length: f64, clockwise: bool },
    /// Arc fitted between the previous and next elements: two lines, or a
    /// line and a fixed arc either way round.
    FreeArc { radius: f64 },
    /// Arc continuing the previous line, ending at a stored point.
    FloatingArcToPoint { radius: f64, end: Vector2 },
    /// Arc from a stored point, ending tangent to the next line.
    FloatingArcFromPoint { radius: f64, start: Vector2 },
    /// Circle by its centre; `start` when the record stores one. A whole
    /// circle when `closed`, otherwise the part between where the lines
    /// next to it touch it, travelled clockwise or not.
    Circle {
        center: Vector2,
        radius: f64,
        start: Option<Vector2>,
        closed: bool,
        clockwise: bool,
    },
    /// Line from a stored point, tangent to the next element.
    FloatingLineFrom { start: Vector2 },
    /// Widening transition of an offset alignment between the element
    /// before and the one after: a curve turning towards the other offset,
    /// then a line and a curve back (`second` set), or a reverse curve whose
    /// radius is solved (`second` unset).
    WideningCurves { first: f64, second: Option<f64> },
    /// Three arcs turning the same way from the element before's end to
    /// the next element's direction: `(radius, length)` each, a middle
    /// length of 0 taking the rest of the turn.
    ThreeCenteredArc { arcs: [(f64, f64); 3] },
    /// Widening transition: two curves the same way, then a reverse curve.
    WideningCompoundReverse { radii: [f64; 3] },
    /// An offset alignment's spiral: the parent spiral, given by its
    /// straight end (its end when it runs out to a straight, its start
    /// otherwise) and the direction of travel there, moved sideways by
    /// `offset` (negative to the left), over the part `from..to` of its
    /// length (fractions).
    OffsetSpiral {
        point: Vector2,
        direction: Vector2,
        start_radius: f64,
        length: f64,
        end_radius: f64,
        clockwise: bool,
        offset: f64,
        from: f64,
        to: f64,
        shape: SpiralShape,
    },
    /// Line from a stored point, then a spiral into the next curve.
    LineSpiralInto { start: Vector2, spiral: f64, shape: SpiralShape },
    /// Spiral from a stored point and direction, curvature rising to `1/radius`.
    SpiralIn {
        start: Vector2,
        direction: Vector2,
        length: f64,
        radius: f64,
        clockwise: bool,
        shape: SpiralShape,
    },
    /// Spiral continuing the previous element, curvature falling to zero.
    SpiralOut {
        radius: f64,
        length: f64,
        clockwise: bool,
        shape: SpiralShape,
    },
    /// Spiral-curve-spiral fitted between the previous and next lines.
    FreeSpiralCurveSpiral {
        spiral_in: f64,
        radius: f64,
        spiral_out: f64,
        shape: SpiralShape,
    },
    /// Spiral from the previous curvature to `1/radius`, then an arc.
    FloatingSpiralCurve {
        spiral: f64,
        radius: f64,
        arc_length: f64,
        clockwise: bool,
        shape: SpiralShape,
    },
    /// Arc then spiral to zero curvature, ending at the next line's first point.
    FloatingCurveSpiral {
        radius: f64,
        arc_length: f64,
        spiral: f64,
        clockwise: bool,
        shape: SpiralShape,
    },
    /// Spiral from the previous curvature to zero, tangent to the next line.
    FreeSpiral { shape: SpiralShape },
    /// Spiral out of the previous curve and spiral into the next one, with
    /// `A1 / A2 = ratio`.
    FreeSpiralSpiralCurves { ratio: f64, shape: SpiralShape },
    /// Spiral out of the previous curve, a line, spiral into the next
    /// curve: by both spiral lengths, or by the line's length with equal
    /// `A` on both spirals.
    FreeSpiralLineSpiralCurves { spirals: Option<(f64, f64)>, line: Option<f64>, shape: SpiralShape },
    /// Spiral of `length` between the previous and next lines, curvature
    /// rising from the first line (`incurve`) or falling onto the second.
    FreeSpiralBetweenLines { length: f64, incurve: bool, shape: SpiralShape },
    /// Two spirals meeting without a curve between the previous and next
    /// lines.
    FreeSpiralSpiralLines { spiral_in: f64, spiral_out: f64, shape: SpiralShape },
    /// Spiral from the previous line into an arc that ends at `end`.
    FloatingSpiralCurveTo { spiral: f64, radius: f64, end: Vector2, shape: SpiralShape },
    /// Spiral out of the previous curve, then a line.
    FloatingSpiralLine { spiral: f64, line: f64, shape: SpiralShape },
    /// Spiral from a stored point and direction, curvature running from
    /// `1/start_radius` to `1/end_radius`.
    CompoundSpiral {
        start: Vector2,
        direction: Vector2,
        start_radius: f64,
        length: f64,
        end_radius: f64,
        clockwise: bool,
        shape: SpiralShape,
    },
    /// Spiral continuing the previous element, curvature running to
    /// `1/end_radius` (zero when it is not finite).
    PlacedSpiral {
        end_radius: f64,
        length: f64,
        clockwise: bool,
        shape: SpiralShape,
    },
    /// Spiral out of the previous curve, reverse spiral into an arc
    /// through `through` that ends at `end`; the arc's radius is solved.
    FloatingReverseSpiralsThrough {
        spiral_out: f64,
        spiral_in: f64,
        through: Vector2,
        end: Vector2,
        shape: SpiralShape,
    },
    /// Line from the previous element's end to `end`.
    FloatingLineTo { end: Vector2 },
    /// Arc fitted between the previous and next lines through a point.
    FreeArcThrough { through: Vector2 },
    /// Arc continuing the previous element, ending at `end`.
    FloatingArcThrough { end: Vector2 },
    /// Arc leaving the previous line, ending at `end` along `direction`.
    FloatingArcToDirection { end: Vector2, direction: Vector2 },
    /// Spiral to zero, reverse spiral to `1/radius`, then an arc ending at `end`.
    FloatingSpiralSpiralCurve {
        spiral_out: f64,
        spiral_in: f64,
        radius: f64,
        end: Vector2,
        shape: SpiralShape,
    },
    /// Spiral-curve-spiral and a reverse spiral-curve-spiral from the
    /// previous line's end to the next line; the second arc takes up the
    /// rest of the turn.
    FloatingReverseCurves {
        first: [f64; 3],
        second: [f64; 3],
        first_arc: f64,
    },
    /// Spiral, curve, spiral, curve, spiral from a stored TS on the
    /// previous line to the next line: `spirals` and `radii` as stored, the
    /// curves' lengths solved. `reverse`: the second curve turns the other
    /// way, after a spiral out of the first and one into it.
    SpiralCurveGroup {
        start: Vector2,
        spirals: Vec<f64>,
        radii: [f64; 2],
        first_left: bool,
        reverse: bool,
    },
    /// Points the record stores, joined in order.
    Points { points: Vec<Vector2> },
    /// A best-fit arc (the application's `CreateBestFitAlignment` on points
    /// that fit a curve): the fitted radius and every source point of the
    /// regression, in regression order, each with its signed offset from
    /// the fit and its projection onto it — plus the record's two unmapped
    /// bit runs, carried as read (`before_radius` between the last source
    /// point's terminator and the fitted radius, `after_radius` from the
    /// radius to the record's end; the Align-4 record holds data in both,
    /// so a replay writes them back and nothing is invented).
    BestFitArc { radius: f64, points: Vec<BestFitPoint>, before_radius: String, after_radius: String },
    /// Element kind or constraint this crate does not decode.
    Other { element_type: i32, constraint: Option<i32> },
}

impl AlignmentElementKind {
    /// Whether the element is one of the line kinds (a fixed, floating,
    /// free or from-point line): a tangent label labels a line element.
    pub fn is_line(&self) -> bool {
        matches!(
            self,
            Self::FixedLine { .. }
                | Self::FloatingLine { .. }
                | Self::FloatingLineOnNext { .. }
                | Self::FreeLine
                | Self::FloatingLineFrom { .. }
        )
    }

    /// Whether the element is one of the arc kinds (a fixed, floating,
    /// free, to/from-point or three-centered arc, a circle, a widening
    /// or a best fit): a curve label labels an arc element. A spiral
    /// kind is neither (see [`Self::is_line`]).
    pub fn is_arc(&self) -> bool {
        matches!(
            self,
            Self::FixedArc { .. }
                | Self::FloatingArc { .. }
                | Self::FloatingArcToPoint { .. }
                | Self::FloatingArcFromPoint { .. }
                | Self::FreeArc { .. }
                | Self::FloatingArcOnNext { .. }
                | Self::Circle { .. }
                | Self::ThreeCenteredArc { .. }
                | Self::WideningCurves { .. }
                | Self::WideningCompoundReverse { .. }
                | Self::BestFitArc { .. }
        )
    }
}

/// One source point of a best-fit arc's regression record.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct BestFitPoint {
    /// The source point's coordinates.
    pub point: Vector2,
    /// Its signed offset from the fitted arc.
    pub offset: f64,
    /// Its projection onto the fitted arc.
    pub projection: Vector2,
}

/// How a spiral's curvature runs from zero to `1/radius` over its length.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum SpiralShape {
    /// Linear in arc length (type 256).
    #[default]
    Clothoid,
    /// `(1 - cos(pi x/X)) / 2` against the tangent offset, with
    /// `X = L - (1/3 - 3/(2 pi^2)) / 8 L^3 / R^2` (257); `X` grows with `L`
    /// only while `L^2 < R^2 / (3 a)`, `a` that coefficient (see
    /// [`SpiralShape::length_ok`]).
    SineHalfWave,
    /// `y = x^3 / (6 R X)`, with `X + X^3 / (40 R^2) = L` (258).
    JapaneseCubic,
    /// `3t^2 - 2t^3` of arc length (259).
    Bloss,
    /// `t - sin(2 pi t) / (2 pi)` of arc length (261).
    Sinusoidal,
    /// `y = x^3 / (6 R L)` to arc length `L` (260).
    CubicParabola,
    /// `2t^2`, then `1 - 2(1-t)^2`, of arc length (262).
    Biquadratic,
    /// A definition code not decoded (264 NSW cubic, the offset types from
    /// 1048832): kept as read, never drawn as another shape.
    Other(i32),
}

impl SpiralShape {
    fn from_code(code: i32) -> Self {
        match code {
            257 => Self::SineHalfWave,
            258 => Self::JapaneseCubic,
            259 => Self::Bloss,
            260 => Self::CubicParabola,
            261 => Self::Sinusoidal,
            256 => Self::Clothoid,
            262 => Self::Biquadratic,
            other => Self::Other(other),
        }
    }

    /// The spiral definition code the records store.
    pub fn code(self) -> i32 {
        match self {
            Self::Clothoid => 256,
            Self::SineHalfWave => 257,
            Self::JapaneseCubic => 258,
            Self::Bloss => 259,
            Self::CubicParabola => 260,
            Self::Sinusoidal => 261,
            Self::Biquadratic => 262,
            Self::Other(code) => code,
        }
    }

    /// Whether this crate draws the shape: not a code it does not decode.
    pub fn solved(self) -> bool {
        !matches!(self, Self::Other(_))
    }

    /// Whether a spiral of `length` ending at `radius` has this shape's
    /// geometry: the sine half-wave's `X` must grow with `L`.
    pub(crate) fn length_ok(self, length: f64, radius: f64) -> bool {
        match self {
            Self::SineHalfWave => 3.0 * SINE_HALF_WAVE_X * length * length < radius * radius,
            Self::Other(_) => false,
            _ => true,
        }
    }

    /// The integral over `[0, t]` of the curvature fraction, for the shapes
    /// defined along the arc (`None` for those given as a tangent offset).
    fn along(self) -> Option<fn(f64) -> f64> {
        Some(match self {
            Self::Clothoid => |t| t * t / 2.0,
            Self::Bloss => |t| t.powi(3) - t.powi(4) / 2.0,
            Self::Sinusoidal => |t| t * t / 2.0 + ((2.0 * PI * t).cos() - 1.0) / (4.0 * PI * PI),
            Self::Biquadratic => |t| {
                if t <= 0.5 {
                    2.0 * t.powi(3) / 3.0
                } else {
                    1.0 / 12.0 + (t - 0.5) + 2.0 / 3.0 * ((1.0 - t).powi(3) - 0.125)
                }
            },
            _ => return None,
        })
    }

    /// Where a spiral of `length` ending at `radius` ends, started at the
    /// origin along +x and turning left, and the heading it ends on.
    pub(crate) fn end(self, length: f64, radius: f64) -> (Vector2, f64) {
        if let Some(f) = self.along() {
            let heading = |d: f64| length / radius * f(d / length);
            let x = gauss(|d| heading(d).cos(), 0.0, length);
            let y = gauss(|d| heading(d).sin(), 0.0, length);
            return (Vector2::new(x, y), heading(length));
        }
        let (x, offset, slope) = offset_curve(self, length, radius);
        (Vector2::new(x, offset(x)), slope(x).atan())
    }

    /// The signed heading change of a spiral of `length` between zero
    /// curvature and `k`.
    fn turn(self, length: f64, k: f64) -> f64 {
        if length <= 1e-9 || k == 0.0 {
            0.0
        } else if self.along().is_some() {
            // Every shape along the arc is symmetric about mid-length.
            k * length / 2.0
        } else {
            k.signum() * self.end(length, 1.0 / k.abs()).1
        }
    }

    /// The curvature at which spirals of `lengths` turn by `turn` together.
    fn curvature_for(self, turn: f64, lengths: &[f64]) -> f64 {
        let mut k = 2.0 * turn / lengths.iter().sum::<f64>();
        if self.along().is_none() {
            for _ in 0..60 {
                k *= turn / lengths.iter().map(|l| self.turn(*l, k)).sum::<f64>();
            }
        }
        k
    }

    /// The length at which a spiral between zero curvature and `k` turns
    /// by `turn`.
    fn length_for(self, turn: f64, k: f64) -> f64 {
        let mut length = 2.0 * turn / k;
        if self.along().is_none() && length > 0.0 {
            for _ in 0..60 {
                length *= turn / self.turn(length, k);
            }
        }
        length
    }

    /// The shape an offset alignment's spiral is parallel to: the offset
    /// definitions are the shapes' own codes from 1048576 on.
    fn parent(self) -> Self {
        match self {
            Self::Other(code) if code > 0x10_0000 => Self::from_code(code - 0x10_0000),
            shape => shape,
        }
    }
}

/// The coefficient `a` of the sine half-wave's `X = L - a L^3 / R^2`.
const SINE_HALF_WAVE_X: f64 = (1.0 / 3.0 - 1.5 / (PI * PI)) / 8.0;

/// The integral of `f` over `[a, b]`: five-point Gauss-Legendre on 32 panels.
fn gauss(f: impl Fn(f64) -> f64, a: f64, b: f64) -> f64 {
    const X: [f64; 5] = [-0.906_179_845_938_664, -0.538_469_310_105_683_1, 0.0, 0.538_469_310_105_683_1, 0.906_179_845_938_664];
    const W: [f64; 5] = [0.236_926_885_056_189_1, 0.478_628_670_499_366_5, 0.568_888_888_888_888_9, 0.478_628_670_499_366_5, 0.236_926_885_056_189_1];
    let h = (b - a) / 32.0;
    (0..32)
        .map(|i| {
            let c = a + (i as f64 + 0.5) * h;
            X.iter().zip(W).map(|(x, w)| w * f(c + x * h / 2.0)).sum::<f64>() * h / 2.0
        })
        .sum()
}

/// A spiral given as a tangent offset `y(x)` from the tangent at its
/// zero-curvature end: its `X`, `y` and the slope `y'`.
#[expect(clippy::type_complexity, reason = "a tuple of results that its callers destructure at once")]
fn offset_curve(shape: SpiralShape, length: f64, r: f64) -> (f64, Box<dyn Fn(f64) -> f64>, Box<dyn Fn(f64) -> f64>) {
    match shape {
        SpiralShape::JapaneseCubic => {
            // X + X^3 / (40 R^2) = L: increasing in X, solved by Newton
            // from L down to convergence.
            let mut x = length;
            for _ in 0..100 {
                let step = (x + x.powi(3) / (40.0 * r * r) - length) / (1.0 + 3.0 * x * x / (40.0 * r * r));
                x -= step;
                if step.abs() <= f64::EPSILON * length {
                    break;
                }
            }
            (x, Box::new(move |t| t.powi(3) / (6.0 * r * x)), Box::new(move |t| t * t / (2.0 * r * x)))
        }
        SpiralShape::CubicParabola => {
            let slope = move |t: f64| t * t / (2.0 * r * length);
            // The arc length to x grows faster and faster, so Newton from
            // x = L comes down to the root.
            let mut x = length;
            for _ in 0..100 {
                let step = (gauss(|t| (1.0 + slope(t).powi(2)).sqrt(), 0.0, x) - length) / (1.0 + slope(x).powi(2)).sqrt();
                x -= step;
                if step.abs() <= 1e-14 * length {
                    break;
                }
            }
            (x, Box::new(move |t| t.powi(3) / (6.0 * r * length)), Box::new(slope))
        }
        _ => {
            // Sine half-wave: curvature (1 - cos(pi x/X)) / (2R) against x,
            // X = L - (1/3 - 3/(2 pi^2)) / 8 L^3 / R^2 (CS01, K9, K10).
            let x = length - SINE_HALF_WAVE_X * length.powi(3) / (r * r);
            (
                x,
                Box::new(move |t| (t * t / 2.0 - x * x / (PI * PI) * (1.0 - (PI * t / x).cos())) / (2.0 * r)),
                Box::new(move |t| (t - x / PI * (PI * t / x).sin()) / (2.0 * r)),
            )
        }
    }
}

/// The value of one class key, by the key's type byte.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum KeyValue {
    /// 0x04; 0x0F, 0x10 and 0x12 take a reference from the handle stream.
    None,
    /// 0x01, 0x0A, 0x0D: BL.
    Long(i32),
    /// 0x02: BD.
    Double(f64),
    /// 0x03, 0x1A: one byte.
    Byte(u8),
    /// 0x06: two RD (a plan point).
    Point([f64; 2]),
    /// 0x09: three BD.
    Vector([f64; 3]),
    /// 0x0B, 0x19: BL n, n x BL.
    Longs(Vec<i32>),
    /// 0x0C: BL n, n x BD.
    Doubles(Vec<f64>),
    /// 0x0E: CMC (BS index, BL color, RC flags); the color word.
    Color(u32),
    /// 0x13, 0x16 (a FILETIME): 64 raw bits.
    Raw(u64),
    /// 0x15: 128 raw bits, little-endian (zero in every sample).
    Raw128(u128),
    /// 0x18: BL byte count, UTF-16LE text.
    Text(String),
}

impl KeyValue {
    /// Whether the key takes a reference from the handle stream.
    pub(super) fn has_reference(key: u32) -> bool {
        matches!(key >> 24, 0x0F | 0x10 | 0x12)
    }
}

/// One class key: `BL (type << 24 | id)`, then its value (see [`KeyValue`]).
pub(super) fn read_key(bits: &mut Bits<'_>) -> Option<(u32, KeyValue)> {
    let key = bits.bit_long()? as u32;
    // A list holds at least two bits per value.
    let count = |bits: &mut Bits<'_>| usize::try_from(bits.bit_long()?).ok().filter(|n| *n <= bits.remaining() / 2);
    let value = match key >> 24 {
        0x01 | 0x0A | 0x0D => KeyValue::Long(bits.bit_long()?),
        0x02 => KeyValue::Double(bits.bit_double()?),
        0x03 | 0x1A => KeyValue::Byte(bits.bits_value(8)?),
        0x04 | 0x0F | 0x10 | 0x12 => KeyValue::None,
        0x06 => KeyValue::Point([bits.raw_double()?, bits.raw_double()?]),
        0x09 => KeyValue::Vector([bits.bit_double()?, bits.bit_double()?, bits.bit_double()?]),
        0x0B | 0x19 => {
            let n = count(bits)?;
            KeyValue::Longs((0..n).map(|_| bits.bit_long()).collect::<Option<_>>()?)
        }
        0x0C => {
            let n = count(bits)?;
            KeyValue::Doubles((0..n).map(|_| bits.bit_double()).collect::<Option<_>>()?)
        }
        0x0E => {
            bits.bit_short()?;
            let color = bits.bit_long()? as u32;
            bits.bits_value(8)?;
            KeyValue::Color(color)
        }
        0x13 | 0x16 => {
            let low = bits.raw_long()? as u32;
            let high = bits.raw_long()? as u32;
            KeyValue::Raw(u64::from(high) << 32 | u64::from(low))
        }
        0x15 => {
            let mut value = 0u128;
            for i in 0..16 {
                value |= u128::from(bits.bits_value(8)?) << (8 * i);
            }
            KeyValue::Raw128(value)
        }
        0x18 => {
            let bytes = usize::try_from(bits.bit_long()?).ok().filter(|n| n % 2 == 0 && n * 8 <= bits.remaining())?;
            let units = (0..bytes / 2)
                .map(|_| Some(u16::from_le_bytes([bits.bits_value(8)?, bits.bits_value(8)?])))
                .collect::<Option<Vec<_>>>()?;
            KeyValue::Text(String::from_utf16_lossy(&units))
        }
        _ => return None,
    };
    Some((key, value))
}

/// One class key read past (see [`read_key`]).
pub(super) fn key(bits: &mut Bits<'_>) -> Option<()> {
    read_key(bits).map(|_| ())
}

/// Class data alignments and profiles share, read up to their own fields:
///
/// ```text
/// BL 80, 0, 80, 80, 0, BL, 6 bits (010101), RC key count, count x key,
/// BL 0, 65 bits, BD, 7 bits
/// ```
///
/// (keys: see [`key`]).
///
/// Keys seen: 0x0B001081 (geometry key, two BLs), 0x0D00D773 (re-save
/// tag), 0x1600101F (date modified, FILETIME), 0x0109E0xx / 0x0409E0xx
/// (Civil 3D 2013 properties), 0x0400FExx / 0x1200FFxx (profile flags).
// ponytail: the 65 and 7-bit runs are skipped by length (constant layout
// in every sample); name their fields once a drawing varies them.
pub(super) fn read_keys(bits: &mut Bits<'_>) -> Option<()> {
    class_keys(bits)?;
    bits.pos += 65;
    bits.bit_double()?;
    bits.pos += 7;
    Some(())
}

/// The class header and keys up to the long that closes them (see
/// [`read_keys`]). The value is 0 in this crate's records and in most
/// samples; an alignment that belongs to a site keeps its site's edge
/// reference there (1, 16 and 32 observed; the fixed-length site data
/// that follows has the same layout, so the fields after it read the
/// same).
pub(super) fn class_keys(bits: &mut Bits<'_>) -> Option<()> {
    (class_header(bits)? == KEYED).then_some(())?;
    for _ in 0..bits.bits_value(8)? {
        key(bits)?;
    }
    bits.bit_long()?;
    Some(())
}

/// Tag of a class record that carries keys; `0b010010` (Civil 3D 2013
/// records, labels) carries none.
pub(super) const KEYED: u8 = 0b01_0101;

/// `BL 80, 0, 80, 80, 0, BL`, then the 6-bit tag it returns.
pub(super) fn class_header(bits: &mut Bits<'_>) -> Option<u8> {
    for want in [80, 0, 80, 80, 0] {
        (bits.bit_long()? == want).then_some(())?;
    }
    bits.bit_long()?;
    bits.bits_value(6)
}

/// An alignment's own fields after [`read_keys`]: BL id of the element
/// holding the reference point, BD its fraction along that element, BD the
/// reference point's station, 7 criteria bits, BD track gauge, 1 bit, BL,
/// then the element count.
struct Section2 {
    reference: AlignmentReference,
    start_station: f64,
    /// The track gauge (rail alignments).
    gauge: f64,
    /// The 7 criteria bits after the start station.
    criteria_at: usize,
    count_at: usize,
}

fn section2(data: &[u8], start: usize, end: usize) -> Option<Section2> {
    // Records re-saved by RECOVER/AUDIT have 8 bits more before the BD
    // (2.1255 there instead of 2.25); the list that follows tells which.
    // ponytail: the extra 8 bits are not named; one layout of each in the
    // samples.
    [65, 73].into_iter().find_map(|run| section2_with(data, start, end, run))
}

fn section2_with(data: &[u8], start: usize, end: usize, run: usize) -> Option<Section2> {
    let mut bits = Bits::new(data, start, end);
    class_keys(&mut bits)?;
    bits.pos += run;
    // The site-edge double: its 2-bit code and 64-bit value — the raw
    // double for code 0 (2.25 in the samples); the packed 1.0 and 0.0
    // codes leave the 64 bits to the alignment's site data (an edge of
    // the site's topology; ROAD1 keeps its corridor baseline's there).
    bits.bits(2)?;
    bits.pos += 64;
    bits.pos += 7;
    let element = bits.bit_long()?;
    let fraction = bits.bit_double()?;
    let start_station = bits.bit_double()?;
    let criteria_at = bits.pos;
    bits.pos += 7;
    // The track gauge (0 unless the superelevation type is cant), one bit.
    let gauge = bits.bit_double()?;
    bits.bit()?;
    bits.bit_long()?;
    // The element list must follow: the RECOVER/AUDIT layout reads through
    // these fields at the wrong places. A count of 0 must be followed by the
    // interval block, the equations, speeds and type.
    let mut count = Bits::new(data, bits.pos, end);
    let listed = match count.bit_long()? {
        0 => interval_block_end(data, count.pos, end)
            .and_then(|pos| typed_at(data, pos, end, f64::MIN, f64::MAX, true))
            .is_some(),
        _ => element_list_at(data, bits.pos, end).is_some(),
    };
    listed.then_some(())?;
    let reference = AlignmentReference { element, fraction, station: start_station };
    Some(Section2 { reference, start_station, gauge, criteria_at, count_at: bits.pos })
}

/// Design elements found in a main stream, keyed by their own ids.
pub(super) fn elements(data: &[u8], start: usize, end: usize) -> Vec<AlignmentElement> {
    // The element list read by its grammar: count, records end to end.
    if let Some(s) = section2(data, start, end) {
        return element_list_at(data, s.count_at, end).unwrap_or_default();
    }
    Vec::new()
}

/// `BL type` (raw, 257..=280) followed by `BS 2`, or `BS 0` in some
/// Civil 3D 2013 alignments, or the header of a group member.
fn is_header(data: &[u8], pos: usize, end: usize) -> bool {
    let mut bits = Bits::new(data, pos, end);
    let Some(element_type) = raw_bit_long(&mut bits) else {
        return false;
    };
    (257..=280).contains(&element_type)
        && (matches!(bits.bit_short(), Some(0 | 2)) || header_type(data, pos, end).is_some_and(|t| matches!(t, 0x04 | 0x09 | 0x0D)))
}

/// One element record at `pos` read to its end: the record, then the
/// fields some kinds keep after their geometry (spirals: `BD 0, 0, 1`, a
/// spiral leaving its curve also its start point and direction as four
/// RD before them; a placed spiral `BD 0, 1`; a free arc fitted to the
/// curve after it `5 x BD 0, BL 1, BD 1`). A record that is not the last
/// one ends where the next record starts; the last one is read without
/// its optional fields.
fn record_at(data: &[u8], pos: usize, end: usize, last: bool) -> Option<(AlignmentElement, usize)> {
    if !is_header(data, pos, end) {
        return None;
    }
    let member = member_body(data, pos, end);
    let after_type = type_end(data, pos, end);
    let mut bits = Bits::new(data, pos, end);
    let element = read_element(&mut bits, member, after_type)?;
    let at = bits.pos;
    if last {
        return Some((element, at));
    }
    tails(&element.kind).iter().find_map(|tail| {
        let mut b = Bits::new(data, at, end);
        (tail(&mut b) && is_header(data, b.pos, end)).then_some((element.clone(), b.pos))
    })
}

type Tail = Box<dyn Fn(&mut Bits<'_>) -> bool>;

/// The fields after an element record, by kind: spirals' BDs and a free
/// arc's optional block.
fn tails(kind: &AlignmentElementKind) -> Vec<Tail> {
    fn bds(bits: &mut Bits<'_>, want: &[f64]) -> bool {
        want.iter().all(|w| bits.bit_double() == Some(*w))
    }
    match kind {
        AlignmentElementKind::SpiralIn { .. } | AlignmentElementKind::CompoundSpiral { .. } => {
            vec![Box::new(|b: &mut Bits<'_>| bds(b, &[0.0, 0.0, 1.0]))]
        }
        AlignmentElementKind::SpiralOut { .. } => vec![Box::new(|b: &mut Bits<'_>| {
            (0..4).all(|_| b.raw_double().is_some_and(f64::is_finite)) && bds(b, &[0.0, 0.0, 1.0])
        })],
        AlignmentElementKind::PlacedSpiral { .. } => vec![Box::new(|b: &mut Bits<'_>| bds(b, &[0.0, 1.0]))],
        AlignmentElementKind::FreeArc { .. } => vec![
            Box::new(|_: &mut Bits<'_>| true),
            Box::new(|b: &mut Bits<'_>| bds(b, &[0.0; 5]) && b.bit_long() == Some(1) && bds(b, &[1.0])),
        ],
        _ => vec![Box::new(|_: &mut Bits<'_>| true)],
    }
}

/// The element list at `pos`: `BL n`, then n records end to end whose
/// IDs are distinct and whose links point inside the list.
fn element_list_at(data: &[u8], pos: usize, end: usize) -> Option<Vec<AlignmentElement>> {
    let mut bits = Bits::new(data, pos, end);
    let n = usize::try_from(bits.bit_long()?).ok().filter(|n| (1..10_000).contains(n))?;
    let mut at = bits.pos;
    let mut out: Vec<AlignmentElement> = Vec::with_capacity(n);
    for i in 0..n {
        let (element, next) = record_at(data, at, end, i + 1 == n)?;
        out.push(element);
        at = next;
    }
    let ids: Vec<i16> = out.iter().map(|e| e.id).collect();
    let known = |id: i16| id == 0 || ids.contains(&id);
    let distinct = ids.iter().enumerate().all(|(i, id)| *id > 0 && !ids[..i].contains(id));
    (distinct && out.iter().all(|e| known(e.previous) && known(e.next))).then_some(out)
}

/// The header's type byte. The flag and type bytes start at bit 29 of the
/// record: a flag byte with the parameter lock (0x02) comes first when the
/// lock is on, then the type byte.
fn header_type(data: &[u8], pos: usize, end: usize) -> Option<u8> {
    let mut bits = Bits::new(data, pos + 29, end);
    let first = bits.raw_short_byte()?;
    if first & 0x02 != 0 {
        bits.raw_short_byte()
    } else {
        Some(first)
    }
}

/// Where the parameters of a group member begin. Type bit 0x08 marks the
/// first spiral of a group kept as separate elements; the group's start
/// point (2 RD) follows the type byte.
fn member_body(data: &[u8], pos: usize, end: usize) -> Option<usize> {
    let kind = header_type(data, pos, end)?;
    let body = type_end(data, pos, end)? + 128;
    (kind & 0x08 != 0 && body <= end).then_some(body)
}

/// The bit after the header's type byte.
fn type_end(data: &[u8], pos: usize, end: usize) -> Option<usize> {
    let flagged = Bits::new(data, pos + 29, end).raw_short_byte()? & 0x02 != 0;
    Some(pos + 37 + if flagged { 8 } else { 0 })
}

fn raw_bit_long(bits: &mut Bits<'_>) -> Option<i32> {
    // Only the full-width BL form: a type written compactly is not a header.
    (!bits.bit()? && !bits.bit()?).then_some(())?;
    bits.raw_long()
}

/// The constraint flags of a spiral-curve-spiral between lines with a
/// spiral on one side only.
pub(crate) const ONE_SIDED: i32 = 0x000A_0000;

/// The shortest part the solver draws: a spiral of this length or less
/// makes no piece.
pub(crate) const SOLVED: f64 = 1e-9;

/// The pieces a spiral-curve-spiral solves to: its arc, and a spiral on
/// each side whose length is not 0.
pub(crate) fn scs_pieces(spiral_in: f64, spiral_out: f64) -> usize {
    1 + usize::from(spiral_in > SOLVED) + usize::from(spiral_out > SOLVED)
}

/// Why spirals of `shape` and lengths `spiral_in`, `spiral_out` cannot meet
/// an arc of `radius` between two lines, or `None` when they can: the
/// radius positive, each length 0 or more (one of them may be 0, not both:
/// that is an arc), a shape this crate draws, and each spiral within its
/// shape's geometry.
pub(crate) fn transition_fault(spiral_in: f64, radius: f64, spiral_out: f64, shape: SpiralShape) -> Option<String> {
    if !(radius.is_finite() && radius > 0.0) {
        return Some(format!("the arc's radius {radius} is not positive"));
    }
    if ![spiral_in, spiral_out].iter().all(|l| l.is_finite() && *l >= 0.0) {
        return Some(format!("the spiral lengths {spiral_in} and {spiral_out} must be 0 or more"));
    }
    if spiral_in <= SOLVED && spiral_out <= SOLVED {
        return Some("both spirals are 0 long: that is an arc".to_string());
    }
    if !shape.solved() {
        return Some(format!("the spiral definition {} is not one this crate draws", shape.code()));
    }
    for (side, length) in [("in", spiral_in), ("out", spiral_out)] {
        if length > SOLVED && !shape.length_ok(length, radius) {
            return Some(format!("the spiral {side} of {length} at radius {radius} is longer than its shape allows (a sine half-wave's tangent length must grow with its length)"));
        }
    }
    None
}

fn read_element(bits: &mut Bits<'_>, member: Option<usize>, after_type: Option<usize>) -> Option<AlignmentElement> {
    let element_type = raw_bit_long(bits)?;
    let mut closed = false;
    // The constraint's high word: the flags a record carries besides it.
    let mut flags = 0;
    // `BS 0 / 2` covers the usual flag and type bytes up to the type's
    // last bit; other flag bytes are skipped by their layout.
    if !matches!(bits.bit_short()?, 0 | 2) {
        bits.pos = after_type? - 1;
    }
    // Lines and widening transitions carry no parameter block.
    let constraint = if element_type == 257 || (273..=275).contains(&element_type) {
        bits.bit()?;
        Some(i32::from(bits.bit_short()?))
    } else {
        match member {
            Some(body) => bits.pos = body,
            None => {
                bits.bit()?;
            }
        }
        bits.bit()?;
        bits.bit_double()?;
        bits.bit_double()?;
        let count = bits.bit_short()?;
        if !(0..=64).contains(&count) {
            return None;
        }
        for _ in 0..count {
            bits.bit_double()?;
        }
        // The low word is the constraint; the high word carries flags.
        let constraint = (!matches!(element_type, 268 | 269))
            .then(|| bits.bit_long())
            .flatten()
            .inspect(|c| flags = c & !0xFFFF)
            .map(|c| c & 0xFFFF);
        if element_type == 258 {
            closed = bits.bit()?;
        }
        constraint
    };
    // The element's id and its neighbours' are BL: below 256 a BL and a BS
    // keep the same bits, from 256 the BL takes its 32-bit form (#1417).
    let mut link = || i16::try_from(bits.bit_long()?).ok();
    let id = link()?;
    let previous = link()?;
    let next = link()?;
    let point = |bits: &mut Bits<'_>| Some(Vector2::new(bits.raw_double()?, bits.raw_double()?));
    let long = if matches!(element_type, 268 | 269) {
        long_group(bits, element_type == 269)
    } else {
        None
    };
    let kind = match (element_type, constraint) {
        (257, Some(0)) => AlignmentElementKind::FixedLine {
            start: point(bits)?,
            end: point(bits)?,
        },
        (257, Some(9)) => AlignmentElementKind::FreeLine,
        (257, Some(4)) => AlignmentElementKind::FloatingLineTo { end: point(bits)? },
        (257, Some(3)) => AlignmentElementKind::FloatingLineFrom { start: point(bits)? },
        (257, Some(5)) => AlignmentElementKind::FloatingLine {
            length: bits.bit_double()?,
        },
        (257, Some(6)) => AlignmentElementKind::FloatingLineOnNext {
            length: bits.bit_double()?,
        },
        (258, Some(9)) => AlignmentElementKind::FloatingArcOnNext { start: point(bits)? },
        (257, Some(10)) => {
            let bd_point = |bits: &mut Bits<'_>| Some(Vector2::new(bits.bit_double()?, bits.bit_double()?));
            bits.bit_double()?;
            bits.bit_short()?;
            bits.bit_short()?;
            bd_point(bits)?;
            bits.bit_double()?;
            bits.bit_double()?;
            let start = bd_point(bits)?;
            bits.bit_long()?;
            for _ in 0..3 {
                bits.bit_short()?;
            }
            AlignmentElementKind::FixedLine {
                start,
                end: bd_point(bits)?,
            }
        }
        (258, Some(2)) => AlignmentElementKind::FixedArc {
            start: point(bits)?,
            mid: point(bits)?,
            end: point(bits)?,
        },
        (258, Some(21)) => AlignmentElementKind::FloatingArc {
            radius: bits.bit_double()?,
            length: bits.bit_double()?,
            clockwise: bits.bit()?,
        },
        (258, Some(0)) => AlignmentElementKind::Circle {
            center: point(bits)?,
            radius: bits.bit_double()?,
            start: None,
            closed,
            clockwise: bits.bit()?,
        },
        (258, Some(1)) => {
            let center = point(bits)?;
            let start = point(bits)?;
            AlignmentElementKind::Circle {
                center,
                radius: center.distance(&start),
                start: Some(start),
                closed,
                clockwise: bits.bit()?,
            }
        }
        (258, Some(15)) => AlignmentElementKind::FloatingArcFromPoint {
            radius: bits.bit_double()?,
            start: point(bits)?,
        },
        (258, Some(13)) => AlignmentElementKind::FloatingArcToPoint {
            radius: bits.bit_double()?,
            end: point(bits)?,
        },
        (258, Some(28)) => AlignmentElementKind::FreeArcThrough {
            through: point(bits)?,
        },
        (258, Some(8)) => AlignmentElementKind::FloatingArcThrough { end: point(bits)? },
        (258, Some(11)) => AlignmentElementKind::FloatingArcToDirection {
            end: point(bits)?,
            direction: point(bits)?,
        },
        (258, Some(29 | 30)) => AlignmentElementKind::FreeArc {
            radius: bits.bit_double()?,
        },
        (259, Some(5)) => {
            let shape = SpiralShape::from_code(bits.bit_long()?);
            let clockwise = bits.bit()?;
            AlignmentElementKind::OffsetSpiral {
                shape,
                point: point(bits)?,
                direction: point(bits)?,
                start_radius: bits.bit_double()?,
                length: bits.bit_double()?,
                end_radius: bits.bit_double()?,
                clockwise,
                offset: bits.bit_double()?,
                from: bits.bit_double()?,
                to: bits.bit_double()?,
            }
        }
        (259, Some(code @ (0 | 1 | 2 | 6 | 8))) => {
            let shape = SpiralShape::from_code(bits.bit_long()?);
            let clockwise = bits.bit()?;
            if code == 2 {
                AlignmentElementKind::CompoundSpiral {
                    shape,
                    start: point(bits)?,
                    direction: point(bits)?,
                    start_radius: bits.bit_double()?,
                    length: bits.bit_double()?,
                    end_radius: bits.bit_double()?,
                    clockwise,
                }
            } else if code >= 6 {
                AlignmentElementKind::PlacedSpiral {
                    end_radius: bits.bit_double()?,
                    length: bits.bit_double()?,
                    clockwise,
                    shape,
                }
            } else if code == 0 {
                AlignmentElementKind::SpiralIn {
                    start: point(bits)?,
                    direction: point(bits)?,
                    length: bits.bit_double()?,
                    radius: bits.bit_double()?,
                    clockwise,
                    shape,
                }
            } else {
                AlignmentElementKind::SpiralOut {
                    radius: bits.bit_double()?,
                    length: bits.bit_double()?,
                    clockwise,
                    shape,
                }
            }
        }
        // A spiral-curve-spiral with a spiral on one side only: the same
        // record without the zero length, the constraint of the floating
        // spiral-curve (2) or curve-spiral (6) with flags 0xA0000 (Civil 3D
        // 2027's `AddFreeSCS` with a zero length, acadrust#R1).
        (260, Some(2)) if flags == ONE_SIDED => {
            let shape = SpiralShape::from_code(bits.bit_long()?);
            AlignmentElementKind::FreeSpiralCurveSpiral {
                shape,
                spiral_in: bits.bit_double()?,
                radius: bits.bit_double()?,
                spiral_out: 0.0,
            }
        }
        (260, Some(6)) if flags == ONE_SIDED => {
            let shape = SpiralShape::from_code(bits.bit_long()?);
            AlignmentElementKind::FreeSpiralCurveSpiral {
                shape,
                spiral_in: 0.0,
                radius: bits.bit_double()?,
                spiral_out: bits.bit_double()?,
            }
        }
        (260, Some(0)) => {
            let shape = SpiralShape::from_code(bits.bit_long()?);
            AlignmentElementKind::FreeSpiralCurveSpiral {
                shape,
                spiral_in: bits.bit_double()?,
                radius: bits.bit_double()?,
                spiral_out: bits.bit_double()?,
            }
        }
        (260, Some(6)) => {
            let shape = SpiralShape::from_code(bits.bit_long()?);
            AlignmentElementKind::FloatingSpiralCurve {
                shape,
                spiral: bits.bit_double()?,
                radius: bits.bit_double()?,
                arc_length: bits.bit_double()?,
                clockwise: bits.bit()?,
            }
        }
        (260, Some(7)) => {
            let shape = SpiralShape::from_code(bits.bit_long()?);
            AlignmentElementKind::FloatingCurveSpiral {
                shape,
                radius: bits.bit_double()?,
                arc_length: bits.bit_double()?,
                spiral: bits.bit_double()?,
                clockwise: bits.bit()?,
            }
        }
        (260, Some(14)) => {
            AlignmentElementKind::FreeSpiral {
                shape: SpiralShape::from_code(bits.bit_long()?),
            }
        }
        (260, Some(code @ (10 | 12))) => {
            let shape = SpiralShape::from_code(bits.bit_long()?);
            AlignmentElementKind::FreeSpiralBetweenLines {
                shape,
                length: bits.bit_double()?,
                incurve: code == 10,
            }
        }
        (260, Some(8)) => {
            let shape = SpiralShape::from_code(bits.bit_long()?);
            AlignmentElementKind::FreeSpiralSpiralLines {
                shape,
                spiral_in: bits.bit_double()?,
                spiral_out: bits.bit_double()?,
            }
        }
        (260, Some(2)) => {
            let shape = SpiralShape::from_code(bits.bit_long()?);
            AlignmentElementKind::FloatingSpiralCurveTo {
                shape,
                spiral: bits.bit_double()?,
                radius: bits.bit_double()?,
                end: point(bits)?,
            }
        }
        // Civil 3D 2013 writes code 5 where later releases write 4.
        (261, Some(4 | 5)) => {
            let shape = SpiralShape::from_code(bits.bit_long()?);
            AlignmentElementKind::FreeSpiralSpiralCurves {
                shape,
                ratio: bits.bit_double()?,
            }
        }
        (261, Some(0)) => {
            let shape = SpiralShape::from_code(bits.bit_long()?);
            AlignmentElementKind::FreeSpiralLineSpiralCurves {
                shape,
                spirals: Some((bits.bit_double()?, bits.bit_double()?)),
                line: None,
            }
        }
        (261, Some(1)) => {
            let shape = SpiralShape::from_code(bits.bit_long()?);
            AlignmentElementKind::FreeSpiralLineSpiralCurves {
                shape,
                spirals: None,
                line: Some(bits.bit_double()?),
            }
        }
        (261, Some(161)) => {
            let shape = SpiralShape::from_code(bits.bit_long()?);
            AlignmentElementKind::FloatingSpiralLine {
                shape,
                spiral: bits.bit_double()?,
                line: bits.bit_double()?,
            }
        }
        (267, Some(1)) => {
            ((bits.bit_long()?, bits.bit_long()?, bits.bit_long()?) == (0, 1, 3)).then_some(())?;
            let mut arc = || Some((bits.bit_double()?, bits.bit_double()?));
            AlignmentElementKind::ThreeCenteredArc {
                arcs: [arc()?, arc()?, arc()?],
            }
        }
        (273, Some(0)) => AlignmentElementKind::WideningCurves {
            first: bits.bit_double()?,
            second: Some(bits.bit_double()?),
        },
        (274, Some(0)) => AlignmentElementKind::WideningCurves {
            first: bits.bit_double()?,
            second: None,
        },
        (275, Some(1)) => {
            let radii = [bits.bit_double()?, bits.bit_double()?, bits.bit_double()?];
            // The transition's length along the parent and a flag (1 on the
            // transition in, 0 on the one out).
            bits.bit_double()?;
            bits.bit()?;
            AlignmentElementKind::WideningCompoundReverse { radii }
        }
        (261, Some(162)) => {
            let shape = SpiralShape::from_code(bits.bit_long()?);
            AlignmentElementKind::LineSpiralInto {
                shape,
                start: point(bits)?,
                spiral: bits.bit_double()?,
            }
        }
        (266, Some(2)) => {
            let shape = SpiralShape::from_code(bits.bit_long()?);
            AlignmentElementKind::FloatingReverseSpiralsThrough {
                shape,
                spiral_out: bits.bit_double()?,
                spiral_in: bits.bit_double()?,
                through: point(bits)?,
                end: point(bits)?,
            }
        }
        (266, Some(1)) => {
            let shape = SpiralShape::from_code(bits.bit_long()?);
            AlignmentElementKind::FloatingSpiralSpiralCurve {
                shape,
                spiral_out: bits.bit_double()?,
                spiral_in: bits.bit_double()?,
                radius: bits.bit_double()?,
                end: point(bits)?,
            }
        }
        (267, Some(3)) => {
            let mut points = Vec::new();
            let sets = bits.bit_long()?;
            if !(1..=64).contains(&sets) {
                return None;
            }
            for _ in 0..sets {
                bits.bit_long()?;
                let count = bits.bit_long()?;
                if !(1..=4096).contains(&count) {
                    return None;
                }
                for _ in 0..count {
                    let p = point(bits)?;
                    // Sets share their joining point.
                    if points.last().is_none_or(|q: &Vector2| q.distance(&p) > 1e-9) {
                        points.push(p);
                    }
                }
            }
            AlignmentElementKind::Points { points }
        }
        // Long spiral groups from a stored TS (later releases): `BL n,
        // B first curve left, B`, the spiral lengths and radii, `RD TS`.
        (268 | 269, None) if long.is_some() => long?,
        (269, None) => {
            bits.bit_long()?;
            bits.bit_short()?;
            bits.bit_double()?;
            let mut values = [0.0; 6];
            for value in &mut values {
                *value = bits.bit_double()?;
            }
            AlignmentElementKind::FloatingReverseCurves {
                first: [values[0], values[1], values[2]],
                second: [values[3], values[4], values[5]],
                first_arc: bits.bit_double()?,
            }
        }
        (258, Some(46)) => {
            // A best-fit arc's regression record: a head of BS 0 and the
            // source-point count twice, then one record per point — the
            // point, the constant 1.0, its offset, its projection — and a
            // tail of a one-bit 0, BS -193, nine BS 256 markers, the
            // point's zero-based source index and BS 0. After the last
            // record: a 79-bit block, the fitted radius, and 162 bits to
            // the record's end. Both runs carry data (the Align-4 record's
            // runs hold unmapped regression values, not zeros), so they
            // are decoded as read and carried on the element.
            let head = bits.bit_short()?;
            let count = bits.bit_short()?;
            let again = bits.bit_short()?;
            if !(head == 0 && count == again && (1..=4096).contains(&count)) {
                return None;
            }
            let mut points = Vec::with_capacity(count as usize);
            let mut radius = None;
            let mut runs = None;
            for _ in 0..count {
                let x = bits.bit_double()?;
                let y = bits.bit_double()?;
                (bits.bit_double()? == 1.0).then_some(())?;
                let offset = bits.bit_double()?;
                let px = bits.bit_double()?;
                let py = bits.bit_double()?;
                points.push(BestFitPoint {
                    point: Vector2::new(x, y),
                    offset,
                    projection: Vector2::new(px, py),
                });
                let selector = bits.bits_value(2)?;
                if selector == 0b01 {
                    // The record's unmapped runs, carried as read (the
                    // corpus record holds data in both — not zeros — so a
                    // replay writes them back and the crate invents
                    // nothing).
                    let mut before_radius = String::with_capacity(79);
                    for _ in 0..79 {
                        before_radius.push(if bits.bits(1)? == 1 { '1' } else { '0' });
                    }
                    let fitted = bits.bit_double()?;
                    (fitted.is_finite() && fitted > 0.0).then_some(())?;
                    radius = Some(fitted);
                    let mut after_radius = String::with_capacity(162);
                    for _ in 0..162 {
                        after_radius.push(if bits.bits(1)? == 1 { '1' } else { '0' });
                    }
                    runs = Some((before_radius, after_radius));
                    break;
                }
                (selector == 0b00).then_some(())?;
                let low = bits.raw_short_byte()?;
                let high = bits.raw_short_byte()?;
                (i16::from_le_bytes([low, high]) == -193).then_some(())?;
                for _ in 0..9 {
                    (bits.bit_short()? == 256).then_some(())?;
                }
                bits.bit_short()?;
                (bits.bit_short()? == 0).then_some(())?;
            }
            let (Some(radius), Some((before_radius, after_radius))) = (radius, runs) else {
                return None;
            };
            AlignmentElementKind::BestFitArc { radius, points, before_radius, after_radius }
        }
        _ => AlignmentElementKind::Other {
            element_type,
            constraint,
        },
    };
    let positive = |v: f64| v.is_finite() && v > 0.0;
    let valid = match &kind {
        AlignmentElementKind::FloatingLine { length }
        | AlignmentElementKind::FloatingLineOnNext { length } => positive(*length),
        AlignmentElementKind::FloatingArc { radius, length, .. } => {
            positive(*radius) && positive(*length)
        }
        AlignmentElementKind::FreeArc { radius } => positive(*radius),
        AlignmentElementKind::FloatingArcToPoint { radius, end: p }
        | AlignmentElementKind::FloatingArcFromPoint { radius, start: p } => {
            positive(*radius) && p.x.is_finite() && p.y.is_finite()
        }
        AlignmentElementKind::Circle { center, radius, .. } => {
            positive(*radius) && center.x.is_finite() && center.y.is_finite()
        }
        AlignmentElementKind::Points { points } => {
            points.len() > 1 && points.iter().all(|p| p.x.is_finite() && p.y.is_finite())
        }
        AlignmentElementKind::FixedLine { start, end } => {
            [start.x, start.y, end.x, end.y].iter().all(|v| v.is_finite())
        }
        AlignmentElementKind::SpiralIn { length, radius, .. }
        | AlignmentElementKind::SpiralOut { radius, length, .. } => {
            positive(*radius) && positive(*length)
        }
        AlignmentElementKind::FreeSpiralCurveSpiral {
            spiral_in,
            radius,
            spiral_out,
            ..
        } => positive(*radius) && *spiral_in >= 0.0 && *spiral_out >= 0.0,
        AlignmentElementKind::FloatingSpiralCurve {
            spiral,
            radius,
            arc_length,
            ..
        }
        | AlignmentElementKind::FloatingCurveSpiral {
            radius,
            arc_length,
            spiral,
            ..
        } => positive(*radius) && *spiral >= 0.0 && *arc_length >= 0.0,
        AlignmentElementKind::FloatingSpiralSpiralCurve {
            spiral_out,
            spiral_in,
            radius,
            end,
            ..
        } => {
            positive(*radius)
                && *spiral_out >= 0.0
                && *spiral_in >= 0.0
                && end.x.is_finite()
                && end.y.is_finite()
        }
        AlignmentElementKind::FloatingReverseCurves {
            first,
            second,
            first_arc,
        } => positive(first[1]) && positive(second[1]) && *first_arc >= 0.0,
        AlignmentElementKind::BestFitArc { radius, points, before_radius, after_radius } => {
            positive(*radius)
                && before_radius.len() == 79
                && after_radius.len() == 162
                && points.iter().all(|p| {
                    p.point.x.is_finite()
                        && p.point.y.is_finite()
                        && p.offset.is_finite()
                        && p.projection.x.is_finite()
                        && p.projection.y.is_finite()
                })
        }
        _ => true,
    };
    valid.then_some(AlignmentElement {
        id,
        previous,
        next,
        kind,
    })
}

/// A long spiral group's TS layout; the reader is left after it.
fn long_group(bits: &mut Bits<'_>, reverse: bool) -> Option<AlignmentElementKind> {
    let from = bits.pos;
    let parsed = (|| {
        bits.bit_long()?;
        bits.bit_long()?;
        let first_left = bits.bit()?;
        bits.bit()?;
        let mut v = Vec::new();
        for _ in 0..if reverse { 6 } else { 5 } {
            v.push(bits.bit_double().filter(|x| x.is_finite() && *x > 0.0 && *x < 1e9)?);
        }
        let start = Vector2::new(bits.raw_double()?, bits.raw_double()?);
        let plausible = |x: f64| (x.is_normal() || x == 0.0) && x.abs() < 1e9;
        (plausible(start.x) && plausible(start.y)).then_some(())?;
        Some(if reverse {
            AlignmentElementKind::SpiralCurveGroup {
                start,
                spirals: vec![v[0], v[2], v[3], v[5]],
                radii: [v[1], v[4]],
                first_left,
                reverse,
            }
        } else {
            AlignmentElementKind::SpiralCurveGroup {
                start,
                spirals: vec![v[0], v[2], v[4]],
                radii: [v[1], v[3]],
                first_left,
                reverse,
            }
        })
    })();
    if parsed.is_none() {
        bits.pos = from;
    }
    parsed
}

/// An open circle's signed offset of its centre to the left of travel.
fn open_circle(element: Option<&&AlignmentElement>) -> Option<(Vector2, f64)> {
    match element.map(|e| &e.kind) {
        Some(AlignmentElementKind::Circle {
            center,
            radius,
            closed: false,
            clockwise,
            ..
        }) => Some((*center, if *clockwise { -radius } else { *radius })),
        _ => None,
    }
}

/// The line leaving `(c1, s1)` and arriving at `(c2, s2)` tangentially,
/// each a centre with its signed offset to the left of travel (0 for a
/// point).
fn tangent_line(c1: Vector2, s1: f64, c2: Vector2, s2: f64) -> Option<(Vector2, Vector2)> {
    let d = c2 - c1;
    let length = d.length();
    let ratio = (s2 - s1) / length;
    if length < 1e-12 || ratio.abs() > 1.0 {
        return None;
    }
    let u = direction(heading(d) - ratio.asin());
    let n = left(u);
    Some((c1 - n * s1, c2 - n * s2))
}

/// Lines next to an open circle, placed from the circle: a free line
/// between two open circles is their common tangent, a line to or from a
/// stored point the tangent through that point.
fn lines_at_open_circles(run: &[&AlignmentElement]) -> Vec<AlignmentElement> {
    run.iter()
        .enumerate()
        .map(|(i, e)| {
            let before = i.checked_sub(1).and_then(|j| run.get(j));
            let after = run.get(i + 1);
            let line = match &e.kind {
                AlignmentElementKind::FreeLine => open_circle(before)
                    .zip(open_circle(after))
                    .and_then(|((c1, s1), (c2, s2))| tangent_line(c1, s1, c2, s2)),
                AlignmentElementKind::FloatingLineTo { end } => {
                    open_circle(before).and_then(|(c, s)| tangent_line(c, s, *end, 0.0))
                }
                AlignmentElementKind::FloatingLineFrom { start } => {
                    open_circle(after).and_then(|(c, s)| tangent_line(*start, 0.0, c, s))
                }
                _ => None,
            };
            match line {
                Some((start, end)) => AlignmentElement {
                    kind: AlignmentElementKind::FixedLine { start, end },
                    ..(*e).clone()
                },
                None => (*e).clone(),
            }
        })
        .collect()
}

/// Elements in station order, one run per start element.
fn chains(elements: &[AlignmentElement]) -> Vec<Vec<&AlignmentElement>> {
    let by_id = |id: i16| elements.iter().find(|e| e.id == id);
    let mut seen = std::collections::HashSet::new();
    let mut out = Vec::new();
    // A run also starts after a previous element that was not decoded.
    let starts = elements
        .iter()
        .filter(|e| e.previous == 0 || by_id(e.previous).is_none());
    for first in starts {
        let mut run = Vec::new();
        let mut current = Some(first);
        while let Some(element) = current {
            if !seen.insert(element.id) {
                break;
            }
            run.push(element);
            current = by_id(element.next);
        }
        out.push(run);
    }
    out
}

const STEP: f64 = 1.0;
/// Three-point Gauss weights and nodes on a step.
const GAUSS3: [(f64, f64); 3] = [(5.0 / 18.0, 0.112_701_665_379_258_3), (8.0 / 18.0, 0.5), (5.0 / 18.0, 0.887_298_334_620_741_7)];
/// How far a solved element may miss the geometry it has to meet.
const TOLERANCE: f64 = 0.01;

fn cross(a: Vector2, b: Vector2) -> f64 {
    a.x * b.y - a.y * b.x
}

fn unit(v: Vector2) -> Option<Vector2> {
    let length = v.x.hypot(v.y);
    (length > 1e-12).then(|| Vector2::new(v.x / length, v.y / length))
}

fn heading(v: Vector2) -> f64 {
    v.y.atan2(v.x)
}

fn direction(h: f64) -> Vector2 {
    Vector2::new(h.cos(), h.sin())
}

fn normalize(angle: f64) -> f64 {
    (angle + PI).rem_euclid(TAU) - PI
}

fn intersect(p: Vector2, u: Vector2, q: Vector2, v: Vector2) -> Option<Vector2> {
    let den = cross(u, v);
    if den.abs() < 1e-12 {
        return None;
    }
    let t = cross(q - p, v) / den;
    Some(p + u * t)
}

thread_local! {
    /// Pieces `walk` produced while a run was solved: first and last point
    /// with what the element made them. Read back by [`pieces_by_kind`] so
    /// a piece's kind comes from its element, not from its points.
    static WALKED: std::cell::RefCell<Vec<(Vector2, Vector2, Piece, f64)>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// Notes what an element made of the points it solved (see [`WALKED`]),
/// with a curve's signed curvature (0 for the other kinds).
fn made(points: &[Vector2], kind: Piece, curvature: f64) {
    if let (Some(first), Some(last)) = (points.first(), points.last()) {
        WALKED.with(|w| w.borrow_mut().push((*first, *last, kind, curvature)));
    }
}

/// Moves the notes of points that were moved by `shift` with them.
fn shift_notes(points: &[Vector2], shift: Vector2) {
    WALKED.with(|w| {
        for note in w.borrow_mut().iter_mut() {
            if points.iter().any(|p| p.distance(&note.0) < 1e-12) && points.iter().any(|p| p.distance(&note.1) < 1e-12) {
                note.0 = note.0 + shift;
                note.1 = note.1 + shift;
            }
        }
    });
}

/// Points along a curve whose curvature changes linearly from `k0` to `k1`.
fn walk(start: Vector2, h: f64, k0: f64, k1: f64, length: f64) -> (Vec<Vector2>, f64) {
    let (points, end) = walk_points(start, h, k0, k1, length);
    let kind = if (k1 - k0).abs() > 1e-12 {
        Piece::Spiral
    } else if k0.abs() > 1e-12 {
        Piece::Curve
    } else {
        Piece::Line
    };
    made(&points, kind, if kind == Piece::Curve { k0 } else { 0.0 });
    (points, end)
}

fn walk_points(start: Vector2, h: f64, k0: f64, k1: f64, length: f64) -> (Vec<Vector2>, f64) {
    let n = ((length / STEP).ceil() as usize).clamp(2, 20000);
    let ds = length / n as f64;
    let mut points = Vec::with_capacity(n + 1);
    points.push(start);
    let mut p = start;
    let heading_at = |s: f64| h + k0 * s + (k1 - k0) * s * s / (2.0 * length);
    let spiral = (k1 - k0).abs() > 1e-12;
    for i in 0..n {
        let (s0, s1) = (i as f64 * ds, (i + 1) as f64 * ds);
        if spiral {
            // A spiral's step: its direction integrated (the chord along
            // the middle heading drifts 3e-4 over a 30 m spiral).
            for (w, t) in GAUSS3 {
                p = p + direction(heading_at(s0 + t * ds)) * (w * ds);
            }
        } else {
            // The chord of an arc's step is shorter than the step by sinc
            // of half its turn.
            let half = (heading_at(s1) - heading_at(s0)) / 2.0;
            let chord = if half.abs() < 1e-12 { ds } else { ds * half.sin() / half };
            p = p + direction(heading_at((s0 + s1) / 2.0)) * chord;
        }
        points.push(p);
    }
    (points, h + k0 * length + (k1 - k0) * length / 2.0)
}

fn curvature(radius: f64, clockwise: bool) -> f64 {
    if clockwise {
        -1.0 / radius
    } else {
        1.0 / radius
    }
}

/// Position, heading and curvature at the end of the solved geometry.
#[derive(Clone, Copy)]
struct State {
    point: Vector2,
    heading: f64,
    curvature: f64,
}

/// A line waiting for the element after it to say where it ends.
struct PendingLine {
    start: Vector2,
    direction: Vector2,
    end: Vector2,
}

/// Point and unit direction an element can aim at.
fn line_carrier(element: &AlignmentElement) -> Option<(Vector2, Vector2)> {
    match &element.kind {
        AlignmentElementKind::FixedLine { start, end } => Some((*start, unit(*end - *start)?)),
        AlignmentElementKind::SpiralIn {
            start, direction, ..
        } => Some((*start, unit(*direction)?)),
        _ => None,
    }
}

/// Pieces with curvature changing linearly, walked from `state`.
fn pieces(state: State, parts: &[(f64, f64, f64)]) -> (Vec<Vector2>, State) {
    let mut points = vec![state.point];
    let mut h = state.heading;
    let mut k = state.curvature;
    for &(k0, k1, length) in parts {
        if length > 1e-9 {
            let (q, end) = walk(*points.last().unwrap(), h, k0, k1, length);
            h = end;
            // Later parts repeat their first point: that marks the join.
            let skip = usize::from(points.len() == 1);
            points.extend(q.into_iter().skip(skip));
            k = k1;
        }
    }
    let point = *points.last().unwrap();
    (points, State { point, heading: h, curvature: k })
}

/// A part of a spiral of `shape` as its curvature away from the straight
/// and whether it rises to it. `None` for one between two curvatures, whose
/// form is only known for a clothoid, and where the shape has no geometry.
fn shaped_part(k0: f64, k1: f64, length: f64, shape: SpiralShape) -> Option<(f64, bool)> {
    let (k, inward) = if k0.abs() < 1e-12 {
        (k1, true)
    } else if k1.abs() < 1e-12 {
        (k0, false)
    } else {
        return None;
    };
    (k.is_finite() && shape.length_ok(length, 1.0 / k.abs())).then_some((k, inward))
}

/// As [`pieces`], with the parts of changing curvature of `shape`.
fn shaped_pieces(state: State, parts: &[(f64, f64, f64)], shape: SpiralShape) -> Option<(Vec<Vector2>, State)> {
    if shape == SpiralShape::Clothoid {
        return Some(pieces(state, parts));
    }
    shape.solved().then_some(())?;
    let (mut points, mut s) = (vec![state.point], state);
    for &(k0, k1, length) in parts {
        if length > 1e-9 {
            let (q, end) = if k0 == k1 {
                pieces(s, &[(k0, k1, length)])
            } else {
                let (k, inward) = shaped_part(k0, k1, length, shape)?;
                spiral(s, k, inward, length, shape)
            };
            // Later parts repeat their first point: that marks the join.
            let skip = usize::from(points.len() == 1);
            points.extend(q.into_iter().skip(skip));
            s = end;
        }
    }
    Some((points, s))
}

/// Solved polylines; a run breaks where an element cannot be solved.
pub(super) fn polylines(elements: &[AlignmentElement]) -> Vec<Vec<Vector2>> {
    let mut out = raw_polylines(elements);
    for points in &mut out {
        points.dedup_by(|a, b| a.distance(b) < 1e-9);
    }
    out
}

/// A point where one kind of piece hands over to another.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct GeometryPoint {
    pub point: Vector2,
    /// Distance from the start of the first solved run.
    pub distance: f64,
    /// `BP`, `PI`, `TS`, `SC`, `CS`, `ST`, `PC`, `PT`, `PCC`, `PRC`, `SPI`,
    /// `EP`.
    pub name: &'static str,
}

/// Kind of a solved alignment piece, the way an alignment style draws it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum AlignmentPiece {
    Line,
    Curve,
    Spiral,
}

use AlignmentPiece as Piece;

/// Whether two solved points are the same point, within `1e-9` of the
/// coordinate magnitude.
pub(crate) fn same_solved_point(a: Vector2, b: Vector2) -> bool {
    a.distance(&b) <= 1e-9 * (1.0 + a.x.abs().max(a.y.abs()))
}

/// `(start, end, kind)` index ranges of the pieces of a solved run. Every
/// solved piece repeats its first point at the join (see [`same_solved_point`]).
fn split_points(raw: &[Vector2]) -> Vec<(usize, usize)> {
    let mut joins = vec![0];
    for i in 1..raw.len() {
        if same_solved_point(raw[i - 1], raw[i]) {
            joins.push(i);
        }
    }
    joins.push(raw.len());
    joins.windows(2).filter(|w| w[1] > w[0] + 1).map(|w| (w[0], w[1])).collect()
}

/// Solved pieces of every run with their kind.
pub(super) fn pieces_by_kind(elements: &[AlignmentElement]) -> Vec<(Piece, Vec<Vector2>)> {
    pieces_with_curvature(elements).into_iter().map(|(kind, _, points)| (kind, points)).collect()
}

/// Solved pieces with the signed curvature a curve was solved with (0 for
/// lines and spirals).
pub(super) fn pieces_with_curvature(elements: &[AlignmentElement]) -> Vec<(Piece, f64, Vec<Vector2>)> {
    let (raw, pieces) = solved_pieces(elements);
    raw.iter()
        .zip(pieces)
        .flat_map(|(run, pieces)| pieces.into_iter().map(|(a, b, kind, k)| (kind, k, run[a..b].to_vec())).collect::<Vec<_>>())
        .collect()
}

/// The pieces of one solved run: the range of its points, their kind and
/// the signed curvature of a curve.
type RunPieces = Vec<(usize, usize, Piece, f64)>;

/// Solve the elements, then split each run into pieces whose kind is the
/// one their element made them (see [`WALKED`]); a piece no element
/// walked (a fixed or floating line, a moved copy) keeps the kind its
/// points show.
fn solved_pieces(elements: &[AlignmentElement]) -> (Vec<Vec<Vector2>>, Vec<RunPieces>) {
    let raw = raw_polylines(elements);
    let walked = WALKED.with(|w| std::mem::take(&mut *w.borrow_mut()));
    let same = same_solved_point;
    let pieces = raw
        .iter()
        .map(|run| {
            split_points(run)
                .into_iter()
                .map(|(a, b)| {
                    let points = &run[a..b];
                    let (first, last) = (points[0], points[points.len() - 1]);
                    // The solved end can be followed by the element's stored
                    // end, a hair away.
                    let before_last = points[points.len().saturating_sub(2)];
                    // Only lines are laid without a note: two points.
                    let (kind, curvature) = walked
                        .iter()
                        .find(|(f, l, _, _)| same(*f, first) && (same(*l, last) || same(*l, before_last)))
                        .map_or((Piece::Line, 0.0), |w| (w.2, w.3));
                    (a, b, kind, curvature)
                })
                .collect()
        })
        .collect();
    (raw, pieces)
}

/// Distance along a solved run to each of its points; a curve's chords
/// are measured along its arc.
fn run_distances(raw: &[Vector2], pieces: &[(usize, usize, Piece, f64)]) -> Vec<f64> {
    // A curve's chords are measured along its arc, at the radius its
    // element solved it with.
    let mut radius = vec![None; raw.len()];
    for &(a, b, kind, k) in pieces {
        if kind == Piece::Curve && k.abs() > 1e-12 {
            for r in &mut radius[a + 1..b] {
                *r = Some(1.0 / k.abs());
            }
        }
    }
    let mut distance_to = vec![0.0; raw.len()];
    for i in 1..raw.len() {
        let chord = raw[i].distance(&raw[i - 1]);
        let arc = radius[i].map_or(chord, |r: f64| 2.0 * r * (chord / (2.0 * r)).min(1.0).asin());
        distance_to[i] = distance_to[i - 1] + arc;
    }
    distance_to
}

/// Geometry points along the first solved run.
pub(super) fn geometry_points(elements: &[AlignmentElement]) -> Vec<GeometryPoint> {
    let (runs, pieces) = solved_pieces(elements);
    let (Some(raw), Some(pieces)) = (runs.into_iter().next(), pieces.into_iter().next()) else {
        return Vec::new();
    };
    let distance_to = run_distances(&raw, &pieces);
    let mut out = Vec::new();
    let mut push = |index: usize, name| {
        let index = index.min(raw.len() - 1);
        out.push(GeometryPoint {
            point: raw[index],
            distance: distance_to[index],
            name,
        })
    };
    if let Some(first) = pieces.first() {
        push(first.0, "BP");
    }
    for pair in pieces.windows(2) {
        // Curves turning opposite ways meet in a reverse curve.
        let (k0, k1) = (pair[0].3, pair[1].3);
        let name = match (pair[0].2, pair[1].2) {
            (Piece::Line, Piece::Spiral) => "TS",
            (Piece::Spiral, Piece::Curve) => "SC",
            (Piece::Curve, Piece::Spiral) => "CS",
            (Piece::Spiral, Piece::Line) => "ST",
            (Piece::Line, Piece::Curve) => "PC",
            (Piece::Curve, Piece::Line) => "PT",
            (Piece::Curve, Piece::Curve) if k0 * k1 < 0.0 => "PRC",
            (Piece::Curve, Piece::Curve) => "PCC",
            (Piece::Spiral, Piece::Spiral) => "SPI",
            (Piece::Line, Piece::Line) => "PI",
        };
        push(pair[1].0, name);
    }
    if let Some(last) = pieces.last() {
        push(last.1 - 1, "EP");
    }
    out
}

fn raw_polylines(elements: &[AlignmentElement]) -> Vec<Vec<Vector2>> {
    // Without it the notes of every alignment solved before stay, and each
    // curve fitted between two lines goes through all of them.
    WALKED.with(|w| w.borrow_mut().clear());
    let mut out = Vec::new();
    for run in chains(elements) {
        let placed = fixed_from_next(lines_at_open_circles(&run));
        let run: Vec<&AlignmentElement> = placed.iter().collect();
        solve_run(&run, &mut out);
    }
    out.retain(|points| points.len() > 1);
    out
}

/// Elements that float on the next one take their place from where the next
/// one starts, last first, as fixed lines and arcs.
fn fixed_from_next(mut run: Vec<AlignmentElement>) -> Vec<AlignmentElement> {
    for i in (0..run.len().saturating_sub(1)).rev() {
        let Some((end, h)) = start_of(run.get(i + 1)) else {
            continue;
        };
        let t = direction(h);
        let fixed = match run[i].kind {
            AlignmentElementKind::FloatingLineOnNext { length } => Some(AlignmentElementKind::FixedLine {
                start: end - t * length,
                end,
            }),
            AlignmentElementKind::FloatingArcOnNext { start } => arc_ending_along(start, end, t),
            _ => None,
        };
        if let Some(kind) = fixed {
            run[i].kind = kind;
        }
    }
    run
}

/// The arc from `start` to `end` that arrives along `t`.
fn arc_ending_along(start: Vector2, end: Vector2, t: Vector2) -> Option<AlignmentElementKind> {
    let n = Vector2::new(-t.y, t.x);
    let d = end - start;
    let across = 2.0 * n.dot(&d);
    if across.abs() < 1e-12 {
        return None;
    }
    let center = end + n * (-d.dot(&d) / across);
    let radius = center.distance(&end);
    let a0 = (start.y - center.y).atan2(start.x - center.x);
    let a1 = (end.y - center.y).atan2(end.x - center.x);
    let sweep = if cross(end - center, t) > 0.0 {
        (a1 - a0).rem_euclid(TAU)
    } else {
        -(a0 - a1).rem_euclid(TAU)
    };
    let am = a0 + sweep / 2.0;
    Some(AlignmentElementKind::FixedArc {
        start,
        mid: center + Vector2::new(am.cos(), am.sin()) * radius,
        end,
    })
}

/// Solve one chain of elements. Where an element cannot be solved exactly
/// the polyline ends and a new one starts at the next element that carries
/// its own position.
fn solve_run(run: &[&AlignmentElement], out: &mut Vec<Vec<Vector2>>) {
    let mut points: Vec<Vector2> = Vec::new();
    let mut state: Option<State> = None;
    let mut pending: Option<PendingLine> = None;
    let mut index = 0;
    while index < run.len() {
        let element = run[index];
        let next = run.get(index + 1).copied();
        index += 1;
        // Floating elements attach to a fixed line at its second point.
        let attach = |points: &mut Vec<Vector2>,
                      pending: &mut Option<PendingLine>,
                      state: &mut Option<State>| {
            if let Some(line) = pending.take() {
                points.push(line.start);
                points.push(line.end);
                *state = Some(State {
                    point: line.end,
                    heading: heading(line.direction),
                    curvature: 0.0,
                });
            }
        };
        // A line to a stored point starts where the element before ends.
        let from_end;
        let kind = match &element.kind {
            AlignmentElementKind::FloatingLineTo { end } => {
                attach(&mut points, &mut pending, &mut state);
                match state {
                    Some(s) => {
                        from_end = AlignmentElementKind::FixedLine { start: s.point, end: *end };
                        &from_end
                    }
                    None => &element.kind,
                }
            }
            kind => kind,
        };
        let solved: Option<(Vec<Vector2>, State)> = match kind {
            AlignmentElementKind::FixedLine { start, end } => {
                let Some(u) = unit(*end - *start) else {
                    continue;
                };
                if let Some(line) = pending.take() {
                    // Lines that already meet join where they meet; only lines
                    // apart join at their tangent intersection.
                    let joint = if line.end.distance(start) <= TOLERANCE {
                        line.end
                    } else {
                        intersect(line.start, line.direction, *start, u)
                            .filter(|x| x.distance(&line.end) < 1e4)
                            .unwrap_or(line.end)
                    };
                    points.push(line.start);
                    points.push(joint);
                    state = Some(State {
                        point: joint,
                        heading: heading(u),
                        curvature: 0.0,
                    });
                }
                let from = state.map_or(*start, |s| s.point);
                pending = Some(PendingLine {
                    start: from,
                    direction: u,
                    end: *end,
                });
                state = Some(State {
                    point: from,
                    heading: heading(u),
                    curvature: 0.0,
                });
                if next.is_none() {
                    points.push(from);
                    points.push(*end);
                    pending = None;
                }
                continue;
            }
            AlignmentElementKind::FloatingLine { length } => {
                attach(&mut points, &mut pending, &mut state);
                state.map(|s| pieces(s, &[(0.0, 0.0, *length)]))
            }
            AlignmentElementKind::FloatingArc {
                radius,
                length,
                clockwise,
            } => {
                attach(&mut points, &mut pending, &mut state);
                let k = curvature(*radius, *clockwise);
                state.map(|s| pieces(s, &[(k, k, *length)]))
            }
            AlignmentElementKind::SpiralOut {
                radius,
                length,
                clockwise,
                shape,
            } => {
                attach(&mut points, &mut pending, &mut state);
                let k = curvature(*radius, *clockwise);
                state.filter(|_| shape.solved()).map(|s| spiral(s, k, false, *length, *shape))
            }
            AlignmentElementKind::SpiralIn {
                start,
                direction: d,
                length,
                radius,
                clockwise,
                shape,
            } => {
                close(&mut points, &mut pending, *start);
                let begin = State {
                    point: *start,
                    heading: heading(*d),
                    curvature: 0.0,
                };
                shape.solved().then(|| spiral(begin, curvature(*radius, *clockwise), true, *length, *shape))
            }
            AlignmentElementKind::FixedArc { start, mid, end } => {
                close(&mut points, &mut pending, *start);
                // An arc fitted between this arc and the line after it ends
                // this arc where it leaves.
                let fillet = match next.map(|n| &n.kind) {
                    Some(AlignmentElementKind::FreeArc { radius }) => run
                        .get(index + 1)
                        .and_then(|after| line_carrier(after))
                        .and_then(|(b, v)| arc_then_fillet(*start, *mid, *end, *radius, b, v))
                        .map(|solved| (solved, 1)),
                    // A free line to the next fixed arc ends this arc where
                    // the line leaves and starts that arc where it arrives.
                    Some(AlignmentElementKind::FreeLine) => match run.get(index + 1).map(|after| &after.kind) {
                        Some(AlignmentElementKind::FixedArc { start: a2, mid: m2, end: e2 }) => {
                            arc_line_arc((*start, *mid, *end), (*a2, *m2, *e2)).map(|solved| (solved, 2))
                        }
                        _ => None,
                    },
                    // A group from this arc to the fixed arc after it leaves this
                    // arc where it is solved to.
                    Some(
                        group @ (AlignmentElementKind::FreeSpiralSpiralCurves { .. }
                        | AlignmentElementKind::FreeSpiralLineSpiralCurves { .. }),
                    ) => match run.get(index + 1).map(|after| &after.kind) {
                        Some(AlignmentElementKind::FixedArc { start: a2, mid: m2, end: e2 }) => {
                            // `A` is a clothoid's own parameter: a group stored
                            // by it is not solved with another shape.
                            let (shape, by_length) = match group {
                                AlignmentElementKind::FreeSpiralLineSpiralCurves { spirals, shape, .. } => (*shape, spirals.is_some()),
                                AlignmentElementKind::FreeSpiralSpiralCurves { shape, .. } => (*shape, false),
                                _ => (SpiralShape::Clothoid, false),
                            };
                            let parts = |k1: f64, k2: f64, value: f64| -> Option<Vec<(f64, f64, f64)>> {
                                (by_length || shape == SpiralShape::Clothoid).then_some(())?;
                                Some(match group {
                                    AlignmentElementKind::FreeSpiralSpiralCurves { ratio, .. } => {
                                        let a2 = value / ratio;
                                        vec![(k1, 0.0, value * value * k1.abs()), (0.0, k2, a2 * a2 * k2.abs())]
                                    }
                                    AlignmentElementKind::FreeSpiralLineSpiralCurves {
                                        spirals: Some((l1, l2)),
                                        ..
                                    } => vec![(k1, 0.0, *l1), (0.0, 0.0, value), (0.0, k2, *l2)],
                                    AlignmentElementKind::FreeSpiralLineSpiralCurves { line: Some(line), .. } => {
                                        let a = value * value;
                                        vec![(k1, 0.0, a * k1.abs()), (0.0, 0.0, *line), (0.0, k2, a * k2.abs())]
                                    }
                                    _ => return None,
                                })
                            };
                            let seeds: &[f64] = match group {
                                AlignmentElementKind::FreeSpiralLineSpiralCurves { spirals: Some(_), .. } => {
                                    &[0.0, 10.0, 100.0, 1000.0, 5000.0]
                                }
                                _ => &[10.0, 30.0, 100.0, 300.0, 1000.0, 3000.0],
                            };
                            between_circles((*start, *mid, *end), (*a2, *m2, *e2), parts, seeds, shape).and_then(
                                |(from, q, arrive)| {
                                    let (mut all, ..) = arc_to_point(arc_start_state(*start, *mid, *end), from.point)?;
                                    all.extend(q);
                                    let (rest, last, _) = arc_to_point(arrive, *e2)?;
                                    all.extend(rest);
                                    Some(((all, last), 2))
                                },
                            )
                        }
                        _ => None,
                    },
                    // Reverse spirals leaving this arc where they are solved to.
                    Some(
                        group @ (AlignmentElementKind::FloatingSpiralSpiralCurve { .. }
                        | AlignmentElementKind::FloatingReverseSpiralsThrough { .. }),
                    ) => {
                        let solved = match group {
                            AlignmentElementKind::FloatingSpiralSpiralCurve {
                                spiral_out,
                                spiral_in,
                                radius,
                                end: to,
                                shape,
                            } => reverse_from_circle((*start, *mid, *end), *spiral_out, *spiral_in, Some(*radius), *to, *to, *shape),
                            AlignmentElementKind::FloatingReverseSpiralsThrough {
                                spiral_out,
                                spiral_in,
                                through,
                                end: to,
                                shape,
                            } => reverse_from_circle((*start, *mid, *end), *spiral_out, *spiral_in, None, *through, *to, *shape),
                            _ => None,
                        };
                        solved.and_then(|(from, q, last)| {
                            let (mut all, ..) = arc_to_point(arc_start_state(*start, *mid, *end), from.point)?;
                            all.extend(q);
                            Some(((all, last), 1))
                        })
                    }
                    _ => None,
                };
                match fillet {
                    Some((solved, skip)) => {
                        index += skip;
                        Some(solved)
                    }
                    None => three_point_arc(*start, *mid, *end),
                }
            }
            AlignmentElementKind::FreeArc { radius } => {
                // Line, this arc, then a fixed arc: the fixed arc starts
                // where this one meets it.
                let fixed = next.and_then(|n| match &n.kind {
                    AlignmentElementKind::FixedArc { start, mid, end } => Some((*start, *mid, *end)),
                    _ => None,
                });
                match (pending.take(), fixed) {
                    (Some(line), Some((a, m, c))) => fillet_then_arc(&line, *radius, a, m, c).map(|(q, end)| {
                        index += 1;
                        points.push(line.start);
                        (q, end)
                    }),
                    (line, _) => {
                        pending = line;
                        fitted_curve(&mut points, &mut pending, state, next, 0.0, *radius, 0.0, SpiralShape::Clothoid)
                    }
                }
            }
            AlignmentElementKind::FloatingArcToPoint { radius, end } => {
                let carrier = match pending.as_ref() {
                    Some(line) => Some((line.start, line.direction)),
                    None => state.filter(|s| s.curvature.abs() < 1e-12).map(|s| (s.point, direction(s.heading))),
                };
                carrier.and_then(|(p, u)| arc_from_line_to_point(p, u, *radius, *end)).map(|(touch, q, end)| {
                    close(&mut points, &mut pending, touch);
                    (q, end)
                })
            }
            AlignmentElementKind::FreeSpiralCurveSpiral {
                spiral_in,
                radius,
                spiral_out,
                shape,
            } => fitted_curve(
                &mut points,
                &mut pending,
                state,
                next,
                *spiral_in,
                *radius,
                *spiral_out,
                *shape,
            ),
            AlignmentElementKind::FloatingSpiralCurve {
                spiral,
                radius,
                arc_length,
                clockwise,
                shape,
            } => {
                attach(&mut points, &mut pending, &mut state);
                let k = curvature(*radius, *clockwise);
                state.and_then(|s| shaped_pieces(s, &[(s.curvature, k, *spiral), (k, k, *arc_length)], *shape))
            }
            AlignmentElementKind::FloatingCurveSpiral { .. } => {
                attach(&mut points, &mut pending, &mut state);
                curve_spiral_to_next(element, next)
                    .filter(|(_, start, _)| {
                        state.is_some_and(|s| s.point.distance(&start.point) < TOLERANCE)
                    })
                    .map(|(q, _, end)| (q, end))
            }
            AlignmentElementKind::FreeSpiral { shape } => {
                attach(&mut points, &mut pending, &mut state);
                state.zip(next.and_then(line_carrier)).and_then(|(s, (b, v))| {
                    if s.curvature.abs() < 1e-12 {
                        return None;
                    }
                    let length = shape.length_for(normalize(heading(v) - s.heading), s.curvature);
                    (length > 0.0)
                        .then(|| shaped_pieces(s, &[(s.curvature, 0.0, length)], *shape))
                        .flatten()
                        .filter(|(_, end)| cross(end.point - b, v).abs() < TOLERANCE)
                })
            }
            AlignmentElementKind::FreeSpiralSpiralCurves { shape, .. }
            | AlignmentElementKind::FreeSpiralLineSpiralCurves { shape, .. } => {
                attach(&mut points, &mut pending, &mut state);
                // What the spiral-line-spiral has to arrive at: the start of a
                // curve-spiral built back from the line after it (solved
                // together with it), or the start of a fixed arc.
                let target = next.and_then(|n| match &n.kind {
                    AlignmentElementKind::FloatingCurveSpiral { .. } => {
                        let after = run.get(index + 1).copied();
                        curve_spiral_to_next(n, after).map(|(q, start, end)| (start, Some((q, end))))
                    }
                    AlignmentElementKind::FixedArc { start, mid, end } => {
                        Some((arc_start_state(*start, *mid, *end), None))
                    }
                    _ => None,
                });
                match (state, target) {
                    // Solved with spirals of free lengths, as clothoids only.
                    (Some(s), Some((begin, then))) if *shape == SpiralShape::Clothoid => {
                        spiral_line_spiral(s, begin).map(|(mut sls, sls_end)| match then {
                            Some((q, end)) => {
                                index += 1;
                                sls.extend(q);
                                (sls, end)
                            }
                            None => (sls, sls_end),
                        })
                    }
                    _ => None,
                }
            }
            AlignmentElementKind::FreeSpiralBetweenLines { length, incurve, shape } => {
                slide_between_lines(&mut points, &mut pending, next, *shape, |turn| {
                    let k = shape.curvature_for(turn, &[*length]);
                    vec![if *incurve { (0.0, k, *length) } else { (k, 0.0, *length) }]
                })
            }
            AlignmentElementKind::FreeSpiralSpiralLines { spiral_in, spiral_out, shape } => {
                slide_between_lines(&mut points, &mut pending, next, *shape, |turn| {
                    let k = shape.curvature_for(turn, &[*spiral_in, *spiral_out]);
                    vec![(0.0, k, *spiral_in), (k, 0.0, *spiral_out)]
                })
            }
            AlignmentElementKind::FloatingSpiralCurveTo { spiral, radius, end, shape } => line_from(&pending, state)
                .and_then(|(p, u)| spiral_curve_to(p, u, *spiral, *radius, *end, *shape))
                .map(|(start, q, end)| {
                    close(&mut points, &mut pending, start);
                    (q, end)
                }),
            AlignmentElementKind::FloatingSpiralLine { spiral, line, shape } => {
                attach(&mut points, &mut pending, &mut state);
                state.and_then(|s| shaped_pieces(s, &[(s.curvature, 0.0, *spiral), (0.0, 0.0, *line)], *shape))
            }
            AlignmentElementKind::CompoundSpiral {
                start,
                direction: d,
                start_radius,
                length,
                end_radius,
                clockwise,
                shape,
            } => {
                close(&mut points, &mut pending, *start);
                let (k0, k1) = (curvature(*start_radius, *clockwise), curvature(*end_radius, *clockwise));
                let begin = State {
                    point: *start,
                    heading: heading(*d),
                    curvature: k0,
                };
                shaped_pieces(begin, &[(k0, k1, *length)], *shape)
            }
            AlignmentElementKind::PlacedSpiral {
                end_radius,
                length,
                clockwise,
                shape,
            } => {
                attach(&mut points, &mut pending, &mut state);
                let k1 = if end_radius.is_finite() && *end_radius > 0.0 && *end_radius < 1e12 {
                    curvature(*end_radius, *clockwise)
                } else {
                    0.0
                };
                state.and_then(|s| shaped_pieces(s, &[(s.curvature, k1, *length)], *shape))
            }
            AlignmentElementKind::FreeArcThrough { through } => {
                let radius = pending
                    .as_ref()
                    .zip(next.and_then(line_carrier))
                    .and_then(|(line, (b, v))| fillet_radius_through(line.start, line.direction, b, v, *through));
                radius.and_then(|r| fitted_curve(&mut points, &mut pending, state, next, 0.0, r, 0.0, SpiralShape::Clothoid))
            }
            AlignmentElementKind::FloatingArcThrough { end } => {
                attach(&mut points, &mut pending, &mut state);
                state.and_then(|s| {
                    let w = *end - s.point;
                    let k = 2.0 * cross(direction(s.heading), w) / w.dot(&w);
                    arc_to_point(State { curvature: k, ..s }, *end).map(|(q, end, _)| (q, end))
                })
            }
            AlignmentElementKind::FloatingArcToDirection { end, direction: d } => line_from(&pending, state)
                .and_then(|(p, u)| arc_to_direction(p, u, *end, unit(*d)?))
                .and_then(|(touch, at)| {
                    close(&mut points, &mut pending, touch);
                    arc_to_point(at, *end).map(|(q, end, _)| (q, end))
                }),
            AlignmentElementKind::SpiralCurveGroup {
                start,
                spirals,
                radii,
                first_left,
                reverse,
            } => {
                let u = pending.as_ref().map(|line| line.direction);
                u.zip(next.and_then(line_carrier)).and_then(|(u, (b, v))| {
                    let k1 = if *first_left { 1.0 } else { -1.0 } / radii[0];
                    let k2 = if *reverse { -k1.signum() } else { k1.signum() } / radii[1];
                    let parts = |c1: f64, c2: f64| -> Vec<(f64, f64, f64)> {
                        if *reverse {
                            vec![
                                (0.0, k1, spirals[0]),
                                (k1, k1, c1),
                                (k1, 0.0, spirals[1]),
                                (0.0, k2, spirals[2]),
                                (k2, k2, c2),
                                (k2, 0.0, spirals[3]),
                            ]
                        } else {
                            vec![
                                (0.0, k1, spirals[0]),
                                (k1, k1, c1),
                                (k1, k2, spirals[1]),
                                (k2, k2, c2),
                                (k2, 0.0, spirals[2]),
                            ]
                        }
                    };
                    let begin = State {
                        point: *start,
                        heading: heading(u),
                        curvature: 0.0,
                    };
                    let seeds: Vec<(f64, f64)> = [1.0, 30.0, 300.0, 3000.0]
                        .iter()
                        .flat_map(|a| [1.0, 30.0, 300.0, 3000.0].map(|b| (*a, b)))
                        .collect();
                    let (c1, c2) = newton2(
                        |c1, c2| {
                            let end = end_of(begin, &parts(c1, c2));
                            Some((normalize(end.heading - heading(v)), cross(end.point - b, v)))
                        },
                        &seeds,
                    )
                    .into_iter()
                    .filter(|(c1, c2)| *c1 >= -1e-9 && *c2 >= -1e-9)
                    .min_by(|a, b| (a.0 + a.1).total_cmp(&(b.0 + b.1)))?;
                    close(&mut points, &mut pending, *start);
                    Some(pieces(begin, &parts(c1.max(0.0), c2.max(0.0))))
                })
            }
            AlignmentElementKind::LineSpiralInto { start, spiral, shape } => {
                // The line meets the curve shifted out by the spiral's
                // offset; the spiral starts its tangent offset before that.
                let circle = open_circle(next.as_ref()).or_else(|| match next.map(|n| &n.kind) {
                    Some(AlignmentElementKind::FixedArc { start: a, mid: m, end: c }) => {
                        let (center, k, _) = arc_circle(*a, *m, *c)?;
                        Some((center, 1.0 / k))
                    }
                    _ => None,
                });
                circle.and_then(|(center, signed)| {
                    let r = signed.abs();
                    let origin = State {
                        point: Vector2::new(0.0, 0.0),
                        heading: 0.0,
                        curvature: 0.0,
                    };
                    let local = shaped_end(origin, &[(0.0, 1.0 / r, *spiral)], *shape)?;
                    let theta = local.heading;
                    let shift = local.point.y - r * (1.0 - theta.cos());
                    let along = local.point.x - r * theta.sin();
                    let (_, foot) = tangent_line(*start, 0.0, center, signed.signum() * (r + shift))?;
                    let u = unit(foot - *start)?;
                    let ts = foot - u * along;
                    close(&mut points, &mut pending, *start);
                    let begin = State {
                        point: ts,
                        heading: heading(u),
                        curvature: 0.0,
                    };
                    let (mut q, end) = shaped_pieces(begin, &[(0.0, 1.0 / signed, *spiral)], *shape)?;
                    q.insert(0, *start);
                    Some((q, end))
                })
            }
            AlignmentElementKind::OffsetSpiral {
                point,
                direction: d,
                start_radius,
                length,
                end_radius,
                clockwise,
                offset,
                from,
                to,
                shape,
            } => parallel_spiral(*point, *d, *start_radius, *length, *end_radius, *clockwise, *offset, (*from, *to), shape.parent())
                .map(|(q, end)| {
                    close(&mut points, &mut pending, q[0]);
                    (q, end)
                }),
            AlignmentElementKind::WideningCurves { first, second } => {
                attach(&mut points, &mut pending, &mut state);
                state.zip(start_of(next)).and_then(|(s, (to, h))| {
                    widening_transition(s, to, h, |sign, turn, a, b| {
                        // The curve back turns by the rest of the heading change.
                        let back = a - sign * turn;
                        Some(match second {
                            Some(r2) => vec![(sign / first, sign / first, first * a), (0.0, 0.0, b), (-sign / r2, -sign / r2, r2 * back)],
                            None => {
                                (b > 0.0).then_some(())?;
                                vec![(sign / first, sign / first, first * a), (-sign / b, -sign / b, b * back)]
                            }
                        })
                    })
                })
            }
            AlignmentElementKind::ThreeCenteredArc { arcs } => {
                attach(&mut points, &mut pending, &mut state);
                state.zip(start_of(next)).and_then(|(s, (to, h))| {
                    let (u, v) = (direction(s.heading), direction(h));
                    let across = cross(u, v);
                    // The way the direction turns, or towards the next start
                    // when the directions are parallel.
                    let sign = if across.abs() > 1e-12 { across.signum() } else { cross(u, to - s.point).signum() };
                    let mut total = sign * across.atan2(u.dot(&v));
                    if total <= 0.0 {
                        total += TAU;
                    }
                    let [(r1, l1), (r2, l2), (r3, l3)] = *arcs;
                    let middle = if l2 > 0.0 { l2 } else { r2 * (total - l1 / r1 - l3 / r3) };
                    (middle >= 0.0 && r1 > 0.0 && r2 > 0.0 && r3 > 0.0).then(|| {
                        pieces(
                            s,
                            &[(sign / r1, sign / r1, l1), (sign / r2, sign / r2, middle), (sign / r3, sign / r3, l3)],
                        )
                    })
                })
            }
            AlignmentElementKind::WideningCompoundReverse { radii: [r1, r2, r3] } => {
                attach(&mut points, &mut pending, &mut state);
                state.zip(start_of(next)).and_then(|(s, (to, h))| {
                    widening_transition(s, to, h, |sign, turn, a, b| {
                        let back = a + b / r2 - sign * turn;
                        Some(vec![(sign / r1, sign / r1, r1 * a), (sign / r2, sign / r2, b), (-sign / r3, -sign / r3, r3 * back)])
                    })
                })
            }
            // Elements floating on the next one are placed before the walk
            // when the next one carries its start; otherwise unsolved.
            AlignmentElementKind::FloatingReverseSpiralsThrough { .. }
            | AlignmentElementKind::FloatingLineTo { .. }
            | AlignmentElementKind::FloatingLineFrom { .. }
            | AlignmentElementKind::FloatingLineOnNext { .. }
            | AlignmentElementKind::FloatingArcOnNext { .. } => None,
            AlignmentElementKind::FloatingSpiralSpiralCurve {
                spiral_out,
                spiral_in,
                radius,
                end,
                shape,
            } => {
                attach(&mut points, &mut pending, &mut state);
                state.and_then(|s| {
                    let (out_points, at_zero) = shaped_pieces(s, &[(s.curvature, 0.0, *spiral_out)], *shape)?;
                    // The reverse curve's turn is the one that reaches `end`.
                    [1.0, -1.0]
                        .into_iter()
                        .filter_map(|sign| {
                            let k = sign / radius;
                            let (in_points, at_arc) = shaped_pieces(at_zero, &[(0.0, k, *spiral_in)], *shape)?;
                            let (arc, arc_end, miss) = arc_to_point(at_arc, *end)?;
                            let mut all = out_points.clone();
                            all.extend(in_points);
                            all.extend(arc);
                            Some((miss, all, arc_end))
                        })
                        .min_by(|a, b| a.0.total_cmp(&b.0))
                        .filter(|(miss, _, _)| *miss < TOLERANCE)
                        .map(|(_, all, end)| (all, end))
                })
            }
            AlignmentElementKind::FloatingReverseCurves {
                first,
                second,
                first_arc,
            } => {
                attach(&mut points, &mut pending, &mut state);
                state
                    .zip(next.and_then(line_carrier))
                    .and_then(|(s, carrier)| reverse_curves(s, carrier, *first, *second, *first_arc))
            }
            AlignmentElementKind::FloatingArcFromPoint { radius, start } => {
                close(&mut points, &mut pending, *start);
                // Solved backwards: an arc leaving the next line against its
                // direction and reaching the start point, then reversed.
                next.and_then(line_carrier).and_then(|(b, v)| {
                    let back = Vector2::new(-v.x, -v.y);
                    let (touch, mut q, _) = arc_from_line_to_point_any(b, back, *radius, *start)?;
                    q.reverse();
                    Some((
                        q,
                        State {
                            point: touch,
                            heading: heading(v),
                            curvature: 0.0,
                        },
                    ))
                })
            }
            AlignmentElementKind::Circle {
                center,
                radius,
                closed: false,
                clockwise,
                ..
            } => {
                // From where the line before leaves off to where the line after
                // starts; a half circle on a side with no line.
                let into = pending.as_ref().map(|line| line.end).or(state.map(|s| s.point));
                let out = next.and_then(line_carrier).map(|(p, _)| p);
                let half = |p: Vector2| *center * 2.0 - p;
                into.or(out.map(half)).and_then(|from| {
                    let to = out.unwrap_or_else(|| half(from));
                    close(&mut points, &mut pending, from);
                    let k = curvature(*radius, *clockwise);
                    let a = heading(from - *center) + if *clockwise { -PI / 2.0 } else { PI / 2.0 };
                    let at = State {
                        point: from,
                        heading: a,
                        curvature: k,
                    };
                    arc_to_point(at, to).map(|(q, end, _)| (q, end))
                })
            }
            AlignmentElementKind::Circle { center, radius, start, .. } => {
                // ponytail: a circle stored by centre and radius keeps no
                // start; it is drawn from its west point, which only moves
                // where its stations begin.
                let from = start.unwrap_or(Vector2::new(center.x - radius, center.y));
                close(&mut points, &mut pending, from);
                let a0 = (from.y - center.y).atan2(from.x - center.x);
                let n = ((TAU * radius / STEP).ceil() as usize).clamp(16, 20000);
                let q: Vec<Vector2> = (0..=n)
                    .map(|j| *center + direction(a0 + TAU * j as f64 / n as f64) * *radius)
                    .collect();
                made(&q, Piece::Curve, 1.0 / radius);
                Some((
                    q,
                    State {
                        point: from,
                        heading: a0 + PI / 2.0,
                        curvature: 1.0 / radius,
                    },
                ))
            }
            AlignmentElementKind::Points { points: q } => {
                close(&mut points, &mut pending, q[0]);
                // The record stores the points joined straight.
                made(q, Piece::Line, 0.0);
                let n = q.len();
                Some((
                    q.clone(),
                    State {
                        point: q[n - 1],
                        heading: heading(q[n - 1] - q[n - 2]),
                        curvature: 0.0,
                    },
                ))
            }
            // Solved with the fixed arc before it; on its own it has no
            // position. A best-fit arc carries its regression, not its
            // solved geometry.
            AlignmentElementKind::FreeLine
            | AlignmentElementKind::BestFitArc { .. }
            | AlignmentElementKind::Other { .. } => None,
        };
        match solved {
            Some((q, end)) => {
                // A piece that starts off the previous end still joins it.
                if let (Some(&last), Some(&first)) = (points.last(), q.first()) {
                    if last.distance(&first) >= 1e-9 {
                        points.push(first);
                    }
                }
                points.extend(q);
                state = Some(end);
            }
            None => {
                // Not solvable here: end this polyline, restart at the next
                // element that carries its own position.
                if let Some(line) = pending.take() {
                    points.push(line.start);
                    points.push(line.end);
                }
                out.push(std::mem::take(&mut points));
                state = None;
            }
        }
    }
    if let Some(line) = pending.take() {
        points.push(line.start);
        points.push(line.end);
    }
    out.push(points);
}

fn close(points: &mut Vec<Vector2>, pending: &mut Option<PendingLine>, end: Vector2) {
    if let Some(line) = pending.take() {
        points.push(line.start);
        points.push(end);
    }
}

/// Where a floating spiral-spiral-curve that ends an alignment leaves the
/// circle it continues (through `from`, turning `ccw`): the sweep from
/// `from`, in the circle's own direction, whose tail — spiralling
/// `spiral_out` out of the circle's curvature, reversing into
/// `curve_radius` over `spiral_in` — ends its final arc on `end`. A
/// sweep's final arc is the one curve of the chain still free, so the
/// sweep solves where its arc's circle passes through `end`; the smallest
/// sweep in `(0, TAU)` is the design's (the live oracle's recorded
/// junction is the short way round). `None` when no sweep reaches.
#[expect(clippy::too_many_arguments, reason = "one argument per parameter of the geometry it computes")]
pub(super) fn reverse_curve_leave(
    center: Vector2,
    radius: f64,
    ccw: bool,
    from: Vector2,
    spiral_out: f64,
    spiral_in: f64,
    curve_radius: f64,
    end: Vector2,
) -> Option<f64> {
    let dir = if ccw { 1.0 } else { -1.0 };
    let k_fit = dir / radius;
    let k_tail = -dir / curve_radius;
    let a0 = (from.y - center.y).atan2(from.x - center.x);
    let h0 = a0 + dir * std::f64::consts::FRAC_PI_2;
    let normal = |h: f64, k: f64| direction(h + if k > 0.0 { std::f64::consts::FRAC_PI_2 } else { -std::f64::consts::FRAC_PI_2 });
    // How far `end` lies off the final arc's circle at this sweep (signed
    // so a sign change is a root).
    let miss = |sweep: f64| -> Option<f64> {
        let a = a0 + dir * sweep;
        let point = Vector2::new(center.x + radius * a.cos(), center.y + radius * a.sin());
        let (_, at_zero) = pieces(State { point, heading: h0 + dir * sweep, curvature: k_fit }, &[(k_fit, 0.0, spiral_out)]);
        let (_, sc) = pieces(at_zero, &[(0.0, k_tail, spiral_in)]);
        let c2 = sc.point + normal(sc.heading, k_tail) * curve_radius;
        Some(end.distance(&c2) - curve_radius)
    };
    const STEPS: usize = 2048;
    let mut previous = miss(1e-9)?;
    for i in 1..=STEPS {
        let sweep = TAU * i as f64 / STEPS as f64;
        let current = miss(sweep)?;
        if previous * current <= 0.0 {
            let (mut lo, mut hi) = (sweep - TAU / STEPS as f64, sweep);
            for _ in 0..80 {
                let mid = 0.5 * (lo + hi);
                if miss(lo)? * miss(mid)? <= 0.0 {
                    hi = mid;
                } else {
                    lo = mid;
                }
            }
            return Some(0.5 * (lo + hi));
        }
        previous = current;
    }
    None
}

pub(super) fn circle(a: Vector2, b: Vector2, c: Vector2) -> Option<(Vector2, f64, bool)> {
    let d = 2.0 * (a.x * (b.y - c.y) + b.x * (c.y - a.y) + c.x * (a.y - b.y));
    if d.abs() < 1e-12 {
        return None;
    }
    let sq = |p: Vector2| p.x * p.x + p.y * p.y;
    let center = Vector2::new(
        (sq(a) * (b.y - c.y) + sq(b) * (c.y - a.y) + sq(c) * (a.y - b.y)) / d,
        (sq(a) * (c.x - b.x) + sq(b) * (a.x - c.x) + sq(c) * (b.x - a.x)) / d,
    );
    Some((center, a.distance(&center), cross(b - a, c - b) > 0.0))
}

fn arc_start_state(a: Vector2, b: Vector2, c: Vector2) -> State {
    let (center, radius, ccw) = circle(a, b, c).unwrap_or((a, 1.0, true));
    let angle = (a.y - center.y).atan2(a.x - center.x);
    State {
        point: a,
        heading: angle + if ccw { PI / 2.0 } else { -PI / 2.0 },
        curvature: if ccw { 1.0 / radius } else { -1.0 / radius },
    }
}

fn three_point_arc(a: Vector2, b: Vector2, c: Vector2) -> Option<(Vec<Vector2>, State)> {
    let (center, radius, ccw) = circle(a, b, c)?;
    let a0 = (a.y - center.y).atan2(a.x - center.x);
    let a1 = (c.y - center.y).atan2(c.x - center.x);
    let sweep = if ccw {
        (a1 - a0).rem_euclid(TAU)
    } else {
        -(a0 - a1).rem_euclid(TAU)
    };
    let n = ((sweep.abs() * radius / STEP).ceil() as usize).clamp(2, 20000);
    let points: Vec<Vector2> = (0..=n)
        .map(|j| {
            let angle = a0 + sweep * j as f64 / n as f64;
            center + direction(angle) * radius
        })
        .collect();
    let end = State {
        point: *points.last().unwrap(),
        heading: a0 + sweep + if ccw { PI / 2.0 } else { -PI / 2.0 },
        curvature: if ccw { 1.0 / radius } else { -1.0 / radius },
    };
    made(&points, Piece::Curve, end.curvature);
    Some((points, end))
}

/// A spiral of `shape` from `s`: curvature rising from zero to `k`
/// (`inward`), or falling from `k` to zero.
fn spiral(s: State, k: f64, inward: bool, length: f64, shape: SpiralShape) -> (Vec<Vector2>, State) {
    if shape == SpiralShape::Clothoid {
        let (k0, k1) = if inward { (s.curvature, k) } else { (k, 0.0) };
        return pieces(s, &[(k0, k1, length)]);
    }
    let Some(integral) = shape.along() else {
        return offset_spiral(s, k, inward, length, shape);
    };
    // The shapes are symmetric about mid-length, so falling curvature is
    // `k (1 - f(t))`.
    let heading_at = |d: f64| {
        let t = d / length;
        if inward {
            s.heading + k * length * integral(t)
        } else {
            s.heading + k * d - k * length * integral(t)
        }
    };
    let n = ((length / STEP).ceil() as usize).clamp(2, 20000);
    let ds = length / n as f64;
    let mut points = Vec::with_capacity(n + 1);
    let mut p = s.point;
    points.push(p);
    for i in 0..n {
        for (w, t) in GAUSS3 {
            p = p + direction(heading_at((i as f64 + t) * ds)) * (w * ds);
        }
        points.push(p);
    }
    let end = State {
        point: p,
        heading: heading_at(length),
        curvature: if inward { k } else { 0.0 },
    };
    made(&points, Piece::Spiral, 0.0);
    (points, end)
}

/// Spirals given as a tangent offset `y(x)` from the tangent at their
/// zero-curvature end, out to `x = X`.
fn offset_spiral(s: State, k: f64, inward: bool, length: f64, shape: SpiralShape) -> (Vec<Vector2>, State) {
    let (x_end, offset, slope) = offset_curve(shape, length, 1.0 / k.abs());
    let turn = k.signum();
    let n = ((length / STEP).ceil() as usize).clamp(2, 20000);
    // Local points from the zero-curvature end, turning `turn`.
    let local: Vec<Vector2> = (0..=n)
        .map(|i| {
            let x = x_end * i as f64 / n as f64;
            Vector2::new(x, turn * offset(x))
        })
        .collect();
    let end_angle = turn * slope(x_end).atan();
    let place = |points: Vec<Vector2>, origin: Vector2, from: Vector2, rotate: f64| -> Vec<Vector2> {
        let (c, si) = (rotate.cos(), rotate.sin());
        points
            .into_iter()
            .map(|q| {
                let d = q - from;
                origin + Vector2::new(d.x * c - d.y * si, d.x * si + d.y * c)
            })
            .collect()
    };
    if inward {
        let points = place(local, s.point, Vector2::new(0.0, 0.0), s.heading);
        let end = State {
            point: *points.last().unwrap(),
            heading: s.heading + end_angle,
            curvature: k,
        };
        made(&points, Piece::Spiral, 0.0);
        (points, end)
    } else {
        // Travelled backwards from its curved end: the same curve turning
        // the other way, reversed.
        let mirrored: Vec<Vector2> = local.iter().rev().map(|q| Vector2::new(q.x, -q.y)).collect();
        let from = mirrored[0];
        // Direction of travel at the curved end, leaving towards x = 0:
        // back along the mirrored curve's tangent there.
        let leave = PI - end_angle;
        let points = place(mirrored, s.point, from, s.heading - leave);
        let end = State {
            point: *points.last().unwrap(),
            heading: s.heading - leave + PI,
            curvature: 0.0,
        };
        made(&points, Piece::Spiral, 0.0);
        (points, end)
    }
}

/// Two fixed arcs joined by a line tangent to both, each travelled in its
/// own direction: the first up to where the line leaves it, the line, then
/// the second from where the line arrives.
fn arc_line_arc(first: (Vector2, Vector2, Vector2), second: (Vector2, Vector2, Vector2)) -> Option<(Vec<Vector2>, State)> {
    let (c1, r1, ccw1) = circle(first.0, first.1, first.2)?;
    let (c2, r2, ccw2) = circle(second.0, second.1, second.2)?;
    let side = |ccw: bool| if ccw { 1.0 } else { -1.0 };
    let (s1, s2) = (side(ccw1), side(ccw2));
    // Each centre sits `s r` along the line's left normal n from its
    // tangent point, so n . (c2 - c1) = s2 r2 - s1 r1, and the line runs
    // from the first arc towards the second.
    let d = c2 - c1;
    let length = d.x.hypot(d.y);
    let u = unit(d)?;
    let c = (s2 * r2 - s1 * r1) / length;
    if c.abs() > 1.0 {
        return None;
    }
    let n = u * c + left(u) * (1.0 - c * c).sqrt();
    let leave = c1 - n * (s1 * r1);
    let arrive = c2 - n * (s2 * r2);
    let (mut q, at_leave, miss) = arc_to_point(arc_start_state(first.0, first.1, first.2), leave)?;
    (miss < TOLERANCE).then_some(())?;
    q.extend([leave, arrive]);
    let k2 = s2 / r2;
    let line_heading = heading(arrive - leave);
    let (rest, end, miss) = arc_to_point(
        State {
            point: arrive,
            heading: line_heading,
            curvature: k2,
        },
        second.2,
    )?;
    (miss < TOLERANCE && normalize(line_heading - at_leave.heading).abs() < 1e-6).then_some(())?;
    // The join repeats its point, as between any two elements.
    q.extend(rest);
    Some((q, end))
}

/// Left normal of a unit direction.
fn left(u: Vector2) -> Vector2 {
    Vector2::new(-u.y, u.x)
}

/// Arc of `radius` leaving the line `(p, u)` at or after `p` and passing
/// through `end`; the shorter of the arcs that do. Returns where it leaves
/// the line, its points and its end state.
fn arc_from_line_to_point(p: Vector2, u: Vector2, radius: f64, end: Vector2) -> Option<(Vector2, Vec<Vector2>, State)> {
    arc_leaving_line(p, u, radius, end, true)
}

/// As [`arc_from_line_to_point`], leaving the line anywhere along it.
fn arc_from_line_to_point_any(p: Vector2, u: Vector2, radius: f64, end: Vector2) -> Option<(Vector2, Vec<Vector2>, State)> {
    arc_leaving_line(p, u, radius, end, false)
}

fn arc_leaving_line(p: Vector2, u: Vector2, radius: f64, end: Vector2, after_p: bool) -> Option<(Vector2, Vec<Vector2>, State)> {
    let mut best: Option<(f64, Vector2, f64)> = None;
    for sign in [1.0, -1.0] {
        let n = left(u) * sign;
        // |p + t u + r n - end| = r
        let a = p + n * radius - end;
        let b = a.x * u.x + a.y * u.y;
        let disc = b * b - (a.x * a.x + a.y * a.y - radius * radius);
        if disc < 0.0 {
            continue;
        }
        for t in [-b - disc.sqrt(), -b + disc.sqrt()] {
            if after_p && t < -TOLERANCE {
                continue;
            }
            let touch = p + u * t;
            let center = touch + n * radius;
            let a0 = (touch.y - center.y).atan2(touch.x - center.x);
            let a1 = (end.y - center.y).atan2(end.x - center.x);
            let sweep = if sign > 0.0 { (a1 - a0).rem_euclid(TAU) } else { (a0 - a1).rem_euclid(TAU) };
            if best.is_none_or(|(s, _, _)| sweep < s) {
                best = Some((sweep, touch, sign));
            }
        }
    }
    let (sweep, touch, sign) = best?;
    let k = sign / radius;
    let (q, end) = pieces(
        State {
            point: touch,
            heading: heading(u),
            curvature: k,
        },
        &[(k, k, sweep * radius)],
    );
    Some((touch, q, end))
}

/// Arc of `radius` from the line `(p, u)` onto the circle `(center, r)`
/// travelled `ccw`, arriving along it. Of the arcs that do, the one whose
/// ends lie nearest `near_line` and `near_circle`. Returns where it leaves
/// the line, where it meets the circle, and its curvature.
#[expect(clippy::too_many_arguments, reason = "one argument per parameter of the geometry it computes: the line, the circle, the fillet radius and the two nearest-end hints")]
fn fillet_line_circle(
    p: Vector2,
    u: Vector2,
    center: Vector2,
    r: f64,
    ccw: bool,
    radius: f64,
    near_line: Vector2,
    near_circle: Vector2,
) -> Option<(Vector2, Vector2, f64)> {
    let mut best: Option<(f64, Vector2, Vector2, f64)> = None;
    let along = |x: Vector2, c: Vector2, turn: f64| left((x - c) * (1.0 / x.distance(&c))) * turn;
    for sign in [1.0, -1.0] {
        let n = left(u) * sign;
        for d in [r + radius, (r - radius).abs()] {
            // |p + r n + t u - center| = d
            let a = p + n * radius - center;
            let b = a.x * u.x + a.y * u.y;
            let disc = b * b - (a.x * a.x + a.y * a.y - d * d);
            if disc < 0.0 || d < 1e-12 {
                continue;
            }
            for t in [-b - disc.sqrt(), -b + disc.sqrt()] {
                let fc = p + n * radius + u * t;
                let off = fc - center;
                let len = off.x.hypot(off.y);
                if len < 1e-12 {
                    continue;
                }
                let outward = off * (1.0 / len);
                // The tangent point lies on the circle, on the fillet's side
                // unless the fillet holds the circle inside it.
                let meet = if radius > r && (len - (radius - r)).abs() < 1e-6 {
                    center - outward * r
                } else {
                    center + outward * r
                };
                let fillet = along(meet, fc, sign);
                let circle = along(meet, center, if ccw { 1.0 } else { -1.0 });
                if fillet.x * circle.x + fillet.y * circle.y < 1.0 - 1e-6 {
                    continue;
                }
                let touch = p + u * t;
                let miss = touch.distance(&near_line) + meet.distance(&near_circle);
                if best.is_none_or(|(m, ..)| miss < m) {
                    best = Some((miss, touch, meet, sign / radius));
                }
            }
        }
    }
    best.map(|(_, touch, meet, k)| (touch, meet, k))
}

/// A line, an arc fitted to a fixed arc `a, m, c`, then that arc from where
/// the two meet. The points start where the fitted arc leaves the line.
fn fillet_then_arc(line: &PendingLine, radius: f64, a: Vector2, m: Vector2, c: Vector2) -> Option<(Vec<Vector2>, State)> {
    let (center, r, ccw) = circle(a, m, c)?;
    let (touch, meet, k) = fillet_line_circle(line.start, line.direction, center, r, ccw, radius, line.end, a)?;
    let (mut q, at_meet, miss) = arc_to_point(
        State {
            point: touch,
            heading: heading(line.direction),
            curvature: k,
        },
        meet,
    )?;
    (miss < TOLERANCE).then_some(())?;
    let k2 = if ccw { 1.0 / r } else { -1.0 / r };
    let (rest, end, miss) = arc_to_point(State { curvature: k2, ..at_meet }, c)?;
    (miss < TOLERANCE).then_some(())?;
    // The join repeats its point, as between any two elements.
    q.extend(rest);
    Some((q, end))
}

/// A fixed arc `a, m, c` up to where an arc of `radius` leaves it, then
/// that arc onto the line `(b, v)`.
fn arc_then_fillet(a: Vector2, m: Vector2, c: Vector2, radius: f64, b: Vector2, v: Vector2) -> Option<(Vec<Vector2>, State)> {
    let (center, r, ccw) = circle(a, m, c)?;
    // Solved backwards: from the line, against its direction, onto the
    // circle travelled the other way.
    let back = Vector2::new(-v.x, -v.y);
    let (touch, meet, k) = fillet_line_circle(b, back, center, r, !ccw, radius, b, c)?;
    let (mut q, at_meet, miss) = arc_to_point(arc_start_state(a, m, c), meet)?;
    (miss < TOLERANCE).then_some(())?;
    let (rest, end, miss) = arc_to_point(State { curvature: -k, ..at_meet }, touch)?;
    (miss < TOLERANCE).then_some(())?;
    // The join repeats its point, as between any two elements.
    q.extend(rest);
    Some((q, State { heading: heading(v), curvature: 0.0, ..end }))
}

/// Arc continuing `state` to `end`, with how far `end` lies off its circle.
fn arc_to_point(state: State, end: Vector2) -> Option<(Vec<Vector2>, State, f64)> {
    let k = state.curvature;
    if k.abs() < 1e-12 {
        return None;
    }
    let radius = 1.0 / k.abs();
    let normal = direction(state.heading + if k > 0.0 { PI / 2.0 } else { -PI / 2.0 });
    let center = state.point + normal * radius;
    let miss = (end.distance(&center) - radius).abs();
    let a0 = (state.point.y - center.y).atan2(state.point.x - center.x);
    let a1 = (end.y - center.y).atan2(end.x - center.x);
    let sweep = if k > 0.0 {
        (a1 - a0).rem_euclid(TAU)
    } else {
        (a0 - a1).rem_euclid(TAU)
    };
    let (points, end_state) = pieces(state, &[(k, k, sweep * radius)]);
    Some((points, end_state, miss))
}

/// Backward construction of a curve-spiral ending at the first point of the
/// element after it; returns its forward points, start state and end state.
fn curve_spiral_to_next(
    element: &AlignmentElement,
    after: Option<&AlignmentElement>,
) -> Option<(Vec<Vector2>, State, State)> {
    let AlignmentElementKind::FloatingCurveSpiral {
        radius,
        arc_length,
        spiral,
        clockwise,
        shape,
    } = &element.kind
    else {
        return None;
    };
    let (anchor, v) = line_carrier(after?)?;
    let k = curvature(*radius, *clockwise);
    // Walking backwards mirrors the turn.
    let back = State {
        point: anchor,
        heading: heading(v) + PI,
        curvature: 0.0,
    };
    let (mut q, back_end) = shaped_pieces(back, &[(0.0, -k, *spiral), (-k, -k, *arc_length)], *shape)?;
    q.reverse();
    let start = State {
        point: back_end.point,
        heading: back_end.heading + PI,
        curvature: k,
    };
    let end = State {
        point: anchor,
        heading: heading(v),
        curvature: 0.0,
    };
    Some((q, start, end))
}

/// Spiral-line-spiral from `from` (curvature to zero), a line, and a spiral
/// up to `to`'s curvature arriving at `to`.
fn spiral_line_spiral(from: State, to: State) -> Option<(Vec<Vector2>, State)> {
    let (k1, k2) = (from.curvature, to.curvature);
    if k2.abs() < 1e-12 {
        return None;
    }
    let turn = normalize(to.heading - from.heading);
    // Heading: k1 a / 2 + k2 b / 2 = turn.
    let b_of = |a: f64| (turn - k1 * a / 2.0) * 2.0 / k2;
    let end_of = |a: f64, l: f64| {
        pieces(from, &[(k1, 0.0, a), (0.0, 0.0, l), (0.0, k2, b_of(a))]).1.point
    };
    let mut best: Option<(f64, f64, f64)> = None;
    for &a0 in &[50.0, 100.0, 250.0, 500.0, 1000.0] {
        for &l0 in &[0.0, 50.0, 200.0, 1000.0] {
            let (mut a, mut l) = (a0, l0);
            for _ in 0..50 {
                let f = end_of(a, l) - to.point;
                let e = 1e-4;
                let fa = (end_of(a + e, l) - to.point - f) * (1.0 / e);
                let fl = (end_of(a, l + e) - to.point - f) * (1.0 / e);
                let det = fa.x * fl.y - fl.x * fa.y;
                if det.abs() < 1e-12 {
                    break;
                }
                let da = (fl.y * f.x - fl.x * f.y) / det;
                let dl = (-fa.y * f.x + fa.x * f.y) / det;
                a -= da;
                l -= dl;
                if da.abs() + dl.abs() < 1e-9 {
                    break;
                }
            }
            let miss = end_of(a, l).distance(&to.point);
            let b = b_of(a);
            if a >= -1e-6 && l >= -1e-6 && b >= -1e-6 && miss < TOLERANCE
                && best.is_none_or(|(_, _, m)| miss < m)
            {
                best = Some((a.max(0.0), l.max(0.0), miss));
            }
        }
    }
    let (a, l, _) = best?;
    Some(pieces(from, &[(k1, 0.0, a), (0.0, 0.0, l), (0.0, k2, b_of(a))]))
}

/// Spiral-curve-spiral fitted between the pending line (or the solved end)
/// and the next element's line.
#[expect(clippy::too_many_arguments, reason = "the solver's walk state (points, pending line, solved end, next element) and the spiral-curve-spiral's own parameters")]
fn fitted_curve(
    points: &mut Vec<Vector2>,
    pending: &mut Option<PendingLine>,
    state: Option<State>,
    next: Option<&AlignmentElement>,
    spiral_in: f64,
    radius: f64,
    spiral_out: f64,
    shape: SpiralShape,
) -> Option<(Vec<Vector2>, State)> {
    let (b, v) = line_carrier(next?)?;
    // The shape's turn is asked for below.
    let fits = |length: f64| length <= 1e-9 || shape.length_ok(length, radius);
    (fits(spiral_in) && fits(spiral_out)).then_some(())?;
    if let Some(line) = pending.as_ref() {
        // Between two lines: slide along the first until the curve ends on
        // the second.
        let u = line.direction;
        let pi = intersect(line.start, u, b, v)?;
        let delta = normalize(heading(v) - heading(u));
        let k = delta.signum() / radius;
        let arc = radius * (delta.abs() - (shape.turn(spiral_in, k) + shape.turn(spiral_out, k)).abs());
        if arc < -1e-9 {
            return None;
        }
        let origin = State {
            point: Vector2::new(0.0, 0.0),
            heading: heading(u),
            curvature: 0.0,
        };
        let (q, end) = shaped_pieces(origin, &[(0.0, k, spiral_in), (k, k, arc.max(0.0)), (k, 0.0, spiral_out)], shape)?;
        let slide = cross(pi + end.point - b, v) / cross(u, v);
        let ts = pi - u * slide;
        let line = pending.take()?;
        points.push(line.start);
        points.push(ts);
        shift_notes(&q, ts);
        let q: Vec<Vector2> = q.into_iter().map(|p| ts + p).collect();
        let end = State {
            point: *q.last().unwrap(),
            ..end
        };
        return Some((q, end));
    }
    // After a curve: compound spiral from its curvature, arc, spiral out;
    // the arc takes up the remaining turn and must end on the line.
    let s = state?;
    let turn = normalize(heading(v) - s.heading);
    [1.0, -1.0]
        .into_iter()
        .filter_map(|sign| {
            let k = sign / radius;
            // A compound spiral in is a clothoid; `shaped_pieces` refuses others.
            let into = if s.curvature.abs() < 1e-12 { shape.turn(spiral_in, k) } else { (s.curvature + k) * spiral_in / 2.0 };
            let arc = (turn - into - shape.turn(spiral_out, k)) / k;
            (arc >= -1e-9).then(|| shaped_pieces(s, &[(s.curvature, k, spiral_in), (k, k, arc.max(0.0)), (k, 0.0, spiral_out)], shape))?
        })
        .find(|(_, end)| cross(end.point - b, v).abs() < TOLERANCE)
}

/// Spiral-curve-spiral and a reverse one from `s` to the line `(b, v)`.
fn reverse_curves(
    s: State,
    (b, v): (Vector2, Vector2),
    first: [f64; 3],
    second: [f64; 3],
    first_arc: f64,
) -> Option<(Vec<Vector2>, State)> {
    let turn = normalize(heading(v) - s.heading);
    let mut best: Option<(f64, (Vec<Vector2>, State))> = None;
    for s1 in [1.0, -1.0] {
        for s2 in [1.0, -1.0] {
            let k1 = s1 / first[1];
            let k2 = s2 / second[1];
            let spirals = k1 * (first[0] + first[2]) / 2.0 + k2 * (second[0] + second[2]) / 2.0;
            let second_arc = (turn - spirals - k1 * first_arc) / k2;
            if second_arc < -1e-9 {
                continue;
            }
            let solved = pieces(
                s,
                &[
                    (0.0, k1, first[0]),
                    (k1, k1, first_arc),
                    (k1, 0.0, first[2]),
                    (0.0, k2, second[0]),
                    (k2, k2, second_arc.max(0.0)),
                    (k2, 0.0, second[2]),
                ],
            );
            let miss = cross(solved.1.point - b, v).abs();
            if miss < TOLERANCE && best.as_ref().is_none_or(|(m, _)| miss < *m) {
                best = Some((miss, solved));
            }
        }
    }
    best.map(|(_, solved)| solved)
}

/// Where an alignment's reference point lies and its station: the element
/// holding it (by id), the fraction of that element's length before it and
/// the station it carries. Measured (acadrust#1347): an alignment whose
/// reference point was not moved keeps element 1, fraction 0 and station 0;
/// one moved to 64 along its 128-long fixed line (id 1) with station 1000
/// keeps 1, 0.5 and 1000, and Civil 3D gives it a start station of
/// `1000 - 0.5 * 128` less the length walked before that element. Seen on
/// lines only: on an arc or a spiral the fraction is not checked.
#[derive(Debug, Clone, Copy, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct AlignmentReference {
    pub element: i32,
    pub fraction: f64,
    pub station: f64,
}

pub(super) fn reference(data: &[u8], start: usize, end: usize) -> Option<AlignmentReference> {
    section2(data, start, end).map(|s| s.reference)
}

/// The reference point's station: read from section 2 (see [`section2`]).
/// It is the start's only while the reference point sits where the walk
/// starts (see [`AlignmentReference`]).
pub(super) fn start_station(data: &[u8], start: usize, end: usize) -> f64 {
    if let Some(s) = section2(data, start, end) {
        return s.start_station;
    }
    0.0
}

/// The track gauge of a rail alignment (0 for the other types).
pub(super) fn track_gauge(data: &[u8], start: usize, end: usize) -> Option<f64> {
    section2(data, start, end).map(|s| s.gauge)
}

/// Design Criteria and Constraint Editing check boxes of Alignment
/// Properties.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct AlignmentCriteria {
    pub criteria_based_design: bool,
    pub design_criteria_file: bool,
    pub design_check_set: bool,
    /// Always perform implied tangency constraint swapping.
    pub swap_tangency: bool,
    /// Lock all parameter constraints (the lock new elements get).
    pub lock_parameters: bool,
    /// Check for tangency between elements.
    pub check_tangency: bool,
}

/// The check boxes: after the start station (see [`start_station`]) one
/// bit, then criteria-based design, criteria file, check set, tangency
/// swapping, parameter lock and tangency check.
pub(super) fn criteria(data: &[u8], start: usize, end: usize) -> Option<AlignmentCriteria> {
    let mut bits = Bits::new(data, section2(data, start, end)?.criteria_at, end);
    bits.bit()?;
    Some(AlignmentCriteria {
        criteria_based_design: bits.bit()?,
        design_criteria_file: bits.bit()?,
        design_check_set: bits.bit()?,
        swap_tangency: bits.bit()?,
        lock_parameters: bits.bit()?,
        check_tangency: bits.bit()?,
    })
}

/// A station equation: past `raw` (the station the alignment would have
/// there) stations run on from `ahead`, up or down.
#[derive(Debug, Clone, Copy, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct StationEquation {
    pub raw: f64,
    /// Station back, as stored (derived from the equation before).
    pub back: f64,
    pub ahead: f64,
    pub increasing: bool,
}

/// A design speed from `station` on.
#[derive(Debug, Clone, Copy, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct DesignSpeed {
    pub station: f64,
    pub speed: f64,
}

/// The station Civil 3D shows at a raw station, after the equations.
pub fn display_station(equations: &[StationEquation], raw: f64) -> f64 {
    equations
        .iter()
        .rev()
        .find(|e| raw >= e.raw)
        .map_or(raw, |e| if e.increasing { e.ahead + (raw - e.raw) } else { e.ahead - (raw - e.raw) })
}

/// A station anchor of an alignment: a station other objects tie to by
/// its identifier (a profile's start, an offset alignment's region ends,
/// a corridor region locked to the geometry, the alignment's own design
/// speeds), with the element it lies on as the alignment held it then.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct AlignmentAnchor {
    pub id: [u8; 16],
    /// 1 in every sample.
    pub flag: bool,
    /// What ties to it: 32763 or 32765 a profile, 6 an offset alignment's
    /// region end, 2 an offset alignment's own start (its design speed),
    /// 582 a corridor region locked to the geometry.
    pub kind: i32,
    /// 0 in every sample.
    pub value: f64,
    pub station: f64,
    /// Distance from the element's start to the station, and from the
    /// station to the element's end.
    pub along: f64,
    pub remaining: f64,
    /// The element the station lies on and the elements before and after
    /// it (0: none).
    pub element: i32,
    pub previous: i32,
    pub next: i32,
    /// The element's start and end and the point at the station.
    pub element_start: Vector2,
    pub element_end: Vector2,
    pub point: Vector2,
}

/// The interval block at `pos`:
///
/// ```text
/// BL profiles, BL profile views, BL sample line groups, BL n,
/// n x { GUID, B, BL kind, BD value, BD station, BD along, BD remaining,
///       BL element, BL previous, BL next, 2RD element start,
///       2RD element end, 2RD point }
/// ```
///
/// Returns the anchors, the three counts and the bit after the block.
pub(super) fn anchors_at(data: &[u8], pos: usize, end: usize) -> Option<(Vec<AlignmentAnchor>, [i32; 3], usize)> {
    let mut bits = Bits::new(data, pos, end);
    let counts = [bits.bit_long()?, bits.bit_long()?, bits.bit_long()?];
    let k = usize::try_from(bits.bit_long()?).ok()?;
    // An anchor takes at least 529 bits.
    (k <= end.saturating_sub(bits.pos) / 529).then_some(())?;
    let mut anchors = Vec::with_capacity(k);
    for _ in 0..k {
        let id = guid(&mut bits)?;
        let flag = bits.bit()?;
        let kind = bits.bit_long()?;
        let [value, station, along, remaining] = [bits.bit_double()?, bits.bit_double()?, bits.bit_double()?, bits.bit_double()?];
        let [element, previous, next] = [bits.bit_long()?, bits.bit_long()?, bits.bit_long()?];
        let mut point = || Some(Vector2::new(bits.raw_double()?, bits.raw_double()?));
        let (element_start, element_end, at) = (point()?, point()?, point()?);
        anchors.push(AlignmentAnchor {
            id,
            flag,
            kind,
            value,
            station,
            along,
            remaining,
            element,
            previous,
            next,
            element_start,
            element_end,
            point: at,
        });
    }
    (bits.pos < end).then_some((anchors, counts, bits.pos))
}

/// The end of the interval block at `pos` (see [`anchors_at`]).
fn interval_block_end(data: &[u8], pos: usize, end: usize) -> Option<usize> {
    anchors_at(data, pos, end).map(|(_, _, pos)| pos)
}

/// The anchors of the record whose interval block is followed by its
/// equations, speeds and type (see [`post_cache_starts`]).
pub(super) fn anchors(data: &[u8], start: usize, end: usize) -> Option<Vec<AlignmentAnchor>> {
    anchors_at(data, anchor_block(data, start, end)?, end).map(|(anchors, _, _)| anchors)
}

/// Where the interval block [`anchors`] reads starts: the one the type is
/// read after, else (a type block this crate does not read) the one whose
/// anchors all lie on an element and that the equations and speeds follow.
fn anchor_block(data: &[u8], start: usize, end: usize) -> Option<usize> {
    let starts = post_cache_starts_at(data, start, end)?;
    let lies = |a: &AlignmentAnchor| a.flag && a.element > 0 && [a.along, a.remaining].iter().all(|v| v.is_finite() && *v >= -1e-6);
    let typed = starts.iter().find(|(_, pos)| typed_at(data, *pos, end, f64::MIN, f64::MAX, true).is_some());
    typed
        .or_else(|| {
            starts.iter().find(|(block, pos)| {
                post_cache_at(data, *pos, end, f64::MIN, f64::MAX, true).is_some()
                    && anchors_at(data, *block, end).is_some_and(|(anchors, _, _)| !anchors.is_empty() && anchors.iter().all(lies))
            })
        })
        .map(|(block, _)| *block)
}

/// Where the anchors' count is, how many there are, where the first one is
/// and the bit after the last.
pub(super) fn anchor_span(data: &[u8], start: usize, end: usize) -> Option<(usize, i32, usize, usize)> {
    let block = anchor_block(data, start, end)?;
    let after = interval_block_end(data, block, end)?;
    let mut bits = Bits::new(data, block, end);
    for _ in 0..3 {
        bits.bit_long()?;
    }
    let at = bits.pos;
    let n = bits.bit_long()?;
    Some((at, n, bits.pos, after))
}

/// Where the station equations start, read field by field: the element
/// list (see [`section2`]), the last record's tail, then the interval block
///
/// ```text
/// BL, BL, BL, BL n, n x { GUID, B, BL kind, BD, BD station,
///     BD distance, BD length, BL element, BL before, BL after, 6 RD }
/// ```
///
/// A free arc last has two tail forms; both positions are returned and the
/// lists after them settle which one holds.
fn post_cache_starts(data: &[u8], start: usize, end: usize) -> Option<Vec<usize>> {
    post_cache_starts_at(data, start, end).map(|at| at.into_iter().map(|(_, pos)| pos).collect())
}

/// [`post_cache_starts`] with the interval block's start before each.
fn post_cache_starts_at(data: &[u8], start: usize, end: usize) -> Option<Vec<(usize, usize)>> {
    let count_at = section2(data, start, end)?.count_at;
    let mut bits = Bits::new(data, count_at, end);
    let n = usize::try_from(bits.bit_long()?).ok().filter(|n| *n < 10_000)?;
    let intervals = |pos: usize| interval_block_end(data, pos, end).map(|after| (pos, after));
    if n == 0 {
        return intervals(bits.pos).map(|at| vec![at]);
    }
    let mut at = bits.pos;
    for _ in 1..n {
        at = record_at(data, at, end, false)?.1;
    }
    let (element, body_end) = record_at(data, at, end, true)?;
    let ends: Vec<(usize, usize)> = tails(&element.kind)
        .iter()
        .filter_map(|tail| {
            let mut b = Bits::new(data, body_end, end);
            tail(&mut b).then_some(b.pos).and_then(intervals)
        })
        .collect();
    (!ends.is_empty()).then_some(ends)
}

/// The station equations and design speeds after an alignment's
/// intervals: `BL k`, `k x { '00' 0xBE 0x04, BD raw, GUID, BD back,
/// BD ahead, B increasing }`, then `BL 1, BL n`,
/// `n x { BL 1, BD station, BD speed, GUID }`. Stations lie within
/// `first..=last`.
// ponytail: found by probing for a position where both lists read; read
// the interval block before them once its layout is mapped here.
pub(super) fn equations_and_speeds(
    data: &[u8],
    start: usize,
    end: usize,
    first: f64,
    last: f64,
) -> Option<(Vec<StationEquation>, Vec<DesignSpeed>)> {
    post_cache_starts(data, start, end)?
        .into_iter()
        .find_map(|pos| post_cache_at(data, pos, end, first, last, true))
        .map(|(equations, speeds, _)| (equations, speeds))
}

/// The station equations and design speeds read at `pos`, and the bit
/// after the speeds. `empty` also accepts a table with neither (an
/// alignment whose start station was changed), which alone is too weak a
/// pattern to search for.
fn post_cache_at(
    data: &[u8],
    pos: usize,
    end: usize,
    first: f64,
    last: f64,
    empty: bool,
) -> Option<(Vec<StationEquation>, Vec<DesignSpeed>, usize)> {
    let slack = 1e-3 * (last - first).abs().max(1.0);
    let fits = |v: f64| v.is_finite() && v >= first - slack && v <= last + slack;
    let read = |pos: usize| -> Option<(Vec<StationEquation>, Vec<DesignSpeed>, usize)> {
        let mut bits = Bits::new(data, pos, end);
        let k = bits.bit_long()?;
        if !(0..=64).contains(&k) {
            return None;
        }
        let mut equations = Vec::new();
        for _ in 0..k {
            (bits.bits_value(2)? == 0 && bits.raw_short_byte()? == 0xBE && bits.raw_short_byte()? == 0x04).then_some(())?;
            let raw = bits.bit_double().filter(|v| fits(*v))?;
            bits.pos += 128;
            let back = bits.bit_double().filter(|v| v.is_finite() && v.abs() < 1e8)?;
            let ahead = bits.bit_double().filter(|v| v.is_finite() && v.abs() < 1e8)?;
            let increasing = bits.bit()?;
            equations.push(StationEquation {
                raw,
                back,
                ahead,
                increasing,
            });
        }
        (bits.bit_long()? == 1).then_some(())?;
        let n = bits.bit_long()?;
        if !(0..=256).contains(&n) || (k == 0 && n == 0 && !empty) {
            return None;
        }
        let mut speeds = Vec::new();
        for _ in 0..n {
            (bits.bit_long()? == 1).then_some(())?;
            // A speed keeps its station when the start station moves later,
            // so it may lie before the start.
            let station = bits.bit_double().filter(|v| fits(*v) || (*v < first && *v >= first - (last - first) - slack))?;
            // An offset alignment made from its parent stores a speed of 0.
            let speed = bits.bit_double().filter(|v| (0.0..1000.0).contains(v))?;
            bits.pos += 128;
            if bits.pos > end {
                return None;
            }
            speeds.push(DesignSpeed { station, speed });
        }
        let ordered = |a: &[f64]| a.windows(2).all(|w| w[0] <= w[1]);
        (ordered(&equations.iter().map(|e| e.raw).collect::<Vec<_>>())
            && ordered(&speeds.iter().map(|s| s.station).collect::<Vec<_>>()))
        .then_some((equations, speeds, bits.pos))
    };
    read(pos)
}

/// The station equations and the design speeds, each with the identifier
/// of the anchor it ties to.
type AnchoredEquationsAndSpeeds = (Vec<(StationEquation, [u8; 16])>, Vec<(DesignSpeed, [u8; 16])>);

/// [`equations_and_speeds`] with the identifiers of the anchors they tie
/// to (see [`anchors`]).
pub(super) fn equations_and_speeds_with_ids(data: &[u8], start: usize, end: usize, first: f64, last: f64) -> Option<AnchoredEquationsAndSpeeds> {
    let at = post_cache_starts(data, start, end)?.into_iter().find(|pos| post_cache_at(data, *pos, end, first, last, true).is_some())?;
    let mut bits = Bits::new(data, at, end);
    let k = bits.bit_long()?;
    (0..=1000).contains(&k).then_some(())?;
    let mut equations = Vec::new();
    for _ in 0..k {
        (bits.bits_value(2)? == 0 && bits.raw_short_byte()? == 0xBE && bits.raw_short_byte()? == 0x04).then_some(())?;
        let raw = bits.bit_double()?;
        let id = guid(&mut bits)?;
        let (back, ahead) = (bits.bit_double()?, bits.bit_double()?);
        equations.push((StationEquation { raw, back, ahead, increasing: bits.bit()? }, id));
    }
    (bits.bit_long()? == 1).then_some(())?;
    let n = bits.bit_long()?;
    (0..=1000).contains(&n).then_some(())?;
    let mut speeds = Vec::new();
    for _ in 0..n {
        (bits.bit_long()? == 1).then_some(())?;
        let (station, speed) = (bits.bit_double()?, bits.bit_double()?);
        speeds.push((DesignSpeed { station, speed }, guid(&mut bits)?));
    }
    Some((equations, speeds))
}

/// A critical station of a superelevation curve as stored: its kind (1
/// begin normal crown, 2 begin normal shoulder, 3 begin full super,
/// 4 end full super, 5 end normal shoulder, 6 end normal crown, 7 level
/// crown, 8 low shoulder match, 9 reverse crown, 10 manual), its station
/// from the curve's start (from its end in the ending attainment region),
/// the region and the cross slopes of the left outside lane, left inside
/// lane, right outside lane, right inside lane, then the same four
/// shoulders.
#[derive(Debug, Clone, Copy, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct CriticalStationData {
    pub kind: i32,
    pub offset: f64,
    pub ending: bool,
    pub slopes: [f64; 8],
}

/// A superelevation curve as stored: the curve element it covers and its
/// critical stations.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct SuperelevationCurveData {
    pub element: i16,
    pub stations: Vec<CriticalStationData>,
}

/// The cross segments of a superelevation block in record order: (side 1
/// left 2 right, 0 outside 1 inside, 1 lane 2 shoulder).
pub(super) const SUPERELEVATION_SEGMENTS: [(i32, i32, i32); 8] = [(1, 0, 1), (1, 1, 1), (2, 0, 1), (2, 1, 1), (1, 0, 2), (1, 1, 2), (2, 0, 2), (2, 1, 2)];

/// Kind of a manual critical station.
pub(super) const MANUAL_STATION: i32 = 10;

/// The settings block a superelevation curve with a manual critical
/// station holds (582 bits, the same in every sample: SE08, SM1 to SM3,
/// SM5, SM6).
pub(super) const MANUAL_SETTINGS: (usize, &str) = (582, "00418000002070000004300000010c0000004300000060c00000083000028408cb5781daf15c4a8408cb5781daf15c48070c000001c30000000000000000000c000000000000005300");

/// Whether the next bits are `run` (`(length, hex digits)`), read past it.
pub(super) fn bits_are(bits: &mut Bits<'_>, run: (usize, &str)) -> Option<bool> {
    let mut same = true;
    for i in 0..run.0 {
        let digit = run.1.as_bytes().get(i / 4).and_then(|c| (*c as char).to_digit(16))?;
        same &= bits.bit()? == (digit >> (3 - i % 4) & 1 == 1);
    }
    Some(same)
}

/// The superelevation curves of a block of the plain form this crate
/// writes (see the writer's `write_superelevation`): no curve settings
/// but a manual station's, one unit per critical station and per cross
/// segment with a slope each, the standard lane table. `None` for any
/// other block.
fn plain_superelevation(bits: &mut Bits<'_>) -> Option<Vec<SuperelevationCurveData>> {
    let node = |bits: &mut Bits<'_>| -> Option<i16> {
        let v = [bits.bit_long()?, bits.bit_long()?, bits.bit_long()?, bits.bit_long()?];
        (v[0] == v[2] && v[1] == -1 && v[3] == -1).then_some(())?;
        i16::try_from(v[0]).ok()
    };
    (!bits.bit()?).then_some(())?;
    let n = bits.bit_long()?;
    (1..=1000).contains(&n).then_some(())?;
    (!bits.bit()?).then_some(())?;
    let mut elements = Vec::new();
    for i in 0..n {
        elements.push(node(bits)?);
        (bits.bit_long()? == 0 && !bits.bit()?).then_some(())?;
        if i + 1 == n {
            (bits.bit_long()? == n).then_some(())?;
        }
        (!bits.bit()?).then_some(())?;
    }
    let mut curves = Vec::new();
    for (i, element) in elements.into_iter().enumerate() {
        (node(bits)? == element && !bits.bit()? && node(bits)? == element).then_some(())?;
        // A curve with a manual station holds the settings block.
        (!bits.bit()?).then_some(())?;
        let settings = bits.bit()?;
        if settings {
            bits_are(bits, MANUAL_SETTINGS)?.then_some(())?;
        }
        (bits.bits_value(5)? == 0b00010 && bits.bits_value(5)? == 0b10000).then_some(())?;
        (bits.bit_long()? == 0).then_some(())?;
        let k = bits.bit_long()?;
        (0..=1000).contains(&k).then_some(())?;
        let mut stations = Vec::new();
        for _ in 0..k {
            let fields = |bits: &mut Bits<'_>| -> Option<(i32, f64, bool)> {
                let kind = bits.bit_long()?;
                let offset = bits.bit_double()?;
                let region = bits.bit_double()?;
                (!bits.bit()? && (region == 0.0 || region == 1.0)).then_some((kind, offset, region == 1.0))
            };
            (bits.bit_long()? == 3).then_some(())?;
            let (kind, offset, ending) = fields(bits)?;
            (node(bits)? == element && bits.bit_long()? == 8).then_some(())?;
            let mut slopes = [0.0; 8];
            for (segment, slope) in SUPERELEVATION_SEGMENTS.iter().zip(&mut slopes) {
                ([bits.bit_long()?, bits.bit_long()?, bits.bit_long()?] == [segment.0, segment.1, segment.2] && bits.bit_long()? == 3).then_some(())?;
                (fields(bits)? == (kind, offset, ending) && node(bits)? == element && bits.bit_long()? == 0).then_some(())?;
                *slope = bits.bit_double()?;
            }
            stations.push(CriticalStationData { kind, offset, ending, slopes });
        }
        (bits.bit_long()? == 0).then_some(())?;
        if i + 1 < n as usize {
            (!bits.bit()?).then_some(())?;
        }
        (settings == stations.iter().any(|s| s.kind == MANUAL_STATION)).then_some(())?;
        curves.push(SuperelevationCurveData { element, stations });
    }
    for pair in SUPERELEVATION_SEGMENTS.chunks(2) {
        (bits.bit_long()? == 2).then_some(())?;
        for s in pair {
            ([bits.bit_long()?, bits.bit_long()?, bits.bit_long()?] == [s.0, s.1, s.2]).then_some(())?;
        }
    }
    for (i, s) in SUPERELEVATION_SEGMENTS.iter().enumerate() {
        let tail = |bits: &mut Bits<'_>| -> Option<()> {
            (bits.bit_long()? == 0 && bits.bit_long()? == 0 && bits.bit_double()? == 0.5 && bits.bit_double()? == 1.0).then_some(())?;
            (!bits.bit()? && bits.bit_long()? == -1 && bits.bit()? && !bits.bit()? && bits.bit_long()? == -1).then_some(())
        };
        let head = bits.bit_long()?;
        (if i == 0 { head == 8 } else { head == 0 && bits.bit_double()? == 0.0 }).then_some(())?;
        ([bits.bit_long()?, bits.bit_long()?, bits.bit_long()?, bits.bit_long()?] == [s.0, s.1, s.2, 1]).then_some(())?;
        tail(bits)?;
        (bits.bit_long()? == 0 && bits.bit_double()? == 0.0 && bits.bit_long()? == 2).then_some(())?;
        tail(bits)?;
    }
    (bits.bit_long()? == 0 && bits.bit_long()? == 0 && bits.bit_long()? == 8).then_some(())?;
    for _ in 0..24 {
        bits.bit_long()?;
    }
    Some(curves)
}

/// The superelevation curves of an alignment record: the plain form this
/// crate writes (see [`plain_superelevation`]) or, when that does not
/// fit, the application's own form (see [`real_superelevation`]); an
/// empty list when the record has no block.
pub(super) fn superelevation_curves(data: &[u8], start: usize, end: usize, first: f64, last: f64) -> Option<Vec<SuperelevationCurveData>> {
    if let Some(curves) = plain_superelevation_curves(data, start, end, first, last) {
        return Some(curves);
    }
    real_superelevation_curves(data, start, end, first, last)
}

/// The superelevation curves of a record of the plain form: the type head
/// the plain walker confirms (see [`typed_at`]) locates the block.
fn plain_superelevation_curves(data: &[u8], start: usize, end: usize, first: f64, last: f64) -> Option<Vec<SuperelevationCurveData>> {
    let at = post_cache_starts(data, start, end)?.into_iter().find(|pos| typed_at(data, *pos, end, first, last, true).is_some())?;
    let (_, _, pos) = post_cache_at(data, at, end, first, last, true)?;
    let mut bits = Bits::new(data, pos, end);
    bits.bit_double()?;
    match bits.bit_long()? {
        0 => Some(Vec::new()),
        1 => plain_superelevation(&mut bits),
        _ => None,
    }
}

/// Bounds of the settings template run a curve of the application's form
/// carries (`Align-Superelevation-4.dwg` shows 1413 and 1479 bits; the
/// plain form's manual-station settings are 582). The run's internal
/// layout is not mapped; its extent is resolved like the alignment
/// reader's post-cache head ([`post_cache_starts`]): a candidate length
/// is accepted only when the entire station list that follows — every
/// field, node repetition and segment kind — parses under it, which pins
/// it exactly.
///
/// The length is not derivable from the run's own grammar: its head
/// carries no count word (the observed runs open with record-specific
/// data no BL/BS/BD reading makes self-describing), and the runs of one
/// file differ from another's — 1413 and 1479 bits in
/// `Align-Superelevation-4.dwg`, 2 bits in the ten second-vintage
/// records (Corridor-4a/5b/5c, Earthworks-1/2 and the Sections-*
/// tutorials' `Centerline (1)`; below this floor, so their curve data
/// stays unread), 226 and 286 bits for the block's trailing run after
/// the lane table. What varies between them is the template's content,
/// which no recorded capture names; the candidate validation stays the
/// reader's pin.
///
/// Per-record evidence for the second vintage (each file's `Centerline
/// (1)`; the ten records Corridor-4a/5b/5c, Earthworks-1/2,
/// Plan Production-Section Sheets-Create and Sections-Data-Band /
/// Grade-Label / Sample-Lines / Views-Create): one curve on element 4
/// with 12 stations, lane groups `2, 2, 2, 2`, and a **2-bit** settings
/// template run — below this floor, so no candidate in
/// `REAL_SETTINGS_MIN_BITS..=REAL_SETTINGS_MAX_BITS` parses and
/// [`real_superelevation`] refuses them (fixture-pinned below). With
/// the 2-bit run honored the whole station list decodes, which pins the
/// run's length: the first validating candidate is 2, and the adjacent
/// twin 4 also validates — the same twin phenomenon the vintage-1
/// records show at 1414/1416. The ten records share the form end to
/// end; Corridor-4a/5b/5c and Sections-Sample-Lines sit 8 bits earlier,
/// Earthworks-2 runs 68 bits later, everything else is identical.
const REAL_SETTINGS_MIN_BITS: usize = 8;
const REAL_SETTINGS_MAX_BITS: usize = 16384;

/// The superelevation curves of a record of the application's own form
/// (see [`real_superelevation`]): the block fills the record body to its
/// end, so the plain walker's trailing type fields are absent and the
/// block is located by its head alone (a finite `BD`, then `BL 1`).
fn real_superelevation_curves(data: &[u8], start: usize, end: usize, first: f64, last: f64) -> Option<Vec<SuperelevationCurveData>> {
    post_cache_starts(data, start, end)?.into_iter().find_map(|at| {
        let (_, _, pos) = post_cache_at(data, at, end, first, last, true)?;
        let mut bits = Bits::new(data, pos, end);
        bits.bit_double()?.is_finite().then_some(())?;
        (bits.bit_long()? == 1).then_some(())?;
        real_superelevation(&mut bits, None)
    })
}

/// A superelevation block of the application's own form, read after its
/// `BL 1` (observed in `Align-Superelevation-4.dwg`; the reader's plain
/// form is [`plain_superelevation`]):
///
/// ```text
/// B, BL k curves, B, [k = 0: 1 bit],
/// k x { node, BL 0, B, [last: BL k], B }
/// k x { node, B; node, B settings,
///       [settings: the application's attainment-settings template run,
///        an opaque bit template of file-specific length (the plain
///        form's 582-bit manual-station settings analogue; its extent is
///        resolved as REAL_SETTINGS_* describe)],
///       10 bits, [a `BL 0` in two of the sample's four curves: BL 0],
///       BL v, then v stations, BL 0, [between curves: B 0] }
/// station:  BL 3, BL kind, BD station from the curve's start (from its
///           end in the ending region), BD region (0 beginning, 1
///           ending), B, node, BL segments, then per cross segment
///           BL side, BL inside, BL lane, BL 3, BL kind, BD station,
///           BD region, B, node, BD, BD slope
/// The stations stand in kind order: 1 begin normal crown, 2 begin
/// normal shoulder, 3 begin full super, 4 end full super, 5 end normal
/// shoulder, 6 end normal crown, 7 level crown, 9 reverse crown — the
/// attainment side each lies on comes from its region.
/// ```
/// The last curve's `BL 0` closes the curve list alone (no separator
/// bit); the lane table's four group heads follow it directly. The
/// table's groups and entries at the stop are grammatical (the fixtures
/// walk them: Earthworks-1 groups `2, 2, 2, 2`, Corridor-3a `2, 2, 1,
/// 1`) and stay unread here. After the entries the block carries a
/// trailing settings template run, then the record's type word; the
/// run's head carries no count word (226 bits in Corridor-3a, 286 in
/// the ten second-vintage records) and its extent is not derivable, so
/// these records' type stays undecoded — see [`typed_at`].
/// `hint` carries the settings length of the previous curve,
/// which the search tries first.
fn real_superelevation(bits: &mut Bits<'_>, hint: Option<usize>) -> Option<Vec<SuperelevationCurveData>> {
    let node = |bits: &mut Bits<'_>| -> Option<i16> {
        let v = [bits.bit_long()?, bits.bit_long()?, bits.bit_long()?, bits.bit_long()?];
        (v[0] == v[2] && v[1] == -1 && v[3] == -1).then_some(())?;
        i16::try_from(v[0]).ok()
    };
    (!bits.bit()?).then_some(())?;
    let n = bits.bit_long()?;
    (0..=1000).contains(&n).then_some(())?;
    (!bits.bit()?).then_some(())?;
    if n == 0 {
        bits.bit()?;
        return Some(Vec::new());
    }
    let mut elements = Vec::new();
    for i in 0..n {
        elements.push(node(bits)?);
        (bits.bit_long()? == 0).then_some(())?;
        (!bits.bit()?).then_some(())?;
        if i + 1 == n {
            (bits.bit_long()? == n).then_some(())?;
        }
        (!bits.bit()?).then_some(())?;
    }
    let mut curves = Vec::new();
    let mut settings = hint;
    for (i, element) in elements.iter().enumerate() {
        (node(bits)? == *element && !bits.bit()?).then_some(())?;
        (node(bits)? == *element).then_some(())?;
        let curve = real_curve(bits, *element, settings)?;
        settings = Some(curve.1);
        curves.push(curve.0);
        // The application closes its curve list with the `BL 0` alone;
        // the separator bit follows only between curves (the writer's own
        // convention). The lane table that closes the block starts right
        // at the stop: Earthworks-1's walk stops with the lane groups'
        // heads (`2, 2, 2, 2`) directly under it, Corridor-3a's with its
        // `2, 2, 1, 1`.
        (bits.bit_long()? == 0).then_some(())?;
        if i + 1 < elements.len() {
            (!bits.bit()?).then_some(())?;
        }
    }
    Some(curves)
}

/// One curve's stations of the application's form, after its body head;
/// returns them with the settings length that validated. The settings
/// extent is resolved over the candidates [`REAL_SETTINGS_MIN_BITS`] to
/// [`REAL_SETTINGS_MAX_BITS`] bound (no settings at all and the previous
/// curve's length first), the first that the entire station list parses
/// under.
fn real_curve(bits: &mut Bits<'_>, element: i16, hint: Option<usize>) -> Option<(SuperelevationCurveData, usize)> {
    let at = bits.pos;
    let candidates = hint.into_iter().chain([0]).chain((REAL_SETTINGS_MIN_BITS..=REAL_SETTINGS_MAX_BITS).filter(|candidate| Some(*candidate) != hint));
    for settings in candidates {
        bits.pos = at;
        if let Some(curve) = real_curve_of_settings(bits, element, settings) {
            return Some((curve, settings));
        }
    }
    bits.pos = at;
    None
}

/// The stations under one candidate settings length: the template run is
/// skipped unread, then the 10-bit tail and the station list, whose `BL
/// 0` the sample shows only in some curves (see [`real_superelevation`]).
fn real_curve_of_settings(bits: &mut Bits<'_>, element: i16, settings: usize) -> Option<SuperelevationCurveData> {
    bits.skip(settings)?;
    bits.skip(10)?;
    let at = bits.pos;
    for with_zero in [true, false] {
        bits.pos = at;
        if let Some(curve) = real_stations(bits, element, with_zero) {
            return Some(curve);
        }
    }
    bits.pos = at;
    None
}

/// The station list of one curve: `BL [0], BL v, v x station`.
fn real_stations(bits: &mut Bits<'_>, element: i16, with_zero: bool) -> Option<SuperelevationCurveData> {
    if with_zero {
        (bits.bit_long()? == 0).then_some(())?;
    }
    let k = bits.bit_long()?;
    (1..=1000).contains(&k).then_some(())?;
    let mut stations = Vec::new();
    for _ in 0..k {
        stations.push(real_station(bits, element)?);
    }
    Some(SuperelevationCurveData { element, stations })
}

/// One critical station and its cross segments (see
/// [`real_superelevation`]).
fn real_station(bits: &mut Bits<'_>, element: i16) -> Option<CriticalStationData> {
    (bits.bit_long()? == 3).then_some(())?;
    let kind = bits.bit_long()?;
    (1..=10).contains(&kind).then_some(())?;
    let offset = bits.bit_double()?;
    offset.is_finite().then_some(())?;
    let region = bits.bit_double()?;
    ((region == 0.0 || region == 1.0) && !bits.bit()?).then_some(())?;
    let node = |bits: &mut Bits<'_>| -> Option<()> {
        let v = [bits.bit_long()?, bits.bit_long()?, bits.bit_long()?, bits.bit_long()?];
        (v[0] == v[2] && v[1] == -1 && v[3] == -1 && v[0] == i32::from(element)).then_some(())
    };
    node(bits)?;
    let segments = bits.bit_long()?;
    (1..=8).contains(&segments).then_some(())?;
    let mut slopes = [0.0; 8];
    for _ in 0..segments {
        let side = bits.bit_long()?;
        let inside = bits.bit_long()?;
        let lane = bits.bit_long()?;
        let at = SUPERELEVATION_SEGMENTS.iter().position(|s| *s == (side, inside, lane))?;
        (bits.bit_long()? == 3).then_some(())?;
        (bits.bit_long()? == kind).then_some(())?;
        let station = bits.bit_double()?;
        (station == offset).then_some(())?;
        let segment_region = bits.bit_double()?;
        ((segment_region == 0.0 || segment_region == 1.0) && !bits.bit()?).then_some(())?;
        node(bits)?;
        bits.bit_double()?.is_finite().then_some(())?;
        let slope = bits.bit_double()?;
        slope.is_finite().then_some(())?;
        slopes[at] = slope;
    }
    Some(CriticalStationData { kind, offset, ending: region == 1.0, slopes })
}

/// What kind of alignment a record is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum AlignmentType {
    Centerline,
    Offset,
    /// A connected (curb return) alignment between two others.
    CurbReturn,
    /// Utility (the type the application's interfaces name Utility).
    Miscellaneous,
    Rail,
    /// A value not seen in a sample.
    Other(i32),
}

impl AlignmentType {
    fn from_code(code: i32) -> Self {
        match code {
            1 => Self::Centerline,
            2 => Self::Offset,
            3 => Self::CurbReturn,
            4 => Self::Miscellaneous,
            5 => Self::Rail,
            other => Self::Other(other),
        }
    }
}

/// The type after the equations and speeds read at `pos` (see
/// [`post_cache_at`]): `BD, BL superelevation (0 none, 1 a block, see
/// [`superelevation`]), BL type`, confirmed by what follows it. With a
/// block the type follows the block's element-id list (`BL m, m x BD`),
/// which accompanies curves only (a lanes-only block is followed by the
/// type directly). The writer records an empty list (`BL 0`) without a
/// block; a `BL 0` before the type is that empty list, never a type.
fn typed_at(data: &[u8], pos: usize, end: usize, first: f64, last: f64, empty: bool) -> Option<(AlignmentType, usize)> {
    let (_, _, pos) = post_cache_at(data, pos, end, first, last, empty)?;
    let mut bits = Bits::new(data, pos, end);
    bits.bit_double()?;
    let code = match bits.bit_long()? {
        0 => {
            let word = bits.bit_long()?;
            if word == 0 { bits.bit_long()? } else { word }
        }
        1 => {
            let curves = superelevation(&mut bits)?;
            // The block's element-id list, only with curves (a lanes-only
            // block is followed by the type directly).
            if curves > 0 {
                let m = bits.bit_long()?;
                if !(0..=10_000).contains(&m) {
                    return None;
                }
                for _ in 0..m {
                    bits.bit_double()?;
                }
            }
            bits.bit_long()?
        }
        _ => return None,
    };
    let kind = AlignmentType::from_code(code);
    let after = bits.pos;
    // What follows the type confirms it: a centerline's `BL 2, 2, 2`,
    // an offset's block, a curb return's `BL 1|2, BL 1|2`.
    let confirmed = match kind {
        AlignmentType::Offset => {
            offset_parameters(data, after, end).is_some()
                // An offset whose record carries no offset parameters
                // closes its type like a centerline's `BL 2, 2, 2`
                // followed by the lane table's closing pair `BL 0, BL 0`
                // (Sections-Project-Objects' `Left (1)`/`Right (1)`).
                || {
                    let mut probe = Bits::new(data, after, end);
                    (0..3).all(|_| probe.bit_long() == Some(2)) && (0..2).all(|_| probe.bit_long() == Some(0))
                }
        }
        AlignmentType::CurbReturn => (0..2).all(|_| bits.bit_long().is_some_and(|v| (1..=2).contains(&v))),
        _ => (0..3).all(|_| bits.bit_long() == Some(2)),
    };
    confirmed.then_some((kind, after))
}

/// A superelevation node's head: `BL id, BL other, BL id, BL other` (the
/// element id of the curve it belongs to and a second id, -1 when unset).
fn superelevation_node(bits: &mut Bits<'_>) -> Option<()> {
    let ids = [bits.bit_long()?, bits.bit_long()?];
    (bits.bit_long()? == ids[0] && bits.bit_long()? == ids[1]).then_some(())
}

/// The fields of a critical station or lane after its `BL 3`: `BL value
/// kind, BD station from the curve start, BD, B`.
fn superelevation_station(bits: &mut Bits<'_>) -> Option<()> {
    bits.bit_long()?;
    bits.bit_double()?;
    bits.bit_double()?;
    bits.bit().map(|_| ())
}

/// One entry of the lane table at the end of a superelevation block:
/// `BL kind`, `[kind 0: BD]`, `fields` BLs, `BL 0, BL 0, BD, BD, B, BL,
/// B, B, BL`.
fn superelevation_entry(bits: &mut Bits<'_>, fields: usize) -> Option<()> {
    if bits.bit_long()? == 0 {
        bits.bit_double()?;
    }
    for _ in 0..fields {
        bits.bit_long()?;
    }
    (bits.bit_long()? == 0 && bits.bit_long()? == 0).then_some(())?;
    bits.bit_double()?;
    bits.bit_double()?;
    bits.bit()?;
    bits.bit_long()?;
    bits.bit()?;
    bits.bit()?;
    bits.bit_long().map(|_| ())
}

/// An alignment's superelevation, read after its `BL 1`, returning its
/// curve count (0 for a lanes-only block):
/// ```text
/// B, BL k (curves), B, [k = 0: 1 bit],
/// k x { node, BL 0, B, [last: BL], B }
/// k x { node, B; node, B 0, B settings, [settings: 582 bits], 10 bits,
///       BL kind, BL, BL v, then units until v is 0, [not last curve: B] }
/// unit by v:  3     critical station: BL 3 read, station fields
///             other a lane: v, BL, BL (side, inside/outside, lane or
///                   shoulder), BL 3, station fields
///             (station fields: see [`superelevation_station`])
///             each unit is followed by a node, BL kind (0, or 1 or 8
///             without a slope), [kind 0: BD slope], BL v
/// lane table: 4 x { BL n, n x (BL, BL, BL) }, then per lane two entries
///             (see [`superelevation_entry`]) with 4 and 1 fields,
///             BL 0, BL 0, [B 0: BL n, n x (BL side, BL inside, BL lane)
///             — the cross segments in name order]
/// ```
///
/// The bit after the curve count tells the two tails apart: the reader's
/// own records set it to 0 and close with the cross-segment count and
/// its table; the application's records set it to 1 and end the block at
/// the closing pair, with the type word following directly (verified
/// across the corpus: Align-2/5's alignments and offsets,
/// Sections-Project-Objects' `Left (1)`/`Right (1)`, Corridor-3a's
/// offsets — each type head reads at the stop, confirmed by the block
/// after it).
// ponytail: the 582-bit settings, the 10 bits after them and the 4 lane
// groups are the same in every sample.
fn superelevation(bits: &mut Bits<'_>) -> Option<i32> {
    bits.bit()?;
    let curves = bits.bit_long()?;
    (0..=1000).contains(&curves).then_some(())?;
    // The bit after the curve count tells the block's two tails apart:
    // 0 in the reader's own records, which close with the cross-segment
    // count and its table; 1 in the application's, which end at the
    // closing pair and are followed by the type word directly (the
    // type-head confirm in [`typed_at`] then reads it).
    let cross_table = !bits.bit()?;
    if curves == 0 {
        // A block with no curves (lanes only, as after a start-station
        // change) carries one more bit before the lane table; 0 in the
        // sample.
        bits.bit()?;
    }
    for index in 0..curves {
        superelevation_node(bits)?;
        (bits.bit_long()? == 0).then_some(())?;
        bits.bit()?;
        if index + 1 == curves {
            bits.bit_long()?;
        }
        bits.bit()?;
    }
    for index in 0..curves {
        superelevation_node(bits)?;
        bits.bit()?;
        superelevation_node(bits)?;
        (!bits.bit()?).then_some(())?;
        if bits.bit()? {
            bits.skip(582)?;
        }
        bits.skip(10)?;
        bits.bit_long()?;
        bits.bit_long()?;
        let mut v = bits.bit_long()?;
        while v != 0 {
            if v != 3 {
                bits.bit_long()?;
                bits.bit_long()?;
                (bits.bit_long()? == 3).then_some(())?;
            }
            superelevation_station(bits)?;
            superelevation_node(bits)?;
            if bits.bit_long()? == 0 {
                bits.bit_double()?;
            }
            v = bits.bit_long()?;
        }
        if index + 1 < curves {
            bits.bit()?;
        }
    }
    let mut lanes = 0;
    for _ in 0..4 {
        let n = bits.bit_long()?;
        (0..=16).contains(&n).then_some(())?;
        for _ in 0..3 * n {
            bits.bit_long()?;
        }
        lanes += n;
    }
    for _ in 0..lanes {
        superelevation_entry(bits, 4)?;
        superelevation_entry(bits, 1)?;
    }
    (bits.bit_long()? == 0 && bits.bit_long()? == 0).then_some(())?;
    if cross_table {
        let n = bits.bit_long()?;
        (0..=64).contains(&n).then_some(())?;
        for _ in 0..3 * n {
            bits.bit_long()?;
        }
    }
    Some(curves)
}

pub(super) fn alignment_type(data: &[u8], start: usize, end: usize, first: f64, last: f64) -> Option<(AlignmentType, usize)> {
    let typed = |pos: usize, empty: bool| typed_at(data, pos, end, first, last, empty);
    post_cache_starts(data, start, end)?.into_iter().find_map(|pos| typed(pos, true))
}

/// A stretch of an offset alignment at one offset: the nominal offset or a
/// widening.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct OffsetRegion {
    /// Negative to the left of the parent.
    pub offset: f64,
    /// Station range of the parent the stretch follows.
    pub parent_start: f64,
    pub parent_end: f64,
    /// The stretch's own station range.
    pub start: f64,
    pub end: f64,
    /// 2 at the nominal offset, 1 for a widening, 8 for a widening made
    /// automatically around a curve of the parent.
    pub kind: i32,
    /// Element ids as made (not renumbered later).
    pub first_element: i32,
    pub last_element: i32,
    /// The settings of an automatic curve widening (kind 8).
    pub curve_widening: Option<CurveWidening>,
}

/// An automatic widening around one curve of the parent.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct CurveWidening {
    /// The width added to the nominal offset.
    pub width: f64,
    /// Entry and exit transition lengths.
    pub entry: f64,
    pub exit: f64,
    /// Element id of the parent's curve.
    pub curve: i32,
    /// Where curves are widened: 1 inside only, 2 outside only, 3 both.
    pub sides: i32,
}

/// A widening transition: `kind` 1 linear, 2 curve-line-curve,
/// 4 curve-curve-reverse curve, 5 curve-reverse curve.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct WideningTransition {
    pub kind: i32,
    pub length: f64,
    pub element: i32,
    /// Curve radii for kinds 2, 4 and 5 (in the order the dialog lists
    /// them); empty for a linear transition.
    pub radii: Vec<f64>,
}

/// The parameters of an offset alignment.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct OffsetParameters {
    /// Follows its parent (false once made static).
    pub dynamic: bool,
    /// The parent was deleted.
    pub parent_deleted: bool,
    /// Nominal offset, negative to the left of the parent.
    pub offset: f64,
    /// On the left of the parent.
    pub left: bool,
    /// Start and end stations locked to the parent's start and end.
    pub lock_start: bool,
    pub lock_end: bool,
    /// Station locking (false: geometry locking).
    pub station_locking: bool,
    pub regions: Vec<OffsetRegion>,
    pub transitions: Vec<WideningTransition>,
    /// For each parent element id, the offset elements that follow it.
    pub element_map: Vec<(i32, Vec<i32>)>,
    /// The parent's stations that anchor the ends of every region and
    /// transition, each with the GUID of the parent interval there.
    pub anchors: Vec<(f64, [u8; 16])>,
}

/// `BD offset, BD parent from, BD parent to, BD from, BD to, BL kind,
/// BL first element, BL last element`, then `BL 0 x 5, BL 3`, or for an
/// automatic curve widening (kind 8) `BD width, BD entry length, BD exit
/// length, BL parent curve element, BL 0, BL sides (1 inside, 2 outside,
/// 3 both)`. Proved on Civil 3D 2026's `AddAutoWidenings` with
/// differing widths, lengths, sides and per-curve values (#1417).
fn offset_region(bits: &mut Bits<'_>) -> Option<OffsetRegion> {
    let mut v = [0.0; 5];
    for x in &mut v {
        *x = bits.bit_double().filter(|v| v.is_finite())?;
    }
    let (kind, first_element, last_element) = (bits.bit_long()?, bits.bit_long()?, bits.bit_long()?);
    let curve_widening = if kind == 8 {
        let mut d = [0.0; 3];
        for x in &mut d {
            *x = bits.bit_double().filter(|v| v.is_finite())?;
        }
        let curve = bits.bit_long()?;
        (bits.bit_long()? == 0).then_some(())?;
        let sides = bits.bit_long().filter(|s| (1..=3).contains(s))?;
        Some(CurveWidening { width: d[0], entry: d[1], exit: d[2], curve, sides })
    } else {
        for want in [0, 0, 0, 0, 0, 3] {
            (bits.bit_long()? == want).then_some(())?;
        }
        None
    };
    Some(OffsetRegion {
        offset: v[0],
        parent_start: v[1],
        parent_end: v[2],
        start: v[3],
        end: v[4],
        kind,
        first_element,
        last_element,
        curve_widening,
    })
}

fn guid(bits: &mut Bits<'_>) -> Option<[u8; 16]> {
    let mut g = [0u8; 16];
    for b in &mut g {
        *b = bits.raw_short_byte()?;
    }
    Some(g)
}

/// The offset block after an offset alignment's type (`pos`):
///
/// ```text
/// BL update (1 dynamic, 2 static), BL 2, BL 1 (2: parent deleted),
/// BD offset, BL side (1 left, 2 right), B lock start, B lock end,
/// BL lock mode (1 geometry, 2 station), BL n, n x region,
/// BL t, t x { BL kind, BD length, BL element, kind values },
/// BL k, k x { BL parent element, BL -1, BL n, n x BL element },
/// BL a, a x { BD parent station, GUID }
/// ```
pub(super) fn offset_parameters(data: &[u8], pos: usize, end: usize) -> Option<OffsetParameters> {
    offset_block(data, pos, end).map(|(parameters, _)| parameters)
}

/// The offset parameters and the bit after them.
fn offset_block(data: &[u8], pos: usize, end: usize) -> Option<(OffsetParameters, usize)> {
    let mut bits = Bits::new(data, pos, end);
    let head = [bits.bit_long()?, bits.bit_long()?, bits.bit_long()?];
    if !(1..=2).contains(&head[0]) || head[1] != 2 || !(1..=2).contains(&head[2]) {
        return None;
    }
    let offset = bits.bit_double().filter(|v| v.is_finite())?;
    let left = match bits.bit_long()? {
        1 => true,
        2 => false,
        _ => return None,
    };
    let (lock_start, lock_end) = (bits.bit()?, bits.bit()?);
    let lock_mode = bits.bit_long()?;
    let n = bits.bit_long()?;
    if !(1..=2).contains(&lock_mode) || !(1..=1000).contains(&n) {
        return None;
    }
    let regions = (0..n).map(|_| offset_region(&mut bits)).collect::<Option<Vec<_>>>()?;
    let t = bits.bit_long()?;
    if !(0..=1000).contains(&t) {
        return None;
    }
    let mut transitions = Vec::new();
    for _ in 0..t {
        let kind = bits.bit_long()?;
        let length = bits.bit_double()?;
        let element = bits.bit_long()?;
        let radii = match kind {
            // BD 0, BD 0, BL 2, BD 0.
            1 => {
                bits.bit_double()?;
                bits.bit_double()?;
                bits.bit_long()?;
                bits.bit_double()?;
                Vec::new()
            }
            // BD 0, then the radii.
            2 | 4 => {
                bits.bit_double()?;
                (0..if kind == 2 { 2 } else { 3 }).map(|_| bits.bit_double()).collect::<Option<Vec<_>>>()?
            }
            // BD 0, B, BD radius.
            5 => {
                bits.bit_double()?;
                bits.bit()?;
                vec![bits.bit_double()?]
            }
            _ => return None,
        };
        transitions.push(WideningTransition { kind, length, element, radii });
    }
    let k = bits.bit_long()?;
    if !(0..=10_000).contains(&k) {
        return None;
    }
    let mut element_map = Vec::new();
    for _ in 0..k {
        let parent = bits.bit_long()?;
        bits.bit_long()?;
        let count = bits.bit_long()?;
        if !(0..=10_000).contains(&count) {
            return None;
        }
        element_map.push((parent, (0..count).map(|_| bits.bit_long()).collect::<Option<Vec<_>>>()?));
    }
    let a = bits.bit_long()?;
    if !(0..=10_000).contains(&a) {
        return None;
    }
    let anchors = (0..a)
        .map(|_| Some((bits.bit_double()?, guid(&mut bits)?)))
        .collect::<Option<Vec<_>>>()?;
    let parameters = OffsetParameters {
        dynamic: head[0] == 1,
        parent_deleted: head[2] == 2,
        offset,
        left,
        lock_start,
        lock_end,
        station_locking: lock_mode == 2,
        regions,
        transitions,
        element_map,
        anchors,
    };
    Some((parameters, bits.pos))
}

/// Bits that follow each mask range's stations.
const MASK_TAIL_BITS: usize = 257;

/// Station ranges an alignment hides (its masking): after the type,
/// `BL 2` three times, `BL n`, then `n` x `{ BD from, BD to, 257 bits }`.
/// Ranges lie within `first..=last`.
pub(super) fn masked_ranges(data: &[u8], start: usize, end: usize, first: f64, last: f64) -> Vec<(f64, f64)> {
    let slack = 1e-3 * (last - first).abs().max(1.0);
    let fits = |v: f64| v.is_finite() && v >= first - slack && v <= last + slack;
    let read = |pos: usize| -> Option<Vec<(f64, f64)>> {
        let mut bits = Bits::new(data, pos, end);
        for _ in 0..3 {
            (bits.bit_long()? == 2).then_some(())?;
        }
        let n = usize::try_from(bits.bit_long()?).ok()?;
        if n == 0 || n > 64 {
            return None;
        }
        let mut out = Vec::with_capacity(n);
        let station = |bits: &mut Bits<'_>| -> Option<f64> { bits.bit_double().filter(|v| fits(*v)) };
        for _ in 0..n {
            let from = station(&mut bits)?;
            let to = station(&mut bits)?;
            (to - from > slack).then_some(())?;
            out.push((from, to));
            if bits.remaining() < MASK_TAIL_BITS {
                return None;
            }
            bits.pos += MASK_TAIL_BITS;
        }
        Some(out)
    };
    // After the type of a centerline (or miscellaneous) alignment come
    // `BL 2, 2, 2` and the list (see `read`).
    if let Some((kind, after)) = post_cache_starts(data, start, end)
        .and_then(|at| at.into_iter().find_map(|pos| typed_at(data, pos, end, first, last, true)))
    {
        // Offset and curb-return records end with their parameters: no list.
        if matches!(kind, AlignmentType::Offset | AlignmentType::CurbReturn) {
            return Vec::new();
        }
        let mut bits = Bits::new(data, after, end);
        let count = (0..3).all(|_| bits.bit_long() == Some(2)).then(|| bits.bit_long()).flatten();
        return match count {
            Some(0) => Vec::new(),
            _ => read(after).unwrap_or_default(),
        };
    }
    // A record whose type does not read (the list before the type in older
    // class versions) gives no ranges.
    Vec::new()
}

/// End of `parts` walked from `state`, integrated without keeping points
/// (Simpson's rule on each piece): what the solvers evaluate.
fn end_of(state: State, parts: &[(f64, f64, f64)]) -> State {
    let mut s = state;
    for &(k0, k1, length) in parts {
        if length <= 1e-9 {
            continue;
        }
        let turn = k0.abs() * length + (k1 - k0).abs() * length / 2.0;
        let n = (((turn / 0.02).ceil() as usize) * 2).clamp(16, 4000);
        let h = |t: f64| s.heading + k0 * t + (k1 - k0) * t * t / (2.0 * length);
        let ds = length / n as f64;
        let (mut x, mut y) = (0.0, 0.0);
        for i in 0..=n {
            let w = if i == 0 || i == n {
                1.0
            } else if i % 2 == 1 {
                4.0
            } else {
                2.0
            };
            let a = h(i as f64 * ds);
            x += w * a.cos();
            y += w * a.sin();
        }
        s = State {
            point: s.point + Vector2::new(x, y) * (ds / 3.0),
            heading: h(length),
            curvature: k1,
        };
    }
    s
}

/// As [`end_of`], with the parts of changing curvature of `shape`.
fn shaped_end(state: State, parts: &[(f64, f64, f64)], shape: SpiralShape) -> Option<State> {
    if shape == SpiralShape::Clothoid {
        return Some(end_of(state, parts));
    }
    shape.solved().then_some(())?;
    let mut s = state;
    for &(k0, k1, length) in parts {
        if length <= 1e-9 {
            continue;
        }
        if k0 == k1 {
            s = end_of(s, &[(k0, k1, length)]);
            continue;
        }
        let (k, inward) = shaped_part(k0, k1, length, shape)?;
        let (local, turn) = shape.end(length, 1.0 / k.abs());
        let heading = s.heading + k.signum() * turn;
        // Seen from its straight end, a spiral running out turns the other
        // way and is travelled backwards.
        let (from, side, sense) = if inward { (s.heading, k.signum(), 1.0) } else { (heading + PI, -k.signum(), -1.0) };
        let u = direction(from);
        s = State {
            point: s.point + (u * local.x + left(u) * (side * local.y)) * sense,
            heading,
            curvature: k1,
        };
    }
    Some(s)
}

/// Points of an offset alignment's spiral and its end state.
#[expect(clippy::too_many_arguments, reason = "one argument per parameter of the geometry it computes")]
fn parallel_spiral(
    point: Vector2,
    d: Vector2,
    start_radius: f64,
    length: f64,
    end_radius: f64,
    clockwise: bool,
    offset: f64,
    (from, to): (f64, f64),
    shape: SpiralShape,
) -> Option<(Vec<Vector2>, State)> {
    // Only a clothoid's part is a spiral of the same kind.
    (shape == SpiralShape::Clothoid || (from == 0.0 && to == 1.0)).then_some(())?;
    let k_of = |r: f64| if r.is_finite() && r > 0.0 && r < 1e12 { curvature(r, clockwise) } else { 0.0 };
    let (k0, k1) = (k_of(start_radius), k_of(end_radius));
    let h = heading(unit(d)?);
    // The parent's start: the stored point, or run back from it when it is
    // the straight end of a spiral running out.
    let start = if k1 == 0.0 && k0 != 0.0 {
        let back = shaped_end(
            State {
                point,
                heading: h + PI,
                curvature: 0.0,
            },
            &[(0.0, -k0, length)],
            shape,
        )?;
        State {
            point: back.point,
            heading: back.heading - PI,
            curvature: k0,
        }
    } else {
        State {
            point,
            heading: h,
            curvature: k0,
        }
    };
    let k_at = |f: f64| k0 + (k1 - k0) * f;
    let begin = end_of(start, &[(k0, k_at(from), from * length)]);
    let (q, end) = shaped_pieces(begin, &[(k_at(from), k_at(to), (to - from) * length)], shape)?;
    // Moved sideways along the normal at each point.
    let side = -offset;
    let n = q.len();
    let moved: Vec<Vector2> = (0..n)
        .map(|i| {
            let (a, b) = (q[i.saturating_sub(1)], q[(i + 1).min(n - 1)]);
            let u = unit(b - a).unwrap_or(direction(end.heading));
            q[i] + left(u) * side
        })
        .collect();
    let last = *moved.last()?;
    made(&moved, Piece::Spiral, 0.0);
    Some((
        moved,
        State {
            point: last,
            heading: end.heading,
            curvature: if end.curvature == 0.0 { 0.0 } else { 1.0 / (1.0 / end.curvature - side) },
        },
    ))
}

/// Where the next element starts and its heading there.
fn start_of(next: Option<&AlignmentElement>) -> Option<(Vector2, f64)> {
    match next.map(|n| &n.kind) {
        Some(AlignmentElementKind::FixedArc { start, mid, end }) => {
            let s = arc_start_state(*start, *mid, *end);
            Some((s.point, s.heading))
        }
        _ => next.and_then(line_carrier).map(|(p, u)| (p, heading(u))),
    }
}

/// Curve parts as [`end_of`] walks them: start curvature, end curvature
/// and length of each.
type CurveParts = Vec<(f64, f64, f64)>;

/// A widening transition from `begin` to `to` arriving along `to_heading`:
/// `parts(sign, a, b)` lays its curves for the first curve's turn `sign`
/// and two free values; the shortest solution.
fn widening_transition(
    begin: State,
    to: Vector2,
    to_heading: f64,
    parts: impl Fn(f64, f64, f64, f64) -> Option<Vec<(f64, f64, f64)>>,
) -> Option<(Vec<Vector2>, State)> {
    let turn = normalize(to_heading - begin.heading);
    let mut best: Option<(f64, CurveParts)> = None;
    for sign in [1.0, -1.0] {
        let seeds: Vec<(f64, f64)> = [0.05, 0.2, 0.5, 1.0]
            .iter()
            .flat_map(|a| [1.0, 10.0, 50.0, 200.0].map(|b| (*a, b)))
            .collect();
        for (a, b) in newton2(
            |a, b| {
                let end = end_of(begin, &parts(sign, turn, a, b)?);
                Some((end.point.x - to.x, end.point.y - to.y))
            },
            &seeds,
        ) {
            let Some(laid) = parts(sign, turn, a, b) else { continue };
            if laid.iter().any(|p| p.2 < -1e-9) {
                continue;
            }
            let length: f64 = laid.iter().map(|p| p.2).sum();
            if best.as_ref().is_none_or(|(l, _)| length < *l) {
                best = Some((length, laid));
            }
        }
    }
    let (_, laid) = best?;
    Some(pieces(begin, &laid))
}

/// Pieces laid along the pending line's direction and slid along that line
/// until they end on the next line; the pending line stops where they
/// start, and the next line starts where they end.
fn slide_between_lines(
    points: &mut Vec<Vector2>,
    pending: &mut Option<PendingLine>,
    next: Option<&AlignmentElement>,
    shape: SpiralShape,
    parts_for: impl Fn(f64) -> Vec<(f64, f64, f64)>,
) -> Option<(Vec<Vector2>, State)> {
    let line = pending.as_ref()?;
    let (b, v) = next.and_then(line_carrier)?;
    let u = line.direction;
    let den = cross(u, v);
    if den.abs() < 1e-12 {
        return None;
    }
    let parts = parts_for(normalize(heading(v) - heading(u)));
    let begin = State {
        point: line.start,
        heading: heading(u),
        curvature: parts.first()?.0,
    };
    let (q, end) = shaped_pieces(begin, &parts, shape)?;
    // A shape that cannot turn this far does not end along the next line.
    (normalize(end.heading - heading(v)).abs() < 1e-6).then_some(())?;
    let shift = u * (-cross(end.point - b, v) / den);
    close(points, pending, line.start + shift);
    shift_notes(&q, shift);
    Some((
        q.into_iter().map(|p| p + shift).collect(),
        State {
            point: end.point + shift,
            ..end
        },
    ))
}

/// Where the pending line, or a straight end state, points from.
fn line_from(pending: &Option<PendingLine>, state: Option<State>) -> Option<(Vector2, Vector2)> {
    match pending.as_ref() {
        Some(line) => Some((line.start, line.direction)),
        None => state
            .filter(|s| s.curvature.abs() < 1e-12)
            .map(|s| (s.point, direction(s.heading))),
    }
}

/// Spiral from the line `(p, u)` into an arc of `radius` that ends at
/// `end`, slid along the line until the arc reaches `end`; of the
/// positions that do, the one with the shorter arc. Returns where the
/// spiral leaves the line.
fn spiral_curve_to(p: Vector2, u: Vector2, spiral: f64, radius: f64, end: Vector2, shape: SpiralShape) -> Option<(Vector2, Vec<Vector2>, State)> {
    let mut best: Option<(f64, Vector2, Vec<Vector2>, State)> = None;
    for sign in [1.0, -1.0] {
        let k = sign / radius;
        let begin = State {
            point: p,
            heading: heading(u),
            curvature: 0.0,
        };
        let (q, sc) = shaped_pieces(begin, &[(0.0, k, spiral)], shape)?;
        let center = sc.point + left(direction(sc.heading)) * (1.0 / k);
        let w = end - center;
        let along = w.dot(&u);
        let disc = along * along - (w.dot(&w) - radius * radius);
        if disc < 0.0 {
            continue;
        }
        for t in [along - disc.sqrt(), along + disc.sqrt()] {
            let shift = u * t;
            let at = State {
                point: sc.point + shift,
                ..sc
            };
            let Some((arc, arc_end, miss)) = arc_to_point(at, end) else {
                continue;
            };
            let length = arc.len() as f64;
            if miss < TOLERANCE && best.as_ref().is_none_or(|b| length < b.0) {
                let mut all: Vec<Vector2> = q.iter().map(|x| *x + shift).collect();
                all.extend(arc);
                best = Some((length, p + shift, all, arc_end));
            }
        }
    }
    best.map(|(_, start, q, end)| (start, q, end))
}

/// Fillet between the lines `(p, u)` and `(b, v)` through `x`: the radius
/// of the circle tangent to both whose arc between them passes `x`.
fn fillet_radius_through(p: Vector2, u: Vector2, b: Vector2, v: Vector2, x: Vector2) -> Option<f64> {
    let pi = intersect(p, u, b, v)?;
    let bisector = unit(v - u)?;
    let delta = cross(u, v).atan2(u.dot(&v)).abs();
    let (sh, ch) = ((delta / 2.0).sin(), (delta / 2.0).cos());
    let w = x - pi;
    let (qa, qb, qc) = (sh * sh, -2.0 * bisector.dot(&w), w.dot(&w));
    let disc = qb * qb - 4.0 * qa * qc;
    if qa <= 1e-15 || disc < 0.0 {
        return None;
    }
    [(-qb - disc.sqrt()) / (2.0 * qa), (-qb + disc.sqrt()) / (2.0 * qa)]
        .into_iter()
        .filter(|k| *k > 0.0)
        .find(|k| {
            // `x` on the arc: on the PI's side of the chord between the
            // tangent points.
            let t = k * sh;
            let (t1, t2) = (pi - u * t, pi + v * t);
            cross(t2 - t1, x - t1) * cross(t2 - t1, pi - t1) >= 0.0
        })
        .map(|k| k * ch)
}

/// Arc leaving the line `(p, u)` and ending at `end` along `d`: where it
/// leaves the line and its state there.
fn arc_to_direction(p: Vector2, u: Vector2, end: Vector2, d: Vector2) -> Option<(Vector2, State)> {
    let offset = cross(u, end - p);
    let den = 1.0 - u.dot(&d);
    if offset.abs() < 1e-12 || den.abs() < 1e-12 {
        return None;
    }
    let sign = offset.signum();
    let radius = offset / (sign * den);
    if radius.is_nan() || radius <= 0.0 {
        return None;
    }
    let center = end + left(d) * (sign * radius);
    let touch = p + u * (center - p).dot(&u);
    Some((
        touch,
        State {
            point: touch,
            heading: heading(u),
            curvature: sign / radius,
        },
    ))
}

/// Circle of a fixed arc: centre, signed curvature, angle of its end.
fn arc_circle(a: Vector2, m: Vector2, c: Vector2) -> Option<(Vector2, f64, f64)> {
    let (center, radius, ccw) = circle(a, m, c)?;
    let k = if ccw { 1.0 / radius } else { -1.0 / radius };
    Some((center, k, (c.y - center.y).atan2(c.x - center.x)))
}

/// State on the circle `(center, k)` at `angle`.
fn on_circle(center: Vector2, k: f64, angle: f64) -> State {
    State {
        point: center + direction(angle) * (1.0 / k.abs()),
        heading: angle + if k > 0.0 { PI / 2.0 } else { -PI / 2.0 },
        curvature: k,
    }
}

/// Centre of the circle a state is on.
fn center_of(s: State) -> Vector2 {
    s.point + left(direction(s.heading)) * (1.0 / s.curvature)
}

/// Roots of two equations in two unknowns by Newton's method from each
/// seed.
fn newton2(f: impl Fn(f64, f64) -> Option<(f64, f64)>, seeds: &[(f64, f64)]) -> Vec<(f64, f64)> {
    let mut roots: Vec<(f64, f64)> = Vec::new();
    for &(mut x, mut y) in seeds {
        for _ in 0..60 {
            let Some((f0, g0)) = f(x, y) else { break };
            let (hx, hy) = (1e-7 * (1.0 + x.abs()), 1e-7 * (1.0 + y.abs()));
            let (Some((fx, gx)), Some((fy, gy))) = (f(x + hx, y), f(x, y + hy)) else {
                break;
            };
            let (a, b, c, d) = ((fx - f0) / hx, (fy - f0) / hy, (gx - g0) / hx, (gy - g0) / hy);
            let det = a * d - b * c;
            if det.abs() < 1e-14 {
                break;
            }
            let (dx, dy) = ((d * f0 - b * g0) / det, (a * g0 - c * f0) / det);
            x -= dx;
            y -= dy;
            if !(x.is_finite() && y.is_finite()) {
                break;
            }
            if dx.abs() < 1e-12 * (1.0 + x.abs()) && dy.abs() < 1e-12 * (1.0 + y.abs()) {
                break;
            }
        }
        if f(x, y).is_some_and(|(f, g)| f.hypot(g) < 1e-6)
            && !roots.iter().any(|r| (r.0 - x).abs() < 1e-6 && (r.1 - y).abs() < 1e-6)
        {
            roots.push((x, y));
        }
    }
    roots
}

/// A group between two fixed arcs: it leaves the first circle at an
/// angle solved together with one free value, and arrives on the second
/// circle. `parts(k1, k2, value)` lays the group's pieces. Of the
/// solutions, the one leaving nearest the first arc's stored end. Returns
/// the departure angle and the solved pieces.
fn between_circles(
    first: (Vector2, Vector2, Vector2),
    second: (Vector2, Vector2, Vector2),
    parts: impl Fn(f64, f64, f64) -> Option<Vec<(f64, f64, f64)>>,
    values: &[f64],
    shape: SpiralShape,
) -> Option<(State, Vec<Vector2>, State)> {
    let (c1, k1, end_angle) = arc_circle(first.0, first.1, first.2)?;
    let (c2, k2, _) = arc_circle(second.0, second.1, second.2)?;
    let lay = |angle: f64, value: f64| -> Option<(State, Vec<Vector2>, State)> {
        let from = on_circle(c1, k1, angle);
        let (q, end) = shaped_pieces(from, &parts(k1, k2, value)?, shape)?;
        Some((from, q, end))
    };
    let residual = |angle: f64, value: f64| {
        let parts = parts(k1, k2, value)?;
        // No spiral group turns more than twice round.
        if parts.iter().map(|(a, b, l)| a.abs().max(b.abs()) * l).sum::<f64>() > 4.0 * TAU {
            return None;
        }
        let end = shaped_end(on_circle(c1, k1, angle), &parts, shape)?;
        let miss = center_of(end) - c2;
        Some((miss.x, miss.y))
    };
    let seeds: Vec<(f64, f64)> = (-12..=12)
        .flat_map(|i| values.iter().map(move |v| (end_angle + 0.1 * f64::from(i), *v)))
        .collect();
    let (angle, value) = newton2(residual, &seeds)
        .into_iter()
        .filter(|(angle, value)| parts(k1, k2, *value).is_some_and(|p| p.iter().all(|x| x.2 >= -1e-9)) && angle.is_finite())
        .min_by(|a, b| normalize(a.0 - end_angle).abs().total_cmp(&normalize(b.0 - end_angle).abs()))?;
    lay(angle, value)
}

/// Spiral out of a fixed arc and a reverse spiral into a curve through
/// `through` (or of `radius`) ending at `end`: the departure on the arc
/// (and the radius) solved; of the solutions, the shortest curve to `end`.
fn reverse_from_circle(
    arc: (Vector2, Vector2, Vector2),
    spiral_out: f64,
    spiral_in: f64,
    radius: Option<f64>,
    through: Vector2,
    end: Vector2,
    shape: SpiralShape,
) -> Option<(State, Vec<Vector2>, State)> {
    let (c1, k1, end_angle) = arc_circle(arc.0, arc.1, arc.2)?;
    let parts = |r: f64| [(k1, 0.0, spiral_out), (0.0, -k1.signum() / r, spiral_in)];
    let lay = |angle: f64, r: f64| -> Option<(State, Vec<Vector2>, State)> {
        if r.is_nan() || r <= 0.0 {
            return None;
        }
        let from = on_circle(c1, k1, angle);
        let (q, sc) = shaped_pieces(from, &parts(r), shape)?;
        Some((from, q, sc))
    };
    let sc_at = |angle: f64, r: f64| (r > 0.0).then(|| shaped_end(on_circle(c1, k1, angle), &parts(r), shape)).flatten();
    let seeds: Vec<(f64, f64)> = (-30..=30)
        .flat_map(|i| {
            [10.0, 50.0, 200.0, 1000.0, 5000.0]
                .into_iter()
                .map(move |r| (end_angle + 0.1 * f64::from(i), radius.unwrap_or(r)))
        })
        .collect();
    let roots = match radius {
        // One unknown: the second equation pins the radius.
        Some(r) => newton2(
            |angle, rr| {
                let sc = sc_at(angle, r)?;
                Some((end.distance(&center_of(sc)) - r, rr - r))
            },
            &seeds,
        ),
        None => newton2(
            |angle, r| {
                let c = center_of(sc_at(angle, r)?);
                Some((end.distance(&c) - r, through.distance(&c) - r))
            },
            &seeds,
        ),
    };
    roots
        .into_iter()
        .filter_map(|(angle, r)| {
            let (from, mut q, sc) = lay(angle, r)?;
            let (arc, arc_end, miss) = arc_to_point(sc, end)?;
            (miss < TOLERANCE).then(|| {
                let length = arc.len();
                q.extend(arc);
                (length, from, q, arc_end)
            })
        })
        .min_by_key(|(length, ..)| *length)
        .map(|(_, from, q, end)| (from, q, end))
}

/// A superelevation diagram view (`AECC_SUPERELEVATION_DIAGRAM_VIEW`) of
/// an alignment: its name and the alignment whose superelevation it shows.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct SuperelevationView {
    /// The view's name (`Superelevation View - (1)`, ...).
    pub name: String,
    /// The alignment the view shows.
    pub alignment: u64,
}

/// A superelevation diagram view's record: its name in the text stream
/// (third string), then its alignment among its references (a hard
/// pointer after the record's owner).
pub(super) fn superelevation_view(strings: &[String], refs: &[(u64, u8)]) -> Option<SuperelevationView> {
    let alignment = match refs {
        [(.., 4), (alignment, 5), ..] => *alignment,
        _ => return None,
    };
    (alignment != 0).then_some(())?;
    Some(SuperelevationView { name: strings.get(2)?.clone(), alignment })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fmt::Write as _;


    #[test]
    fn reads_and_places_elements_floating_on_the_next_one() {
        // A10-FLOAT-NEXT (hakanaktt/acadrust#1052): a fixed line, an arc
        // floating on it (constraint 9) and a line floating on the arc
        // (constraint 6); the record's raw data, list from bit 2973.
        const RECORD_HEX: &str = concat!(
            "be40c09c31ea38013801000003000000a400000024000000cdcccccc0cd4c1406666666666409d400000000000000000",
            "00000000000000000000000000000000000000000000f03f000000000000f03f00000000000000000000000000000000",
            "9a9999999999c93f000000000000f03f000000000000000041006500630063004400620041006c00690067006e006d00",
            "65006e0074002000280041006500630063004c0061006e00640031003300300029000000840000000600000005000000",
            "0000000000d4c1400000000000409d400000000000000000000000000034c2400000000000409d400000000000000000",
            "000000000034c2400000000000409f4000000000000000000000000000d4c1400000000000409f400000000000000000",
            "0000000000d4c1400000000000409d4000000000000000000800000015000000ab400010eaa12a0a84022f81082a0240",
            "880005a045c343baa827cec1f2800000000000000000000000000000002407480d03881a060080800020490140a00000",
            "00000f4c1400000000000409f40000000000034c2400000000000409f40008040001020000000000000f0bf000000000",
            "0003c2fd010000000000003c2fd0920481a020000000001a982800000000000813c80008080002044190390200000000",
            "000014102aa4060000000000001650240d000000000000001000000000000000840405024090290317c0888208032803",
            "1803180248036803800208036003480338037003680328037003a004a23080100033003600378030803a003480370033",
            "8010003600348037003280100030803700320010003080100033003600378030803a0034803700338010003080390031",
            "80100030803a003a003080318034003280320010003a00378010003a00340032801000328037003a0034803a003c8010",
            "00308033003a003280390010003a0034003280368021c8200620060005a008c0098009e008200a8005a009c008a00b00",
            "0a8015555554b80d5110405270c65270c640524b4c50",
        );
        let data: Vec<u8> = (0..RECORD_HEX.len() / 2)
            .map(|i| u8::from_str_radix(&RECORD_HEX[i * 2..i * 2 + 2], 16).unwrap())
            .collect();
        let elements = element_list_at(&data, 2973, data.len() * 8).expect("the list reads");
        assert_eq!(elements.len(), 3);
        assert_eq!(elements[1].kind, AlignmentElementKind::FloatingArcOnNext { start: Vector2::new(9128.0, 1936.0) });
        assert_eq!(elements[2].kind, AlignmentElementKind::FloatingLineOnNext { length: 64.0 });
        let runs = raw_polylines(&elements);
        assert_eq!(runs.len(), 1);
        let run = &runs[0];
        let near = |a: Vector2, b: Vector2| a.distance(&b) < 1e-6;
        assert!(near(run[0], Vector2::new(9128.0, 1872.0)), "{:?}", run[0]);
        assert!(near(*run.last().unwrap(), Vector2::new(9320.0, 2000.0)));
        // The arc's points keep radius 64 about (9192, 1936).
        let center = Vector2::new(9192.0, 1936.0);
        assert!(run.iter().any(|p| (p.distance(&center) - 64.0).abs() < 1e-6 && p.x > 9130.0 && p.x < 9190.0));
    }

    #[test]
    fn reads_the_best_fit_arc_in_a_recorded_alignment() {
        // Align-4.dwg's AECC_ALIGNMENT entity, main data stream — recorded
        // 2026-11-25 (artifact bfa_probe1.out, the entity record's bits
        // 2597..13352). The seven-element list runs from bit 3017 to the
        // body's end at 13352; the best-fit arc holds its sixth record
        // (chain id 8, between the fixed line id 4 and
        // the element id 9; type 258, constraint 46): 16 regression points
        // (the drawing's 16 COGO points, best-fit sequence order) and the
        // fitted radius 334.3905128049457, exact against the live
        // `AlignmentArc.Radius` (read-only capture cap.d010.align4.oracle).
        const BODY_HEX: &str = concat!(
    "000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000",
    "000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000",
    "000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000",
    "000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000",
    "000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000",
    "000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000",
    "000000000000000000000000000000000000000000000000000000000000000000000000eaa12a0a84022f81082a0440",
    "880005a0426828d0c1a0c8018639eb8006a0480000000002822502f17329a7a646d502407480d03880a0e00808000204",
    "901906a22b7dbcbdf5ae40d6424023f2cdaf4039a84a687b0db14026a4f8167ee3af400040400010248120c839cd4253",
    "43d86d8a013527c0b3f71d7a01e8f6e24ed5cd8a07b5206456632562000202000081241107420f47b71276ae6c503da9",
    "0322b3192b102b41f3009c55ecd029af7cf4fa186ad00020100004090000000000003c2fc000000000000f0bf4040000",
    "00000000f0bf47483202811d9fffffffffed080020080002048000000000001e17e000000000000785fa040000000000",
    "00785f8000000000001e17f20e81208000080000000000000000928000000000000034a0000000000000092800100800",
    "02048000000000001e17e000000000000785fa02000000000000785fa5c421044264411038fd2f4e6654acd00d47df1f",
    "34997ab4047022560e179137c03a6ac61332932cd0048c238fc9b69ab400ffffffff40627e25e7ab791acd00d83b8a01",
    "212dab404506ada3033c53e400b36509c9413acd00511d4980d768ab400ffffffffa0e64bd6faca22cd0096e72148e51",
    "fab404d034f879243e3b4027cc37325922acd00420b08874656ab400ffffffff40e37fdd0e868a46cd00ae2c262a1f82",
    "ab40460b6f123b74636c01474e1acaaa42cd00a05ca4849c55ab400ffffffff40a0b56983396f66cd00de259cdd9e96a",
    "b404105e80c5cc433bc01679b0dae177acd006004bccb1361ab400ffffffff4121f634e41503decd0076a0ce447d47ab",
    "40460d9d2b777ec31403b78d455b17cacd005c3da705336aab400ffffffff416104051bb3b45ad100dcb21b6241bbab4",
    "04d0c75b45f9df3ac00f613ddf59086d1005125f21bbf89ab400ffffffff4221f7aebd9f20cad100742d4ec91f6cab40",
    "42083b7d5a88f34401315397bcecaad100716e87118691ab400ffffffff41a25f086b4b5542d1006c10765249e4ab404",
    "80aff546f13d31c0113439005f96ad100337536ffb7c7ab400ffffffff41e18eb5986525ced100f29162099283ab4047",
    "8979afb060f454033bb706fa3d6ed1009c8622ad2bc9ab400ffffffff42639673f9ef516ed1001e24b3a73a26ac40438",
    "1e77b1f48e42c0091df3e6d85ced1002c9f316edaecab400ffffffff4323a4817edef62ad100a4a59f5e83c5ab404d00",
    "d711366113e402196790a93dded1002ad8d55b67f3ab400ffffffff42a187089febb68ad1000eda966e44faab4047060",
    "9ecf75513b4009d72394d423ed1008dcd82374b20ac400ffffffff436106699c21f1d6d10074b03a90c663ac404587a4",
    "d0b4dfb44c0186f71338ee52d10064f1b436aa2aac400ffffffff42e27f2b6d22a2bad1009ad99d700d58ac404c0f5f0",
    "b6bcbd16400cc84aa287aaad100ba7933e1e65eac400ffffffff43a15c3909ca264ed100723dba146988ac404a09957c",
    "753833ec014f0688804ab2d100ce498c672064ac404ffffffff43e40c84282127bcb5147fcce880664255143d5568817",
    "2f267c3ccbd58807fffffff814020000812000000000000785f8000000000001e17e810000000000001e17e000000000",
    "000785fa0284a1100002000000000000006029200000000000180a48000000000000034a06f99e272f766daa0124f20c",
    "29d2956a05480ac2116b0f9f854a3d34014723cf84c6c502a880245fbf3758704040641a88adf6f2f7d6b9035909008f",
    "cb36bd02c186b1952a02c103635e92d3bf6ebd0288adf6f2f7d6b9035909008fcb36bd02405014060000000000101410",
    "16108b587cfc2a51e9a00a391e7c263600000000000005940405555520281204814818be040000000000000000000000",
    "000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000",
    "000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000",
    "0000000000000000000000000000000000000000000000"
        );
        let data: Vec<u8> = (0..BODY_HEX.len() / 2)
            .map(|i| u8::from_str_radix(&BODY_HEX[i * 2..i * 2 + 2], 16).unwrap())
            .collect();
        let elements = element_list_at(&data, 3017, 13352).expect("the recorded list reads");
        assert_eq!(elements.len(), 7);
        let (id, previous, next) = (elements[5].id, elements[5].previous, elements[5].next);
        assert_eq!((id, previous, next), (8, 4, 9));
        let AlignmentElementKind::BestFitArc { radius, points, before_radius, after_radius } = &elements[5].kind else {
            panic!("the sixth record is the best-fit arc, got {:?}", elements[5].kind);
        };
        assert_eq!(*radius, 334.3905128049457);
        assert_eq!(points.len(), 16);
        // The record's two unmapped runs, decoded as read: the Align-4
        // record carries data in both — not zeros (the 162-bit run holds
        // raw doubles at its head, the second-to-last point's projection)
        // — so a replay must carry them, not invent them.
        assert_eq!(before_radius, "0011111111111111111111111111111111010000111110010000001100100001000010100000100");
        assert_eq!(after_radius, "001100110010000100101010100010100001111010101010101101000100000010111001011110010011001111100001111001100101111010101100010000000011111111111111111111111111111111");
        /// A source point, then its projection and its offset.
        type SourcePoint = ((f64, f64), (f64, f64, f64));
        // The regression order and every source point: the drawing's 16
        // COGO points, exact to the last digit.
        let source: [SourcePoint; 16] = [
            ((4946.598537323272, 3531.644439264879), (4940.790223638506, 3508.8046586739692, -23.56675805666822)),
            ((4934.870765300845, 3478.5644648740818), (4942.314243486424, 3508.4209006164824, 30.770312360118908)),
            ((5000.698226307105, 3471.947815951843), (5002.393705140944, 3499.137748957991, 27.2427440863583)),
            ((5009.635273216262, 3521.06086844726), (5008.6667866006765, 3498.805699478442, -22.27623200083906)),
            ((5081.3586178035885, 3531.310284499762), (5086.521175616967, 3504.5386637454358, -27.264843314971642)),
            ((5111.250079724353, 3491.7446655817866), (5106.770848386904, 3509.0996525061037, 17.923701752640568)),
            ((5142.929386496836, 3549.6277016311487), (5153.392547101769, 3524.8732600851586, -26.87489732256637)),
            ((5170.782832140915, 3510.0620827131734), (5162.2341292696765, 3528.7618524858776, 20.561169965079102)),
            ((5200.83523719073, 3570.1432072539374), (5210.492216397139, 3555.8593689935747, -17.24196284769232)),
            ((5235.28554383977, 3521.7852278521686), (5211.5615044789865, 3556.5853052892035, 42.117400598987786)),
            ((5211.830017007164, 3603.114560697707), (5235.381283728206, 3574.4266219622423, -37.11684244457541)),
            ((5258.741079278502, 3554.7565812959383), (5239.309248229843, 3577.701872522962, 30.06796380529505)),
            ((5282.929598317104, 3581.1336562291317), (5263.313774964808, 3600.1469078899304, 27.318203903356732)),
            ((5237.484503245506, 3633.887819131889), (5268.2336237871505, 3605.3324486298243, -41.96328870089627)),
            ((5294.657361733406, 3628.0262498214843), (5290.1192957240155, 3631.450936897859, 5.6852902016229905)),
            ((5267.536899689198, 3652.2052362632758), (5292.070810482214, 3634.063290008554, -30.512997111212485)),
        ];
        for (point, (source, (px, py, offset))) in points.iter().zip(source) {
            assert_eq!(point.point, Vector2::new(source.0, source.1));
            assert_eq!(point.offset, offset);
            assert_eq!(point.projection, Vector2::new(px, py));
        }
    }


    #[test]
    fn reads_the_application_best_fit_line_stored_as_a_line() {
        // S1.dwg — a five-point best-fit LINE created in Civil 3D 2027
        // (`CreateBestFitAlignment`, spirals off, max radius 1000; saved
        // 2026-11-26, report oracle bfa_S1_bestfit_report.txt). This
        // release writes the created fit as a plain fixed line through the
        // fit's endpoint projections — no best-fit regression record — so
        // the `(258, Some(46))` arm must not fire here. The line runs from
        // point 1's on-entity projection to point 5's, exact against the
        // recorded report (E 1239.4997 / N 1023.8391 … E 999.7178 /
        // N 1003.2938).
        const BODY_HEX: &str = concat!(
    "BE40C09CAD6A38013801000003000000A400000024000000D9DDA2CC8A3E8F40D4DE3298265B8F400000000000000000",
    "00000000000000000000000000000000000000000000F03F000000000000F03F00000000000000000000000000000000",
    "9A9999999999C93F000000000000F03F000000000000000041006500630063004400620041006C00690067006E006D00",
    "65006E0074002000280041006500630063004C0061006E00640031003300300029000000840000000600000005000000",
    "0C11D6FFBD3D8F40071266CB595A8F400000000000000000CFD00BAEFF5D9340071266CB595A8F400000000000000000",
    "CFD00BAEFF5D9340DAEF787CB6FE8F4000000000000000000C11D6FFBD3D8F40DAEF787CB6FE8F400000000000000000",
    "0C11D6FFBD3D8F40071266CB595A8F4000000000000000000800000015000000AB400010EAA12A0A84022F81082A0240",
    "880005A044D7F714E8C769458E800000000000000000000000000000002407480D03880A0200808000204901ACFD00BA",
    "EFF5D9340DAEF787CB6FE8F400C11D6FFBD3D8F40071266CB595A8F40AA90180000000000005940A405024090290317C",
    "08882080328031803180248036803800208036003480338037003680328037003A00521E8200D800D200CE00DC00DA00",
    "CA00DC00E80040005A00400050006200520155090154937150149CAD149CAD10148ABB943F",
        );
        let data: Vec<u8> = (0..BODY_HEX.len() / 2)
            .map(|i| u8::from_str_radix(&BODY_HEX[i * 2..i * 2 + 2], 16).unwrap())
            .collect();
        let elements = element_list_at(&data, 2973, 3463).expect("the recorded list reads");
        assert_eq!(elements.len(), 1);
        let (id, previous, next) = (elements[0].id, elements[0].previous, elements[0].next);
        assert_eq!((id, previous, next), (1, 0, 0));
        assert_eq!(
            elements[0].kind,
            AlignmentElementKind::FixedLine {
                start: Vector2::new(1239.4996873708913, 1023.8391045997807),
                end: Vector2::new(999.7177731250717, 1003.2938449835063),
            }
        );
    }

    #[test]
    fn reads_the_application_best_fit_arc_stored_as_tangent_lines() {
        // S2.dwg — a five-point best-fit ARC created in Civil 3D 2027
        // (same session and options as the line above; saved 2026-11-26,
        // report oracle bfa_S2re_bestfit_report.txt). The fit wrapped past
        // a full circle (a tangent-to-tangent R 200 proposal, offsets
        // 0 / -46.791 / -165.270 / -46.791 / 0), and this release stored
        // the created alignment as the two tangent fixed lines — again no
        // best-fit regression record. The lines run tangent to the fit at
        // points 1 and 5 (the generating circle's E/N center 1000/1100,
        // r 200) and their total span 2268.515 is the live
        // `Alignment.Length` (bridge read at save time).
        const BODY_HEX: &str = concat!(
    "BE40C09CF4AA38013801000003000000A4000000240000002B8FF8BC4A61894075666666663091400000000000000000",
    "00000000000000000000000000000000000000000000F03F000000000000F03F00000000000000000000000000000000",
    "9A9999999999C93F000000000000F03F000000000000000041006500630063004400620041006C00690067006E006D00",
    "65006E0074002000280041006500630063004C0061006E00640031003300300029000000840000000600000005000000",
    "5EC22BF07D6089400F0000000030914000000000000000006856B1FCFFBF92400F000000003091400000000000000000",
    "6856B1FCFFBF9240CA4A73DA8374A14000000000000000005EC22BF07D608940CA4A73DA8374A1400000000000000000",
    "5EC22BF07D6089400F0000000030914000000000000000000800000015000000AB400010EAA12A0A84022F81082A0240",
    "880005A0419FA376D87BD423E0800000000000000000000000000000002407480D03880A04008080002049019026856B",
    "1FCFFBF92400F000000003091406856B1FCFFBF9240CA4A73DA8374A14000404000102481203342B58FE7FDFC9206525",
    "39ED41BA50A02F6115F83EB044A00983E9594EA0C92055480C0000000000002CA0520281204814818BE0444104019401",
    "8C018C012401B401C0010401B001A4019C01B801B4019401B801D00290F41006C00690067006E006D0065006E0074002",
    "0002D002000280031002900AA8480AA49B8A80A4E7A2A4E7A280A455DCA1",
        );
        let data: Vec<u8> = (0..BODY_HEX.len() / 2)
            .map(|i| u8::from_str_radix(&BODY_HEX[i * 2..i * 2 + 2], 16).unwrap())
            .collect();
        let elements = element_list_at(&data, 2973, 3796).expect("the recorded list reads");
        assert_eq!(elements.len(), 2);
        let (id, previous, next) = (elements[0].id, elements[0].previous, elements[0].next);
        assert_eq!((id, previous, next), (1, 0, 2));
        let (id, previous, next) = (elements[1].id, elements[1].previous, elements[1].next);
        assert_eq!((id, previous, next), (2, 1, 0));
        assert_eq!(
            elements[0].kind,
            AlignmentElementKind::FixedLine {
                start: Vector2::new(1199.999987383746, 1100.0000000000034),
                end: Vector2::new(1199.999987383746, 2234.2575260189815),
            }
        );
        assert_eq!(
            elements[1].kind,
            AlignmentElementKind::FixedLine {
                start: Vector2::new(1199.999987383746, 2234.2575260189815),
                end: Vector2::new(812.0614932459537, 1168.404002458269),
            }
        );
    }

    fn v(x: f64, y: f64) -> Vector2 {
        Vector2::new(x, y)
    }
    #[test]
    fn reads_a_superelevation_block_with_one_lane() {
        let bl = |v: i32| match v {
            0 => "10".to_string(),
            -1 => format!("00{}", "1".repeat(32)),
            _ => format!("01{:08b}", v),
        };
        let node = format!("{}{}{}{}", bl(2), bl(-1), bl(2), bl(-1));
        let bd50 = format!("00{}", 50.0f64.to_le_bytes().iter().map(|b| format!("{b:08b}")).collect::<String>());
        let s = [
            // B, one curve, B; its entry: node, BL 0, B, BL 1, B.
            format!("0{}0", bl(1)),
            format!("{node}{}0{}0", bl(0), bl(1)),
            // The curve: node, B; node, B 0, no settings, 10 bits, then a
            // critical station (kind 1, BL, BL 3), one lane, and the end.
            format!("{node}0{node}00 0001010000 {}{}{}", bl(1), bl(0), bl(3)),
            format!("{}{bd50}10 0", bl(10)),
            format!("{node}{}10 {}{}{} {}{}{bd50}10 0", bl(0), bl(1), bl(0), bl(1), bl(3), bl(10)),
            format!("{node}{}10 {}", bl(0), bl(0)),
            // The lane table: 4 empty groups, BL 0, BL 0, BL 0 (no cross
            // segments).
            format!("{}{}{}{} {}{}{}", bl(0), bl(0), bl(0), bl(0), bl(0), bl(0), bl(0)),
        ]
        .concat();
        let s: Vec<u8> = s.bytes().filter(|b| *b == b'0' || *b == b'1').collect();
        let data: Vec<u8> = s.chunks(8).map(|c| c.iter().enumerate().fold(0u8, |a, (i, b)| a | ((b - b'0') << (7 - i)))).collect();
        let mut bits = Bits::new(&data, 0, s.len());
        assert_eq!(superelevation(&mut bits), Some(1));
        assert_eq!(bits.pos, s.len());
    }

    #[test]
    fn reads_an_automatic_curve_widening_region() {
        // Civil 3D 2026's AddAutoWidenings, curve 9 widened on its inside
        // only by 1.2 m with 12 m in and 21 m out, then the nominal region
        // after it (#1417).
        let bl = |v: i32| match v {
            0 => "10".to_string(),
            _ => format!("01{:08b}", v),
        };
        let bd = |v: f64| format!("00{}", v.to_le_bytes().iter().map(|b| format!("{b:08b}")).collect::<String>());
        let head = |values: [f64; 5], kind: i32, element: i32| {
            format!("{}{}{}{}", values.map(bd).concat(), bl(kind), bl(element), bl(element))
        };
        let s = [
            head([-4.7, 339.85, 385.51, 342.54, 384.62], 8, 30),
            [bd(1.2), bd(12.0), bd(21.0), bl(9), bl(0), bl(1)].concat(),
            head([-3.5, 415.51, 735.99, 414.62, 735.99], 2, 31),
            [0, 0, 0, 0, 0, 3].map(bl).concat(),
        ]
        .concat();
        let s: Vec<u8> = s.bytes().collect();
        let data: Vec<u8> = s.chunks(8).map(|c| c.iter().enumerate().fold(0u8, |a, (i, b)| a | ((b - b'0') << (7 - i)))).collect();
        let mut bits = Bits::new(&data, 0, s.len());
        let widened = offset_region(&mut bits).expect("the widening reads");
        assert_eq!((widened.kind, widened.offset, widened.parent_start), (8, -4.7, 339.85));
        assert_eq!(
            widened.curve_widening,
            Some(CurveWidening { width: 1.2, entry: 12.0, exit: 21.0, curve: 9, sides: 1 })
        );
        let nominal = offset_region(&mut bits).expect("the region after it reads");
        assert_eq!((nominal.kind, nominal.offset, nominal.curve_widening), (2, -3.5, None));
        assert_eq!(bits.pos, s.len());
    }

    #[test]
    fn reads_a_lanes_only_superelevation_block() {
        // After a start-station change: B 0, no curves, B 1, one more bit
        // (0), then one lane (side 1, inside 0, lane 1) and its two entries.
        let bl = |v: i32| match v {
            0 => "10".to_string(),
            -1 => format!("00{}", "1".repeat(32)),
            _ => format!("01{:08b}", v),
        };
        let bd = |v: f64| format!("00{}", v.to_le_bytes().iter().map(|b| format!("{b:08b}")).collect::<String>());
        let entry = |kind: i32, fields: &[i32]| {
            let mut e = bl(kind);
            if kind == 0 {
                e += "10";
            }
            for f in fields {
                e += &bl(*f);
            }
            format!("{e}{}{}{}{} 0{}10{}", bl(0), bl(0), bd(0.5), "01", bl(-1), bl(-1))
        };
        let s = [
            // B 0, BL 0 curves, B 0 (the cross table follows), B 0.
            format!("0{}0 0", bl(0)),
            format!("{}{}{}{} {}{}{}", bl(1), bl(1), bl(0), bl(1), bl(0), bl(0), bl(0)),
            entry(8, &[1, 0, 1, 1]),
            entry(0, &[2]),
            // BL 0, BL 0, one cross segment (side 1, inside 0, lane 1).
            format!("{}{}{}{}{}{}", bl(0), bl(0), bl(1), bl(1), bl(0), bl(1)),
        ]
        .concat();
        let s: Vec<u8> = s.bytes().filter(|b| *b == b'0' || *b == b'1').collect();
        let data: Vec<u8> = s.chunks(8).map(|c| c.iter().enumerate().fold(0u8, |a, (i, b)| a | ((b - b'0') << (7 - i)))).collect();
        let mut bits = Bits::new(&data, 0, s.len());
        assert_eq!(superelevation(&mut bits), Some(0));
        assert_eq!(bits.pos, s.len());
    }

    #[test]
    fn reads_the_type_after_a_lanes_only_block_and_after_the_writers_empty_list() {
        // The application's lanes-only superelevation block (Align-2's
        // shape) is followed by the type directly: the block's element-id
        // list only accompanies curves. The writer's records put an empty
        // list (`BL 0`) after a `BL 0` selector instead; a `BL 0` before
        // the type is that list, never a type.
        let bl = |v: i32| match v {
            0 => "10".to_string(),
            -1 => format!("00{}", "1".repeat(32)),
            _ => format!("01{:08b}", v),
        };
        let bd64 = |v: f64| format!("00{}", v.to_le_bytes().iter().map(|b| format!("{b:08b}")).collect::<String>());
        // The lanes-only block, the body of the block test above (one
        // lane, its two entries): the application's record sets the
        // tail selector to 1 and ends the block at the closing pair —
        // the cross-segment table accompanies a 0 selector only.
        let bd = |v: f64| format!("00{}", v.to_le_bytes().iter().map(|b| format!("{b:08b}")).collect::<String>());
        let entry = |kind: i32, fields: &[i32]| {
            let mut e = bl(kind);
            if kind == 0 {
                e += "10";
            }
            for f in fields {
                e += &bl(*f);
            }
            format!("{e}{}{}{}{} 0{}10{}", bl(0), bl(0), bd(0.5), "01", bl(-1), bl(-1))
        };
        let block = [
            format!("0{}1 0", bl(0)),
            format!("{}{}{}{} {}{}{}", bl(1), bl(1), bl(0), bl(1), bl(0), bl(0), bl(0)),
            entry(8, &[1, 0, 1, 1]),
            entry(0, &[2]),
            format!("{}{}", bl(0), bl(0)),
        ]
        .concat();
        // Head: BL 0 equations, BL 1, BL 0 speeds, BD 100, BL 1 selector.
        let head = format!("10 {} 10 {} {}", bl(1), bd64(100.0), bl(1));
        // A centerline's tail: BL 1 type, BL 2, 2, 2, 0, 3.
        let tail = format!("{}{}{}{}{}{}", bl(1), bl(2), bl(2), bl(2), bl(0), bl(3));
        let bits_to_data = |s: String| {
            let s: Vec<u8> = s.bytes().filter(|b| *b == b'0' || *b == b'1').collect();
            s.chunks(8).map(|c| c.iter().enumerate().fold(0u8, |a, (i, b)| a | ((b - b'0') << (7 - i)))).collect::<Vec<u8>>()
        };
        // The application's form: block, then the type.
        let data = bits_to_data(format!("{head}{block}{tail}"));
        assert_eq!(typed_at(&data, 0, data.len() * 8, 0.0, 200.0, true).map(|(k, _)| k), Some(AlignmentType::Centerline));
        // The writer's form: BL 0 selector, BL 0 empty list, the type.
        let data = bits_to_data(format!("10 {} 10 {} {}{}", bl(1), bd64(100.0), bl(0), tail));
        assert_eq!(typed_at(&data, 0, data.len() * 8, 0.0, 200.0, true).map(|(k, _)| k), Some(AlignmentType::Centerline));
    }

    #[test]
    fn arc_leaves_line_and_reaches_point() {
        // Line along +x; a quarter circle of radius 10 from (5, 0) ends at (15, 10).
        let (touch, q, end) = arc_from_line_to_point(v(0.0, 0.0), v(1.0, 0.0), 10.0, v(15.0, 10.0)).unwrap();
        assert!(touch.distance(&v(5.0, 0.0)) < 1e-9);
        assert!(q.last().unwrap().distance(&v(15.0, 10.0)) < TOLERANCE);
        assert!((end.heading - PI / 2.0).abs() < 1e-6);
    }

    #[test]
    fn japanese_cubic_ends_where_its_offset_says() {
        // X + X^3 / (40 R^2) = L, y(X) = X^2 / (6 R), slope X / (2 R).
        let (r, length) = (200.0, 200.0);
        let start = State { point: v(0.0, 0.0), heading: 0.0, curvature: 0.0 };
        let (q, end) = spiral(start, 1.0 / r, true, length, SpiralShape::JapaneseCubic);
        let x: f64 = 195.341_3;
        assert!((x + x.powi(3) / (40.0 * r * r) - length).abs() < 1e-3);
        assert!(q.last().unwrap().distance(&v(x, x * x / (6.0 * r))) < 1e-3);
        assert!((end.heading - (x / (2.0 * r)).atan()).abs() < 1e-6);
    }

    #[test]
    fn outward_spiral_retraces_the_inward_one() {
        // Leaving the inward spiral's curved end backwards, with its
        // curvature reversed, an outward spiral of the same shape comes
        // back to where the inward one began.
        for shape in [
            SpiralShape::Clothoid,
            SpiralShape::Bloss,
            SpiralShape::Sinusoidal,
            SpiralShape::Biquadratic,
            SpiralShape::JapaneseCubic,
            SpiralShape::CubicParabola,
            SpiralShape::SineHalfWave,
        ] {
            let start = State { point: v(10.0, 20.0), heading: 0.3, curvature: 0.0 };
            let (_, end) = spiral(start, -1.0 / 150.0, true, 120.0, shape);
            let back = State { heading: end.heading + PI, curvature: 1.0 / 150.0, ..end };
            let (_, home) = spiral(back, 1.0 / 150.0, false, 120.0, shape);
            assert!(home.point.distance(&start.point) < 0.05, "{shape:?}: {:?}", home.point);
            assert!(normalize(home.heading - (start.heading + PI)).abs() < 1e-3, "{shape:?}");
        }
    }

    const DRAWN: [SpiralShape; 7] = [
        SpiralShape::Clothoid,
        SpiralShape::SineHalfWave,
        SpiralShape::JapaneseCubic,
        SpiralShape::Bloss,
        SpiralShape::CubicParabola,
        SpiralShape::Sinusoidal,
        SpiralShape::Biquadratic,
    ];

    #[test]
    fn a_shaped_end_is_where_the_drawn_points_end() {
        let s = State { point: v(10.0, 20.0), heading: 0.3, curvature: 0.0 };
        for shape in DRAWN {
            for k in [1.0 / 150.0, -1.0 / 150.0] {
                for parts in [[(0.0, k, 60.0), (k, k, 20.0)], [(k, 0.0, 60.0), (0.0, 0.0, 20.0)]] {
                    let (_, drawn) = shaped_pieces(State { curvature: parts[0].0, ..s }, &parts, shape).unwrap();
                    let end = shaped_end(State { curvature: parts[0].0, ..s }, &parts, shape).unwrap();
                    assert!(drawn.point.distance(&end.point) < 1e-5, "{shape:?} {k}: {}", drawn.point.distance(&end.point));
                    assert!((drawn.heading - end.heading).abs() < 1e-9, "{shape:?} {k}");
                    assert_eq!(drawn.curvature, end.curvature);
                }
            }
        }
    }

    /// The elements in order, linked.
    fn chain(kinds: Vec<AlignmentElementKind>) -> Vec<AlignmentElement> {
        let n = kinds.len() as i16;
        kinds
            .into_iter()
            .zip(1..)
            .map(|(kind, id)| AlignmentElement { id, previous: id - 1, next: if id == n { 0 } else { id + 1 }, kind })
            .collect()
    }

    /// The one run the elements are drawn as, or `None` when it breaks.
    fn one_run(kinds: Vec<AlignmentElementKind>) -> Option<Vec<Vector2>> {
        let runs = raw_polylines(&chain(kinds));
        let [run] = &runs[..] else { return None };
        // No part starts away from the end of the one before it.
        assert!(run.windows(2).all(|w| w.iter().all(|p| p.x.is_finite() && p.y.is_finite())));
        Some(run.clone())
    }

    /// The spiral groups between fixed elements meet both of them, in the
    /// shape they store; one of a shape not decoded is left out.
    #[test]
    fn spiral_groups_are_solved_with_their_own_shape() {
        use AlignmentElementKind as K;
        let turned = |a: f64| v(500.0, 0.0) + direction(a) * 400.0;
        let into = K::FixedLine { start: v(0.0, 0.0), end: v(400.0, 0.0) };
        let out = K::FixedLine { start: v(500.0, 0.0) + direction(0.4) * 100.0, end: turned(0.4) };
        let groups: [fn(SpiralShape) -> K; 4] = [
            |shape| K::FreeSpiralCurveSpiral { spiral_in: 60.0, radius: 300.0, spiral_out: 40.0, shape },
            |shape| K::FreeSpiralSpiralLines { spiral_in: 60.0, spiral_out: 40.0, shape },
            |shape| K::FreeSpiralBetweenLines { length: 80.0, incurve: true, shape },
            |shape| K::FreeSpiralBetweenLines { length: 80.0, incurve: false, shape },
        ];
        for group in groups {
            let mut middles = Vec::new();
            for shape in DRAWN {
                let run = one_run(vec![into.clone(), group(shape), out.clone()]).unwrap_or_else(|| panic!("{shape:?}"));
                // It leaves along the first line and arrives on the second.
                assert!(run[0].distance(&v(0.0, 0.0)) < 1e-9);
                assert!(run.last().unwrap().distance(&turned(0.4)) < 1e-9, "{shape:?}");
                let kinks = run.windows(3).filter(|w| w[0] != w[1] && w[1] != w[2]).map(|w| normalize(heading(w[2] - w[1]) - heading(w[1] - w[0])).abs());
                assert!(kinks.fold(0.0, f64::max) < 0.02, "{shape:?}");
                middles.push(run[run.len() / 2]);
            }
            assert!(middles[1..].iter().all(|m| m.distance(&middles[0]) > 1e-4), "drawn as a clothoid");
            assert!(raw_polylines(&chain(vec![into.clone(), group(SpiralShape::Other(264)), out.clone()])).len() == 2);
        }
    }

    /// Solving notes what each element was made of; the notes of one alignment do not stay for the next.
    #[test]
    fn solving_again_keeps_no_more_notes() {
        use AlignmentElementKind as K;
        let elements = chain(vec![
            K::FixedLine { start: v(0.0, 0.0), end: v(400.0, 0.0) },
            K::FreeSpiralCurveSpiral { spiral_in: 60.0, radius: 300.0, spiral_out: 40.0, shape: DRAWN[0] },
            K::FixedLine { start: v(500.0, 0.0) + direction(0.4) * 100.0, end: v(500.0, 0.0) + direction(0.4) * 400.0 },
        ]);
        let notes = || {
            raw_polylines(&elements);
            WALKED.with(|w| w.borrow().len())
        };
        let first = notes();
        assert!(first > 0);
        assert_eq!(notes(), first);
    }

    /// A clothoid, whose groups were right already, and each other shape
    /// between a fixed arc and what follows.
    #[test]
    fn spiral_groups_next_to_a_fixed_arc_are_solved_with_their_own_shape() {
        use AlignmentElementKind as K;
        let arc = K::FixedArc { start: v(0.0, 0.0), mid: v(300.0 * 0.2f64.sin(), 300.0 * (1.0 - 0.2f64.cos())), end: v(300.0 * 0.4f64.sin(), 300.0 * (1.0 - 0.4f64.cos())) };
        let from = arc_start_state(v(0.0, 0.0), v(300.0 * 0.2f64.sin(), 300.0 * (1.0 - 0.2f64.cos())), v(300.0 * 0.4f64.sin(), 300.0 * (1.0 - 0.4f64.cos())));
        let k = from.curvature;
        for shape in DRAWN {
            // A spiral out of the arc's end, then the line it runs into.
            let (_, end) = shaped_pieces(end_of(from, &[(k, k, 0.4 * 300.0)]), &[(k, 0.0, 70.0)], shape).unwrap();
            let line = K::FixedLine { start: end.point + direction(end.heading) * 5.0, end: end.point + direction(end.heading) * 90.0 };
            let run = one_run(vec![arc.clone(), K::FreeSpiral { shape }, line]).unwrap_or_else(|| panic!("{shape:?}"));
            assert!(run.iter().any(|p| p.distance(&end.point) < 1e-6), "{shape:?}");
            // Reverse spirals onto the curve through a point, the arc cut
            // where they leave it.
            let (out, back) = ((k, 0.0, 40.0), (0.0, -1.0 / 200.0, 30.0));
            let at = shaped_end(end_of(from, &[(k, k, 0.3 * 300.0)]), &[out, back, (-1.0 / 200.0, -1.0 / 200.0, 50.0)], shape).unwrap();
            let group = K::FloatingSpiralSpiralCurve { spiral_out: 40.0, spiral_in: 30.0, radius: 200.0, end: at.point, shape };
            let run = one_run(vec![arc.clone(), group]).unwrap_or_else(|| panic!("{shape:?}"));
            assert!(run.last().unwrap().distance(&at.point) < TOLERANCE, "{shape:?}");
        }
        let compound = |shape| K::CompoundSpiral { start: v(0.0, 0.0), direction: v(1.0, 0.0), start_radius: 300.0, length: 50.0, end_radius: 100.0, clockwise: false, shape };
        assert!(one_run(vec![compound(SpiralShape::Clothoid)]).is_some());
        assert!(one_run(vec![compound(SpiralShape::Bloss)]).is_none(), "no other shape is known between two curvatures");
    }

    #[test]
    fn an_offset_spiral_follows_its_parents_shape() {
        use AlignmentElementKind as K;
        let offset = |shape, from, to| K::OffsetSpiral { point: v(0.0, 0.0), direction: v(1.0, 0.0), start_radius: 0.0, length: 60.0, end_radius: 200.0, clockwise: false, offset: 5.0, from, to, shape };
        let clothoid = one_run(vec![offset(SpiralShape::Clothoid, 0.0, 1.0)]).unwrap();
        assert_eq!(one_run(vec![offset(SpiralShape::Other(1_048_832), 0.0, 1.0)]).unwrap(), clothoid);
        let bloss = one_run(vec![offset(SpiralShape::Other(1_048_835), 0.0, 1.0)]).unwrap();
        assert!(bloss.last().unwrap().distance(clothoid.last().unwrap()) > 0.1);
        assert!(one_run(vec![offset(SpiralShape::Bloss, 0.2, 1.0)]).is_none());
        assert!(one_run(vec![offset(SpiralShape::Other(264), 0.0, 1.0)]).is_none());
    }

    #[test]
    fn fillet_joins_line_to_fixed_arc() {
        // Line along +x on y = 0; a fixed arc clockwise around (0, 20),
        // radius 10, from its bottom over the left to its top. A fillet of
        // radius 5 around (0, 5) leaves the line at the origin and meets
        // the arc at its bottom.
        let line = PendingLine {
            start: v(-100.0, 0.0),
            direction: v(1.0, 0.0),
            end: v(-1.0, 0.0),
        };
        let (q, end) = fillet_then_arc(&line, 5.0, v(0.0, 10.0), v(-10.0, 20.0), v(0.0, 30.0)).unwrap();
        assert!(q[0].distance(&v(0.0, 0.0)) < 1e-9);
        assert!(q.iter().any(|p| p.distance(&v(0.0, 10.0)) < TOLERANCE));
        assert!(q.iter().any(|p| p.distance(&v(-10.0, 20.0)) < 0.1));
        assert!(end.point.distance(&v(0.0, 30.0)) < TOLERANCE);
    }

    #[test]
    fn fixed_arc_hands_over_to_fillet_and_line() {
        // The same join travelled backwards: the arc from its top over the
        // left to its bottom, the fillet, then the line along -x.
        let (q, end) = arc_then_fillet(v(0.0, 30.0), v(-10.0, 20.0), v(0.0, 10.0), 5.0, v(-1.0, 0.0), v(-1.0, 0.0)).unwrap();
        assert!(q[0].distance(&v(0.0, 30.0)) < 1e-9);
        assert!(end.point.distance(&v(0.0, 0.0)) < TOLERANCE);
        assert!((normalize(end.heading - PI)).abs() < 1e-9);
    }

    #[test]
    fn reads_a_design_speed_of_zero() {
        // BL 0 equations, BL 1, BL 1 speed: BL 1, BD 0 station, BD 0 speed, GUID.
        let s = format!("10 0100000001 0100000001 0100000001 10 10 {}", "0".repeat(128));
        let s: Vec<u8> = s.bytes().filter(|b| *b == b'0' || *b == b'1').collect();
        let data: Vec<u8> = s.chunks(8).map(|c| c.iter().enumerate().fold(0u8, |a, (i, b)| a | ((b - b'0') << (7 - i)))).collect();
        let (equations, speeds, pos) = post_cache_at(&data, 0, s.len(), 0.0, 200.0, true).unwrap();
        assert!(equations.is_empty());
        assert_eq!(speeds, vec![DesignSpeed { station: 0.0, speed: 0.0 }]);
        assert_eq!(pos, s.len());
    }

    #[test]
    fn reads_the_applications_superelevation_form() {
        // The application's own form (Align-Superelevation-4.dwg): after
        // the body head each curve carries an opaque settings template
        // run of file-specific length, then the stations in kind order.
        // Two stations of the sample's Curve.1 (element 3) with the
        // sample's stored offsets: the begin normal crown of the ending
        // region (+40.17391304347825 from the curve's end) and the end
        // full super (0 from the curve's end).
        let bl = |v: i32| match v {
            0 => "10".to_string(),
            -1 => format!("00{}", "1".repeat(32)),
            _ => format!("01{:08b}", v),
        };
        let bd = |v: f64| format!("00{}", v.to_le_bytes().iter().map(|b| format!("{b:08b}")).collect::<String>());
        let node = format!("{}{}{}{}", bl(3), bl(-1), bl(3), bl(-1));
        let station = |kind: i32, offset: f64, region: f64, slopes: &[f64]| {
            let mut s = format!("{}{}{}{}0{node}{}", bl(3), bl(kind), bd(offset), bd(region), bl(slopes.len() as i32));
            for (side, inside, lane, slope) in [(1, 0, 1, slopes[0]), (2, 0, 1, slopes[1])] {
                write!(
                    s,
                    "{}{}{}{}{}{}{}0{node}{}{}",
                    bl(side),
                    bl(inside),
                    bl(lane),
                    bl(3),
                    bl(kind),
                    bd(offset),
                    bd(region),
                    bd(0.0),
                    bd(slope)
                )
                .unwrap();
            }
            s
        };
        let s = [
            // B, one curve, B; its head entry: node, BL 0, B, BL 1, B.
            format!("0{}0", bl(1)),
            format!("{node}{}0{}0", bl(0), bl(1)),
            // The curve: node, B; node, B 1, a 40-bit settings template
            // run, 10 bits, BL 0, BL 2 stations, then B 0, B.
            format!("{node}0{node}1 {} {}{}{}", "0".repeat(40), "0".repeat(10), bl(0), bl(2)),
            format!("{}{}{}", station(1, 40.17391304347825, 1.0, &[-0.02, -0.02]), station(4, 0.0, 1.0, &[0.046, 0.046]), "100"),
            // An unmapped lane table tail.
            "0".repeat(64),
        ]
        .concat();
        let s: Vec<u8> = s.bytes().filter(|b| *b == b'0' || *b == b'1').collect();
        let data: Vec<u8> = s.chunks(8).map(|c| c.iter().enumerate().fold(0u8, |a, (i, b)| a | ((b - b'0') << (7 - i)))).collect();
        let mut bits = Bits::new(&data, 0, s.len());
        let curves = real_superelevation(&mut bits, None).unwrap();
        assert_eq!(curves.len(), 1);
        let curve = &curves[0];
        assert_eq!(curve.element, 3);
        assert_eq!(curve.stations.len(), 2);
        assert_eq!(curve.stations[0].kind, 1);
        assert_eq!(curve.stations[0].offset, 40.17391304347825);
        assert!(curve.stations[0].ending);
        assert_eq!(curve.stations[0].slopes, [-0.02, 0.0, -0.02, 0.0, 0.0, 0.0, 0.0, 0.0]);
        assert_eq!(curve.stations[1].kind, 4);
        assert_eq!(curve.stations[1].offset, 0.0);
        assert!(curve.stations[1].ending);
    }

    #[test]
    fn rejects_a_drifted_real_superelevation_read() {
        // The same block with one flipped bit inside the station's cross
        // segment kind: no candidate settings length parses the block,
        // and the reader gives up.
        let bl = |v: i32| match v {
            0 => "10".to_string(),
            -1 => format!("00{}", "1".repeat(32)),
            _ => format!("01{:08b}", v),
        };
        let bd = |v: f64| format!("00{}", v.to_le_bytes().iter().map(|b| format!("{b:08b}")).collect::<String>());
        let node = format!("{}{}{}{}", bl(3), bl(-1), bl(3), bl(-1));
        let s = [
            format!("0{}0", bl(1)),
            format!("{node}{}0{}0", bl(0), bl(1)),
            format!("{node}0{node}1{}{}{}{}", "0".repeat(40), "0".repeat(10), bl(0), bl(1)),
            // One station (level crown, beginning region, 28 from the
            // curve's start) with its one segment.
            format!("{}{}{}{}0{node}{}", bl(3), bl(7), bd(28.0), bd(0.0), bl(1)),
            format!("{}{}{}{}{}{}{}0{node}{}{}100", bl(1), bl(0), bl(1), bl(3), bl(7), bd(28.0), bd(0.0), bd(0.0), bd(0.046)),
        ]
        .concat();
        let data: Vec<u8> = s.as_bytes().chunks(8).map(|c| c.iter().enumerate().fold(0u8, |a, (i, b)| a | ((b - b'0') << (7 - i)))).collect();
        let mut bits = Bits::new(&data, 0, s.len());
        assert_eq!(real_superelevation(&mut bits, None).map(|c| c.len()), Some(1));
        // The second `BL 7` is the cross segment's kind.
        let flip = s.match_indices(&bl(7)).nth(1).unwrap().0 + 3;
        let flipped = format!("{}{}{}", &s[..flip], if &s[flip..flip + 1] == "0" { "1" } else { "0" }, &s[flip + 1..]);
        let data: Vec<u8> = flipped.as_bytes().chunks(8).map(|c| c.iter().enumerate().fold(0u8, |a, (i, b)| a | ((b - b'0') << (7 - i)))).collect();
        let mut bits = Bits::new(&data, 0, s.len());
        assert_eq!(real_superelevation(&mut bits, None), None);
    }

    #[test]
    fn reads_a_plan_point_key() {
        // BL 0x06034486 (00 + four bytes, low first), then two RD.
        let mut bits = String::from("00");
        for b in 0x0603_4486u32.to_le_bytes().iter().chain(1.5f64.to_le_bytes().iter()).chain((-2.25f64).to_le_bytes().iter()) {
            write!(bits, "{b:08b}").unwrap();
        }
        let data: Vec<u8> = bits.as_bytes().chunks(8).map(|c| c.iter().fold(0u8, |v, d| v << 1 | u8::from(*d == b'1'))).collect();
        let mut b = Bits::new(&data, 0, bits.len());
        assert_eq!(read_key(&mut b), Some((0x0603_4486, KeyValue::Point([1.5, -2.25]))));
        assert_eq!(b.pos, bits.len());
    }
    /// The application's real-form curve-list close: Earthworks-1's
    /// `Centerline (1)` superelevation block with the second vintage's
    /// 2-bit settings template run replaced by 16 zero bits (the run is
    /// opaque and skipped unread; 16 bits sit above the candidate floor
    /// so the walk reaches the station list, which is the record's own
    /// bits from the 10-bit tail on). The walk must stop with the lane
    /// table's four group heads directly under it — the close is the
    /// last curve's `BL 0` alone — and the groups read `2, 2, 2, 2`
    /// (the record's eight lanes, both shoulders each side).
    #[test]
    fn the_real_forms_curve_list_close_leaves_the_lane_table_at_the_stop() {
    const BLOCK: &str = concat!(
        "0010000000100100000100001111111111111111111111111111111101000001000011111111111111111111111111111111",
        "1000100000001001000001000011111111111111111111111111111111010000010000111111111111111111111111111111",
        "1100100000100001111111111111111111111111111111101000001000011111111111111111111111111111111100000000",
        "0000000000110100001001000011000100000011010000000100110010001011001011110000011100100000011000110010",
        "0110110101000000010010000010000111111111111111111111111111111110100000100001111111111111111111111111",
        "1111111010000100001000000011001000000010100000011010000000100110010001011001011110000011100100000011",
        "0001100100110110101000000010010000010000111111111111111111111111111111110100000100001111111111111111",
        "1111111111111111100001111011000101001010111001000111111000010111101010010100101111110100000001010000",
        "0001010000000101000000110100000001001100100010110010111100000111001000000110001100100110110101000000",
        "0100100000100001111111111111111111111111111111101000001000011111111111111111111111111111111100001111",
        "0110001010010101110010001111110000101111010100101001011111101000000101001000000010100000011010000000",
        "1001100100010110010111100000111001000000110001100100110110101000000010010000010000111111111111111111",
        "1111111111111101000001000011111111111111111111111111111111100001111011000101001010111001000111111000",
        "0101111010100101001011111101000000100100000001010000000101000000110100000001001100100010110010111100",
        "0001110010000001100011001001101101010000000100100000100001111111111111111111111111111111101000001000",
        "0111111111111111111111111111111111000011110110001010010101110010001111110000101111010100101001011111",
        "1010000000110010000001001000000110100000001001100100010110010111100000111001000000110001100100110110",
        "1010000000100100000100001111111111111111111111111111111101000001000011111111111111111111111111111111",
        "1000100110101001100110011001100110011001100110011001101010011011111101000000010100000001010000001001",
        "0000001101000000010011001000101100101111000001110010000001100011001001101101010000000100100000100001",
        "1111111111111111111111111111111010000010000111111111111111111111111111111111000011110110001010010101",
        "1100100011111100001011110101001010000111111010000001010010000001001000000110100000001001100100010110",
        "0101111000001110010000001100011001001101101010000000100100000100001111111111111111111111111111111101",
        "0000010000111111111111111111111111111111111000011110110001010010101110010001111110000101111010100101",
        "0010111111010000001001000000010100000010010000001101000000010011001000101100101111000001110010000001",
        "1000110010011011010100000001001000001000011111111111111111111111111111111010000010000111111111111111",
        "1111111111111111110000111101100010100101011100100011111100001011110101001010000111111010000001101000",
        "0000100110010001011111111011110100111110110100101101111011101100100000001001000001000011111111111111",
        "1111111111111111110100000100001111111111111111111111111111111101000010000100000001100100000001010000",
        "0011010000000100110010001011111111011110100111110110100101101111011101100100000001001000001000011111",
        "1111111111111111111111111110100000100001111111111111111111111111111111110000111101100010100101011100",
        "1000111111000010111101010010100101111110100000001010000000101000000010100000011010000000100110010001",
        "0111111110111101001111101101001011011110111011001000000010010000010000111111111111111111111111111111",
        "1101000001000011111111111111111111111111111111100001111011000101001010111001000111111000010111101010",
        "0101001011111101000000101001000000010100000011010000000100110010001011111111011110100111110110100101",
        "1011110111011001000000010010000010000111111111111111111111111111111110100000100001111111111111111111",
        "1111111111111100001111011000101001010111001000111111000010111101010010100101111110100000010010000000",
        "1010000000101000000110100000001001100100010111111110111101001111101101001011011110111011001000000010",
        "0100000100001111111111111111111111111111111101000001000011111111111111111111111111111111100001111011",
        "0001010010101110010001111110000101111010100101001011111101000000011001000000100100000011010000000100",
        "1100100010111111110111101001111101101001011011110111011001000000010010000010000111111111111111111111",
        "1111111111101000001000011111111111111111111111111111111100010011010100110011001100110011001100110011",
        "0011001101010011011111101000000010100000001010000001001000000110100000001001100100010111111110111101",
        "0011111011010010110111101110110010000000100100000100001111111111111111111111111111111101000001000011",
        "1111111111111111111111111111111000011110110001010010101110010001111110000101111010100101000011111101",
        "0000001010010000001001000000110100000001001100100010111111110111101001111101101001011011110111011001",
        "0000000100100000100001111111111111111111111111111111101000001000011111111111111111111111111111111100",
        "0100110101001100110011001100110011001100110011001101010011011111101000000100100000001010000001001000",
        "0001101000000010011001000101111111101111010011111011010010110111101110110010000000100100000100001111",
        "1111111111111111111111111111010000010000111111111111111111111111111111111000011110110001010010101110",
        "0100011111100001011110101001010000111111010000001101000000110010010000000010100000111010001111111010",
        "0110111110010100100100000010001000001000011111111111111111111111111111111010000010000111111111111111",
        "1111111111111111101000010000100000001100100000001010000001101000000110010010000000010100000111010001",
        "1111110100110111110010100100100000010001000001000011111111111111111111111111111111010000010000111111",
        "1111111111111111111111111110001101101011001110111101110101001111100011101001011010101110111111010000",
        "0001010000000101000000010100000011010000001100100100000000101000001110100011111110100110111110010100",
        "1001000000100010000010000111111111111111111111111111111110100000100001111111111111111111111111111111",
        "1100011011010110011101111011101010011111000111010010110101011101111110100000010100100000001010000001",
        "1010000001100100100000000101000001110100011111110100110111110010100100100000010001000001000011111111",
        "1111111111111111111111110100000100001111111111111111111111111111111110001101101011001110111101110101",
        "0011111000111010010110101011001111110100000010010000000101000000010100000011010000001100100100000000",
        "1010000011101000111111101001101111100101001001000000100010000010000111111111111111111111111111111110",
        "1000001000011111111111111111111111111111111100011011010110011101111011101010011111000111010010110101",
        "0110011111101000000011001000000100100000011010000001100100100000000101000001110100011111110100110111",
        "1100101001001000000100010000010000111111111111111111111111111111110100000100001111111111111111111111",
        "1111111111100011011010110011101111011101010011111000111010010110101011101111110100000001010000000101",
        "0000001001000000110100000011001001000000001010000011101000111111101001101111100101001001000000100010",
        "0000100001111111111111111111111111111111101000001000011111111111111111111111111111111100011011010110",
        "0111011110111010100111110001110100101101010111011111101000000101001000000100100000011010000001100100",
        "1000000001010000011101000111111101001101111100101001001000000100010000010000111111111111111111111111",
        "1111111101000001000011111111111111111111111111111111100011011010110011101111011101010011111000111010",
        "0101101010110011111101000000100100000001010000001001000000110100000011001001000000001010000011101000",
        "1111111010011011111001010010010000001000100000100001111111111111111111111111111111101000001000011111",
        "1111111111111111111111111111000110110101100111011110111010100111110001110100101101010111011111101000",
        "0001101000001000011100000000000001000010110000000010110011100001001010010110000000100100000100001111",
        "1111111111111111111111111111010000010000111111111111111111111111111111110100001000010000000110010000",
        "0001010000001101000001000011100000000000001000010110000000010110011100001001010010110000000100100000",
        "1000011111111111111111111111111111111010000010000111111111111111111111111111111111000110110101100111",
        "0111101110101001111100011101001011010101110111111010000000101000000010100000001010000001101000001000",
        "0111000000000000010000101100000000101100111000010010100101100000001001000001000011111111111111111111",
        "1111111111110100000100001111111111111111111111111111111110001101101011001110111101110101001111100011",
        "1010010110101011101111110100000010100100000001010000001101000001000011100000000000001000010110000000",
        "0101100111000010010100101100000001001000001000011111111111111111111111111111111010000010000111111111",
        "1111111111111111111111110001101101011001110111101110101001111100011101001011010101100111111010000001",
        "0010000000101000000010100000011010000010000111000000000000010000101100000000101100111000010010100101",
        "1000000010010000010000111111111111111111111111111111110100000100001111111111111111111111111111111110",
        "0011011010110011101111011101010011111000111010010110101011001111110100000001100100000010010000001101",
        "0000010000111000000000000010000101100000000101100111000010010100101100000001001000001000011111111111",
        "1111111111111111111110100000100001111111111111111111111111111111110001101101011001110111101110101001",
        "1111000111010010110101011101111110100000001010000000101000000100100000011010000010000111000000000000",
        "0100001011000000001011001110000100101001011000000010010000010000111111111111111111111111111111110100",
        "0001000011111111111111111111111111111111100011011010110011101111011101010011111000111010010110101011",
        "1011111101000000101001000000100100000011010000010000111000000000000010000101100000000101100111000010",
        "0101001011000000010010000010000111111111111111111111111111111110100000100001111111111111111111111111",
        "1111111100011011010110011101111011101010011111000111010010110101011001111110100000010010000000101000",
        "0001001000000110100000100001110000000000000100001011000000001011001110000100101001011000000010010000",
        "0100001111111111111111111111111111111101000001000011111111111111111111111111111111100011011010110011",
        "1011110111010100111110001110100101101010111011111101000000110100000110001100001011100011101000100000",
        "0010101011000110111001110110110000001000100000100001111111111111111111111111111111101000001000011111",
        "1111111111111111111111111110100001000010000000110010000000101000000110100000110001100001011100011101",
        "0001000000010101011000110111001110110110000001000100000100001111111111111111111111111111111101000001",
        "0000111111111111111111111111111111111000011110110001010010101110010001111110000101111010100101001011",
        "1111010000000101000000010100000001010000001101000001100011000010111000111010001000000010101011000110",
        "1110011101101100000010001000001000011111111111111111111111111111111010000010000111111111111111111111",
        "1111111111110000111101100010100101011100100011111100001011110101001010010111111010000001010010000000",
        "1010000001101000001100011000010111000111010001000000010101011000110111001110110110000001000100000100",
        "0011111111111111111111111111111111010000010000111111111111111111111111111111111000011110110001010010",
        "1011100100011111100001011110101001010010111111010000001001000000010100000001010000001101000001100011",
        "0000101110001110100010000000101010110001101110011101101100000010001000001000011111111111111111111111",
        "1111111110100000100001111111111111111111111111111111110000111101100010100101011100100011111100001011",
        "1101010010100101111110100000001100100000010010000001101000001100011000010111000111010001000000010101",
        "0110001101110011101101100000010001000001000011111111111111111111111111111111010000010000111111111111",
        "1111111111111111111110001001101010011001100110011001100110011001100110011010100110111111010000000101",
        "0000000101000000100100000011010000011000110000101110001110100010000000101010110001101110011101101100",
        "0000100010000010000111111111111111111111111111111110100000100001111111111111111111111111111111110000",
        "1111011000101001010111001000111111000010111101010010100001111110100000010100100000010010000001101000",
        "0011000110000101110001110100010000000101010110001101110011101101100000010001000001000011111111111111",
        "1111111111111111110100000100001111111111111111111111111111111110001001101010011001100110011001100110",
        "0110011001100110101001101111110100000010010000000101000000100100000011010000011000110000101110001110",
        "1000100000001010101100011011100111011011000000100010000010000111111111111111111111111111111110100000",
        "1000011111111111111111111111111111111100001111011000101001010111001000111111000010111101010010100001",
        "1111101000000110100000110001011100011111010011110000011100010001011001100000110110111000000100010000",
        "0100001111111111111111111111111111111101000001000011111111111111111111111111111111010000100001000000",
        "0110010000000101000000110100000110001011100011111010011110000011100010001011001100000110110111000000",
        "1000100000100001111111111111111111111111111111101000001000011111111111111111111111111111111100001111",
        "0110001010010101110010001111110000101111010100101001011111101000000010100000001010000000101000000110",
        "1000001100010111000111110100111100000111000100010110011000001101101110000001000100000100001111111111",
        "1111111111111111111111010000010000111111111111111111111111111111111000011110110001010010101110010001",
        "1111100001011110101001010010111111010000001010010000000101000000110100000110001011100011111010011110",
        "0000111000100010110011000001101101110000001000100000100001111111111111111111111111111111101000001000",
        "0111111111111111111111111111111111000011110110001010010101110010001111110000101111010100101001011111",
        "1010000001001000000010100000001010000001101000001100010111000111110100111100000111000100010110011000",
        "0011011011100000010001000001000011111111111111111111111111111111010000010000111111111111111111111111",
        "1111111110000111101100010100101011100100011111100001011110101001010010111111010000000110010000001001",
        "0000001101000001100010111000111110100111100000111000100010110011000001101101110000001000100000100001",
        "1111111111111111111111111111111010000010000111111111111111111111111111111111000100110101001100110011",
        "0011001100110011001100110011010100110111111010000000101000000010100000010010000001101000001100010111",
        "0001111101001111000001110001000101100110000011011011100000010001000001000011111111111111111111111111",
        "1111110100000100001111111111111111111111111111111110000111101100010100101011100100011111100001011110",
        "1010010100001111110100000010100100000010010000001101000001100010111000111110100111100000111000100010",
        "1100110000011011011100000010001000001000011111111111111111111111111111111010000010000111111111111111",
        "1111111111111111110001001101010011001100110011001100110011001100110011010100110111111010000001001000",
        "0000101000000100100000011010000011000101110001111101001111000001110001000101100110000011011011100000",
        "0100010000010000111111111111111111111111111111110100000100001111111111111111111111111111111110000111",
        "1011000101001010111001000111111000010111101010010100001111110100000011010000011100101110001111101001",
        "1110000011100010001011110000000110001011000000100010000010000111111111111111111111111111111110100000",
        "1000011111111111111111111111111111111010000100001000000011001000000010100000011010000011100101110001",
        "1111010011110000011100010001011110000000110001011000000100010000010000111111111111111111111111111111",
        "1101000001000011111111111111111111111111111111100001111011000101001010111001000111111000010111101010",
        "0101001011111101000000010100000001010000000101000000110100000111001011100011111010011110000011100010",
        "0010111100000001100010110000001000100000100001111111111111111111111111111111101000001000011111111111",
        "1111111111111111111111000011110110001010010101110010001111110000101111010100101001011111101000000101",
        "0010000000101000000110100000111001011100011111010011110000011100010001011110000000110001011000000100",
        "0100000100001111111111111111111111111111111101000001000011111111111111111111111111111111101001000000",
        "1001000000010100000001010000001101000001110010111000111110100111100000111000100010111100000001100010",
        "1100000010001000001000011111111111111111111111111111111010000010000111111111111111111111111111111111",
        "0100100000001100100000010010000001101000001110010111000111110100111100000111000100010111100000001100",
        "0101100000010001000001000011111111111111111111111111111111010000010000111111111111111111111111111111",
        "1110001001101010011001100110011001100110011001100110011010100110111111010000000101000000010100000010",
        "0100000011010000011100101110001111101001111000001110001000101111000000011000101100000010001000001000",
        "0111111111111111111111111111111110100000100001111111111111111111111111111111110000111101100010100101",
        "0111001000111111000010111101010010100001111110100000010100100000010010000001101000001110010111000111",
        "1101001111000001110001000101111000000011000101100000010001000001000011111111111111111111111111111111",
        "0100000100001111111111111111111111111111111110100100000010010000000101000000100100000011010000011100",
        "1011100011111010011110000011100010001011110000000110001011000000100010000010000111111111111111111111",
        "1111111111101000001000011111111111111111111111111111111101001000000110100000111001001000001111111101",
        "1110100111111110100111011111001100010010000000100100000100001111111111111111111111111111111101000001",
        "0000111111111111111111111111111111110100001000010000000110010000000101000000110100000111001001000001",
        "1111111011110100111111110100111011111001100010010000000100100000100001111111111111111111111111111111",
        "1010000010000111111111111111111111111111111111000011110110001010010101110010001111110000101111010100",
        "1010010111111010000000101000000010100000001010000001101000001110010010000011111111011110100111111110",
        "1001110111110011000100100000001001000001000011111111111111111111111111111111010000010000111111111111",
        "1111111111111111111110000111101100010100101011100100011111100001011110101001010010111111010000001010",
        "0100000001010000001101000001110010010000011111111011110100111111110100111011111001100010010000000100",
        "1000001000011111111111111111111111111111111010000010000111111111111111111111111111111111010010000001",
        "0010000000101000000010100000011010000011100100100000111111110111101001111111101001110111110011000100",
        "1000000010010000010000111111111111111111111111111111110100000100001111111111111111111111111111111110",
        "1001000000011001000000100100000011010000011100100100000111111110111101001111111101001110111110011000",
        "1001000000010010000010000111111111111111111111111111111110100000100001111111111111111111111111111111",
        "1100010011010100110011001100110011001100110011001100110101001101111110100000001010000000101000000100",
        "1000000110100000111001001000001111111101111010011111111010011101111100110001001000000010010000010000",
        "1111111111111111111111111111111101000001000011111111111111111111111111111111100001111011000101001010",
        "1110010001111110000101111010100101000011111101000000101001000000100100000011010000011100100100000111",
        "1111101111010011111111010011101111100110001001000000010010000010000111111111111111111111111111111110",
        "1000001000011111111111111111111111111111111101001000000100100000001010000001001000000110100000111001",
        "0010000011111111011110100111111110100111011111001100010010000000100100000100001111111111111111111111",
        "1111111111010000010000111111111111111111111111111111111010010000001101000010000001010000010010000100",
        "1111010100010000011001110001010011010100000010001000001000011111111111111111111111111111111010000010",
        "0001111111111111111111111111111111101000010000100000001100100000001010000001101000010000001010000010",
        "0100001001111010100010000011001110001010011010100000010001000001000011111111111111111111111111111111",
        "0100000100001111111111111111111111111111111110001001101010011001100110011001100110011001100110011010",
        "1001101111110100000001010000000101000000010100000011010000100000010100000100100001001111010100010000",
        "0110011100010100110101000000100010000010000111111111111111111111111111111110100000100001111111111111",
        "1111111111111111111100010011010100110011001100110011001100110011001100110101001101111110100000010100",
        "1000000010100000011010000100000010100000100100001001111010100010000011001110001010011010100000010001",
        "0000010000111111111111111111111111111111110100000100001111111111111111111111111111111110001001101010",
        "0110011001100110011001100110011001100110101001001111110100000010010000000101000000010100000011010000",
        "1000000101000001001000010011110101000100000110011100010100110101000000100010000010000111111111111111",
        "1111111111111111101000001000011111111111111111111111111111111100010011010100110011001100110011001100",
        "1100110011001101010010011111101000000011001000000100100000011010000100000010100000100100001001111010",
        "1000100000110011100010100110101000000100010000010000111111111111111111111111111111110100000100001111",
        "1111111111111111111111111111100010011010100110011001100110011001100110011001100110101001101111110100",
        "0000010100000001010000001001000000110100001000000101000001001000010011110101000100000110011100010100",
        "1101010000001000100000100001111111111111111111111111111111101000001000011111111111111111111111111111",
        "1111000100110101001100110011001100110011001100110011001101010010011111101000000101001000000100100000",
        "0110100001000000101000001001000010011110101000100000110011100010100110101000000100010000010000111111",
        "1111111111111111111111111101000001000011111111111111111111111111111111100010011010100110011001100110",
        "0110011001100110011001101010010011111101000000100100000001010000001001000000110100001000000101000001",
        "0010000100111101010001000001100111000101001101010000001000100000100001111111111111111111111111111111",
        "1010000010000111111111111111111111111111111111000100110101001100110011001100110011001100110011001101",
        "0100110111111010000001101000010000011100000001101000011110100110100111001100111011101001101110000000",
        "1001000001000011111111111111111111111111111111010000010000111111111111111111111111111111110100001000",
        "0100000001100100000001010000001101000010000011100000001101000011110100110100111001100111011101001101",
        "1100000001001000001000011111111111111111111111111111111010000010000111111111111111111111111111111111",
        "0001001101010011001100110011001100110011001100110011010100110111111010000000101000000010100000001010",
        "0000011010000100000111000000011010000111101001101001110011001110111010011011100000001001000001000011",
        "1111111111111111111111111111110100000100001111111111111111111111111111111110001001101010011001100110",
        "0110011001100110011001100110101001101111110100000010100100000001010000001101000010000011100000001101",
        "0000111101001101001110011001110111010011011100000001001000001000011111111111111111111111111111111010",
        "0000100001111111111111111111111111111111110001001101010011001100110011001100110011001100110011010100",
        "1001111110100000010010000000101000000010100000011010000100000111000000011010000111101001101001110011",
        "0011101110100110111000000010010000010000111111111111111111111111111111110100000100001111111111111111",
        "1111111111111111100010011010100110011001100110011001100110011001100110101001001111110100000001100100",
        "0000100100000011010000100000111000000011010000111101001101001110011001110111010011011100000001001000",
        "0010000111111111111111111111111111111110100000100001111111111111111111111111111111110001001101010011",
        "0011001100110011001100110011001100110101001101111110100000001010000000101000000100100000011010000100",
        "0001110000000110100001111010011010011100110011101110100110111000000010010000010000111111111111111111",
        "1111111111111101000001000011111111111111111111111111111111100010011010100110011001100110011001100110",
        "0110011001101010010011111101000000101001000000100100000011010000100000111000000011010000111101001101",
        "0011100110011101110100110111000000010010000010000111111111111111111111111111111110100000100001111111",
        "1111111111111111111111111100010011010100110011001100110011001100110011001100110101001001111110100000",
        "0100100000001010000001001000000110100001000001110000000110100001111010011010011100110011101110100110",
        "1110000000100100000100001111111111111111111111111111111101000001000011111111111111111111111111111111",
        "1000100110101001100110011001100110011001100110011001101010011011111101000000110100001001000000100010",
        "0011111000101100001010101100001001101001010000110000001000100000100001111111111111111111111111111111",
        "1010000010000111111111111111111111111111111110100001000010000000110010000000101000000110100001001000",
        "0001000100011111000101100001010101100001001101001010000110000001000100000100001111111111111111111111",
        "1111111111010000010000111111111111111111111111111111111000011110110001010010101110010001111110000101",
        "1110101001010010111111010000000101000000010100000001010000001101000010010000001000100011111000101100",
        "0010101011000010011010010100001100000010001000001000011111111111111111111111111111111010000010000111",
        "1111111111111111111111111111110000111101100010100101011100100011111100001011110101001010010111111010",
        "0000010100100000001010000001101000010010000001000100011111000101100001010101100001001101001010000110",
        "0000010001000001000011111111111111111111111111111111010000010000111111111111111111111111111111111000",
        "0111101100010100101011100100011111100001011110101001010000111111010000001001000000010100000001010000",
        "0011010000100100000010001000111110001011000010101011000010011010010100001100000010001000001000011111",
        "1111111111111111111111111110100000100001111111111111111111111111111111110000111101100010100101011100",
        "1000111111000010111101010010100001111110100000001100100000010010000001101000010010000001000100011111",
        "0001011000010101011000010011010010100001100000010001000001000011111111111111111111111111111111010000",
        "0100001111111111111111111111111111111110001001101010011001100110011001100110011001100110011010100110",
        "1111110100000001010000000101000000100100000011010000100100000010001000111110001011000010101011000010",
        "0110100101000011000000100010000010000111111111111111111111111111111110100000100001111111111111111111",
        "1111111111111100001111011000101001010111001000111111000010111101010010100001111110100000010100100000",
        "0100100000011010000100100000010001000111110001011000010101011000010011010010100001100000010001000001",
        "0000111111111111111111111111111111110100000100001111111111111111111111111111111110000111101100010100",
        "1010111001000111111000010111101010010100001111110100000010010000000101000000100100000011010000100100",
        "0000100010001111100010110000101010110000100110100101000011000000100010000010000111111111111111111111",
        "1111111111101000001000011111111111111111111111111111111100001111011000101001010111001000111111000010",
        "1111010100101001011111101000000110100001001000010000011111111011110100111111110100110100111010101000",
        "0010000000100100000100001111111111111111111111111111111101000001000011111111111111111111111111111111",
        "0100001000010000000110010000000101000000110100001001000010000011111111011110100111111110100110100111",
        "0101010000010000000100100000100001111111111111111111111111111111101000001000011111111111111111111111",
        "1111111111000011110110001010010101110010001111110000101111010100101001011111101000000010100000001010",
        "0000001010000001101000010010000100000111111110111101001111111101001101001110101010000010000000100100",
        "0001000011111111111111111111111111111111010000010000111111111111111111111111111111111000011110110001",
        "0100101011100100011111100001011110101001010010111111010000001010010000000101000000110100001001000010",
        "0000111111110111101001111111101001101001110101010000010000000100100000100001111111111111111111111111",
        "1111111010000010000111111111111111111111111111111111000011110110001010010101110010001111110000101111",
        "0101001010000111111010000001001000000010100000001010000001101000010010000100000111111110111101001111",
        "1111010011010011101010100000100000001001000001000011111111111111111111111111111111010000010000111111",
        "1111111111111111111111111110000111101100010100101011100100011111100001011110101001010000111111010000",
        "0001100100000010010000001101000010010000100000111111110111101001111111101001101001110101010000010000",
        "0001001000001000011111111111111111111111111111111010000010000111111111111111111111111111111111000100",
        "1101010011001100110011001100110011001100110011010100110111111010000000101000000010100000010010000001",
        "1010000100100001000001111111101111010011111111010011010011101010100000100000001001000001000011111111",
        "1111111111111111111111110100000100001111111111111111111111111111111110000111101100010100101011100100",
        "0111111000010111101010010100001111110100000010100100000010010000001101000010010000100000111111110111",
        "1010011111111010011010011101010100000100000001001000001000011111111111111111111111111111111010000010",
        "0001111111111111111111111111111111110000111101100010100101011100100011111100001011110101001010000111",
        "1110100000010010000000101000000100100000011010000100100001000001111111101111010011111111010011010011",
        "1010101000001000000010010000010000111111111111111111111111111111110100000100001111111111111111111111",
        "1111111111100001111011000101001010111001000111111000010111101010010100101111111001000000100100000001",
        "1001000000010100000001010000000101000000010100000010010000001010010000000101000000100100000001010000",
        "0001010000001001000000011001000000100100000001010000000101000000100100000010010000001010010000001001",
        "0000001001000000010100000010",
    );

        let s: Vec<u8> = BLOCK.bytes().filter(|b| *b == b'0' || *b == b'1').collect();
        let data: Vec<u8> = s.chunks(8).map(|c| c.iter().enumerate().fold(0u8, |a, (i, b)| a | ((b - b'0') << (7 - i)))).collect();
        let mut bits = Bits::new(&data, 0, s.len());
        let curves = real_superelevation(&mut bits, None).expect("the block walks");
        assert_eq!(curves.len(), 1);
        assert_eq!(curves[0].element, 4);
        assert_eq!(curves[0].stations.len(), 12);
        assert_eq!(curves[0].stations[0].kind, 1);
        // The lane table's group heads at the stop: 4 x `BL n`,
        // n x (side, inside, lane).
        let mut lanes = Vec::new();
        for _ in 0..4 {
            let n = bits.bit_long().expect("group count");
            let mut group = Vec::new();
            for _ in 0..n {
                group.push([bits.bit_long().expect("side"), bits.bit_long().expect("inside"), bits.bit_long().expect("lane")]);
            }
            lanes.push((n, group));
        }
        assert_eq!(lanes, vec![
            (2, vec![[1, 0, 1], [1, 1, 1]]),
            (2, vec![[2, 0, 1], [2, 1, 1]]),
            (2, vec![[1, 0, 2], [1, 1, 2]]),
            (2, vec![[2, 0, 2], [2, 1, 2]]),
        ]);
    }
    /// The second vintage's curve settings run is two bits: Earthworks-1's
    /// `Centerline (1)` real-form block, verbatim (the run's own bits
    /// included). No candidate length in
    /// `REAL_SETTINGS_MIN_BITS..=REAL_SETTINGS_MAX_BITS` parses the
    /// station list under it — the run is shorter than the floor — so
    /// the reader refuses the block and the ten records' curve data
    /// stays unread. The refusal is the honest state until the
    /// template's internal grammar is mapped: the run carries no count
    /// word, and what varies against the vintage-1 records (1413 and
    /// 1479 bits) is its content. Honoring the exact 2-bit length walks
    /// all 12 stations, which pins the observation (see
    /// `REAL_SETTINGS_MIN_BITS`'s docs).
    #[test]
    fn the_second_vintages_two_bit_settings_run_stays_below_the_floor() {
    const VINTAGE_TWO_BLOCK: &str = concat!(
        "0010000000100100000100001111111111111111111111111111111101000001000011111111111111111111111111111111",
        "1000100000001001000001000011111111111111111111111111111111010000010000111111111111111111111111111111",
        "1100100000100001111111111111111111111111111111101000001000011111111111111111111111111111111100001101",
        "0000100100001100010000001101000000010011001000101100101111000001110010000001100011001001101101010000",
        "0001001000001000011111111111111111111111111111111010000010000111111111111111111111111111111110100001",
        "0000100000001100100000001010000001101000000010011001000101100101111000001110010000001100011001001101",
        "1010100000001001000001000011111111111111111111111111111111010000010000111111111111111111111111111111",
        "1110000111101100010100101011100100011111100001011110101001010010111111010000000101000000010100000001",
        "0100000011010000000100110010001011001011110000011100100000011000110010011011010100000001001000001000",
        "0111111111111111111111111111111110100000100001111111111111111111111111111111110000111101100010100101",
        "0111001000111111000010111101010010100101111110100000010100100000001010000001101000000010011001000101",
        "1001011110000011100100000011000110010011011010100000001001000001000011111111111111111111111111111111",
        "0100000100001111111111111111111111111111111110000111101100010100101011100100011111100001011110101001",
        "0100101111110100000010010000000101000000010100000011010000000100110010001011001011110000011100100000",
        "0110001100100110110101000000010010000010000111111111111111111111111111111110100000100001111111111111",
        "1111111111111111111100001111011000101001010111001000111111000010111101010010100101111110100000001100",
        "1000000100100000011010000000100110010001011001011110000011100100000011000110010011011010100000001001",
        "0000010000111111111111111111111111111111110100000100001111111111111111111111111111111110001001101010",
        "0110011001100110011001100110011001100110101001101111110100000001010000000101000000100100000011010000",
        "0001001100100010110010111100000111001000000110001100100110110101000000010010000010000111111111111111",
        "1111111111111111101000001000011111111111111111111111111111111100001111011000101001010111001000111111",
        "0000101111010100101000011111101000000101001000000100100000011010000000100110010001011001011110000011",
        "1001000000110001100100110110101000000010010000010000111111111111111111111111111111110100000100001111",
        "1111111111111111111111111111100001111011000101001010111001000111111000010111101010010100101111110100",
        "0000100100000001010000001001000000110100000001001100100010110010111100000111001000000110001100100110",
        "1101010000000100100000100001111111111111111111111111111111101000001000011111111111111111111111111111",
        "1111000011110110001010010101110010001111110000101111010100101000011111101000000110100000001001100100",
        "0101111111101111010011111011010010110111101110110010000000100100000100001111111111111111111111111111",
        "1111010000010000111111111111111111111111111111110100001000010000000110010000000101000000110100000001",
        "0011001000101111111101111010011111011010010110111101110110010000000100100000100001111111111111111111",
        "1111111111111010000010000111111111111111111111111111111111000011110110001010010101110010001111110000",
        "1011110101001010010111111010000000101000000010100000001010000001101000000010011001000101111111101111",
        "0100111110110100101101111011101100100000001001000001000011111111111111111111111111111111010000010000",
        "1111111111111111111111111111111110000111101100010100101011100100011111100001011110101001010010111111",
        "0100000010100100000001010000001101000000010011001000101111111101111010011111011010010110111101110110",
        "0100000001001000001000011111111111111111111111111111111010000010000111111111111111111111111111111111",
        "0000111101100010100101011100100011111100001011110101001010010111111010000001001000000010100000001010",
        "0000011010000000100110010001011111111011110100111110110100101101111011101100100000001001000001000011",
        "1111111111111111111111111111110100000100001111111111111111111111111111111110000111101100010100101011",
        "1001000111111000010111101010010100101111110100000001100100000010010000001101000000010011001000101111",
        "1111011110100111110110100101101111011101100100000001001000001000011111111111111111111111111111111010",
        "0000100001111111111111111111111111111111110001001101010011001100110011001100110011001100110011010100",
        "1101111110100000001010000000101000000100100000011010000000100110010001011111111011110100111110110100",
        "1011011110111011001000000010010000010000111111111111111111111111111111110100000100001111111111111111",
        "1111111111111111100001111011000101001010111001000111111000010111101010010100001111110100000010100100",
        "0000100100000011010000000100110010001011111111011110100111110110100101101111011101100100000001001000",
        "0010000111111111111111111111111111111110100000100001111111111111111111111111111111110001001101010011",
        "0011001100110011001100110011001100110101001101111110100000010010000000101000000100100000011010000000",
        "1001100100010111111110111101001111101101001011011110111011001000000010010000010000111111111111111111",
        "1111111111111101000001000011111111111111111111111111111111100001111011000101001010111001000111111000",
        "0101111010100101000011111101000000110100000011001001000000001010000011101000111111101001101111100101",
        "0010010000001000100000100001111111111111111111111111111111101000001000011111111111111111111111111111",
        "1110100001000010000000110010000000101000000110100000011001001000000001010000011101000111111101001101",
        "1111001010010010000001000100000100001111111111111111111111111111111101000001000011111111111111111111",
        "1111111111111000110110101100111011110111010100111110001110100101101010111011111101000000010100000001",
        "0100000001010000001101000000110010010000000010100000111010001111111010011011111001010010010000001000",
        "1000001000011111111111111111111111111111111010000010000111111111111111111111111111111111000110110101",
        "1001110111101110101001111100011101001011010101110111111010000001010010000000101000000110100000011001",
        "0010000000010100000111010001111111010011011111001010010010000001000100000100001111111111111111111111",
        "1111111111010000010000111111111111111111111111111111111000110110101100111011110111010100111110001110",
        "1001011010101100111111010000001001000000010100000001010000001101000000110010010000000010100000111010",
        "0011111110100110111110010100100100000010001000001000011111111111111111111111111111111010000010000111",
        "1111111111111111111111111111110001101101011001110111101110101001111100011101001011010101100111111010",
        "0000001100100000010010000001101000000110010010000000010100000111010001111111010011011111001010010010",
        "0000010001000001000011111111111111111111111111111111010000010000111111111111111111111111111111111000",
        "1101101011001110111101110101001111100011101001011010101110111111010000000101000000010100000010010000",
        "0011010000001100100100000000101000001110100011111110100110111110010100100100000010001000001000011111",
        "1111111111111111111111111110100000100001111111111111111111111111111111110001101101011001110111101110",
        "1010011111000111010010110101011101111110100000010100100000010010000001101000000110010010000000010100",
        "0001110100011111110100110111110010100100100000010001000001000011111111111111111111111111111111010000",
        "0100001111111111111111111111111111111110001101101011001110111101110101001111100011101001011010101100",
        "1111110100000010010000000101000000100100000011010000001100100100000000101000001110100011111110100110",
        "1111100101001001000000100010000010000111111111111111111111111111111110100000100001111111111111111111",
        "1111111111111100011011010110011101111011101010011111000111010010110101011101111110100000011010000010",
        "0001110000000000000100001011000000001011001110000100101001011000000010010000010000111111111111111111",
        "1111111111111101000001000011111111111111111111111111111111010000100001000000011001000000010100000011",
        "0100000100001110000000000000100001011000000001011001110000100101001011000000010010000010000111111111",
        "1111111111111111111111101000001000011111111111111111111111111111111100011011010110011101111011101010",
        "0111110001110100101101010111011111101000000010100000001010000000101000000110100000100001110000000000",
        "0001000010110000000010110011100001001010010110000000100100000100001111111111111111111111111111111101",
        "0000010000111111111111111111111111111111111000110110101100111011110111010100111110001110100101101010",
        "1110111111010000001010010000000101000000110100000100001110000000000000100001011000000001011001110000",
        "1001010010110000000100100000100001111111111111111111111111111111101000001000011111111111111111111111",
        "1111111111000110110101100111011110111010100111110001110100101101010110011111101000000100100000001010",
        "0000001010000001101000001000011100000000000001000010110000000010110011100001001010010110000000100100",
        "0001000011111111111111111111111111111111010000010000111111111111111111111111111111111000110110101100",
        "1110111101110101001111100011101001011010101100111111010000000110010000001001000000110100000100001110",
        "0000000000001000010110000000010110011100001001010010110000000100100000100001111111111111111111111111",
        "1111111010000010000111111111111111111111111111111111000110110101100111011110111010100111110001110100",
        "1011010101110111111010000000101000000010100000010010000001101000001000011100000000000001000010110000",
        "0000101100111000010010100101100000001001000001000011111111111111111111111111111111010000010000111111",
        "1111111111111111111111111110001101101011001110111101110101001111100011101001011010101110111111010000",
        "0010100100000010010000001101000001000011100000000000001000010110000000010110011100001001010010110000",
        "0001001000001000011111111111111111111111111111111010000010000111111111111111111111111111111111000110",
        "1101011001110111101110101001111100011101001011010101100111111010000001001000000010100000010010000001",
        "1010000010000111000000000000010000101100000000101100111000010010100101100000001001000001000011111111",
        "1111111111111111111111110100000100001111111111111111111111111111111110001101101011001110111101110101",
        "0011111000111010010110101011101111110100000011010000011000110000101110001110100010000000101010110001",
        "1011100111011011000000100010000010000111111111111111111111111111111110100000100001111111111111111111",
        "1111111111111010000100001000000011001000000010100000011010000011000110000101110001110100010000000101",
        "0101100011011100111011011000000100010000010000111111111111111111111111111111110100000100001111111111",
        "1111111111111111111111100001111011000101001010111001000111111000010111101010010100101111110100000001",
        "0100000001010000000101000000110100000110001100001011100011101000100000001010101100011011100111011011",
        "0000001000100000100001111111111111111111111111111111101000001000011111111111111111111111111111111100",
        "0011110110001010010101110010001111110000101111010100101001011111101000000101001000000010100000011010",
        "0000110001100001011100011101000100000001010101100011011100111011011000000100010000010000111111111111",
        "1111111111111111111101000001000011111111111111111111111111111111100001111011000101001010111001000111",
        "1110000101111010100101001011111101000000100100000001010000000101000000110100000110001100001011100011",
        "1010001000000010101011000110111001110110110000001000100000100001111111111111111111111111111111101000",
        "0010000111111111111111111111111111111111000011110110001010010101110010001111110000101111010100101001",
        "0111111010000000110010000001001000000110100000110001100001011100011101000100000001010101100011011100",
        "1110110110000001000100000100001111111111111111111111111111111101000001000011111111111111111111111111",
        "1111111000100110101001100110011001100110011001100110011001101010011011111101000000010100000001010000",
        "0010010000001101000001100011000010111000111010001000000010101011000110111001110110110000001000100000",
        "1000011111111111111111111111111111111010000010000111111111111111111111111111111111000011110110001010",
        "0101011100100011111100001011110101001010000111111010000001010010000001001000000110100000110001100001",
        "0111000111010001000000010101011000110111001110110110000001000100000100001111111111111111111111111111",
        "1111010000010000111111111111111111111111111111111000100110101001100110011001100110011001100110011001",
        "1010100110111111010000001001000000010100000010010000001101000001100011000010111000111010001000000010",
        "1010110001101110011101101100000010001000001000011111111111111111111111111111111010000010000111111111",
        "1111111111111111111111110000111101100010100101011100100011111100001011110101001010000111111010000001",
        "1010000011000101110001111101001111000001110001000101100110000011011011100000010001000001000011111111",
        "1111111111111111111111110100000100001111111111111111111111111111111101000010000100000001100100000001",
        "0100000011010000011000101110001111101001111000001110001000101100110000011011011100000010001000001000",
        "0111111111111111111111111111111110100000100001111111111111111111111111111111110000111101100010100101",
        "0111001000111111000010111101010010100101111110100000001010000000101000000010100000011010000011000101",
        "1100011111010011110000011100010001011001100000110110111000000100010000010000111111111111111111111111",
        "1111111101000001000011111111111111111111111111111111100001111011000101001010111001000111111000010111",
        "1010100101001011111101000000101001000000010100000011010000011000101110001111101001111000001110001000",
        "1011001100000110110111000000100010000010000111111111111111111111111111111110100000100001111111111111",
        "1111111111111111111100001111011000101001010111001000111111000010111101010010100101111110100000010010",
        "0000001010000000101000000110100000110001011100011111010011110000011100010001011001100000110110111000",
        "0001000100000100001111111111111111111111111111111101000001000011111111111111111111111111111111100001",
        "1110110001010010101110010001111110000101111010100101001011111101000000011001000000100100000011010000",
        "0110001011100011111010011110000011100010001011001100000110110111000000100010000010000111111111111111",
        "1111111111111111101000001000011111111111111111111111111111111100010011010100110011001100110011001100",
        "1100110011001101010011011111101000000010100000001010000001001000000110100000110001011100011111010011",
        "1100000111000100010110011000001101101110000001000100000100001111111111111111111111111111111101000001",
        "0000111111111111111111111111111111111000011110110001010010101110010001111110000101111010100101000011",
        "1111010000001010010000001001000000110100000110001011100011111010011110000011100010001011001100000110",
        "1101110000001000100000100001111111111111111111111111111111101000001000011111111111111111111111111111",
        "1111000100110101001100110011001100110011001100110011001101010011011111101000000100100000001010000001",
        "0010000001101000001100010111000111110100111100000111000100010110011000001101101110000001000100000100",
        "0011111111111111111111111111111111010000010000111111111111111111111111111111111000011110110001010010",
        "1011100100011111100001011110101001010000111111010000001101000001110010111000111110100111100000111000",
        "1000101111000000011000101100000010001000001000011111111111111111111111111111111010000010000111111111",
        "1111111111111111111111101000010000100000001100100000001010000001101000001110010111000111110100111100",
        "0001110001000101111000000011000101100000010001000001000011111111111111111111111111111111010000010000",
        "1111111111111111111111111111111110000111101100010100101011100100011111100001011110101001010010111111",
        "0100000001010000000101000000010100000011010000011100101110001111101001111000001110001000101111000000",
        "0110001011000000100010000010000111111111111111111111111111111110100000100001111111111111111111111111",
        "1111111100001111011000101001010111001000111111000010111101010010100101111110100000010100100000001010",
        "0000011010000011100101110001111101001111000001110001000101111000000011000101100000010001000001000011",
        "1111111111111111111111111111110100000100001111111111111111111111111111111110100100000010010000000101",
        "0000000101000000110100000111001011100011111010011110000011100010001011110000000110001011000000100010",
        "0000100001111111111111111111111111111111101000001000011111111111111111111111111111111101001000000011",
        "0010000001001000000110100000111001011100011111010011110000011100010001011110000000110001011000000100",
        "0100000100001111111111111111111111111111111101000001000011111111111111111111111111111111100010011010",
        "1001100110011001100110011001100110011001101010011011111101000000010100000001010000001001000000110100",
        "0001110010111000111110100111100000111000100010111100000001100010110000001000100000100001111111111111",
        "1111111111111111111010000010000111111111111111111111111111111111000011110110001010010101110010001111",
        "1100001011110101001010000111111010000001010010000001001000000110100000111001011100011111010011110000",
        "0111000100010111100000001100010110000001000100000100001111111111111111111111111111111101000001000011",
        "1111111111111111111111111111111010010000001001000000010100000010010000001101000001110010111000111110",
        "1001111000001110001000101111000000011000101100000010001000001000011111111111111111111111111111111010",
        "0000100001111111111111111111111111111111110100100000011010000011100100100000111111110111101001111111",
        "1010011101111100110001001000000010010000010000111111111111111111111111111111110100000100001111111111",
        "1111111111111111111111010000100001000000011001000000010100000011010000011100100100000111111110111101",
        "0011111111010011101111100110001001000000010010000010000111111111111111111111111111111110100000100001",
        "1111111111111111111111111111111100001111011000101001010111001000111111000010111101010010100101111110",
        "1000000010100000001010000000101000000110100000111001001000001111111101111010011111111010011101111100",
        "1100010010000000100100000100001111111111111111111111111111111101000001000011111111111111111111111111",
        "1111111000011110110001010010101110010001111110000101111010100101001011111101000000101001000000010100",
        "0000110100000111001001000001111111101111010011111111010011101111100110001001000000010010000010000111",
        "1111111111111111111111111111101000001000011111111111111111111111111111111101001000000100100000001010",
        "0000001010000001101000001110010010000011111111011110100111111110100111011111001100010010000000100100",
        "0001000011111111111111111111111111111111010000010000111111111111111111111111111111111010010000000110",
        "0100000010010000001101000001110010010000011111111011110100111111110100111011111001100010010000000100",
        "1000001000011111111111111111111111111111111010000010000111111111111111111111111111111111000100110101",
        "0011001100110011001100110011001100110011010100110111111010000000101000000010100000010010000001101000",
        "0011100100100000111111110111101001111111101001110111110011000100100000001001000001000011111111111111",
        "1111111111111111110100000100001111111111111111111111111111111110000111101100010100101011100100011111",
        "1000010111101010010100001111110100000010100100000010010000001101000001110010010000011111111011110100",
        "1111111101001110111110011000100100000001001000001000011111111111111111111111111111111010000010000111",
        "1111111111111111111111111111110100100000010010000000101000000100100000011010000011100100100000111111",
        "1101111010011111111010011101111100110001001000000010010000010000111111111111111111111111111111110100",
        "0001000011111111111111111111111111111111101001000000110100001000000101000001001000010011110101000100",
        "0001100111000101001101010000001000100000100001111111111111111111111111111111101000001000011111111111",
        "1111111111111111111110100001000010000000110010000000101000000110100001000000101000001001000010011110",
        "1010001000001100111000101001101010000001000100000100001111111111111111111111111111111101000001000011",
        "1111111111111111111111111111111000100110101001100110011001100110011001100110011001101010011011111101",
        "0000000101000000010100000001010000001101000010000001010000010010000100111101010001000001100111000101",
        "0011010100000010001000001000011111111111111111111111111111111010000010000111111111111111111111111111",
        "1111110001001101010011001100110011001100110011001100110011010100110111111010000001010010000000101000",
        "0001101000010000001010000010010000100111101010001000001100111000101001101010000001000100000100001111",
        "1111111111111111111111111111010000010000111111111111111111111111111111111000100110101001100110011001",
        "1001100110011001100110011010100100111111010000001001000000010100000001010000001101000010000001010000",
        "0100100001001111010100010000011001110001010011010100000010001000001000011111111111111111111111111111",
        "1110100000100001111111111111111111111111111111110001001101010011001100110011001100110011001100110011",
        "0101001001111110100000001100100000010010000001101000010000001010000010010000100111101010001000001100",
        "1110001010011010100000010001000001000011111111111111111111111111111111010000010000111111111111111111",
        "1111111111111110001001101010011001100110011001100110011001100110011010100110111111010000000101000000",
        "0101000000100100000011010000100000010100000100100001001111010100010000011001110001010011010100000010",
        "0010000010000111111111111111111111111111111110100000100001111111111111111111111111111111110001001101",
        "0100110011001100110011001100110011001100110101001001111110100000010100100000010010000001101000010000",
        "0010100000100100001001111010100010000011001110001010011010100000010001000001000011111111111111111111",
        "1111111111110100000100001111111111111111111111111111111110001001101010011001100110011001100110011001",
        "1001100110101001001111110100000010010000000101000000100100000011010000100000010100000100100001001111",
        "0101000100000110011100010100110101000000100010000010000111111111111111111111111111111110100000100001",
        "1111111111111111111111111111111100010011010100110011001100110011001100110011001100110101001101111110",
        "1000000110100001000001110000000110100001111010011010011100110011101110100110111000000010010000010000",
        "1111111111111111111111111111111101000001000011111111111111111111111111111111010000100001000000011001",
        "0000000101000000110100001000001110000000110100001111010011010011100110011101110100110111000000010010",
        "0000100001111111111111111111111111111111101000001000011111111111111111111111111111111100010011010100",
        "1100110011001100110011001100110011001101010011011111101000000010100000001010000000101000000110100001",
        "0000011100000001101000011110100110100111001100111011101001101110000000100100000100001111111111111111",
        "1111111111111111010000010000111111111111111111111111111111111000100110101001100110011001100110011001",
        "1001100110011010100110111111010000001010010000000101000000110100001000001110000000110100001111010011",
        "0100111001100111011101001101110000000100100000100001111111111111111111111111111111101000001000011111",
        "1111111111111111111111111111000100110101001100110011001100110011001100110011001101010010011111101000",
        "0001001000000010100000001010000001101000010000011100000001101000011110100110100111001100111011101001",
        "1011100000001001000001000011111111111111111111111111111111010000010000111111111111111111111111111111",
        "1110001001101010011001100110011001100110011001100110011010100100111111010000000110010000001001000000",
        "1101000010000011100000001101000011110100110100111001100111011101001101110000000100100000100001111111",
        "1111111111111111111111111010000010000111111111111111111111111111111111000100110101001100110011001100",
        "1100110011001100110011010100110111111010000000101000000010100000010010000001101000010000011100000001",
        "1010000111101001101001110011001110111010011011100000001001000001000011111111111111111111111111111111",
        "0100000100001111111111111111111111111111111110001001101010011001100110011001100110011001100110011010",
        "1001001111110100000010100100000010010000001101000010000011100000001101000011110100110100111001100111",
        "0111010011011100000001001000001000011111111111111111111111111111111010000010000111111111111111111111",
        "1111111111110001001101010011001100110011001100110011001100110011010100100111111010000001001000000010",
        "1000000100100000011010000100000111000000011010000111101001101001110011001110111010011011100000001001",
        "0000010000111111111111111111111111111111110100000100001111111111111111111111111111111110001001101010",
        "0110011001100110011001100110011001100110101001101111110100000011010000100100000010001000111110001011",
        "0000101010110000100110100101000011000000100010000010000111111111111111111111111111111110100000100001",
        "1111111111111111111111111111111010000100001000000011001000000010100000011010000100100000010001000111",
        "1100010110000101010110000100110100101000011000000100010000010000111111111111111111111111111111110100",
        "0001000011111111111111111111111111111111100001111011000101001010111001000111111000010111101010010100",
        "1011111101000000010100000001010000000101000000110100001001000000100010001111100010110000101010110000",
        "1001101001010000110000001000100000100001111111111111111111111111111111101000001000011111111111111111",
        "1111111111111111000011110110001010010101110010001111110000101111010100101001011111101000000101001000",
        "0000101000000110100001001000000100010001111100010110000101010110000100110100101000011000000100010000",
        "0100001111111111111111111111111111111101000001000011111111111111111111111111111111100001111011000101",
        "0010101110010001111110000101111010100101000011111101000000100100000001010000000101000000110100001001",
        "0000001000100011111000101100001010101100001001101001010000110000001000100000100001111111111111111111",
        "1111111111111010000010000111111111111111111111111111111111000011110110001010010101110010001111110000",
        "1011110101001010000111111010000000110010000001001000000110100001001000000100010001111100010110000101",
        "0101100001001101001010000110000001000100000100001111111111111111111111111111111101000001000011111111",
        "1111111111111111111111111000100110101001100110011001100110011001100110011001101010011011111101000000",
        "0101000000010100000010010000001101000010010000001000100011111000101100001010101100001001101001010000",
        "1100000010001000001000011111111111111111111111111111111010000010000111111111111111111111111111111111",
        "0000111101100010100101011100100011111100001011110101001010000111111010000001010010000001001000000110",
        "1000010010000001000100011111000101100001010101100001001101001010000110000001000100000100001111111111",
        "1111111111111111111111010000010000111111111111111111111111111111111000011110110001010010101110010001",
        "1111100001011110101001010000111111010000001001000000010100000010010000001101000010010000001000100011",
        "1110001011000010101011000010011010010100001100000010001000001000011111111111111111111111111111111010",
        "0000100001111111111111111111111111111111110000111101100010100101011100100011111100001011110101001010",
        "0101111110100000011010000100100001000001111111101111010011111111010011010011101010100000100000001001",
        "0000010000111111111111111111111111111111110100000100001111111111111111111111111111111101000010000100",
        "0000011001000000010100000011010000100100001000001111111101111010011111111010011010011101010100000100",
        "0000010010000010000111111111111111111111111111111110100000100001111111111111111111111111111111110000",
        "1111011000101001010111001000111111000010111101010010100101111110100000001010000000101000000010100000",
        "0110100001001000010000011111111011110100111111110100110100111010101000001000000010010000010000111111",
        "1111111111111111111111111101000001000011111111111111111111111111111111100001111011000101001010111001",
        "0001111110000101111010100101001011111101000000101001000000010100000011010000100100001000001111111101",
        "1110100111111110100110100111010101000001000000010010000010000111111111111111111111111111111110100000",
        "1000011111111111111111111111111111111100001111011000101001010111001000111111000010111101010010100001",
        "1111101000000100100000001010000000101000000110100001001000010000011111111011110100111111110100110100",
        "1110101010000010000000100100000100001111111111111111111111111111111101000001000011111111111111111111",
        "1111111111111000011110110001010010101110010001111110000101111010100101000011111101000000011001000000",
        "1001000000110100001001000010000011111111011110100111111110100110100111010101000001000000010010000010",
        "0001111111111111111111111111111111101000001000011111111111111111111111111111111100010011010100110011",
        "0011001100110011001100110011001101010011011111101000000010100000001010000001001000000110100001001000",
        "0100000111111110111101001111111101001101001110101010000010000000100100000100001111111111111111111111",
        "1111111111010000010000111111111111111111111111111111111000011110110001010010101110010001111110000101",
        "1110101001010000111111010000001010010000001001000000110100001001000010000011111111011110100111111110",
        "1001101001110101010000010000000100100000100001111111111111111111111111111111101000001000011111111111",
        "1111111111111111111111000011110110001010010101110010001111110000101111010100101000011111101000000100",
        "1000000010100000010010000001101000010010000100000111111110111101001111111101001101001110101010000010",
        "0000001001000001000011111111111111111111111111111111010000010000111111111111111111111111111111111000",
        "0111101100010100101011100100011111100001011110101001010010111111100100000010010000000110010000000101",
        "0000000101000000010100000001010000001001000000101001000000010100000010010000000101000000010100000010",
        "0100000001100100000010010000000101000000010100000010010000001001000000101001000000100100000010010000",
        "0001010000001001",
    );

        let s: Vec<u8> = VINTAGE_TWO_BLOCK.bytes().filter(|b| *b == b'0' || *b == b'1').collect();
        let data: Vec<u8> = s.chunks(8).map(|c| c.iter().enumerate().fold(0u8, |a, (i, b)| a | ((b - b'0') << (7 - i)))).collect();
        let mut bits = Bits::new(&data, 0, s.len());
        let walked = real_superelevation(&mut bits, None);
        assert_eq!(walked.map(|c| c.len()), None);
    }
}
