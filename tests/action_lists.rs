//! Four kinds of associative action, made by hand with one parameter and one
//! value each, saved from R2018 to an older version. The lists have to be in
//! the file, or the save has to fail because of them: with an error that names
//! the object and what it cannot keep, where the same drawing with empty lists
//! is saved.

use acadrust::objects::{
    Assoc2dConstraintGroup, AssocAction, AssocEvalValue, AssocEvalVariant, AssocFaceActionParam,
    AssocNetwork, AssocValueParam, AssocValueParamVariable, AssocVariable, AssociativeData,
    AssociativeObject, ObjectType,
};
use acadrust::types::{DxfVersion, Handle};
use acadrust::{CadDocument, DwgReader, DwgWriter, DxfReader, DxfWriter};
use std::collections::BTreeMap;
use std::io::Cursor;

fn read_dwg(bytes: &[u8]) -> CadDocument {
    DwgReader::from_stream(Cursor::new(bytes)).read().unwrap()
}

/// `Err` is a save that failed; a file that cannot be read back is a panic.
fn through_dwg(doc: &CadDocument) -> Result<CadDocument, String> {
    let bytes = DwgWriter::write_to_vec(doc).map_err(|error| error.to_string())?;
    Ok(read_dwg(&bytes))
}

fn through_dxf(doc: &CadDocument) -> Result<CadDocument, String> {
    let bytes = DxfWriter::new(doc).write_to_vec().map_err(|error| error.to_string())?;
    Ok(DxfReader::from_reader(Cursor::new(bytes)).unwrap().read().unwrap())
}

fn insert(doc: &mut CadDocument, names: [&str; 2], handle: Handle, owner: Handle, data: AssociativeData) {
    let mut object = AssociativeObject::new(names[0], names[1]);
    (object.handle, object.owner, object.data) = (handle, owner, data);
    doc.objects.insert(handle, ObjectType::Associative(object));
}

const KINDS: [&str; 4] = ["constraint group", "network", "variable", "action without a body"];

/// A drawing with one action and the parameter that it owns.
fn drawing(kind: &str) -> (CadDocument, Handle, Handle) {
    let mut doc = CadDocument::with_version(DxfVersion::AC1032);
    let root = doc.header.named_objects_dict_handle;
    let handle = doc.allocate_handle();
    let parameter = doc.allocate_handle();
    let value = AssocEvalVariant { code: 40, value: AssocEvalValue::Real(7.5) };
    let action = AssocAction {
        class_version: 2,
        owned_parameters: vec![parameter],
        values: vec![AssocValueParam {
            class_version: 1,
            name: "width".to_string(),
            variables: vec![AssocValueParamVariable { value, ..Default::default() }],
            ..Default::default()
        }],
        ..Default::default()
    };
    let (names, data) = match kind {
        "constraint group" => (
            ["ACDBASSOC2DCONSTRAINTGROUP", "AcDbAssoc2dConstraintGroup"],
            AssociativeData::ConstraintGroup(Box::new(Assoc2dConstraintGroup { action, ..Default::default() })),
        ),
        "network" => (
            ["ACDBASSOCNETWORK", "AcDbAssocNetwork"],
            AssociativeData::Network(Box::new(AssocNetwork { action, ..Default::default() })),
        ),
        "variable" => (
            ["ACDBASSOCVARIABLE", "AcDbAssocVariable"],
            AssociativeData::Variable(Box::new(AssocVariable { action, ..Default::default() })),
        ),
        _ => (["ACDBASSOCACTION", "AcDbAssocAction"], AssociativeData::Action(action)),
    };
    insert(&mut doc, names, handle, root, data);
    let data = AssociativeData::FaceActionParam(AssocFaceActionParam::default());
    insert(&mut doc, ["ACDBASSOCFACEACTIONPARAM", "AcDbAssocFaceActionParam"], parameter, handle, data);
    (doc, handle, parameter)
}

fn action(object: &ObjectType) -> Option<(&'static str, &AssocAction)> {
    let ObjectType::Associative(object) = object else { return None };
    match &object.data {
        AssociativeData::ConstraintGroup(group) => Some((KINDS[0], &group.action)),
        AssociativeData::Network(network) => Some((KINDS[1], &network.action)),
        AssociativeData::Variable(variable) => Some((KINDS[2], &variable.action)),
        AssociativeData::Action(action) => Some((KINDS[3], action)),
        _ => None,
    }
}

/// The same drawing, with nothing in the lists of the action.
fn without_lists(doc: &CadDocument, handle: Handle) -> CadDocument {
    let mut doc = doc.clone();
    let Some(ObjectType::Associative(object)) = doc.objects.get_mut(&handle) else {
        panic!("missing action {handle}");
    };
    let action = match &mut object.data {
        AssociativeData::ConstraintGroup(group) => &mut group.action,
        AssociativeData::Network(network) => &mut network.action,
        AssociativeData::Variable(variable) => &mut variable.action,
        AssociativeData::Action(action) => action,
        other => panic!("not an action: {other:?}"),
    };
    action.owned_parameters.clear();
    action.values.clear();
    doc
}

