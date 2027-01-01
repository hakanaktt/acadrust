//! The action of a fillet surface (`AcDbAssocFilletSurfaceActionBody`) derives
//! from the surface action body itself, as the offset one does: AutoCAD writes
//! no `AcDbAssocPathBasedSurfaceActionBody` section for it in a DXF, and no
//! path status in a DWG. Reading one ran off the end of the record.

use std::io::Cursor;

use acadrust::objects::{
    AssocActionBody, AssocSurfaceActionBody, AssocSurfaceActionKind, AssocSurfaceBody,
    AssociativeData, AssociativeObject, ObjectType,
};
use acadrust::types::{Handle, Vector2};
use acadrust::{CadDocument, DwgReader, DwgWriter, DxfReader, DxfVersion, DxfWriter};

fn fillet() -> AssocSurfaceActionBody {
    AssocSurfaceActionBody {
        kind: AssocSurfaceActionKind::Fillet,
        action_body: AssocActionBody { version: 2 },
        surface_body: AssocSurfaceBody {
            marker: 89,
            is_semi_associative: true,
            ..Default::default()
        },
        status: 3,
        first_point: Vector2::new(-5.5, -5.25),
        second_point: Vector2::new(10.0, 16.0),
        ..Default::default()
    }
}

fn document() -> (CadDocument, Handle) {
    let mut doc = CadDocument::with_version(DxfVersion::AC1032);
    let mut object = AssociativeObject::new(
        "ACDBASSOCFILLETSURFACEACTIONBODY",
        "AcDbAssocFilletSurfaceActionBody",
    );
    object.handle = doc.allocate_handle();
    object.owner = doc.header.named_objects_dict_handle;
    object.data = AssociativeData::SurfaceActionBody(Box::new(fillet()));
    let handle = object.handle;
    doc.objects.insert(handle, ObjectType::Associative(object));
    (doc, handle)
}

fn action(doc: &CadDocument, handle: Handle) -> AssocSurfaceActionBody {
    match doc.objects.get(&handle) {
        Some(ObjectType::Associative(object)) => match &object.data {
            AssociativeData::SurfaceActionBody(value) => (**value).clone(),
            other => panic!("not a surface action: {other:?}"),
        },
        other => panic!("the action was not read: {other:?}"),
    }
}

#[test]
fn dxf_has_no_path_based_section() {
    let (doc, handle) = document();
    let bytes = DxfWriter::new(&doc).write_to_vec().unwrap();
    let text = String::from_utf8_lossy(&bytes);
    assert!(text.contains("AcDbAssocFilletSurfaceActionBody"));
    assert!(!text.contains("AcDbAssocPathBasedSurfaceActionBody"));

    let back = DxfReader::from_reader(Cursor::new(bytes))
        .unwrap()
        .read()
        .unwrap();
    assert_eq!(action(&back, handle), fillet());
}

#[test]
fn dwg_keeps_every_value() {
    let (doc, handle) = document();
    let bytes = DwgWriter::write_to_vec(&doc).unwrap();
    let back = DwgReader::from_stream(Cursor::new(bytes)).read().unwrap();
    assert_eq!(action(&back, handle), fillet());
}
