//! AutoCAD 2025 refuses a DXF with a dynamic block that has constraint parameters or a block table: it takes the
//! value set of a constraint parameter in groups 141 to 144 only, and no subclass marker for the grip of a block
//! table or the proxy node of a block reference.

use acadrust::objects::{
    BlockAngularConstraintParameter, BlockDistanceConstraintParameter, BlockEvalExpression,
    BlockGrip, BlockLinearConstraintParameter, BlockParameterValueSet, DynamicBlockData,
    DynamicBlockObject, ObjectType,
};
use acadrust::types::{DxfVersion, Handle};
use acadrust::{CadDocument, DxfReader, DxfWriter};
use std::io::Cursor;

fn values() -> BlockParameterValueSet {
    BlockParameterValueSet {
        description: "sizes".into(),
        flags: 8,
        minimum: 1.0,
        maximum: 9.0,
        increment: 0.5,
        values: vec![600.0, 700.0],
    }
}

fn dxf(name: &str, class: &str, data: DynamicBlockData) -> (Handle, String) {
    let mut document = CadDocument::with_version(DxfVersion::AC1032);
    let handle = document.allocate_handle();
    let mut object = DynamicBlockObject::new(name, class);
    object.handle = handle;
    object.owner = document.header.named_objects_dict_handle;
    object.data = data;
    document
        .objects
        .insert(handle, ObjectType::DynamicBlock(object));
    let bytes = DxfWriter::new(&document).write_to_vec().unwrap();
    (handle, String::from_utf8(bytes).unwrap())
}

/// The groups of the record `name` in the OBJECTS section.
fn record(dxf: &str, name: &str) -> Vec<(i32, String)> {
    let mut lines = dxf.lines();
    let mut pairs = Vec::new();
    while let (Some(code), Some(value)) = (lines.next(), lines.next()) {
        pairs.push((code.trim().parse::<i32>().unwrap(), value.to_string()));
    }
    let start = pairs
        .iter()
        .position(|pair| pair.0 == 0 && pair.1 == name)
        .expect("the record");
    let rest = &pairs[start + 1..];
    let end = rest.iter().position(|pair| pair.0 == 0).unwrap();
    rest[..end].to_vec()
}

fn read(dxf: &str, handle: Handle) -> DynamicBlockData {
    let document = DxfReader::from_reader(Cursor::new(dxf.as_bytes().to_vec()))
        .unwrap()
        .read()
        .unwrap();
    match document.objects.get(&handle) {
        Some(ObjectType::DynamicBlock(object)) => object.data.clone(),
        other => panic!("the object is lost: {other:?}"),
    }
}

fn value_set(data: &DynamicBlockData) -> &BlockParameterValueSet {
    match data {
        DynamicBlockData::AngularConstraintParameter(value) => &value.value_set,
        DynamicBlockData::DiametricConstraintParameter(value)
        | DynamicBlockData::RadialConstraintParameter(value) => &value.value_set,
        DynamicBlockData::AlignedConstraintParameter(value)
        | DynamicBlockData::HorizontalConstraintParameter(value)
        | DynamicBlockData::VerticalConstraintParameter(value) => &value.value_set,
        other => panic!("not a constraint parameter: {other:?}"),
    }
}

