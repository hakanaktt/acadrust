//! The class of RTEXT is declared with the C++ name AutoCAD gives it,
//! `RText`. Under `AcDbRText` AutoCAD does not know the object.

use std::io::Cursor;

use acadrust::classes::DxfClassCollection;
use acadrust::entities::{EntityCommon, ExtendedEntity, ExtendedEntityData, RemoteTextData};
use acadrust::io::dwg::{DwgReader, DwgWriter};
use acadrust::types::{DxfVersion, Handle, Vector3};
use acadrust::{CadDocument, DxfReader, DxfWriter, EntityType};

fn document(version: DxfVersion) -> CadDocument {
    let mut doc = CadDocument::with_version(version);
    doc.add_entity(EntityType::Extended(Box::new(ExtendedEntity {
        common: EntityCommon::new(),
        data: ExtendedEntityData::RemoteText(RemoteTextData {
            position: Vector3::new(1.0, 2.0, 0.0),
            normal: Vector3::new(0.0, 0.0, 1.0),
            rotation: 0.0,
            height: 2.5,
            style_handle: Handle::NULL,
            style_name: "Standard".to_string(),
            flags: 0,
            text: "remote.txt".to_string(),
        }),
    })))
    .expect("add RTEXT");
    doc
}

fn assert_rtext(doc: &CadDocument) {
    let class = doc.classes.get_by_name("RTEXT").expect("the RTEXT class");
    assert_eq!(class.cpp_class_name, "RText");
}

fn through_dwg(doc: &CadDocument) -> CadDocument {
    let bytes = DwgWriter::write_to_vec(doc).expect("write DWG");
    DwgReader::from_stream(Cursor::new(bytes))
        .read()
        .expect("read DWG")
}

#[test]
fn a_new_drawing_declares_rtext() {
    assert_rtext(&document(DxfVersion::AC1032));
}

#[test]
fn a_dxf_declares_rtext() {
    let bytes = DxfWriter::new(&document(DxfVersion::AC1032))
        .write_to_vec()
        .expect("write DXF");
    let read = DxfReader::from_reader(Cursor::new(bytes))
        .expect("open DXF")
        .read()
        .expect("read DXF");
    assert_rtext(&read);
}

#[test]
fn a_dwg_of_every_version_declares_rtext() {
    for version in [
        DxfVersion::AC1015,
        DxfVersion::AC1018,
        DxfVersion::AC1021,
        DxfVersion::AC1024,
        DxfVersion::AC1027,
        DxfVersion::AC1032,
    ] {
        assert_rtext(&through_dwg(&document(version)));
    }
}

/// A class table without RTEXT gets the declaration when the drawing is
/// written.
#[test]
fn a_class_added_on_writing_is_declared_as_rtext() {
    let mut doc = document(DxfVersion::AC1032);
    doc.classes = DxfClassCollection::new();
    assert_rtext(&through_dwg(&doc));
}
