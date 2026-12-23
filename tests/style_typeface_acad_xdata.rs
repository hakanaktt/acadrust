//! A TrueType STYLE keeps its `ACAD` xdata record (font family + flags) in
//! `object_xdata` after a DWG read, as it does after a DXF read.
//!
//! The DWG reader moved the record into the fields `true_type_font` /
//! `true_type_font_flags` and dropped the EED block, while the DXF reader
//! left the record in `object_xdata` next to the fields: the model after a
//! read depended on the input format of the same drawing.

use std::io::Cursor;

use acadrust::tables::TextStyle;
use acadrust::types::DxfVersion;
use acadrust::xdata::{ExtendedDataRecord, XDataValue};
use acadrust::{CadDocument, DwgReader, DwgWriter, DxfReader, DxfWriter};

const FONT_FLAGS: i32 = 0x0300_0022;

fn document(version: DxfVersion) -> CadDocument {
    let mut document = CadDocument::with_version(version);
    let mut style = TextStyle::with_truetype("StyledFont", "Arial");
    style.handle = document.allocate_handle();
    style.true_type_font_flags = FONT_FLAGS;
    document.text_styles.add(style).unwrap();
    document
}

fn dwg_roundtrip(document: &CadDocument) -> CadDocument {
    DwgReader::from_stream(Cursor::new(DwgWriter::write_to_vec(document).unwrap()))
        .read()
        .unwrap()
}

fn dxf_roundtrip(document: &CadDocument) -> CadDocument {
    DxfReader::from_reader(Cursor::new(
        DxfWriter::new(document).write_to_vec().unwrap(),
    ))
    .unwrap()
    .read()
    .unwrap()
}

/// The `ACAD` xdata record of the style named `StyledFont`.
fn style_acad_record(document: &CadDocument) -> Option<ExtendedDataRecord> {
    let style = document.text_styles.get("StyledFont").unwrap();
    document
        .object_xdata(style.handle)
        .and_then(|data| data.get_record("ACAD"))
        .cloned()
}

#[test]
fn truetype_style_keeps_its_acad_record_in_object_xdata_after_a_dwg_read() {
    for version in [
        DxfVersion::AC1015,
        DxfVersion::AC1018,
        DxfVersion::AC1021,
        DxfVersion::AC1032,
    ] {
        let loaded = dwg_roundtrip(&document(version));
        let style = loaded.text_styles.get("StyledFont").unwrap();
        assert_eq!(style.true_type_font, "Arial", "{version:?}");
        assert_eq!(style.true_type_font_flags, FONT_FLAGS, "{version:?}");
        let record = style_acad_record(&loaded).unwrap_or_else(|| {
            panic!("no ACAD record in object_xdata after a DWG read {version:?}")
        });
        assert_eq!(
            record.values,
            vec![
                XDataValue::String("Arial".to_string()),
                XDataValue::Integer32(FONT_FLAGS),
            ],
            "{version:?}"
        );
    }
}

#[test]
fn dxf_and_dwg_reads_leave_the_same_acad_record() {
    for version in [
        DxfVersion::AC1015,
        DxfVersion::AC1018,
        DxfVersion::AC1021,
        DxfVersion::AC1032,
    ] {
        let source = document(version);
        let from_dwg = style_acad_record(&dwg_roundtrip(&source));
        let from_dxf = style_acad_record(&dxf_roundtrip(&source));
        assert_eq!(from_dwg, from_dxf, "{version:?}");
    }
}
