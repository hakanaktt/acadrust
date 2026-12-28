use acadrust::xdata::{ExtendedDataRecord, XDataValue};
use acadrust::{CadDocument, DwgReader, DwgWriter, DxfVersion, EntityType, Line};
use std::io::Cursor;

#[test]
fn imported_registration_survives_removal_of_last_reference() {
    let mut doc = CadDocument::with_version(DxfVersion::AC1009);
    let name = b"ACADANNOTATIVE";
    let contains = |bytes: &[u8]| {
        bytes
            .windows(name.len())
            .any(|s| s.eq_ignore_ascii_case(name))
    };
    assert!(!contains(&DwgWriter::write_to_vec(&doc).unwrap()));
    let mut line = Line::from_coords(0., 0., 0., 1., 0., 0.);
    let mut record = ExtendedDataRecord::new("ACADANNOTATIVE");
    record.add_value(XDataValue::String("marker".into()));
    line.common.extras_mut().extended_data.add_record(record);
    doc.add_entity(EntityType::Line(line)).unwrap();
    let first = DwgWriter::write_to_vec(&doc).unwrap();
    assert!(contains(&first));
    let mut loaded = DwgReader::from_stream(Cursor::new(first)).read().unwrap();
    let id = loaded.entities().next().unwrap().common().handle;
    loaded
        .get_entity_mut(id)
        .unwrap()
        .common_mut()
        .extras_mut().extended_data = Default::default();
    assert!(contains(&DwgWriter::write_to_vec(&loaded).unwrap()));
}
