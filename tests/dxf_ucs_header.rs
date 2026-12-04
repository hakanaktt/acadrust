//! The DXF header holds the current model space UCS by name (`$UCSNAME`) and
//! the paper space UCS (`$PUCSNAME`, `$PUCSORG`, `$PUCSXDIR`, `$PUCSYDIR`).
//! The DXF reader reads all of them into the document header, so the writer
//! must write them for a DXF round trip to keep them.

use std::io::Cursor;

use acadrust::tables::Ucs;
use acadrust::types::Vector3;
use acadrust::{CadDocument, DxfReader, DxfVersion, DxfWriter};

fn add_ucs(doc: &mut CadDocument, name: &str) {
    let mut ucs = Ucs::new(name);
    ucs.handle = doc.allocate_handle();
    doc.ucss.add(ucs).unwrap();
}

/// A document whose model space UCS is the named "SITE" and whose paper
/// space UCS is the named "SHEET", turned a quarter turn about Z.
fn document(version: DxfVersion) -> CadDocument {
    let mut doc = CadDocument::with_version(version);
    add_ucs(&mut doc, "SITE");
    add_ucs(&mut doc, "SHEET");
    doc.header.model_space_ucs_name = "SITE".to_string();
    doc.header.paper_space_ucs_name = "SHEET".to_string();
    doc.header.paper_space_ucs_origin = Vector3::new(1.0, 2.0, 3.0);
    doc.header.paper_space_ucs_x_axis = Vector3::new(0.0, 1.0, 0.0);
    doc.header.paper_space_ucs_y_axis = Vector3::new(-1.0, 0.0, 0.0);
    doc
}

fn write(doc: &CadDocument) -> Vec<u8> {
    DxfWriter::new(doc).write_to_vec().expect("DXF write")
}

fn dxf_roundtrip(doc: &CadDocument) -> CadDocument {
    DxfReader::from_reader(Cursor::new(write(doc)))
        .expect("DXF reader")
        .read()
        .expect("DXF read")
}

/// The names of the header variables a DXF text file holds.
fn header_variables(dxf: &[u8]) -> Vec<String> {
    let text = String::from_utf8_lossy(dxf);
    let lines: Vec<&str> = text.lines().collect();
    lines
        .as_chunks::<2>()
        .0
        .iter()
        .take_while(|pair| !(pair[0].trim() == "0" && pair[1].trim() == "ENDSEC"))
        .filter(|pair| pair[0].trim() == "9")
        .map(|pair| pair[1].trim().to_string())
        .collect()
}

const VERSIONS: [DxfVersion; 2] = [DxfVersion::AC1015, DxfVersion::AC1032];

#[test]
fn a_dxf_header_writes_the_ucs_name_and_paper_space_ucs() {
    for version in VERSIONS {
        let names = header_variables(&write(&document(version)));
        for name in [
            "$UCSNAME",
            "$PUCSNAME",
            "$PUCSORG",
            "$PUCSXDIR",
            "$PUCSYDIR",
        ] {
            assert!(names.iter().any(|n| n == name), "{version:?}: {name}");
        }
    }
}

#[test]
fn the_model_space_ucs_name_survives_dxf() {
    for version in VERSIONS {
        let read = dxf_roundtrip(&document(version));
        assert_eq!(read.header.model_space_ucs_name, "SITE", "{version:?}");
    }
}

#[test]
fn the_paper_space_ucs_survives_dxf() {
    for version in VERSIONS {
        let read = dxf_roundtrip(&document(version));
        assert_eq!(read.header.paper_space_ucs_name, "SHEET", "{version:?}");
        assert_eq!(
            read.header.paper_space_ucs_origin,
            Vector3::new(1.0, 2.0, 3.0),
            "{version:?}"
        );
        assert_eq!(
            read.header.paper_space_ucs_x_axis,
            Vector3::new(0.0, 1.0, 0.0),
            "{version:?}"
        );
        assert_eq!(
            read.header.paper_space_ucs_y_axis,
            Vector3::new(-1.0, 0.0, 0.0),
            "{version:?}"
        );
    }
}

#[test]
fn an_unnamed_ucs_writes_no_name() {
    // Control: the world (unnamed) UCS has no name to write.
    let doc = CadDocument::with_version(DxfVersion::AC1032);
    let names = header_variables(&write(&doc));
    assert!(!names.iter().any(|n| n == "$UCSNAME" || n == "$PUCSNAME"));
}
