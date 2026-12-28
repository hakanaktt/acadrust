//! What a TOLERANCE stores of its text height and gap.
//!
//! An R13 or R14 DWG record carries the two sizes; from R2000 on the record
//! has neither, and DXF has no group for them: the dimension style and the
//! entity's `DSTYLE` overrides give them. The model keeps what the file
//! stores, with 0 for "not stored". Written to R13 or R14, where the record
//! is the only place for them, a tolerance without stored sizes gets the
//! ones its dimension style gives.

use std::io::Cursor;

use acadrust::entities::{EntityType, Tolerance};
use acadrust::tables::DimStyle;
use acadrust::types::{DxfVersion, Vector3};
use acadrust::xdata::{ExtendedData, ExtendedDataRecord, XDataValue};
use acadrust::{CadDocument, DwgReader, DwgWriter, DxfReader, DxfWriter};

fn tolerance_of(doc: &CadDocument) -> Tolerance {
    doc.entities()
        .find_map(|entity| match entity {
            EntityType::Tolerance(tolerance) => Some(tolerance.as_ref().clone()),
            _ => None,
        })
        .expect("the tolerance")
}

fn document(version: DxfVersion, height: f64, gap: f64) -> CadDocument {
    let mut doc = CadDocument::with_version(version);
    let mut tolerance = Tolerance::with_text(Vector3::new(1.0, 2.0, 0.0), "{\\Fgdt;j}%%v0.5%%vA");
    tolerance.text_height = height;
    tolerance.dimension_gap = gap;
    doc.add_entity(EntityType::Tolerance(Box::new(tolerance))).unwrap();
    doc
}

fn through_dwg(doc: &CadDocument) -> CadDocument {
    let bytes = DwgWriter::write_to_vec(doc).expect("dwg write");
    DwgReader::from_stream(Cursor::new(bytes))
        .read()
        .expect("dwg read")
}

#[test]
fn a_new_tolerance_stores_no_sizes_of_its_own() {
    let tolerance = Tolerance::new();
    assert_eq!(tolerance.text_height, 0.0);
    assert_eq!(tolerance.dimension_gap, 0.0);
}

#[test]
fn r14_keeps_the_stored_height_and_gap() {
    let read = tolerance_of(&through_dwg(&document(DxfVersion::AC1014, 3.5, 0.75)));
    assert_eq!(read.text_height, 3.5);
    assert_eq!(read.dimension_gap, 0.75);
}

/// A tolerance that stores no sizes (a new one, one read from DXF or from
/// R2000 and later) written to R13 or R14: the record gets DIMTXT and DIMGAP
/// of its style, times DIMSCALE, not a height of zero.
#[test]
fn r13_and_r14_get_the_sizes_of_the_style_when_none_are_stored() {
    for version in [DxfVersion::AC1012, DxfVersion::AC1014] {
        // The Standard style of a new drawing: 0.18 and 0.09.
        let read = tolerance_of(&through_dwg(&document(version, 0.0, 0.0)));
        assert_eq!(read.text_height, 0.18, "{version:?}");
        assert_eq!(read.dimension_gap, 0.09, "{version:?}");

        // A style of its own, scaled.
        let mut doc = document(version, 0.0, 0.0);
        let mut style = DimStyle::new("Metric");
        style.dimtxt = 2.5;
        style.dimgap = 0.625;
        style.dimscale = 2.0;
        doc.dim_styles.add(style).unwrap();
        for entity in doc.entities_mut() {
            if let EntityType::Tolerance(tolerance) = entity {
                tolerance.dimension_style_name = "Metric".to_string();
            }
        }
        let read = tolerance_of(&through_dwg(&doc));
        assert_eq!(read.text_height, 5.0, "{version:?}");
        assert_eq!(read.dimension_gap, 1.25, "{version:?}");

        // The entity's DSTYLE overrides come on top: DIMTXT (140) 4.
        for entity in doc.entities_mut() {
            if let EntityType::Tolerance(tolerance) = entity {
                let mut record = ExtendedDataRecord::new("ACAD");
                record.add_value(XDataValue::String("DSTYLE".to_string()));
                record.add_value(XDataValue::ControlString("{".to_string()));
                record.add_value(XDataValue::Integer16(140));
                record.add_value(XDataValue::Real(4.0));
                record.add_value(XDataValue::ControlString("}".to_string()));
                tolerance.common.extras_mut().extended_data.add_record(record);
            }
        }
        let read = tolerance_of(&through_dwg(&doc));
        assert_eq!(read.text_height, 8.0, "{version:?}");
        assert_eq!(read.dimension_gap, 1.25, "{version:?}");

        // A style the drawing does not have: the defaults of AutoCAD.
        for entity in doc.entities_mut() {
            if let EntityType::Tolerance(tolerance) = entity {
                tolerance.common.extras_mut().extended_data = ExtendedData::new();
                tolerance.dimension_style_name = "Gone".to_string();
            }
        }
        let read = tolerance_of(&through_dwg(&doc));
        assert_eq!(read.text_height, 0.18, "{version:?}");
        assert_eq!(read.dimension_gap, 0.09, "{version:?}");

        // Stored sizes are written as they are, one at a time too.
        let read = tolerance_of(&through_dwg(&document(version, 3.5, 0.0)));
        assert_eq!((read.text_height, read.dimension_gap), (3.5, 0.09), "{version:?}");
    }
}

#[test]
fn r2000_and_later_store_neither() {
    for version in [
        DxfVersion::AC1015,
        DxfVersion::AC1018,
        DxfVersion::AC1021,
        DxfVersion::AC1024,
        DxfVersion::AC1027,
        DxfVersion::AC1032,
    ] {
        let read = tolerance_of(&through_dwg(&document(version, 3.5, 0.75)));
        assert_eq!(read.text_height, 0.0, "{version:?}: no height in the record");
        assert_eq!(read.dimension_gap, 0.0, "{version:?}: no gap in the record");
        assert_eq!(read.text, "{\\Fgdt;j}%%v0.5%%vA", "{version:?}");
    }
}

#[test]
fn dxf_stores_neither() {
    let doc = document(DxfVersion::AC1032, 3.5, 0.75);
    let bytes = DxfWriter::new(&doc).write_to_vec().expect("dxf write");
    let read = DxfReader::from_reader(Cursor::new(bytes))
        .expect("dxf open")
        .read()
        .expect("dxf read");
    let read = tolerance_of(&read);
    assert_eq!(read.text_height, 0.0);
    assert_eq!(read.dimension_gap, 0.0);
}
