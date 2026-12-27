//! AutoCAD 2025 refuses a whole DXF whose DIMENSION has group 52, the oblique angle of its extension lines
//! ("Unexpected DXF group code: 52"), wherever the group stands; its own DXF of an oblique dimension has none, in
//! any version from R2000 to R2018. The dimension's block shows the lines as they are.

use acadrust::entities::{Dimension, DimensionAligned, DimensionLinear, EntityType};
use acadrust::types::{DxfVersion, Vector3};
use acadrust::{CadDocument, DwgReader, DwgWriter, DxfWriter, Handle};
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

fn oblique(version: DxfVersion, aligned: bool) -> (CadDocument, Handle) {
    let (a, b) = (Vector3::ZERO, Vector3::new(34.0, 0.0, 0.0));
    let angle = 60f64.to_radians();
    let dimension = if aligned {
        let mut d = DimensionAligned::new(a, b);
        d.ext_line_rotation = angle;
        Dimension::Aligned(d)
    } else {
        let mut d = DimensionLinear::new(a, b);
        d.ext_line_rotation = angle;
        Dimension::Linear(d)
    };
    let mut doc = CadDocument::with_version(version);
    let handle = doc
        .add_entity(EntityType::Dimension(Box::new(dimension)))
        .unwrap();
    (doc, handle)
}

#[test]
fn the_oblique_angle_is_not_written_to_a_dxf() {
    for version in [DxfVersion::AC1015, DxfVersion::AC1021, DxfVersion::AC1032] {
        for aligned in [false, true] {
            let (doc, _) = oblique(version, aligned);
            let bytes = DxfWriter::new(&doc).write_to_vec().unwrap();
            let angles = values(&record(&bytes, "DIMENSION"), "52");
            assert!(
                angles.is_empty(),
                "{version:?}, aligned {aligned}: group 52 {angles:?}"
            );
        }
    }
}

#[test]
fn a_dwg_keeps_it() {
    let (doc, handle) = oblique(DxfVersion::AC1032, false);
    let dwg = DwgWriter::write_to_vec(&doc).unwrap();
    let back = DwgReader::from_stream(Cursor::new(dwg)).read().unwrap();
    match back.get_entity(handle) {
        Some(EntityType::Dimension(d)) => match &**d {
            Dimension::Linear(l) => {
                assert!((l.ext_line_rotation - 60f64.to_radians()).abs() < 1e-9)
            }
            other => panic!("read {other:?}"),
        },
        other => panic!("DIMENSION lost, read {other:?}"),
    }
}
