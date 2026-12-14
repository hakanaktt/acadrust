//! Independent codec reproduction: no DocumentSelection or IFCCAD adapter.
use acadrust::entities::{EntityType, Polyline2D, Vertex2D};
use acadrust::types::{DxfVersion, Vector3};
use acadrust::{CadDocument, DwgReader, DwgWriter, DxfReader, DxfWriter};
use std::io::Cursor;

fn polyline(document: &CadDocument) -> &Polyline2D {
    document
        .entities()
        .find_map(|entity| match entity {
            EntityType::Polyline2D(value) => Some(value),
            _ => None,
        })
        .expect("classic POLYLINE must retain its form")
}

#[test]
fn classic_polyline_dwg_to_dxf_retains_vertex_ids() {
    let expected = vec![17, 0, 23, 31];
    let mut source = CadDocument::with_version(DxfVersion::AC1032);
    let mut value = Polyline2D::new();
    for (index, id) in expected.iter().copied().enumerate() {
        let mut vertex = Vertex2D::new(Vector3::new(index as f64 * 10.0, 0.0, 0.0));
        vertex.id = id;
        value.add_vertex(vertex);
    }
    source.add_entity(EntityType::Polyline2D(value)).unwrap();
    let dwg = DwgWriter::write_to_vec(&source).unwrap();
    let from_dwg = DwgReader::from_stream(Cursor::new(dwg)).read().unwrap();
    assert_eq!(
        polyline(&from_dwg)
            .vertices
            .iter()
            .map(|v| v.id)
            .collect::<Vec<_>>(),
        expected,
        "DWG control must preserve the source IDs"
    );
    assert!(polyline(&from_dwg)
        .vertices
        .iter()
        .all(|v| !v.handle.is_null()));
    let dxf = DxfWriter::new(&from_dwg).write_to_vec().unwrap();
    let from_dxf = DxfReader::from_reader(Cursor::new(dxf))
        .unwrap()
        .read()
        .unwrap();
    assert_eq!(
        polyline(&from_dxf)
            .vertices
            .iter()
            .map(|v| v.id)
            .collect::<Vec<_>>(),
        expected,
        "classic VERTEX IDs must survive modern DXF readback"
    );
}
