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
