//! A 2D POLYLINE of a DWG has default widths beside the widths each of its
//! vertices states. Where a vertex without width follows one with a width, the
//! defaults stayed on the polyline that was read, and the DXF writer and the
//! renderer give them to every vertex without a width of its own: the thin
//! parts came out as wide as the default. The DXF reader clears the defaults of
//! such a polyline.

use std::io::Cursor;

use acadrust::entities::polyline::{Polyline2D, PolylineFlags, Vertex2D, VertexFlags};
use acadrust::types::{DxfVersion, Vector3};
use acadrust::{CadDocument, DwgReader, DwgWriter, DxfReader, DxfWriter, EntityType};

/// An arrow: a wide head that runs to a point, a thin line, a wide end.
const WIDTHS: [(f64, f64); 3] = [(0.2, 0.0), (0.0, 0.0), (0.1, 0.5)];

const VERSIONS: [DxfVersion; 3] = [DxfVersion::AC1015, DxfVersion::AC1018, DxfVersion::AC1032];

/// A document with one polyline of `widths` whose defaults are 0.2 and 0.1.
fn document(version: DxfVersion, widths: &[(f64, f64)], spline: bool) -> CadDocument {
    let mut polyline = Polyline2D::new();
    (polyline.start_width, polyline.end_width) = (0.2, 0.1);
    if spline {
        polyline.flags = polyline.flags | PolylineFlags::SPLINE_FIT;
    }
    for (i, &(start, end)) in widths.iter().enumerate() {
        let mut vertex = Vertex2D::new(Vector3::new(i as f64, 0.0, 0.0));
        (vertex.start_width, vertex.end_width) = (start, end);
        if spline {
            // Made by the spline fit.
            vertex.flags = VertexFlags::from_bits(8);
        }
        polyline.vertices.push(vertex);
    }
    let mut doc = CadDocument::with_version(version);
    doc.add_entity(EntityType::Polyline2D(polyline))
        .expect("add the polyline");
    doc
}

fn through_dwg(doc: &CadDocument) -> CadDocument {
    let bytes = DwgWriter::write_to_vec(doc).expect("write DWG");
    DwgReader::from_stream(Cursor::new(bytes))
        .read()
        .expect("read DWG")
}

fn through_dxf(doc: &CadDocument) -> CadDocument {
    let bytes = DxfWriter::new(doc).write_to_vec().expect("write DXF");
    DxfReader::from_reader(Cursor::new(bytes))
        .expect("open DXF")
        .read()
        .expect("read DXF")
}

fn widths(doc: &CadDocument) -> Vec<(f64, f64)> {
    doc.entities()
        .find_map(|e| match e {
            EntityType::Polyline2D(p) => Some(
                p.vertices
                    .iter()
                    .map(|v| (v.start_width, v.end_width))
                    .collect(),
            ),
            EntityType::LwPolyline(p) => Some(
                p.vertices
                    .iter()
                    .map(|v| (v.start_width, v.end_width))
                    .collect(),
            ),
            _ => None,
        })
        .expect("a polyline")
}

fn defaults(doc: &CadDocument) -> (f64, f64) {
    doc.entities()
        .find_map(|e| match e {
            EntityType::Polyline2D(p) => Some((p.start_width, p.end_width)),
            _ => None,
        })
        .expect("a 2D polyline")
}

#[test]
fn a_dwg_saved_as_dxf_keeps_the_vertices_without_width_thin() {
    for version in VERSIONS {
        for spline in [false, true] {
            let read = through_dwg(&document(version, &WIDTHS, spline));
            assert_eq!(widths(&read), WIDTHS, "read, {version:?}, spline {spline}");
            assert_eq!(
                widths(&through_dxf(&read)),
                WIDTHS,
                "as DXF, {version:?}, spline {spline}"
            );
        }
    }
}

#[test]
fn the_defaults_give_way_to_the_vertices_widths_as_in_the_dxf_reader() {
    for version in VERSIONS {
        let read = through_dwg(&document(version, &WIDTHS, false));
        assert_eq!(defaults(&read), (0.0, 0.0), "{version:?}");
    }
}

/// Guard: with no width on any vertex the defaults stay, as in the DXF reader.
#[test]
fn defaults_stay_when_no_vertex_has_a_width() {
    for version in VERSIONS {
        let read = through_dwg(&document(version, &[(0.0, 0.0); 3], false));
        assert_eq!(defaults(&read), (0.2, 0.1), "{version:?}");
    }
}
