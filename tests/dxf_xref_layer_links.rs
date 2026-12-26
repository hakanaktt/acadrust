//! A dependent layer's external block is not necessarily its name prefix.
use acadrust::tables::{BlockRecord, Layer};
use acadrust::{CadDocument, DxfReader, DxfVersion, DxfWriter, Handle};
use std::io::Cursor;

fn drawing() -> CadDocument {
    let mut doc = CadDocument::with_version(DxfVersion::AC1032);
    for name in ["Plan", "Survey"] {
        let mut block = BlockRecord::new(name);
        block.handle = doc.allocate_handle();
        block.block_entity_handle = doc.allocate_handle();
        block.block_end_handle = doc.allocate_handle();
        block.flags.is_xref = true;
        block.flags.is_xref_overlay = name == "Survey";
        block.xref_path = format!("./source-{name}.dwg");
        doc.block_records.add(block).unwrap();
    }
    doc.add_xref_layer("Plan", "ROAD", &Layer::new("source"))
        .unwrap();
    doc
}

fn write(doc: &CadDocument, binary: bool) -> Vec<u8> {
    let writer = if binary {
        DxfWriter::new_binary(doc)
    } else {
        DxfWriter::new(doc)
    };
    writer.with_xref_layer_links().write_to_vec().unwrap()
}

fn read(bytes: Vec<u8>) -> CadDocument {
    DxfReader::from_reader(Cursor::new(bytes))
        .unwrap()
        .with_xref_layer_links()
        .read()
        .unwrap()
}

fn target(doc: &CadDocument, name: &str) -> Handle {
    doc.layers.get(name).unwrap().xref_block_record_handle
}

fn check_alias(binary: bool) {
    let doc = drawing();
    let plan = doc.block_records.get("Plan").unwrap().handle;
    assert_eq!(target(&doc, "Plan|ROAD"), plan);
    let loaded = read(write(&doc, binary));
    assert!(loaded.layers.get("Plan|ROAD").unwrap().flags.xref_dependent);
    assert_eq!(target(&loaded, "Plan|ROAD"), plan);
}

#[test]
fn ascii_keeps_the_block_of_an_aliased_xref() {
    check_alias(false);
}

#[test]
fn binary_keeps_the_block_of_an_aliased_xref() {
    check_alias(true);
}

#[test]
fn explicit_overlay_and_null_links_are_distinct() {
    let mut doc = drawing();
    let survey = doc.block_records.get("Survey").unwrap().handle;
    for binary in [false, true] {
        for link in [Handle::NULL, survey] {
            doc.layers
                .get_mut("Plan|ROAD")
                .unwrap()
                .xref_block_record_handle = link;
            let loaded = read(write(&doc, binary));
            assert_eq!(target(&loaded, "Plan|ROAD"), link);
        }
    }
}

#[test]
fn nested_and_unqualified_layers_keep_their_own_targets() {
    let mut doc = drawing();
    let plan = doc.block_records.get("Plan").unwrap().handle;
    let survey = doc.block_records.get("Survey").unwrap().handle;
    for (name, link) in [("Plan|Site|A", plan), ("SPECIAL", survey)] {
        let mut layer = Layer::new(name);
        layer.handle = doc.allocate_handle();
        layer.flags.xref_dependent = true;
        layer.xref_block_record_handle = link;
        doc.layers.add(layer).unwrap();
    }
    for binary in [false, true] {
        let loaded = read(write(&doc, binary));
        assert_eq!(target(&loaded, "SPECIAL"), survey);
        assert_eq!(target(&loaded, "Plan|Site|A"), plan);
    }
}

const KEY: &str = "ACADRUST_XREF_LAYER_LINKS_V1";

fn plain_read(bytes: Vec<u8>) -> CadDocument {
    DxfReader::from_reader(Cursor::new(bytes))
        .unwrap()
        .read()
        .unwrap()
}

