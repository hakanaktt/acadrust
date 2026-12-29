//! Profiles (vertical alignments) and profile views.
//!
//! A design profile keeps its entities in records like an alignment's
//! elements: an 11-bit entity prefix (2 tangent, 4 circular curve,
//! 6 parabola, 8 asymmetric parabola), a 23-bit header (`00`, `0x08`,
//! `0x00`, five zero bits), then `BL constraint, BL id, BL previous,
//! BL next` and the constraint's data, in station/elevation:
//!
//! ```text
//! tangent 0:   2RD start, 2RD end        4: 2RD end (from the curve before)
//!              9: nothing (between two curves)
//! parabola 0 / 2:  BD 0, BD length / K, BL 0x1000 sag (+1 crest)
//!          11: BD 0, 3 × 2RD (start, on it, end)
//!          12: BD 0, 2RD start, 2RD end, BL 0 start / 1 end, BD grade %
//!          13: BD 0, 2RD start, 2RD end, BL sag / crest, BL 0x2000 K
//!              (0x2002 radius), BD value
//!          32: BD 0, 2RD end, BL, BL parameter, BD value (hangs from
//!              the tangent before)
//!          34: BD 0, 2RD end, BL 1, BD grade % there
//! circular 0 / 9: BD length / radius     7: 2RD through point
//!         11: 3 × 2RD (start, on it, end)
//! asymmetric 10: BD length before, BD length after the PVI
//! ```
//!
//! A surface profile (`ProfileType` surface/EG) stores the elevations it
//! sampled from its source surface — RECORDED, not computed: of the 325
//! chain points of Assembly-2a's "Centerline EG" only 44 match a fresh
//! `TinSurface.FindElevationAtXY` bit-exact (live-verified 2026-11-30,
//! worst delta 2.13e-3 ft). Its kind-7 section holds the chain as tangent
//! records that chain end to start (see [`surface_chain`]); the crate
//! writes the same section (`add_surface_profile_with_chain`). A profile view
//! stores its station and elevation range as three 3BD points
//! `(st0, z0, 0) (st0, z0, 0) (st1, z1, 0)`; its proxy graphics hold the
//! frame rectangle.

use super::bits::Bits;
use crate::types::Vector2;

/// How a vertical curve is given.
#[derive(Debug, Clone, Copy)]
pub(super) enum CurveDef {
    ParabolaLength(f64),
    ParabolaK(f64),
    ParabolaRadius(f64),
    /// A symmetric parabola through this point.
    ParabolaThrough(Vector2),
    CircularLength(f64),
    CircularRadius(f64),
    CircularThrough(Vector2),
    /// Start, on it, end: the circle through three points.
    CircularThreePoints([Vector2; 3]),
    Asymmetric(f64, f64),
    ParabolaThreePoints([Vector2; 3]),
    /// Start, end, sag, `a` of the parabola.
    ParabolaTwoPoints(Vector2, Vector2, f64),
    /// Start, end, grade at the end (`true`) or the start.
    ParabolaTwoPointsGrade(Vector2, Vector2, bool, f64),
    /// End point and `|a|`; hangs from the tangent before.
    ParabolaFloating(Vector2, f64),
    /// End point and the grade there; hangs from the tangent before.
    ParabolaFloatingGrade(Vector2, f64),
}

#[derive(Debug, Clone, Copy)]
pub(super) enum Entity {
    Tangent(Vector2, Vector2),
    /// A tangent leaving the curve before towards a point, or (`None`)
    /// touching the curves on both sides.
    Dependent(Option<Vector2>),
    Curve(CurveDef),
}

pub(super) struct Record {
    /// Kind prefix and constraint code.
    pub(super) code: (u32, i32),
    pub(super) id: i32,
    pub(super) previous: i32,
    pub(super) next: i32,
    pub(super) entity: Entity,
    /// The `BL` a curve's parameters open with (0 in older records, 1 in
    /// current ones).
    pub(super) opener: i32,
    /// The 3 bits of a parabola's tail between the zero word and its
    /// minimum K values ("010" written).
    pub(super) form_bits: Option<String>,
    /// Crest (`true`) or sag where the record says.
    pub(super) crest: Option<bool>,
    /// A parabola's K (`0x2000`) or radius (`0x2002`) code and value as
    /// stored, for the forms that store one beside its points.
    pub(super) stored: Option<(i32, f64)>,
    /// A parabola's minimum K values from the list (-1 read as `None`).
    pub(super) minimum_k: Option<[Option<f64>; 3]>,
    /// Where the fields this crate reads end.
    pub(super) end: usize,
}

/// `a` of a parabola (elevation'' = 2a) from K or a radius (R = 100 K).
fn parabola_a(param: i32, value: f64, sag: bool) -> Option<f64> {
    let k = match param {
        0x2000 => value,
        0x2002 => value / 100.0,
        _ => return None,
    };
    (k > 0.0 && k.is_finite()).then_some(if sag { 1.0 } else { -1.0 } / (200.0 * k))
}

fn sag_or_crest(flag: i32) -> Option<bool> {
    match flag {
        0x1001 => Some(true),
        0x1000 => Some(false),
        _ => None,
    }
}

fn record_at(data: &[u8], pos: usize, end: usize) -> Option<Record> {
    if pos < 11 {
        return None;
    }
    let mut bits = Bits::new(data, pos - 11, end);
    let mut prefix = 0u32;
    for _ in 0..11 {
        prefix = (prefix << 1) | u32::from(bits.bit()?);
    }
    let mut header = 0u32;
    for _ in 0..23 {
        header = (header << 1) | u32::from(bits.bit()?);
    }
    if header != 0x08 << 13 {
        return None;
    }
    let constraint = bits.bit_long()?;
    let id = bits.bit_long()?;
    let previous = bits.bit_long()?;
    let next = bits.bit_long()?;
    let small = |v: i32| (0..100_000).contains(&v);
    if id < 1 || !small(id) || !small(previous) || !small(next) {
        return None;
    }
    let point = |bits: &mut Bits<'_>| {
        let p = Vector2::new(bits.raw_double()?, bits.raw_double()?);
        (p.x.is_finite() && p.y.is_finite() && p.x.abs() < 1e9 && p.y.abs() < 1e9).then_some(p)
    };
    let positive = |v: f64| (v.is_finite() && v > 0.0).then_some(v);
    // A curve's parameters open with a `BL` that is 0 in older records and
    // 1 in current ones (WR02); 0 has the same bits as the `BD 0` it was
    // read as.
    let zero = |bits: &mut Bits<'_>| {
        let v = bits.bit_long()?;
        matches!(v, 0 | 1).then_some(v)
    };
    let mut crest = None;
    let mut stored = None;
    let mut opener = 0;
    let entity = match (prefix, constraint) {
        (2, 0) => Entity::Tangent(point(&mut bits)?, point(&mut bits)?),
        (2, 4) => Entity::Dependent(Some(point(&mut bits)?)),
        (2, 9) => Entity::Dependent(None),
        (6, 0 | 2) => {
            opener = zero(&mut bits)?;
            let v = positive(bits.bit_double()?)?;
            Entity::Curve(if constraint == 0 { CurveDef::ParabolaLength(v) } else { CurveDef::ParabolaK(v) })
        }
        (6, 9) => {
            opener = zero(&mut bits)?;
            Entity::Curve(CurveDef::ParabolaRadius(positive(bits.bit_double()?)?))
        }
        // `BL 0, 2RD point, BL 0, 3 bits 010, 3 x BD -1` (WV03).
        (6, 7) => {
            opener = zero(&mut bits)?;
            Entity::Curve(CurveDef::ParabolaThrough(point(&mut bits)?))
        }
        (6, 11) => {
            opener = zero(&mut bits)?;
            Entity::Curve(CurveDef::ParabolaThreePoints([point(&mut bits)?, point(&mut bits)?, point(&mut bits)?]))
        }
        (6, 12) => {
            opener = zero(&mut bits)?;
            let (a, b) = (point(&mut bits)?, point(&mut bits)?);
            let at_end = bits.bit_long()?;
            let grade = bits.bit_double().filter(|g| g.is_finite())? / 100.0;
            (0..=1).contains(&at_end).then_some(())?;
            Entity::Curve(CurveDef::ParabolaTwoPointsGrade(a, b, at_end == 1, grade))
        }
        (6, 13) => {
            opener = zero(&mut bits)?;
            let (a, b) = (point(&mut bits)?, point(&mut bits)?);
            let flag = bits.bit_long()?;
            crest = sag_or_crest(flag);
            let param = bits.bit_long()?;
            let value = bits.bit_double()?;
            stored = Some((param, value));
            let k = parabola_a(param, value, flag == 0x1000)?;
            Entity::Curve(CurveDef::ParabolaTwoPoints(a, b, k))
        }
        (6, 32) => {
            opener = zero(&mut bits)?;
            let through = point(&mut bits)?;
            crest = sag_or_crest(bits.bit_long()?);
            let param = bits.bit_long()?;
            let value = bits.bit_double()?;
            stored = Some((param, value));
            let a = parabola_a(param, value, true)?;
            Entity::Curve(CurveDef::ParabolaFloating(through, a))
        }
        (6, 34) => {
            opener = zero(&mut bits)?;
            let through = point(&mut bits)?;
            (bits.bit_long()? == 1).then_some(())?;
            let grade = bits.bit_double().filter(|g| g.is_finite())? / 100.0;
            Entity::Curve(CurveDef::ParabolaFloatingGrade(through, grade))
        }
        (4, 0 | 9) => {
            let v = positive(bits.bit_double()?)?;
            Entity::Curve(if constraint == 0 { CurveDef::CircularLength(v) } else { CurveDef::CircularRadius(v) })
        }
        (4, 7) => Entity::Curve(CurveDef::CircularThrough(point(&mut bits)?)),
        (4, 11) => Entity::Curve(CurveDef::CircularThreePoints([
            point(&mut bits)?,
            point(&mut bits)?,
            point(&mut bits)?,
        ])),
        (8, 10) => Entity::Curve(CurveDef::Asymmetric(positive(bits.bit_double()?)?, positive(bits.bit_double()?)?)),
        _ => return None,
    };
    Some(Record {
        code: (prefix, constraint),
        id,
        previous,
        next,
        entity,
        crest,
        stored,
        opener,
        form_bits: None,
        minimum_k: None,
        end: bits.pos,
    })
}

/// How a vertical curve placed at its PVI runs.
#[derive(Clone, Copy)]
enum Form {
    Parabola(f64),
    Asymmetric(f64, f64),
    Circle { center: Vector2, radius: f64 },
}

/// A vertical curve placed at its PVI between the grades `g1` and `g2`.
#[derive(Clone, Copy)]
struct Placed {
    pvi: Vector2,
    g1: f64,
    g2: f64,
    form: Form,
}

fn unit_grade(g: f64) -> Vector2 {
    Vector2::new(1.0, g) * (1.0 / (1.0 + g * g).sqrt())
}

impl Placed {
    /// 1 for a sag (centre above), -1 for a crest.
    fn turn(&self) -> f64 {
        if self.g2 >= self.g1 {
            1.0
        } else {
            -1.0
        }
    }

    /// Where a circle meets the incoming and the outgoing grade.
    fn circle_ends(&self, center: Vector2, radius: f64) -> (Vector2, Vector2) {
        let s = self.turn();
        let touch = |u: Vector2| center - Vector2::new(-u.y * s, u.x * s) * radius;
        (touch(unit_grade(self.g1)), touch(unit_grade(self.g2)))
    }

    fn start(&self) -> Vector2 {
        let back = |l: f64| Vector2::new(self.pvi.x - l, self.pvi.y - self.g1 * l);
        match self.form {
            Form::Parabola(l) => back(l / 2.0),
            Form::Asymmetric(l1, _) => back(l1),
            Form::Circle { center, radius } => self.circle_ends(center, radius).0,
        }
    }

    fn end(&self) -> Vector2 {
        let on = |l: f64| Vector2::new(self.pvi.x + l, self.pvi.y + self.g2 * l);
        match self.form {
            Form::Parabola(l) => on(l / 2.0),
            Form::Asymmetric(_, l2) => on(l2),
            Form::Circle { center, radius } => self.circle_ends(center, radius).1,
        }
    }

    fn elevation_at(&self, x: f64) -> f64 {
        let a = self.g2 - self.g1;
        match self.form {
            Form::Parabola(l) => {
                let s = self.start();
                let t = x - s.x;
                s.y + self.g1 * t + a / (2.0 * l) * t * t
            }
            Form::Asymmetric(l1, l2) => {
                let e = a * l1 * l2 / (2.0 * (l1 + l2));
                if x <= self.pvi.x {
                    let s = self.start();
                    let t = x - s.x;
                    s.y + self.g1 * t + e / (l1 * l1) * t * t
                } else {
                    let s = self.end();
                    let t = s.x - x;
                    s.y - self.g2 * t + e / (l2 * l2) * t * t
                }
            }
            Form::Circle { center, radius } => {
                let dx = x - center.x;
                center.y - self.turn() * (radius * radius - dx * dx).max(0.0).sqrt()
            }
        }
    }
}

