//! In a pre-2007 drawing, `\U+XXXX` is a transport escape for a character the
//! drawing's code page cannot hold. The writer never escapes a character the
//! page can hold, but a `\U+XXXX` the file does contain for one is decoded all
//! the same, in a DXF as in a DWG: AutoCAD 2027 does so (#260).
//!
//! The writer keeps text that merely looks like an escape by writing its
//! backslash as `\U+005C` (#868), so the escaped inputs here are not made by
//! the writer: the DXF is written by hand, and the DWG files in
//! `tests/fixtures/legacy_escapes` were written by this crate before #868
//! (`legacy_escape_fixtures.rs`).

use acadrust::entities::{EntityType, Text};
use acadrust::io::dxf::{DxfReader, DxfWriter};
use acadrust::types::{DxfVersion, Vector3};
use acadrust::{CadDocument, DwgReader, DwgWriter};
use std::io::Cursor;
use std::path::PathBuf;

fn doc_with(text: &str, page: &str, version: DxfVersion) -> CadDocument {
    let mut doc = CadDocument::with_version(version);
    doc.header.code_page = page.to_string();
    doc.header.dim_post = text.to_string();
    doc.add_entity(EntityType::Text(Box::new(Text::with_value(
        text,
        Vector3::new(0.0, 0.0, 0.0),
    ))))
    .unwrap();
    doc
}

fn first_text(doc: &CadDocument) -> String {
    doc.entities()
        .find_map(|e| match e {
            EntityType::Text(t) => Some(t.value.clone()),
            _ => None,
        })
        .expect("a TEXT entity")
}

fn dwg_round_trip(doc: &CadDocument) -> CadDocument {
    let bytes = DwgWriter::write_to_vec(doc).unwrap();
    DwgReader::from_stream(Cursor::new(bytes)).read().unwrap()
}

fn dxf_round_trip(doc: &CadDocument) -> CadDocument {
    let bytes = DxfWriter::new(doc).write_to_vec().unwrap();
    DxfReader::from_reader(Cursor::new(bytes))
        .unwrap()
        .read()
        .unwrap()
}

/// An AC1015 DXF with one TEXT holding `value` as it is, the value also in
/// `$DIMPOST`.
fn read_dxf(page: &str, value: &str) -> CadDocument {
    let dxf = format!(
        "0\nSECTION\n2\nHEADER\n9\n$ACADVER\n1\nAC1015\n9\n$DWGCODEPAGE\n3\n{page}\n\
         9\n$DIMPOST\n1\n{value}\n0\nENDSEC\n0\nSECTION\n2\nENTITIES\n0\nTEXT\n5\n30\n\
         100\nAcDbEntity\n8\n0\n100\nAcDbText\n10\n0\n20\n0\n30\n0\n40\n1\n1\n{value}\n\
         100\nAcDbText\n0\nENDSEC\n0\nEOF\n"
    );
    DxfReader::from_reader(Cursor::new(dxf.into_bytes()))
        .unwrap()
        .read()
        .unwrap()
}

fn fixture(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/legacy_escapes")
        .join(name)
}

fn read_dwg(name: &str) -> CadDocument {
    DwgReader::from_file(fixture(name)).unwrap().read().unwrap()
}

const HELD: [(&str, &str); 3] = [
    ("ANSI_1252", "94\\U+00B0"),
    ("ANSI_1252", "94\\U+00b0"),
    ("ANSI_1250", "A\\U+0104B"),
];

const HELD_DECODED: [&str; 3] = ["94\u{B0}", "94\u{B0}", "A\u{104}B"];

/// The DWG fixture holding `HELD[index]`, `"\\U+2205 x"` for `None`.
fn dwg_fixture_name(version: DxfVersion, index: Option<usize>) -> String {
    let version = version.as_str().to_ascii_lowercase();
    match index {
        Some(index) => format!("{version}_held_{index}.dwg"),
        None => format!("{version}_not_held.dwg"),
    }
}

#[test]
fn a_dwg_escape_the_page_can_hold_is_decoded() {
    for version in [DxfVersion::AC1015, DxfVersion::AC1018] {
        for (index, ((page, _), want)) in HELD.into_iter().zip(HELD_DECODED).enumerate() {
            let back = read_dwg(&dwg_fixture_name(version, Some(index)));
            assert_eq!(back.version, version);
            assert_eq!(back.header.code_page, page, "{version:?} {page}");
            assert_eq!(first_text(&back), want, "{version:?} {page}");
        }
    }
}

#[test]
fn a_dwg_escape_the_page_cannot_hold_is_decoded() {
    let back = read_dwg(&dwg_fixture_name(DxfVersion::AC1015, None));
    assert_eq!(first_text(&back), "\u{2205} x");
}

#[test]
fn the_dwg_header_reads_the_page_the_entities_do() {
    for (index, want) in [(Some(0), "94\u{B0}"), (None, "\u{2205} x")] {
        let back = read_dwg(&dwg_fixture_name(DxfVersion::AC1015, index));
        assert_eq!(back.header.dim_post, want, "header: {index:?}");
        assert_eq!(first_text(&back), want, "entity: {index:?}");
    }
}

/// Some writers escape every non-ASCII character to keep a pre-2007 DXF in
/// ASCII; AutoCAD reads the characters.
#[test]
fn a_dxf_escape_the_page_can_hold_is_decoded() {
    for ((page, text), want) in HELD.into_iter().zip(HELD_DECODED) {
        let back = read_dxf(page, text);
        assert_eq!(first_text(&back), want, "{page}");
        assert_eq!(back.header.dim_post, want, "{page} header");
    }
}

#[test]
fn a_dxf_escape_the_page_cannot_hold_is_decoded() {
    let back = read_dxf("ANSI_1252", "\\U+2205 x");
    assert_eq!(first_text(&back), "\u{2205} x");
}

#[test]
fn a_character_the_page_cannot_hold_still_round_trips() {
    for version in [DxfVersion::AC1015, DxfVersion::AC1018] {
        let doc = doc_with("\u{2205}45,6", "ANSI_1252", version);
        assert_eq!(first_text(&dwg_round_trip(&doc)), "\u{2205}45,6");
        assert_eq!(first_text(&dxf_round_trip(&doc)), "\u{2205}45,6");
    }
}
