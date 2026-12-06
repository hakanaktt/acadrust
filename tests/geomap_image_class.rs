//! GEOMAPIMAGE is declared in the CLASSES table the way a real drawing declares it (#981).
//!
//! The values come from the one real CLASS record I could find, in ezdxf's
//! `houses_of_parliament_georeferenced.dxf`: 1 `GEOMAPIMAGE`, 2 `AcDbGeoMap`,
//! 3 `AcGeolocationObj`, 90 `1`, 280 `0`, 281 `1`.

use acadrust::classes::{DxfClass, ProxyFlags};
use acadrust::objects::{ClassObject, ClassObjectData, GeoMapImage, ObjectType};
use acadrust::types::{DxfVersion, Vector2, Vector3};
use acadrust::{CadDocument, DwgReader, DwgWriter, DxfReader, DxfWriter, Handle};
use std::io::Cursor;

fn read_dwg(bytes: Vec<u8>) -> CadDocument {
    DwgReader::from_stream(Cursor::new(bytes))
        .read()
        .expect("read DWG")
}

fn read_dxf(bytes: Vec<u8>) -> CadDocument {
    DxfReader::from_reader(Cursor::new(bytes))
        .expect("open DXF")
        .read()
        .expect("read DXF")
}

fn geomap_class(document: &CadDocument) -> &DxfClass {
    document
        .classes
        .get_by_name("GEOMAPIMAGE")
        .expect("GEOMAPIMAGE is declared")
}

// The zombie flag is left to each test: a DWG save marks any class nothing
// uses as unloaded, whatever it is.
fn assert_real_record(class: &DxfClass, from: &str) {
    assert_eq!(class.cpp_class_name, "AcDbGeoMap", "{from}: C++ name");
    assert_eq!(
        class.application_name, "AcGeolocationObj",
        "{from}: application name"
    );
    assert_eq!(class.proxy_flags, ProxyFlags(1), "{from}: proxy flags");
    assert!(class.is_an_entity, "{from}: entity flag");
    assert_eq!(class.item_class_id, 498, "{from}: item class id");
}

/// A drawing holding the class object this crate models for GEOMAPIMAGE.
fn with_map_object(version: DxfVersion) -> (CadDocument, Handle, GeoMapImage) {
    let mut document = CadDocument::with_version(version);
    let handle = document.allocate_handle();
    let map = GeoMapImage {
        class_version: 1,
        origin: Vector3::new(10.0, 20.0, 0.0),
        image_size: Vector2::new(640.0, 480.0),
        display_properties: 7,
        clipping_enabled: true,
        brightness: 40,
        contrast: 60,
        fade: 5,
    };
    let mut object = ClassObject::new(ClassObjectData::GeoMapImage(map.clone()));
    object.handle = handle;
    object.owner = document.header.named_objects_dict_handle;
    document
        .objects
        .insert(handle, ObjectType::ClassObject(object));
    (document, handle, map)
}

fn assert_map_object(document: &CadDocument, handle: Handle, map: &GeoMapImage, from: &str) {
    match document.objects.get(&handle) {
        Some(ObjectType::ClassObject(ClassObject {
            data: ClassObjectData::GeoMapImage(read),
            ..
        })) => assert_eq!(read, map, "{from}"),
        other => panic!("{from}: map object lost, read {other:?}"),
    }
}

#[test]
fn a_new_drawing_declares_geomapimage_like_a_real_one() {
    let document = CadDocument::new();
    assert_real_record(geomap_class(&document), "new drawing");
    assert!(!geomap_class(&document).was_zombie);
}

#[test]
fn the_dxf_class_record_carries_the_real_values() {
    let text = String::from_utf8(
        DxfWriter::new(&CadDocument::new())
            .write_to_vec()
            .expect("write DXF"),
    )
    .expect("ASCII DXF");
    let lines: Vec<&str> = text.lines().map(str::trim).collect();
    let at = lines
        .windows(2)
        .position(|pair| pair == ["1", "GEOMAPIMAGE"])
        .expect("a GEOMAPIMAGE class record");
    let record: Vec<(&str, &str)> = lines[at..]
        .chunks(2)
        .take_while(|pair| pair[0] != "0")
        .map(|pair| (pair[0], pair[1]))
        .collect();
    for expected in [
        ("2", "AcDbGeoMap"),
        ("3", "AcGeolocationObj"),
        ("90", "1"),
        ("280", "0"),
        ("281", "1"),
    ] {
        assert!(record.contains(&expected), "{expected:?} not in {record:?}");
    }
}

#[test]
fn a_dwg_save_keeps_the_real_declaration() {
    for version in [DxfVersion::AC1027, DxfVersion::AC1032] {
        let document = CadDocument::with_version(version);
        let back = read_dwg(DwgWriter::write_to_vec(&document).expect("write DWG"));
        assert_real_record(geomap_class(&back), &format!("{version:?}"));
    }
}

// The crate still writes the map as an object record, so the class table of
// a file that holds one has to say object, or the reader takes the record
// for an entity and the map is gone.
#[test]
fn a_map_object_survives_a_dwg_save() {
    for version in [DxfVersion::AC1024, DxfVersion::AC1027, DxfVersion::AC1032] {
        let (document, handle, map) = with_map_object(version);
        let back = read_dwg(DwgWriter::write_to_vec(&document).expect("write DWG"));
        assert_map_object(&back, handle, &map, &format!("{version:?}"));
        let again = read_dwg(DwgWriter::write_to_vec(&back).expect("write DWG again"));
        assert_map_object(&again, handle, &map, &format!("{version:?}, second save"));
        let class = geomap_class(&again);
        assert_eq!(class.cpp_class_name, "AcDbGeoMap", "{version:?}");
        assert_eq!(class.application_name, "AcGeolocationObj", "{version:?}");
    }
}

#[test]
fn a_map_object_read_from_dxf_survives_a_dwg_save() {
    let (document, handle, map) = with_map_object(DxfVersion::AC1032);
    let dxf = read_dxf(DxfWriter::new(&document).write_to_vec().expect("write DXF"));
    assert_map_object(&dxf, handle, &map, "DXF");
    let back = read_dwg(DwgWriter::write_to_vec(&dxf).expect("write DWG"));
    assert_map_object(&back, handle, &map, "DXF then DWG");
}
