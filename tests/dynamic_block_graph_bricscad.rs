//! A dynamic block that BricsCAD saved carries more in its extension
//! dictionary than its evaluation graph: a draw order (`ACAD_SORTENTS`) and
//! BricsCAD's own bookkeeping (`BDM_DATABASE`). It still moves to another
//! drawing as a dynamic block.

use std::collections::HashMap;

use acadrust::objects::{
    BlockEvaluationGraph, Dictionary, DynamicBlockData, DynamicBlockObject, ObjectType,
    SortEntitiesTable,
};
use acadrust::tables::BlockRecord;
use acadrust::{CadDocument, Handle};

const FIRST: Handle = Handle::new(0x9001);
const SECOND: Handle = Handle::new(0x9002);
const ELSEWHERE: Handle = Handle::new(0x9003);

fn block(doc: &mut CadDocument) -> Handle {
    let mut record = BlockRecord::new("Box");
    record.handle = doc.allocate_handle();
    let handle = record.handle;
    doc.block_records.add(record).unwrap();
    handle
}

fn put(doc: &mut CadDocument, dictionary: Handle, name: &str, handle: Handle, object: ObjectType) {
    doc.objects.insert(handle, object);
    let Some(ObjectType::Dictionary(d)) = doc.objects.get_mut(&dictionary) else { panic!("no dictionary") };
    d.entries.push((name.into(), handle));
}

/// Block "Box" as BricsCAD keeps one: SECOND is drawn before FIRST.
fn bricscad_block() -> (CadDocument, Handle) {
    let mut doc = CadDocument::new();
    let record = block(&mut doc);
    let root = doc.ensure_extension_dictionary(record);

    let bdm = doc.allocate_handle();
    let mut dictionary = Dictionary::new();
    dictionary.handle = bdm;
    dictionary.owner = root;
    put(&mut doc, root, "BDM_DATABASE", bdm, ObjectType::Dictionary(dictionary));
    let ids = doc.allocate_handle();
    let manager = ObjectType::Unknown {
        type_name: "BdmDbPersIdManager".into(),
        handle: ids,
        owner: bdm,
        raw_dxf_codes: None,
        raw_dwg_data: Some(vec![69, 0, 128]),
        raw_dwg_version: Some(acadrust::DxfVersion::AC1032),
        raw_dwg_handle_bits: 0,
    };
    put(&mut doc, bdm, "PERSIDMANAGER", ids, manager);

    let mut order = SortEntitiesTable::for_block(record);
    order.handle = doc.allocate_handle();
    order.owner_handle = root;
    order.add_entry(FIRST, SECOND);
    order.add_entry(SECOND, FIRST);
    order.add_entry(ELSEWHERE, ELSEWHERE);
    let handle = order.handle;
    put(&mut doc, root, "ACAD_SORTENTS", handle, ObjectType::SortEntitiesTable(order));

    let mut graph = DynamicBlockObject::new("ACAD_EVALUATION_GRAPH", "AcDbEvalGraph");
    graph.handle = doc.allocate_handle();
    graph.owner = root;
    graph.data = DynamicBlockData::EvaluationGraph(BlockEvaluationGraph::default());
    let handle = graph.handle;
    put(&mut doc, root, "ACAD_ENHANCEDBLOCK", handle, ObjectType::DynamicBlock(graph));
    (doc, record)
}

/// The block's graph brought into a new drawing, its two members on new handles.
fn moved() -> (CadDocument, Handle, [Handle; 2]) {
    let (source, record) = bricscad_block();
    let graph = source.export_block_graph(record).expect("the block's graph can be moved");
    let mut doc = CadDocument::new();
    let here = block(&mut doc);
    let members = [doc.allocate_handle(), doc.allocate_handle()];
    doc.import_block_graph(&graph, here, &HashMap::from([(FIRST, members[0]), (SECOND, members[1])]));
    (doc, here, members)
}

fn entry(doc: &CadDocument, record: Handle, name: &str) -> Option<Handle> {
    let root = doc.extension_dictionary_handle(record)?;
    let Some(ObjectType::Dictionary(d)) = doc.objects.get(&root) else { panic!("no dictionary") };
    d.entries.iter().find(|(n, _)| n == name).map(|(_, h)| *h)
}

