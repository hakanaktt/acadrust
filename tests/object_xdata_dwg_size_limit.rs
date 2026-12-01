//! Follow-up to #842 for XDATA on non-entity objects (table records, dictionaries and the like, held in
//! `CadDocument::object_xdata`). One application's XDATA block holds at most 32,767 bytes in DWG; a larger record
//! must be reported by the write, not left out of the file. A record under the limit is written unchanged.

use std::io::Cursor;

use acadrust::tables::AppId;
use acadrust::types::{DxfVersion, Handle};
use acadrust::xdata::{ExtendedDataRecord, XDataValue};
use acadrust::{CadDocument, DwgReader, DwgWriter};

const APP: &str = "ACME_BIG";

/// A drawing whose layer "0" carries `strings` XDATA strings of 100 characters each.
fn drawing(version: DxfVersion, strings: usize) -> (CadDocument, Handle) {
    let mut doc = CadDocument::new();
    doc.version = version;
    doc.app_ids.add(AppId::new(APP)).unwrap();
    let layer = doc.layers.get("0").unwrap().handle;
    let mut record = ExtendedDataRecord::new(APP);
    for i in 0..strings {
        record.add_value(XDataValue::String(format!("{i:06}{}", "x".repeat(94))));
    }
    doc.set_object_xdata_record(layer, record);
    (doc, layer)
}

fn write(doc: &CadDocument) -> acadrust::Result<Vec<u8>> {
    let mut out = Cursor::new(Vec::new());
    DwgWriter::write_to_writer(&mut out, doc)?;
    Ok(out.into_inner())
}

fn layer_xdata_len(bytes: Vec<u8>) -> Option<usize> {
    let back = DwgReader::from_stream(Cursor::new(bytes)).read().unwrap();
    let layer = back.layers.get("0").unwrap().handle;
    let len = back
        .object_xdata(layer)
        .and_then(|xdata| xdata.get_record(APP))
        .map(|record| record.values.len());
    len
}

#[test]
fn object_xdata_over_the_dwg_block_limit_is_reported_not_dropped() {
    // 400 strings of 100 characters: about 41 KB as code-page text, about 81 KB as UTF-16
    for version in [DxfVersion::AC1018, DxfVersion::AC1032] {
        let (doc, layer) = drawing(version, 400);
        match write(&doc) {
            Ok(bytes) => panic!(
                "{version:?}: the write succeeded and layer 0 has {:?} of 400 values for {APP}",
                layer_xdata_len(bytes)
            ),
            Err(e) => {
                let message = e.to_string();
                assert!(message.contains(APP), "{version:?}: the error names the application: {message}");
                assert!(
                    message.contains(&layer.to_string()),
                    "{version:?}: the error names the layer's handle {layer}: {message}"
                );
            }
        }
    }
}

#[test]
fn object_xdata_under_the_dwg_block_limit_is_written_unchanged() {
    // 100 strings: about 10 KB as code-page text, about 20 KB as UTF-16
    for version in [DxfVersion::AC1018, DxfVersion::AC1032] {
        let (doc, _) = drawing(version, 100);
        let bytes = write(&doc).unwrap_or_else(|e| panic!("{version:?}: {e}"));
        assert_eq!(layer_xdata_len(bytes), Some(100), "{version:?}");
    }
}
