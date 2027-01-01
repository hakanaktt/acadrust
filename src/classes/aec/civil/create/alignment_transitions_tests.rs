//! Free spiral-curve-spirals of every drawn shape, with a spiral on each
//! side or on one side only (`VertexCurve::Transitions`): made-up
//! alignments near E 500000, N 6900000, checked against the shapes' laws
//! worked out here step by step (not with the crate's own solver).

use super::*;
use crate::classes::aec::civil::SpiralShape;
use crate::io::dwg::{DwgReader, DwgWriter};
use std::f64::consts::PI;

const SHAPES: [SpiralShape; 7] = [
    SpiralShape::Clothoid,
    SpiralShape::SineHalfWave,
    SpiralShape::JapaneseCubic,
    SpiralShape::Bloss,
    SpiralShape::CubicParabola,
    SpiralShape::Sinusoidal,
    SpiralShape::Biquadratic,
];

/// A tenth of a millimetre.
const CLOSE: f64 = 1e-4;

/// How near the geometry points' stations come to the stored lengths: the
/// crate measures them along the drawn points, and the sine half-wave's
/// and the Japanese cubic's definitions make a curve whose length is not
/// exactly their stored length (up to 0.25 mm and 0.10 mm here; Civil 3D
/// stations them by the stored length).
fn along(shape: SpiralShape) -> f64 {
    match shape {
        SpiralShape::SineHalfWave => 3e-4,
        SpiralShape::JapaneseCubic => 1.5e-4,
        _ => CLOSE,
    }
}

/// Where a spiral of `length` ending at `radius` ends, started at the
/// origin along +x and turning left, and its heading there: marched in a
/// million steps from the shape's definition.
fn law_end(shape: SpiralShape, length: f64, radius: f64) -> (f64, f64, f64) {
    if length == 0.0 {
        return (0.0, 0.0, 0.0);
    }
    const STEPS: usize = 200_000;
    // The shapes defined along the arc: the fraction of the end curvature
    // reached at t = s / L.
    let along: Option<fn(f64) -> f64> = match shape {
        SpiralShape::Clothoid => Some(|t| t),
        SpiralShape::Bloss => Some(|t| 3.0 * t * t - 2.0 * t * t * t),
        SpiralShape::Sinusoidal => Some(|t| t - (2.0 * PI * t).sin() / (2.0 * PI)),
        SpiralShape::Biquadratic => Some(|t| if t < 0.5 { 2.0 * t * t } else { 1.0 - 2.0 * (1.0 - t) * (1.0 - t) }),
        _ => None,
    };
    if let Some(f) = along {
        let ds = length / STEPS as f64;
        let (mut x, mut y, mut heading) = (0.0, 0.0, 0.0);
        for i in 0..STEPS {
            // Heading at the step's middle: the curvature integrated by
            // the midpoint rule in two halves.
            let (s0, s1) = (i as f64 * ds, (i as f64 + 1.0) * ds);
            let k = |s: f64| f(s / length) / radius;
            let mid = heading + k(s0 + ds / 4.0) * ds / 2.0;
            x += mid.cos() * ds;
            y += mid.sin() * ds;
            heading = mid + k(s1 - ds / 4.0) * ds / 2.0;
        }
        return (x, y, heading);
    }
    // The shapes given as an offset y(x) from the tangent: y'' marched in
    // x up to the end abscissa X.
    let second: Box<dyn Fn(f64, f64) -> f64> = match shape {
        SpiralShape::SineHalfWave => Box::new(move |x, big| (1.0 - (PI * x / big).cos()) / (2.0 * radius)),
        // y = x^3 / (6 R X) (Japanese) or x^3 / (6 R L) (cubic parabola).
        SpiralShape::JapaneseCubic => Box::new(move |x, big| x / (radius * big)),
        _ => Box::new(move |x, _| x / (radius * length)),
    };
    let march = |big: f64, steps: usize| {
        let dx = big / steps as f64;
        let (mut y, mut slope, mut arc) = (0.0, 0.0, 0.0);
        for i in 0..steps {
            let x = (i as f64 + 0.5) * dx;
            let mid = slope + second(x, big) * dx / 2.0;
            y += mid * dx;
            arc += (1.0 + mid * mid).sqrt() * dx;
            slope += second(x, big) * dx;
        }
        (y, slope, arc)
    };
    let big = match shape {
        SpiralShape::SineHalfWave => length - (1.0 / 3.0 - 3.0 / (2.0 * PI * PI)) / 8.0 * length.powi(3) / (radius * radius),
        SpiralShape::JapaneseCubic => {
            // X + X^3 / (40 R^2) = L, by halving.
            let (mut lo, mut hi) = (0.0, length);
            for _ in 0..200 {
                let mid = (lo + hi) / 2.0;
                if mid + mid.powi(3) / (40.0 * radius * radius) < length { lo = mid } else { hi = mid }
            }
            lo
        }
        _ => {
            // The cubic parabola runs until its arc length is L.
            let (mut lo, mut hi) = (0.0, length);
            for _ in 0..50 {
                let mid = (lo + hi) / 2.0;
                if march(mid, 20_000).2 < length { lo = mid } else { hi = mid }
            }
            lo
        }
    };
    let (y, slope, _) = march(big, STEPS);
    (big, y, slope.atan())
}

