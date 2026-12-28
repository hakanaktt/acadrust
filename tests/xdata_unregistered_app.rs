//! XDATA names an application. A document whose entity carries XDATA for an application with no APPID
//! table row (the row is easy to forget: `ExtendedDataRecord::new("MY_APP")` needs no table) must keep
//! that XDATA through a write and a read, as AutoCAD does when it writes the row itself.

use std::io::Cursor;

use acadrust::entities::{EntityType, Line};
use acadrust::tables::AppId;
use acadrust::types::DxfVersion;
use acadrust::xdata::{ExtendedDataRecord, XDataValue};
use acadrust::{CadDocument, DwgReader, DwgWriter, DxfReader, DxfWriter};

const APP: &str = "MY_TEST_APP";

fn document(register: bool) -> CadDocument {
    let mut doc = CadDocument::with_version(DxfVersion::AC1032);
    if register {
        let mut app = AppId::new(APP);
        app.handle = doc.allocate_handle();
        doc.app_ids.add(app).unwrap();
    }
    let mut line = Line::new();
    let mut record = ExtendedDataRecord::new(APP);
    record.add_value(XDataValue::String("hello".into()));
    line.common.extras_mut().extended_data.upsert_record(record);
    doc.add_entity(EntityType::Line(line)).unwrap();
    doc
}

fn xdata_of(doc: &CadDocument) -> Option<Vec<XDataValue>> {
    doc.entities().find_map(|e| {
        e.common()
            .extended_data()
            .get_record(APP)
            .map(|r| r.values.clone())
    })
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

fn kept() -> Option<Vec<XDataValue>> {
    Some(vec![XDataValue::String("hello".into())])
}

#[test]
fn registered_app_xdata_survives_dwg_and_dxf() {
    let doc = document(true);
    assert_eq!(xdata_of(&dwg_round_trip(&doc)), kept());
    assert_eq!(xdata_of(&dxf_round_trip(&doc)), kept());
}

#[test]
fn unregistered_app_xdata_survives_dwg() {
    let back = dwg_round_trip(&document(false));
    assert_eq!(xdata_of(&back), kept(), "XDATA of an app with no APPID row");
    assert!(back.app_ids.contains(APP), "the row is written for it");
}

#[test]
fn unregistered_app_xdata_survives_dxf() {
    let back = dxf_round_trip(&document(false));
    assert_eq!(xdata_of(&back), kept(), "XDATA of an app with no APPID row");
    assert!(back.app_ids.contains(APP), "the row is written for it");
}

#[test]
fn writing_does_not_change_the_document() {
    let doc = document(false);
    drop(dwg_round_trip(&doc));
    drop(dxf_round_trip(&doc));
    assert!(
        !doc.app_ids.contains(APP),
        "the caller's document is left as it was"
    );
}
