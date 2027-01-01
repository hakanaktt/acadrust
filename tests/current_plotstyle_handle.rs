//! The current named plot style (CEPSNTYPE 3 and CPSNID, DXF `$CEPSNID`)
//! survives DXF and DWG; a handle that names nothing falls back to ByLayer.

use acadrust::objects::ObjectType;
use acadrust::types::DxfVersion;
use acadrust::{CadDocument, DwgReader, DwgWriter, DxfReader, DxfWriter, Handle};
use std::io::Cursor;

/// The ACAD_PLOTSTYLENAME entry `name` of a drawing.
fn style(doc: &CadDocument, name: &str) -> Handle {
    match doc.objects.get(&doc.header.acad_plotstylename_dict_handle) {
        Some(ObjectType::DictionaryWithDefault(d)) => d
            .entries
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, h)| *h)
            .expect("style"),
        other => panic!("ACAD_PLOTSTYLENAME: {other:?}"),
    }
}

fn named() -> CadDocument {
    let mut doc = CadDocument::with_version(DxfVersion::AC1032);
    doc.header.plotstyle_mode = false;
    doc.header.current_plotstyle_type = 3;
    doc.header.current_plotstyle_handle = style(&doc, "Normal");
    doc
}

fn check(read: &CadDocument, what: &str) {
    assert_eq!(read.header.current_plotstyle_type, 3, "{what}");
    assert!(!read.header.current_plotstyle_handle.is_null(), "{what}");
    assert_eq!(
        read.header.current_plotstyle_handle,
        style(read, "Normal"),
        "{what}"
    );
}

#[test]
fn current_plotstyle_round_trips_dxf_and_dwg() {
    let doc = named();
    let dxf = DxfWriter::new(&doc).write_to_vec().unwrap();
    let text = String::from_utf8_lossy(&dxf);
    assert!(text.contains("$CEPSNID"), "the DXF names it");
    let read = DxfReader::from_reader(Cursor::new(dxf))
        .unwrap()
        .read()
        .unwrap();
    check(&read, "dxf");
    let dwg = DwgWriter::write_to_vec(&doc).unwrap();
    let read = DwgReader::from_stream(Cursor::new(dwg)).read().unwrap();
    check(&read, "dwg");
    // Read from DWG and written again.
    let dwg = DwgWriter::write_to_vec(&read).unwrap();
    let again = DwgReader::from_stream(Cursor::new(dwg)).read().unwrap();
    check(&again, "dwg twice");
}

#[test]
fn dangling_current_plotstyle_falls_back_to_bylayer() {
    let mut doc = named();
    doc.header.current_plotstyle_handle = Handle::new(0x00FF_FFFF);
    let dwg = DwgWriter::write_to_vec(&doc).unwrap();
    let read = DwgReader::from_stream(Cursor::new(dwg)).read().unwrap();
    assert_eq!(read.header.current_plotstyle_type, 0);
    assert!(read.header.current_plotstyle_handle.is_null());
}