/// The points of a spiral-curve-spiral between the line from `a` to `pi`
/// and the line from `pi` to `b`: TS, SC, CS, ST and the arc's sweep.
fn law_points(a: Vector2, pi: Vector2, b: Vector2, spiral_in: f64, radius: f64, spiral_out: f64, shape: SpiralShape) -> ([Vector2; 4], f64) {
    let h0 = (pi.y - a.y).atan2(pi.x - a.x);
    let delta = {
        let d = (b.y - pi.y).atan2(b.x - pi.x) - h0;
        (d + PI).rem_euclid(2.0 * PI) - PI
    };
    let side = delta.signum();
    let (x1, y1, t1) = law_end(shape, spiral_in, radius);
    let (x2, y2, t2) = law_end(shape, spiral_out, radius);
    let sweep = delta.abs() - t1 - t2;
    let rot = |v: (f64, f64), h: f64| (v.0 * h.cos() - v.1 * h.sin(), v.0 * h.sin() + v.1 * h.cos());
    // In the frame of the first line, from TS at the origin.
    let sc = (x1, side * y1);
    let centre = (sc.0 - side * radius * (side * t1).sin(), sc.1 + side * radius * (side * t1).cos());
    let back = rot((sc.0 - centre.0, sc.1 - centre.1), side * sweep);
    let cs = (centre.0 + back.0, centre.1 + back.1);
    // From ST backwards the spiral out turns the other way.
    let st_to_cs = rot((x2, -side * y2), delta + PI);
    let (ax, ay) = (cs.0 - st_to_cs.0, cs.1 - st_to_cs.1);
    // TS = PI - T1 (1, 0), ST = PI + T2 (cos delta, sin delta), ST = TS + (ax, ay).
    let t2_len = ay / delta.sin();
    let t1_len = ax - t2_len * delta.cos();
    let world = |p: (f64, f64)| {
        let q = rot((p.0 - t1_len, p.1), h0);
        Vector2::new(pi.x + q.0, pi.y + q.1)
    };
    ([world((0.0, 0.0)), world(sc), world(cs), world((t1_len + t2_len * delta.cos(), t2_len * delta.sin()))], sweep)
}

fn civil(doc: &CadDocument, h: Handle) -> crate::classes::ToolsetEntity {
    match doc.get_entity(h) {
        Some(crate::entities::EntityType::Extended(x)) => match &x.data {
            crate::entities::ExtendedEntityData::Civil(a) => a.clone(),
            _ => panic!("a civil object"),
        },
        _ => panic!("the alignment is in the drawing"),
    }
}

fn round_trip(doc: &CadDocument, tag: &str) -> CadDocument {
    let path = std::env::temp_dir().join(format!("civil-transitions-{tag}-{}.dwg", std::process::id()));
    DwgWriter::write_to_file(&path, doc).unwrap();
    let back = DwgReader::from_file(&path).unwrap().read().unwrap();
    std::fs::remove_file(&path).unwrap();
    back
}

