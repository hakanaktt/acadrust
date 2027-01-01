//! Before R2007 the bytes of an MTEXT after a font switch with a character set (`\fTahoma|b0|i0|c238|p34;`) are in the
//! code page of that set, whatever the drawing's is; elsewhere they are in the drawing's. AutoCAD 2025 reads them so,
//! and writes a character outside ASCII in such a part as `\U+XXXX`.

use acadrust::entities::{EntityType, MText};
use acadrust::io::dwg::dwg_reference_type::DwgReferenceType;
use acadrust::io::dwg::dwg_stream_readers::bit_reader::DwgBitReader;
use acadrust::io::dwg::dwg_stream_readers::merged_reader::DwgMergedReader;
use acadrust::io::dwg::dwg_stream_readers::object_reader::entities::read_mtext;
use acadrust::io::dwg::dwg_stream_writers::bit_writer::DwgBitWriter;
use acadrust::io::dwg::DwgVersion;
use acadrust::io::dxf::code_page::encoding_from_code_page;
use acadrust::types::{DxfVersion, Vector3};
use acadrust::{CadDocument, DwgReader, DwgWriter};
use std::io::Cursor;

/// The text of an R2000 MTEXT record with these bytes, in a drawing of the code page.
fn read(bytes: &[u8], code_page: &str) -> String {
    let dxf = DxfVersion::AC1015;
    let version = DwgVersion::from_dxf_version(dxf).unwrap();
    let mut main = DwgBitWriter::new(version, dxf);
    main.write_3bit_double(Vector3::ZERO);
    main.write_3bit_double(Vector3::UNIT_Z);
    main.write_3bit_double(Vector3::UNIT_X);
    main.write_bit_double(0.0); // width
    main.write_bit_double(2.5); // height
    main.write_bit_short(1);
    main.write_bit_short(1);
    main.write_bit_double(0.0); // extents
    main.write_bit_double(0.0);
    main.write_bit_short(bytes.len() as i16);
    main.write_bytes(bytes);
    main.write_bit_short(1); // line spacing
    main.write_bit_double(1.0);
    main.write_bit(false);
    let mut handles = DwgBitWriter::new(version, dxf);
    handles.write_handle(DwgReferenceType::HardPointer, 0x11);
    let encoding = encoding_from_code_page(code_page).unwrap();
    let mut reader = DwgMergedReader::from_readers(
        DwgBitReader::with_encoding(main.take_bytes(), version, dxf, encoding),
        None,
        Some(DwgBitReader::new(handles.take_bytes(), version, dxf)),
        dxf,
    );
    read_mtext(&mut reader, version, dxf).value
}

/// The byte F9 is `ů` in the Central European code page, `ù` in the Western and `щ` in the Cyrillic one.
#[test]
fn bytes_after_a_font_with_a_character_set_are_in_its_code_page() {
    let cases: [(&[u8], &str, &str); 8] = [
        // The font's own name is still in the one before.
        (
            b"{\\f\xCB\xCE\xCC\xE5|b0|i0|c0|p2;\xCB\xCE} \xCB\xCE",
            "ANSI_936",
            "{\\f宋体|b0|i0|c0|p2;ËÎ} 宋",
        ),
        (
            b"{\\fTahoma|b0|i0|c0|p32;\xF9} \xF9",
            "ANSI_1250",
            "{\\fTahoma|b0|i0|c0|p32;ù} ů",
        ),
        (
            b"{\\fTahoma|b0|i0|c238|p32;\xF9} \xF9",
            "ANSI_1252",
            "{\\fTahoma|b0|i0|c238|p32;ů} ù",
        ),
        (
            b"\\fTahoma|b0|i0|c204|p32;\xF9",
            "ANSI_1250",
            "\\fTahoma|b0|i0|c204|p32;щ",
        ),
        // A shape font without a set keeps what is there.
        (
            b"{\\fTahoma|b0|i0|c0|p32;\xF9\\Fsimplex.shx;\xF9}",
            "ANSI_1250",
            "{\\fTahoma|b0|i0|c0|p32;ù\\Fsimplex.shx;ù}",
        ),
        (b"{\\Fsimplex.shx;\xF9}", "ANSI_1250", "{\\Fsimplex.shx;ů}"),
        (
            b"{\\Fsimplex.shx|c0;\xF9}",
            "ANSI_1250",
            "{\\Fsimplex.shx|c0;ù}",
        ),
        // Written braces and backslashes neither open nor close a part.
        (
            b"{\\fTahoma|b0|i0|c0|p32;\\}\\\\\xF9} \xF9",
            "ANSI_1250",
            "{\\fTahoma|b0|i0|c0|p32;\\}\\\\ù} ů",
        ),
    ];
    for (bytes, code_page, wanted) in cases {
        assert_eq!(read(bytes, code_page), wanted, "{code_page}");
    }
}

fn r2000(text: &str, code_page: &str) -> Vec<u8> {
    let mut document = CadDocument::with_version(DxfVersion::AC1015);
    document.header.code_page = code_page.into();
    let mut mtext = MText::new();
    mtext.value = text.into();
    document
        .add_entity(EntityType::MText(Box::new(mtext)))
        .unwrap();
    DwgWriter::write_to_vec(&document).unwrap()
}

/// Whether the ASCII text is in the file, on any bit.
fn holds(file: &[u8], text: &str) -> bool {
    let bits =
        |bytes: &[u8]| -> String { bytes.iter().map(|byte| format!("{byte:08b}")).collect() };
    bits(file).contains(&bits(text.as_bytes()))
}

#[test]
fn a_letter_in_such_a_part_is_written_as_an_escape() {
    // The drawing's own code page has both letters.
    let western = r2000("{\\fTahoma|b0|i0|c204|p32;à}", "ANSI_1252");
    assert!(holds(&western, "|c204|p32;\\U+00E0}"));
    let central = r2000("{\\fTahoma|b0|i0|c0|p32;ů} ů", "ANSI_1250");
    assert!(holds(&central, "|c0|p32;\\U+016F} "));
    // The system's own set (1) is that of the computer that reads the file.
    let own = r2000("{\\fTahoma|b0|i0|c1|p32;ů}", "ANSI_1250");
    assert!(holds(&own, "|c1|p32;\\U+016F}"));
}

#[test]
fn such_text_comes_back_from_an_older_dwg() {
    for code_page in ["ANSI_1250", "ANSI_1252"] {
        for text in [
            "ůà {\\fTahoma|b0|i0|c0|p32;ůà} ůà",
            "ůà {\\fTahoma|b0|i0|c238|p32;ůà\\Fsimplex.shx;ů} ůà",
        ] {
            let file = r2000(text, code_page);
            let back = DwgReader::from_stream(Cursor::new(file)).read().unwrap();
            let found = back.entities().find_map(|entity| match entity {
                EntityType::MText(mtext) => Some(mtext.value.clone()),
                _ => None,
            });
            assert_eq!(found.as_deref(), Some(text), "{code_page}");
        }
    }
}