/// The radius of the circular curve at `pvi` between the grades `g1` and
/// `g2` that passes through `p`.
pub(super) fn circle_through(pvi: Vector2, g1: f64, g2: f64, p: Vector2) -> Option<f64> {
    placed_circle(pvi, g1, g2, CurveDef::CircularThrough(p)).map(|c| c.1)
}

/// The length of the symmetric parabola at `pvi` between the grades `g1`
/// and `g2` that passes through `p`: with `u` the station from the PVI and
/// `d` the height above the first grade, `(g2 - g1) (u + L/2)^2 = 2 d L`,
/// the root whose curve spans `u`.
pub(super) fn parabola_length_through(pvi: Vector2, g1: f64, g2: f64, p: Vector2) -> Option<f64> {
    let (u, d, a) = (p.x - pvi.x, p.y - pvi.y - g1 * (p.x - pvi.x), g2 - g1);
    let (qa, qb, qc) = (a / 4.0, a * u - 2.0 * d, a * u * u);
    let disc = qb * qb - 4.0 * qa * qc;
    (qa != 0.0 && disc >= 0.0).then_some(())?;
    [(-qb + disc.sqrt()) / (2.0 * qa), (-qb - disc.sqrt()) / (2.0 * qa)]
        .into_iter()
        .filter(|l| l.is_finite() && *l > 0.0 && u.abs() <= l / 2.0 + 1e-9)
        .fold(None, |best: Option<f64>, l| Some(best.map_or(l, |b| b.min(l))))
}

/// The circle tangent to both grades at the PVI that `def` gives; the
/// length given is the horizontal one.
fn placed_circle(pvi: Vector2, g1: f64, g2: f64, def: CurveDef) -> Option<(Vector2, f64)> {
    let s = if g2 >= g1 { 1.0 } else { -1.0 };
    let (u1, u2) = (unit_grade(g1), unit_grade(g2));
    let delta = (u1.x * u2.y - u1.y * u2.x).abs().asin();
    let t = (delta / 2.0).tan();
    // The centre per unit radius: back along the first grade by
    // tan(delta/2), then across.
    let w = Vector2::new(-t * u1.x - s * u1.y, -t * u1.y + s * u1.x);
    let radius = match def {
        CurveDef::CircularRadius(r) => r,
        CurveDef::CircularLength(l) => l / (u1.y - u2.y).abs(),
        CurveDef::CircularThrough(p) => {
            // |PVI + R w - P| = R.
            let d = p - pvi;
            let a = w.dot(&w) - 1.0;
            let b = -2.0 * w.dot(&d);
            let c = d.dot(&d);
            let disc = (b * b - 4.0 * a * c).max(0.0).sqrt();
            // The radius whose arc spans the point's station.
            [(-b + disc) / (2.0 * a), (-b - disc) / (2.0 * a)].into_iter().filter(|r| *r > 0.0).find(|r| {
                let x1 = pvi.x + r * (w.x + s * u1.y);
                let x2 = pvi.x + r * (w.x + s * u2.y);
                (x1.min(x2) - 1e-9..=x1.max(x2) + 1e-9).contains(&p.x)
            })?
        }
        _ => return None,
    };
    (radius.is_finite() && radius > 0.0).then(|| (pvi + w * radius, radius))
}

/// The circular curve through three points of its arc, placed at the PVI
/// of the grades it meets the tangents with.
fn circle_on_three_points(p: [Vector2; 3]) -> Option<Placed> {
    let [a, b, c] = p;
    // The arc's center: the circumcenter of the three points.
    let det = 2.0 * (a.x * (b.y - c.y) + b.x * (c.y - a.y) + c.x * (a.y - b.y));
    let (aa, bb, cc) = (a.length_squared(), b.length_squared(), c.length_squared());
    let center = Vector2::new(
        (aa * (b.y - c.y) + bb * (c.y - a.y) + cc * (a.y - b.y)) / det,
        (aa * (c.x - b.x) + bb * (a.x - c.x) + cc * (b.x - a.x)) / det,
    );
    let radius = a.distance(&center);
    (det.abs() > 1e-12 && radius.is_finite() && radius > 1e-9).then_some(())?;
    // The curve is the arc on the side away from the center (a sag's
    // center is above it).
    let s = if center.y > b.y { 1.0 } else { -1.0 };
    let grade = |q: Vector2| -> Option<f64> {
        let dx = q.x - center.x;
        let h = (radius * radius - dx * dx).max(0.0).sqrt();
        (h > 1e-9).then_some(s * dx / h)
    };
    let (g1, g2) = (grade(a)?, grade(c)?);
    // The PVI where the end grades meet.
    let dv = g1 - g2;
    let x = if dv.abs() > 1e-12 {
        (c.y - a.y + g1 * a.x - g2 * c.x) / dv
    } else {
        (a.x + c.x) / 2.0
    };
    x.is_finite().then_some(())?;
    Some(Placed {
        pvi: Vector2::new(x, a.y + g1 * (x - a.x)),
        g1,
        g2,
        form: Form::Circle { center, radius },
    })
}

/// A resolved profile entity's shape.
#[derive(Clone, Copy)]
enum Shape {
    Line { x0: f64, y0: f64, grade: f64 },
    /// elevation = a s^2 + b s + c.
    Parabola { a: f64, b: f64, c: f64 },
    Placed(Placed),
}

impl Shape {
    fn line(p: Vector2, q: Vector2) -> Self {
        Self::Line {
            x0: p.x,
            y0: p.y,
            grade: (q.y - p.y) / (q.x - p.x),
        }
    }

    /// The parabola with `a` through `p` with grade `g` there.
    fn parabola(p: Vector2, g: f64, a: f64) -> Self {
        let b = g - 2.0 * a * p.x;
        Self::Parabola {
            a,
            b,
            c: p.y - (a * p.x + b) * p.x,
        }
    }

    fn elevation_at(&self, x: f64) -> f64 {
        match *self {
            Self::Line { x0, y0, grade } => y0 + grade * (x - x0),
            Self::Parabola { a, b, c } => (a * x + b) * x + c,
            Self::Placed(p) => p.elevation_at(x),
        }
    }

    fn grade_at(&self, x: f64) -> f64 {
        match *self {
            Self::Line { grade, .. } => grade,
            Self::Parabola { a, b, .. } => 2.0 * a * x + b,
            Self::Placed(p) => {
                let h = 1e-6;
                (p.elevation_at(x + h) - p.elevation_at(x - h)) / (2.0 * h)
            }
        }
    }

    fn at(&self, x: f64) -> Vector2 {
        Vector2::new(x, self.elevation_at(x))
    }

    fn piece(&self) -> ProfilePiece {
        match self {
            Self::Line { .. } => ProfilePiece::Tangent,
            Self::Placed(Placed {
                form: Form::Circle { .. },
                ..
            }) => ProfilePiece::Circular,
            Self::Placed(Placed {
                form: Form::Asymmetric(..),
                ..
            }) => ProfilePiece::AsymmetricParabola,
            _ => ProfilePiece::Parabola,
        }
    }
}

/// The parabola through three points.
fn parabola_through(p: [Vector2; 3]) -> Option<Shape> {
    let [p0, p1, p2] = p;
    let d = (p0.x - p1.x) * (p0.x - p2.x) * (p1.x - p2.x);
    if d == 0.0 {
        return None;
    }
    let a = (p2.x * (p1.y - p0.y) + p1.x * (p0.y - p2.y) + p0.x * (p2.y - p1.y)) / d;
    let b = (p2.x * p2.x * (p0.y - p1.y) + p1.x * p1.x * (p2.y - p0.y) + p0.x * p0.x * (p1.y - p2.y)) / d;
    Some(Shape::Parabola {
        a,
        b,
        c: p0.y - (a * p0.x + b) * p0.x,
    })
}

/// A root of `f` on `[lo, hi]`: the first sign change, bisected.
fn root(f: impl Fn(f64) -> f64, lo: f64, hi: f64) -> Option<f64> {
    let n = 400;
    let mut prev = (lo, f(lo));
    for i in 1..=n {
        let x = lo + (hi - lo) * i as f64 / n as f64;
        let cur = (x, f(x));
        if prev.1 == 0.0 {
            return Some(prev.0);
        }
        if prev.1.is_finite() && cur.1.is_finite() && prev.1.signum() != cur.1.signum() {
            let (mut a, mut b) = (prev.0, cur.0);
            for _ in 0..200 {
                let m = 0.5 * (a + b);
                let fm = f(m);
                if !fm.is_finite() {
                    break;
                }
                if (fm > 0.0) == (prev.1 > 0.0) {
                    a = m;
                } else {
                    b = m;
                }
            }
            return Some(0.5 * (a + b));
        }
        prev = cur;
    }
    None
}

/// A resolved entity from `start` to `end`.
#[derive(Clone, Copy)]
struct Segment {
    start: Vector2,
    end: Vector2,
    shape: Shape,
}

/// The entity list at `pos`: `BL n`, then n records end to end (each its
/// 11-bit kind prefix, the record, and the fields after it: 4 bits after a
/// tangent, the parabola tail below after a parabola), IDs distinct and
/// links inside the list.
fn record_list_at(data: &[u8], pos: usize, end: usize) -> Option<(Vec<Record>, usize)> {
    let mut bits = Bits::new(data, pos, end);
    let n = usize::try_from(bits.bit_long()?).ok().filter(|n| (1..100_000).contains(n))?;
    let mut at = bits.pos;
    let mut out: Vec<Record> = Vec::with_capacity(n);
    // After a parabola fixed by length or K: `BL 0x1001` crest (`0x1000`
    // sag), `BL 0`, 3 bits; after the other parabolas: `BD, BD`, 1 bit.
    // Then the three minimum K values (-1 without design criteria).
    let parabola_tail = |record: &mut Record, crest_after: bool| -> Option<usize> {
        let mut b = Bits::new(data, record.end, end);
        if crest_after {
            record.crest = Some(sag_or_crest(b.bit_long()?)?);
            (b.bit_long()? == 0).then_some(())?;
            record.form_bits = Some((0..3).map(|i| char::from(b'0' + (data[(b.pos + i) / 8] >> (7 - (b.pos + i) % 8) & 1))).collect());
            b.pos += 3;
        } else {
            b.bit_double()?;
            b.bit_double()?;
            b.pos += 1;
        }
        let mut k = [None; 3];
        for v in &mut k {
            *v = Some(b.bit_double()?).filter(|v| *v >= 0.0);
        }
        record.minimum_k = Some(k);
        Some(b.pos)
    };
    for _ in 0..n {
        let mut record = record_at(data, at + 11, end)?;
        let next = match record.code {
            (2, _) => record.end + 4,
            (6, c) => parabola_tail(&mut record, matches!(c, 0 | 2 | 9))?,
            // Circular and asymmetric curves end with their values
            // (WR10 to WR13).
            _ => record.end,
        };
        out.push(record);
        at = next;
    }
    let ids: Vec<i32> = out.iter().map(|r| r.id).collect();
    let known = |id: i32| id == 0 || ids.contains(&id);
    let distinct = ids.iter().enumerate().all(|(i, id)| !ids[..i].contains(id));
    (distinct && out.iter().all(|r| known(r.previous) && known(r.next))).then_some((out, at))
}

/// Where a profile's criteria bits and entity list sit: after the class
/// keys (see [`super::alignment::read_keys`]), `BL kind, 5 x BD, 3 x BS`,
/// 10 bits (criteria in the last three), then the entity list. The fifth
/// BD is an offset profile's offset (0 otherwise, written like `BS 0`).
/// A kind 0x102 record whose last BS is 256 carries three more `BL`
/// fields (0 in the sample) and a second 10-bit run before the list (the
/// 2027 generator's profiles, DE_Busbucht_2023 202BC3D); the offset
/// profiles of kind 0x102 with that BS 0 have the list right after the
/// criteria (OP01, OP02, OB01).
fn section(data: &[u8], start: usize, end: usize) -> Option<(usize, usize)> {
    let mut bits = Bits::new(data, start, end);
    super::alignment::read_keys(&mut bits)?;
    let kind = bits.bit_long()?;
    for _ in 0..5 {
        bits.bit_double()?;
    }
    let mut last = 0;
    for _ in 0..3 {
        last = bits.bit_short()?;
    }
    let criteria_at = bits.pos;
    bits.pos += 10;
    if kind == 0x102 && last == 0x100 {
        for _ in 0..3 {
            bits.bit_long()?;
        }
        bits.pos += 10;
    }
    (bits.pos < end).then_some((criteria_at, bits.pos))
}

