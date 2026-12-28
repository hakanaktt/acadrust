//! A DWG before 2007 frames an extended-data string with a one-byte length, so it holds at most 255 bytes, and a
//! character outside the drawing's code page takes seven of them. A longer string must not break the values around
//! it without a word: the write reports it. A string at the limit is written and read back unchanged.

use std::io::Cursor;

use acadrust::entities::{Circle, EntityType};
use acadrust::tables::{AppId, Layer};
use acadrust::types::DxfVersion;
use acadrust::xdata::{ExtendedDataRecord, XDataValue};
use acadrust::{CadDocument, DwgReader, DwgWriter};

const APP: &str = "ACME_TEXT";
const LAYER_APP: &str = "AcAecLayerStandard";

fn with_xdata(version: DxfVersion, text: &str) -> CadDocument {
    let mut doc = CadDocument::new();
    doc.version = version;
    doc.app_ids.add(AppId::new(APP)).unwrap();
    let mut circle = Circle::from_coords(0.0, 0.0, 0.0, 1.0);
    let mut record = ExtendedDataRecord::new(APP);
    record.add_value(XDataValue::String(text.to_string()));
    record.add_value(XDataValue::Integer16(7));
    circle.common.extras_mut().extended_data.add_record(record);
    doc.add_entity(EntityType::Circle(circle)).unwrap();
    doc
}

fn with_description(version: DxfVersion, text: &str) -> CadDocument {
    let mut doc = CadDocument::new();
    doc.version = version;
    let mut layer = Layer::new("WALLS");
    layer.description = text.to_string();
    doc.layers.add(layer).unwrap();
    doc
}

fn save(doc: &CadDocument) -> acadrust::error::Result<CadDocument> {
    let mut out = Cursor::new(Vec::new());
    DwgWriter::write_to_writer(&mut out, doc)?;
    Ok(DwgReader::from_stream(Cursor::new(out.into_inner()))
        .read()
        .unwrap())
}

fn xdata(doc: &CadDocument) -> Option<Vec<XDataValue>> {
    doc.entities().find_map(|e| match e {
        EntityType::Circle(c) => c
            .common
            .extended_data()
            .get_record(APP)
            .map(|r| r.values.clone()),
        _ => None,
    })
}

fn description(doc: &CadDocument) -> String {
    doc.layers.get("WALLS").unwrap().description.clone()
}

/// 256 bytes of plain text, and 40 characters that take 280 bytes as escapes.
fn too_long() -> [String; 2] {
    ["x".repeat(256), "墙".repeat(40)]
}

#[test]
fn an_xdata_string_over_the_limit_is_reported() {
    for version in [DxfVersion::AC1015, DxfVersion::AC1018] {
        for text in too_long() {
            match save(&with_xdata(version, &text)) {
                Ok(back) => panic!("{version:?}: written, and read back as {:?}", xdata(&back)),
                Err(e) => assert!(e.to_string().contains(APP), "{version:?}: {e}"),
            }
        }
    }
}

#[test]
fn a_layer_description_over_the_limit_is_reported() {
    for version in [DxfVersion::AC1015, DxfVersion::AC1018] {
        for text in too_long() {
            match save(&with_description(version, &text)) {
                Ok(back) => panic!(
                    "{version:?}: written, and read back as {:?}",
                    description(&back)
                ),
                Err(e) => assert!(e.to_string().contains(LAYER_APP), "{version:?}: {e}"),
            }
        }
    }
}

#[test]
fn strings_the_format_holds_are_written_unchanged() {
    let at_limit = ["x".repeat(255), "墙".repeat(36)];
    let cases = [DxfVersion::AC1015, DxfVersion::AC1018]
        .into_iter()
        .flat_map(|v| at_limit.iter().map(move |t| (v, t.clone())))
        // From 2007 the length is two bytes and the text UTF-16.
        .chain(too_long().map(|t| (DxfVersion::AC1032, t)));
    for (version, text) in cases {
        let back = save(&with_xdata(version, &text)).unwrap();
        let expected = vec![XDataValue::String(text.clone()), XDataValue::Integer16(7)];
        assert_eq!(xdata(&back), Some(expected), "{version:?}");
        let back = save(&with_description(version, &text)).unwrap();
        assert_eq!(description(&back), text, "{version:?}");
    }
}

#[test]
fn a_description_shortened_after_the_read_is_written() {
    let long = with_description(DxfVersion::AC1032, &"x".repeat(256));
    let mut doc = save(&long).unwrap();
    doc.layers.get_mut("WALLS").unwrap().description = "Walls".to_string();
    doc.version = DxfVersion::AC1018;
    assert_eq!(description(&save(&doc).unwrap()), "Walls");
}

/// Data read from a DWG is written back as it was, in the page it names itself.
#[test]
fn unedited_data_is_not_measured_in_another_code_page() {
    let text = "é".repeat(255);
    let mut doc = save(&with_xdata(DxfVersion::AC1018, &text)).unwrap();
    doc.header.code_page = "ANSI_936".to_string();
    let expected = vec![XDataValue::String(text), XDataValue::Integer16(7)];
    assert_eq!(xdata(&save(&doc).unwrap()), Some(expected));
}
