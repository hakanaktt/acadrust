//! A dimension's own `ACAD`/`DSTYLE` overrides (what AutoCAD and BricsCAD write when one dimension
//! differs from its style) must reach the geometry `explode_entity` rebuilds.

use acadrust::entities::{Dimension, DimensionLinear, EntityType};
use acadrust::tables::DimStyle;
use acadrust::types::Vector3;
use acadrust::xdata::{ExtendedDataRecord, XDataValue};
use acadrust::CadDocument;

fn doc_with_style() -> CadDocument {
    let mut doc = CadDocument::new();
    let mut style = DimStyle::new("HOUSE");
    style.dimscale = 1.0;
    style.dimtxt = 2.5;
    style.dimasz = 2.5;
    style.dimlfac = 1.0;
    style.dimdec = 2;
    style.dimzin = 0;
    doc.dim_styles.add(style).expect("new style");
    doc
}

fn dimension(overrides: &[(i16, XDataValue)]) -> EntityType {
    let mut d = DimensionLinear::horizontal(Vector3::ZERO, Vector3::new(10.0, 0.0, 0.0));
    d.definition_point = Vector3::new(0.0, 5.0, 0.0);
    d.base.text_middle_point = Vector3::new(5.0, 5.0, 0.0);
    d.base.style_name = "HOUSE".to_owned();
    if !overrides.is_empty() {
        let mut r = ExtendedDataRecord::new("ACAD");
        r.add_value(XDataValue::String("DSTYLE".into()));
        r.add_value(XDataValue::ControlString("{".into()));
        for (code, value) in overrides {
            r.add_value(XDataValue::Integer16(*code));
            r.add_value(value.clone());
        }
        r.add_value(XDataValue::ControlString("}".into()));
        d.base.common.extras_mut().extended_data.upsert_record(r);
    }
    EntityType::Dimension(Box::new(Dimension::Linear(d)))
}

fn text_of(parts: &[EntityType]) -> (f64, String) {
    parts
        .iter()
        .find_map(|p| match p {
            EntityType::MText(t) => Some((t.height, t.value.clone())),
            _ => None,
        })
        .expect("dimension text")
}

fn arrow_length(parts: &[EntityType]) -> f64 {
    parts
        .iter()
        .find_map(|p| match p {
            EntityType::Solid(s) => {
                // The base corners first, the tip last.
                let base = (s.first_corner + s.second_corner) * 0.5;
                Some(s.third_corner.distance(&base))
            }
            _ => None,
        })
        .expect("arrow head")
}

#[test]
fn dstyle_dimscale_override_scales_text_and_arrows() {
    let mut doc = doc_with_style();
    let plain = doc.explode_entity(&dimension(&[]));
    let scaled = doc.explode_entity(&dimension(&[(40, XDataValue::Real(0.1))]));
    assert!((text_of(&plain).0 - 2.5).abs() < 1e-9);
    assert!((arrow_length(&plain) - 2.5).abs() < 1e-9);
    assert!(
        (text_of(&scaled).0 - 0.25).abs() < 1e-9,
        "text height with DIMSCALE 0.1 override: {}",
        text_of(&scaled).0
    );
    assert!(
        (arrow_length(&scaled) - 0.25).abs() < 1e-9,
        "arrow length with DIMSCALE 0.1 override: {}",
        arrow_length(&scaled)
    );
}

#[test]
fn dstyle_dimlfac_and_dimdec_overrides_change_the_figure() {
    let mut doc = doc_with_style();
    let plain = doc.explode_entity(&dimension(&[]));
    assert!(
        text_of(&plain).1.ends_with("10.00"),
        "{}",
        text_of(&plain).1
    );
    let over = doc.explode_entity(&dimension(&[
        (144, XDataValue::Real(1000.0)),
        (271, XDataValue::Integer16(0)),
    ]));
    assert!(
        text_of(&over).1.ends_with("10000"),
        "figure with DIMLFAC 1000 / DIMDEC 0 overrides: {}",
        text_of(&over).1
    );
}
