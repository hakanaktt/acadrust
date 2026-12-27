use acadrust::{tables::BlockRecord, types::DxfVersion, CadDocument, DwgReader, DwgWriter};
use std::io::Cursor;

fn roundtrip(doc: &CadDocument) -> CadDocument {
    let bytes = DwgWriter::write_to_vec(doc).unwrap();
    DwgReader::from_stream(Cursor::new(bytes)).read().unwrap()
}

#[test]
fn block_control_order_survives_reencoding_with_out_of_order_handles() {
    for version in [DxfVersion::AC1021, DxfVersion::AC1032] {
        let mut doc = CadDocument::with_version(version);
        let first = doc.allocate_handle();
        let second = doc.allocate_handle();
        for (name, handle) in [("Named", second), ("*U1", first)] {
            let mut record = BlockRecord::new(name);
            record.handle = handle;
            record.flags.anonymous = handle == first;
            doc.block_records.add(record).unwrap();
        }
        let order = |doc: &CadDocument| {
            doc.block_records
                .iter()
                .filter(|r| r.handle == first || r.handle == second)
                .map(|r| (r.handle, r.name.clone()))
                .collect::<Vec<_>>()
        };
        let once = roundtrip(&doc);
        assert_eq!(order(&roundtrip(&once)), order(&doc));
        assert_eq!(order(&once), order(&doc));
    }
}
