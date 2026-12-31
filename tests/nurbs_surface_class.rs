//! A NURBS surface saved before R2013 is a plain SURFACE. The type number of
//! its record has to be that of a class SURFACE which the file declares.

use acadrust::entities::{EntityType, Surface, SurfaceKind};
use acadrust::io::dwg::dwg_stream_readers::handle_reader::read_handles;
use acadrust::io::dwg::dwg_stream_readers::object_reader::DwgObjectReader;
use acadrust::types::{DxfVersion, Handle};
use acadrust::{CadDocument, DwgReader, DwgWriter};
use std::io::Cursor;

fn read(bytes: &[u8]) -> CadDocument {
    DwgReader::from_stream(Cursor::new(bytes)).read().unwrap()
}

/// The type number stored in the record of `handle`.
fn stored_type(bytes: &[u8], version: DxfVersion, handle: Handle) -> i16 {
    let mut reader = DwgReader::from_stream(Cursor::new(bytes));
    let info = reader.read_file_header().unwrap();
    let mut handles = read_handles(&reader.get_section_buffer("AcDb:Handles", &info).unwrap()).unwrap();
    #[expect(clippy::iter_over_hash_type, reason = "each value is changed on its own")]
    for offset in handles.values_mut() {
        *offset -= info.objects_base_offset;
    }
    let data = reader.get_section_buffer("AcDb:AcDbObjects", &info).unwrap();
    let objects = DwgObjectReader::new(data, version, handles).unwrap();
    let offset = objects.offset_for(handle.value()).expect("the surface is in the file");
    objects.type_code_at(offset as usize).unwrap()
}

const OLDER: [DxfVersion; 3] = [DxfVersion::AC1018, DxfVersion::AC1021, DxfVersion::AC1024];

/// Saves an R2018 drawing with a NURBS surface as each of `versions`, where it
/// has to come back as `kind`; gives the versions in which the type number of
/// its record names no class of that kind.
fn undeclared(versions: &[DxfVersion], kind: SurfaceKind, beside_a_plain_surface: bool) -> Vec<DxfVersion> {
    let mut wrong = Vec::new();
    for &version in versions {
        let mut doc = CadDocument::with_version(DxfVersion::AC1032);
        let mut add = |kind| doc.add_entity(EntityType::Surface(Box::new(Surface::new(kind)))).unwrap();
        let handle = add(SurfaceKind::Nurb);
        if beside_a_plain_surface {
            add(SurfaceKind::Generic);
        }
        let mut doc = read(&DwgWriter::write_to_vec(&doc).unwrap());
        doc.version = version;
        let bytes = DwgWriter::write_to_vec(&doc).unwrap();

        let back = read(&bytes);
        match back.get_entity(handle) {
            Some(EntityType::Surface(surface)) => assert_eq!(surface.kind, kind),
            other => panic!("the surface is lost, read {other:?}"),
        }
        let number = stored_type(&bytes, version, handle);
        let class = back.classes.iter().find(|class| class.class_number == number);
        let class = class.map(|class| class.dxf_name.as_str());
        println!("{version:?}: beside a plain one {beside_a_plain_surface}, type {number}, class {class:?}");
        if class != Some(kind.dxf_name()) {
            wrong.push(version);
        }
    }
    wrong
}

#[test]
fn a_nurbs_surface_alone_has_a_declared_class() {
    let wrong = undeclared(&OLDER, SurfaceKind::Generic, false);
    assert!(wrong.is_empty(), "{wrong:?}");
}

/// Passes: the plain surface has its class declared, and both use it.
#[test]
fn a_nurbs_surface_beside_a_plain_one_has_a_declared_class() {
    let wrong = undeclared(&OLDER, SurfaceKind::Generic, true);
    assert!(wrong.is_empty(), "{wrong:?}");
}

/// Passes: from R2013 on it stays a NURBS surface, with that class declared.
#[test]
fn a_nurbs_surface_from_r2013_on_has_a_declared_class() {
    let wrong = undeclared(&[DxfVersion::AC1027, DxfVersion::AC1032], SurfaceKind::Nurb, false);
    assert!(wrong.is_empty(), "{wrong:?}");
}
