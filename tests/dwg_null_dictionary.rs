use acadrust::{objects::ObjectType, types::DxfVersion, CadDocument, DwgReader, DwgWriter, Handle};
use std::io::Cursor;

fn roundtrip(source: Option<DxfVersion>) -> Vec<(String, Handle)> {
    let mut doc = CadDocument::with_version(DxfVersion::AC1027);
    doc.dwg_source_version = source;
    let id = doc.header.named_objects_dict_handle;
    let Some(ObjectType::Dictionary(root)) = doc.objects.get_mut(&id) else {
        panic!("missing root")
    };
    for name in ["", "TEST_PLACEHOLDER", ""] {
        root.entries.push((name.into(), Handle::NULL));
    }
    root.entries
        .push(("TEST_DANGLING".into(), Handle::new(0xffff)));
    let bytes = DwgWriter::write_to_vec(&doc).unwrap();
    let out = DwgReader::from_stream(Cursor::new(bytes)).read().unwrap();
    let Some(ObjectType::Dictionary(saved)) = out.objects.get(&id) else {
        panic!("missing root after save")
    };
    saved
        .entries
        .iter()
        .filter(|(name, _)| name.is_empty() || name.starts_with("TEST_"))
        .cloned()
        .collect()
}

#[test]
fn same_version_preserves_null_dictionary_slots_in_order_but_skips_dangling_handles() {
    let expected: Vec<_> = ["", "TEST_PLACEHOLDER", ""]
        .into_iter()
        .map(|key| (key.to_owned(), Handle::NULL))
        .collect();
    assert_eq!(roundtrip(Some(DxfVersion::AC1027)), expected);
}

#[test]
fn new_documents_and_conversions_keep_filtering_null_dictionary_slots() {
    assert!(roundtrip(None).is_empty());
    assert!(roundtrip(Some(DxfVersion::AC1024)).is_empty());
}
