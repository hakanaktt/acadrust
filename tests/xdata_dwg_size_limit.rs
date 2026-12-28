//! A DWG extended-data block is framed by a signed 16-bit size, so one application's XDATA on one object can hold at
//! most 32,767 bytes. A record that encodes to more must not vanish from the written file without a word: the write
//! reports it. A record under the limit is written and read back unchanged.

use std::io::Cursor;

use acadrust::entities::{Circle, EntityType};
use acadrust::tables::AppId;
use acadrust::types::DxfVersion;
use acadrust::xdata::{ExtendedDataRecord, XDataValue};
use acadrust::{CadDocument, DwgReader, DwgWriter};

const APP: &str = "ACME_BIG";

/// A drawing with one circle carrying `strings` XDATA strings of 100 characters each.
fn drawing(version: DxfVersion, strings: usize) -> CadDocument {
    let mut doc = CadDocument::new();
    doc.version = version;
    doc.app_ids.add(AppId::new(APP)).unwrap();
    let mut circle = Circle::from_coords(0.0, 0.0, 0.0, 1.0);
    let mut record = ExtendedDataRecord::new(APP);
    for i in 0..strings {
        record.add_value(XDataValue::String(format!("{i:06}{}", "x".repeat(94))));
    }
    circle.common.extras_mut().extended_data.add_record(record);
    doc.add_entity(EntityType::Circle(circle)).unwrap();
    doc
}

fn write(doc: &CadDocument) -> acadrust::error::Result<Vec<u8>> {
    let mut out = Cursor::new(Vec::new());
    DwgWriter::write_to_writer(&mut out, doc)?;
    Ok(out.into_inner())
}

fn circle_xdata_len(bytes: Vec<u8>) -> Option<usize> {
    let back = DwgReader::from_stream(Cursor::new(bytes)).read().unwrap();
    let len = back.entities().find_map(|e| match e {
        EntityType::Circle(c) => c
            .common
            .extended_data()
            .get_record(APP)
            .map(|r| r.values.len()),
        _ => None,
    });
    len
}

#[test]
fn xdata_over_the_dwg_block_limit_is_reported_not_dropped() {
    // 400 strings of 100 characters: about 41 KB as code-page text, about 81 KB as UTF-16
    for version in [DxfVersion::AC1018, DxfVersion::AC1032] {
        let doc = drawing(version, 400);
        match write(&doc) {
            Ok(bytes) => panic!(
                "{version:?}: the write succeeded and the file has {:?} of 400 values for {APP}",
                circle_xdata_len(bytes)
            ),
            Err(e) => {
                let message = e.to_string();
                assert!(
                    message.contains(APP),
                    "{version:?}: the error names the application: {message}"
                );
            }
        }
    }
}

#[test]
fn xdata_under_the_dwg_block_limit_is_written_unchanged() {
    // 100 strings: about 10 KB as code-page text, about 20 KB as UTF-16
    for version in [DxfVersion::AC1018, DxfVersion::AC1032] {
        let doc = drawing(version, 100);
        let bytes = write(&doc).unwrap_or_else(|e| panic!("{version:?}: {e}"));
        assert_eq!(circle_xdata_len(bytes), Some(100), "{version:?}");
    }
}