fn unconsumed() -> CadDocument {
    plain_read(write(&drawing(), false))
}

fn record_mut(doc: &mut CadDocument) -> &mut acadrust::objects::XRecord {
    let h = doc.get_subdictionary(KEY).unwrap();
    let Some(acadrust::objects::ObjectType::XRecord(record)) = doc.objects.get_mut(&h) else {
        panic!("expected the transport XRECORD");
    };
    record
}

#[test]
fn both_sides_are_opt_in_and_unmarked_files_are_never_guessed() {
    let doc = drawing();
    for binary in [false, true] {
        let w = if binary {
            DxfWriter::new_binary(&doc)
        } else {
            DxfWriter::new(&doc)
        };
        let plain = w.write_to_vec().unwrap();
        let tagged = write(&doc, binary);
        assert!(doc.get_subdictionary(KEY).is_none());
        assert_eq!(plain, w.write_to_vec().unwrap());
        let ordinary = read(plain);
        assert!(ordinary.get_subdictionary(KEY).is_none());
        assert!(target(&ordinary, "Plan|ROAD").is_null());
        let passive = plain_read(tagged);
        assert!(passive.get_subdictionary(KEY).is_some());
        assert!(target(&passive, "Plan|ROAD").is_null());
        assert_eq!(passive.app_ids.len(), doc.app_ids.len());
    }
    let empty = CadDocument::new();
    assert_eq!(
        write(&empty, false),
        DxfWriter::new(&empty).write_to_vec().unwrap()
    );
}

#[test]
fn consumed_record_is_rebuilt_after_edits_and_never_leaks_into_dwg() {
    let mut doc = read(write(&drawing(), false));
    assert!(doc.get_subdictionary(KEY).is_none());
    let survey = doc.block_records.get("Survey").unwrap().handle;
    doc.layers
        .get_mut("Plan|ROAD")
        .unwrap()
        .xref_block_record_handle = survey;
    let back = read(write(&doc, true));
    assert!(back.get_subdictionary(KEY).is_none());
    assert_eq!(target(&back, "Plan|ROAD"), survey);
    let dwg = acadrust::DwgWriter::write_to_vec(&back).unwrap();
    let reloaded = acadrust::DwgReader::from_stream(Cursor::new(dwg))
        .read()
        .unwrap();
    assert!(reloaded.get_subdictionary(KEY).is_none());
    assert_eq!(target(&reloaded, "Plan|ROAD"), survey);
}

#[test]
fn invalid_targets_reserved_keys_and_legacy_output_fail_before_writing() {
    let mut doc = drawing();
    let local = doc.block_records.get("*Model_Space").unwrap().handle;
    for h in [local, Handle::new(0xdead)] {
        doc.layers
            .get_mut("Plan|ROAD")
            .unwrap()
            .xref_block_record_handle = h;
        let mut bytes = vec![];
        DxfWriter::new_binary(&doc)
            .with_xref_layer_links()
            .write_to_writer(&mut bytes)
            .unwrap_err();
        assert!(bytes.is_empty());
    }
    let marked = unconsumed();
    DxfWriter::new(&marked)
        .with_xref_layer_links()
        .write_to_vec()
        .unwrap_err();
    let doc = drawing();
    for version in [DxfVersion::AC1009, DxfVersion::AC1014] {
        DxfWriter::new(&doc)
            .with_version(version)
            .with_xref_layer_links()
            .write_to_vec()
            .unwrap_err();
    }
    let bytes = DxfWriter::new(&doc)
        .with_version(DxfVersion::AC1015)
        .with_xref_layer_links()
        .write_to_vec()
        .unwrap();
    assert_eq!(target(&read(bytes), "Plan|ROAD"), target(&doc, "Plan|ROAD"));
}

