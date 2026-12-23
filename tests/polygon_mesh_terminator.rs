use acadrust::entities::{
    polygon_mesh::{PolygonMesh, PolygonMeshVertex},
    Line,
};
use acadrust::io::dwg::dwg_stream_readers::{
    handle_reader::read_handles,
    object_reader::{common::OBJ_SEQEND, DwgObjectReader},
};
use acadrust::{CadDocument, DwgReader, DwgWriter, DxfVersion, EntityType, Handle, Vector3};
use std::io::Cursor;

fn ends(version: DxfVersion, bytes: &[u8]) -> Vec<(Handle, Handle)> {
    let mut r = DwgReader::from_stream(Cursor::new(bytes));
    let header = r.read_file_header().unwrap();
    let mut map = read_handles(&r.get_section_buffer("AcDb:Handles", &header).unwrap()).unwrap();
    for offset in map.values_mut() {
        *offset -= header.objects_base_offset;
    }
    let raw = DwgObjectReader::new(
        r.get_section_buffer("AcDb:AcDbObjects", &header).unwrap(),
        version,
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

fn grid() -> PolygonMesh {
    let mut mesh = PolygonMesh::new();
    mesh.m_vertex_count = 2;
    mesh.n_vertex_count = 2;
    for i in 0..4 {
        mesh.vertices.push(PolygonMeshVertex::at(Vector3::new(
            f64::from(i / 2),
            f64::from(i % 2),
            0.,
        )));
    }
    mesh
}

fn check_rewrite(version: DxfVersion) {
    let mut doc = CadDocument::with_version(version);
    let owner = doc.add_entity(EntityType::PolygonMesh(grid())).unwrap();
    let before = DwgWriter::write_to_vec(&doc).unwrap();
    let original = ends(version, &before);
    assert_eq!(original.len(), 1);
    assert_eq!(original[0].0, owner);
    assert!(!original[0].1.is_null());
    let mut read = DwgReader::from_stream(Cursor::new(before)).read().unwrap();
    read.add_entity(EntityType::Line(Line::from_coords(0., 0., 0., 20., 0., 0.)))
        .unwrap();
    assert_eq!(
        ends(version, &DwgWriter::write_to_vec(&read).unwrap()),
        original
    );
}

#[test]
fn r2000_mesh_keeps_its_sequence_end_after_line_edit() {
    check_rewrite(DxfVersion::AC1015);
}

#[test]
fn r2018_mesh_keeps_its_sequence_end_after_line_edit() {
    check_rewrite(DxfVersion::AC1032);
}

#[test]
fn duplicate_terminators_are_separated_on_the_output_copy() {
    let version = DxfVersion::AC1032;
    let mut doc = CadDocument::with_version(version);
    let marker = doc.allocate_handle();
    let mut mesh = grid();
    mesh.seqend_handle = Some(marker);
    let first = doc
        .add_entity(EntityType::PolygonMesh(mesh.clone()))
        .unwrap();
    let second = doc.add_entity(EntityType::PolygonMesh(mesh)).unwrap();
    let result = ends(version, &DwgWriter::write_to_vec(&doc).unwrap());
    assert_eq!(result.len(), 2);
    assert_eq!(result[0], (first, marker));
    assert_eq!(result[1].0, second);
    assert_ne!(result[1].1, marker);
    assert!(
        matches!(doc.get_entity(second), Some(EntityType::PolygonMesh(m)) if m.seqend_handle == Some(marker))
    );
}

#[test]
fn dxf_keeps_an_explicit_terminator() {
    let mut doc = CadDocument::with_version(DxfVersion::AC1032);
    let mut mesh = grid();
    let marker = doc.allocate_handle();
    mesh.seqend_handle = Some(marker);
    let owner = doc.add_entity(EntityType::PolygonMesh(mesh)).unwrap();
    let bytes = acadrust::DxfWriter::new(&doc).write_to_vec().unwrap();
    let back = acadrust::DxfReader::from_reader(Cursor::new(bytes))
        .unwrap()
        .read()
        .unwrap();
    assert!(
        matches!(back.get_entity(owner), Some(EntityType::PolygonMesh(m)) if m.seqend_handle == Some(marker))
    );
}

#[test]
fn a_vertex_has_priority_over_a_conflicting_terminator() {
    let version = DxfVersion::AC1032;
    let mut doc = CadDocument::with_version(version);
    let mut mesh = grid();
    let taken = doc.allocate_handle();
    mesh.vertices[0].common.handle = taken;
    mesh.seqend_handle = Some(taken);
    let owner = doc.add_entity(EntityType::PolygonMesh(mesh)).unwrap();
    let output = DwgWriter::write_to_vec(&doc).unwrap();
    let markers = ends(version, &output);
    assert_eq!(markers.len(), 1);
    assert_eq!(markers[0].0, owner);
    assert_ne!(markers[0].1, taken);
    let back = DwgReader::from_stream(Cursor::new(output)).read().unwrap();
    assert!(
        matches!(back.get_entity(owner), Some(EntityType::PolygonMesh(m)) if m.vertices.len() == 4 && m.vertices.iter().any(|v| v.common.handle == taken))
    );
}