/// The fields a profile record stores before its entity list (see
/// [`section`]), as stored.
#[derive(Debug, Clone, Copy, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct ProfileHeader {
    /// The kind word: 0 design, 7 and 0x47 sampled, 5 sampled in pieces at
    /// an offset, 0x24 imported from a file, 0x102 offset profile, 0x202
    /// curb return (see [`Self::form`]).
    pub kind: i32,
    /// The first `BD` after the kind word.
    pub start_station: f64,
    /// The second `BD`.
    pub end_station: f64,
    /// The fourth `BD`: the offset a sampled chain is sampled at.
    pub sample_offset: f64,
    /// The fifth `BD`: an offset profile's offset (0 otherwise).
    pub offset: f64,
}

/// What a profile's kind word names.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum ProfileForm {
    /// 0.
    Design,
    /// 7 (whole range) and 0x47.
    Sampled,
    /// 5: sampled in pieces at an offset.
    SampledInPieces,
    /// 0x24: imported from a file (a LandXML `ProfSurf`); Civil 3D's
    /// `ProfileType.File`.
    File,
    /// 0x102.
    Offset,
    /// 0x202.
    CurbReturn,
    /// Any other word.
    Other(i32),
}

impl ProfileHeader {
    /// The form the kind word names.
    pub fn form(&self) -> ProfileForm {
        match self.kind {
            0 => ProfileForm::Design,
            7 | 0x47 => ProfileForm::Sampled,
            5 => ProfileForm::SampledInPieces,
            0x24 => ProfileForm::File,
            0x102 => ProfileForm::Offset,
            0x202 => ProfileForm::CurbReturn,
            other => ProfileForm::Other(other),
        }
    }
}

/// The 10 design-criteria bits a profile record holds before its entity
/// list, read where [`section`] finds them (an update carries them: they
/// are the profile's design-criteria check boxes, not its geometry).
pub(super) fn criteria_bits(data: &[u8], start: usize, end: usize) -> Option<[bool; 10]> {
    let (at, _) = section(data, start, end)?;
    let mut bits = Bits::new(data, at, end);
    let mut out = [false; 10];
    for v in out.iter_mut() {
        *v = bits.bit()?;
    }
    Some(out)
}

/// A profile record's class keys with their parsed values, in stored
/// order (an update re-emits them).
pub(super) fn keys_with_values(data: &[u8], start: usize, end: usize) -> Option<Vec<(u32, super::alignment::KeyValue)>> {
    let mut bits = Bits::new(data, start, end);
    (super::alignment::class_header(&mut bits)? == super::alignment::KEYED).then_some(())?;
    let n = usize::from(bits.bits_value(8)?);
    (0..n).map(|_| super::alignment::read_key(&mut bits)).collect()
}

/// The class keys' closing `BL` of a profile record (the create form
/// writes 0; the application's 2027 records carry a value).
pub(super) fn keys_closer(data: &[u8], start: usize, end: usize) -> Option<String> {
    let mut bits = Bits::new(data, start, end);
    (super::alignment::class_header(&mut bits)? == super::alignment::KEYED).then_some(())?;
    for _ in 0..bits.bits_value(8)? {
        super::alignment::key(&mut bits)?;
    }
    let at = bits.pos;
    bits.bit_long()?;
    Some((at..bits.pos).map(|i| char::from(b'0' + (data[i / 8] >> (7 - i % 8) & 1))).collect())
}

/// The 138 bits between a profile record's class keys (their closer
/// included, see [`keys_closer`]) and its kind word (`65` bits, a `BD`,
/// `7` bits; the application's vary inside the slot — see
/// [`surface_chain`]). An update carries them: the slot is app-private
/// save-state of constant length.
pub(super) fn pre_kind_slot(data: &[u8], start: usize, end: usize) -> Option<String> {
    let mut bits = Bits::new(data, start, end);
    super::alignment::class_keys(&mut bits)?;
    let at = bits.pos;
    // `65` bits, a `BD` (its stored form varies in length), `7` bits.
    bits.pos += 65;
    bits.bit_double()?;
    bits.pos += 7;
    (bits.pos <= end).then(|| (at..bits.pos).map(|i| char::from(b'0' + (data[i / 8] >> (7 - i % 8) & 1))).collect())
}

/// The header fields of a profile record whose section reads (see
/// [`section`]).
pub(super) fn header(data: &[u8], start: usize, end: usize) -> Option<ProfileHeader> {
    section(data, start, end)?;
    let mut bits = Bits::new(data, start, end);
    super::alignment::read_keys(&mut bits)?;
    let kind = bits.bit_long()?;
    let mut bd = [0.0; 5];
    for v in &mut bd {
        *v = bits.bit_double()?;
    }
    Some(ProfileHeader {
        kind,
        start_station: bd[0],
        end_station: bd[1],
        sample_offset: bd[3],
        offset: bd[4],
    })
}

/// The entity records in link order, run by run: each run starts at a
/// record without a predecessor (a surface profile sampled in pieces has
/// several, and Civil 3D draws them all).
/// The entity records as stored; `None` when the grammar refuses the
/// section.
pub(super) fn records(data: &[u8], start: usize, end: usize) -> Option<Vec<Record>> {
    let (_, list) = section(data, start, end)?;
    match Bits::new(data, list, end).bit_long()? {
        0 => Some(Vec::new()),
        _ => record_list_at(data, list, end).map(|(records, _)| records),
    }
}

fn runs(data: &[u8], start: usize, end: usize) -> Vec<Vec<Record>> {
    let records = records(data, start, end).unwrap_or_default();
    let mut runs: Vec<Vec<usize>> = Vec::new();
    for (i, _) in records.iter().enumerate().filter(|(_, r)| r.previous == 0) {
        let mut run = vec![i];
        while run.len() <= records.len() {
            let next_id = records[*run.last().unwrap()].next;
            match records.iter().position(|r| next_id != 0 && r.id == next_id) {
                Some(j) if !run.iter().any(|c| records[*c].id == records[j].id) => run.push(j),
                _ => break,
            }
        }
        runs.push(run);
    }
    let mut records: Vec<Option<Record>> = records.into_iter().map(Some).collect();
    runs.into_iter().map(|run| run.into_iter().filter_map(|i| records[i].take()).collect()).collect()
}

/// An offset profile: the profile it copies, the vertical slope it adds
/// across the offset and the offset, with how its entities follow the
/// source's.
#[derive(Debug, Clone, PartialEq)]
pub struct OffsetProfile {
    /// The source profile (on the offset alignment's parent).
    pub source: u64,
    /// Rise per unit of offset; the profile is the source raised by
    /// `slope * |offset|`.
    pub slope: f64,
    /// The offset alignment's offset (negative to the left).
    pub offset: f64,
    /// The parent's length (the slope's station range ends there).
    pub parent_length: f64,
    /// For each source entity (by id) the entities copied from it.
    pub entity_map: Vec<(i32, Vec<i32>)>,
    /// The parent's stations where the source starts and ends, each with
    /// the GUID of the parent's anchor there.
    pub anchors: Vec<(f64, [u8; 16])>,
}

/// An offset profile's data as [`after_entities`] reads it: its slope,
/// its entity map and its parent anchors (see [`OffsetProfile`]).
type OffsetData = (f64, Vec<(i32, Vec<i32>)>, Vec<(f64, [u8; 16])>);

/// After a design profile's entity list: `2 bits 10`, its identifier (16
/// bytes), then (`OFFSET_PRE`, `BD slope`, `OFFSET_MID`)
///
/// ```text
/// BL regions, each: BD slope, BD 0, BD parent length, BD 0, BD 0, BL 2,
///   BL 0, BL 0
/// BL 0
/// BL n, each: BL source entity id, BL -1, BL m, m x BL entity id
/// BL n, each: BD parent station, the parent anchor's GUID (16 bytes)
/// OFFSET_END
/// ```
///
/// (a layout profile: slope 0 and every list empty). Returns the
/// identifier and the offset data (`None` without regions).
pub(super) fn after_entities(data: &[u8], start: usize, end: usize) -> Option<([u8; 16], Option<OffsetData>)> {
    let (_, list) = section(data, start, end)?;
    let (_, at) = record_list_at(data, list, end)?;
    let mut bits = Bits::new(data, at, end);
    (bits.bits_value(2)? == 0b10).then_some(())?;
    let mut id = [0u8; 16];
    for b in &mut id {
        *b = bits.bits_value(8)?;
    }
    bits.pos += OFFSET_PRE;
    bits.bit_double()?;
    bits.pos += OFFSET_MID;
    let count = |bits: &mut Bits<'_>| usize::try_from(bits.bit_long()?).ok().filter(|n| *n <= bits.remaining() / 2);
    let regions = count(&mut bits)?;
    let mut length = None;
    for _ in 0..regions {
        let v = [bits.bit_double()?, bits.bit_double()?, bits.bit_double()?, bits.bit_double()?, bits.bit_double()?];
        let tail = [bits.bit_long()?, bits.bit_long()?, bits.bit_long()?];
        (tail == [2, 0, 0]).then_some(())?;
        length.get_or_insert(v[2]);
    }
    (bits.bit_long()? == 0).then_some(())?;
    let map = (0..count(&mut bits)?)
        .map(|_| {
            let source = bits.bit_long()?;
            (bits.bit_long()? == -1).then_some(())?;
            let n = count(&mut bits)?;
            Some((source, (0..n).map(|_| bits.bit_long()).collect::<Option<Vec<_>>>()?))
        })
        .collect::<Option<Vec<_>>>()?;
    let anchors = (0..count(&mut bits)?)
        .map(|_| {
            let station = bits.bit_double()?;
            let mut g = [0u8; 16];
            for b in &mut g {
                *b = bits.bits_value(8)?;
            }
            Some((station, g))
        })
        .collect::<Option<Vec<_>>>()?;
    (bits.pos + OFFSET_END == end).then_some(())?;
    Some((id, length.map(|l| (l, map, anchors))))
}

/// The constant runs of [`after_entities`] (the same in every sample:
/// OP01, OP02, OB01, and in every layout profile).
pub(super) const OFFSET_PRE: usize = 38;
pub(super) const OFFSET_MID: usize = 22;
pub(super) const OFFSET_END: usize = 37;

/// An offset profile's data (see [`OffsetProfile`]; `source` is the
/// record's 16th reference, filled in by the caller).
pub(super) fn offset_profile(data: &[u8], start: usize, end: usize) -> Option<OffsetProfile> {
    let (_, offset) = after_entities(data, start, end)?;
    let (parent_length, entity_map, anchors) = offset?;
    let mut bits = Bits::new(data, start, end);
    let mut slope = None;
    super::alignment::class_header(&mut bits)?;
    for _ in 0..bits.bits_value(8)? {
        if let (0x0200_FF40, super::alignment::KeyValue::Double(v)) = super::alignment::read_key(&mut bits)? {
            slope = Some(v);
        }
    }
    (bits.bit_long()? == 0).then_some(())?;
    bits.pos += 65;
    bits.bit_double()?;
    bits.pos += 7;
    bits.bit_long()?;
    let mut own = [0.0; 5];
    for v in &mut own {
        *v = bits.bit_double()?;
    }
    Some(OffsetProfile { source: 0, slope: slope?, offset: own[4], parent_length, entity_map, anchors })
}

/// A design profile's entity: id, kind, the points at its start, middle
/// station and end, and its curve.
type EntityPoints = (i32, ProfilePiece, [Vector2; 3], ProfileCurve);

/// A design profile's entities in link order, run after run: id, kind, the
/// points at its start, middle station and end, and its curve.
pub(super) fn entity_points(data: &[u8], start: usize, end: usize) -> Option<Vec<EntityPoints>> {
    let mut out = Vec::new();
    for run in runs(data, start, end) {
        let segments = solve(&run)?;
        (segments.len() == run.len()).then_some(())?;
        for (r, s) in run.iter().zip(&segments) {
            out.push((r.id, s.shape.piece(), [s.start, s.shape.at((s.start.x + s.end.x) / 2.0), s.end], ProfileCurve(s.shape)));
        }
    }
    Some(out)
}

/// A resolved profile entity's elevation along its stations.
#[derive(Clone, Copy)]
pub(super) struct ProfileCurve(Shape);

impl ProfileCurve {
    pub(super) fn elevation_at(&self, station: f64) -> f64 {
        self.0.elevation_at(station)
    }

    pub(super) fn grade_at(&self, station: f64) -> f64 {
        self.0.grade_at(station)
    }

