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

#[test]
fn what_follows_x_is_a_second_line() {
    assert_eq!(said(linear(12.5, Some("<>\\XBELOW")), style(), &[]), "12.50\\PBELOW");
}

#[test]
fn words_on_both_sides_are_kept() {
    assert_eq!(said(linear(12.5, Some("ABOVE\\XBELOW")), style(), &[]), "ABOVE\\PBELOW");
}

#[test]
fn a_paragraph_break_after_the_split_stays() {
    assert_eq!(said(linear(12.5, Some("<>\\XONE\\PTWO")), style(), &[]), "12.50\\PONE\\PTWO");
}
