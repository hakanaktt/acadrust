//! A counted Unicode string can contain an embedded control character.
//! Distinct keys must not collapse onto their shared prefix on read.
use acadrust::objects::{ObjectType, PlaceHolder};
use acadrust::{CadDocument, DwgReader, DwgWriter, DxfVersion};
use std::io::Cursor;

fn roundtrip(version: DxfVersion, with_default: bool) {
    let mut doc = CadDocument::with_version(version);
    let owner = if with_default {
        doc.header.acad_plotstylename_dict_handle
    } else {
        doc.header.named_objects_dict_handle
    };
    let mut expected = Vec::new();
    for key in ["Å名\u{3}1", "Å名\u{3}2", "Å名", "A\tB"] {
        let mut item = PlaceHolder::new();
        item.handle = doc.allocate_handle();
        item.owner = owner;
        expected.push((key.to_owned(), item.handle));
        doc.objects
            .insert(item.handle, ObjectType::PlaceHolder(item));
    }
    match doc.objects.get_mut(&owner).expect("dictionary") {
        ObjectType::Dictionary(d) => d.entries.extend(expected.clone()),
        ObjectType::DictionaryWithDefault(d) => d.entries.extend(expected.clone()),
        _ => panic!("expected a dictionary"),
    }
    let bytes = DwgWriter::write_to_vec(&doc).expect("write DWG");
    let saved = DwgReader::from_stream(Cursor::new(bytes))
        .read()
        .expect("read DWG");
    let entries = match saved.objects.get(&owner).expect("saved dictionary") {
        ObjectType::Dictionary(d) if !with_default => &d.entries,
        ObjectType::DictionaryWithDefault(d) if with_default => &d.entries,
        _ => panic!("dictionary type changed"),
    };
    for pair in expected {
        assert!(entries.contains(&pair), "{version:?} missing {pair:?}");
    }
}

#[test]
fn counted_dictionary_keys_remain_distinct() {
    for version in [
        DxfVersion::AC1021,
        DxfVersion::AC1024,
        DxfVersion::AC1027,
        DxfVersion::AC1032,
    ] {
        roundtrip(version, false);
    }
}

#[test]
fn counted_keys_with_default_remain_distinct() {
    for version in [
        DxfVersion::AC1021,
        DxfVersion::AC1024,
        DxfVersion::AC1027,
        DxfVersion::AC1032,
    ] {
        roundtrip(version, true);
    }
}
