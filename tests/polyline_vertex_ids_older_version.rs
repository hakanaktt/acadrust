//! The vertex ids of an LWPOLYLINE, by which a constraint names its edges, are in the entity from R2010 on. In an
//! older file AutoCAD keeps them in the polyline's `ACAD_XREC_ROUNDTRIP` record: `102 VERTEXIDENTIFIER`, then groups
//! 310 of at most 127 bytes with 32-bit numbers, the count of the numbers (the ids and itself) and the ids. Without
//! the record its AUDIT finds an error for each edge a constraint names.

use acadrust::entities::{EntityType, LwPolyline, LwVertex};
use acadrust::objects::{XRecordEntry, XRecordValue};
use acadrust::types::{DxfVersion, Handle};
use acadrust::{CadDocument, DwgReader, DwgWriter, DxfReader, DxfWriter};
use std::io::Cursor;

const RECORD: &str = "ACAD_XREC_ROUNDTRIP";
const OLDER: [DxfVersion; 3] = [DxfVersion::AC1015, DxfVersion::AC1018, DxfVersion::AC1021];

fn drawing(ids: &[i32], version: DxfVersion) -> (CadDocument, Handle) {
    let mut document = CadDocument::with_version(version);
    let mut polyline = LwPolyline::new();
    for (index, id) in ids.iter().enumerate() {
        let mut vertex = LwVertex::from_coords(index as f64 * 10.0, 0.0);
        vertex.vertex_id = *id;
        polyline.vertices.push(vertex);
    }
    let handle = document
        .add_entity(EntityType::LwPolyline(polyline))
        .unwrap();
    (document, handle)
}

fn through_dwg(document: &CadDocument) -> CadDocument {
    let bytes = DwgWriter::write_to_vec(document).unwrap();
    DwgReader::from_stream(Cursor::new(bytes)).read().unwrap()
}

fn through_dxf(document: &CadDocument) -> CadDocument {
    let bytes = DxfWriter::new(document).write_to_vec().unwrap();
    DxfReader::from_reader(Cursor::new(bytes))
        .unwrap()
        .read()
        .unwrap()
}

fn ids(document: &CadDocument, handle: Handle) -> Vec<i32> {
    match document.get_entity(handle) {
        Some(EntityType::LwPolyline(polyline)) => polyline
            .vertices
            .iter()
            .map(|vertex| vertex.vertex_id)
            .collect(),
        other => panic!("the polyline is lost: {other:?}"),
    }
}

fn record(document: &CadDocument, handle: Handle) -> Vec<XRecordEntry> {
    document
        .xrecord(handle, RECORD)
        .map_or(Vec::new(), |record| record.entries.clone())
}

/// The record of a polyline with the ids 6, 7 and 8, as AutoCAD 2025 writes it.
fn autocad() -> Vec<XRecordEntry> {
    let bytes = vec![4, 0, 0, 0, 6, 0, 0, 0, 7, 0, 0, 0, 8, 0, 0, 0];
    vec![
        XRecordEntry::string(102, "VERTEXIDENTIFIER"),
        XRecordEntry::new(310, XRecordValue::Chunk(bytes)),
    ]
}

#[test]
fn an_older_file_has_the_ids_in_the_record() {
    for version in OLDER {
        let (document, handle) = drawing(&[6, 7, 8], version);
        for back in [through_dwg(&document), through_dxf(&document)] {
            assert_eq!(record(&back, handle), autocad(), "{version:?}");
            assert_eq!(ids(&back, handle), [6, 7, 8], "{version:?}");
        }
    }
}

/// 100 vertices are 404 bytes: three groups of 127 and one of 23, as in AutoCAD's file.
#[test]
fn many_ids_go_in_groups_of_127_bytes() {
    let wanted: Vec<i32> = (1..=100).collect();
    let (document, handle) = drawing(&wanted, DxfVersion::AC1018);
    for back in [through_dwg(&document), through_dxf(&document)] {
        let sizes: Vec<usize> = record(&back, handle)
            .iter()
            .filter_map(|entry| match &entry.value {
                XRecordValue::Chunk(bytes) => Some(bytes.len()),
                _ => None,
            })
            .collect();
        assert_eq!(sizes, [127, 127, 127, 23]);
        assert_eq!(ids(&back, handle), wanted);
    }
}

/// An older file of AutoCAD, saved as a later version: the ids go back to the vertices, and the record goes, but not
/// what else is in it.
#[test]
fn a_later_file_has_the_ids_in_the_polyline() {
    for own in [false, true] {
        let (mut document, handle) = drawing(&[0, 0, 0], DxfVersion::AC1018);
        document.ensure_xrecord(handle, RECORD);
        let other = [
            XRecordEntry::string(102, "OTHER"),
            XRecordEntry::int32(90, 5),
        ];
        let entries = &mut document.xrecord_mut(handle, RECORD).unwrap().entries;
        entries.extend(autocad());
        if own {
            entries.extend(other.clone());
        }
        let mut read = through_dwg(&document);
        assert_eq!(ids(&read, handle), [6, 7, 8]);
        read.version = DxfVersion::AC1032;
        for back in [through_dwg(&read), through_dxf(&read)] {
            assert_eq!(ids(&back, handle), [6, 7, 8]);
            let rest = record(&back, handle);
            assert_eq!(rest, if own { other.to_vec() } else { Vec::new() });
        }
    }
}

#[test]
fn a_polyline_without_ids_gets_no_record() {
    let (document, handle) = drawing(&[0, 0], DxfVersion::AC1018);
    assert!(through_dwg(&document).xrecord(handle, RECORD).is_none());
    assert!(through_dxf(&document).xrecord(handle, RECORD).is_none());
}
