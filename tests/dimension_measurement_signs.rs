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

fn right_angle() -> Dimension {
    let mut d = DimensionAngular3Pt::new(Vector3::ZERO, Vector3::new(10.0, 0.0, 0.0), Vector3::new(0.0, 10.0, 0.0));
    d.definition_point = Vector3::new(5.0, 5.0, 0.0);
    Dimension::Angular3Pt(d)
}

fn radius() -> Dimension {
    Dimension::Radius(DimensionRadius::new(Vector3::ZERO, Vector3::new(5.0, 0.0, 0.0)))
}

#[test]
fn a_radius_is_marked_r() {
    assert_eq!(said(radius(), style(), &[]), "R5.00");
}

#[test]
fn a_diameter_carries_the_diameter_sign() {
    let d = Dimension::Diameter(DimensionDiameter::new(Vector3::new(-5.0, 0.0, 0.0), Vector3::new(5.0, 0.0, 0.0)));
    assert_eq!(said(d, style(), &[]), "\\U+220510.00");
}

#[test]
fn a_dimpost_prefix_takes_the_place_of_the_sign() {
    let prefixed = DimStyle { dimpost: "RAD <>".into(), ..style() };
    assert_eq!(said(radius(), prefixed, &[]), "RAD 5.00");
}

#[test]
fn an_angle_carries_the_degree_sign() {
    let whole = DimStyle { dimadec: 0, ..style() };
    // ACAD's blocks write the sign by its code.
    assert_eq!(said(right_angle(), whole, &[]), "90\\U+00B0");
}

#[test]
fn an_angle_does_not_take_the_length_suffix() {
    let metres = DimStyle { dimadec: 0, dimpost: "<> m".into(), ..style() };
    assert_eq!(said(right_angle(), metres, &[]), "90\\U+00B0");
}
