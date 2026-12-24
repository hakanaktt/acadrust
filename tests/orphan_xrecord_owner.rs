use acadrust::io::dwg::{
    dwg_document_builder::DwgDocumentBuilder,
    dwg_stream_readers::{handle_reader::read_handles, object_reader::DwgObjectReader},
};
use acadrust::{objects::ObjectType, CadDocument, DwgReader, DwgWriter, DxfVersion, Handle};
use std::io::Cursor;

fn fixture(missing: bool) -> (CadDocument, Handle, Handle) {
    let mut doc = CadDocument::with_version(DxfVersion::AC1032);
    let layer = doc.layers.get("0").unwrap().handle;
    let id = doc.ensure_xrecord(layer, "ENTRY");
    let owner = doc.extension_dictionary_handle(layer).unwrap();
    let bytes = DwgWriter::write_to_vec(&doc).unwrap();
    let mut input = DwgReader::from_stream(Cursor::new(bytes));
    let header = input.read_file_header().unwrap();
    let mut offsets =
        read_handles(&input.get_section_buffer("AcDb:Handles", &header).unwrap()).unwrap();
    if missing {
        assert!(offsets.remove(&owner.value()).is_some());
    }
    let objects = input
        .get_section_buffer("AcDb:AcDbObjects", &header)
        .unwrap();
    let reader = DwgObjectReader::new(objects, doc.version, offsets).unwrap();
    let mut result = CadDocument::with_version(doc.version);
    DwgDocumentBuilder::new(reader).build(&mut result);
    assert_eq!(reactors(&result, id), [owner]);
    (result, id, owner)
}

fn reactors(doc: &CadDocument, id: Handle) -> &[Handle] {
    let ObjectType::XRecord(x) = &doc.objects[&id] else {
        panic!("missing XRecord")
    };
    &x.reactors
}

fn cycle(doc: &CadDocument) -> CadDocument {
    let bytes = DwgWriter::write_to_vec(doc).unwrap();
    DwgReader::from_stream(Cursor::new(bytes)).read().unwrap()
}

#[test]
fn already_orphaned_xrecord_keeps_original_owner_reactor() {
    let (doc, id, owner) = fixture(true);
    assert!(!doc.objects.contains_key(&owner));
    assert_eq!(reactors(&cycle(&doc), id), [owner]);
}

#[test]
fn removing_a_previously_live_owner_does_not_restore_its_reactor() {
    let (mut doc, id, owner) = fixture(false);
    assert!(doc.objects.remove(&owner).is_some());
    assert!(reactors(&cycle(&doc), id).is_empty());
}
