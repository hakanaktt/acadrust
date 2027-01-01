//! Writes the DWG files in `tests/fixtures/legacy_escapes`: pre-2007 drawings
//! whose TEXT holds a `\U+XXXX` or `\M+nXXXX` escape as it is, for the reader
//! tests in `legacy_cif_escape_content.rs`, `issue55.rs` and
//! `r12_dwg_roundtrip.rs`.
//!
//! The writer made such files from a literal escape in the text until #868.
//! Since then it writes that backslash as `\U+005C`, so the text reads back
//! unchanged and the file holds no escape. The generator therefore only works
//! on a commit before #868; on a later one its check fails before it writes
//! anything. It runs only when `ACADRUST_WRITE_LEGACY_ESCAPE_FIXTURES` is set,
//! and passes without doing anything otherwise. See the README next to the
//! files.

use acadrust::entities::{EntityType, Text};
use acadrust::types::{DxfVersion, Vector3};
use acadrust::{CadDocument, DwgReader, DwgWriter};
use std::io::Cursor;
use std::path::PathBuf;

struct Fixture {
    name: &'static str,
    version: DxfVersion,
    page: &'static str,
    /// The TEXT value written.
    text: &'static str,
    /// Whether `text` is also written to `$DIMPOST`.
    dim_post: bool,
    /// What the reader makes of `text`.
    read_as: &'static str,
}

const fn fixture(
    name: &'static str,
    version: DxfVersion,
    page: &'static str,
    text: &'static str,
    dim_post: bool,
    read_as: &'static str,
) -> Fixture {
    Fixture {
        name,
        version,
        page,
        text,
        dim_post,
        read_as,
    }
}

const FIXTURES: [Fixture; 10] = [
    fixture(
        "ac1015_held_0.dwg",
        DxfVersion::AC1015,
        "ANSI_1252",
        "94\\U+00B0",
        true,
        "94\u{B0}",
    ),
    fixture(
        "ac1015_held_1.dwg",
        DxfVersion::AC1015,
        "ANSI_1252",
        "94\\U+00b0",
        true,
        "94\u{B0}",
    ),
    fixture(
        "ac1015_held_2.dwg",
        DxfVersion::AC1015,
        "ANSI_1250",
        "A\\U+0104B",
        true,
        "A\u{104}B",
    ),
    fixture(
        "ac1018_held_0.dwg",
        DxfVersion::AC1018,
        "ANSI_1252",
        "94\\U+00B0",
        true,
        "94\u{B0}",
    ),
    fixture(
        "ac1018_held_1.dwg",
        DxfVersion::AC1018,
        "ANSI_1252",
        "94\\U+00b0",
        true,
        "94\u{B0}",
    ),
    fixture(
        "ac1018_held_2.dwg",
        DxfVersion::AC1018,
        "ANSI_1250",
        "A\\U+0104B",
        true,
        "A\u{104}B",
    ),
    fixture(
        "ac1015_not_held.dwg",
        DxfVersion::AC1015,
        "ANSI_1252",
        "\\U+2205 x",
        true,
        "\u{2205} x",
    ),
    fixture(
        "ac1015_ansi_936_cif.dwg",
        DxfVersion::AC1015,
        "ANSI_936",
        "\\U+0E01\\U+0E02",
        false,
        "\u{E01}\u{E02}",
    ),
    fixture(
        "ac1015_ansi_936_mif.dwg",
        DxfVersion::AC1015,
        "ANSI_936",
        "\\M+5BCFE\\M+5BAC5",
        false,
        "\u{4EF6}\u{53F7}",
    ),
    // CIF escapes only: the R12 writer passes the text through a DXF it reads
    // back, which decoded a `\M+` escape before #868.
    fixture(
        "ac1009_escapes.dwg",
        DxfVersion::AC1009,
        "ANSI_1252",
        "\\U+4E2D\\U+6587 \\U+4EF6\\U+53F7",
        false,
        "\u{4E2D}\u{6587} \u{4EF6}\u{53F7}",
    ),
];

fn first_text(doc: &CadDocument) -> String {
    doc.entities()
        .find_map(|e| match e {
            EntityType::Text(t) => Some(t.value.clone()),
            _ => None,
        })
        .expect("a TEXT entity")
}

#[test]
fn write_the_dwg_fixtures() {
    if std::env::var_os("ACADRUST_WRITE_LEGACY_ESCAPE_FIXTURES").is_none() {
        return;
    }
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/legacy_escapes");
    // Check every file before writing any.
    let mut files = Vec::new();
    for f in &FIXTURES {
        let mut doc = CadDocument::with_version(f.version);
        doc.header.code_page = f.page.to_string();
        if f.dim_post {
            doc.header.dim_post = f.text.to_string();
        }
        doc.add_entity(EntityType::Text(Box::new(Text::with_value(
            f.text,
            Vector3::new(0.0, 0.0, 0.0),
        ))))
        .unwrap();
        let bytes = DwgWriter::write_to_vec(&doc).unwrap();
        let back = DwgReader::from_stream(Cursor::new(bytes.clone()))
            .read()
            .unwrap();
        assert_eq!(
            first_text(&back),
            f.read_as,
            "{}: no escape in the TEXT",
            f.name
        );
        if f.dim_post {
            assert_eq!(
                back.header.dim_post, f.read_as,
                "{}: no escape in $DIMPOST",
                f.name
            );
        }
        files.push((dir.join(f.name), bytes));
    }
    for (path, bytes) in files {
        std::fs::write(path, bytes).unwrap();
    }
}
