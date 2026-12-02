//! In a pre-2007 drawing, `\U+XXXX` is a transport escape for a character the
//! drawing's code page cannot hold. The writer never escapes a character the
//! page can hold, but a `\U+XXXX` the file does contain for one is decoded all
//! the same, in a DXF as in a DWG: AutoCAD 2027 does so (#260). A backslash
//! in the drawing's own text is never written as the start of an escape
//! (#868).

use acadrust::entities::{EntityType, Text};
use acadrust::io::dxf::{DxfReader, DxfWriter};
use acadrust::types::{DxfVersion, Vector3};
use acadrust::{CadDocument, DwgReader, DwgWriter};
use std::io::Cursor;

fn doc_with(text: &str, page: &str, version: DxfVersion) -> CadDocument {
    let mut doc = CadDocument::with_version(version);
    doc.header.code_page = page.to_string();
    doc.header.dim_post = text.to_string();
    doc.add_entity(EntityType::Text(Text::with_value(
        text,
        Vector3::new(0.0, 0.0, 0.0),
    )))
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

const HELD: [(&str, &str); 3] = [
    ("ANSI_1252", "94\\U+00B0"),
    ("ANSI_1252", "94\\U+00b0"),
    ("ANSI_1250", "A\\U+0104B"),
];

const HELD_DECODED: [&str; 3] = ["94\u{B0}", "94\u{B0}", "A\u{104}B"];

/// A pre-2007 DXF whose TEXT value and `$DIMPOST` hold `escape` as written,
/// as another program would write it. The document's own text is never an
/// escape: the writer keeps a literal backslash literal (#868).
fn dxf_with_escape(escape: &str, page: &str) -> CadDocument {
    const MARK: &str = "QQMARKQQ";
    let bytes = DxfWriter::new(&doc_with(MARK, page, DxfVersion::AC1015))
        .write_to_vec()
        .unwrap();
    let text = String::from_utf8_lossy(&bytes).replace(MARK, escape);
    DxfReader::from_reader(Cursor::new(text.into_bytes()))
        .unwrap()
        .read()
        .unwrap()
}

/// What the pre-2007 DWG reader makes of a string's bytes.
fn dwg_decode(bytes: &str, page: &str) -> String {
    let encoding = acadrust::io::dxf::code_page::encoding_from_code_page(page).unwrap();
    acadrust::io::dwg::dwg_stream_readers::bit_reader::DwgBitReader::with_encoding(
        Vec::new(),
        acadrust::io::dwg::DwgVersion::AC15,
        DxfVersion::AC1015,
        encoding,
    )
    .decode_legacy_text(bytes.as_bytes())
}

#[test]
fn a_dwg_escape_the_page_can_hold_is_decoded() {
    for ((page, text), want) in HELD.into_iter().zip(HELD_DECODED) {
        assert_eq!(dwg_decode(text, page), want, "{page}");
    }
}

#[test]
fn a_dwg_escape_the_page_cannot_hold_is_decoded() {
    assert_eq!(dwg_decode("\\U+2205 x", "ANSI_1252"), "\u{2205} x");
}

#[test]
fn the_dwg_header_reads_the_page_the_entities_do() {
    for value in ["94\u{B0}", "\u{2205} x"] {
        let back = dwg_round_trip(&doc_with(value, "ANSI_1252", DxfVersion::AC1015));
        assert_eq!(back.header.dim_post, value, "header: {value:?}");
        assert_eq!(first_text(&back), value, "entity: {value:?}");
    }
}

/// Some writers escape every non-ASCII character to keep a pre-2007 DXF in
/// ASCII; AutoCAD reads the characters.
#[test]
fn a_dxf_escape_the_page_can_hold_is_decoded() {
    for ((page, text), want) in HELD.into_iter().zip(HELD_DECODED) {
        let back = dxf_with_escape(text, page);
        assert_eq!(first_text(&back), want, "{page}");
        assert_eq!(back.header.dim_post, want, "{page}");
    }
}

#[test]
fn a_dxf_escape_the_page_cannot_hold_is_decoded() {
    let back = dxf_with_escape("\\U+2205 x", "ANSI_1252");
    assert_eq!(first_text(&back), "\u{2205} x");
}

/// A literal `\U+00E7` or `\M+5BCFE` in the drawing is saved as
/// `\U+005C...`, so it reads back unchanged in DXF and DWG (#868).
#[test]
fn a_literal_escape_survives_a_save() {
    for text in ["\\U+00E7", "\\M+5BCFE", "a\\b"] {
        for version in [DxfVersion::AC1015, DxfVersion::AC1018] {
            let doc = doc_with(text, "ANSI_1252", version);
            assert_eq!(first_text(&dwg_round_trip(&doc)), text, "dwg {version:?}");
            assert_eq!(first_text(&dxf_round_trip(&doc)), text, "dxf {version:?}");
        }
    }
}

#[test]
fn a_character_the_page_cannot_hold_still_round_trips() {
    for version in [DxfVersion::AC1015, DxfVersion::AC1018] {
        let doc = doc_with("\u{2205}45,6", "ANSI_1252", version);
        assert_eq!(first_text(&dwg_round_trip(&doc)), "\u{2205}45,6");
        assert_eq!(first_text(&dxf_round_trip(&doc)), "\u{2205}45,6");
    }
}