fn rejected(doc: &CadDocument, recover: bool) -> CadDocument {
    let bytes = DxfWriter::new(doc).write_to_vec().unwrap();
    let reader = DxfReader::from_reader(Cursor::new(bytes)).unwrap();
    let reader = if recover {
        reader.with_xref_layer_link_recovery()
    } else {
        reader.with_xref_layer_links()
    };
    let out = reader.read_with_stats().unwrap();
    assert!(out
        .stats
        .diagnostics
        .iter()
        .any(|d| d.code == "xref-layer-links-ignored"));
    assert!(out.document.get_subdictionary(KEY).is_some());
    assert!(out
        .document
        .layers
        .iter()
        .all(|l| l.xref_block_record_handle.is_null()));
    out.document
}

#[test]
fn malformed_records_never_apply_even_one_link() {
    use acadrust::objects::XRecordEntry as Entry;
    let mut doc = drawing();
    doc.add_xref_layer("Survey", "OTHER", &Layer::new("source"))
        .unwrap();
    let h = doc.layers.get("Plan|ROAD").unwrap().handle;
    let survey = doc.block_records.get("Survey").unwrap().handle;
    for tail in [
        vec![Entry::handle(331, h)],
        vec![Entry::handle(333, h), Entry::handle(333, h)],
        vec![Entry::handle(331, h), Entry::handle(332, survey)],
        vec![Entry::handle(333, Handle::new(0xdead))],
        vec![Entry::handle(334, h)],
    ] {
        let mut edited = plain_read(write(&doc, false));
        record_mut(&mut edited).entries.extend(tail);
        rejected(&edited, false);
    }
    let mut wrong_owner = unconsumed();
    record_mut(&mut wrong_owner).owner = survey;
    rejected(&wrong_owner, false);
}

#[test]
fn stale_names_counts_and_targets_are_not_repaired_by_prefix() {
    let mut doc = unconsumed();
    doc.layers.get_mut("Plan|ROAD").unwrap().name = "Plan|CHANGED".into();
    rejected(&doc, false);
    let mut doc = unconsumed();
    doc.block_records.get_mut("Plan").unwrap().flags.is_xref = false;
    rejected(&doc, false);
    let mut doc = unconsumed();
    doc.layers
        .get_mut("Plan|ROAD")
        .unwrap()
        .flags
        .xref_dependent = false;
    rejected(&doc, true);
}

#[test]
fn recovering_a_cleared_flag_on_an_unqualified_layer_requires_separate_consent() {
    let mut doc = drawing();
    let plan = doc.block_records.get("Plan").unwrap().handle;
    let mut special = Layer::new("*ACMAPDMGISENTITIES");
    special.flags.xref_dependent = true;
    special.xref_block_record_handle = plan;
    doc.layers.add(special).unwrap();
    let mut edited = plain_read(write(&doc, true));
    edited
        .layers
        .get_mut("*ACMAPDMGISENTITIES")
        .unwrap()
        .flags
        .xref_dependent = false;
    let strict = rejected(&edited, false);
    assert!(
        !strict
            .layers
            .get("*ACMAPDMGISENTITIES")
            .unwrap()
            .flags
            .xref_dependent
    );
    let bytes = DxfWriter::new(&edited).write_to_vec().unwrap();
    let restored = DxfReader::from_reader(Cursor::new(bytes))
        .unwrap()
        .with_xref_layer_link_recovery()
        .read()
        .unwrap();
    assert_eq!(target(&restored, "Plan|ROAD"), plan);
    assert_eq!(target(&restored, "*ACMAPDMGISENTITIES"), plan);
    assert!(
        restored
            .layers
            .get("*ACMAPDMGISENTITIES")
            .unwrap()
            .flags
            .xref_dependent
    );
    assert!(!restored.layers.get("0").unwrap().flags.xref_dependent);
    record_mut(&mut edited).entries[2] = acadrust::objects::XRecordEntry::string(1, "bad");
    let stale = rejected(&edited, true);
    assert!(
        !stale
            .layers
            .get("*ACMAPDMGISENTITIES")
            .unwrap()
            .flags
            .xref_dependent
    );
}
