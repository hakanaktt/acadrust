//! Every DWG source record is accounted for: decoded, skipped, consumed into
//! another record or document state, or ignored (hakanaktt/acadrust#884).

use acadrust::entities::Line;
use acadrust::{CadDocument, DwgReader, DwgWriter, EntityType};

#[test]
fn source_record_dispositions_reconcile() {
    let mut doc = CadDocument::new();
    doc.add_entity(EntityType::Line(Line::from_coords(0., 0., 0., 1., 1., 0.)))
        .unwrap();
    let bytes = DwgWriter::write_to_vec(&doc).unwrap();
    let stats = DwgReader::from_stream(std::io::Cursor::new(bytes))
        .read_with_stats()
        .unwrap()
        .stats;
    eprintln!("{stats:?}");
    assert_eq!(stats.skipped_source_records, 0);
    assert_eq!(
        stats.decoded_source_records
            + stats.skipped_source_records
            + stats.consumed_source_records
            + stats.ignored_source_records,
        stats.source_records,
    );
}
