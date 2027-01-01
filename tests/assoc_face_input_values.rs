//! The faces an associative surface action works on: the parameter naming one
//! (`AcDbAssocFaceActionParam`, derived from `AcDbAssocAsmBodyActionParam`)
//! and the dependency holding its id (`AcDbAssocAsmBasedEntityPersSubentId`)
//! keep their values in a DXF and a DWG.

use std::io::Cursor;

use acadrust::objects::{
    AssocFaceActionParam, AssocGeomDependency, AssocPersistentSubentId, AssociativeData,
    AssociativeObject, ObjectType,
};
use acadrust::types::Handle;
use acadrust::{CadDocument, DwgReader, DwgWriter, DxfReader, DxfVersion, DxfWriter};

fn insert(doc: &mut CadDocument, names: (&str, &str), data: AssociativeData) -> Handle {
    let mut object = AssociativeObject::new(names.0, names.1);
    object.handle = doc.allocate_handle();
    object.owner = doc.header.named_objects_dict_handle;
    object.data = data;
    let handle = object.handle;
    doc.objects.insert(handle, ObjectType::Associative(object));
    handle
}

fn face(doc: &mut CadDocument) -> Handle {
    let mut value = AssocFaceActionParam {
        index: 1,
        ..Default::default()
    };
    value.single_dependency.action_param.name = "InputFace1".to_string();
    insert(
        doc,
        ("ACDBASSOCFACEACTIONPARAM", "AcDbAssocFaceActionParam"),
        AssociativeData::FaceActionParam(value),
    )
}

fn dependency(doc: &mut CadDocument) -> Handle {
    insert(
        doc,
        ("ACDBASSOCGEOMDEPENDENCY", "AcDbAssocGeomDependency"),
        AssociativeData::GeomDependency(Box::new(AssocGeomDependency {
            enabled: true,
            persistent_subent: AssocPersistentSubentId {
                class_name: "AcDbAssocAsmBasedEntityPersSubentId".to_string(),
                class_code: 5,
                values: vec![0, 1, 87],
                ..Default::default()
            },
            ..Default::default()
        })),
    )
}

fn data(doc: &CadDocument, handle: Handle) -> &AssociativeData {
    match doc.objects.get(&handle) {
        Some(ObjectType::Associative(object)) => &object.data,
        other => panic!("not an associative object: {other:?}"),
    }
}

fn through_dxf(doc: &CadDocument) -> (String, CadDocument) {
    let bytes = DxfWriter::new(doc).write_to_vec().unwrap();
    let text = String::from_utf8_lossy(&bytes).replace("\r\n", "\n");
    let back = DxfReader::from_reader(Cursor::new(bytes))
        .unwrap()
        .read()
        .unwrap();
    (text, back)
}

fn through_dwg(doc: &CadDocument) -> CadDocument {
    let bytes = DwgWriter::write_to_vec(doc).unwrap();
    DwgReader::from_stream(Cursor::new(bytes)).read().unwrap()
}

#[test]
fn a_face_parameter_has_the_body_section_in_dxf() {
    let mut doc = CadDocument::with_version(DxfVersion::AC1032);
    let handle = face(&mut doc);
    let (text, back) = through_dxf(&doc);
    // as AutoCAD writes it: the body parameter's version and flag, then the
    // face parameter's version and index
    let lines: Vec<&str> = text.lines().map(str::trim).collect();
    let at = lines
        .windows(2)
        .position(|pair| pair == ["100", "AcDbAssocAsmBodyActionParam"])
        .expect("no body section");
    assert_eq!(
        &lines[at + 2..at + 12],
        ["90", "0", "290", "0", "100", "AcDbAssocFaceActionParam", "90", "0", "90", "1"]
    );
    match data(&back, handle) {
        AssociativeData::FaceActionParam(value) => assert_eq!(value.index, 1),
        other => panic!("not a face parameter: {other:?}"),
    }
}

#[test]
fn a_face_dependency_keeps_its_ids() {
    let mut doc = CadDocument::with_version(DxfVersion::AC1032);
    let handle = dependency(&mut doc);
    let subent = |doc: &CadDocument| match data(doc, handle) {
        AssociativeData::GeomDependency(value) => value.persistent_subent.clone(),
        other => panic!("not a dependency: {other:?}"),
    };
    assert_eq!(subent(&through_dwg(&doc)), subent(&doc));
    assert_eq!(subent(&through_dxf(&doc).1), subent(&doc));
}

/// A DWG before R2013 names the class; its values follow. A face's id has
/// another class there, which AutoCAD changes when it saves another version.
#[test]
fn a_dependency_keeps_its_values_in_an_older_dwg() {
    let simple = ("AcDbAssocSimplePersSubentId", vec![0, -1001, 87]);
    let based = ("AcDbAssocAsmBasedEntityPersSubentId", vec![0, 1, 87]);
    let edge = ("AcDbAssocEdgePersSubentId", vec![0, 16, 17]);
    let (old, new) = (DxfVersion::AC1024, DxfVersion::AC1032);
    let mut wrong = Vec::new();
    for (from, given, to, wanted) in [
        (old, &simple, old, &simple),
        (old, &edge, old, &edge),
        (new, &based, old, &simple),
        (old, &simple, new, &based),
        (new, &edge, old, &edge),
    ] {
        let mut doc = CadDocument::with_version(from);
        let handle = dependency(&mut doc);
        if let Some(ObjectType::Associative(object)) = doc.objects.get_mut(&handle) {
            if let AssociativeData::GeomDependency(value) = &mut object.data {
                value.persistent_subent = AssocPersistentSubentId {
                    class_name: given.0.to_string(),
                    values: given.1.clone(),
                    ..Default::default()
                };
            }
        }
        doc.version = to;
        for (kind, back) in [("DWG", through_dwg(&doc)), ("DXF", through_dxf(&doc).1)] {
            let AssociativeData::GeomDependency(value) = data(&back, handle) else {
                panic!("not a dependency");
            };
            let subent = &value.persistent_subent;
            if (subent.class_name.as_str(), &subent.values) != (wanted.0, &wanted.1)
                || subent.dependent_on_compound_object
            {
                wrong.push(format!("{kind} {to:?} of {given:?}: {subent:?}"));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