    /// The PVI station where an asymmetric parabola's two parabolas meet.
    pub(super) fn asymmetric_pvi(&self) -> Option<f64> {
        match self.0 {
            Shape::Placed(Placed { pvi, form: Form::Asymmetric(..), .. }) => Some(pvi.x),
            _ => None,
        }
    }
}

/// A profile's entities as fixed entities (tangents, parabolas and circular
/// curves by three points, parabolas by two points and a grade) in link
/// order; `None` when another kind is among them.
pub(super) fn fixed_entities(data: &[u8], start: usize, end: usize) -> Option<Vec<crate::classes::aec::civil::ProfileEntity>> {
    use crate::classes::aec::civil::ProfileEntity as E;
    let records = chain(data, start, end);
    (!records.is_empty()).then_some(())?;
    records
        .iter()
        .map(|r| match r.entity {
            Entity::Tangent(start, end) => Some(E::Tangent { start, end }),
            Entity::Curve(CurveDef::ParabolaThreePoints([start, middle, end])) => Some(E::ParabolaThreePoints { start, middle, end }),
            Entity::Curve(CurveDef::CircularThreePoints([start, on, end])) => Some(E::CircularThreePoints { start, on, end }),
            Entity::Curve(CurveDef::ParabolaTwoPointsGrade(start, end, at_end, grade)) => Some(E::ParabolaTwoPointsGrade { start, end, grade, at_end }),
            _ => None,
        })
        .collect()
}

/// One entity of a design profile as its record stores it (station,
/// elevation points; grades as ratios).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StoredProfileEntity {
    pub id: i32,
    /// The entity before and after it (0 for none).
    pub previous: i32,
    pub next: i32,
    /// The constraint code (0 fixed, 4/7/9/10/11/12/13/32/34 as in the
    /// module notes).
    pub constraint: i32,
    pub definition: StoredProfileDefinition,
    /// Crest (`true`) or sag where the record says.
    pub crest: Option<bool>,
}

/// How a stored profile entity is given.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum StoredProfileDefinition {
    /// A fixed tangent.
    Tangent { start: Vector2, end: Vector2 },
    /// A floating tangent leaving the curve before towards a point.
    FloatingTangent { through: Vector2 },
    /// A free tangent touching the curves on both sides.
    FreeTangent,
    /// A symmetric parabola at its PVI by length, K or radius.
    ParabolaLength(f64),
    ParabolaK(f64),
    ParabolaRadius(f64),
    /// A symmetric parabola at its PVI through a point.
    ParabolaThrough(Vector2),
    ParabolaThreePoints { start: Vector2, middle: Vector2, end: Vector2 },
    /// Two points and the grade at the end (`at_end`) or the start.
    ParabolaTwoPointsGrade { start: Vector2, end: Vector2, grade: f64, at_end: bool },
    ParabolaTwoPointsK { start: Vector2, end: Vector2, k: f64 },
    ParabolaTwoPointsRadius { start: Vector2, end: Vector2, radius: f64 },
    /// A floating parabola hanging from the tangent before, ending at a
    /// point.
    FloatingParabolaK { end: Vector2, k: f64 },
    FloatingParabolaRadius { end: Vector2, radius: f64 },
    FloatingParabolaGrade { end: Vector2, grade: f64 },
    /// A circular curve at its PVI by length, radius or a point on it.
    CircularLength(f64),
    CircularRadius(f64),
    CircularThrough(Vector2),
    CircularThreePoints { start: Vector2, on: Vector2, end: Vector2 },
    /// An asymmetric parabola's lengths before and after its PVI.
    Asymmetric { before: f64, after: f64 },
}

/// A design profile's entity records in stored order; `None` when the
/// grammar refuses the entity section.
pub(super) fn stored_entities(data: &[u8], start: usize, end: usize) -> Option<Vec<StoredProfileEntity>> {
    use StoredProfileDefinition as D;
    records(data, start, end)?
        .iter()
        .map(|r| {
            let definition = match r.entity {
                Entity::Tangent(start, end) => D::Tangent { start, end },
                Entity::Dependent(Some(through)) => D::FloatingTangent { through },
                Entity::Dependent(None) => D::FreeTangent,
                Entity::Curve(c) => match c {
                    CurveDef::ParabolaLength(v) => D::ParabolaLength(v),
                    CurveDef::ParabolaK(v) => D::ParabolaK(v),
                    CurveDef::ParabolaRadius(v) => D::ParabolaRadius(v),
                    CurveDef::ParabolaThrough(p) => D::ParabolaThrough(p),
                    CurveDef::ParabolaThreePoints([start, middle, end]) => D::ParabolaThreePoints { start, middle, end },
                    CurveDef::ParabolaTwoPointsGrade(start, end, at_end, grade) => D::ParabolaTwoPointsGrade { start, end, grade, at_end },
                    // The record keeps K or a radius beside the points.
                    CurveDef::ParabolaTwoPoints(start, end, _) => match r.stored? {
                        (0x2002, radius) => D::ParabolaTwoPointsRadius { start, end, radius },
                        (_, k) => D::ParabolaTwoPointsK { start, end, k },
                    },
                    CurveDef::ParabolaFloating(end, _) => match r.stored? {
                        (0x2002, radius) => D::FloatingParabolaRadius { end, radius },
                        (_, k) => D::FloatingParabolaK { end, k },
                    },
                    CurveDef::ParabolaFloatingGrade(end, grade) => D::FloatingParabolaGrade { end, grade },
                    CurveDef::CircularLength(v) => D::CircularLength(v),
                    CurveDef::CircularRadius(v) => D::CircularRadius(v),
                    CurveDef::CircularThrough(p) => D::CircularThrough(p),
                    CurveDef::CircularThreePoints([start, on, end]) => D::CircularThreePoints { start, on, end },
                    CurveDef::Asymmetric(before, after) => D::Asymmetric { before, after },
                },
            };
            Some(StoredProfileEntity { id: r.id, previous: r.previous, next: r.next, constraint: r.code.1, definition, crest: r.crest })
        })
        .collect()
}

/// Every entity record in link order, run after run.
fn chain(data: &[u8], start: usize, end: usize) -> Vec<Record> {
    runs(data, start, end).into_iter().flatten().collect()
}

/// Ids of a design profile's entities in link order, each marked `true`
/// for a curve, with a fixed tangent's end station.
pub(super) fn entity_ids(data: &[u8], start: usize, end: usize) -> Vec<(i32, bool, Option<f64>)> {
    chain(data, start, end)
        .iter()
        .map(|r| match r.entity {
            Entity::Tangent(_, b) => (r.id, false, Some(b.x)),
            Entity::Curve(_) => (r.id, true, None),
            _ => (r.id, false, None),
        })
        .collect()
}

/// Every run's entities resolved into drawn segments.
fn design(data: &[u8], start: usize, end: usize) -> Option<Vec<Vec<Segment>>> {
    runs(data, start, end).iter().map(|run| solve(run)).collect()
}

/// One run's entities, each resolved: fixed tangents and curves stand on
/// their points, a free curve sits at the PVI of the tangents beside it, a
/// floating curve hangs from the tangent before it, a floating tangent
/// leaves the curve before it towards its point, a free tangent touches the
/// curves on both sides.
fn solve(owned: &[Record]) -> Option<Vec<Segment>> {
    // A tangent running backwards (one closes a surface profile) ends what
    // is drawn.
    let chain: Vec<&Record> = owned
        .iter()
        .take_while(|r| !matches!(r.entity, Entity::Tangent(a, b) if b.x < a.x))
        .collect();
    let n = chain.len();
    let mut shape: Vec<Option<Shape>> = vec![None; n];
    let mut from: Vec<Option<Vector2>> = vec![None; n];
    let mut to: Vec<Option<Vector2>> = vec![None; n];
    for (i, r) in chain.iter().enumerate() {
        match r.entity {
            Entity::Tangent(a, b) => {
                // Fixed tangents in a row meet end to start; a stray header
                // in a surface profile does not.
                if let Some(Entity::Tangent(_, last)) = i.checked_sub(1).map(|j| chain[j].entity) {
                    (last.distance(&a) <= 1e-6 * (1.0 + a.x.abs())).then_some(())?;
                }
                // A step (no station length) draws nothing.
                shape[i] = Some(if b.x > a.x { Shape::line(a, b) } else { Shape::Line { x0: a.x, y0: a.y, grade: 0.0 } });
                (from[i], to[i]) = (Some(a), Some(b));
            }
            Entity::Dependent(through) => to[i] = through,
            Entity::Curve(CurveDef::ParabolaThreePoints(p)) => {
                shape[i] = Some(parabola_through(p)?);
                (from[i], to[i]) = (Some(p[0]), Some(p[2]));
            }
            Entity::Curve(CurveDef::CircularThreePoints(p)) => {
                shape[i] = Some(Shape::Placed(circle_on_three_points(p)?));
                (from[i], to[i]) = (Some(p[0]), Some(p[2]));
            }
            Entity::Curve(CurveDef::ParabolaTwoPoints(p, q, a)) => {
                let l = q.x - p.x;
                // The chord's grade is the grade at the middle.
                shape[i] = Some(Shape::parabola(p, (q.y - p.y) / l - a * l, a));
                (from[i], to[i]) = (Some(p), Some(q));
            }
            Entity::Curve(CurveDef::ParabolaTwoPointsGrade(p, q, at_end, g)) => {
                let l = q.x - p.x;
                let chord = (q.y - p.y) / l;
                let a = if at_end { (g - chord) / l } else { (chord - g) / l };
                shape[i] = Some(Shape::parabola(p, if at_end { g - 2.0 * a * l } else { g }, a));
                (from[i], to[i]) = (Some(p), Some(q));
            }
            Entity::Curve(_) => {}
        }
    }
    for i in 0..n {
        let prev = i.checked_sub(1);
        match chain[i].entity {
            Entity::Curve(CurveDef::ParabolaFloating(through, a)) => {
                let line = shape[prev?]?;
                // Hangs from the line: line + a (s - s0)^2 through the point.
                let off = through.y - line.elevation_at(through.x);
                let a = a.abs() * off.signum();
                let s0 = through.x - (off / a).sqrt();
                let p0 = line.at(s0);
                shape[i] = Some(Shape::parabola(p0, line.grade_at(s0), a));
                (from[i], to[i]) = (Some(p0), Some(through));
                to[prev?] = Some(p0);
            }
            Entity::Curve(CurveDef::ParabolaFloatingGrade(through, gp)) => {
                let line = shape[prev?]?;
                let g = line.grade_at(through.x);
                let d = 2.0 * (through.y - line.elevation_at(through.x)) / (gp - g);
                let a = (gp - g) / (2.0 * d);
                (d > 0.0 && a.is_finite()).then_some(())?;
                let p0 = line.at(through.x - d);
                shape[i] = Some(Shape::parabola(p0, g, a));
                (from[i], to[i]) = (Some(p0), Some(through));
                to[prev?] = Some(p0);
            }
            Entity::Curve(
                def @ (CurveDef::ParabolaLength(_)
                | CurveDef::ParabolaK(_)
                | CurveDef::ParabolaRadius(_)
                | CurveDef::ParabolaThrough(_)
                | CurveDef::CircularLength(_)
                | CurveDef::CircularRadius(_)
                | CurveDef::CircularThrough(_)
                | CurveDef::Asymmetric(..)),
            ) => {
                // Between two fixed tangents, at their shared point.
                let (Entity::Tangent(a0, a1), Some(Entity::Tangent(b0, b1))) =
                    (chain[prev?].entity, chain.get(i + 1).map(|r| r.entity))
                else {
                    return None;
                };
                let (g1, g2) = ((a1.y - a0.y) / (a1.x - a0.x), (b1.y - b0.y) / (b1.x - b0.x));
                let form = match def {
                    CurveDef::ParabolaLength(l) => Form::Parabola(l),
                    CurveDef::ParabolaK(k) => Form::Parabola(k * 100.0 * (g2 - g1).abs()),
                    CurveDef::ParabolaRadius(r) => Form::Parabola(r * (g2 - g1).abs()),
                    CurveDef::ParabolaThrough(p) => Form::Parabola(parabola_length_through(a1, g1, g2, p)?),
                    CurveDef::Asymmetric(l1, l2) => Form::Asymmetric(l1, l2),
                    _ => {
                        let (center, radius) = placed_circle(a1, g1, g2, def)?;
                        Form::Circle { center, radius }
                    }
                };
                let placed = Placed { pvi: a1, g1, g2, form };
                shape[i] = Some(Shape::Placed(placed));
                (from[i], to[i]) = (Some(placed.start()), Some(placed.end()));
                to[prev?] = from[i];
                from[i + 1] = to[i];
            }
            Entity::Dependent(Some(p)) => {
                let before = shape[prev?]?;
                let lo = from[prev?]?.x;
                let s = root(|t| before.elevation_at(t) + before.grade_at(t) * (p.x - t) - p.y, lo, p.x)?;
                let q = before.at(s);
                shape[i] = Some(Shape::line(q, p));
                from[i] = Some(q);
                to[prev?] = Some(q);
            }
            Entity::Dependent(None) => {
                let (before, after) = (shape[prev?]?, shape.get(i + 1).copied().flatten()?);
                let (lo1, hi1) = (from[prev?]?.x, to[prev?]?.x);
                let (lo2, hi2) = (from[i + 1]?.x, to[i + 1]?.x);
                // A line touching the curve before at t1 touches the one
                // after where that curve's grade is the line's.
                let touch = |t1: f64| -> Option<(f64, f64)> {
                    let g = before.grade_at(t1);
                    let t2 = root(|t| after.grade_at(t) - g, lo2, hi2)?;
                    Some((t2, after.elevation_at(t2) - (before.elevation_at(t1) + g * (t2 - t1))))
                };
                let t1 = root(|t| touch(t).map_or(f64::NAN, |v| v.1), lo1, hi1)?;
                let t2 = touch(t1)?.0;
                let (p, q) = (before.at(t1), after.at(t2));
                shape[i] = Some(Shape::line(p, q));
                (from[i], to[i]) = (Some(p), Some(q));
                to[prev?] = Some(p);
                from[i + 1] = Some(q);
            }
            _ => {}
        }
    }
    (0..n)
        .map(|i| {
            Some(Segment {
                start: from[i]?,
                end: to[i]?,
                shape: shape[i]?,
            })
        })
        .collect()
}

