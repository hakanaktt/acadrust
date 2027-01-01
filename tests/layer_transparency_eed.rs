use acadrust::types::Transparency;
use acadrust::xdata::{ExtendedDataRecord, XDataValue};
use acadrust::{CadDocument, DwgReader, DwgWriter, DxfVersion};
use std::io::Cursor;

fn cycle(doc: &CadDocument) -> CadDocument {
    let bytes = DwgWriter::write_to_vec(doc).unwrap();
    DwgReader::from_stream(Cursor::new(bytes)).read().unwrap()
}

#[test]
fn layer_keeps_packed_zero_until_edited() {
    let mut doc = CadDocument::with_version(DxfVersion::AC1027);
    let handle = doc.layers.get("0").unwrap().handle;
    let mut record = ExtendedDataRecord::new("AcCmTransparency");
    record.add_value(XDataValue::Integer32(0));
    doc.set_object_xdata_record(handle, record);
    let mut original = cycle(&cycle(&doc));
    assert_eq!(
        original
            .object_xdata(handle)
            .unwrap()
            .get_record("AcCmTransparency")
            .unwrap()
            .values,
        vec![XDataValue::Integer32(0)]
    );
    original.layers.get_mut("0").unwrap().transparency = Transparency::T_50;
    assert_eq!(
        cycle(&original).layers.get("0").unwrap().transparency,
        Transparency::T_50
    );
}

#[test]
fn unchanged_description_keeps_its_position_relative_to_transparency() {
    let mut doc = CadDocument::with_version(DxfVersion::AC1027);
    let handle = doc.layers.get("0").unwrap().handle;
    let mut desc = ExtendedDataRecord::new("AcAecLayerStandard");
    desc.add_value(XDataValue::String(String::new()));
    desc.add_value(XDataValue::String(String::new()));
    doc.set_object_xdata_record(handle, desc);
    let mut alpha = ExtendedDataRecord::new("AcCmTransparency");
    alpha.add_value(XDataValue::Integer32(0));
    doc.set_object_xdata_record(handle, alpha);
    let mut read = cycle(&cycle(&doc));
    assert_eq!(read.object_xdata(handle), doc.object_xdata(handle));
    read.layers.get_mut("0").unwrap().description = "Edited".into();
    assert_eq!(cycle(&read).layers.get("0").unwrap().description, "Edited");
}
