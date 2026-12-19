//! An associative annotation action body (dimension or multileader) starts
//! with its action body version in both layouts. Before R2013 the
//! `AcDbAssocParamBasedActionBody` follows (the action's parameters, an
//! empty-value marker and a dependency); from R2013 the annotation's version
//! and dependency follow. In DWG the 2010 format still holds the older
//! layout, and a DXF before R2013 holds the parameter-based subclass.

use std::io::Cursor;

use acadrust::objects::{
    AssocActionBody, AssocAnnotationActionBody, AssocAnnotationBase, AssocAnnotationKind,
    AssocParamBasedActionBody, AssociativeData, AssociativeObject, ObjectType,
};
use acadrust::types::Handle;
use acadrust::{CadDocument, DwgReader, DwgWriter, DxfReader, DxfVersion, DxfWriter};

const DXF_NAME: &str = "ACDBASSOCALIGNEDDIMACTIONBODY";
const CLASS: &str = "AcDbAssocAlignedDimActionBody";
/// The action body versions of the two layouts.
const OLDER_VERSION: i32 = 1;
const LATER_VERSION: i32 = 2;
/// The versions that hold the older layout, and those that hold the later one.
const OLDER: [DxfVersion; 3] = [DxfVersion::AC1015, DxfVersion::AC1018, DxfVersion::AC1024];
const LATER: [DxfVersion; 2] = [DxfVersion::AC1027, DxfVersion::AC1032];

/// A body's base made from the handles of a parameter and a dependency.
type Base = fn(Handle, Handle) -> AssocAnnotationBase;

/// A document at `version` holding one aligned dimension action body with
/// the base `base` gives, its handles naming objects the document has.
fn document(version: DxfVersion, base: Base) -> (CadDocument, Handle) {
    let mut doc = CadDocument::with_version(version);
    let mut held: Vec<Handle> = doc.objects.keys().copied().collect();
    held.sort();
    let (param, dependency) = (held[0], held[1]);
    let mut object = AssociativeObject::new(DXF_NAME, CLASS);
    object.handle = doc.allocate_handle();
    object.data = AssociativeData::AnnotationActionBody(Box::new(AssocAnnotationActionBody {
        kind: AssocAnnotationKind::AlignedDimension,
        annotation: base(param, dependency),
        dimension_node: param,
        ..AssocAnnotationActionBody::default()
    }));
    let handle = object.handle;
    doc.objects.insert(handle, ObjectType::Associative(object));
    doc.classes.update_defaults();
    (doc, handle)
}

/// The older layout: body version 1 and a parameter-based body naming one
/// parameter and a dependency.
fn older(param: Handle, dependency: Handle) -> AssocAnnotationBase {
    AssocAnnotationBase {
        action_body: AssocActionBody {
            version: OLDER_VERSION,
        },
        parameter_body: AssocParamBasedActionBody {
            dependencies: vec![param],
            dependency,
            ..AssocParamBasedActionBody::default()
        },
        ..AssocAnnotationBase::default()
    }
}

/// The later layout: body version 2, annotation version 0 and a dependency.
fn later(_: Handle, dependency: Handle) -> AssocAnnotationBase {
    AssocAnnotationBase {
        action_body: AssocActionBody {
            version: LATER_VERSION,
        },
        dependency,
        ..AssocAnnotationBase::default()
    }
}

fn body(doc: &CadDocument, handle: Handle) -> AssocAnnotationActionBody {
    match doc.objects.get(&handle) {
        Some(ObjectType::Associative(object)) => match &object.data {
            AssociativeData::AnnotationActionBody(body) => *(body.clone()),
            other => panic!("not an annotation action body: {other:?}"),
        },
        other => panic!("no associative object at {handle:?}: {other:?}"),
    }
}

fn dwg_roundtrip(doc: &CadDocument) -> CadDocument {
    let bytes = DwgWriter::write_to_vec(doc).expect("DWG write");
    DwgReader::from_stream(Cursor::new(bytes))
        .read()
        .expect("DWG read")
}

fn dxf(doc: &CadDocument) -> String {
    String::from_utf8(DxfWriter::new(doc).write_to_vec().expect("DXF write")).expect("ASCII DXF")
}

fn dxf_roundtrip(doc: &CadDocument) -> CadDocument {
    DxfReader::from_reader(Cursor::new(dxf(doc).into_bytes()))
        .expect("DXF open")
        .read()
        .expect("DXF read")
}

fn cases() -> impl Iterator<Item = (DxfVersion, Base)> {
    OLDER
        .into_iter()
        .map(|version| -> (DxfVersion, Base) { (version, older) })
        .chain(LATER.into_iter().map(|version| -> (DxfVersion, Base) { (version, later) }))
}

#[test]
fn annotation_body_reads_back_whole_from_dwg() {
    for (version, base) in cases() {
        let (doc, handle) = document(version, base);
        let read = dwg_roundtrip(&doc);
        assert_eq!(body(&read, handle), body(&doc, handle), "{version:?}");
    }
}

#[test]
fn annotation_body_reads_back_whole_from_dxf() {
    for (version, base) in cases() {
        let (doc, handle) = document(version, base);
        let read = dxf_roundtrip(&doc);
        assert_eq!(body(&read, handle), body(&doc, handle), "{version:?}");
    }
}

#[test]
fn an_older_dxf_holds_the_parameter_based_body() {
    for version in OLDER {
        let (doc, _) = document(version, older);
        assert!(
            dxf(&doc).contains("AcDbAssocParamBasedActionBody"),
            "{version:?}"
        );
    }
}

#[test]
fn a_later_dxf_has_no_parameter_based_body() {
    for version in LATER {
        let (doc, _) = document(version, later);
        assert!(
            !dxf(&doc).contains("AcDbAssocParamBasedActionBody"),
            "{version:?}"
        );
    }
}

#[test]
fn a_body_written_in_the_other_layout_keeps_its_version_and_dependency() {
    // An older body written to a 2018 DWG.
    let (mut doc, handle) = document(DxfVersion::AC1015, older);
    let dependency = body(&doc, handle).annotation.parameter_body.dependency;
    doc.version = DxfVersion::AC1032;
    let back = body(&dwg_roundtrip(&doc), handle).annotation;
    assert_eq!(
        (back.action_body.version, back.version, back.dependency),
        (OLDER_VERSION, 0, dependency),
        "2018 DWG"
    );

    // A later body written to a 2000 DXF.
    let (mut doc, handle) = document(DxfVersion::AC1032, later);
    let dependency = body(&doc, handle).annotation.dependency;
    doc.version = DxfVersion::AC1015;
    let back = body(&dxf_roundtrip(&doc), handle).annotation;
    assert_eq!(back.action_body.version, LATER_VERSION, "2000 DXF");
    assert_eq!(back.parameter_body.dependency, dependency, "2000 DXF");
}
