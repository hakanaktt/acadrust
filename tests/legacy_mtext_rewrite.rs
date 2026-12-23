//! An old DWG stores legacy text alongside an ACAD_MTEXT_2008_RT representation.
use acadrust::entities::MText;
use acadrust::io::dwg::dwg_stream_readers::{
    handle_reader::read_handles,
    object_reader::{entities, DwgObjectReader},
};
use acadrust::{CadDocument, DwgReader, DwgWriter, DxfVersion, EntityType, Handle};
use std::io::Cursor;

const LEGACY: &str = "A\\PB";
const MODERN: &str = "\\pxqc;A\\PB";

fn stored(bytes: &[u8], h: Handle) -> String {
    let mut r = DwgReader::from_stream(Cursor::new(bytes));
    let header = r.read_file_header().unwrap();
    let handles = read_handles(&r.get_section_buffer("AcDb:Handles", &header).unwrap()).unwrap();
    let records = DwgObjectReader::new(
        r.get_section_buffer("AcDb:AcDbObjects", &header).unwrap(),
        DxfVersion::AC1021,
        handles,
    )
    .unwrap();
    let offset = records.offset_for(h.value()).unwrap();
    let (kind, mut data) = records.read_record_at(offset as usize).unwrap();
    records.read_common_entity_data(&mut data, kind);
    let text = entities::read_mtext(&mut data, records.version(), records.dxf_version());
    data.check_error().unwrap();
    text.value
}

#[test]
fn only_an_unchanged_restored_mtext_keeps_its_legacy_representation() {
    let mut doc = CadDocument::with_version(DxfVersion::AC1021);
    let mut text = MText::new();
    text.value = LEGACY.into();
    let h = doc.add_entity(EntityType::MText(Box::new(text))).unwrap();
    let key = "ACAD_MTEXT_2008_RT";
    doc.ensure_xrecord(h, key);
    let record = doc.xrecord_mut(h, key).unwrap();
    // A, backslash, P, B weighted by their one-based positions.
    record.add_double(40, 753.0);
    record.add_string(1, MODERN);
    let bytes = DwgWriter::write_to_vec(&doc).unwrap();
    assert_eq!(stored(&bytes, h), LEGACY);
    let mut back = DwgReader::from_stream(Cursor::new(bytes)).read().unwrap();
    let Some(EntityType::MText(t)) = back.get_entity(h) else {
        panic!("missing MTEXT")
    };
    assert_eq!(t.value, MODERN);
    assert_eq!(stored(&DwgWriter::write_to_vec(&back).unwrap(), h), LEGACY);
    let Some(EntityType::MText(t)) = back.get_entity_mut(h) else {
        panic!("missing MTEXT")
    };
    t.value = "edited".into();
    assert_eq!(
        stored(&DwgWriter::write_to_vec(&back).unwrap(), h),
        "edited"
    );
}
