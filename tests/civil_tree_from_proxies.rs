//! Civil objects made in a drawing whose tree came back as proxy objects.
#![cfg(feature = "civil")]

use acadrust::classes::aec::civil::{add_alignment_of_kind, AlignmentKind, VertexCurve};
use acadrust::error::DxfError;
use acadrust::io::dwg::{DwgReader, DwgWriter};
use acadrust::io::dxf::{DxfReader, DxfWriter};
use acadrust::objects::ObjectType;
use acadrust::types::{DxfVersion, Handle, Vector2};
use acadrust::CadDocument;
use std::io::Cursor;

fn drawing(version: DxfVersion) -> CadDocument {
    let mut document = CadDocument::new();
    document.version = version;
    document
}

fn alignment(document: &mut CadDocument, name: &str) -> Result<Handle, DxfError> {
    let vertices = [Vector2::new(0.0, 0.0), Vector2::new(100.0, 0.0), Vector2::new(200.0, 50.0)];
    add_alignment_of_kind(document, name, &vertices, &[VertexCurve::Arc(50.0)], AlignmentKind::Centerline, None)
}

fn through_dxf(document: &CadDocument) -> CadDocument {
    let mut bytes = Vec::new();
    DxfWriter::new(document).write_to_writer(&mut bytes).unwrap();
    DxfReader::from_reader(Cursor::new(bytes)).unwrap().read().unwrap()
}

fn root(document: &CadDocument) -> Handle {
    document.named_objects_dictionary().unwrap().get("Root").unwrap()
}

#[test]
fn an_alignment_is_added_after_a_dxf_round_trip() {
    for version in [DxfVersion::AC1021, DxfVersion::AC1024, DxfVersion::AC1027, DxfVersion::AC1032] {
        let mut document = drawing(version);
        alignment(&mut document, "First").unwrap();
        let mut document = through_dxf(&document);
        assert!(matches!(document.objects[&root(&document)], ObjectType::ProxyObject(_)), "{version:?}");
        alignment(&mut document, "Second").unwrap();
        assert!(matches!(document.objects[&root(&document)], ObjectType::Civil(_)), "{version:?}");

        let bytes = DwgWriter::write_to_vec(&document).unwrap();
        let mut document = DwgReader::from_stream(Cursor::new(bytes)).read().unwrap();
        alignment(&mut document, "Third").unwrap();
        let alignments = document.entities().filter(|entity| matches!(entity, acadrust::EntityType::Extended(e) if matches!(&e.data, acadrust::entities::ExtendedEntityData::Civil(a) if a.dxf_name == "AECC_ALIGNMENT")));
        assert_eq!(alignments.count(), 3, "{version:?}");
    }
}

#[test]
fn a_tree_whose_record_is_gone_is_made_again() {
    let mut document = drawing(DxfVersion::AC1032);
    alignment(&mut document, "First").unwrap();
    let old = root(&document);
    let civil: Vec<Handle> = document.objects.iter().filter(|(_, o)| matches!(o, ObjectType::Civil(_))).map(|(h, _)| *h).collect();
    for handle in civil {
        document.objects.remove(&handle);
    }
    alignment(&mut document, "Second").unwrap();
    assert_ne!(root(&document), old);
    let entries = &document.named_objects_dictionary().unwrap().entries;
    assert_eq!(entries.iter().filter(|(name, _)| name == "Root").count(), 1);
}

#[test]
fn a_drawing_that_cannot_take_civil_objects_says_what_to_do() {
    for version in [DxfVersion::AC1015, DxfVersion::AC1018] {
        let error = alignment(&mut drawing(version), "First").unwrap_err().to_string();
        assert!(error.contains("save the drawing as DWG 2018"), "{version:?}: {error}");
    }
    // The tree of a DWG 2018 drawing kept in the file of an older version.
    let mut document = drawing(DxfVersion::AC1032);
    alignment(&mut document, "First").unwrap();
    let mut document = through_dxf(&document);
    document.version = DxfVersion::AC1024;
    let before = document.objects.clone();
    let error = alignment(&mut document, "Second").unwrap_err().to_string();
    assert!(error.contains("save it as DWG 2018, open that file"), "{error}");
    assert!(document.objects == before, "nothing is changed");
}
