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
    writer.write_to_vec().unwrap()
}

fn read(bytes: Vec<u8>) -> CadDocument {
    DxfReader::from_reader(Cursor::new(bytes))
        .unwrap()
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
