//! A VERTEX without its widths (40, 41) has those of its POLYLINE. A vertex of width 0 in a polyline that has a
//! width says so, as in AutoCAD 2025's own DXF (polyline `40 1.0`, `41 3.0`; vertex `40 3.0`, `41 0.0`).

use acadrust::entities::{EntityType, Polyline2D, Vertex2D};
use acadrust::types::{DxfVersion, Vector3};
use acadrust::{CadDocument, DwgReader, DwgWriter, DxfReader, DxfWriter, Handle};
use std::io::Cursor;

fn read(bytes: Vec<u8>) -> CadDocument {
    DxfReader::from_reader(Cursor::new(bytes))
        .unwrap()
        .read()
        .unwrap()
}

const WIDTHS: [(f64, f64); 4] = [(1.0, 3.0), (3.0, 0.0), (0.0, 0.0), (0.0, 2.0)];

/// A polyline of the old kind (its vertices have handles, as those of a file).
fn tapered(start: f64, end: f64) -> (CadDocument, Handle) {
    let mut doc = CadDocument::with_version(DxfVersion::AC1032);
    let mut polyline = Polyline2D::new();
    (polyline.start_width, polyline.end_width) = (start, end);
    for (i, (a, b)) in WIDTHS.into_iter().enumerate() {
        let mut vertex = Vertex2D::new(Vector3::new(10.0 * i as f64, 0.0, 0.0));
        (vertex.start_width, vertex.end_width) = (a, b);
        vertex.handle = doc.allocate_handle();
        polyline.add_vertex(vertex);
    }
    let handle = doc.add_entity(EntityType::Polyline2D(Box::new(polyline))).unwrap();
    (doc, handle)
}

fn widths(doc: &CadDocument, handle: Handle) -> Vec<(f64, f64)> {
    match doc.get_entity(handle) {
        Some(EntityType::Polyline2D(p)) => p
            .vertices
            .iter()
            .map(|v| (v.start_width, v.end_width))
            .collect(),
        other => panic!("POLYLINE lost, read {other:?}"),
    }
}

#[test]
fn a_vertex_of_no_width_keeps_it_in_a_wide_polyline() {
    let (doc, handle) = tapered(1.0, 3.0);
    let back = read(DxfWriter::new(&doc).write_to_vec().unwrap());
    assert_eq!(widths(&back, handle), WIDTHS);
}

#[test]
fn also_when_the_polyline_came_from_a_dwg() {
    let (doc, handle) = tapered(1.0, 3.0);
    let dwg = DwgWriter::write_to_vec(&doc).unwrap();
    let dwg = DwgReader::from_stream(Cursor::new(dwg)).read().unwrap();
    assert_eq!(widths(&dwg, handle), WIDTHS);
    let back = read(DxfWriter::new(&dwg).write_to_vec().unwrap());
    assert_eq!(widths(&back, handle), WIDTHS);
}

/// The R12 writer is a separate one. AutoCAD's own R12 file has `40 0.0`, `41 0.0` for the third vertex.
#[test]
fn also_in_an_r12_dxf() {
    let (doc, _) = tapered(1.0, 3.0);
    let bytes = DxfWriter::new(&doc)
        .with_version(DxfVersion::AC1009)
        .write_to_vec()
        .unwrap();
    let back = read(bytes);
    let polyline = back
        .entities()
        .find(|e| matches!(e, EntityType::Polyline2D(_)))
        .expect("the polyline");
    assert_eq!(widths(&back, polyline.common().handle), WIDTHS);
}

#[test]
fn a_polyline_without_a_width_is_unchanged() {
    let (doc, handle) = tapered(0.0, 0.0);
    let back = read(DxfWriter::new(&doc).write_to_vec().unwrap());
    assert_eq!(widths(&back, handle), WIDTHS);
}
