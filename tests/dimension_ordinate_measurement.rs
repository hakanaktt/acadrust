//! The stored measurement of an ordinate dimension (DXF group 42, the DWG
//! "actual measurement") holds the figure with the dimension style's linear
//! factor (DIMLFAC) applied, as for a linear dimension: with a factor of 1000
//! an ordinate measuring 10 is stored as 10000. Reading and writing keep it.

use std::io::Cursor;

use acadrust::entities::{Dimension, DimensionOrdinate};
use acadrust::types::{DxfVersion, Vector3};
use acadrust::xdata::{ExtendedDataRecord, XDataValue};
use acadrust::{CadDocument, DwgReader, DwgWriter, DxfReader, DxfWriter, EntityType};

const VERSIONS: [DxfVersion; 6] = [
    DxfVersion::AC1015,
    DxfVersion::AC1018,
    DxfVersion::AC1021,
    DxfVersion::AC1024,
    DxfVersion::AC1027,
    DxfVersion::AC1032,
];

const FACTOR: f64 = 1000.0;
/// What the geometry of [`ordinate`] measures along X and along Y.
const X_GEOMETRY: f64 = 10.0;
const Y_GEOMETRY: f64 = 4.0;

/// An ordinate measured from a datum away from the origin, built through the
/// constructor, so it holds the geometric measurement.
fn ordinate(is_x: bool) -> DimensionOrdinate {
    let feature = Vector3::new(12.0, 7.0, 0.0);
    let leader = Vector3::new(14.0, 15.0, 0.0);
    let mut d = DimensionOrdinate::new(feature, leader, is_x);
    d.definition_point = Vector3::new(2.0, 3.0, 0.0);
    d.base.definition_point = d.definition_point;
    d.refresh_measurement();
    d
}

/// An ordinate as a drawing with DIMLFAC 1000 holds it: the factor as a
/// `DSTYLE` override, the stored measurement with the factor applied.
fn scaled_ordinate(is_x: bool) -> DimensionOrdinate {
    let mut d = ordinate(is_x);
    d.base.actual_measurement *= FACTOR;
    let mut record = ExtendedDataRecord::new("ACAD");
    record.add_value(XDataValue::String("DSTYLE".into()));
    record.add_value(XDataValue::ControlString("{".into()));
    record.add_value(XDataValue::Integer16(144));
    record.add_value(XDataValue::Real(FACTOR));
    record.add_value(XDataValue::ControlString("}".into()));
    d.base.common.extras_mut().extended_data.upsert_record(record);
    d
}

fn document(version: DxfVersion, dimensions: [DimensionOrdinate; 2]) -> CadDocument {
    let mut doc = CadDocument::new();
    doc.version = version;
    for d in dimensions {
        doc.add_entity(EntityType::Dimension(Box::new(Dimension::Ordinate(d))))
            .unwrap();
    }
    doc
}

fn scaled_document(version: DxfVersion) -> CadDocument {
    document(version, [scaled_ordinate(true), scaled_ordinate(false)])
}

fn through_dwg(doc: &CadDocument) -> CadDocument {
    let bytes = DwgWriter::write_to_vec(doc).expect("write dwg");
    DwgReader::from_stream(Cursor::new(bytes))
        .read()
        .expect("read dwg")
}

fn read_dxf(bytes: Vec<u8>) -> CadDocument {
    DxfReader::from_reader(Cursor::new(bytes))
        .expect("open dxf")
        .read()
        .expect("read dxf")
}

fn through_dxf(doc: &CadDocument, binary: bool) -> CadDocument {
    let writer = if binary {
        DxfWriter::new_binary(doc)
    } else {
        DxfWriter::new(doc)
    };
    read_dxf(writer.write_to_vec().expect("write dxf"))
}

