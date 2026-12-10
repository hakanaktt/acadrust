//! DXF group 54 (rotation of the dimension block, `insertion_rotation`) is
//! written after group 75 and read back, as AutoCAD does.

use acadrust::entities::{Dimension, DimensionAligned, EntityType};
use acadrust::types::{DxfVersion, Vector3};
use acadrust::{CadDocument, DxfReader, DxfWriter};
use std::io::Cursor;

fn pairs(bytes: &[u8]) -> Vec<(String, String)> {
    let lines: Vec<String> = String::from_utf8_lossy(bytes)
        .lines()
        .map(|l| l.trim().to_string())
        .collect();
    lines
        .chunks(2)
        .filter(|c| c.len() == 2)
        .map(|c| (c[0].clone(), c[1].clone()))
        .collect()
}

fn doc_with_rotated_dimension() -> (CadDocument, acadrust::Handle) {
    let mut doc = CadDocument::with_version(DxfVersion::AC1032);
    let mut aligned = DimensionAligned::new(Vector3::ZERO, Vector3::new(10.0, 0.0, 0.0));
    aligned.base.insertion_rotation = 0.5;
    let handle = doc
        .add_entity(EntityType::Dimension(Box::new(Dimension::Aligned(aligned))))
        .unwrap();
    (doc, handle)
}

#[test]
fn insertion_rotation_is_written_as_group_54() {
    let (doc, _) = doc_with_rotated_dimension();
    let text = pairs(&DxfWriter::new(&doc).write_to_vec().unwrap());
    let rot = text
        .iter()
        .position(|p| p.0 == "54")
        .expect("group 54 not written");
    let degrees: f64 = text[rot].1.parse().unwrap();
    assert!((degrees - 0.5f64.to_degrees()).abs() < 1e-6);
    assert!(
        text[rot..].iter().take(4).any(|p| p.0 == "3"),
        "54 before the style"
    );
    assert!(
        text[..rot].iter().rev().take(40).any(|p| p.0 == "75"),
        "54 after 75"
    );
}

#[test]
fn insertion_rotation_survives_dxf_roundtrip() {
    let (doc, handle) = doc_with_rotated_dimension();
    let bytes = DxfWriter::new(&doc).write_to_vec().unwrap();
    let back = DxfReader::from_reader(Cursor::new(bytes))
        .unwrap()
        .read()
        .unwrap();
    match back.get_entity(handle) {
        Some(EntityType::Dimension(d)) => {
            assert!((d.base().insertion_rotation - 0.5).abs() < 1e-9, "{d:?}")
        }
        other => panic!("dimension lost: {other:?}"),
    }
}
