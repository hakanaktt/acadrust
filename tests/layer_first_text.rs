//! The data that `AcAecLayerStandard` holds on a layer is two texts, the
//! second of them the description. The first has to survive a save.

use acadrust::types::{DxfVersion, Handle};
use acadrust::xdata::{ExtendedDataRecord, XDataValue};
use acadrust::{CadDocument, DwgReader, DwgWriter, DxfReader, DxfWriter};
use std::io::Cursor;

const APP: &str = "AcAecLayerStandard";

fn through_dwg(doc: &CadDocument) -> CadDocument {
    let bytes = DwgWriter::write_to_vec(doc).unwrap();
    DwgReader::from_stream(Cursor::new(bytes)).read().unwrap()
}

fn through_dxf(doc: &CadDocument) -> CadDocument {
    let bytes = DxfWriter::new(doc).write_to_vec().unwrap();
    DxfReader::from_reader(Cursor::new(bytes)).unwrap().read().unwrap()
}

fn texts(doc: &CadDocument) -> Vec<String> {
    let layer = doc.layers.get("0").unwrap().handle;
    let record = doc.object_xdata(layer).and_then(|data| data.get_record(APP)).expect("the layer's data");
    let text = |value: &XDataValue| match value {
        XDataValue::String(text) => text.clone(),
        other => panic!("not a text: {other:?}"),
    };
    record.values.iter().map(text).collect()
}

/// A drawing read from a DWG, whose layer 0 has the texts "first" and "description".
fn source(version: DxfVersion) -> CadDocument {
    let mut doc = CadDocument::with_version(version);
    let layer = doc.layers.get_mut("0").unwrap();
    layer.description = "description".to_string();
    let handle: Handle = layer.handle;
    let mut record = ExtendedDataRecord::new(APP);
    record.values = ["first", "description"].map(|text| XDataValue::String(text.to_string())).to_vec();
    doc.set_object_xdata_record(handle, record);
    let doc = through_dwg(&doc);
    assert_eq!(texts(&doc), ["first", "description"], "the source, {version:?}");
    assert_eq!(doc.layers.get("0").unwrap().description, "description");
    doc
}

const VERSIONS: [DxfVersion; 3] = [DxfVersion::AC1015, DxfVersion::AC1024, DxfVersion::AC1032];

#[test]
fn an_unchanged_layer_keeps_both_texts_in_a_dxf() {
    let found = VERSIONS.map(|version| texts(&through_dxf(&source(version))));
    println!("\nsaved as a DXF, nothing changed: {found:?}");
    assert!(found.iter().all(|texts| *texts == ["first", "description"]), "{found:?}");
}

#[test]
fn a_new_description_leaves_the_first_text_in_a_dwg() {
    let found = VERSIONS.map(|version| {
        let mut doc = source(version);
        doc.layers.get_mut("0").unwrap().description = "changed".to_string();
        texts(&through_dwg(&doc))
    });
    println!("\nsaved as a DWG, description changed: {found:?}");
    assert!(found.iter().all(|texts| *texts == ["first", "changed"]), "{found:?}");
}

/// The description stays as it was read, and the caller changes the second text
/// in the record. Either of the two may be saved, behind the first text.
#[test]
fn a_new_second_text_in_the_record_leaves_the_first_in_a_dwg() {
    let found = VERSIONS.map(|version| {
        let mut doc = source(version);
        let handle = doc.layers.get("0").unwrap().handle;
        let mut record = ExtendedDataRecord::new(APP);
        record.values = ["first", "changed"].map(|text| XDataValue::String(text.to_string())).to_vec();
        doc.set_object_xdata_record(handle, record);
        texts(&through_dwg(&doc))
    });
    println!("\nsaved as a DWG, second text of the record changed: {found:?}");
    let is_whole = |texts: &Vec<String>| *texts == ["first", "description"] || *texts == ["first", "changed"];
    assert!(found.iter().all(is_whole), "{found:?}");
}

/// Passes: a caller who gives the whole record beside the description keeps both.
#[test]
fn a_record_given_whole_is_written_in_a_dwg() {
    for version in VERSIONS {
        let mut doc = source(version);
        let layer = doc.layers.get_mut("0").unwrap();
        layer.description = "changed".to_string();
        let handle = layer.handle;
        let mut record = ExtendedDataRecord::new(APP);
        record.values = ["first", "changed"].map(|text| XDataValue::String(text.to_string())).to_vec();
        doc.set_object_xdata_record(handle, record);
        assert_eq!(texts(&through_dwg(&doc)), ["first", "changed"], "{version:?}");
    }
}

/// Passes: an unchanged layer is right in a DWG.
#[test]
fn an_unchanged_layer_keeps_both_texts_in_a_dwg() {
    for version in VERSIONS {
        assert_eq!(texts(&through_dwg(&source(version))), ["first", "description"], "{version:?}");
    }
}

/// AutoCAD Architecture writes the name of the layer standard alone for a layer
/// without a description. The record stays as it is.
#[test]
fn a_record_of_one_text_stays_so() {
    for version in VERSIONS {
        let mut doc = CadDocument::with_version(version);
        let handle = doc.layers.get("0").unwrap().handle;
        let mut record = ExtendedDataRecord::new(APP);
        record.values = vec![XDataValue::String("NCSv2".to_string())];
        doc.set_object_xdata_record(handle, record);
        let doc = through_dwg(&doc);
        assert_eq!(texts(&doc), ["NCSv2"], "{version:?}");
        assert_eq!(texts(&through_dxf(&doc)), ["NCSv2"], "{version:?}");
        assert_eq!(texts(&through_dwg(&doc)), ["NCSv2"], "{version:?}");
    }
}
