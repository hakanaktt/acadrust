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

fn text_of(to: Vector3, rotation: f64, dimtad: i16, dimtih: bool) -> MText {
    let mut d = DimensionLinear::rotated(Vector3::ZERO, to, rotation);
    d.definition_point = to;
    let style = DimStyle { dimtad, dimtih, ..style() };
    mtext(parts(Dimension::Linear(d), style, &[]))
}

const ALONG: Vector3 = Vector3 { x: 20.0, y: 0.0, z: 0.0 };
const UP: Vector3 = Vector3 { x: 0.0, y: 20.0, z: 0.0 };
const QUARTER: f64 = std::f64::consts::FRAC_PI_2;

#[test]
fn dimtad_0_leaves_the_text_on_the_line() {
    assert!(text_of(ALONG, 0.0, 0, false).insertion_point.y.abs() < 1e-9);
}

#[test]
fn dimtad_1_puts_unplaced_text_above_the_line() {
    let y = text_of(ALONG, 0.0, 1, false).insertion_point.y;
    assert!((y - 1.5).abs() < 1e-9, "{y}");
}

#[test]
fn dimtad_4_puts_unplaced_text_below_the_line() {
    let y = text_of(ALONG, 0.0, 4, false).insertion_point.y;
    assert!((y + 1.5).abs() < 1e-9, "{y}");
}

#[test]
fn a_vertical_dimension_has_its_text_on_the_left() {
    let x = text_of(UP, QUARTER, 1, false).insertion_point.x;
    assert!((x + 1.5).abs() < 1e-9, "{x}");
}

#[test]
fn dimtih_off_turns_the_text_with_the_line() {
    let rotation = text_of(UP, QUARTER, 0, false).rotation;
    assert!((rotation - QUARTER).abs() < 1e-9, "{rotation}");
}

#[test]
fn dimtih_on_keeps_the_text_horizontal() {
    assert!(text_of(UP, QUARTER, 0, true).rotation.abs() < 1e-9);
}