/// The stored measurements of the X and the Y ordinate.
fn stored(doc: &CadDocument) -> (f64, f64) {
    let (mut x, mut y) = (None, None);
    for entity in doc.entities() {
        let EntityType::Dimension(dimension) = entity else {
            continue;
        };
        let Dimension::Ordinate(d) = dimension.as_ref() else {
            continue;
        };
        if d.is_ordinate_type_x {
            x = Some(d.base.actual_measurement);
        } else {
            y = Some(d.base.actual_measurement);
        }
    }
    (x.expect("X ordinate"), y.expect("Y ordinate"))
}

fn assert_stored(doc: &CadDocument, factor: f64, what: &str) {
    let (x, y) = stored(doc);
    assert!(
        (x - X_GEOMETRY * factor).abs() < 1e-6 && (y - Y_GEOMETRY * factor).abs() < 1e-6,
        "{what}: stored X {x} and Y {y}, expected {} and {}",
        X_GEOMETRY * factor,
        Y_GEOMETRY * factor
    );
}

#[test]
fn dwg_keeps_the_stored_measurement_of_an_ordinate_dimension() {
    for version in VERSIONS {
        let read = through_dwg(&scaled_document(version));
        assert_stored(&read, FACTOR, &format!("{version:?}"));
        assert_stored(&through_dwg(&read), FACTOR, &format!("{version:?} again"));
    }
}

#[test]
fn ascii_dxf_keeps_the_stored_measurement_of_an_ordinate_dimension() {
    for version in VERSIONS {
        let read = through_dxf(&scaled_document(version), false);
        assert_stored(&read, FACTOR, &format!("{version:?}"));
    }
}

#[test]
fn binary_dxf_keeps_the_stored_measurement_of_an_ordinate_dimension() {
    for version in VERSIONS {
        let read = through_dxf(&scaled_document(version), true);
        assert_stored(&read, FACTOR, &format!("{version:?}"));
    }
}

/// R14 has no place for the measurement, so it is worked out from the geometry.
#[test]
fn an_r14_ordinate_dimension_is_measured_from_its_geometry() {
    let read = through_dwg(&scaled_document(DxfVersion::AC1014));
    assert_stored(&read, 1.0, "AC1014");
}

#[test]
fn an_ordinate_dimension_without_group_42_is_measured_from_its_geometry() {
    let bytes = DxfWriter::new(&scaled_document(DxfVersion::AC1032))
        .write_to_vec()
        .expect("write dxf");
    let text = String::from_utf8(bytes).expect("ascii dxf");
    let lines: Vec<&str> = text.lines().collect();
    let mut kept = String::new();
    let mut in_dimension = false;
    let mut removed = 0;
    for pair in lines.chunks(2) {
        let [code, value] = pair else {
            panic!("a group code without a value");
        };
        if code.trim() == "0" {
            in_dimension = value.trim() == "DIMENSION";
        }
        if in_dimension && code.trim() == "42" {
            removed += 1;
            continue;
        }
        kept.push_str(code);
        kept.push('\n');
        kept.push_str(value);
        kept.push('\n');
    }
    assert_eq!(removed, 2, "one group 42 for each dimension");

    assert_stored(&read_dxf(kept.into_bytes()), 1.0, "no group 42");
}

#[test]
fn a_constructed_ordinate_dimension_is_written_with_its_geometry() {
    for version in VERSIONS {
        let doc = document(version, [ordinate(true), ordinate(false)]);
        assert_stored(&through_dwg(&doc), 1.0, &format!("DWG {version:?}"));
        assert_stored(&through_dxf(&doc, false), 1.0, &format!("DXF {version:?}"));
    }
}

#[test]
fn an_ordinate_dimension_left_at_zero_is_written_with_its_geometry() {
    let unmeasured = |is_x| {
        let mut d = ordinate(is_x);
        d.base.actual_measurement = 0.0;
        d
    };
    for version in VERSIONS {
        let doc = document(version, [unmeasured(true), unmeasured(false)]);
        assert_stored(&through_dwg(&doc), 1.0, &format!("DWG {version:?}"));
        assert_stored(&through_dxf(&doc, false), 1.0, &format!("DXF {version:?}"));
        assert_stored(
            &through_dxf(&doc, true),
            1.0,
            &format!("binary {version:?}"),
        );
    }
}
