//! An object whose record changed with a later version says in an older DWG that it is in the older form: the ACAD
//! pair `1000 AcDbSavedByObjectVersion`, `1070 0`. AutoCAD 2025 marks lights in a DWG before R2010, and extruded and
//! swept surfaces and the history records of an extrusion and a sweep in one before R2007. It refuses an R2004 file
//! where these are not marked. Visual styles were marked already.

use acadrust::entities::{EntityType, Light, Surface, SurfaceKind};
use acadrust::objects::{DynamicBlockObject, ObjectType};
use acadrust::types::{DxfVersion, Handle};
use acadrust::xdata::{ExtendedData, ExtendedDataRecord, XDataValue};
use acadrust::{CadDocument, DwgReader, DwgWriter};
use std::io::Cursor;

fn through_dwg(doc: &CadDocument) -> CadDocument {
    let bytes = DwgWriter::write_to_vec(doc).unwrap();
    DwgReader::from_stream(Cursor::new(bytes)).read().unwrap()
}

const NONE: [XDataValue; 0] = [];

fn mark() -> Vec<XDataValue> {
    vec![
        XDataValue::String("AcDbSavedByObjectVersion".into()),
        XDataValue::Integer16(0),
    ]
}

fn acad(data: Option<&ExtendedData>) -> Vec<XDataValue> {
    data.and_then(|data| data.get_record("ACAD"))
        .map_or(Vec::new(), |record| record.values.clone())
}

fn after_dwg(entity: EntityType, version: DxfVersion) -> Vec<XDataValue> {
    let mut doc = CadDocument::with_version(version);
    let handle = doc.add_entity(entity).unwrap();
    let back = through_dwg(&doc);
    let entity = back.get_entity(handle).expect("the entity");
    acad(Some(&entity.common().extended_data))
}

fn light() -> EntityType {
    EntityType::Light(Box::new(Light::new()))
}

#[test]
fn a_light_is_marked_before_r2010() {
    for version in [DxfVersion::AC1018, DxfVersion::AC1021] {
        assert_eq!(after_dwg(light(), version), mark(), "{version:?}");
    }
    assert_eq!(after_dwg(light(), DxfVersion::AC1032), NONE);
}

#[test]
fn an_extruded_or_swept_surface_is_marked_before_r2007() {
    for kind in [SurfaceKind::Extruded, SurfaceKind::Swept] {
        let surface = || EntityType::Surface(Box::new(Surface::new(kind)));
        assert_eq!(after_dwg(surface(), DxfVersion::AC1018), mark());
        assert_eq!(after_dwg(surface(), DxfVersion::AC1021), NONE);
    }
    let plane = EntityType::Surface(Box::new(Surface::new(SurfaceKind::Plane)));
    assert_eq!(after_dwg(plane, DxfVersion::AC1018), NONE);
}

/// What the application has in its ACAD data stays, and the pair is not repeated.
#[test]
fn the_mark_goes_before_what_is_there_and_only_once() {
    let own = XDataValue::String("own".into());
    let mut light = Light::new();
    let mut record = ExtendedDataRecord::new("ACAD");
    record.values = vec![own.clone()];
    light.common.extended_data.upsert_record(record);
    let mut doc = CadDocument::with_version(DxfVersion::AC1018);
    let handle = doc.add_entity(EntityType::Light(Box::new(light))).unwrap();
    let twice = through_dwg(&through_dwg(&doc));
    let entity = twice.get_entity(handle).expect("the light");
    let mut wanted = mark();
    wanted.push(own);
    assert_eq!(acad(Some(&entity.common().extended_data)), wanted);
}

fn history(name: &str, version: DxfVersion) -> Vec<XDataValue> {
    use acadrust::objects::{
        DynamicBlockData, SolidHistoryBox, SolidHistoryOperation, SolidHistorySweep,
    };
    let mut doc = CadDocument::with_version(version);
    let (class, step) = match name {
        "ACSH_EXTRUSION_CLASS" => (
            "AcDbShExtrusion",
            SolidHistoryOperation::Extrusion(Box::<SolidHistorySweep>::default()),
        ),
        "ACSH_SWEEP_CLASS" => (
            "AcDbShSweep",
            SolidHistoryOperation::Sweep(Box::<SolidHistorySweep>::default()),
        ),
        _ => (
            "AcDbShBox",
            SolidHistoryOperation::Box(Box::<SolidHistoryBox>::default()),
        ),
    };
    let mut object = DynamicBlockObject::new(name, class);
    let handle: Handle = doc.allocate_handle();
    object.handle = handle;
    object.owner = doc.header.named_objects_dict_handle;
    object.data = DynamicBlockData::SolidHistoryNode(step);
    doc.objects.insert(handle, ObjectType::DynamicBlock(object));
    let back = through_dwg(&doc);
    assert!(back.objects.contains_key(&handle), "{name} is lost");
    acad(back.object_xdata.get(&handle))
}

#[test]
fn an_extrusion_or_a_sweep_in_a_solids_history_is_marked_before_r2007() {
    for name in ["ACSH_EXTRUSION_CLASS", "ACSH_SWEEP_CLASS"] {
        assert_eq!(history(name, DxfVersion::AC1018), mark(), "{name}");
        assert_eq!(history(name, DxfVersion::AC1021), NONE, "{name}");
    }
    assert_eq!(history("ACSH_BOX_CLASS", DxfVersion::AC1018), NONE);
}
