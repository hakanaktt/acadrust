//! AutoCAD computes a spline with fit points in a DXF anew, always with chord knots: one with square-root or uniform
//! knots (group 70: 64, 128) came out with another shape. Its own DXF of such a spline has the control points and no
//! fit points (`70 1096`, `74 0`).

use acadrust::entities::{EntityType, Spline};
use acadrust::types::{DxfVersion, Vector3};
use acadrust::{CadDocument, DwgReader, DwgWriter, DxfWriter};
use std::io::Cursor;

fn pairs(bytes: &[u8]) -> Vec<(String, String)> {
    let text = String::from_utf8_lossy(bytes);
    let lines: Vec<&str> = text.lines().map(str::trim).collect();
    lines
        .as_chunks::<2>().0.iter()
        .map(|c| (c[0].to_string(), c[1].to_string()))
        .collect()
}

/// The groups of the first record of this kind.
fn record(bytes: &[u8], kind: &str) -> Vec<(String, String)> {
    let all = pairs(bytes);
    let start = all
        .iter()
        .position(|p| p.0 == "0" && p.1 == kind)
        .expect("the record is written");
    let rest = &all[start + 1..];
    let end = rest.iter().position(|p| p.0 == "0").unwrap_or(rest.len());
    rest[..end].to_vec()
}
fn values(record: &[(String, String)], code: &str) -> Vec<f64> {
    record
        .iter()
        .filter(|p| p.0 == code)
        .map(|p| p.1.parse().expect("a number"))
        .collect()
}

const CHORD: i32 = 0;
const ROOT: i32 = 1;
const UNIFORM: i32 = 2;

/// The spline of AutoCAD's drawing: its knots there, with square-root parameters, are 0, 5.318, 7.833, 13.906, ...
fn through_points(parameterization: i32) -> CadDocument {
    let points = [
        (949.0, -578.0),
        (953.0, -550.0),
        (959.0, -548.0),
        (983.0, -576.0),
        (987.0, -574.0),
        (997.0, -548.0),
    ];
    let mut spline = Spline::from_fit_points(points.map(|(x, y)| Vector3::new(x, y, 0.0)).to_vec());
    spline.knot_parameterization = parameterization;
    spline.dwg_flags1 = 9;
    let mut doc = CadDocument::with_version(DxfVersion::AC1032);
    doc.add_entity(EntityType::Spline(Box::new(spline))).unwrap();
    doc
}

fn spline_of(doc: &CadDocument) -> Vec<(String, String)> {
    record(&DxfWriter::new(doc).write_to_vec().unwrap(), "SPLINE")
}

fn check_control_points_only(spline: &[(String, String)]) {
    assert_eq!(values(spline, "74"), [0.0], "the count of fit points");
    let fit = values(spline, "11");
    assert!(fit.is_empty(), "fit points {fit:?}");
    assert_eq!(values(spline, "73"), [8.0]);
    assert_eq!(values(spline, "10").len(), 8);
}

#[test]
fn square_root_knots_are_written_with_control_points_only() {
    let spline = spline_of(&through_points(ROOT));
    check_control_points_only(&spline);
    let knots = values(&spline, "40");
    for (knot, autocad) in knots[4..8].iter().zip([
        5.318295896944988,
        7.833162756310859,
        13.90590330973248,
        16.0206458366136,
    ]) {
        assert!((knot - autocad).abs() < 1e-9, "{knot} is not {autocad}");
    }
}

#[test]
fn uniform_knots_too() {
    check_control_points_only(&spline_of(&through_points(UNIFORM)));
}

#[test]
fn also_when_the_spline_came_from_a_dwg() {
    let dwg = DwgWriter::write_to_vec(&through_points(ROOT)).unwrap();
    let dwg = DwgReader::from_stream(Cursor::new(dwg)).read().unwrap();
    check_control_points_only(&spline_of(&dwg));
}

#[test]
fn chord_knots_keep_the_fit_points() {
    let spline = spline_of(&through_points(CHORD));
    assert_eq!(values(&spline, "74"), [6.0]);
    assert_eq!(values(&spline, "11").len(), 6);
}
