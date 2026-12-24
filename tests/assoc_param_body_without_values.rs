//! Before R2013 a surface action holds a parameter body
//! (`AcDbAssocParamBasedActionBody`). One without values ends at the count of
//! its values, as AutoCAD 2025 writes it for a trimmed surface.

use std::io::Cursor;

use acadrust::objects::{
    AssocParamBasedActionBody, AssocSurfaceActionBody, AssocSurfaceActionKind, AssocSurfaceBody,
    AssociativeData, AssociativeObject, ObjectType,
};
use acadrust::types::Handle;
use acadrust::{CadDocument, DwgReader, DwgWriter, DxfReader, DxfVersion, DxfWriter};

fn action(doc: &CadDocument) -> AssocSurfaceActionBody {
    let named = doc.header.named_objects_dict_handle;
    let mut value = AssocSurfaceActionBody {
        kind: AssocSurfaceActionKind::Trim,
        parameter_body: AssocParamBasedActionBody {
            dependencies: vec![named],
            ..Default::default()
        },
        surface_body: AssocSurfaceBody {
            dependency: named,
            is_semi_associative: true,
            marker: 83,
            ..Default::default()
        },
        distance: 113.0973355292326,
        ..Default::default()
    };
    value.action_body.version = 1;
    value.flags[0] = true;
    value
}

fn document(version: DxfVersion) -> (CadDocument, Handle) {
    let mut doc = CadDocument::with_version(version);
    let mut object = AssociativeObject::new(
        "ACDBASSOCTRIMSURFACEACTIONBODY",
        "AcDbAssocTrimSurfaceActionBody",
    );
    object.handle = doc.allocate_handle();
    object.owner = doc.header.named_objects_dict_handle;
    object.data = AssociativeData::SurfaceActionBody(Box::new(action(&doc)));
    let handle = object.handle;
    doc.objects.insert(handle, ObjectType::Associative(object));
    (doc, handle)
}

fn read(doc: &CadDocument, handle: Handle) -> &AssocSurfaceActionBody {
    match doc.objects.get(&handle) {
        Some(ObjectType::Associative(object)) => match &object.data {
            AssociativeData::SurfaceActionBody(value) => value,
            other => panic!("not a surface action: {other:?}"),
        },
        other => panic!("not an associative object: {other:?}"),
    }
}

#[test]
fn dxf_ends_the_parameter_body_at_its_count() {
    let (doc, handle) = document(DxfVersion::AC1024);
    let bytes = DxfWriter::new(&doc).write_to_vec().unwrap();
    let text = String::from_utf8(bytes.clone()).unwrap();
    let lines: Vec<&str> = text.lines().map(str::trim).collect();
    let at = lines
        .windows(2)
        .position(|pair| pair == ["100", "AcDbAssocParamBasedActionBody"])
        .expect("no parameter body");
    let codes: Vec<&str> = lines[at + 2..]
        .chunks(2)
        .map(|pair| pair[0])
        .take_while(|code| *code != "100")
        .collect();
    // version, minor, one parameter, marker, no values
    assert_eq!(codes, ["90", "90", "90", "360", "90", "90"]);
    let back = DxfReader::from_reader(Cursor::new(bytes))
        .unwrap()
        .read()
        .unwrap();
    assert_eq!(read(&back, handle), &action(&doc));
}

#[test]
fn an_older_dwg_keeps_every_value() {
    for version in [DxfVersion::AC1018, DxfVersion::AC1021, DxfVersion::AC1024] {
        let (doc, handle) = document(version);
        let bytes = DwgWriter::write_to_vec(&doc).unwrap();
        let back = DwgReader::from_stream(Cursor::new(bytes)).read().unwrap();
        assert_eq!(read(&back, handle), &action(&doc), "{version:?}");
    }
}
