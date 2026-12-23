//! Spline entity (NURBS curve)

use super::{Entity, EntityCommon};
use crate::types::{BoundingBox3D, Vector3};

/// Spline flags
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct SplineFlags {
    /// Is the spline closed?
    pub closed: bool,
    /// Is the spline periodic?
    pub periodic: bool,
    /// Is the spline rational?
    pub rational: bool,
    /// Is the spline planar?
    pub planar: bool,
    /// Is the spline linear?
    pub linear: bool,
}

pub(crate) struct ClampedSpline {
    pub points: Vec<Vector3>,
    pub knots: Vec<f64>,
    pub weights: Vec<f64>,
}

impl SplineFlags {
    /// Create default spline flags
    pub fn new() -> Self {
        SplineFlags {
            closed: false,
            periodic: false,
            rational: false,
            planar: false,
            linear: false,
        }
    }
}

impl Default for SplineFlags {
    fn default() -> Self {
        Self::new()
    }
}

/// A spline entity (NURBS curve)
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Spline {
    /// Common entity data
    pub common: EntityCommon,
    /// Degree of the spline (typically 3 for cubic)
    pub degree: i32,
    /// Spline flags
    pub flags: SplineFlags,
    /// Knot values
    pub knots: Vec<f64>,
    /// Control points
    pub control_points: Vec<Vector3>,
    /// Weights (for rational splines)
    pub weights: Vec<f64>,
    /// Fit points (if available)
    pub fit_points: Vec<Vector3>,
    /// Normal vector
    pub normal: Vector3,
    /// Knot tolerance (DXF 42).
    pub knot_tolerance: f64,
    /// Control-point tolerance (DXF 43).
    pub control_tolerance: f64,
    /// Fit tolerance (DXF 44).
    pub fit_tolerance: f64,
    /// Start tangent vector (DXF 12/22/32); zero when unset.
    pub begin_tangent: Vector3,
    /// End tangent vector (DXF 13/23/33); zero when unset.
    pub end_tangent: Vector3,
    /// Knot parameterization method: 0=Chord, 1=SquareRoot, 2=Uniform,
    /// 15=Custom. Read from R2013+ DWG and DXF group 70; zero when the
    /// source format does not specify it.
    pub knot_parameterization: i32,
    /// Show the control-vertex frame (R2013+ DWG flag / DXF group 70 bit 512).
    pub cv_frame_visible: bool,
    /// Complete R2013+ spline flag word, including flags not otherwise
    /// represented by this API.
    pub dwg_flags1: i32,
    /// DWG storage scenario: 1 = control points, 2 = fit points. `None` for
    /// splines not read from DWG. Fit-point records do not state `periodic`;
    /// before R2013 they do not state `closed` either, so the corresponding
    /// `flags` values are defaults rather than values read from the file.
    /// Missing provenance in field-named Serde input defaults to `None`.
    #[cfg_attr(feature = "serde", serde(default))]
    pub dwg_scenario: Option<i32>,
    /// Complete DXF spline flag word. Geometry, knot parameterization, frame
    /// visibility and creation-method bits are refreshed from typed fields
    /// when written; unrelated bits are retained.
    #[cfg_attr(feature = "serde", serde(default))]
    pub dxf_flags: i16,
}

impl Spline {
    /// Create a new spline
    pub fn new() -> Self {
        Spline {
            common: EntityCommon::new(),
            degree: 3,
            flags: SplineFlags::new(),
            knots: Vec::new(),
            control_points: Vec::new(),
            weights: Vec::new(),
            fit_points: Vec::new(),
            normal: Vector3::UNIT_Z,
            knot_tolerance: 0.0,
            control_tolerance: 0.0,
            fit_tolerance: 0.0,
            begin_tangent: Vector3::ZERO,
            end_tangent: Vector3::ZERO,
            knot_parameterization: 0,
            cv_frame_visible: false,
            dwg_flags1: 0,
            dwg_scenario: None,
            dxf_flags: 0,
        }
    }

    /// Create a spline from control points
    pub fn from_control_points(degree: i32, control_points: Vec<Vector3>) -> Self {
        let (degree, knots) = Self::clamped_knots_with_degree(degree, control_points.len());
        Spline {
            degree,
            control_points,
            knots,
            ..Self::new()
        }
    }

