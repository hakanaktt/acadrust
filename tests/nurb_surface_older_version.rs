//! The entity NURBSURFACE came with R2013. AutoCAD 2025 refuses a 2010 DWG that has one; saving to 2010, 2007 or 2004
//! itself it writes a plain SURFACE.

use acadrust::entities::{EntityType, Surface, SurfaceKind};
use acadrust::types::{DxfVersion, Handle};
use acadrust::{CadDocument, DwgReader, DwgWriter, DxfReader, DxfWriter};
use std::io::Cursor;

fn nurb(version: DxfVersion) -> (CadDocument, Handle) {
    let mut doc = CadDocument::with_version(version);
    let handle = doc
        .add_entity(EntityType::Surface(Box::new(Surface::new(
            SurfaceKind::Nurb,
        ))))
        .unwrap();
    (doc, handle)
}

fn through_dwg(doc: &CadDocument) -> CadDocument {
    let bytes = DwgWriter::write_to_vec(doc).unwrap();
    DwgReader::from_stream(Cursor::new(bytes)).read().unwrap()
}

fn through_dxf(doc: &CadDocument) -> CadDocument {
    let bytes = DxfWriter::new(doc).write_to_vec().unwrap();
    DxfReader::from_reader(Cursor::new(bytes))
        .unwrap()
        .read()
        .unwrap()
}

fn kind(doc: &CadDocument, handle: Handle) -> SurfaceKind {
    match doc.get_entity(handle) {
        Some(EntityType::Surface(surface)) => surface.kind,
        other => panic!("the surface is lost, read {other:?}"),
    }
}

#[test]
fn an_older_dwg_has_a_plain_surface() {
    for version in [DxfVersion::AC1018, DxfVersion::AC1021, DxfVersion::AC1024] {
        let (doc, handle) = nurb(version);
        let back = through_dwg(&doc);
        assert_eq!(kind(&back, handle), SurfaceKind::Generic, "{version:?}");
    }
}

#[test]
fn an_older_dxf_has_a_plain_surface() {
    let (doc, handle) = nurb(DxfVersion::AC1024);
    assert_eq!(kind(&through_dxf(&doc), handle), SurfaceKind::Generic);
}

#[test]
fn it_stays_what_it_is_from_r2013_on() {
    for version in [DxfVersion::AC1027, DxfVersion::AC1032] {
        let (doc, handle) = nurb(version);
        assert_eq!(kind(&through_dwg(&doc), handle), SurfaceKind::Nurb);
        assert_eq!(kind(&through_dxf(&doc), handle), SurfaceKind::Nurb);
    }
}
