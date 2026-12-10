//! AutoCAD's DXF of a jogged (large radial) dimension: group 13 is the
//! override centre, group 14 the jog point.

use acadrust::entities::{Dimension, DimensionLargeRadial, EntityType};
use acadrust::types::{DxfVersion, Vector3};
use acadrust::{CadDocument, DxfReader, DxfWriter};
use std::io::Cursor;

fn jogged() -> DimensionLargeRadial {
    let mut jogged = DimensionLargeRadial::default();
    jogged.override_center = Vector3::new(1.0, 2.0, 0.0);
    jogged.jog_point = Vector3::new(3.0, 4.0, 0.0);
    jogged.chord_point = Vector3::new(10.0, 0.0, 0.0);
    jogged
}

fn text_of(bytes: &[u8]) -> Vec<String> {
    String::from_utf8_lossy(bytes)
        .lines()
        .map(|l| l.trim().to_string())
        .collect()
}

fn marker(lines: &[String]) -> usize {
    (0..lines.len() - 1)
        .step_by(2)
        .find(|&i| lines[i] == "100" && lines[i + 1] == "AcDbRadialDimensionLarge")
        .expect("AcDbRadialDimensionLarge marker")
}

#[test]
fn writer_puts_override_centre_in_13_and_jog_point_in_14() {
    let mut doc = CadDocument::with_version(DxfVersion::AC1032);
    doc.add_entity(EntityType::Dimension(Box::new(Dimension::LargeRadial(
        jogged(),
    ))))
    .unwrap();
    let lines = text_of(&DxfWriter::new(&doc).write_to_vec().unwrap());
    let at = marker(&lines);
    let value = |code: &str| -> f64 {
        let i = (at..lines.len() - 1)
            .step_by(2)
            .find(|&i| lines[i] == code)
            .unwrap();
        lines[i + 1].parse().unwrap()
    };
    assert_eq!(
        (value("13"), value("23")),
        (1.0, 2.0),
        "13 is the override centre"
    );
    assert_eq!(
        (value("14"), value("24")),
        (3.0, 4.0),
        "14 is the jog point"
    );
}

#[test]
fn reader_takes_13_as_override_centre_and_14_as_jog_point() {
    let mut doc = CadDocument::with_version(DxfVersion::AC1032);
    let handle = doc
        .add_entity(EntityType::Dimension(Box::new(Dimension::LargeRadial(
            jogged(),
        ))))
        .unwrap();
    let mut lines = text_of(&DxfWriter::new(&doc).write_to_vec().unwrap());
    // AutoCAD's own values: 13 = (1, 2, 0), 14 = (3, 4, 0)
    let at = marker(&lines);
    for (code, value) in [
        ("13", "1"),
        ("23", "2"),
        ("33", "0"),
        ("14", "3"),
        ("24", "4"),
        ("34", "0"),
    ] {
        let i = (at..lines.len() - 1)
            .step_by(2)
            .find(|&i| lines[i] == code)
            .unwrap();
        lines[i + 1] = value.to_string();
    }
    let bytes = format!("{}\r\n", lines.join("\r\n")).into_bytes();
    let back = DxfReader::from_reader(Cursor::new(bytes))
        .unwrap()
        .read()
        .unwrap();
    match back.get_entity(handle) {
        Some(EntityType::Dimension(d)) => match d.as_ref() {
            Dimension::LargeRadial(l) => {
                assert_eq!(l.override_center, Vector3::new(1.0, 2.0, 0.0));
                assert_eq!(l.jog_point, Vector3::new(3.0, 4.0, 0.0));
            }
            other => panic!("not jogged: {other:?}"),
        },
        other => panic!("dimension lost: {other:?}"),
    }
}