    /// Create a spline from fit points
    pub fn from_fit_points(fit_points: Vec<Vector3>) -> Self {
        Spline {
            fit_points,
            ..Self::new()
        }
    }

    /// Generate a clamped uniform knot vector for the given degree and
    /// number of control points.
    ///
    /// The result has `n + p + 1` elements: `p+1` zeros, evenly-spaced
    /// internal knots, and `p+1` ones, where `p` is the effective degree
    /// (see [`Spline::clamped_knots_with_degree`]). Degrees larger than the
    /// control-point count allows are clamped instead of overflowing.
    pub fn generate_clamped_knots(degree: usize, num_control_points: usize) -> Vec<f64> {
        let degree = i32::try_from(degree).unwrap_or(i32::MAX);
        Self::clamped_knots_with_degree(degree, num_control_points).1
    }

    /// Generate a clamped uniform knot vector together with the degree it
    /// was generated for.
    ///
    /// A curve with `n` control points can have degree at most `n - 1`, so
    /// the effective degree is `degree` clamped to `1..=n-1`. Writers must
    /// store the returned degree alongside the returned knots so the record
    /// stays consistent (`knots.len() == n + degree + 1`).
    ///
    /// With fewer than two control points no valid clamped knot vector
    /// exists (degree 0 is not a valid spline degree); the input degree is
    /// returned unchanged with an empty knot vector.
    pub fn clamped_knots_with_degree(degree: i32, num_control_points: usize) -> (i32, Vec<f64>) {
        let n = num_control_points;
        if n < 2 {
            return (degree, Vec::new());
        }
        let max_degree = (n - 1).min(i32::MAX as usize);
        let p = usize::try_from(degree).unwrap_or(0).clamp(1, max_degree);
        let internal = n - p - 1;
        let mut kv = Vec::with_capacity(n + p + 1);
        kv.extend(std::iter::repeat(0.0).take(p + 1));
        for i in 1..=internal {
            kv.push(i as f64 / (internal + 1) as f64);
        }
        kv.extend(std::iter::repeat(1.0).take(p + 1));
        (p as i32, kv)
    }

    /// Whether all control points or fit points of this spline lie in a plane.
    pub fn is_planar(&self) -> bool {
        let points = if !self.control_points.is_empty() {
            &self.control_points
        } else if !self.fit_points.is_empty() {
            &self.fit_points
        } else {
            return false;
        };

        if points.len() <= 3 {
            return true;
        }

        let p0 = points[0];
        // Fast path for 2D XY splines
        if points.iter().all(|p| (p.z - p0.z).abs() < 1e-4) {
            return true;
        }

        // If normal vector is defined and unit length, check against it
        let normal = self.normal;
        if normal != Vector3::ZERO && (normal.length_squared() - 1.0).abs() < 1e-4 {
            return points.iter().all(|p| ((*p - p0).dot(&normal)).abs() < 1e-4);
        }

        // Otherwise find a plane normal from the first 3 non-collinear points
        let mut p1_opt = None;
        for p in &points[1..] {
            if (*p - p0).length_squared() > 1e-8 {
                p1_opt = Some(*p);
                break;
            }
        }
        let Some(p1) = p1_opt else {
            return true;
        };
        let v1 = p1 - p0;

        let mut normal_opt = None;
        for p in &points[1..] {
            let v2 = *p - p0;
            let n = v1.cross(&v2);
            if n.length_squared() > 1e-8 {
                normal_opt = Some(n.normalize());
                break;
            }
        }
        let Some(plane_normal) = normal_opt else {
            return true;
        };

        points
            .iter()
            .all(|p| ((*p - p0).dot(&plane_normal)).abs() < 1e-4)
    }

    /// Convert a periodic cubic B-spline with DWG periodic knot vector (knots.len() == control_points.len() + 1)
    /// to a clamped B-spline where `knots.len() == control_points.len() + degree + 1`.
    ///
    /// This produces the exact clamped NURBS representation that AutoCAD writes to DXF,
    /// ensuring downstream DXF readers can evaluate the curve geometry.
    pub fn periodic_to_clamped_cubic(&self) -> Option<(Vec<Vector3>, Vec<f64>)> {
        self.clamp_periodic_cubic()
            .map(|clamped| (clamped.points, clamped.knots))
    }

