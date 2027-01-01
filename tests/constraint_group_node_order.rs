//! From R2013 on AutoCAD keeps the nodes of a constraint group by ascending id; before, in any order. AutoCAD 2025
//! hangs or crashes on an R2013 or later file whose nodes are in the order of an R2010 one.

use acadrust::objects::{
    Assoc2dConstraintGroup, AssocAction, AssocConstraintNode, AssocConstraintNodeData,
    AssociativeData, AssociativeObject, ObjectType,
};
use acadrust::types::DxfVersion;
use acadrust::{CadDocument, DwgReader, DwgWriter, DxfReader, DxfWriter};
use std::io::Cursor;

/// Nodes 1 to 9 as an R2010 drawing lists them.
const OLDER: [i32; 9] = [8, 1, 9, 2, 3, 4, 5, 6, 7];
const SORTED: [i32; 9] = [1, 2, 3, 4, 5, 6, 7, 8, 9];

fn node(id: i32) -> AssocConstraintNode {
    AssocConstraintNode {
        node_id: id,
        // Two classes, so that the class list is used too.
        class_name: ["AcFixedConstraint", "AcEqualLengthConstraint"][id as usize % 2].to_string(),
        // Each node has a connection of its own, to see that it keeps it.
        connections: vec![id + 100],
        data: AssocConstraintNodeData::Geometrical {
            owner_id: 0,
            is_implied: false,
            is_active: true,
        },
        ..Default::default()
    }
}

fn drawing(version: DxfVersion) -> CadDocument {
    let mut document = CadDocument::with_version(version);
    let handle = document.allocate_handle();
    let mut nodes = vec![AssocConstraintNode::default()];
    nodes.extend(OLDER.map(node));
    let mut object =
        AssociativeObject::new("ACDBASSOC2DCONSTRAINTGROUP", "AcDbAssoc2dConstraintGroup");
    object.handle = handle;
    object.owner = document.header.named_objects_dict_handle;
    object.data = AssociativeData::ConstraintGroup(Box::new(Assoc2dConstraintGroup {
        action: AssocAction {
            class_version: 1,
            ..Default::default()
        },
        version: 2,
        next_node_id: 10,
        nodes,
        ..Default::default()
    }));
    document
        .objects
        .insert(handle, ObjectType::Associative(object));
    document
}

/// The ids of the group's nodes in the order of the file, the root left out.
fn ids(document: &CadDocument) -> Vec<i32> {
    let group = document
        .objects
        .values()
        .find_map(|object| match object {
            ObjectType::Associative(AssociativeObject {
                data: AssociativeData::ConstraintGroup(group),
                ..
            }) => Some(group),
            _ => None,
        })
        .expect("the constraint group");
    let nodes: Vec<_> = group
        .nodes
        .iter()
        .filter(|node| !node.class_name.is_empty())
        .collect();
    for found in &nodes {
        let wanted = node(found.node_id);
        assert_eq!(found.class_name, wanted.class_name);
        assert_eq!(found.connections, wanted.connections);
    }
    nodes.iter().map(|node| node.node_id).collect()
}

fn through_dwg(document: &CadDocument) -> CadDocument {
    let bytes = DwgWriter::write_to_vec(document).unwrap();
    DwgReader::from_stream(Cursor::new(bytes)).read().unwrap()
}

fn through_dxf(document: &CadDocument) -> CadDocument {
    let bytes = DxfWriter::new(document).write_to_vec().unwrap();
    DxfReader::from_reader(Cursor::new(bytes))
        .unwrap()
        .read()
        .unwrap()
}

#[test]
fn an_r2010_dwg_saved_as_a_later_one_has_the_nodes_by_id() {
    for version in [DxfVersion::AC1027, DxfVersion::AC1032] {
        let mut read = through_dwg(&drawing(DxfVersion::AC1024));
        read.version = version;
        assert_eq!(ids(&through_dwg(&read)), SORTED, "{version:?}");
    }
}

#[test]
fn an_r2010_dwg_saved_as_a_later_dxf_has_the_nodes_by_id() {
    for version in [DxfVersion::AC1027, DxfVersion::AC1032] {
        let mut read = through_dwg(&drawing(DxfVersion::AC1024));
        read.version = version;
        assert_eq!(ids(&through_dxf(&read)), SORTED, "{version:?}");
    }
}

/// An R2010 file keeps the order it had.
#[test]
fn an_r2010_file_keeps_its_order() {
    let document = drawing(DxfVersion::AC1024);
    assert_eq!(ids(&through_dwg(&document)), OLDER);
    assert_eq!(ids(&through_dxf(&document)), OLDER);
}
