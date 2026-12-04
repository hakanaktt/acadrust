//! The DWG header holds the current named UCS of model space and of paper
//! space as handles to UCS table records (UCSNAME (MSPACE) and UCSNAME
//! (PSPACE)). The document keeps them as names (`model_space_ucs_name`,
//! `paper_space_ucs_name`, `$UCSNAME` and `$PUCSNAME` in DXF), so a DWG
//! write must give the named record's handle and a DWG read must give the
//! record's name back.

use std::io::Cursor;

use acadrust::{CadDocument, DwgReader, DwgWriter, DxfVersion, Ucs};

const VERSIONS: [DxfVersion; 4] = [
    DxfVersion::AC1015,
    DxfVersion::AC1018,
    DxfVersion::AC1024,
    DxfVersion::AC1032,
];

/// A document at `version` with two named UCS records, "U1" and "U2".
fn document(version: DxfVersion) -> CadDocument {
    let mut doc = CadDocument::with_version(version);
    doc.ucss.add(Ucs::new("U1")).unwrap();
    doc.ucss.add(Ucs::new("U2")).unwrap();
    doc.assign_table_entry_handles();
    doc
}

fn dwg_roundtrip(doc: &CadDocument) -> CadDocument {
    let bytes = DwgWriter::write_to_vec(doc).expect("DWG write");
    DwgReader::from_stream(Cursor::new(bytes))
        .read()
        .expect("DWG read")
}

#[test]
fn dwg_keeps_the_model_space_ucs_name() {
    for version in VERSIONS {
        let mut doc = document(version);
        doc.header.model_space_ucs_name = "U1".to_string();
        let read = dwg_roundtrip(&doc);
        assert_eq!(read.header.model_space_ucs_name, "U1", "{version:?}");
        assert!(read.header.paper_space_ucs_name.is_empty(), "{version:?}");
    }
}

#[test]
fn dwg_keeps_the_paper_space_ucs_name() {
    for version in VERSIONS {
        let mut doc = document(version);
        doc.header.paper_space_ucs_name = "U2".to_string();
        let read = dwg_roundtrip(&doc);
        assert_eq!(read.header.paper_space_ucs_name, "U2", "{version:?}");
        assert!(read.header.model_space_ucs_name.is_empty(), "{version:?}");
    }
}

#[test]
fn dwg_to_dwg_keeps_both_ucs_names() {
    let mut doc = document(DxfVersion::AC1032);
    doc.header.model_space_ucs_name = "U2".to_string();
    doc.header.paper_space_ucs_name = "U1".to_string();
    let twice = dwg_roundtrip(&dwg_roundtrip(&doc));
    assert_eq!(twice.header.model_space_ucs_name, "U2");
    assert_eq!(twice.header.paper_space_ucs_name, "U1");
}

#[test]
fn a_ucs_name_with_no_record_reads_back_empty() {
    for version in VERSIONS {
        let mut doc = document(version);
        doc.header.model_space_ucs_name = "MISSING".to_string();
        let read = dwg_roundtrip(&doc);
        assert!(read.header.model_space_ucs_name.is_empty(), "{version:?}");
        assert!(read.header.paper_space_ucs_name.is_empty(), "{version:?}");
    }
}
