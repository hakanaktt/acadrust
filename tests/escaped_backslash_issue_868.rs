//! Repro for issue #868: a pre-2007 drawing keeps a backslash that would start
//! an escape by writing it as `\U+005C`, and the reader decodes that once
//! (#260), so `\U+005CU+00E7` reads as the seven characters `\U+00E7`. Saving
//! that text to a pre-2007 drawing again must give back the same characters,
//! not `ç`. R2007 and later text is UTF-8 or UTF-16 and keeps a `\U+XXXX` as
//! text, so the writer leaves it alone there.
//!
//! The inputs are hand-written DXF files, so no writer is involved in making
//! them.

use acadrust::entities::{EntityType, Text};
use acadrust::io::dxf::{DxfReader, DxfWriter};
use acadrust::types::{DxfVersion, Vector3};
use acadrust::{CadDocument, DwgReader, DwgWriter};
use std::io::Cursor;

/// The versions the hand-written inputs are read as.
const READ: [DxfVersion; 2] = [DxfVersion::AC1015, DxfVersion::AC1018];

/// Pre-2007 versions this crate writes: all of them as DXF, all but AC1009 as
/// DWG.
///
/// An AC1009 DWG is left out: reading one decodes its escapes a second time
/// (the R12 reader decodes the strings, then reads them back through a DXF),
/// which is a reader matter, not the writer's.
const EARLY: [DxfVersion; 4] = [
    DxfVersion::AC1009,
    DxfVersion::AC1014,
    DxfVersion::AC1015,
    DxfVersion::AC1018,
];

const LATE: [DxfVersion; 2] = [DxfVersion::AC1021, DxfVersion::AC1032];

/// A value as the DXF holds it, and the text the reader makes of it.
const ESCAPED: [(&str, &str); 6] = [
    (r"\U+005CU+00E7", r"\U+00E7"),
    (r"\U+005CU+00e7", r"\U+00e7"),
    (r"\U+005CM+5BCFE", r"\M+5BCFE"),
    (r"\U+005CU+D83D\U+005CU+DE00", r"\U+D83D\U+DE00"),
    // An escaped backslash next to a real escape: only the first is kept.
    (r"94\U+005CU+00B0 \U+2205", "94\\U+00B0 \u{2205}"),
    (r"\U+005C\U+005CU+0041", r"\\U+0041"),
];

/// A minimal pre-2007 DXF with one TEXT, the value also in `$DIMPOST`.
fn dxf(version: &str, page: &str, value: &str) -> Vec<u8> {
    format!(
        "0\nSECTION\n2\nHEADER\n9\n$ACADVER\n1\n{version}\n9\n$DWGCODEPAGE\n3\n{page}\n\
         9\n$DIMPOST\n1\n{value}\n0\nENDSEC\n0\nSECTION\n2\nENTITIES\n0\nTEXT\n5\n30\n\
         100\nAcDbEntity\n8\n0\n100\nAcDbText\n10\n0\n20\n0\n30\n0\n40\n1\n1\n{value}\n\
         100\nAcDbText\n0\nENDSEC\n0\nEOF\n"
    )
    .into_bytes()
}

fn read_dxf(bytes: Vec<u8>) -> CadDocument {
    DxfReader::from_reader(Cursor::new(bytes))
        .unwrap()
        .read()
        .unwrap()
}

fn first_text(doc: &CadDocument) -> String {
    doc.entities()
        .find_map(|e| match e {
            EntityType::Text(t) => Some(t.value.clone()),
            _ => None,
        })
        .expect("a TEXT entity")
}

fn dxf_bytes(doc: &CadDocument, version: DxfVersion) -> Vec<u8> {
    let mut doc = doc.clone();
    doc.version = version;
    DxfWriter::new(&doc)
        .with_version(version)
        .write_to_vec()
        .unwrap()
}

fn save_dxf(doc: &CadDocument, version: DxfVersion) -> CadDocument {
    read_dxf(dxf_bytes(doc, version))
}

fn save_dwg(doc: &CadDocument, version: DxfVersion) -> CadDocument {
    let mut doc = doc.clone();
    doc.version = version;
    let bytes = DwgWriter::write_to_vec(&doc).unwrap();
    DwgReader::from_stream(Cursor::new(bytes)).read().unwrap()
}

/// Whether `line` is one whole line of the ASCII DXF `bytes`.
fn has_line(bytes: &[u8], line: &str) -> bool {
    let needle = format!("\r\n{line}\r\n");
    bytes
        .windows(needle.len())
        .any(|window| window == needle.as_bytes())
}

fn doc_with(text: &str, page: &str) -> CadDocument {
    let mut doc = CadDocument::with_version(DxfVersion::AC1015);
    doc.header.code_page = page.to_string();
    doc.header.dim_post = text.to_string();
    doc.add_entity(EntityType::Text(Box::new(Text::with_value(
        text,
        Vector3::new(0.0, 0.0, 0.0),
    ))))
    .unwrap();
    doc
}

