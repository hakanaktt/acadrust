//! A DXF, and a DWG before R2018, say that an MTEXT is annotative in its
//! `AcadAnnotative` extended data alone. A reader sets `is_annotative` from
//! it, so that a DWG R2018 written from the drawing says the same.

use std::io::Cursor;

use acadrust::entities::{EntityType, MText, MTextColumnData};
use acadrust::types::{DxfVersion, Vector3};
use acadrust::xdata::{ExtendedDataRecord, XDataValue};
use acadrust::{CadDocument, DwgReader, DwgWriter, DxfReader, DxfWriter};

const APP: &str = "AcadAnnotative";

/// One MTEXT with the marker `AnnotativeData { 1 <flag> }`.
fn document(version: DxfVersion, flag: i16) -> CadDocument {
    let mut document = CadDocument::with_version(version);
    assert!(document.app_ids.get(APP).is_some(), "the application");
    let mut text = MText::with_value("Note", Vector3::new(1.0, 2.0, 0.0));
    let mut marker = ExtendedDataRecord::new(APP);
    for value in [
        XDataValue::String("AnnotativeData".into()),
        XDataValue::ControlString("{".into()),
        XDataValue::Integer16(1),
        XDataValue::Integer16(flag),
        XDataValue::ControlString("}".into()),
    ] {
        marker.add_value(value);
    }
    text.common.extended_data.add_record(marker);
    document
        .add_entity(EntityType::MText(Box::new(text)))
        .expect("add MTEXT");
    document
}

fn annotative(document: &CadDocument) -> bool {
    document
        .entities()
        .find_map(|entity| match entity {
            EntityType::MText(text) => Some(text.is_annotative),
            _ => None,
        })
        .expect("the MTEXT")
}

fn through_dwg(document: &CadDocument) -> CadDocument {
    let bytes = DwgWriter::write_to_vec(document).expect("write DWG");
    DwgReader::from_stream(Cursor::new(bytes))
        .read()
        .expect("read DWG")
}

fn through_dxf(document: &CadDocument) -> CadDocument {
    let bytes = DxfWriter::new(document)
        .write_to_vec()
        .expect("write DXF");
    DxfReader::from_reader(Cursor::new(bytes))
        .expect("open DXF")
        .read()
        .expect("read DXF")
}

const OLDER: [DxfVersion; 5] = [
    DxfVersion::AC1015,
    DxfVersion::AC1018,
    DxfVersion::AC1021,
    DxfVersion::AC1024,
    DxfVersion::AC1027,
];

#[test]
fn a_dwg_before_2018_reads_the_marker() {
    for version in OLDER {
        assert!(annotative(&through_dwg(&document(version, 1))), "{version:?}");
    }
}

#[test]
fn a_dxf_reads_the_marker() {
    for version in OLDER.into_iter().chain([DxfVersion::AC1032]) {
        assert!(annotative(&through_dxf(&document(version, 1))), "{version:?}");
    }
}

#[test]
fn a_dwg_2018_written_from_an_older_drawing_says_annotative() {
    let mut read = through_dwg(&document(DxfVersion::AC1024, 1));
    read.version = DxfVersion::AC1032;
    assert!(annotative(&through_dwg(&read)));
}

#[test]
fn a_marker_that_says_no_is_believed() {
    for version in OLDER {
        assert!(!annotative(&through_dwg(&document(version, 0))), "{version:?}");
        assert!(!annotative(&through_dxf(&document(version, 0))), "{version:?}");
    }
}

/// R2018 keeps the columns of an annotative MTEXT in its annotation contexts
/// alone. A text with columns and no context has only its own. A DXF R2018
/// gives them in the entity, with no column data in ACAD's extended data.
#[test]
fn a_text_with_columns_and_no_context_keeps_them_in_a_dwg_2018() {
    let mut doc = document(DxfVersion::AC1032, 1);
    for entity in doc.entities_mut() {
        if let EntityType::MText(text) = entity {
            text.column_data = MTextColumnData {
                column_type: 1,
                column_count: 2,
                flow_reversed: false,
                auto_height: true,
                width: 10.0,
                gutter: 1.0,
                heights: Vec::new(),
            };
        }
    }
    let columns = |document: &CadDocument| {
        document
            .entities()
            .find_map(|entity| match entity {
                EntityType::MText(text) => Some(text.column_data.column_type),
                _ => None,
            })
            .expect("the MTEXT")
    };
    let read = through_dxf(&doc);
    assert_eq!(columns(&read), 1, "read from the DXF");
    assert_eq!(columns(&through_dwg(&read)), 1, "saved as DWG");
}