fn action_at<'a>(doc: &'a CadDocument, handle: Handle, kind: &str) -> &'a AssocAction {
    let (found, action) = doc.objects.get(&handle).and_then(action).expect("the action is in the file");
    assert_eq!(found, kind);
    action
}

fn parameter_owner(doc: &CadDocument, parameter: Handle) -> Handle {
    let Some(ObjectType::Associative(object)) = doc.objects.get(&parameter) else {
        panic!("missing parameter {parameter}");
    };
    assert!(matches!(object.data, AssociativeData::FaceActionParam(_)));
    object.owner
}

fn check(save: fn(&CadDocument) -> Result<CadDocument, String>, target: DxfVersion) {
    let mut lost = Vec::new();
    println!("\nAC1032 -> {target:?}");
    for kind in KINDS {
        let (made, handle, parameter) = drawing(kind);
        let mut source = save(&made).expect("R2018 source save");
        let before = action_at(&source, handle, kind);
        assert_eq!(before.owned_parameters, [parameter], "the source, {kind}");
        let [value] = before.values.as_slice() else {
            panic!("expected one value parameter in the source, {kind}: {:?}", before.values);
        };
        assert_eq!(value.name, "width");
        let [variable] = value.variables.as_slice() else {
            panic!("expected one value variable in the source, {kind}");
        };
        assert_eq!(variable.value.value, AssocEvalValue::Real(7.5));
        assert_eq!(parameter_owner(&source, parameter), handle);
        source.version = target;
        let empty = save(&without_lists(&source, handle));
        let empty = empty.unwrap_or_else(|error| panic!("{kind}, with empty lists: {error}"));
        assert_eq!(empty.version, target, "{kind}: the format of the file with empty lists");
        action_at(&empty, handle, kind);
        let saved = match save(&source) {
            Ok(saved) => saved,
            Err(error) => {
                // The lists are the cause, since the save above went through.
                let named = error.contains(&handle.to_string());
                let said = error.contains("parameter") || error.contains("value");
                assert!(target < DxfVersion::AC1027 && named && said, "{kind}: unexpected refusal: {error}");
                println!("  {kind} {handle}: {error}");
                continue;
            }
        };
        assert_eq!(saved.version, target, "{kind}: the format of the file");
        let before = action_at(&source, handle, kind);
        let after = action_at(&saved, handle, kind);
        assert_eq!(parameter_owner(&saved, parameter), handle);
        println!(
            "  {kind} {handle}: owned parameters 1 -> {}, value parameters 1 -> {}; parameter {parameter} still owned by {handle}",
            after.owned_parameters.len(), after.values.len()
        );
        let same_values = after.values.len() == 1
            && after.values[0].name == before.values[0].name
            && after.values[0].variables.len() == 1
            && after.values[0].variables[0].value.value == before.values[0].variables[0].value.value;
        if after.owned_parameters != before.owned_parameters || !same_values {
            lost.push(kind);
        }
    }
    assert!(lost.is_empty(), "{target:?}: parameters or values lost from {lost:?}");
}

#[test]
fn dwg_ac1018() {
    check(through_dwg, DxfVersion::AC1018);
}

#[test]
fn dwg_ac1021() {
    check(through_dwg, DxfVersion::AC1021);
}

#[test]
fn dwg_ac1024() {
    check(through_dwg, DxfVersion::AC1024);
}

#[test]
fn dxf_ac1024() {
    check(through_dxf, DxfVersion::AC1024);
}

/// Passes: the later versions hold the lists.
#[test]
fn both_in_ac1027_and_ac1032() {
    for version in [DxfVersion::AC1027, DxfVersion::AC1032] {
        check(through_dwg, version);
        check(through_dxf, version);
    }
}

/// Passes. Saved by AutoCAD 2025: [actions, parameters, values] of each kind.
#[test]
fn the_lists_of_an_autocad_drawing_are_empty() {
    let doc = read_dwg(include_bytes!("fixtures/dynamic-blocks/constraints.dwg"));
    let mut found: BTreeMap<&str, [usize; 3]> = BTreeMap::new();
    for (kind, action) in doc.objects.values().filter_map(action) {
        let row = found.entry(kind).or_default();
        row[0] += 1;
        row[1] += action.owned_parameters.len();
        row[2] += action.values.len();
    }
    println!("\nconstraints.dwg: {found:?}");
    let expected = BTreeMap::from([(KINDS[0], [6, 0, 0]), (KINDS[1], [7, 0, 0]), (KINDS[2], [14, 0, 0])]);
    assert_eq!(found, expected);
}