    pub(crate) fn clamp_periodic_cubic(&self) -> Option<ClampedSpline> {
        if !self.flags.periodic || self.degree != 3 {
            return None;
        }
        let n = self.control_points.len();
        if n < 3 || self.knots.len() != n + 1 {
            return None;
        }

        let p = &self.control_points;
        let k = (n - 2) % n;
        let k_prev = (k + n - 1) % n;
        let k_next = (k + 1) % n;

        let weighted = self.flags.rational;
        let weight = |i: usize| self.weights.get(i).copied().unwrap_or(1.);
        let combine = |terms: &[(usize, f64)]| {
            let common = weight(terms[0].0);
            if !weighted || terms.iter().all(|&(i, _)| weight(i) == common) {
                let point = terms
                    .iter()
                    .fold(Vector3::ZERO, |point, &(i, factor)| point + p[i] * factor);
                return (point, common);
            }
            let scale = terms.iter().map(|&(i, _)| weight(i)).fold(0., f64::max);
            let (sum, point) =
                terms
                    .iter()
                    .fold((0., Vector3::ZERO), |(sum, point), &(i, factor)| {
                        let contribution = factor * (weight(i) / scale);
                        (sum + contribution, point + p[i] * contribution)
                    });
            (point * (1. / sum), sum * scale)
        };
        let first = combine(&[(k_prev, 1. / 6.), (k, 2. / 3.), (k_next, 1. / 6.)]);
        let second = combine(&[(k, 2. / 3.), (k_next, 1. / 3.)]);
        let penultimate = combine(&[(k_prev, 1. / 3.), (k, 2. / 3.)]);

        let mut controls = Vec::with_capacity(n + 3);
        controls.push(first);
        controls.push(second);
        for i in 0..(n - 1) {
            let idx = (k_next + i) % n;
            controls.push((p[idx], weight(idx)));
        }
        controls.push(penultimate);
        controls.push(first);

        let u0 = self.knots[0];
        let un = self.knots[n];
        let mut clamped_knots = Vec::with_capacity(n + 7);
        clamped_knots.extend([u0, u0, u0, u0]);
        clamped_knots.extend_from_slice(&self.knots[1..n]);
        clamped_knots.extend([un, un, un, un]);

        let (points, weights) = controls.into_iter().unzip();
        Some(ClampedSpline {
            points,
            knots: clamped_knots,
            weights: if weighted { weights } else { Vec::new() },
        })
    }