fn constraint_parameters() -> Vec<(&'static str, &'static str, DynamicBlockData)> {
    let linear = || {
        Box::new(BlockLinearConstraintParameter {
            value_set: values(),
            ..Default::default()
        })
    };
    let distance = || {
        Box::new(BlockDistanceConstraintParameter {
            value_set: values(),
            ..Default::default()
        })
    };
    let angular = Box::new(BlockAngularConstraintParameter {
        value_set: values(),
        ..Default::default()
    });
    vec![
        (
            "BLOCKALIGNEDCONSTRAINTPARAMETER",
            "AcDbBlockAlignedConstraintParameter",
            DynamicBlockData::AlignedConstraintParameter(linear()),
        ),
        (
            "BLOCKHORIZONTALCONSTRAINTPARAMETER",
            "AcDbBlockHorizontalConstraintParameter",
            DynamicBlockData::HorizontalConstraintParameter(linear()),
        ),
        (
            "BLOCKVERTICALCONSTRAINTPARAMETER",
            "AcDbBlockVerticalConstraintParameter",
            DynamicBlockData::VerticalConstraintParameter(linear()),
        ),
        (
            "BLOCKANGULARCONSTRAINTPARAMETER",
            "AcDbBlockAngularConstraintParameter",
            DynamicBlockData::AngularConstraintParameter(angular),
        ),
        (
            "BLOCKDIAMETRICCONSTRAINTPARAMETER",
            "AcDbBlockDiametricConstraintParameter",
            DynamicBlockData::DiametricConstraintParameter(distance()),
        ),
        (
            "BLOCKRADIALCONSTRAINTPARAMETER",
            "AcDbBlockRadialConstraintParameter",
            DynamicBlockData::RadialConstraintParameter(distance()),
        ),
    ]
}

#[test]
fn the_value_set_of_a_constraint_parameter_is_in_141_to_144() {
    for (name, class, data) in constraint_parameters() {
        let (handle, text) = dxf(name, class, data);
        let found: Vec<(i32, f64)> = record(&text, name)
            .into_iter()
            .filter(|pair| (125..=149).contains(&pair.0) && pair.0 != 140)
            .map(|pair| (pair.0, pair.1.trim().parse().unwrap()))
            .collect();
        let wanted = [
            (141, 1.0),
            (142, 9.0),
            (143, 0.5),
            (144, 600.0),
            (144, 700.0),
        ];
        assert_eq!(found, wanted, "{name}");
        assert_eq!(value_set(&read(&text, handle)), &values(), "{name}");
    }
}

/// Files written with the groups 128 to 131 before are still read whole.
#[test]
fn a_value_set_in_the_former_groups_is_read() {
    for (name, class, data) in constraint_parameters() {
        let (handle, text) = dxf(name, class, data);
        let lines: Vec<&str> = text.lines().collect();
        let start = lines.iter().position(|line| *line == name).unwrap();
        // The code lines are every second one from the record's name on.
        let mut older: Vec<String> = lines.iter().map(|line| line.to_string()).collect();
        for index in (start + 1..lines.len()).step_by(2) {
            match lines[index].trim() {
                "0" => break,
                "141" => older[index] = "128".into(),
                "142" => older[index] = "129".into(),
                "143" => older[index] = "130".into(),
                "144" => older[index] = "131".into(),
                _ => {}
            }
        }
        older.push(String::new());
        let back = read(&older.join("\r\n"), handle);
        assert_eq!(value_set(&back), &values(), "{name}");
    }
}

#[test]
fn a_block_tables_grip_and_a_proxy_node_have_no_marker_of_their_own() {
    let markers = |name: &str, class: &str, data: DynamicBlockData| -> Vec<String> {
        let (_, text) = dxf(name, class, data);
        record(&text, name)
            .into_iter()
            .filter(|pair| pair.0 == 100)
            .map(|pair| pair.1)
            .collect()
    };
    let grip = DynamicBlockData::PropertiesTableGrip(BlockGrip::default());
    assert_eq!(
        markers(
            "BLOCKPROPERTIESTABLEGRIP",
            "AcDbBlockPropertiesTableGrip",
            grip
        ),
        ["AcDbEvalExpr", "AcDbBlockElement", "AcDbBlockGrip"]
    );
    let node = DynamicBlockData::ProxyNode(BlockEvalExpression::default());
    assert_eq!(
        markers(
            "ACDB_DYNAMICBLOCKPROXYNODE",
            "AcDbDynamicBlockProxyNode",
            node
        ),
        ["AcDbEvalExpr"]
    );
}