/// The vertices of a made-up alignment turning `delta` (left positive) at
/// its middle vertex, lines `legs` long.
fn vertices(delta: f64, legs: f64, y: f64) -> [Vector2; 3] {
    let (a, pi) = (Vector2::new(500_000.0, 6_900_000.0 + y), Vector2::new(500_000.0 + legs, 6_900_000.0 + y + legs * 0.1));
    let h = 0.1f64.atan() + delta;
    [a, pi, Vector2::new(pi.x + legs * h.cos(), pi.y + legs * h.sin())]
}

struct Case {
    shape: SpiralShape,
    spiral_in: f64,
    radius: f64,
    spiral_out: f64,
    delta: f64,
    legs: f64,
}

fn cases() -> Vec<Case> {
    let mut out = Vec::new();
    for shape in SHAPES {
        for delta in [0.5, -0.5] {
            // Road sizes: equal, unequal, in only, out only.
            for (spiral_in, spiral_out) in [(40.0, 40.0), (60.0, 30.0), (60.0, 0.0), (0.0, 45.0)] {
                out.push(Case { shape, spiral_in, radius: 300.0, spiral_out, delta, legs: 400.0 });
            }
        }
        // Railway sizes.
        for (spiral_in, radius, spiral_out, delta) in [(150.0, 1500.0, 100.0, 0.3), (200.0, 3000.0, 0.0, -0.2), (0.0, 800.0, 120.0, 0.35), (30.0, 300.0, 30.0, -0.4)] {
            out.push(Case { shape, spiral_in, radius, spiral_out, delta, legs: 1200.0 });
        }
    }
    out
}

/// Every shape, left and right, equal and unequal, in only and out only,
/// road and railway sizes: written, read back, saved and read again, its
/// TS, SC, CS and ST, arc radius and lengths within a tenth of a
/// millimetre of the laws'.
#[test]
fn every_shape_either_side_any_length() {
    let mut doc = tests::drawing();
    let cases = cases();
    let mut written = Vec::new();
    for (i, c) in cases.iter().enumerate() {
        let v = vertices(c.delta, c.legs, i as f64 * 3000.0);
        let curve = VertexCurve::Transitions { spiral_in: c.spiral_in, radius: c.radius, spiral_out: c.spiral_out, shape: c.shape };
        let h = add_alignment_with_curves(&mut doc, &format!("T{i}"), &v, &[curve], None).unwrap_or_else(|e| panic!("case {i} {:?}: {e}", c.shape));
        written.push((h, v));
    }
    let laws: Vec<([Vector2; 4], f64)> = cases.iter().zip(&written).map(|(c, (_, v))| law_points(v[0], v[1], v[2], c.spiral_in, c.radius, c.spiral_out, c.shape)).collect();
    for (label, drawing) in [("written", doc.clone()), ("saved", round_trip(&doc, "all"))] {
        for (i, (c, (h, v))) in cases.iter().zip(&written).enumerate() {
            let what = format!("{label} case {i}: {:?} {} / {} / {} turning {}", c.shape, c.spiral_in, c.radius, c.spiral_out, c.delta);
            let a = civil(&drawing, *h);
            let elements = a.alignment_elements().unwrap();
            let scs = elements.iter().find(|e| matches!(e.kind, AlignmentElementKind::FreeSpiralCurveSpiral { .. })).unwrap_or_else(|| panic!("{what}"));
            assert_eq!(scs.kind, AlignmentElementKind::FreeSpiralCurveSpiral { spiral_in: c.spiral_in, radius: c.radius, spiral_out: c.spiral_out, shape: c.shape }, "{what}");
            let ([ts, sc, cs, st], sweep) = laws[i];
            let pieces = a.alignment_pieces_with_curvature();
            let kinds: Vec<AlignmentPiece> = pieces.iter().map(|p| p.0).collect();
            let mut want = vec![AlignmentPiece::Line];
            if c.spiral_in > 0.0 {
                want.push(AlignmentPiece::Spiral);
            }
            want.push(AlignmentPiece::Curve);
            if c.spiral_out > 0.0 {
                want.push(AlignmentPiece::Spiral);
            }
            want.push(AlignmentPiece::Line);
            assert_eq!(kinds, want, "{what}");
            let curve = pieces.iter().find(|p| p.0 == AlignmentPiece::Curve).unwrap();
            assert!((1.0 / curve.1.abs() - c.radius).abs() < CLOSE, "{what}: radius {}", 1.0 / curve.1.abs());
            assert_eq!(curve.1.signum(), c.delta.signum(), "{what}: the arc turns the way the lines do");
            let near = |p: Vector2, q: Vector2, name: &str| assert!(p.distance(&q) < CLOSE, "{what}: {name} {p:?} should be {q:?} ({:.6} apart)", p.distance(&q));
            near(*pieces[0].2.last().unwrap(), ts, "TS");
            near(curve.2[0], sc, "SC");
            near(*curve.2.last().unwrap(), cs, "CS");
            near(pieces[pieces.len() - 1].2[0], st, "ST");
            // The stations of the geometry points: each part its length.
            let points = a.alignment_geometry_points();
            let at = |name: &str| points.iter().find(|p| p.name == name).map(|p| p.distance);
            let line = v[0].distance(&ts);
            let arc = c.radius * sweep;
            let (start_arc, end_arc) = (line + c.spiral_in, line + c.spiral_in + arc);
            let steps: Vec<(&str, f64)> = match (c.spiral_in > 0.0, c.spiral_out > 0.0) {
                (true, true) => vec![("TS", line), ("SC", start_arc), ("CS", end_arc), ("ST", end_arc + c.spiral_out)],
                (true, false) => vec![("TS", line), ("SC", start_arc), ("PT", end_arc)],
                _ => vec![("PC", line), ("CS", end_arc), ("ST", end_arc + c.spiral_out)],
            };
            for (name, d) in steps {
                let got = at(name).unwrap_or_else(|| panic!("{what}: no {name} in {points:?}"));
                assert!((got - d).abs() < along(c.shape), "{what}: {name} at {got} should be {d}");
            }
            let total = end_arc + c.spiral_out + st.distance(&v[2]);
            let end = at("EP").unwrap();
            assert!((end - total).abs() < along(c.shape), "{what}: length {end} should be {total}");
        }
    }
}

