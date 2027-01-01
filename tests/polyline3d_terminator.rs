use acadrust::entities::{Line, Polyline3D};
use acadrust::io::dwg::dwg_stream_readers::{
    handle_reader::read_handles,
    object_reader::{common::OBJ_SEQEND, DwgObjectReader},
};
use acadrust::{CadDocument, DwgReader, DwgWriter, DxfVersion, EntityType, Handle, Vector3};
use std::io::Cursor;

fn ends(bytes: &[u8]) -> Vec<(Handle, Handle)> {
    let mut r = DwgReader::from_stream(Cursor::new(bytes));
    let header = r.read_file_header().unwrap();
    let map = read_handles(&r.get_section_buffer("AcDb:Handles", &header).unwrap()).unwrap();
    let raw = DwgObjectReader::new(
        r.get_section_buffer("AcDb:AcDbObjects", &header).unwrap(),
        DxfVersion::AC1032,
        map,
    )
    .unwrap();
    let mut result = Vec::new();
    for h in raw.handles() {
        let (kind, mut bits) = raw
            .read_record_at(raw.offset_for(h).unwrap() as usize)
            .unwrap();
        if kind == OBJ_SEQEND {
            let data = raw.read_common_entity_data(&mut bits, kind);
            result.push((Handle::new(data.owner_handle), Handle::new(h)));
        }
    }
    result.sort();
    result
}

#[test]
fn an_unrelated_line_keeps_a_3d_polylines_sequence_handle() {
    let mut doc = CadDocument::with_version(DxfVersion::AC1032);
    let line = Polyline3D::from_points(vec![Vector3::ZERO, Vector3::new(1., 2., 3.)]);
    let owner = doc.add_entity(EntityType::Polyline3D(Box::new(line))).unwrap();
    let before = DwgWriter::write_to_vec(&doc).unwrap();
    let original = ends(&before);
    assert_eq!(original.len(), 1);
    assert_eq!(original[0].0, owner);
    let mut doc = DwgReader::from_stream(Cursor::new(before)).read().unwrap();
    doc.add_entity(EntityType::Line(Line::from_coords(0., 0., 0., 20., 0., 0.)))
        .unwrap();
    assert_eq!(ends(&DwgWriter::write_to_vec(&doc).unwrap()), original);
}

#[test]
fn a_collision_is_resolved_on_the_output_copy() {
    let mut doc = CadDocument::with_version(DxfVersion::AC1032);
    let mut line = Polyline3D::from_points(vec![Vector3::ZERO, Vector3::new(1., 2., 3.)]);
    let marker = doc.allocate_handle();
    line.seqend_handle = Some(marker);
    let first = doc
        .add_entity(EntityType::Polyline3D(Box::new(line.clone())))
        .unwrap();
    let second = doc.add_entity(EntityType::Polyline3D(Box::new(line))).unwrap();
    let result = ends(&DwgWriter::write_to_vec(&doc).unwrap());
    assert_eq!(result.len(), 2);
    assert_eq!(result[0], (first, marker));
    assert_eq!(result[1].0, second);
    assert_ne!(result[1].1, marker);
    assert!(
        matches!(doc.get_entity(second), Some(EntityType::Polyline3D(p)) if p.seqend_handle == Some(marker))
    );
}

#[test]
fn dxf_keeps_the_explicit_marker() {
    let mut doc = CadDocument::with_version(DxfVersion::AC1032);
    let mut line = Polyline3D::from_points(vec![Vector3::ZERO, Vector3::new(1., 2., 3.)]);
    let marker = doc.allocate_handle();
    line.seqend_handle = Some(marker);
    let owner = doc.add_entity(EntityType::Polyline3D(Box::new(line))).unwrap();
    let bytes = acadrust::DxfWriter::new(&doc).write_to_vec().unwrap();
    let back = acadrust::DxfReader::from_reader(Cursor::new(bytes))
        .unwrap()
        .read()
        .unwrap();
    assert!(
        matches!(back.get_entity(owner), Some(EntityType::Polyline3D(p)) if p.seqend_handle == Some(marker))
    );
}