#[test]
fn a_block_saved_by_bricscad_moves_as_a_dynamic_block() {
    let (doc, here, _) = moved();
    assert!(doc.is_dynamic_block(here));
}

#[test]
fn its_draw_order_names_the_copied_members_and_no_others() {
    let (doc, here, [first, second]) = moved();
    let handle = entry(&doc, here, "ACAD_SORTENTS").expect("the draw order came too");
    let Some(ObjectType::SortEntitiesTable(order)) = doc.objects.get(&handle) else { panic!("no draw order") };
    assert_eq!((order.handle, order.block_owner_handle), (handle, here));
    assert_eq!(Some(order.owner_handle), doc.extension_dictionary_handle(here));
    assert_eq!(order.get_sort_handle(first), Some(second));
    assert_eq!(order.get_sort_handle(second), Some(first));
    assert_eq!(order.len(), 2, "what was not copied has no place in the order");
}

/// Draw order is the order of the sort handles, and a member that is not
/// listed sorts by its own: what they name does not matter.
#[test]
fn its_draw_order_holds_whatever_the_handles_are() {
    let (mut source, record) = bricscad_block();
    let members = [FIRST, SECOND, Handle::new(0x9004)];
    source.block_records.get_mut("Box").unwrap().entity_handles = members.to_vec();
    let order = entry(&source, record, "ACAD_SORTENTS").unwrap();
    let Some(ObjectType::SortEntitiesTable(order)) = source.objects.get_mut(&order) else { panic!("no draw order") };
    order.clear();
    // SECOND to the front on a handle nothing has; the others unlisted.
    order.add_entry(SECOND, Handle::new(0xFFFF));
    order.raw_dxf_codes = Some(vec![(331, "9002".into())]);
    // Whose dictionary it is in says which block it is for, not what it names.
    order.block_owner_handle = ELSEWHERE;
    let graph = source.export_block_graph(record).unwrap();
    let mut doc = CadDocument::new();
    let here = block(&mut doc);
    let [low, middle, high] = [(); 3].map(|()| doc.allocate_handle());
    // The copies were made in another order than the members.
    doc.import_block_graph(&graph, here, &HashMap::from([(members[0], high), (members[1], middle), (members[2], low)]));
    let handle = entry(&doc, here, "ACAD_SORTENTS").unwrap();
    let Some(ObjectType::SortEntitiesTable(order)) = doc.objects.get(&handle) else { panic!("no draw order") };
    let drawn: Vec<Handle> = order.sorted_entries().iter().map(|e| e.entity_handle).collect();
    assert_eq!(drawn, [high, low, middle], "FIRST, the third, then SECOND");
    assert!(order.raw_dxf_codes.is_none(), "the raw codes name the source's handles");
    assert_eq!(order.block_owner_handle, here);
}

#[test]
fn a_plain_block_with_only_bricscads_bookkeeping_has_nothing_to_carry() {
    let (mut source, record) = bricscad_block();
    let root = source.extension_dictionary_handle(record).unwrap();
    let Some(ObjectType::Dictionary(d)) = source.objects.get_mut(&root) else { panic!("no dictionary") };
    d.entries.retain(|(name, _)| name == "BDM_DATABASE");
    assert!(source.export_block_graph(record).is_none());
}

#[test]
fn bricscads_own_bookkeeping_stays_behind() {
    let (doc, here, _) = moved();
    assert_eq!(entry(&doc, here, "BDM_DATABASE"), None);
    assert!(!doc.objects.values().any(|o| matches!(o, ObjectType::Unknown { .. })));
}

#[test]
fn a_block_holding_anything_else_unknown_is_still_not_moved() {
    let (mut source, record) = bricscad_block();
    let root = source.extension_dictionary_handle(record).unwrap();
    let handle = source.allocate_handle();
    let unknown = ObjectType::Unknown {
        type_name: "SOMETHING".into(),
        handle,
        owner: root,
        raw_dxf_codes: None,
        raw_dwg_data: None,
        raw_dwg_version: None,
        raw_dwg_handle_bits: 0,
    };
    put(&mut source, root, "SOMETHING", handle, unknown);
    assert!(source.export_block_graph(record).is_none());
}