/// Civil 3D 2027 writes a free spiral-curve-spiral with a zero length
/// without that length, under constraint 0xA0002 (spiral in only) or
/// 0xA0006 (spiral out only): the writer writes that record, and a
/// two-sided curve keeps constraint 0.
#[test]
fn one_sided_records_are_civil_3ds() {
    use crate::classes::aec::civil::alignment::ONE_SIDED;
    assert_eq!(ONE_SIDED | SCS_SPIRAL_IN_ONLY, 0xA_0002);
    assert_eq!(ONE_SIDED | SCS_SPIRAL_OUT_ONLY, 0xA_0006);
    let mut doc = tests::drawing();
    let v = vertices(0.5, 400.0, 0.0);
    let bloss = |spiral_in, spiral_out| VertexCurve::Transitions { spiral_in, radius: 300.0, spiral_out, shape: SpiralShape::Bloss };
    let h = [bloss(60.0, 0.0), bloss(0.0, 40.0), bloss(60.0, 40.0)].map(|c| add_alignment_with_curves(&mut doc, "S", &v, &[c], None).unwrap());
    let back = round_trip(&doc, "records");
    for (h, (spiral_in, spiral_out)) in h.iter().zip([(60.0, 0.0), (0.0, 40.0), (60.0, 40.0)]) {
        let kinds: Vec<AlignmentElementKind> = civil(&back, *h).alignment_elements().unwrap().into_iter().map(|e| e.kind).collect();
        assert!(kinds.contains(&AlignmentElementKind::FreeSpiralCurveSpiral { spiral_in, radius: 300.0, spiral_out, shape: SpiralShape::Bloss }), "{kinds:?}");
    }
}

