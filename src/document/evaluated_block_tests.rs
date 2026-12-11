use super::*;
use crate::objects::{Dictionary, ObjectType};
use crate::xdata::XDataValue;

#[test]
fn copying_evaluated_metadata_keeps_the_source_independent() {
    let mut doc = CadDocument::new();
    let mut handles = Vec::new();
    for name in ["*U1", "*U2", "Ordinary"] {
        let mut record = BlockRecord::new(name);
        record.handle = doc.allocate_handle();
        handles.push(record.handle);
        doc.block_records.add(record).unwrap();
    }
    let (source, target) = (handles[0], handles[1]);
    let data = vec![(0x50, vec![70, 1, 0])];
    doc.eed_by_handle.insert(source, data.clone());
    let original_dictionary = doc.ensure_extension_dictionary(source);
    doc.copy_evaluated_block_metadata(source, target).unwrap();
    assert_eq!(doc.eed_by_handle[&target], data);
    let copied_dictionary = doc.extension_dictionary_handle(target).unwrap();
    assert_ne!(original_dictionary, copied_dictionary);
    let ObjectType::Dictionary(copied) = &doc.objects[&copied_dictionary] else {
        panic!()
    };
    assert_eq!(copied.owner, target);
    assert!(copied.entries.is_empty());
    assert!(doc
        .copy_evaluated_block_metadata(source, handles[2])
        .is_err());

    let child = doc.allocate_handle();
    let mut dictionary = Dictionary::new();
    dictionary.handle = child;
    dictionary.owner = original_dictionary;
    doc.objects
        .insert(child, ObjectType::Dictionary(dictionary));
    let ObjectType::Dictionary(original) = doc.objects.get_mut(&original_dictionary).unwrap()
    else {
        panic!()
    };
    original.entries.push(("Nested".into(), child));
    let before = doc.objects.clone();
    assert!(doc.copy_evaluated_block_metadata(source, target).is_err());
    assert_eq!(
        before, doc.objects,
        "reject additional relationships without partial writes"
    );
}

/// A dynamic block (a definition with an ACAD_ENHANCEDBLOCK evaluation graph).
fn dynamic_definition(doc: &mut CadDocument) -> Handle {
    use crate::objects::{BlockEvaluationGraph, DynamicBlockData, DynamicBlockObject};
    let mut record = BlockRecord::new("Dynamic");
    record.handle = doc.allocate_handle();
    let definition = record.handle;
    doc.block_records.add(record).unwrap();
    let dictionary = doc.ensure_extension_dictionary(definition);
    let graph = doc.allocate_handle();
    let mut object = DynamicBlockObject::new("ACAD_EVALUATION_GRAPH", "AcDbEvalGraph");
    object.handle = graph;
    object.owner = dictionary;
    object.data = DynamicBlockData::EvaluationGraph(BlockEvaluationGraph::default());
    doc.objects.insert(graph, ObjectType::DynamicBlock(object));
    let Some(ObjectType::Dictionary(d)) = doc.objects.get_mut(&dictionary) else {
        panic!()
    };
    d.entries.push(("ACAD_ENHANCEDBLOCK".into(), graph));
    assert!(doc.is_dynamic_block(definition));
    definition
}

/// A reference naming the dynamic block itself has no *U block yet; AutoCAD
/// makes the first one with the AcDbBlockRepBTag extended data pointing back
/// at the definition.
#[test]
fn an_evaluated_block_can_be_created_for_a_dynamic_block() {
    let mut doc = CadDocument::new();
    let definition = dynamic_definition(&mut doc);
    let first = doc.create_evaluated_block(definition).unwrap();
    let second = doc.create_evaluated_block(definition).unwrap();
    assert_ne!(first, second);
    for handle in [first, second] {
        let record = doc.block_records.iter().find(|b| b.handle == handle).unwrap();
        assert!(record.name.starts_with("*U"), "{}", record.name);
        assert!(record.flags.anonymous);
        assert_eq!(doc.dynamic_block_definition(handle), Some(definition));
        // AutoCAD writes `1070 1` then `1005 <definition handle>`
        let (_, payload) = &doc.eed_by_handle[&handle][0];
        let values = crate::io::dwg::eed_codec::decode_values(payload, false, |_| None).unwrap();
        assert_eq!(
            values,
            [XDataValue::Integer16(1), XDataValue::Handle(definition)]
        );
    }
    let names: Vec<_> = doc
        .block_records
        .iter()
        .filter(|b| b.name.starts_with("*U"))
        .map(|b| b.name.clone())
        .collect();
    assert_eq!(names.len(), 2);
    assert_ne!(names[0], names[1]);
}

#[test]
fn an_evaluated_block_needs_a_dynamic_block() {
    let mut doc = CadDocument::new();
    let mut record = BlockRecord::new("Plain");
    record.handle = doc.allocate_handle();
    let plain = record.handle;
    doc.block_records.add(record).unwrap();
    doc.create_evaluated_block(plain).unwrap_err();
}
