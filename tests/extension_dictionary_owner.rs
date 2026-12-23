//! Any owner can be given an extension dictionary.

use acadrust::entities::{EntityType, Line};
use acadrust::objects::{Dictionary, ObjectType, XRecord};
use acadrust::{CadDocument, DxfReader, DxfWriter};

#[test]
fn a_layer_and_an_entity_take_an_extension_dictionary() {
    let mut document = CadDocument::new();
    let line = document.add_entity(EntityType::Line(Line::new())).unwrap();
    let layer = document.layers.get("0").unwrap().handle;
    for owner in [line, layer] {
        let mut record = XRecord::new();
        record.handle = document.allocate_handle();
        let mut dictionary = Dictionary::new();
        dictionary.handle = document.allocate_handle();
        dictionary.owner = owner;
        record.owner = dictionary.handle;
        dictionary.insert("KEY", record.handle);
        let handle = dictionary.handle;
        document.objects.insert(record.handle, ObjectType::XRecord(record));
        document.objects.insert(handle, ObjectType::Dictionary(dictionary));
        document.set_extension_dictionary(owner, handle);
        assert!(document.xrecord(owner, "KEY").is_some());
    }

    let bytes = DxfWriter::new(&document).write_to_vec().unwrap();
    let read = DxfReader::from_reader(std::io::Cursor::new(bytes)).unwrap().read().unwrap();
    for owner in [line, layer] {
        assert!(read.xrecord(owner, "KEY").is_some(), "{owner:?} lost its dictionary");
    }
}
