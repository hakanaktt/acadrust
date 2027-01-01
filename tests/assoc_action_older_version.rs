//! Before R2013 an associative action is class version 1 and its body, version 1 too, holds the action's parameters
//! and owns them; from then on both are version 2 and the action holds them. AutoCAD 2025 refuses a 2010 or 2007 DWG
//! with the later form. An array was converted already; this is a surface's action.

use acadrust::objects::{
    AssocAction, AssocFaceActionParam, AssocSurfaceActionBody, AssocSurfaceActionKind,
    AssociativeData, AssociativeObject, ObjectType,
};
use acadrust::types::{DxfVersion, Handle};
use acadrust::{CadDocument, DwgReader, DwgWriter, DxfReader, DxfWriter};
use std::io::Cursor;

struct Handles {
    action: Handle,
    body: Handle,
    parameter: Handle,
}

fn insert(
    doc: &mut CadDocument,
    names: (&str, &str),
    handle: Handle,
    owner: Handle,
    data: AssociativeData,
) {
    let mut object = AssociativeObject::new(names.0, names.1);
    (object.handle, object.owner, object.data) = (handle, owner, data);
    doc.objects.insert(handle, ObjectType::Associative(object));
}

/// A trim's action with one parameter, as an R2018 drawing holds it.
fn modern() -> (CadDocument, Handles) {
    let mut doc = CadDocument::with_version(DxfVersion::AC1032);
    let named = doc.header.named_objects_dict_handle;
    let h = Handles {
        action: doc.allocate_handle(),
        body: doc.allocate_handle(),
        parameter: doc.allocate_handle(),
    };
    let action = AssocAction {
        class_version: 2,
        action_body: h.body,
        action_index: 1,
        owned_parameters: vec![h.parameter],
        ..Default::default()
    };
    insert(
        &mut doc,
        ("ACDBASSOCACTION", "AcDbAssocAction"),
        h.action,
        named,
        AssociativeData::Action(action),
    );
    let mut body = AssocSurfaceActionBody {
        kind: AssocSurfaceActionKind::Trim,
        ..Default::default()
    };
    body.action_body.version = 2;
    insert(
        &mut doc,
        (
            "ACDBASSOCTRIMSURFACEACTIONBODY",
            "AcDbAssocTrimSurfaceActionBody",
        ),
        h.body,
        h.action,
        AssociativeData::SurfaceActionBody(Box::new(body)),
    );
    let mut parameter = AssocFaceActionParam::default();
    parameter.single_dependency.action_param.name = "InputFace1".to_string();
    insert(
        &mut doc,
        ("ACDBASSOCFACEACTIONPARAM", "AcDbAssocFaceActionParam"),
        h.parameter,
        h.action,
        AssociativeData::FaceActionParam(parameter),
    );
    (doc, h)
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

fn object(doc: &CadDocument, handle: Handle) -> &AssociativeObject {
    match doc.objects.get(&handle) {
        Some(ObjectType::Associative(object)) => object,
        other => panic!("not an associative object: {other:?}"),
    }
}

/// The versions of the action and its body, the parameters each holds and the parameter's owner.
fn form(doc: &CadDocument, h: &Handles) -> (i16, Vec<Handle>, i32, Vec<Handle>, Handle) {
    let AssociativeData::Action(action) = &object(doc, h.action).data else {
        panic!("the action");
    };
    let AssociativeData::SurfaceActionBody(body) = &object(doc, h.body).data else {
        panic!("the body");
    };
    (
        action.class_version,
        action.owned_parameters.clone(),
        body.action_body.version,
        body.parameter_body.dependencies.clone(),
        object(doc, h.parameter).owner,
    )
}

#[test]
fn an_older_dwg_has_the_older_form() {
    for version in [DxfVersion::AC1018, DxfVersion::AC1021, DxfVersion::AC1024] {
        let (mut doc, h) = modern();
        doc.version = version;
        let back = through_dwg(&doc);
        let older = (1, vec![], 1, vec![h.parameter], h.body);
        assert_eq!(form(&back, &h), older, "{version:?}");
    }
}

#[test]
fn an_older_dxf_has_it_too() {
    let (mut doc, h) = modern();
    doc.version = DxfVersion::AC1024;
    let back = through_dxf(&doc);
    assert_eq!(form(&back, &h), (1, vec![], 1, vec![h.parameter], h.body));
}

/// An older drawing saved as a new one.
#[test]
fn and_back_again() {
    let (mut doc, h) = modern();
    doc.version = DxfVersion::AC1024;
    let mut older = through_dwg(&doc);
    older.version = DxfVersion::AC1032;
    let back = through_dwg(&older);
    let newer = (2, vec![h.parameter], 2, vec![], h.action);
    assert_eq!(form(&back, &h), newer);
}

#[test]
fn a_new_drawing_keeps_the_later_form() {
    let (doc, h) = modern();
    let newer = (2, vec![h.parameter], 2, vec![], h.action);
    assert_eq!(form(&through_dwg(&doc), &h), newer);
}
