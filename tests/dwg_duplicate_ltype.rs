use acadrust::{CadDocument, DwgReader, DwgWriter, DxfVersion, Handle};
use std::io::Cursor;

#[test]
fn distinct_continuous_records_survive_r14_rewrites() {
    let mut doc = CadDocument::with_version(DxfVersion::AC1014);
    let mut second = doc.line_types.get("Continuous").unwrap().clone();
    let first = second.handle;
    second.handle = doc.allocate_handle();
    let mut expected = vec![first, second.handle];
    expected.sort_by_key(|h| h.value());
    doc.line_types.add_allow_duplicate(second);
    for _ in 0..2 {
        let bytes = DwgWriter::write_to_vec(&doc).unwrap();
        doc = DwgReader::from_stream(Cursor::new(bytes)).read().unwrap();
        let mut actual: Vec<Handle> = doc
            .line_types
            .iter()
            .filter(|entry| entry.name.eq_ignore_ascii_case("Continuous"))
            .map(|entry| entry.handle)
            .collect();
        actual.sort_by_key(|h| h.value());
        assert_eq!(actual, expected);
    }
}

#[test]
fn explicit_entity_reference_survives_duplicate_names() {
    for version in [DxfVersion::AC1014, DxfVersion::AC1032] {
        let mut doc = CadDocument::with_version(version);
        let mut second = doc.line_types.get("Continuous").unwrap().clone();
        let target = doc.allocate_handle();
        second.handle = target;
        doc.line_types.add_allow_duplicate(second);
        let mut line = acadrust::Line::from_coords(0., 0., 0., 1., 0., 0.);
        line.common.linetype = "Continuous".into();
        line.common.linetype_handle = Some(target);
        doc.add_entity(acadrust::EntityType::Line(line)).unwrap();
        let bytes = DwgWriter::write_to_vec(&doc).unwrap();
        let read = DwgReader::from_stream(Cursor::new(bytes)).read().unwrap();
        assert_eq!(
            read.entities().next().unwrap().common().linetype_handle,
            Some(target)
        );
    }
}

#[test]
fn changed_name_overrides_the_old_linetype_reference() {
    let mut doc = CadDocument::with_version(DxfVersion::AC1014);
    let mut line = acadrust::Line::from_coords(0., 0., 0., 1., 0., 0.);
    line.common.linetype = "Continuous".into();
    line.common.linetype_handle = Some(doc.line_types.get("ByBlock").unwrap().handle);
    doc.add_entity(acadrust::EntityType::Line(line)).unwrap();
    let bytes = DwgWriter::write_to_vec(&doc).unwrap();
    let read = DwgReader::from_stream(Cursor::new(bytes)).read().unwrap();
    assert_eq!(
        read.entities().next().unwrap().common().linetype_handle,
        Some(doc.line_types.get("Continuous").unwrap().handle)
    );
}