fn assert_saves_back(doc: &CadDocument, want: &str, context: &str) {
    for version in EARLY {
        let back = save_dxf(doc, version);
        assert_eq!(first_text(&back), want, "DXF {version:?}, {context}");
        // An R12 DXF keeps no `$DIMPOST`, and an R12 DWG is left out (see
        // `EARLY`), so AC1009 checks the DXF TEXT only.
        if version == DxfVersion::AC1009 {
            continue;
        }
        assert_eq!(
            back.header.dim_post, want,
            "DXF {version:?} header, {context}"
        );
        let back = save_dwg(doc, version);
        assert_eq!(first_text(&back), want, "DWG {version:?}, {context}");
        assert_eq!(
            back.header.dim_post, want,
            "DWG {version:?} header, {context}"
        );
    }
}

/// Control, green before and after the fix.
#[test]
fn control_an_escaped_backslash_is_read_once() {
    for read in READ {
        for (held, want) in ESCAPED {
            let doc = read_dxf(dxf(read.as_str(), "ANSI_1252", held));
            assert_eq!(doc.version, read);
            assert_eq!(first_text(&doc), want, "{read:?} {held}");
            assert_eq!(doc.header.dim_post, want, "{read:?} {held} header");
        }
    }
}

#[test]
fn an_escaped_backslash_survives_a_pre2007_save() {
    for read in READ {
        for (held, want) in ESCAPED {
            let doc = read_dxf(dxf(read.as_str(), "ANSI_1252", held));
            assert_saves_back(&doc, want, &format!("read as {read:?}: {held}"));
        }
    }
}

/// `ASCII` names no legacy code page, so the DXF text is written as UTF-8, and
/// its escapes are still decoded on reading.
#[test]
fn an_escaped_backslash_survives_a_pre2007_save_in_an_ascii_page() {
    for read in READ {
        for (held, want) in ESCAPED {
            let doc = read_dxf(dxf(read.as_str(), "ASCII", held));
            assert_eq!(first_text(&doc), want, "{read:?} {held}");
            assert_saves_back(&doc, want, &format!("ASCII, read as {read:?}: {held}"));
        }
    }
}

/// The same text made in code rather than read from a file.
#[test]
fn text_that_looks_like_an_escape_survives_a_pre2007_save() {
    for page in ["ANSI_1252", "ANSI_1250", "ANSI_932", "ASCII"] {
        for (_, text) in ESCAPED {
            assert_saves_back(&doc_with(text, page), text, page);
        }
    }
}

/// Control, green before and after the fix: text without a sequence the reader
/// would decode is written byte for byte.
#[test]
fn control_text_without_an_escape_is_written_as_it_is() {
    for text in [
        "\\",
        r"C:\dwg\Utils\a.dwg",
        r"\P\U+00E\U+GGGG",
        r"end\U+00E",
        r"\M+9BCFE \M+5BCF \M+",
        r"\u+00e7 \m+5bcfe",
        r"trailing\",
        "50%%d \\",
    ] {
        let doc = doc_with(text, "ANSI_1252");
        for version in EARLY {
            let bytes = dxf_bytes(&doc, version);
            assert!(has_line(&bytes, text), "DXF {version:?}: {text}");
        }
        assert_saves_back(&doc, text, text);
    }
}

/// Control, green before and after the fix.
#[test]
fn control_a_character_the_page_cannot_hold_still_round_trips() {
    for (page, text) in [
        ("ANSI_1252", "\u{2205}45,6 \u{4e2d} \u{1F600}"),
        ("ANSI_1252", "\u{c9}lectricit\u{e9} 94\u{b0}"),
        ("ANSI_1250", "A\u{104}B \u{2205}"),
        ("ANSI_932", "\u{4ef6}\u{53f7} \u{a5}"),
    ] {
        assert_saves_back(&doc_with(text, page), text, page);
    }
}

/// Control, green before and after the fix: R2007+ text is written as it is,
/// since UTF-8 in a DXF decodes no `\U+XXXX`.
#[test]
fn control_late_output_leaves_the_text_alone() {
    for read in READ {
        for (held, want) in ESCAPED {
            let doc = read_dxf(dxf(read.as_str(), "ANSI_1252", held));
            for version in LATE {
                let bytes = dxf_bytes(&doc, version);
                assert!(has_line(&bytes, want), "DXF {version:?}: {held}");
                // R2007+ readers still decode `\M+`
                // (`a_late_drawing_still_decodes_a_mif_escape`), so only the
                // bytes are checked for that value.
                if !want.contains("\\M+") {
                    assert_eq!(first_text(&read_dxf(bytes)), want, "DXF {version:?}");
                    assert_eq!(
                        first_text(&save_dwg(&doc, version)),
                        want,
                        "DWG {version:?}"
                    );
                }
            }
        }
    }
}
