use acadrust::{types::DxfVersion, CadDocument, DwgReader, DwgWriter};
use std::io::Cursor;

fn check_release(source: Option<DxfVersion>, release: u8, expected: u8) {
    let mut doc = CadDocument::with_version(DxfVersion::AC1021);
    doc.dwg_source_version = source;
    doc.maintenance_version = release;
    let bytes = DwgWriter::write_to_vec(&doc).unwrap();
    let decoded = DwgReader::from_stream(Cursor::new(&bytes)).read().unwrap();
    assert_eq!(decoded.maintenance_version, expected);
    assert_eq!(bytes[0x0b], expected);
    assert_eq!(bytes[0x12], expected);
}

#[test]
fn ac1021_same_version_keeps_source_release_for_implicit_variables() {
    for release in [1, 0, 50] {
        check_release(Some(DxfVersion::AC1021), release, release);
    }
}

#[test]
fn ac1021_fresh_and_converted_documents_use_canonical_release() {
    check_release(None, 0, 25);
    check_release(Some(DxfVersion::AC1018), 1, 25);
}
