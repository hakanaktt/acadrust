//! The root dictionary's `ACDB_RECOMPOSE_DATA` record keeps the objects AutoCAD listed in it
//! through a DXF write. AutoCAD lists more than tables and table styles: ACadSharp's
//! `sample_AC1024_ascii.dxf` lists MTEXTs and a multiline ATTDEF/ATTRIB (whose `ACAD_MLATT` /
//! `ACAD_XREC_ROUNDTRIP` data the record points a reader to), `sample_AC1032_ascii.dxf` two MESHes.
//! `prepare_table_recompose_data` rebuilt the record from the table styles and tables alone, so
//! every other entry was dropped, and the whole record was removed from a drawing without tables.

use std::io::Cursor;

use acadrust::entities::{AttributeEntity, EntityType, Insert, MText};
use acadrust::objects::{ObjectType, XRecord, XRecordEntry, XRecordValue};
use acadrust::tables::BlockRecord;
use acadrust::types::Vector3;
use acadrust::{CadDocument, DxfReader, DxfVersion, DxfWriter, Handle};

const KEY: &str = "ACDB_RECOMPOSE_DATA";

/// Adds a recompose record listing `targets` to the root dictionary, as AutoCAD writes it.
fn add_record(doc: &mut CadDocument, targets: &[Handle]) {
    let root = doc.header.named_objects_dict_handle;
    let handle = doc.allocate_handle();
    let mut record = XRecord::named(KEY);
    record.handle = handle;
    record.owner = root;
    record.reactors = vec![root];
    record.add_entry(XRecordEntry::int32(90, 1));
    for target in targets {
        record.add_entry(XRecordEntry::handle(330, *target));
    }
    record.synchronize_object_references();
    doc.objects.insert(handle, ObjectType::XRecord(record));
    doc.named_objects_dictionary_mut()
        .unwrap()
        .add_entry(KEY, handle);
}

/// A drawing with two MTEXTs listed in a recompose record.
fn drawing() -> (CadDocument, Vec<Handle>) {
    let mut doc = CadDocument::with_version(DxfVersion::AC1032);
    let mut listed = Vec::new();
    for value in ["first", "second"] {
        let mut mtext = MText::new();
        mtext.value = value.to_string();
        listed.push(doc.add_entity(EntityType::MText(Box::new(mtext))).unwrap());
    }
    add_record(&mut doc, &listed);
    (doc, listed)
}

fn through_dxf(doc: &CadDocument) -> CadDocument {
    let bytes = DxfWriter::new(doc).write_to_vec().unwrap();
    DxfReader::from_reader(Cursor::new(bytes))
        .unwrap()
        .read()
        .unwrap()
}

/// The handles the recompose record lists, if the drawing has one.
fn listed(doc: &CadDocument) -> Option<Vec<Handle>> {
    let handle = doc.named_objects_dictionary()?.get(KEY)?;
    let ObjectType::XRecord(record) = doc.objects.get(&handle)? else {
        return None;
    };
    Some(
        record
            .entries
            .iter()
            .filter(|entry| entry.code == 330)
            .filter_map(|entry| match entry.value {
                XRecordValue::Handle(handle) => Some(handle),
                _ => None,
            })
            .collect(),
    )
}

#[test]
fn listed_entities_stay_listed_through_dxf() {
    let (doc, mtexts) = drawing();
    let back = listed(&through_dxf(&doc)).expect("the recompose record is kept");
    for mtext in &mtexts {
        assert!(
            back.contains(mtext),
            "{mtext:?} is no longer listed: {back:?}"
        );
    }
}

#[test]
fn a_record_left_with_nothing_to_list_is_removed() {
    let (mut doc, mtexts) = drawing();
    for mtext in mtexts {
        doc.remove_entity(mtext);
    }
    assert_eq!(listed(&through_dxf(&doc)), None);
}

#[test]
fn an_entry_whose_object_is_gone_is_dropped() {
    let (mut doc, mtexts) = drawing();
    doc.remove_entity(mtexts[1]);
    let back = listed(&through_dxf(&doc)).expect("the recompose record is kept");
    assert!(back.contains(&mtexts[0]));
    assert!(!back.contains(&mtexts[1]));
}

#[test]
fn a_listed_attribute_stays_listed_through_dxf() {
    let mut doc = CadDocument::with_version(DxfVersion::AC1032);
    let mut record = BlockRecord::new("LAB");
    record.handle = doc.allocate_handle();
    record.block_entity_handle = doc.allocate_handle();
    record.block_end_handle = doc.allocate_handle();
    doc.block_records.add(record).unwrap();
    let mut insert = Insert::new("LAB", Vector3::new(1.0, 1.0, 0.0));
    let mut attrib = AttributeEntity::simple("TAG", "value");
    let attribute = doc.allocate_handle();
    attrib.common.handle = attribute;
    insert.attributes.push(attrib);
    doc.add_entity(EntityType::Insert(Box::new(insert))).unwrap();
    add_record(&mut doc, &[attribute]);
    let back = listed(&through_dxf(&doc)).expect("the recompose record is kept");
    assert_eq!(back, vec![attribute]);
}

#[test]
fn unchanged_recompose_targets_keep_their_source_order() {
    let (mut doc, mut targets) = drawing();
    let key = doc.named_objects_dictionary().unwrap().get(KEY).unwrap();
    let Some(ObjectType::XRecord(record)) = doc.objects.get_mut(&key) else {
        panic!("missing recompose record")
    };
    targets.reverse();
    record.entries[1..].reverse();
    record.synchronize_object_references();
    let first = through_dxf(&doc);
    assert_eq!(listed(&first), Some(targets.clone()));
    assert_eq!(listed(&through_dxf(&first)), Some(targets));
}

#[test]
fn preexisting_empty_recompose_record_survives_without_new_targets() {
    let mut doc = CadDocument::with_version(DxfVersion::AC1024);
    add_record(&mut doc, &[]);
    let key = doc.named_objects_dictionary().unwrap().get(KEY).unwrap();
    let Some(ObjectType::XRecord(record)) = doc.objects.get_mut(&key) else {
        panic!("missing recompose record")
    };
    record.entries.clear();
    record.synchronize_object_references();
    let mut saved = through_dxf(&doc);
    for _ in 0..2 {
        assert_eq!(saved.named_objects_dictionary().unwrap().get(KEY), Some(key));
        let Some(ObjectType::XRecord(record)) = saved.objects.get(&key) else {
            panic!("missing empty XRECORD")
        };
        assert!(record.entries.is_empty());
        saved = through_dxf(&saved);
    }
}

#[test]
fn changed_targets_are_not_mistaken_for_a_permutation() {
    let (mut doc, targets) = drawing();
    let key = doc.named_objects_dictionary().unwrap().get(KEY).unwrap();
    let Some(ObjectType::XRecord(record)) = doc.objects.get_mut(&key) else {
        panic!("missing recompose record")
    };
    record.add_entry(XRecordEntry::handle(330, targets[0]));
    record.synchronize_object_references();
    doc.remove_entity(targets[1]);
    assert_eq!(listed(&through_dxf(&doc)), Some(vec![targets[0]]));
}
