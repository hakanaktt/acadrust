//! DIMLWD and DIMLWE give the lineweights of a dimension whose geometry is
//! rebuilt. ByBlock is the dimension's own lineweight.

use acadrust::entities::{Dimension, DimensionAligned, DimensionLinear, EntityType};
use acadrust::tables::DimStyle;
use acadrust::types::{LineWeight, Vector3};
use acadrust::xdata::{ExtendedDataRecord, XDataValue};
use acadrust::CadDocument;

fn explode(
    aligned: bool,
    edit: impl FnOnce(&mut DimStyle),
    overrides: &[(i16, i16)],
) -> Vec<EntityType> {
    let mut doc = CadDocument::new();
    let mut style = DimStyle::new("T");
    style.dimtad = 0;
    edit(&mut style);
    doc.dim_styles.add(style).unwrap();
    let (to, on) = (Vector3::new(40.0, 0.0, 0.0), Vector3::new(40.0, 10.0, 0.0));
    let mut dimension = if aligned {
        let mut d = DimensionAligned::new(Vector3::ZERO, to);
        d.definition_point = on;
        Dimension::Aligned(d)
    } else {
        let mut d = DimensionLinear::new(Vector3::ZERO, to);
        d.definition_point = on;
        Dimension::Linear(d)
    };
    let base = dimension.base_mut();
    base.definition_point = on;
    base.style_name = "T".into();
    base.common.line_weight = LineWeight::Value(30);
    if !overrides.is_empty() {
        let mut record = ExtendedDataRecord::new("ACAD");
        record.add_value(XDataValue::String("DSTYLE".into()));
        record.add_value(XDataValue::ControlString("{".into()));
        for (code, value) in overrides {
            record.add_value(XDataValue::Integer16(*code));
            record.add_value(XDataValue::Integer16(*value));
        }
        record.add_value(XDataValue::ControlString("}".into()));
        base.common.extras_mut().extended_data.add_record(record);
    }
    doc.explode_entity(&EntityType::Dimension(Box::new(dimension)))
}

/// Lineweights of (extension lines, dimension line).
fn weights(parts: &[EntityType]) -> [Vec<LineWeight>; 2] {
    let mut out: [Vec<LineWeight>; 2] = Default::default();
    for part in parts {
        let slot = match part {
            EntityType::Line(l) if (l.start.x - l.end.x).abs() < 1e-9 => 0,
            EntityType::Line(_) => 1,
            _ => continue,
        };
        if !out[slot].contains(&part.common().line_weight) {
            out[slot].push(part.common().line_weight);
        }
    }
    out
}

#[test]
fn byblock_is_the_dimensions_own_lineweight() {
    let got = weights(&explode(false, |_| {}, &[]));
    assert_eq!(got, [vec![LineWeight::Value(30)], vec![LineWeight::Value(30)]]);
}

#[test]
fn dimlwd_weights_the_dimension_line() {
    for aligned in [false, true] {
        let got = weights(&explode(aligned, |s| s.dimlwd = 50, &[]));
        assert_eq!(got, [vec![LineWeight::Value(30)], vec![LineWeight::Value(50)]]);
    }
}

#[test]
fn dimlwe_weights_the_extension_lines() {
    for aligned in [false, true] {
        let got = weights(&explode(aligned, |s| s.dimlwe = 70, &[]));
        assert_eq!(got, [vec![LineWeight::Value(70)], vec![LineWeight::Value(30)]]);
    }
}

#[test]
fn bylayer_is_bylayer() {
    let got = weights(&explode(false, |s| s.dimlwd = -1, &[]));
    assert_eq!(got[1], [LineWeight::ByLayer]);
}

#[test]
fn a_dimensions_own_overrides_win() {
    let got = weights(&explode(false, |s| s.dimlwd = 50, &[(371, 13), (372, 40)]));
    assert_eq!(got, [vec![LineWeight::Value(40)], vec![LineWeight::Value(13)]]);
}

#[test]
fn colour_and_lineweight_go_together() {
    let parts = explode(
        false,
        |s| {
            s.dimclrd = 10;
            s.dimlwd = 50;
        },
        &[],
    );
    let line = parts
        .iter()
        .find(|p| matches!(p, EntityType::Line(l) if (l.start.y - l.end.y).abs() < 1e-9))
        .unwrap();
    assert_eq!(line.common().color, acadrust::types::Color::Index(10));
    assert_eq!(line.common().line_weight, LineWeight::Value(50));
}
