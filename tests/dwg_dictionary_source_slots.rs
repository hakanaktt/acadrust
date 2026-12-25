use acadrust::io::dwg::{
    dwg_document_builder::DwgDocumentBuilder,
    dwg_stream_readers::{handle_reader::read_handles, object_reader::DwgObjectReader},
};
use acadrust::{objects::ObjectType, CadDocument, DwgReader, DwgWriter, DxfVersion, Handle};
use std::io::Cursor;

// Keep a live sibling, an absent target and a target deleted after reading
// in one dictionary. Only the original handle map distinguishes the latter two.
fn fixture(version: DxfVersion) -> (CadDocument, Handle, [Handle; 3]) {
    let mut doc = CadDocument::with_version(version);
    let layer = doc.layers.get("0").unwrap().handle;
    let ids = ["Absent", "Live", "Deleted"].map(|key| doc.ensure_xrecord(layer, key));
    let owner = doc.extension_dictionary_handle(layer).unwrap();
    let mut input = DwgReader::from_stream(Cursor::new(DwgWriter::write_to_vec(&doc).unwrap()));
    let header = input.read_file_header().unwrap();
    let mut offsets =
        read_handles(&input.get_section_buffer("AcDb:Handles", &header).unwrap()).unwrap();
    assert!(offsets.remove(&ids[0].value()).is_some());
    let bytes = input
        .get_section_buffer("AcDb:AcDbObjects", &header)
        .unwrap();
    let reader = DwgObjectReader::new(bytes, version, offsets).unwrap();
    let mut loaded = CadDocument::with_version(version);
    loaded.dwg_source_version = Some(version);
    DwgDocumentBuilder::new(reader).build(&mut loaded);
    assert!(!loaded.objects.contains_key(&ids[0]));
    assert!(loaded.objects.contains_key(&ids[1]));
    assert!(loaded.objects.remove(&ids[2]).is_some());
    (loaded, owner, ids)
}

fn entries(doc: &CadDocument, owner: Handle) -> &[(String, Handle)] {
    let ObjectType::Dictionary(dict) = &doc.objects[&owner] else {
        panic!("expected a dictionary")
    };
    &dict.entries
}

fn save(doc: &CadDocument) -> CadDocument {
    let bytes = DwgWriter::write_to_vec(doc).unwrap();
    DwgReader::from_stream(Cursor::new(bytes)).read().unwrap()
}

#[test]
fn retain_only_preexisting_absent_targets_across_two_saves() {
    for version in [DxfVersion::AC1021, DxfVersion::AC1032] {
        let (doc, owner, [absent, live, deleted]) = fixture(version);
        let expected = vec![("Absent".to_owned(), absent), ("Live".to_owned(), live)];
        assert_eq!(entries(&doc, owner)[..2], expected);
        let first = save(&doc);
        for saved in [&first, &save(&first)] {
            assert_eq!(entries(saved, owner), expected, "{version:?}");
            assert!(!saved.objects.contains_key(&absent));
            assert!(!saved.objects.contains_key(&deleted));
        }
    }
}

#[test]
fn do_not_replay_renamed_or_new_unresolved_entries() {
    let (mut doc, owner, [absent, live, _]) = fixture(DxfVersion::AC1032);
    let ObjectType::Dictionary(dict) = doc.objects.get_mut(&owner).unwrap() else {
        panic!("expected a dictionary")
    };
    dict.entries[0].0 = "Changed".into();
    dict.entries.push(("New".into(), absent));
    assert_eq!(entries(&save(&doc), owner), [("Live".to_owned(), live)]);
}

#[test]
fn do_not_replay_an_absent_slot_on_version_conversion_or_handle_reuse() {
    let (mut doc, owner, [absent, live, _]) = fixture(DxfVersion::AC1021);
    doc.version = DxfVersion::AC1032;
    assert_eq!(entries(&save(&doc), owner), [("Live".to_owned(), live)]);

    doc.version = DxfVersion::AC1021;
    let ObjectType::XRecord(mut new_record) = doc.objects[&live].clone() else {
        panic!("expected an XRECORD")
    };
    new_record.handle = absent;
    doc.objects.insert(absent, ObjectType::XRecord(new_record));
    assert_eq!(entries(&save(&doc), owner), [("Live".to_owned(), live)]);
}