    /// The clamped cubic NURBS through the fit points of a fit-point spline:
    /// knots at the fit parameters (chord, square-root chord or uniform, by
    /// `knot_parameterization`), four times at each end. When `flags.closed` is
    /// set and both endpoint tangents are unset, closes the loop (repeating the
    /// first fit point if absent) and imposes periodic C1/C2 seam continuity;
    /// otherwise uses the start/end tangents when set, else a zero second
    /// derivative at that end. `None` when there is nothing to interpolate or
    /// two consecutive fit points coincide.
    pub(crate) fn interpolate_fit_cubic(&self) -> Option<ClampedSpline> {
        let q = &self.fit_points;
        if self.degree != 3 || q.len() < 2 || !self.control_points.is_empty() {
            return None;
        }
        let periodic = self.flags.closed
            && self.begin_tangent == Vector3::ZERO
            && self.end_tangent == Vector3::ZERO;
        let closed_buf;
        let q: &[Vector3] =
            if periodic && q.len() >= 3 && (q[q.len() - 1] - q[0]).length() >= 1e-12 {
                let mut closed = Vec::with_capacity(q.len() + 1);
                closed.extend_from_slice(q);
                closed.push(q[0]);
                closed_buf = closed;
                &closed_buf
            } else {
                q
            };
        let n = q.len() - 1;
        let mut params = vec![0.0];
        let mut chord = 0.0;
        for w in q.windows(2) {
            let d = (w[1] - w[0]).length();
            if d < 1e-12 {
                return None;
            }
            chord += d;
            let step = match self.knot_parameterization {
                1 => d.sqrt(),
                2 => 1.0,
                _ => d,
            };
            params.push(params.last().unwrap() + step);
        }
        let (u0, un) = (params[0], params[n]);
        let mut knots = vec![u0; 4];
        knots.extend_from_slice(&params[1..n]);
        knots.extend([un; 4]);
        let m = n + 3;
        // ponytail: dense Gaussian elimination, O(n^3); a banded solver if fit
        // splines with thousands of points show up.
        let row = |u: f64, d: usize| (0..m).map(|i| basis(&knots, i, 3, u, d)).collect::<Vec<_>>();
        let unit = |i: usize| (0..m).map(|j| if j == i { 1.0 } else { 0.0 }).collect::<Vec<_>>();
        let speed = chord / (un - u0);
        let end = |u: f64, tangent: Vector3| {
            if tangent == Vector3::ZERO {
                (row(u, 2), Vector3::ZERO)
            } else {
                (row(u, 1), tangent.normalize() * speed)
            }
        };
        let mut rows = Vec::with_capacity(m);
        rows.push((unit(0), q[0]));
        if periodic && n >= 2 {
            let diff = |d: usize| {
                row(u0, d)
                    .into_iter()
                    .zip(row(un, d))
                    .map(|(a, b)| a - b)
                    .collect()
            };
            rows.push((diff(1), Vector3::ZERO));
            rows.extend((1..n).map(|k| (row(params[k], 0), q[k])));
            rows.push((diff(2), Vector3::ZERO));
        } else {
            rows.push(end(u0, self.begin_tangent));
            rows.extend((1..n).map(|k| (row(params[k], 0), q[k])));
            rows.push(end(un, self.end_tangent));
        }
        rows.push((unit(m - 1), q[n]));
        let points = solve(rows)?;
        Some(ClampedSpline {
            points,
            knots,
            weights: Vec::new(),
        })
    }

    /// Get the number of control points
    pub fn control_point_count(&self) -> usize {
        self.control_points.len()
    }

    /// Get the number of knots
    pub fn knot_count(&self) -> usize {
        self.knots.len()
    }

    /// Add a control point
    pub fn add_control_point(&mut self, point: Vector3) {
        self.control_points.push(point);
    }

    /// Add a knot value
    pub fn add_knot(&mut self, knot: f64) {
        self.knots.push(knot);
    }
}

impl Default for Spline {
    fn default() -> Self {
        Self::new()
    }
}

impl Entity for Spline {
    fn common(&self) -> &EntityCommon {
        &self.common
    }

    fn common_mut(&mut self) -> &mut EntityCommon {
        &mut self.common
    }

    fn bounding_box(&self) -> BoundingBox3D {
        if self.control_points.is_empty() {
            if self.fit_points.is_empty() {
                return BoundingBox3D::from_point(Vector3::ZERO);
            }
            return BoundingBox3D::from_points(&self.fit_points).unwrap();
        }
        BoundingBox3D::from_points(&self.control_points).unwrap()
    }

    fn translate(&mut self, offset: Vector3) {
        super::translate::translate_spline(self, offset);
    }

    fn entity_type(&self) -> &'static str {
        "SPLINE"
    }

    fn apply_transform(&mut self, transform: &crate::types::Transform) {
        super::transform::transform_spline(self, transform);
    }

    fn apply_mirror(&mut self, transform: &crate::types::Transform) {
        super::mirror::mirror_spline(self, transform);
    }
}

