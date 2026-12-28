use acadrust::entities::*;
use acadrust::tables::DimStyle;
use acadrust::types::Vector3;
use acadrust::xdata::{ExtendedDataRecord, XDataValue};
use acadrust::CadDocument;

fn style() -> DimStyle {
    let mut style = DimStyle::new("T");
    style.dimscale = 1.0;
    style.dimtxt = 2.0;
    style.dimgap = 0.5;
    style.dimasz = 1.0;
    style.dimlfac = 1.0;
    style.dimdec = 2;
    style.dimzin = 0;
    style.dimtad = 0;
    style
}

fn parts(mut dim: Dimension, style: DimStyle, overrides: &[(i16, XDataValue)]) -> Vec<EntityType> {
    let mut doc = CadDocument::new();
    doc.dim_styles.add(style).unwrap();
    let base = dim.base_mut();
    base.style_name = "T".to_owned();
    if !overrides.is_empty() {
        let mut r = ExtendedDataRecord::new("ACAD");
        r.add_value(XDataValue::String("DSTYLE".into()));
        r.add_value(XDataValue::ControlString("{".into()));
        for (code, value) in overrides {
            r.add_value(XDataValue::Integer16(*code));
            r.add_value(value.clone());
        }
        r.add_value(XDataValue::ControlString("}".into()));
        base.common.extras_mut().extended_data.upsert_record(r);
    }
    doc.explode_entity(&EntityType::Dimension(Box::new(dim)))
}

fn mtext(parts: Vec<EntityType>) -> MText {
    parts
        .into_iter()
        .find_map(|part| match part {
            EntityType::MText(m) => Some(*m),
            _ => None,
        })
        .expect("dimension text")
}

fn said(dim: Dimension, style: DimStyle, overrides: &[(i16, XDataValue)]) -> String {
    let text = mtext(parts(dim, style, overrides)).value;
    text.strip_prefix("\\A1;").unwrap_or(&text).to_owned()
}

fn linear(length: f64, text: Option<&str>) -> Dimension {
    let mut d = DimensionLinear::horizontal(Vector3::ZERO, Vector3::new(length, 0.0, 0.0));
    d.definition_point = Vector3::new(length, 5.0, 0.0);
    d.base.set_text_override(text.map(str::to_owned));
    Dimension::Linear(d)
}

fn right_angle() -> Dimension {
    let mut d = DimensionAngular3Pt::new(Vector3::ZERO, Vector3::new(10.0, 0.0, 0.0), Vector3::new(0.0, 10.0, 0.0));
    d.definition_point = Vector3::new(5.0, 5.0, 0.0);
    Dimension::Angular3Pt(d)
}

fn post(text: &str) -> [(i16, XDataValue); 1] {
    [(3, XDataValue::String(text.into()))]
}

#[test]
fn a_dimension_can_carry_its_own_suffix() {
    assert_eq!(said(linear(12.5, None), style(), &post("<> m")), "12.50 m");
    assert_eq!(said(linear(12.5, None), style(), &post("m")), "12.50m");
}

#[test]
fn a_dimension_can_carry_its_own_prefix() {
    assert_eq!(said(linear(12.5, None), style(), &post("c. <>")), "c. 12.50");
}

#[test]
fn the_suffix_is_part_of_the_figure_in_an_override_text() {
    assert_eq!(said(linear(12.5, Some("<> MIN")), style(), &post("<> m")), "12.50 m MIN");
}

#[test]
fn a_dimension_can_carry_its_own_angular_precision() {
    let plain = DimStyle { dimadec: 0, dimazin: 0, ..style() };
    let text = said(right_angle(), plain, &[(179, XDataValue::Integer16(2))]);
    assert!(text.contains("90.00"), "{text}");
}

#[test]
fn a_dimension_can_carry_its_own_angular_zero_suppression() {
    let padded = DimStyle { dimadec: 2, dimazin: 0, ..style() };
    let text = said(right_angle(), padded, &[(79, XDataValue::Integer16(2))]);
    assert!(text.contains("90") && !text.contains("90.0"), "{text}");
}
