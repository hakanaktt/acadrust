//! DIMASZ 0 is no arrowheads, and DIMSCALE 0 is not a scale of nothing.

use acadrust::entities::{Dimension, DimensionLinear, EntityType};
use acadrust::tables::DimStyle;
use acadrust::types::Vector3;
use acadrust::xdata::{ExtendedDataRecord, XDataValue};
use acadrust::CadDocument;

fn explode(edit: impl FnOnce(&mut DimStyle), dimasz_override: Option<f64>) -> Vec<EntityType> {
    let mut doc = CadDocument::new();
    let mut style = DimStyle::new("T");
    style.dimtad = 0;
    style.dimtxt = 2.0;
    style.dimasz = 1.5;
    style.dimgap = 0.5;
    style.dimexo = 1.0;
    style.dimexe = 2.0;
    edit(&mut style);
    doc.dim_styles.add(style).unwrap();
    let mut d = DimensionLinear::new(Vector3::ZERO, Vector3::new(40.0, 0.0, 0.0));
    d.definition_point = Vector3::new(40.0, 10.0, 0.0);
    d.base.definition_point = d.definition_point;
    d.base.style_name = "T".into();
    if let Some(size) = dimasz_override {
        let mut record = ExtendedDataRecord::new("ACAD");
        record.add_value(XDataValue::String("DSTYLE".into()));
        record.add_value(XDataValue::ControlString("{".into()));
        record.add_value(XDataValue::Integer16(41));
        record.add_value(XDataValue::Real(size));
        record.add_value(XDataValue::ControlString("}".into()));
        d.base.common.extras_mut().extended_data.add_record(record);
    }
    doc.explode_entity(&EntityType::Dimension(Box::new(Dimension::Linear(d))))
}

fn arrows(parts: &[EntityType]) -> usize {
    parts.iter().filter(|p| matches!(p, EntityType::Solid(_))).count()
}

#[test]
fn an_arrow_size_draws_two_arrows() {
    assert_eq!(arrows(&explode(|_| {}, None)), 2);
}

#[test]
fn dimasz_0_draws_no_arrows() {
    assert_eq!(arrows(&explode(|s| s.dimasz = 0.0, None)), 0);
}

#[test]
fn dimasz_0_on_one_dimension_draws_no_arrows() {
    assert_eq!(arrows(&explode(|_| {}, Some(0.0))), 0);
}

#[test]
fn dimasz_0_takes_the_dimension_line_to_the_extension_lines() {
    let parts = explode(|s| s.dimasz = 0.0, None);
    let ends: Vec<f64> = parts
        .iter()
        .filter_map(|part| match part {
            EntityType::Line(l) if (l.start.y - l.end.y).abs() < 1e-9 => Some([l.start.x, l.end.x]),
            _ => None,
        })
        .flatten()
        .collect();
    assert!(ends.iter().any(|x| x.abs() < 1e-9), "{ends:?}");
    assert!(ends.iter().any(|x| (x - 40.0).abs() < 1e-9), "{ends:?}");
}

#[test]
fn dimscale_0_draws_at_scale_1() {
    let at_one = explode(|_| {}, None);
    let at_zero = explode(|s| s.dimscale = 0.0, None);
    assert_eq!(format!("{at_zero:?}"), format!("{at_one:?}"));
}

#[test]
fn dimscale_0_with_dimasz_0_draws_no_arrows() {
    assert_eq!(
        arrows(&explode(
            |s| {
                s.dimscale = 0.0;
                s.dimasz = 0.0;
            },
            None
        )),
        0
    );
}
