//! Issue #1658: `Spline::interpolate_fit_cubic()` should close smoothly with
//! periodic C1 and C2 continuity across the seam when `flags.closed` is true
//! and no explicit endpoint tangents are set.

use std::io::Cursor;

use acadrust::entities::{EntityType, Spline};
use acadrust::types::{DxfVersion, Vector3};
use acadrust::{CadDocument, DxfReader, DxfWriter};

fn roundtrip_dxf(spline: Spline) -> Spline {
    let mut doc = CadDocument::with_version(DxfVersion::AC1032);
    doc.add_entity(EntityType::Spline(Box::new(spline))).unwrap();
    let dxf_bytes = DxfWriter::new(&doc).write_to_vec().expect("write DXF");
    let read = DxfReader::from_reader(Cursor::new(dxf_bytes))
        .expect("open DXF")
        .read()
        .expect("read DXF");
    let spline = read
        .entities()
        .find_map(|entity| match entity {
            EntityType::Spline(s) => Some(s.as_ref().clone()),
            _ => None,
        })
        .expect("SPLINE missing after DXF roundtrip");
    spline
}

fn eval_clamped_cubic(points: &[Vector3], knots: &[f64], u: f64) -> Vector3 {
    let n = points.len() - 1;
    let p = 3usize;
    let mut k = p;
    for i in p..=n {
        if knots[i] <= u && u < knots[i + 1] {
            k = i;
            break;
        }
    }
    if u >= knots[n + 1] {
        k = n;
    }
    let mut d: Vec<Vector3> = (0..=p).map(|j| points[j + k - p]).collect();
    for r in 1..=p {
        for j in (r..=p).rev() {
            let denom = knots[j + 1 + k - r] - knots[j + k - p];
            let alpha = if denom != 0.0 {
                (u - knots[j + k - p]) / denom
            } else {
                0.0
            };
            d[j] = d[j - 1] * (1.0 - alpha) + d[j] * alpha;
        }
    }
    d[p]
}

fn seam_derivatives(points: &[Vector3], knots: &[f64]) -> (Vector3, Vector3, Vector3, Vector3) {
    let m = points.len();
    let ds0 = knots[4] - knots[0];
    let ds1 = knots[5] - knots[0];
    let d1_start = (points[1] - points[0]) * (3.0 / ds0);
    let d2_start = ((points[2] - points[1]) * (1.0 / ds1) - (points[1] - points[0]) * (1.0 / ds0))
        * (6.0 / ds0);

    let de0 = knots[m] - knots[m - 1];
    let de1 = knots[m] - knots[m - 2];
    let d1_end = (points[m - 1] - points[m - 2]) * (3.0 / de0);
    let d2_end = ((points[m - 1] - points[m - 2]) * (1.0 / de0)
        - (points[m - 2] - points[m - 3]) * (1.0 / de1))
        * (6.0 / de0);

    (d1_start, d1_end, d2_start, d2_end)
}

#[test]
fn closed_square_fit_spline_dxf_is_c2_smooth_across_seam() {
    let fit = vec![
        Vector3::new(0.0, 0.0, 0.0),
        Vector3::new(10.0, 0.0, 0.0),
        Vector3::new(10.0, 10.0, 0.0),
        Vector3::new(0.0, 10.0, 0.0),
        Vector3::new(0.0, 0.0, 0.0),
    ];
    let mut spline = Spline::from_fit_points(fit.clone());
    spline.flags.closed = true;
    spline.knot_parameterization = 0;

    let read = roundtrip_dxf(spline);
    assert_eq!(read.control_points.len(), 7);
    assert_eq!(read.knots.len(), 11);

    for (k, expected) in fit.iter().enumerate() {
        let u = (k as f64) * 10.0;
        let actual = eval_clamped_cubic(&read.control_points, &read.knots, u);
        assert!(
            (actual - *expected).length() < 1e-8,
            "fit point {k} mismatch: got {actual:?}, expected {expected:?}"
        );
    }

    let (d1_s, d1_e, d2_s, d2_e) = seam_derivatives(&read.control_points, &read.knots);
    assert!(
        (d1_s - d1_e).length() < 1e-8,
        "C1 seam mismatch: start={d1_s:?}, end={d1_e:?}"
    );
    assert!(
        (d1_s - Vector3::new(0.75, -0.75, 0.0)).length() < 1e-8,
        "unexpected square seam tangent: {d1_s:?}"
    );
    assert!(
        (d2_s - d2_e).length() < 1e-8,
        "C2 seam mismatch: start={d2_s:?}, end={d2_e:?}"
    );
}

#[test]
fn closed_fit_spline_without_repeated_endpoint_closes_smoothly() {
    let fit = vec![
        Vector3::new(0.0, 0.0, 0.0),
        Vector3::new(10.0, 0.0, 0.0),
        Vector3::new(12.0, 8.0, 0.0),
        Vector3::new(-1.0, 9.0, 0.0),
    ];
    for parameterization in [0, 1, 2] {
        let mut spline = Spline::from_fit_points(fit.clone());
        spline.flags.closed = true;
        spline.knot_parameterization = parameterization;

        let read = roundtrip_dxf(spline);
        assert_eq!(
            read.control_points.len(),
            7,
            "parameterization {parameterization}"
        );
        assert_eq!(read.knots.len(), 11, "parameterization {parameterization}");
        assert!(
            (read.control_points[0] - fit[0]).length() < 1e-8,
            "start mismatch for parameterization {parameterization}"
        );
        assert!(
            (read.control_points[6] - fit[0]).length() < 1e-8,
            "end does not close to q[0] for parameterization {parameterization}"
        );
        let (d1_s, d1_e, d2_s, d2_e) = seam_derivatives(&read.control_points, &read.knots);
        assert!(
            (d1_s - d1_e).length() < 1e-8,
            "C1 seam mismatch for parameterization {parameterization}: {d1_s:?} vs {d1_e:?}"
        );
        assert!(
            (d2_s - d2_e).length() < 1e-8,
            "C2 seam mismatch for parameterization {parameterization}: {d2_s:?} vs {d2_e:?}"
        );
    }
}

#[test]
fn closed_fit_spline_with_explicit_tangents_keeps_clamped_tangents() {
    let mut spline = Spline::from_fit_points(vec![
        Vector3::new(0.0, 0.0, 0.0),
        Vector3::new(10.0, 0.0, 0.0),
        Vector3::new(10.0, 10.0, 0.0),
        Vector3::new(0.0, 10.0, 0.0),
        Vector3::new(0.0, 0.0, 0.0),
    ]);
    spline.flags.closed = true;
    spline.begin_tangent = Vector3::new(1.0, 0.0, 0.0);
    spline.end_tangent = Vector3::new(0.0, -1.0, 0.0);

    let read = roundtrip_dxf(spline);
    let (d1_s, d1_e, _, _) = seam_derivatives(&read.control_points, &read.knots);
    assert!(
        (d1_s.normalize() - Vector3::new(1.0, 0.0, 0.0)).length() < 1e-8,
        "expected clamped begin tangent, got {d1_s:?}"
    );
    assert!(
        (d1_e.normalize() - Vector3::new(0.0, -1.0, 0.0)).length() < 1e-8,
        "expected clamped end tangent, got {d1_e:?}"
    );
}
