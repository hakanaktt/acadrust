//! A `Polyline2D` that was read from a file as POLYLINE / VERTEX / SEQEND
//! (DXF or DWG) is written back to DXF R2000+ in that form, as AutoCAD's
//! DXFOUT does, and reads back as a `Polyline2D`. A newly created one is still
//! down-saved to LWPOLYLINE (see `tests/issue63.rs`).

use acadrust::entities::{EntityType, Polyline2D, Vertex2D};
use acadrust::types::{DxfVersion, Vector3};
use acadrust::{CadDocument, DwgReader, DwgWriter, DxfReader, DxfWriter};
use std::io::Cursor;

fn plain_polyline_document(version: DxfVersion) -> CadDocument {
    let mut doc = CadDocument::with_version(version);
    let mut polyline = Polyline2D::new();
    for (x, y) in [(0.0, 0.0), (10.0, 0.0), (10.0, 5.0)] {
        polyline.add_vertex(Vertex2D::new(Vector3::new(x, y, 0.0)));
    }
    doc.add_entity(EntityType::Polyline2D(Box::new(polyline))).unwrap();
    doc
}

fn read_dxf(bytes: Vec<u8>) -> CadDocument {
    DxfReader::from_reader(Cursor::new(bytes))
        .unwrap()
        .read()
        .unwrap()
}

fn assert_polyline2d_after_dxf_ac1032(mut source: CadDocument, what: &str) {
    source.version = DxfVersion::AC1032;
    let bytes = DxfWriter::new(&source).write_to_vec().unwrap();
    let back = read_dxf(bytes);
    let entities: Vec<_> = back.entities().collect();
    assert_eq!(entities.len(), 1, "{what}");
    match entities[0] {
        EntityType::Polyline2D(p) => assert_eq!(p.vertices.len(), 3, "{what}"),
        other => panic!("{what}: expected Polyline2D, got {other:?}"),
    }
}

#[test]
fn polyline_read_from_dxf_stays_polyline() {
    // R14 DXF keeps the POLYLINE form
    let bytes = DxfWriter::new(&plain_polyline_document(DxfVersion::AC1014))
        .write_to_vec()
        .unwrap();
    let read = read_dxf(bytes);
    assert!(matches!(
        read.entities().next(),
        Some(EntityType::Polyline2D(_))
    ));
    assert_polyline2d_after_dxf_ac1032(read, "read from DXF");
}

#[test]
fn polyline_read_from_dwg_stays_polyline() {
    let bytes = DwgWriter::write_to_vec(&plain_polyline_document(DxfVersion::AC1032)).unwrap();
    let read = DwgReader::from_stream(Cursor::new(bytes)).read().unwrap();
    assert!(matches!(
        read.entities().next(),
        Some(EntityType::Polyline2D(_))
    ));
    assert_polyline2d_after_dxf_ac1032(read, "read from DWG");
}
