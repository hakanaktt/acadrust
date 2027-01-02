//! From R2013 on AutoCAD names the major axis of an ellipse in a constraint
//! with an `AcDbAssocSimplePersSubentId`, which a DWG holds as class code 2.
//! Its three values go through a DWG and a DXF under that name.

use std::io::Cursor;

use acadrust::objects::{
    AssocGeomDependency, AssocPersistentSubentId, AssociativeData, AssociativeObject, ObjectType,
};
use acadrust::types::Handle;
use acadrust::{CadDocument, DwgReader, DwgWriter, DxfReader, DxfVersion, DxfWriter};

const SIMPLE: &str = "AcDbAssocSimplePersSubentId";
const VERSIONS: [DxfVersion; 2] = [DxfVersion::AC1027, DxfVersion::AC1032];

/// A drawing with a dependency on the axis, its id as given.
fn document(version: DxfVersion, class_name: &str, class_code: i32) -> (CadDocument, Handle) {
    let mut doc = CadDocument::with_version(version);
    let mut object = AssociativeObject::new("ACDBASSOCGEOMDEPENDENCY", "AcDbAssocGeomDependency");
    object.handle = doc.allocate_handle();
    object.owner = doc.header.named_objects_dict_handle;
    object.data = AssociativeData::GeomDependency(Box::new(AssocGeomDependency {
        enabled: true,
        persistent_subent: AssocPersistentSubentId {
            class_name: class_name.to_string(),
            class_code,
            values: vec![1, 6, -90],
            ..Default::default()
        },
        ..Default::default()
    }));
    let handle = object.handle;
    doc.objects.insert(handle, ObjectType::Associative(object));
    (doc, handle)
}

fn subent(doc: &CadDocument, handle: Handle) -> AssocPersistentSubentId {
    match doc.objects.get(&handle) {
        Some(ObjectType::Associative(object)) => match &object.data {
            AssociativeData::GeomDependency(value) => value.persistent_subent.clone(),
            other => panic!("not a dependency: {other:?}"),
        },
        other => panic!("not an associative object: {other:?}"),
    }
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

fn assert_axis(doc: &CadDocument, handle: Handle, what: &str) {
    let id = subent(doc, handle);
    assert_eq!(id.class_name, SIMPLE, "{what}: {id:?}");
    assert_eq!(id.class_code, 2, "{what}: {id:?}");
    assert_eq!(id.values, [1, 6, -90], "{what}: {id:?}");
    assert!(!id.dependent_on_compound_object, "{what}: {id:?}");
}

#[test]
fn the_class_has_the_code_2() {
    assert_eq!(AssocPersistentSubentId::code_for_class_name(SIMPLE), Some(2));
    assert_eq!(AssocPersistentSubentId::class_name_for_code(2), Some(SIMPLE));
}

/// The record as AutoCAD's DWG holds it: the code, no name.
#[test]
fn a_dwg_record_of_code_2_is_read_with_its_name_and_values() {
    for version in VERSIONS {
        let (doc, handle) = document(version, "", 2);
        assert_axis(&through_dwg(&doc), handle, &format!("{version:?}"));
    }
}

/// A DXF gives the name; the DWG written from it needs the code.
#[test]
fn a_named_id_goes_into_a_dwg_with_the_code() {
    for version in VERSIONS {
        let (doc, handle) = document(version, SIMPLE, 0);
        let from_dxf = through_dxf(&doc);
        assert_axis(&through_dwg(&from_dxf), handle, &format!("{version:?}"));
    }
}

#[test]
fn a_dwg_record_of_code_2_is_named_in_a_dxf() {
    for version in VERSIONS {
        let (doc, handle) = document(version, "", 2);
        assert_axis(&through_dxf(&through_dwg(&doc)), handle, &format!("{version:?}"));
    }
}

/// The class version in front of the axis's id is 1 from R2013 on and 0
/// before, as AutoCAD 2025 saves it. It does not open an older DWG with 1.
#[test]
fn the_class_version_follows_the_version_of_the_file() {
    let (old, new) = (DxfVersion::AC1024, DxfVersion::AC1032);
    for (from, to, given, wanted) in [
        (new, old, [1, 6, -90], [0, 6, -90]),
        (new, DxfVersion::AC1015, [1, 6, -90], [0, 6, -90]),
        (old, old, [0, 6, -90], [0, 6, -90]),
        (old, new, [0, 6, -90], [1, 6, -90]),
    ] {
        let (mut doc, handle) = document(from, SIMPLE, 2);
        if let Some(ObjectType::Associative(object)) = doc.objects.get_mut(&handle) {
            if let AssociativeData::GeomDependency(value) = &mut object.data {
                value.persistent_subent.values = given.to_vec();
            }
        }
        doc.version = to;
        for (kind, back) in [("DWG", through_dwg(&doc)), ("DXF", through_dxf(&doc))] {
            let id = subent(&back, handle);
            assert_eq!(id.values, wanted, "{kind} {from:?} to {to:?}: {id:?}");
        }
    }
}
