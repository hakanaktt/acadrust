//! A lookup property of a dynamic block reference with no saved evaluation
//! cache shows the table row whose input columns equal the definition values
//! of the parameters, as AutoCAD does, and not the unmatched name.

use acadrust::entities::Insert;
use acadrust::objects::{
    BlockEvalValue, BlockEvaluationGraph, BlockEvaluationNode, BlockLinearParameter,
    BlockLookupAction, BlockLookupColumn, BlockLookupParameter, DynamicBlockData,
    DynamicBlockObject, ObjectType,
};
use acadrust::tables::BlockRecord;
use acadrust::types::Vector3;
use acadrust::{CadDocument, EntityType, Handle};

const LINEAR: i32 = 10;
const LOOKUP: i32 = 20;
const ACTION: i32 = 30;

fn add_object(doc: &mut CadDocument, owner: Handle, name: &str, data: DynamicBlockData) -> Handle {
    let handle = doc.allocate_handle();
    let mut object = DynamicBlockObject::new(name, name);
    object.handle = handle;
    object.owner = owner;
    object.data = data;
    doc.objects.insert(handle, ObjectType::DynamicBlock(object));
    handle
}

/// Block "Nut" with a linear parameter (distance `width`, node 10), a lookup
/// parameter (node 20) and a lookup action whose table maps the distance to a
/// size name: 10 -> M10, 12 -> M12.
fn lookup_block(width: f64) -> (CadDocument, Handle) {
    let mut doc = CadDocument::new();
    let mut record = BlockRecord::new("Nut");
    record.handle = doc.allocate_handle();
    let definition = record.handle;
    doc.block_records.add(record).unwrap();
    let dictionary = doc.ensure_extension_dictionary(definition);

    let mut linear = BlockLinearParameter::default();
    linear.parameter.parameter.element.eval.node_id = LINEAR;
    linear.parameter.definition_end_point = Vector3::new(width, 0.0, 0.0);
    linear.distance_name = "Width".into();
    let linear = add_object(
        &mut doc,
        dictionary,
        "BLOCKLINEARPARAMETER",
        DynamicBlockData::LinearParameter(Box::new(linear)),
    );

    let mut lookup = BlockLookupParameter::default();
    lookup.parameter.parameter.element.eval.node_id = LOOKUP;
    lookup.index = ACTION;
    lookup.lookup_name = "Size".into();
    let lookup = add_object(
        &mut doc,
        dictionary,
        "BLOCKLOOKUPPARAMETER",
        DynamicBlockData::LookupParameter(Box::new(lookup)),
    );

    let mut action = BlockLookupAction::default();
    action.action.element.eval.node_id = ACTION;
    action.row_count = 2;
    action.column_count = 2;
    action.expressions = ["10", "M10", "12", "M12"].map(String::from).to_vec();
    action.columns = vec![
        BlockLookupColumn {
            node_id: LINEAR,
            lookup_property: false,
            writable: true,
            ..Default::default()
        },
        BlockLookupColumn {
            node_id: LOOKUP,
            lookup_property: true,
            unmatched_name: "Custom".into(),
            writable: true,
            ..Default::default()
        },
    ];
    let action = add_object(
        &mut doc,
        dictionary,
        "BLOCKLOOKUPACTION",
        DynamicBlockData::LookupAction(Box::new(action)),
    );

    let graph = BlockEvaluationGraph {
        nodes: [linear, lookup, action]
            .into_iter()
            .enumerate()
            .map(|(i, expression)| BlockEvaluationNode {
                id: i as i32,
                expression,
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    };
    let graph = add_object(
        &mut doc,
        dictionary,
        "ACAD_EVALUATION_GRAPH",
        DynamicBlockData::EvaluationGraph(graph),
    );
    let ObjectType::Dictionary(d) = doc.objects.get_mut(&dictionary).unwrap() else {
        panic!()
    };
    d.entries.push(("ACAD_ENHANCEDBLOCK".into(), graph));
    assert!(doc.is_dynamic_block(definition));
    (doc, definition)
}

fn size(doc: &CadDocument, definition: Handle, insert: Option<Handle>) -> BlockEvalValue {
    doc.dynamic_block_properties(definition, insert)
        .unwrap()
        .into_iter()
        .find(|p| p.name == "Size")
        .expect("Size property")
        .value
}

#[test]
fn definition_values_select_the_table_row_without_a_cache() {
    let (mut doc, definition) = lookup_block(10.0);
    let insert = doc
        .add_entity(EntityType::Insert(Box::new(Insert::new("Nut", Vector3::ZERO))))
        .unwrap();
    assert_eq!(
        size(&doc, definition, None),
        BlockEvalValue::Text("M10".into())
    );
    assert_eq!(
        size(&doc, definition, Some(insert)),
        BlockEvalValue::Text("M10".into())
    );
}

#[test]
fn other_definition_values_select_their_own_row() {
    let (doc, definition) = lookup_block(12.0);
    assert_eq!(
        size(&doc, definition, None),
        BlockEvalValue::Text("M12".into())
    );
}

#[test]
fn no_matching_row_is_the_unmatched_name() {
    let (doc, definition) = lookup_block(11.0);
    assert_eq!(
        size(&doc, definition, None),
        BlockEvalValue::Text("Custom".into())
    );
}

/// A lookup parameter whose action was not made yet, or was erased: AutoCAD
/// shows the property empty and read-only, and the other ones as ever.
#[test]
fn a_lookup_parameter_without_an_action_is_an_empty_read_only_property() {
    let (mut doc, definition) = lookup_block(10.0);
    doc.objects.retain(|_, object| {
        !matches!(
            object,
            ObjectType::DynamicBlock(DynamicBlockObject {
                data: DynamicBlockData::LookupAction(_),
                ..
            })
        )
    });
    #[expect(clippy::iter_over_hash_type, reason = "only the one graph is changed")]
    for object in doc.objects.values_mut() {
        if let ObjectType::DynamicBlock(DynamicBlockObject {
            data: DynamicBlockData::EvaluationGraph(graph),
            ..
        }) = object
        {
            graph.nodes.pop();
        }
    }
    let properties = doc
        .dynamic_block_properties(definition, None)
        .expect("the block's properties");
    let find = |name: &str| properties.iter().find(|p| p.name == name).unwrap();
    assert_eq!(find("Size").value, BlockEvalValue::Text(String::new()));
    assert!(find("Size").read_only);
    assert!(find("Size").allowed_values.is_empty());
    assert_eq!(find("Width").value, BlockEvalValue::Real(10.0));
}
