//! An object whose record changed with a later version says in an older DWG that it is in the older form: the ACAD
//! pair `1000 AcDbSavedByObjectVersion`, `1070 0`. AutoCAD 2025 marks lights in a DWG before R2010, and extruded and
//! swept surfaces and the history records of an extrusion and a sweep in one before R2007. It refuses an R2004 file
//! where these are not marked. Visual styles were marked already.

use acadrust::entities::{EntityType, Light, Surface, SurfaceKind};
use acadrust::objects::{DynamicBlockObject, ObjectType};
use acadrust::types::{DxfVersion, Handle};
use acadrust::xdata::{ExtendedData, ExtendedDataRecord, XDataValue};
use acadrust::{CadDocument, DwgReader, DwgWriter, DxfWriter};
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
    acad(Some(&entity.common().extended_data()))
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
    light.common.extras_mut().extended_data.upsert_record(record);
    let mut doc = CadDocument::with_version(DxfVersion::AC1018);
    let handle = doc.add_entity(EntityType::Light(Box::new(light))).unwrap();
    let twice = through_dwg(&through_dwg(&doc));
    let entity = twice.get_entity(handle).expect("the light");
    let mut wanted = mark();
    wanted.push(own);
    assert_eq!(acad(Some(&entity.common().extended_data())), wanted);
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

/// A drawing with a light, an extruded surface and an extrusion in a history,
/// read from an R2004 DWG: each has the mark, and a value of its own after it.
fn read_from_r2004() -> (CadDocument, [Handle; 3]) {
    use acadrust::objects::{DynamicBlockData, SolidHistoryOperation, SolidHistorySweep};
    let mut own = ExtendedDataRecord::new("ACAD");
    own.values = vec![XDataValue::String("own".into())];
    let mut doc = CadDocument::with_version(DxfVersion::AC1018);
    let surface = EntityType::Surface(Box::new(Surface::new(SurfaceKind::Extruded)));
    let [light, surface] = [light(), surface].map(|mut entity| {
        entity.common_mut().extras_mut().extended_data.add_record(own.clone());
        doc.add_entity(entity).unwrap()
    });
    let mut object = DynamicBlockObject::new("ACSH_EXTRUSION_CLASS", "AcDbShExtrusion");
    let history = doc.allocate_handle();
    object.handle = history;
    object.owner = doc.header.named_objects_dict_handle;
    object.data = DynamicBlockData::SolidHistoryNode(SolidHistoryOperation::Extrusion(Box::<
        SolidHistorySweep,
    >::default()));
    doc.objects
        .insert(history, ObjectType::DynamicBlock(object));
    let mut data = ExtendedData::new();
    data.add_record(own);
    doc.object_xdata.insert(history, data);
    (through_dwg(&doc), [light, surface, history])
}

fn acad_of(doc: &CadDocument, handle: Handle) -> Vec<XDataValue> {
    match doc.get_entity(handle) {
        Some(entity) => acad(Some(&entity.common().extended_data())),
        None => acad(doc.object_xdata.get(&handle)),
    }
}

fn own() -> Vec<XDataValue> {
    vec![XDataValue::String("own".into())]
}

fn marked_own() -> Vec<XDataValue> {
    [mark(), own()].concat()
}

/// AutoCAD 2025 takes the pair out when it saves an R2004 drawing as R2018.
#[test]
fn the_mark_goes_when_the_record_is_written_in_its_new_form() {
    let (mut doc, handles) = read_from_r2004();
    assert_eq!(handles.map(|h| acad_of(&doc, h)), [(); 3].map(|()| marked_own()));
    doc.version = DxfVersion::AC1021;
    let back = through_dwg(&doc);
    // the record of a light changed with R2010, the two others with R2007
    assert_eq!(handles.map(|h| acad_of(&back, h)), [marked_own(), own(), own()]);
    doc.version = DxfVersion::AC1032;
    let back = through_dwg(&doc);
    assert_eq!(handles.map(|h| acad_of(&back, h)), [(); 3].map(|()| own()));
}

#[test]
fn a_dxf_in_the_new_form_has_no_mark() {
    let (mut doc, _) = read_from_r2004();
    doc.version = DxfVersion::AC1032;
    let dxf = String::from_utf8(DxfWriter::new(&doc).write_to_vec().unwrap()).unwrap();
    assert!(!dxf.contains("AcDbSavedByObjectVersion"));
    assert!(dxf.contains("own"));
    doc.version = DxfVersion::AC1018;
    let dxf = String::from_utf8(DxfWriter::new(&doc).write_to_vec().unwrap()).unwrap();
    assert!(dxf.contains("AcDbSavedByObjectVersion"));
}

/// ACAD data that an entity has only as the bytes read from the file stays.
#[test]
fn the_mark_keeps_values_held_only_as_bytes() {
    let (mut doc, [light, surface, _]) = read_from_r2004();
    for handle in [light, surface] {
        let entity = doc.get_entity_mut(handle).unwrap();
        entity.common_mut().extras_mut().extended_data.remove_record("ACAD");
    }
    let back = through_dwg(&doc);
    assert_eq!([light, surface].map(|h| acad_of(&back, h)), [marked_own(), marked_own()]);
}

/// The mark alone, without a value of the object's own, leaves nothing behind.
#[test]
fn the_mark_alone_goes_without_a_trace() {
    use acadrust::objects::{DynamicBlockData, SolidHistoryOperation, SolidHistorySweep};
    let mut doc = CadDocument::with_version(DxfVersion::AC1018);
    let light = doc.add_entity(light()).unwrap();
    let mut object = DynamicBlockObject::new("ACSH_EXTRUSION_CLASS", "AcDbShExtrusion");
    let history = doc.allocate_handle();
    object.handle = history;
    object.owner = doc.header.named_objects_dict_handle;
    object.data = DynamicBlockData::SolidHistoryNode(SolidHistoryOperation::Extrusion(Box::<
        SolidHistorySweep,
    >::default()));
    doc.objects
        .insert(history, ObjectType::DynamicBlock(object));
    let mut old = through_dwg(&doc);
    assert_eq!([light, history].map(|h| acad_of(&old, h)), [mark(), mark()]);
    old.version = DxfVersion::AC1032;
    let back = through_dwg(&old);
    assert!(matches!(back.objects.get(&history), Some(ObjectType::DynamicBlock(_))));
    for handle in [light, history] {
        assert_eq!(acad_of(&back, handle), NONE);
    }
    let owner = |doc: &CadDocument| match doc.objects.get(&history) {
        Some(ObjectType::DynamicBlock(node)) => (node.owner, node.data.clone()),
        other => panic!("{other:?}"),
    };
    assert_eq!(owner(&back), owner(&old));
}
