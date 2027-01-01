//! An action parameter (`AcDbAssocActionParam`, the base of an associative
//! array's vertex parameters among others) starts with a word that is 0
//! before R2013 and 1 from R2013 on. A DWG holds the word of the version it
//! is written in, whatever version the parameter was read from: AutoCAD 2027
//! refuses a whole R2013 or R2018 drawing whose array parameters hold 0.

use std::io::Cursor;

use acadrust::objects::{
    AssocAction, AssocActionBody, AssocActionParam, AssocArrayActionBody, AssocCompoundActionParam,
    AssocEvalValue, AssocEvalVariant, AssocParamBasedActionBody, AssocPathActionParam,
    AssocSingleDependencyActionParam, AssocValueParam, AssocValueParamVariable,
    AssocVertexActionParam, AssociativeData, AssociativeObject, ObjectType,
};
use acadrust::types::{Handle, Vector3};
use acadrust::{CadDocument, DwgReader, DwgWriter, DxfVersion};

const NAME: &str = "BaseNormal";
/// Each version written, with the word its parameters hold.
const MARKERS: [(DxfVersion, i16); 3] = [
    (DxfVersion::AC1024, 0),
    (DxfVersion::AC1027, 1),
    (DxfVersion::AC1032, 1),
];

fn param(is_r2013: i16) -> AssocActionParam {
    AssocActionParam {
        is_r2013,
        version: 0,
        name: NAME.to_string(),
    }
}

fn vertex(is_r2013: i16) -> AssociativeData {
    AssociativeData::VertexActionParam(AssocVertexActionParam {
        single_dependency: AssocSingleDependencyActionParam {
            action_param: param(is_r2013),
            ..Default::default()
        },
        point: Vector3::new(0.0, 0.0, 1.0),
    })
}

fn insert(
    doc: &mut CadDocument,
    handle: Handle,
    owner: Handle,
    names: (&str, &str),
    data: AssociativeData,
) {
    let mut object = AssociativeObject::new(names.0, names.1);
    object.handle = handle;
    object.owner = owner;
    object.data = data;
    doc.objects.insert(handle, ObjectType::Associative(object));
}

/// A document holding an array as a file before R2013 does: an action and a
/// body of class version 1, the body holding the array's values and its
/// vertex parameter. Returns the handles of the action and the parameter.
fn older_array(version: DxfVersion) -> (CadDocument, Handle, Handle) {
    let mut doc = CadDocument::with_version(version);
    let root = doc.header.named_objects_dict_handle;
    let action = doc.allocate_handle();
    let body = doc.allocate_handle();
    let vertex_param = doc.allocate_handle();
    insert(
        &mut doc,
        action,
        root,
        ("ACDBASSOCACTION", "AcDbAssocAction"),
        AssociativeData::Action(AssocAction {
            class_version: 1,
            action_body: body,
            ..Default::default()
        }),
    );
    let rows = AssocValueParam {
        name: "Rows".to_string(),
        variables: vec![AssocValueParamVariable {
            value: AssocEvalVariant {
                code: 90,
                value: AssocEvalValue::Long(4),
            },
            handle: Handle::NULL,
        }],
        ..Default::default()
    };
    insert(
        &mut doc,
        body,
        action,
        ("ACDBASSOCARRAYACTIONBODY", "AcDbAssocArrayActionBody"),
        AssociativeData::ArrayActionBody(Box::new(AssocArrayActionBody {
            action_body: AssocActionBody { version: 1 },
            parameter_body: AssocParamBasedActionBody {
                dependencies: vec![vertex_param],
                values: vec![rows],
                ..Default::default()
            },
            version: 1,
            parameter_block: "AcDbAssocArrayRectangularParameters".to_string(),
            item_class: "AcDbAssocArrayItem".to_string(),
            ..Default::default()
        })),
    );
    insert(
        &mut doc,
        vertex_param,
        body,
        ("ACDBASSOCVERTEXACTIONPARAM", "AcDbAssocVertexActionParam"),
        vertex(0),
    );
    doc.classes.update_defaults();
    (doc, action, vertex_param)
}

/// A document holding one parameter alone.
fn single(
    version: DxfVersion,
    names: (&str, &str),
    data: AssociativeData,
) -> (CadDocument, Handle) {
    let mut doc = CadDocument::with_version(version);
    let root = doc.header.named_objects_dict_handle;
    let handle = doc.allocate_handle();
    insert(&mut doc, handle, root, names, data);
    doc.classes.update_defaults();
    (doc, handle)
}

fn dwg_roundtrip(doc: &CadDocument) -> CadDocument {
    let bytes = DwgWriter::write_to_vec(doc).expect("write DWG");
    DwgReader::from_stream(Cursor::new(bytes))
        .read()
        .expect("read DWG")
}

fn data(doc: &CadDocument, handle: Handle) -> &AssociativeData {
    match doc.objects.get(&handle) {
        Some(ObjectType::Associative(object)) => &object.data,
        other => panic!("no associative object: {other:?}"),
    }
}

#[test]
fn an_older_array_parameter_takes_the_marker_of_the_written_version() {
    for (version, marker) in MARKERS {
        let (doc, action, vertex_param) = older_array(version);
        let read = dwg_roundtrip(&doc);
        assert_eq!(data(&read, vertex_param), &vertex(marker), "{version:?}");
        // The rest of the array is in the written version's layout too.
        let AssociativeData::Action(action) = data(&read, action) else {
            panic!("no action");
        };
        let owned = if marker == 0 {
            Vec::new()
        } else {
            vec![vertex_param]
        };
        assert_eq!(action.owned_parameters, owned, "{version:?}");
    }
}

#[test]
fn other_older_action_parameters_take_the_marker_of_the_written_version() {
    let object = |is_r2013| {
        AssociativeData::ObjectActionParam(AssocSingleDependencyActionParam {
            action_param: param(is_r2013),
            ..Default::default()
        })
    };
    let path = |is_r2013| {
        AssociativeData::PathActionParam(AssocPathActionParam {
            compound: AssocCompoundActionParam {
                action_param: param(is_r2013),
                ..Default::default()
            },
            version: 0,
        })
    };
    for (version, marker) in MARKERS {
        let names = ("ACDBASSOCOBJECTACTIONPARAM", "AcDbAssocObjectActionParam");
        let (doc, handle) = single(version, names, object(0));
        let read = dwg_roundtrip(&doc);
        assert_eq!(data(&read, handle), &object(marker), "{version:?}");

        let names = ("ACDBASSOCPATHACTIONPARAM", "AcDbAssocPathActionParam");
        let (doc, handle) = single(version, names, path(0));
        let read = dwg_roundtrip(&doc);
        assert_eq!(data(&read, handle), &path(marker), "{version:?}");
    }
}

#[test]
fn a_later_parameter_keeps_its_marker_through_an_older_file() {
    let names = ("ACDBASSOCVERTEXACTIONPARAM", "AcDbAssocVertexActionParam");
    for later in [DxfVersion::AC1027, DxfVersion::AC1032] {
        let (mut doc, handle) = single(later, names, vertex(1));
        assert_eq!(data(&dwg_roundtrip(&doc), handle), &vertex(1), "{later:?}");

        doc.version = DxfVersion::AC1024;
        let mut older = dwg_roundtrip(&doc);
        assert_eq!(data(&older, handle), &vertex(0), "AC1024");

        older.version = later;
        let back = dwg_roundtrip(&older);
        assert_eq!(data(&back, handle), &vertex(1), "back to {later:?}");
    }
}