/// A resolved entity's points: its ends, or the curve sampled.
fn sample(segment: &Segment) -> Vec<Vector2> {
    match segment.shape {
        Shape::Line { .. } => vec![segment.start, segment.end],
        shape => (0..=32)
            .map(|i| {
                let x = segment.start.x + (segment.end.x - segment.start.x) * f64::from(i) / 32.0;
                match i {
                    0 => segment.start,
                    32 => segment.end,
                    _ => shape.at(x),
                }
            })
            .collect(),
    }
}

/// Tangents and vertical curves of a profile, in station order.
pub(super) fn pieces(data: &[u8], start: usize, end: usize) -> Vec<(ProfilePiece, Vec<Vector2>)> {
    design(data, start, end)
        .unwrap_or_default()
        .iter()
        .flatten()
        .filter(|s| s.end.x > s.start.x + 1e-9)
        .map(|s| (s.shape.piece(), sample(s)))
        .collect()
}

/// Station/elevation polylines of a profile.
pub(super) fn polylines(data: &[u8], start: usize, end: usize) -> Vec<Vec<Vector2>> {
    let mut out: Vec<Vec<Vector2>> = Vec::new();
    for (_, run) in pieces(data, start, end) {
        match out.last_mut() {
            Some(last) if last.last().is_some_and(|p| p.distance(&run[0]) < 1e-9) => last.extend(&run[1..]),
            _ => out.push(run),
        }
    }
    out
}

/// A vertical point of intersection.
#[derive(Debug, Clone, Copy, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Pvi {
    /// Station and elevation.
    pub point: Vector2,
    /// Length of the vertical curve at this PVI, 0 without one.
    pub curve_length: f64,
}

/// PVIs of a profile: its start, every joint (a curve's PVI where the
/// grades on both sides of it meet), and its end.
pub(super) fn pvis(data: &[u8], start: usize, end: usize) -> Vec<Pvi> {
    design(data, start, end).unwrap_or_default().iter().flat_map(|run| run_pvis(run)).collect()
}

fn run_pvis(segments: &[Segment]) -> Vec<Pvi> {
    let Some(first) = segments.first() else {
        return Vec::new();
    };
    let at = |point: Vector2| Pvi { point, curve_length: 0.0 };
    let mut out = vec![at(first.start)];
    for (i, s) in segments.iter().enumerate() {
        match s.shape {
            Shape::Line { .. } => {
                // Two tangents meeting without a curve.
                if segments.get(i + 1).is_some_and(|n| matches!(n.shape, Shape::Line { .. })) {
                    out.push(at(s.end));
                }
            }
            Shape::Placed(p) => out.push(Pvi {
                point: p.pvi,
                curve_length: s.end.x - s.start.x,
            }),
            shape => {
                // A curve on its own: its PVI where its end grades cross.
                let (g1, g2) = (shape.grade_at(s.start.x), shape.grade_at(s.end.x));
                let x = if (g1 - g2).abs() > 1e-12 {
                    (s.end.y - s.start.y + g1 * s.start.x - g2 * s.end.x) / (g1 - g2)
                } else {
                    (s.start.x + s.end.x) / 2.0
                };
                out.push(Pvi {
                    point: Vector2::new(x, s.start.y + g1 * (x - s.start.x)),
                    curve_length: s.end.x - s.start.x,
                });
            }
        }
    }
    if let Some(last) = segments.last() {
        out.push(at(last.end));
    }
    out
}

/// The sampled station/elevation chain a surface profile stores, from its
/// kind-7 or kind-5 section:
///
/// ```text
/// class keys (see `alignment::class_keys`), 138-bit stamp, `BL kind`,
/// 5 x BD, 3 x BS, 10 bits, `BL n`, n entity records
/// ```
///
/// The 138-bit stamp after the keys is constant length in every sampled
/// record (the crate's own write `63 zero bits, BD 2, 9 bits 011011010`;
/// the application's vary inside the slot — a raw `BD`, or a short code
/// with 64 raw bits — and across the corpus's 343 profile records the
/// section always sits 138 bits after the keys). The fourth `BD` is the
/// offset the chain samples at (0 on an alignment's own profile, -25 on
/// Profile-6C's "EG - Surface - -25.000"). The records are the design
/// grammar's fixed tangents (11-bit prefix 2, 23-bit header, the four
/// `BL`s, `2RD start, 2RD end`, 4 bits).
///
/// Kind 7 (the whole sampled record, "Centerline EG": 324 records, 325
/// points, matching the application's `Profile.Entities`/`Profile.PVIs`
/// counts) chains end to start: each record's end is the next record's
/// start bit-exact, the ids run `1..n` with each record's
/// `previous`/`next` its neighbours, and the stations ascend strictly.
///
/// Kind 5 (the offset-sampled record, Profile-6C's "EG - Surface -
/// -25.000": 137 records) is sampled in pieces: where resampling breaks
/// the surface walk the next record restarts at the same station with a
/// new elevation (13 joints in the sample, elevation steps of 6.4e-5 to
/// 0.49 ft; twelve break the entity links, one stays linked across, so
/// the links are not the form's key — the kind word and the joints are).
/// The chain reads as every recorded coordinate in order: the first
/// record's start, each record's end, and at a joint the landing (the
/// next record's start) before it — 137 records, 13 joints, 151 points.
///
/// `None` outside these forms: a kind other than 7 or 5 (0 design, 0x102
/// the 2027 offset profiles), a record the entity grammar refuses, a kind
/// 7 list that does not chain, or a kind 5 list whose stations fall or
/// whose joints move along the station axis (the intersection-quadrant
/// records keep another schema; none reads here).
pub(super) fn surface_chain(data: &[u8], start: usize, end: usize) -> Option<Vec<Pvi>> {
    let mut bits = Bits::new(data, start, end);
    // The kind word sits where `section` finds it: after the keys, 65
    // bits, a `BD` and 7 bits.
    super::alignment::read_keys(&mut bits)?;
    let kind = bits.bit_long()?;
    (kind == 7 || kind == 5).then_some(())?;
    let piecewise = kind == 5;
    for _ in 0..5 {
        bits.bit_double()?;
    }
    for _ in 0..3 {
        bits.bit_short()?;
    }
    bits.pos += 10;
    let (records, _) = record_list_at(data, bits.pos, end)?;
    let mut points: Vec<Pvi> = Vec::with_capacity(records.len() + 1);
    let mut previous: Option<Vector2> = None;
    for record in &records {
        let Entity::Tangent(a, b) = record.entity else { return None };
        (record.code == (2, 0)).then_some(())?;
        // A record runs forward; a kind 5 joint either continues the walk
        // bit-exact or restarts it at the same station (the resampled
        // joint's landing is recorded data and joins the chain).
        (a.x < b.x).then_some(())?;
        if let Some(before) = previous {
            if before == a {
                // Bit-exact: the end already in the chain starts this record.
            } else if piecewise && before.x == a.x {
                points.push(Pvi { point: a, curve_length: 0.0 });
            } else {
                return None;
            }
        } else {
            points.push(Pvi { point: a, curve_length: 0.0 });
        }
        points.push(Pvi { point: b, curve_length: 0.0 });
        previous = Some(b);
    }
    if piecewise {
        points.windows(2).all(|w| w[0].point.x <= w[1].point.x).then_some(())?;
    } else {
        points.windows(2).all(|w| w[0].point.x < w[1].point.x).then_some(())?;
    }
    Some(points)
}

/// Whether a profile piece is a tangent or a vertical curve.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum ProfilePiece {
    Tangent,
    /// Symmetric parabola.
    Parabola,
    /// Asymmetric parabola: two parabolas meeting at the PVI.
    AsymmetricParabola,
    /// Circular curve.
    Circular,
}

/// Station and elevation range of a profile view and how they map to the
/// drawing.
#[derive(Debug, Clone, Copy, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct ProfileViewFrame {
    /// Drawing position of (`station_min`, `elevation_min`).
    pub origin: Vector2,
    pub station_min: f64,
    pub station_max: f64,
    pub elevation_min: f64,
    pub elevation_max: f64,
    /// Drawing units per elevation unit.
    pub vertical_scale: f64,
}

impl ProfileViewFrame {
    /// Drawing position of a station and elevation.
    pub fn to_drawing(&self, station: f64, elevation: f64) -> Vector2 {
        Vector2::new(
            self.origin.x + station - self.station_min,
            self.origin.y + (elevation - self.elevation_min) * self.vertical_scale,
        )
    }
}

/// A profile view's frame, read field by field:
///
/// ```text
/// BL 80, 2 bits, BL, BL, BL version, then version 5: BL key count, keys
/// (see alignment::key), BL 0, 121 bits; version 4: BL 0, 128 bits;
/// 3BD origin, 9 BD (rotation), BD,
/// RC n, n x 5 bits, BL m, m x record, 1 bit,
/// 3BD origin, BL, BL, 3 x 3BD range (min, min, max), 3 x 3BD (a copy),
/// BL, BL byte count + UTF-16 title, BL 0, 7 x BD, 6 x BL,
/// 3BD origin, 4 x BD, BD vertical scale
/// record: BL 0, BL, BD, BL, BD, 258 bits, BL n, n x BL, BL n, n x BL,
///     BL index (1, 2, …), BD, BD
/// ```
// ponytail: the 121/128, 5-bit and 258-bit runs are skipped by length
// (zero or constant in every sample).
/// The class data graph objects (profile views, TIN surfaces) open with:
/// `BL 80, 2 bits, BL, BL, 2 bits, RC version`, then version 5: `BL key
/// count`, keys (see alignment::key), `BL 0`, 121 bits; version 4 (the
/// 2013 class records): `BL 0`, 128 bits. The two bits before the version
/// are `01` in most records, so the pair reads like `BL version`; TIN
/// surfaces of some tutorial drawings hold `00` there.
pub(super) fn graph_head(bits: &mut Bits<'_>) -> Option<i32> {
    (bits.bit_long()? == 80).then_some(())?;
    bits.pos += 2;
    bits.bit_long()?;
    bits.bit_long()?;
    bits.skip(2)?;
    match bits.bits_value(8)? {
        5 => {
            for _ in 0..bits.bit_long()? {
                super::alignment::key(bits)?;
            }
            // Profiles and section views keep 0; the application's surface
            // records keep a count (21, 26, 50, 64, 93 in the samples).
            let closed = bits.bit_long()?;
            bits.pos += 121;
            Some(closed)
        }
        // Civil 3D 2013: no keys.
        4 => {
            let closed = bits.bit_long()?;
            bits.pos += 128;
            Some(closed)
        }
        _ => None,
    }
}

