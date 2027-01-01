//! A handle keeps its value through a file, from the null handle to the top of
//! the 64-bit range: a reference in a damaged or foreign file, or a sort rank,
//! need not name a record.

use std::io::Cursor;

use acadrust::objects::{ObjectType, XRecordEntry, XRecordValue};
use acadrust::types::{DxfVersion, Handle};
use acadrust::{CadDocument, DwgReader, DwgWriter, DxfReader, DxfWriter};

const KEY: &str = "HANDLE_VALUES";

/// Zero, both sides of every byte boundary and the top of the range.
fn values() -> Vec<u64> {
    let mut values = vec![0, 1, 2, u64::MAX - 1, u64::MAX];
    for byte in 1..8 {
        let power = 1u64 << (8 * byte);
        values.extend([power - 1, power, power + 1, !power]);
    }
    values.extend([1 << 63, (1 << 63) - 1]);
    values
}

fn drawing(version: DxfVersion) -> CadDocument {
    let mut document = CadDocument::with_version(version);
    let owner = document.header.model_space_block_handle;
    let handle = document.ensure_xrecord(owner, KEY);
    let Some(ObjectType::XRecord(record)) = document.objects.get_mut(&handle) else {
        panic!("no record")
    };
    for value in values() {
        record.entries.push(XRecordEntry::new(330, XRecordValue::Handle(Handle::new(value))));
    }
    document
}

fn read_back(document: &CadDocument) -> Vec<u64> {
    let handle = document.header.model_space_block_handle;
    let dictionary = document.extension_dictionary_handle(handle).unwrap();
    let Some(ObjectType::Dictionary(dictionary)) = document.objects.get(&dictionary) else {
        panic!("no dictionary")
    };
    let Some(ObjectType::XRecord(record)) = document.objects.get(&dictionary.get(KEY).unwrap())
    else {
        panic!("no record")
    };
    let entries = record.entries.iter();
    entries
        .map(|entry| match &entry.value {
            XRecordValue::Handle(handle) => handle.value(),
            other => panic!("{other:?} is not a handle"),
        })
        .collect()
}

#[test]
fn a_dwg_keeps_every_handle_value() {
    for version in [DxfVersion::AC1015, DxfVersion::AC1018, DxfVersion::AC1024, DxfVersion::AC1032] {
        let bytes = DwgWriter::write_to_vec(&drawing(version)).unwrap();
        let read = DwgReader::from_stream(Cursor::new(bytes)).read().unwrap();
        assert_eq!(read_back(&read), values(), "{version:?}");
    }
}

#[test]
fn a_dxf_keeps_every_handle_value() {
    for version in [DxfVersion::AC1015, DxfVersion::AC1018, DxfVersion::AC1024, DxfVersion::AC1032] {
        let document = drawing(version);
        for writer in [DxfWriter::new(&document), DxfWriter::new_binary(&document)] {
            let bytes = writer.write_to_vec().unwrap();
            let read = DxfReader::from_reader(Cursor::new(bytes)).unwrap().read().unwrap();
            assert_eq!(read_back(&read), values(), "{version:?}");
        }
    }
}
