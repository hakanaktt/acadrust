//! Byte 0x11 of a DWG names the release of the program that wrote it: 0x21
//! for ACAD 2018 and later. ACAD goes by it when it opens the file, so it has
//! to be the same in every version of the format.

use acadrust::{CadDocument, DwgWriter, DxfVersion};

#[test]
fn every_version_names_the_same_release_of_the_writer() {
    for version in [
        DxfVersion::AC1014,
        DxfVersion::AC1015,
        DxfVersion::AC1018,
        DxfVersion::AC1021,
        DxfVersion::AC1024,
        DxfVersion::AC1027,
        DxfVersion::AC1032,
    ] {
        let bytes = DwgWriter::write_to_vec(&CadDocument::with_version(version)).expect("write");
        assert_eq!(bytes[0x11], 0x21, "{version:?}");
    }
}
