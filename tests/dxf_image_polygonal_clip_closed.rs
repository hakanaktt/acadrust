//! The polygon an IMAGE is clipped by repeats its first corner at the end in a DXF, and not in a DWG: AutoCAD 2025
//! writes 5 vertices (`91 5`) of a four-sided clip to a DXF, reads 4 from the DWG, and refuses the whole DXF when
//! the polygon is left open.

use acadrust::entities::{ClipBoundary, EntityType, RasterImage};
use acadrust::types::{DxfVersion, Vector2, Vector3};
use acadrust::{CadDocument, DwgReader, DwgWriter, DxfReader, DxfWriter, Handle};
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

fn read(bytes: Vec<u8>) -> CadDocument {
    DxfReader::from_reader(Cursor::new(bytes))
        .unwrap()
        .read()
        .unwrap()
}

fn corners() -> Vec<Vector2> {
    vec![
        Vector2::new(4.0, 4.0),
        Vector2::new(60.0, 6.0),
        Vector2::new(50.0, 28.0),
        Vector2::new(8.0, 20.0),
    ]
}

fn clipped(vertices: Vec<Vector2>) -> (CadDocument, Handle) {
    let mut doc = CadDocument::with_version(DxfVersion::AC1032);
    let mut image = RasterImage::new("photo.png", Vector3::ZERO, 64.0, 32.0);
    image.clipping_enabled = true;
    image.clip_boundary = ClipBoundary::polygonal(vertices);
    let handle = doc.add_entity(EntityType::RasterImage(Box::new(image))).unwrap();
    (doc, handle)
}

fn polygon(doc: &CadDocument, handle: Handle) -> Vec<Vector2> {
    match doc.get_entity(handle) {
        Some(EntityType::RasterImage(i)) => i.clip_boundary.vertices.clone(),
        other => panic!("IMAGE lost, read {other:?}"),
    }
}

fn check_written(doc: &CadDocument) {
    let image = record(&DxfWriter::new(doc).write_to_vec().unwrap(), "IMAGE");
    assert_eq!(
        values(&image, "91"),
        [5.0],
        "the count of the closed polygon"
    );
    assert_eq!(values(&image, "14"), [4.0, 60.0, 50.0, 8.0, 4.0]);
    assert_eq!(values(&image, "24"), [4.0, 6.0, 28.0, 20.0, 4.0]);
}

#[test]
fn an_open_polygon_is_closed_in_a_dxf() {
    check_written(&clipped(corners()).0);
}

#[test]
fn a_closed_polygon_is_not_closed_twice() {
    let mut ring = corners();
    ring.push(ring[0]);
    check_written(&clipped(ring).0);
}

/// What a DXF gives closed is held, and written to a DWG, as a DWG holds it.
#[test]
fn a_dxf_polygon_is_open_in_the_document_and_in_a_dwg() {
    let (doc, handle) = clipped(corners());
    let from_dxf = read(DxfWriter::new(&doc).write_to_vec().unwrap());
    let mut ring = corners();
    ring.push(ring[0]);
    let (closed, closed_handle) = clipped(ring);
    let from_closed = read(DxfWriter::new(&closed).write_to_vec().unwrap());
    assert_eq!(polygon(&from_dxf, handle), corners());
    assert_eq!(polygon(&from_closed, closed_handle), corners());

    let dwg = DwgWriter::write_to_vec(&from_closed).unwrap();
    let dwg = DwgReader::from_stream(Cursor::new(dwg)).read().unwrap();
    assert_eq!(polygon(&dwg, closed_handle), corners());
}