fn view_frame_fields(data: &[u8], start: usize, end: usize) -> Option<(ProfileViewFrame, usize, usize)> {
    let mut bits = Bits::new(data, start, end);
    graph_head(&mut bits)?;
    let point = |bits: &mut Bits<'_>| -> Option<Vector2> {
        let p = Vector2::new(bits.bit_double()?, bits.bit_double()?);
        (p.x.is_finite() && p.y.is_finite() && bits.bit_double()? == 0.0).then_some(p)
    };
    let origin = point(&mut bits)?;
    for _ in 0..10 {
        bits.bit_double()?;
    }
    let items = usize::from(bits.bits_value(8)?);
    bits.pos += 5 * items;
    // The band items, each opening with its gap to the view (a `BD`; 0 in
    // most samples, where it reads like `BL 0`).
    for _ in 0..bits.bit_long()? {
        bits.bit_double()?;
        bits.bit_long()?;
        bits.bit_double()?;
        bits.bit_long()?;
        bits.bit_double()?;
        bits.pos += 258;
        for _ in 0..2 {
            for _ in 0..bits.bit_long()? {
                bits.bit_long()?;
            }
        }
        bits.bit_long()?;
        bits.bit_double()?;
        bits.bit_double()?;
    }
    bits.pos += 1;
    (point(&mut bits)? == origin).then_some(())?;
    bits.bit_long()?;
    bits.bit_long()?;
    let (a, b, c) = (point(&mut bits)?, point(&mut bits)?, point(&mut bits)?);
    (a == b && c.x > a.x && c.y > a.y).then_some(())?;
    for _ in 0..3 {
        point(&mut bits)?;
    }
    bits.bit_long()?;
    let title = usize::try_from(bits.bit_long()?).ok()?;
    bits.pos += 8 * title;
    (bits.bit_long()? == 0).then_some(())?;
    for _ in 0..7 {
        bits.bit_double()?;
    }
    for _ in 0..6 {
        bits.bit_long()?;
    }
    (point(&mut bits)? == origin).then_some(())?;
    for _ in 0..4 {
        bits.bit_double()?;
    }
    let at = bits.pos;
    let vertical_scale = bits.bit_double().filter(|v| v.is_finite() && *v > 0.0)?;
    Some((ProfileViewFrame {
        origin,
        station_min: a.x,
        station_max: c.x,
        elevation_min: a.y,
        elevation_max: c.y,
        vertical_scale,
    }, at, bits.pos))
}

/// Frame from the body: [`view_frame_fields`].
pub(super) fn view_frame_stored(data: &[u8], start: usize, end: usize) -> Option<ProfileViewFrame> {
    view_frame_fields(data, start, end).map(|(f, _, _)| f)
}

/// The stored vertical scale of a view record with its bits: the last of
/// the five doubles after the frame's second origin (see
/// [`view_frame_fields`]).
pub(super) fn view_vertical_scale_span(data: &[u8], start: usize, end: usize) -> Option<(f64, usize, usize)> {
    view_frame_fields(data, start, end).map(|(f, at, end)| (f.vertical_scale, at, end))
}

/// One band row of a profile view's bands table, read field by field (see
/// [`view_frame_fields`]): the row's typed members and its band id word.
/// The run and the two id lists the record keeps beside them are the
/// application's save state and are not read.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct ProfileViewBandRow {
    /// Above the view (the flags word's below-view bit is its negation).
    pub top: bool,
    pub label_at_start: bool,
    pub label_at_end: bool,
    pub show_labels: bool,
    /// Gap between the view (or the band before) and the band.
    pub gap: f64,
    pub weeding: f64,
    /// 0 none, 1 both, 2 right, 3 left.
    pub stagger: i32,
    pub stagger_height: f64,
    /// The record's band id word (1, 2, … at creation; the application
    /// allocates new ids when it rebuilds rows).
    pub id: i32,
    /// The stored label intervals (the band style's, or the view grid's
    /// where the application saved a grid-matched view).
    pub major_interval: f64,
    pub minor_interval: f64,
    /// The row's band style, and the profiles it reads (hard and soft
    /// references of the view, one row per band in the record's row
    /// order).
    pub style: u64,
    pub profile1: u64,
    pub profile2: u64,
}

/// The band rows of a view record, in the record's stored order, with
/// each row's style and profile references from the view's typed
/// references: `nb` x (the band's label group), soft 0, hard-owner 0, the
/// view style, the alignment, `np` x (profile, profile style, hard 0),
/// `nb` x (band style, data source, alignment, profile1, profile2), then
/// six null tail references. `None` outside the record grammar or where
/// the references are not this layout (a view whose graph draws network
/// parts holds more).
pub(super) fn view_band_rows(data: &[u8], start: usize, end: usize, refs: &[(u64, u8)]) -> Option<Vec<ProfileViewBandRow>> {
    let mut b = Bits::new(data, start, end);
    graph_head(&mut b)?;
    let origin = |b: &mut Bits<'_>| -> Option<Vector2> {
        let p = Vector2::new(b.bit_double()?, b.bit_double()?);
        (p.x.is_finite() && p.y.is_finite() && b.bit_double()? == 0.0).then_some(p)
    };
    origin(&mut b)?;
    for _ in 0..10 {
        b.bit_double()?;
    }
    let items = usize::from(b.bits_value(8)?);
    b.pos += 5 * items;
    let count = usize::try_from(b.bit_long()?).ok()?;
    let mut rows = Vec::new();
    for _ in 0..count {
        let gap = b.bit_double()?;
        let flags = u32::try_from(b.bit_long()?).ok()?;
        let weeding = b.bit_double()?;
        let stagger = b.bit_long()?;
        let height = b.bit_double()?;
        b.pos += 258;
        for _ in 0..2 {
            for _ in 0..b.bit_long()? {
                b.bit_long()?;
            }
        }
        let id = b.bit_long()?;
        let major = b.bit_double()?;
        let minor = b.bit_double()?;
        rows.push((gap, flags, weeding, stagger, height, id, major, minor));
    }
    let nb = count;
    let rest = refs.len().checked_sub(10 + 6 * nb)?;
    (rest % 3 == 0).then_some(())?;
    let tail = refs.get(refs.len() - 6..)?;
    for (r, kind) in tail.iter().zip([5u8, 5, 5, 5, 4, 5]) {
        (r.1 == kind && r.0 == 0).then_some(())?;
    }
    let alignment = refs.get(nb + 3)?.0;
    let base = refs.len() - 6 - 5 * nb;
    rows.into_iter().enumerate().map(|(i, r)| {
        let row = refs.get(base + 5 * i..base + 5 * i + 5)?;
        (row[2].0 == alignment).then_some(())?;
        Some(ProfileViewBandRow {
            top: r.1 & 1 == 0,
            label_at_start: r.1 & 0x10 != 0,
            label_at_end: r.1 & 0x20 != 0,
            show_labels: r.1 & 0x100 != 0,
            gap: r.0,
            weeding: r.2,
            stagger: r.3,
            stagger_height: r.4,
            id: r.5,
            major_interval: r.6,
            minor_interval: r.7,
            style: row[0].0,
            profile1: row[3].0,
            profile2: row[4].0,
        })
    }).collect()
}

/// One band row's span in the record, its raw members, and the offsets
/// the rows update needs ([`view_band_rows`](super::profile::view_band_rows)
/// reads the same grammar).
#[cfg_attr(not(test), expect(dead_code, reason = "read by `set_profile_view_band_rows`, which is not exported yet"))]
#[derive(Debug, Clone, PartialEq)]
pub(super) struct BandRowSpan {
    /// The row's bits, from its gap to its minor interval inclusive.
    pub start: usize,
    pub end: usize,
    /// The run of private bytes and the two private id lists.
    pub run_at: usize,
    pub lists_at: usize,
    pub lists_end: usize,
    /// The row's members as the record stores them: the gap, the flags
    /// word, the weeding distance, the stagger and its height, the band
    /// id, and the stored major and minor label intervals.
    pub gap: f64,
    pub flags: i32,
    pub weeding: f64,
    pub stagger: i32,
    pub height: f64,
    pub id: i32,
    pub major: f64,
    pub minor: f64,
}

/// The spans of a view record's band rows, in the record's stored order;
/// `None` outside the grammar [`view_band_rows`](super::profile::view_band_rows)
/// reads.
#[cfg_attr(not(test), expect(dead_code, reason = "read by `set_profile_view_band_rows`, which is not exported yet"))]
pub(super) fn view_band_row_spans(data: &[u8], start: usize, end: usize) -> Option<Vec<BandRowSpan>> {
    let mut b = Bits::new(data, start, end);
    graph_head(&mut b)?;
    let origin = |b: &mut Bits<'_>| -> Option<Vector2> {
        let p = Vector2::new(b.bit_double()?, b.bit_double()?);
        (p.x.is_finite() && p.y.is_finite() && b.bit_double()? == 0.0).then_some(p)
    };
    origin(&mut b)?;
    for _ in 0..10 {
        b.bit_double()?;
    }
    let items = usize::from(b.bits_value(8)?);
    b.pos += 5 * items;
    let count = usize::try_from(b.bit_long()?).ok()?;
    let mut spans = Vec::new();
    for _ in 0..count {
        let row = b.pos;
        let gap = b.bit_double()?;
        let flags = b.bit_long()?;
        let weeding = b.bit_double()?;
        let stagger = b.bit_long()?;
        let height = b.bit_double()?;
        let run_at = b.pos;
        b.pos += 258;
        let lists_at = b.pos;
        for _ in 0..2 {
            for _ in 0..b.bit_long()? {
                b.bit_long()?;
            }
        }
        let lists_end = b.pos;
        let id = b.bit_long()?;
        let major = b.bit_double()?;
        let minor = b.bit_double()?;
        spans.push(BandRowSpan { start: row, end: b.pos, run_at, lists_at, lists_end, gap, flags, weeding, stagger, height, id, major, minor });
    }
    Some(spans)
}


/// Profile Locking settings of a profile, from the
/// `AECC_NOTIFICATIONINFOS` object it owns.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct ProfileLocking {
    /// Anchor profile geometry points to alignment geometry points (false:
    /// anchor the profile to the alignment's start).
    pub anchor_to_geometry: bool,
    /// Modify affected entities (false: delete them).
    pub modify_affected: bool,
    /// Notify which entities are affected.
    pub notify: bool,
    /// Ids of the profile entities waiting to be reported as affected by
    /// an alignment edit.
    pub affected: Vec<i32>,
}

/// After the common object data: 18 bits (the same in every sample),
/// `BL n, n x BL entity id, B anchor, B modify, B notify`.
pub(super) fn locking(data: &[u8], start: usize, end: usize) -> Option<ProfileLocking> {
    let mut bits = Bits::new(data, start + 18, end);
    let n = bits.bit_long()?;
    if !(0..10_000).contains(&n) {
        return None;
    }
    let affected = (0..n).map(|_| bits.bit_long()).collect::<Option<Vec<_>>>()?;
    Some(ProfileLocking {
        anchor_to_geometry: bits.bit()?,
        modify_affected: bits.bit()?,
        notify: bits.bit()?,
        affected,
    })
}

/// Design Criteria check boxes of a profile.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct ProfileCriteria {
    pub criteria_based_design: bool,
    pub design_criteria_file: bool,
    pub design_check_set: bool,
}

/// The last three of the 10 criteria bits before the entity list (see
/// [`section`]).
pub(super) fn criteria(data: &[u8], start: usize, end: usize) -> Option<ProfileCriteria> {
    let (at, _) = section(data, start, end)?;
    let mut bits = Bits::new(data, at + 7, end);
    Some(ProfileCriteria {
        criteria_based_design: bits.bit()?,
        design_criteria_file: bits.bit()?,
        design_check_set: bits.bit()?,
    })
}

/// The minimum K values design criteria give a parabolic vertical curve.
#[derive(Debug, Clone, Copy, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct CurveMinimumK {
    /// The curve entity's id.
    pub id: i32,
    /// Crest or sag, where the record says (a floating curve does not).
    pub crest: Option<bool>,
    /// Stopping sight distance; `None` without design criteria.
    pub stopping_sight: Option<f64>,
    /// Passing sight distance.
    pub passing_sight: Option<f64>,
    /// Most likely the headlight sight distance.
    pub headlight_sight: Option<f64>,
}

/// The minimum K values of every parabola in the entity list (see
/// [`record_list_at`]).
pub(super) fn curve_minimum_k(data: &[u8], start: usize, end: usize) -> Vec<CurveMinimumK> {
    chain(data, start, end)
        .iter()
        .filter_map(|r| {
            let [stopping_sight, passing_sight, headlight_sight] = r.minimum_k?;
            Some(CurveMinimumK {
                id: r.id,
                crest: r.crest,
                stopping_sight,
                passing_sight,
                headlight_sight,
            })
        })
        .collect()
}