/// The `d`-th derivative of B-spline basis function `i` of degree `p` at `u`.
/// The last non-empty knot span is closed, so `u` may be the end parameter.
fn basis(knots: &[f64], i: usize, p: usize, u: f64, d: usize) -> f64 {
    let ratio = |num: f64, den: f64| if den == 0.0 { 0.0 } else { num / den };
    if p == 0 {
        let (a, b) = (knots[i], knots[i + 1]);
        let last = *knots.last().unwrap();
        return if (a <= u && u < b) || (u == last && a < b && b == last) {
            1.0
        } else {
            0.0
        };
    }
    let (left, right) = (knots[i + p] - knots[i], knots[i + p + 1] - knots[i + 1]);
    if d == 0 {
        ratio(u - knots[i], left) * basis(knots, i, p - 1, u, 0)
            + ratio(knots[i + p + 1] - u, right) * basis(knots, i + 1, p - 1, u, 0)
    } else {
        p as f64
            * (ratio(basis(knots, i, p - 1, u, d - 1), left)
                - ratio(basis(knots, i + 1, p - 1, u, d - 1), right))
    }
}

/// Solve `rows` (coefficients, right-hand side) by Gaussian elimination with
/// partial pivoting; `None` when singular.
fn solve(mut rows: Vec<(Vec<f64>, Vector3)>) -> Option<Vec<Vector3>> {
    let m = rows.len();
    for c in 0..m {
        let pivot = (c..m).max_by(|&a, &b| rows[a].0[c].abs().total_cmp(&rows[b].0[c].abs()))?;
        if rows[pivot].0[c].abs() < 1e-14 {
            return None;
        }
        rows.swap(c, pivot);
        let (head, tail) = rows.split_at_mut(c + 1);
        let (pr, pv) = (&head[c].0, head[c].1);
        for (r, v) in tail.iter_mut() {
            let f = r[c] / pr[c];
            if f != 0.0 {
                for j in c..m {
                    r[j] -= f * pr[j];
                }
                *v = *v - pv * f;
            }
        }
    }
    let mut x = vec![Vector3::ZERO; m];
    for c in (0..m).rev() {
        let (r, v) = &rows[c];
        let mut acc = *v;
        for j in c + 1..m {
            acc = acc - x[j] * r[j];
        }
        x[c] = acc * (1.0 / r[c]);
    }
    Some(x)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn assert_clamped(p: i32, n: usize, knots: &[f64]) {
        let p = p as usize;
        assert_eq!(knots.len(), n + p + 1);
        assert!(knots[..=p].iter().all(|&k| k == 0.0));
        assert!(knots[knots.len() - p - 1..].iter().all(|&k| k == 1.0));
        assert!(knots.windows(2).all(|w| w[0] <= w[1]));
    }

    #[test]
    fn clamped_knots_regular_case() {
        let (p, knots) = Spline::clamped_knots_with_degree(3, 6);
        assert_eq!(p, 3);
        assert_clamped(p, 6, &knots);
        assert_eq!(knots, Spline::generate_clamped_knots(3, 6));
    }

    #[test]
    fn clamped_knots_clamp_degree_to_point_count() {
        for n in 2..=4 {
            let (p, knots) = Spline::clamped_knots_with_degree(3, n);
            assert_eq!(p as usize, n.min(4) - 1);
            assert_clamped(p, n, &knots);
        }
        let (p, knots) = Spline::clamped_knots_with_degree(i32::MAX, 3);
        assert_eq!(p, 2);
        assert_clamped(p, 3, &knots);
        assert_eq!(Spline::generate_clamped_knots(usize::MAX, 2).len(), 4);
    }

    #[test]
    fn clamped_knots_non_positive_degree_becomes_linear() {
        for degree in [0, -1, i32::MIN] {
            let (p, knots) = Spline::clamped_knots_with_degree(degree, 3);
            assert_eq!(p, 1);
            assert_clamped(p, 3, &knots);
        }
    }

    #[test]
    fn clamped_knots_single_or_no_point_is_empty() {
        assert_eq!(Spline::clamped_knots_with_degree(3, 1), (3, Vec::new()));
        assert_eq!(Spline::clamped_knots_with_degree(3, 0), (3, Vec::new()));
        assert!(Spline::generate_clamped_knots(3, 1).is_empty());
    }

    #[test]
    fn from_control_points_stores_effective_degree() {
        let spline =
            Spline::from_control_points(3, vec![Vector3::ZERO, Vector3::new(1.0, 0.0, 0.0)]);
        assert_eq!(spline.degree, 1);
        assert_eq!(spline.knots, vec![0.0, 0.0, 1.0, 1.0]);
    }
}
