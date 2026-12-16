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
        base.common.extended_data.upsert_record(r);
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

fn linear(length: f64, text: Option<&str>) -> Dimension {
    let mut d = DimensionLinear::horizontal(Vector3::ZERO, Vector3::new(length, 0.0, 0.0));
    d.definition_point = Vector3::new(length, 5.0, 0.0);
    d.base.set_text_override(text.map(str::to_owned));
    Dimension::Linear(d)
}

/// The pieces of the dimension line (at y = 5), as x ranges.
fn on_line(text: Option<&str>) -> Vec<(f64, f64)> {
    parts(linear(25.0, text), style(), &[])
        .iter()
        .filter_map(|part| match part {
            EntityType::Line(l) if (l.start.y - 5.0).abs() < 1e-9 && (l.end.y - 5.0).abs() < 1e-9 => Some((l.start.x, l.end.x)),
            _ => None,
        })
        .collect()
}

fn unbroken(pieces: &[(f64, f64)]) -> bool {
    !pieces.is_empty() && pieces.windows(2).all(|p| (p[0].1 - p[1].0).abs() < 1e-9)
}

#[test]
fn text_on_both_sides_of_the_line_does_not_break_it() {
    let pieces = on_line(Some("ABOVE\\XBELOW"));
    assert!(unbroken(&pieces), "{pieces:?}");
}

#[test]
fn the_figure_over_words_does_not_break_it() {
    let pieces = on_line(Some("<>\\XTYP"));
    assert!(unbroken(&pieces), "{pieces:?}");
}

#[test]
fn text_sitting_on_the_line_without_a_split_still_breaks_it() {
    let pieces = on_line(Some("ON"));
    assert!(!unbroken(&pieces), "{pieces:?}");
}