// The `AECC_PROFILE_VIEW` class body (`AeccDbGraphProfile`), read as a
// typed walk from the class body's first bit: the decode-model ruling of
// PR #1646. The walk arrives at the graph-list count by position; it is
// never scanned for.
//
// The walk is pinned. Its fields are `bit_short`s whose length and value
// are fixed by the four captured delete records (the view at handle
// `476F` in `ENTDEL_d9pipe_1/2` and `ENTDEL_d9structure_1/2`): the
// records' selector bits are identical in all four, and every row's
// value but the graph-list count is constant. Fields whose meaning is
// not studied keep their measured shape and value; nothing is invented.
// The head is [`graph_head`]'s shape with one difference: these records
// close the head's second value in a 16-bit word (`bit_short`), where
// [`graph_head`] reads a 32-bit `bit_long` and fails. The run between
// the two row tables closes no field walk (every field form the crate
// reads dead-ends there), so it is skipped by length, the way
// `alignment::read_keys` skips its 65-bit run.

/// One pinned row of the view body walk: a `bit_short` and the length
/// and value it must take.
type ViewBodyRow = (u8, i16);

/// The view body's fields from the body start to the unnamed run: 344 pinned `bit_short`s.
const VIEW_BODY_PREFIX: [ViewBodyRow; 344] = [
    (2, 0),
    (18, 24324),
    (18, 16648),
    (10, 66),
    (18, -20991),
    (2, 0),
    (18, 12548),
    (18, 4),
    (18, 0),
    (18, 0),
    (18, 4098),
    (18, 1028),
    (18, 1024),
    (18, -17915),
    (18, 12548),
    (18, 4),
    (18, 0),
    (18, 0),
    (18, 4105),
    (18, -15353),
    (18, 5632),
    (2, 0),
    (18, 22280),
    (10, 130),
    (10, 171),
    (2, 0),
    (18, -32724),
    (18, 31552),
    (2, 0),
    (2, 0),
    (18, 11524),
    (18, 518),
    (18, 442),
    (18, 1036),
    (18, -6126),
    (18, -15344),
    (18, 16),
    (18, 0),
    (18, 0),
    (18, 16404),
    (18, -17910),
    (18, 25860),
    (18, 2308),
    (2, 0),
    (2, 256),
    (2, 0),
    (2, 0),
    (18, 16644),
    (18, 3096),
    (18, 1800),
    (2, 256),
    (10, 2),
    (2, 0),
    (18, 16),
    (2, 256),
    (10, 0),
    (2, 0),
    (18, 16),
    (2, 256),
    (2, 0),
    (18, 1026),
    (18, -5887),
    (10, 110),
    (10, 23),
    (2, 256),
    (18, 25984),
    (10, 146),
    (18, 24832),
    (2, 256),
    (2, 0),
    (18, -25000),
    (2, 256),
    (18, -2397),
    (10, 160),
    (10, 53),
    (18, -24108),
    (10, 230),
    (18, 4162),
    (2, 0),
    (18, 4098),
    (2, 0),
    (18, 321),
    (2, 0),
    (18, 257),
    (18, 0),
    (18, 0),
    (18, 0),
    (18, 5632),
    (10, 64),
    (2, 0),
    (2, 0),
    (18, 0),
    (18, 0),
    (18, 0),
    (18, 0),
    (18, 0),
    (18, 0),
    (18, 0),
    (18, 0),
    (18, 0),
    (18, 0),
    (18, 0),
    (18, 0),
    (18, 0),
    (18, 0),
    (18, 16394),
    (10, 0),
    (18, 0),
    (18, 0),
    (18, -27643),
    (18, 0),
    (18, 0),
    (18, 0),
    (18, 741),
    (10, 233),
    (10, 110),
    (10, 23),
    (2, 256),
    (18, 25984),
    (10, 146),
    (18, 24832),
    (2, 256),
    (2, 0),
    (18, -25000),
    (2, 256),
    (18, -2397),
    (10, 160),
    (10, 32),
    (10, 4),
    (18, 18),
    (10, 0),
    (18, 0),
    (18, 0),
    (18, 2816),
    (18, 224),
    (18, 0),
    (18, 0),
    (10, 68),
    (10, 200),
    (18, 64),
    (18, 0),
    (18, 0),
    (18, -32589),
    (18, 0),
    (18, 0),
    (18, 4357),
    (2, 256),
    (18, 129),
    (18, 0),
    (18, 0),
    (2, 0),
    (18, -6127),
    (18, 0),
    (18, 0),
    (18, -32512),
    (18, 1146),
    (18, 0),
    (18, 0),
    (18, 2816),
    (18, 224),
    (18, 0),
    (18, 0),
    (10, 68),
    (10, 200),
    (18, 64),
    (18, 0),
    (18, 0),
    (18, -32589),
    (18, 0),
    (18, 0),
    (18, 4357),
    (2, 256),
    (18, 129),
    (18, 0),
    (18, 0),
    (2, 0),
    (18, -6127),
    (18, 0),
    (18, 0),
    (18, -32512),
    (18, 1146),
    (18, 1056),
    (18, 512),
    (10, 177),
    (2, 256),
    (2, 0),
    (18, -18944),
    (18, -20479),
    (18, -8186),
    (18, -32744),
    (18, 114),
    (10, 160),
    (18, 7),
    (18, 28),
    (18, 102),
    (10, 64),
    (18, 16390),
    (18, 26),
    (18, 104),
    (10, 200),
    (18, 8197),
    (18, -32722),
    (18, 124),
    (10, 0),
    (18, 10),
    (18, 41),
    (18, 158),
    (2, 0),
    (18, 2496),
    (18, 9856),
    (18, -30208),
    (18, 0),
    (18, 16),
    (18, 0),
    (18, 1536),
    (18, -24512),
    (18, 0),
    (18, 0),
    (18, 516),
    (18, 5160),
    (18, -21846),
    (2, 0),
    (2, 0),
    (2, 0),
    (2, 0),
    (2, 0),
    (2, 0),
    (2, 0),
    (2, 0),
    (2, 0),
    (2, 0),
    (2, 0),
    (2, 0),
    (2, 0),
    (2, 0),
    (2, 0),
    (2, 256),
    (18, -855),
    (18, -21846),
    (2, 0),
    (2, 0),
    (2, 0),
    (2, 0),
    (2, 0),
    (2, 0),
    (2, 0),
    (2, 0),
    (2, 0),
    (2, 0),
    (2, 0),
    (2, 0),
    (2, 0),
    (2, 0),
    (2, 0),
    (2, 256),
    (18, -599),
    (18, 8324),
    (18, 16800),
    (18, -32764),
    (18, 7744),
    (2, 0),
    (10, 91),
    (2, 0),
    (10, 23),
    (2, 256),
    (18, 25984),
    (10, 146),
    (18, 24832),
    (2, 256),
    (2, 0),
    (18, -25000),
    (2, 256),
    (18, -2397),
    (10, 160),
    (10, 84),
    (2, 0),
    (18, 0),
    (18, 0),
    (18, 1024),
    (2, 0),
    (18, 16513),
    (2, 0),
    (18, 1),
    (18, -25856),
    (18, 120),
    (2, 0),
    (2, 256),
    (10, 128),
    (18, 108),
    (10, 184),
    (18, 8198),
    (18, -32740),
    (18, 104),
    (10, 192),
    (18, 7),
    (18, -32743),
    (18, 80),
    (10, 144),
    (18, -32762),
    (18, 26),
    (18, 114),
    (10, 72),
    (18, -24565),
    (18, 31),
    (18, 64),
    (2, 0),
    (2, 0),
    (18, 10496),
    (18, -25088),
    (18, 12290),
    (18, 8201),
    (18, 38),
    (18, 138),
    (18, 1024),
    (18, 0),
    (18, 0),
    (18, 4102),
    (18, 160),
    (18, 0),
    (18, 256),
    (18, 2562),
    (18, 10772),
    (2, 0),
    (2, 0),
    (2, 0),
    (2, 0),
    (2, 0),
    (2, 0),
    (2, 0),
    (2, 0),
    (2, 0),
    (2, 0),
    (2, 0),
    (2, 0),
    (2, 0),
    (2, 0),
    (2, 0),
    (2, 0),
    (2, 0),
    (2, 0),
    (2, 0),
    (2, 0),
    (2, 256),
    (18, -855),
];

/// The view body's fields from the unnamed run to the tail: 304 pinned `bit_short`s.
const VIEW_BODY_SUFFIX: [ViewBodyRow; 304] = [
    (2, 0),
    (2, 0),
    (18, 18453),
    (18, -23928),
    (18, 3488),
    (2, 0),
    (18, -13824),
    (18, -20477),
    (18, 8204),
    (18, 58),
    (18, 210),
    (2, 256),
    (10, 224),
    (18, 55),
    (18, 256),
    (18, 0),
    (18, 0),
    (18, -31743),
    (2, 0),
    (18, 160),
    (18, 0),
    (18, 256),
    (18, -30207),
    (18, -22000),
    (2, 0),
    (2, 0),
    (2, 0),
    (2, 0),
    (2, 0),
    (2, 0),
    (2, 0),
    (2, 0),
    (2, 0),
    (2, 0),
    (2, 0),
    (2, 0),
    (2, 0),
    (2, 0),
    (2, 0),
    (2, 0),
    (2, 0),
    (2, 0),
    (2, 0),
    (2, 256),
    (10, 169),
    (2, 256),
    (2, 256),
    (2, 256),
    (10, 19),
    (18, -13108),
    (2, 256),
    (18, -13108),
    (2, 256),
    (18, -24636),
    (2, 256),
    (18, 27685),
    (18, -25820),
    (2, 256),
    (2, 256),
    (10, 144),
    (2, 256),
    (2, 256),
    (2, 256),
    (18, -24161),
    (18, 4129),
    (18, 0),
    (18, 0),
    (18, 8256),
    (2, 0),
    (2, 0),
    (18, 16),
    (18, 0),
    (18, 1536),
    (18, -24504),
    (10, 64),
    (18, 0),
    (18, 0),
    (18, 8801),
    (2, 0),
    (18, 21013),
    (18, 8226),
    (2, 0),
    (2, 0),
    (10, 128),
    (18, 232),
    (2, 256),
    (18, 3616),
    (2, 0),
    (18, -11776),
    (18, 30723),
    (18, -16371),
    (18, 0),
    (10, 0),
    (18, 0),
    (18, 0),
    (10, 132),
    (18, 40),
    (18, 0),
    (18, 0),
    (10, 0),
    (2, 0),
    (18, 5160),
    (18, -21846),
    (2, 0),
    (2, 0),
    (2, 0),
    (2, 0),
    (2, 0),
    (2, 0),
    (2, 0),
    (2, 0),
    (2, 0),
    (2, 0),
    (2, 0),
    (2, 0),
    (2, 0),
    (2, 0),
    (2, 0),
    (2, 256),
    (10, 169),
    (2, 256),
    (2, 256),
    (2, 256),
    (18, -21974),
    (2, 0),
    (2, 0),
    (2, 0),
    (2, 0),
    (2, 0),
    (2, 0),
    (2, 0),
    (2, 0),
    (2, 0),
    (2, 0),
    (2, 0),
    (2, 0),
    (2, 0),
    (2, 0),
    (2, 0),
    (2, 0),
    (2, 256),
    (18, -599),
    (18, 8836),
    (18, 21845),
    (10, 85),
    (18, 129),
    (18, 21761),
    (10, 85),
    (18, -23422),
    (18, 84),
    (18, 0),
    (18, 256),
    (2, 0),
    (18, -24504),
    (10, 64),
    (18, 0),
    (18, 0),
    (18, 8801),
    (2, 0),
    (18, 21013),
    (18, 8226),
    (2, 0),
    (2, 0),
    (10, 128),
    (18, 232),
    (2, 256),
    (18, 3616),
    (2, 0),
    (18, -11776),
    (18, 30723),
    (18, -16371),
    (18, 0),
    (10, 0),
    (18, 0),
    (18, 0),
    (10, 132),
    (18, 5416),
    (18, -21974),
    (2, 0),
    (2, 0),
    (2, 0),
    (2, 0),
    (2, 0),
    (2, 0),
    (2, 0),
    (2, 0),
    (2, 0),
    (2, 0),
    (2, 0),
    (2, 0),
    (2, 0),
    (2, 0),
    (2, 0),
    (2, 0),
    (2, 256),
    (10, 173),
    (2, 256),
    (2, 256),
    (2, 256),
    (18, -13236),
    (2, 256),
    (18, -13108),
    (2, 256),
    (18, -15156),
    (2, 0),
    (10, 253),
    (18, 129),
    (18, 0),
    (18, 0),
    (18, -12798),
    (18, 0),
    (18, 0),
    (18, 5120),
    (10, 28),
    (2, 0),
    (18, 16),
    (18, 0),
    (18, 0),
    (18, -8148),
    (18, 0),
    (18, 0),
    (18, 17409),
    (10, 200),
    (18, 64),
    (18, 0),
    (18, 8192),
    (10, 30),
    (2, 0),
    (18, 0),
    (18, 0),
    (18, 8192),
    (10, 30),
    (2, 0),
    (18, 18705),
    (10, 1),
    (18, 0),
    (18, 0),
    (18, 1280),
    (2, 0),
    (10, 192),
    (18, -29992),
    (2, 0),
    (2, 256),
    (18, 24056),
    (10, 155),
    (2, 0),
    (18, 228),
    (18, 0),
    (18, 0),
    (18, 16768),
    (10, 2),
    (18, -11158),
    (2, 0),
    (2, 0),
    (2, 256),
    (2, 0),
    (18, -21846),
    (2, 0),
    (2, 0),
    (2, 0),
    (2, 256),
    (10, 41),
    (2, 256),
    (2, 256),
    (2, 0),
    (10, 171),
    (10, 74),
    (2, 256),
    (2, 0),
    (18, -21846),
    (2, 0),
    (2, 0),
    (2, 0),
    (2, 256),
    (10, 41),
    (2, 256),
    (2, 256),
    (2, 0),
    (10, 171),
    (10, 74),
    (2, 256),
    (2, 0),
    (18, -21846),
    (2, 0),
    (2, 0),
    (2, 0),
    (2, 256),
    (10, 41),
    (2, 256),
    (2, 256),
    (2, 0),
    (10, 171),
    (10, 74),
    (2, 256),
    (2, 0),
    (18, -21846),
    (2, 0),
    (2, 0),
    (2, 0),
    (2, 256),
    (10, 41),
    (2, 256),
    (2, 256),
    (2, 256),
];

