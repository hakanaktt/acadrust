//! The template description of a drawing (the `AcDb:Template` section, asked
//! by ACAD when a drawing is saved as a DWT) through DWG.

use std::io::Cursor;

use acadrust::{CadDocument, DwgReader, DwgWriter, DxfVersion};

#[test]
fn template_description_roundtrips() {
    for version in [
        DxfVersion::AC1015,
        DxfVersion::AC1018,
        DxfVersion::AC1021,
        DxfVersion::AC1032,
    ] {
        let mut document = CadDocument::with_version(version);
        document.header.template_description = "Plans, mètres".to_string();
        document.header.measurement = 1;

        let bytes = DwgWriter::write_to_vec(&document).unwrap();
        let read = DwgReader::from_stream(Cursor::new(bytes)).read().unwrap();

        assert_eq!(read.header.template_description, "Plans, mètres", "{version:?}");
        assert_eq!(read.header.measurement, 1, "{version:?}");
    }
}

/// Four bytes of zeros: imperial, no description. The section still has its page.
#[test]
fn an_empty_imperial_template_section_has_a_page() {
    for version in [DxfVersion::AC1018, DxfVersion::AC1024, DxfVersion::AC1027, DxfVersion::AC1032] {
        let mut document = CadDocument::with_version(version);
        document.header.template_description.clear();
        document.header.measurement = 0;

        let bytes = DwgWriter::write_to_vec(&document).unwrap();
        let mut reader = DwgReader::from_stream(Cursor::new(bytes));
        let info = reader.read_file_header().unwrap();
        for section in &info.section_descriptors {
            assert!(section.compressed_size == 0 || section.page_count > 0, "{version:?}: {} has no page", section.name);
        }
        assert_eq!(reader.get_section_buffer("AcDb:Template", &info).unwrap(), [0; 4], "{version:?}");
    }
}

/// Other programs leave the page of zeros out. The section reads as its declared zeros, and any other one without pages
/// is still refused.
#[test]
fn an_empty_section_stored_without_a_page_is_read() {
    let bytes = DwgWriter::write_to_vec(&CadDocument::with_version(DxfVersion::AC1032)).unwrap();
    let mut reader = DwgReader::from_stream(Cursor::new(bytes));
    let mut info = reader.read_file_header().unwrap();
    for section in &mut info.section_descriptors {
        section.pages.clear();
        section.page_count = 0;
    }
    assert_eq!(reader.get_section_buffer("AcDb:Template", &info).unwrap(), [0; 4]);
    assert_eq!(reader.get_section_buffer("AcDb:FileDepList", &info).unwrap(), [0; 8]);
    let refused = reader.get_section_buffer("AcDb:Header", &info).unwrap_err();
    assert!(refused.to_string().contains("0 page(s)"), "{refused}");
}
