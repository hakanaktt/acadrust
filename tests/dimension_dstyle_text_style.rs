//! A dimension's DSTYLE override of DIMTXSTY names its text style by handle.

use acadrust::entities::{Dimension, DimensionLinear, EntityType};
use acadrust::tables::{DimStyle, TextStyle};
use acadrust::types::{Handle, Vector3};
use acadrust::xdata::{ExtendedDataRecord, XDataValue};
use acadrust::CadDocument;

fn style_of_text(handle: u64) -> Option<String> {
    let mut doc = CadDocument::new();
    let mut notes = TextStyle::new("NOTES");
    notes.handle = Handle::new(0xBEEF);
    doc.text_styles.add(notes).unwrap();
    let mut style = DimStyle::new("T");
    style.dimtxsty = "Standard".into();
    doc.dim_styles.add(style).unwrap();
    let mut d = DimensionLinear::new(Vector3::ZERO, Vector3::new(40.0, 0.0, 0.0));
    d.base.style_name = "T".into();
    let mut record = ExtendedDataRecord::new("ACAD");
    record.add_value(XDataValue::String("DSTYLE".into()));
    record.add_value(XDataValue::ControlString("{".into()));
    record.add_value(XDataValue::Integer16(340));
    record.add_value(XDataValue::Handle(Handle::new(handle)));
    record.add_value(XDataValue::ControlString("}".into()));
    d.base.common.extended_data.add_record(record);
    let parts = doc.explode_entity(&EntityType::Dimension(Box::new(Dimension::Linear(d))));
    parts.iter().find_map(|part| match part {
        EntityType::MText(m) => Some(m.style.clone()),
        _ => None,
    })
}

#[test]
fn dimtxsty_names_the_text_style_by_handle() {
    assert_eq!(style_of_text(0xBEEF).as_deref(), Some("NOTES"));
}

#[test]
fn a_dimtxsty_that_is_not_in_the_drawing_leaves_the_styles_own() {
    assert_eq!(style_of_text(0xDEAD).as_deref(), Some("Standard"));
}