/// The unnamed run between the row tables, skipped by length.
const VIEW_BODY_SPAN_BITS: usize = 1420;

/// The 13 fixed `bit_short`s between the graph-list count and the
/// closing word; the same values in all four captured records.
const VIEW_TAIL_RUN: [i16; 13] = [0, 0, 0, 0, 1, 0, 2, 0, 3, 0, 4, 0, 0];

/// The typed model of one `AECC_PROFILE_VIEW` class body; see
/// [`ToolsetEntity::profile_view_body`].
#[derive(Debug, Clone, PartialEq)]
pub struct ProfileViewBody {
    /// The class body's first bit (the head's first `bit_short`).
    pub head_at: usize,
    /// The head's 16-bit word, the read [`graph_head`] cannot make.
    pub head_word: i16,
    /// The version byte the head closes with (`0x50` in the corpus).
    pub version: u8,
    /// The body's first field, after the head.
    pub body_at: usize,
    /// The graph-list count the walk arrives at: how many
    /// graph-profile network parts the view names (5 in a before
    /// record, 4 in the after record of the captured deletes).
    pub graph_list_count: i32,
    /// The count's bit position.
    pub count_at: usize,
    /// The tail's closing word — `bit_short 607`, the same value the
    /// `AECC_NETWORK` record closes with.
    pub closing_word: i16,
    /// The closing word's bit position.
    pub closing_word_at: usize,
    /// One past the tail's final pad bit: the class body's end.
    pub end_at: usize,
}

/// The profile view's class head: `bit_short 80`, 2 bits, `bit_short`
/// (the head word), `bit_short 80`, 2 bits, the `0x50` version byte.
/// [`graph_head`] reads the second value as a `bit_long`, which needs a
/// 32-bit payload; these records close it in 16 bits and fail there.
fn graph_view_head(bits: &mut Bits<'_>) -> Option<(i16, u8)> {
    (bits.bit_short()? == 80).then_some(())?;
    bits.skip(2)?;
    let word = bits.bit_short()?;
    (bits.bit_short()? == 80).then_some(())?;
    bits.skip(2)?;
    let version = bits.bits_value(8)?;
    (version == 0x50).then_some(())?;
    Some((word, version))
}

/// One pinned row: a `bit_short` of exactly the row's length and value.
fn view_row(bits: &mut Bits<'_>, row: ViewBodyRow) -> Option<()> {
    let at = bits.pos;
    let value = bits.bit_short()?;
    (bits.pos - at == usize::from(row.0) && value == row.1).then_some(())
}

impl crate::classes::ToolsetEntity {
    /// The record's [`ProfileViewBody`] — the typed walk of an
    /// `AECC_PROFILE_VIEW` class body from its first bit to the
    /// graph-list count and the tail. `None` for any other class or a
    /// body the pinned walk does not fit.
    pub fn profile_view_body(&self) -> Option<ProfileViewBody> {
        if self.dxf_name != "AECC_PROFILE_VIEW" {
            return None;
        }
        let (data, start, end) = self.main_stream()?;
        let mut bits = Bits::new(data, start, end);
        let head_at = bits.pos;
        let (head_word, version) = graph_view_head(&mut bits)?;
        let body_at = bits.pos;
        for &row in &VIEW_BODY_PREFIX {
            view_row(&mut bits, row)?;
        }
        bits.skip(VIEW_BODY_SPAN_BITS)?;
        for &row in &VIEW_BODY_SUFFIX {
            view_row(&mut bits, row)?;
        }
        // The tail: one clear bit, a two-bit zero `bit_long`, the
        // graph-list count (a byte-form `bit_long`), the fixed run, the
        // closing word (a 16-bit `bit_short`), one pad bit.
        (!(bits.bit()?)).then_some(())?;
        let zero_at = bits.pos;
        let zero = bits.bit_long()?;
        (zero == 0 && bits.pos - zero_at == 2).then_some(())?;
        let count_at = bits.pos;
        let count_len_at = bits.pos;
        let count = bits.bit_long()?;
        (count != 0 && bits.pos - count_len_at == 10).then_some(())?;
        for &value in &VIEW_TAIL_RUN {
            (bits.bit_short()? == value).then_some(())?;
        }
        let closing_word_at = bits.pos;
        let closing_len_at = bits.pos;
        let closing_word = bits.bit_short()?;
        (closing_word != 0 && closing_word != 256 && bits.pos - closing_len_at == 18).then_some(())?;
        (!(bits.bit()?)).then_some(())?;
        (bits.pos == end).then_some(())?;
        Some(ProfileViewBody {
            head_at,
            head_word,
            version,
            body_at,
            graph_list_count: count,
            count_at,
            closing_word,
            closing_word_at,
            end_at: bits.pos,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A bit writer matching the reads of [`Bits`].
    struct W {
        bits: Vec<bool>,
    }

    impl W {
        fn new() -> Self {
            Self { bits: Vec::new() }
        }
        fn raw(&mut self, count: usize, value: u64) -> &mut Self {
            for i in (0..count).rev() {
                self.bits.push(i < 64 && (value >> i) & 1 == 1);
            }
            self
        }
        /// BL.
        fn bl(&mut self, value: i32) -> &mut Self {
            match value {
                0 => self.raw(2, 0b10),
                -1..=255 => self.raw(2, 0b01).raw(8, value as u64),
                other => {
                    let le = u32::from_be_bytes(other.to_le_bytes());
                    self.raw(2, 0b00).raw(32, le as u64)
                }
            }
        }
        /// BD.
        fn bd(&mut self, value: f64) -> &mut Self {
            match value {
                0.0 => self.raw(2, 0b10),
                1.0 => self.raw(2, 0b01),
                other => {
                    for byte in other.to_le_bytes() {
                        self.raw(8, byte as u64);
                    }
                    self
                }
            }
        }
        /// RD.
        fn rd(&mut self, value: f64) -> &mut Self {
            for byte in value.to_le_bytes() {
                self.raw(8, byte as u64);
            }
            self
        }
        fn point(&mut self, x: f64, y: f64) -> &mut Self {
            self.rd(x).rd(y)
        }
        /// The class head and keys prologue every design profile opens with.
        fn keyed_head(&mut self) -> &mut Self {
            for value in [80, 0, 80, 80, 0] {
                self.bl(value);
            }
            self.bl(1); // schema word
            self.raw(6, 0b010101); // KEYED
            self.raw(8, 0); // no keys
            self.bl(0); // keys close
            self.raw(65, 0);
            self.bd(0.0);
            self.raw(7, 0)
        }
        /// One tangent record.
        fn tangent(&mut self, id: i32, previous: i32, next: i32, a: (f64, f64), b: (f64, f64)) -> &mut Self {
            self.raw(11, 2).raw(23, 0x08 << 13);
            self.bl(0).bl(id).bl(previous).bl(next);
            self.point(a.0, a.1).point(b.0, b.1);
            self.raw(4, 0)
        }
        /// One circular curve record through three points (constraint 11).
        fn circle(&mut self, id: i32, previous: i32, next: i32, p: [(f64, f64); 3]) -> &mut Self {
            self.raw(11, 4).raw(23, 0x08 << 13);
            self.bl(11).bl(id).bl(previous).bl(next);
            for (x, y) in p {
                self.point(x, y);
            }
            self
        }
        fn pack(self) -> (Vec<u8>, usize) {
            let len = self.bits.len();
            let mut data = Vec::with_capacity(len.div_ceil(8));
            for chunk in self.bits.chunks(8) {
                let mut byte = 0u8;
                for (i, bit) in chunk.iter().enumerate() {
                    byte |= (*bit as u8) << (7 - i);
                }
                data.push(byte);
            }
            (data, len)
        }
    }

    /// Kind 0x102 sections carry three more `BL` fields and a second
    /// 10-bit run before the entity list.
    #[test]
    fn reads_a_kind_0x102_section() {
        let mut w = W::new();
        w.keyed_head();
        w.bl(0x102);
        for _ in 0..3 {
            w.bd(0.0);
        }
        for _ in 0..4 {
            w.bl(0); // five BS 0 read as two bits each
        }
        w.raw(2, 0b11); // BS 256
        w.raw(10, 0); // criteria
        w.bl(0).bl(0).bl(0); // the extra fields
        w.raw(10, 0); // second run
        w.bl(1); // entity count
        w.tangent(1, 0, 0, (0.0, 0.0), (10.0, 0.0));
        let (data, len) = w.pack();
        let (_, list) = section(&data, 0, len).unwrap();
        let (records, _) = record_list_at(&data, list, len).unwrap();
        assert_eq!(records.len(), 1);
        assert_eq!(records[0].code, (2, 0));
    }

    /// The 2027 generator's circular curves stand on three points.
    #[test]
    fn places_circles_through_three_points_and_joins_them() {
        let mut w = W::new();
        w.keyed_head();
        w.bl(0);
        for _ in 0..3 {
            w.bd(0.0);
        }
        for _ in 0..5 {
            w.bl(0);
        }
        w.raw(10, 0);
        w.bl(4);
        w.tangent(1, 0, 2, (0.0, 10.0), (100.0, 10.0));
        w.circle(2, 1, 3, [(100.0, 10.0), (150.0, 0.0), (200.0, 10.0)]);
        w.circle(3, 2, 4, [(200.0, 10.0), (250.0, 0.0), (300.0, 10.0)]);
        w.tangent(4, 3, 0, (300.0, 10.0), (400.0, 10.0));
        let (data, len) = w.pack();
        let pvis = pvis(&data, 0, len);
        assert_eq!(pvis.len(), 4);
        // Each circle's PVI where the grades of the tangents beside it meet.
        assert!((pvis[1].point.x - 150.0).abs() < 1e-9);
        assert!((pvis[1].point.y + 130.0 / 12.0).abs() < 1e-9);
        assert_eq!(pvis[1].curve_length, 100.0);
        assert!((pvis[2].point.x - 250.0).abs() < 1e-9);
        assert!((pvis[2].point.y + 130.0 / 12.0).abs() < 1e-9);
        assert_eq!(pvis[2].curve_length, 100.0);
        // Both circles sit on their three points.
        let pieces = pieces(&data, 0, len);
        assert_eq!(
            pieces.iter().map(|(piece, _)| *piece).collect::<Vec<_>>(),
            [ProfilePiece::Tangent, ProfilePiece::Circular, ProfilePiece::Circular, ProfilePiece::Tangent]
        );
        let on = |piece: &(ProfilePiece, Vec<Vector2>), x: f64, y: f64| {
            piece.1.iter().any(|p| (p.x - x).abs() < 1e-9 && (p.y - y).abs() < 1e-9)
        };
        assert!(pieces[1].1.iter().all(|p| match p.x {
            x if (x - 100.0).abs() < 1e-9 => (p.y - 10.0).abs() < 1e-9,
            x if (x - 150.0).abs() < 1e-9 => p.y.abs() < 1e-9,
            x if (x - 200.0).abs() < 1e-9 => (p.y - 10.0).abs() < 1e-9,
            _ => true,
        }));
        assert!(on(&pieces[1], 150.0, 0.0) && on(&pieces[2], 250.0, 0.0));
    }
}
