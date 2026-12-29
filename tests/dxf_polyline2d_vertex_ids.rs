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

fn assert_dwg_to_dxf_ids(binary: bool) {
    let expected = vec![17, 0, 23, 31];
    let mut source = CadDocument::with_version(DxfVersion::AC1032);
    let mut value = Polyline2D::new();
    for (index, id) in expected.iter().copied().enumerate() {
        let mut vertex = Vertex2D::new(Vector3::new(index as f64 * 10.0, 0.0, 0.0));
        vertex.id = id;
        value.add_vertex(vertex);
    }
    source.add_entity(EntityType::Polyline2D(Box::new(value))).unwrap();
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
    let writer = if binary {
        DxfWriter::new_binary(&from_dwg)
    } else {
        DxfWriter::new(&from_dwg)
    };
    let dxf = writer.write_to_vec().unwrap();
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

#[test]
fn classic_polyline_dwg_to_dxf_retains_vertex_ids() {
    assert_dwg_to_dxf_ids(false);
}

#[test]
fn classic_polyline_dwg_to_binary_dxf_retains_vertex_ids() {
    assert_dwg_to_dxf_ids(true);
}

#[test]
fn classic_vertex_reader_accepts_explicit_and_absent_identifiers() {
    // Hand-authored input isolates group 91 parsing from acadrust's writer.
    let dxf = "0
SECTION
2
HEADER
9
$ACADVER
1
AC1032
0
ENDSEC
0
SECTION
2
ENTITIES
0
POLYLINE
5
20
100
AcDbEntity
8
0
100
AcDb2dPolyline
66
1
70
0
0
VERTEX
5
21
100
AcDbEntity
8
0
100
AcDbVertex
100
AcDb2dVertex
10
0
20
0
30
0
70
0
91
17
0
VERTEX
5
22
100
AcDbEntity
8
0
100
AcDbVertex
100
AcDb2dVertex
10
10
20
0
30
0
70
0
0
VERTEX
5
23
100
AcDbEntity
8
0
100
AcDbVertex
100
AcDb2dVertex
10
20
20
0
30
0
70
0
91
2147483647
0
SEQEND
5
24
8
0
0
ENDSEC
0
EOF
";
    let document = DxfReader::from_reader(Cursor::new(dxf.as_bytes()))
        .unwrap()
        .read()
        .unwrap();
    assert_eq!(
        polyline(&document)
            .vertices
            .iter()
            .map(|v| v.id)
            .collect::<Vec<_>>(),
        vec![17, 0, i32::MAX]
    );
}
