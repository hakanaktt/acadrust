//! R2000 and R14 hold modeler data as text, of no release later than that of
//! R2004 (208), which AutoCAD takes there. Data of a later release is
//! converted as it is for R2004, and binary data becomes text.

use std::io::Cursor;

use acadrust::entities::acis::{SabWriter, SatDocument, SatToken, SatVersion};
use acadrust::entities::{solid3d::Solid3D, EntityType};
use acadrust::types::{DxfVersion, Handle};
use acadrust::{CadDocument, DwgReader, DwgWriter, DxfReader, DxfWriter};

const VERSIONS: [DxfVersion; 2] = [DxfVersion::AC1014, DxfVersion::AC1015];

/// A box of `release`, its coedges and vertices as that release has them.
fn box_of(release: u32) -> SatDocument {
    let mut body = acadrust::entities::acis::primitives::build_box([0.0; 3], 4.0, 3.0, 2.0);
    body.header.version = SatVersion::new(release, 0, 0);
    if release > 215 {
        for record in &mut body.records {
            match record.entity_type.as_str() {
                "coedge" => record.tokens.insert(7, SatToken::Integer(0)),
                "vertex" => record.tokens.insert(2, SatToken::Integer(1)),
                _ => {}
            }
        }
    }
    body
}

fn document(version: DxfVersion, data: Solid3D) -> (CadDocument, Handle) {
    let mut doc = CadDocument::with_version(version);
    let handle = doc.add_entity(EntityType::Solid3D(Box::new(data))).unwrap();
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

/// The release of a solid's data, the fields of its first coedge and vertex,
/// and whether it is binary.
fn form(doc: &CadDocument, handle: Handle) -> (u32, usize, usize, bool) {
    let Some(EntityType::Solid3D(solid)) = doc.get_entity(handle) else {
        panic!("the solid is lost");
    };
    let body = solid.acis_data.parse().expect("modeler data");
    let fields = |kind: &str| {
        body.records
            .iter()
            .find(|r| r.entity_type == kind)
            .expect("a record of the kind")
            .tokens
            .len()
    };
    (
        body.header.version.major,
        fields("coedge"),
        fields("vertex"),
        solid.acis_data.is_binary,
    )
}

fn check(data: impl Fn() -> Solid3D) {
    for version in VERSIONS {
        let (doc, handle) = document(version, data());
        for (kind, back) in [("DWG", through_dwg(&doc)), ("DXF", through_dxf(&doc))] {
            assert_eq!(form(&back, handle), (208, 8, 3, false), "{kind} {version:?}");
        }
    }
}

#[test]
fn binary_data_of_a_later_release_is_converted() {
    check(|| Solid3D::from_sab(SabWriter::write(&box_of(223))));
}

#[test]
fn text_data_of_a_later_release_is_converted() {
    check(|| {
        let mut solid = Solid3D::from_sab(Vec::new());
        solid.acis_data =
            acadrust::entities::solid3d::AcisData::from_sat_document(&box_of(223));
        solid
    });
}

/// R2004 data, binary in that version, is text here.
#[test]
fn binary_data_of_release_208_becomes_text() {
    check(|| Solid3D::from_sab(SabWriter::write(&box_of(208))));
}