/// What cannot be built is refused with its reason.
#[test]
fn what_cannot_be_built_is_refused_with_its_reason() {
    let mut doc = tests::drawing();
    let v = vertices(0.5, 400.0, 0.0);
    let refused = |doc: &mut CadDocument, v: &[Vector2], curves: &[VertexCurve]| add_alignment_with_curves(doc, "X", v, curves, None).unwrap_err().to_string();
    let t = |spiral_in, radius, spiral_out, shape| VertexCurve::Transitions { spiral_in, radius, spiral_out, shape };
    let said = refused(&mut doc, &v, &[t(60.0, 300.0, 40.0, SpiralShape::Other(264))]);
    assert!(said.contains("264") && said.contains("vertex 2"), "{said}");
    let said = refused(&mut doc, &v, &[t(0.0, 300.0, 0.0, SpiralShape::Bloss)]);
    assert!(said.contains("that is an arc"), "{said}");
    let said = refused(&mut doc, &v, &[t(60.0, -5.0, 40.0, SpiralShape::Bloss)]);
    assert!(said.contains("radius"), "{said}");
    let said = refused(&mut doc, &v, &[t(-1.0, 300.0, 40.0, SpiralShape::Bloss)]);
    assert!(said.contains("0 or more"), "{said}");
    // A sine half-wave whose tangent length would shrink with its length.
    let said = refused(&mut doc, &v, &[t(300.0, 60.0, 0.0, SpiralShape::SineHalfWave)]);
    assert!(said.contains("longer than its shape allows"), "{said}");
    // Spirals turning more than the lines (0.5 rad).
    let said = refused(&mut doc, &v, &[t(200.0, 300.0, 200.0, SpiralShape::Clothoid)]);
    assert!(said.contains("turn more than the lines"), "{said}");
    // Two curves needing more of the line between them than it has.
    let w = [v[0], v[1], v[2], Vector2::new(v[2].x + 100.0, v[2].y - 300.0)];
    let said = refused(&mut doc, &w, &[t(60.0, 300.0, 60.0, SpiralShape::Bloss), t(60.0, 300.0, 60.0, SpiralShape::Bloss)]);
    assert!(said.contains("line from vertex 2 to vertex 3"), "{said}");
    // A curve needing more of the first line than it has.
    let short = [Vector2::new(v[1].x - 50.0, v[1].y - 5.0), v[1], v[2]];
    let said = refused(&mut doc, &short, &[t(60.0, 300.0, 60.0, SpiralShape::Bloss)]);
    assert!(said.contains("line from vertex 1 to vertex 2"), "{said}");
}

/// Rewriting an alignment from new vertices keeps its spirals' shape and
/// a spiral on one side only.
#[test]
fn a_rewrite_keeps_the_shape() {
    let mut doc = tests::drawing();
    let v = vertices(0.5, 400.0, 0.0);
    let curve = VertexCurve::Transitions { spiral_in: 60.0, radius: 300.0, spiral_out: 0.0, shape: SpiralShape::Biquadratic };
    let h = add_alignment_with_curves(&mut doc, "R", &v, &[curve], None).unwrap();
    let moved = [v[0], Vector2::new(v[1].x + 20.0, v[1].y), v[2]];
    let changed = VertexCurve::Transitions { spiral_in: 50.0, radius: 350.0, spiral_out: 0.0, shape: SpiralShape::Biquadratic };
    set_alignment_elements(&mut doc, h, &moved, &[changed]).unwrap();
    let back = round_trip(&doc, "rewrite");
    let kinds: Vec<AlignmentElementKind> = civil(&back, h).alignment_elements().unwrap().into_iter().map(|e| e.kind).collect();
    assert!(kinds.contains(&AlignmentElementKind::FreeSpiralCurveSpiral { spiral_in: 50.0, radius: 350.0, spiral_out: 0.0, shape: SpiralShape::Biquadratic }), "{kinds:?}");
    let ([_, sc, _, _], _) = law_points(moved[0], moved[1], moved[2], 50.0, 350.0, 0.0, SpiralShape::Biquadratic);
    let pieces = civil(&back, h).alignment_pieces_with_curvature();
    assert!(pieces[2].2[0].distance(&sc) < CLOSE);
}
