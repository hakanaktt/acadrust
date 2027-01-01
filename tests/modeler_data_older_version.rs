//! Each DWG version before R2013 holds modeler data of its own release, and a program of that version cannot load a
//! later one. AutoCAD 2025 converts the data when it saves an older version: release 215 for R2010, 212 for R2007 and
//! 208 for R2004. For bodies of planes, cones, spheres and tori the records differ in two integers: one of a coedge,
//! between its loop and its parameter curve, that came after 215, and one of a vertex that came after 208. A DXF
//! before R2013 has the data as text; AutoCAD leaves a solid out whose text is of the later release.

use acadrust::entities::acis::{SabWriter, SatDocument, SatToken, SatVersion};
use acadrust::entities::{solid3d::Solid3D, EntityType};
use acadrust::types::{DxfVersion, Handle};
use acadrust::{CadDocument, DwgReader, DwgWriter, DxfReader, DxfWriter};
use std::io::Cursor;

/// A box as release 223 (R2013 and later) has it.
fn modern_box() -> SatDocument {
    let mut body = acadrust::entities::acis::primitives::build_box([0.0; 3], 4.0, 3.0, 2.0);
    body.header.version = SatVersion::new(223, 0, 0);
    for record in &mut body.records {
        match record.entity_type.as_str() {
            "coedge" => record.tokens.insert(7, SatToken::Integer(0)),
            "vertex" => record.tokens.insert(2, SatToken::Integer(1)),
            _ => {}
        }
    }
    body
}

fn document(version: DxfVersion) -> (CadDocument, Handle) {
    let mut doc = CadDocument::with_version(version);
    let solid = Solid3D::from_sab(SabWriter::write(&modern_box()));
    let handle = doc.add_entity(EntityType::Solid3D(Box::new(solid))).unwrap();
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

fn solid(doc: &CadDocument, handle: Handle) -> &Solid3D {
    match doc.get_entity(handle) {
        Some(EntityType::Solid3D(solid)) => solid,
        other => panic!("the solid is lost, read {other:?}"),
    }
}

/// The release of a solid's data, and how many fields its coedges and vertices have.
fn form(doc: &CadDocument, handle: Handle) -> (u32, usize, usize) {
    let body = solid(doc, handle).acis_data.parse().expect("modeler data");
    let fields = |kind: &str| {
        let mut counts = body
            .records
            .iter()
            .filter(|r| r.entity_type == kind)
            .map(|r| r.tokens.len());
        let first = counts.next().expect("a record of the kind");
        assert!(counts.all(|count| count == first), "{kind}");
        first
    };
    (
        body.header.version.major,
        fields("coedge"),
        fields("vertex"),
    )
}

#[test]
fn a_dwg_has_the_data_of_its_release() {
    for (version, release, coedge, vertex) in [
        (DxfVersion::AC1024, 215, 8, 4),
        (DxfVersion::AC1021, 212, 8, 4),
        (DxfVersion::AC1018, 208, 8, 3),
    ] {
        let (doc, handle) = document(version);
        let back = through_dwg(&doc);
        assert_eq!(
            form(&back, handle),
            (release, coedge, vertex),
            "{version:?}"
        );
    }
}

#[test]
fn from_r2013_on_it_is_not_changed() {
    for version in [DxfVersion::AC1027, DxfVersion::AC1032] {
        let (doc, handle) = document(version);
        assert_eq!(form(&through_dwg(&doc), handle), (223, 9, 4), "{version:?}");
    }
}

/// The first line of the text: the release, the records, the bodies, and a word with two more bits than the history
/// flag (`21500 32 2 24` in AutoCAD's own file).
#[test]
fn an_older_dxf_has_text_of_its_release() {
    let (doc, handle) = document(DxfVersion::AC1024);
    let back = through_dxf(&doc);
    assert_eq!(form(&back, handle), (215, 8, 4));
    let text = &solid(&back, handle).acis_data.sat_data;
    let first: Vec<&str> = text.lines().next().unwrap().split_whitespace().collect();
    assert_eq!((first[0], first[3]), ("21500", "24"));
}

/// Data that is older already stays as it is.
#[test]
fn older_data_is_left_alone() {
    let mut body = acadrust::entities::acis::primitives::build_box([0.0; 3], 4.0, 3.0, 2.0);
    body.header.version = SatVersion::new(208, 0, 0);
    let mut doc = CadDocument::with_version(DxfVersion::AC1024);
    let solid = Solid3D::from_sab(SabWriter::write(&body));
    let handle = doc.add_entity(EntityType::Solid3D(Box::new(solid))).unwrap();
    assert_eq!(form(&through_dwg(&doc), handle), (208, 8, 3));
}
