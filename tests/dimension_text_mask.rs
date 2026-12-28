//! DIMTFILL masks the text of a dimension whose geometry is rebuilt.

use acadrust::entities::{Dimension, DimensionLinear, EntityType, MText};
use acadrust::tables::DimStyle;
use acadrust::types::{Color, Vector3};
use acadrust::xdata::{ExtendedDataRecord, XDataValue};
use acadrust::CadDocument;

fn document(edit: impl FnOnce(&mut DimStyle), overrides: &[(i16, i16)]) -> (CadDocument, EntityType) {
    let mut doc = CadDocument::new();
    let mut style = DimStyle::new("T");
    style.dimtad = 0;
    style.dimtxt = 2.5;
    edit(&mut style);
    doc.dim_styles.add(style).unwrap();
    let mut d = DimensionLinear::new(Vector3::ZERO, Vector3::new(40.0, 0.0, 0.0));
    d.definition_point = Vector3::new(40.0, 10.0, 0.0);
    d.base.definition_point = d.definition_point;
    d.base.style_name = "T".into();
    if !overrides.is_empty() {
        let mut record = ExtendedDataRecord::new("ACAD");
        record.add_value(XDataValue::String("DSTYLE".into()));
        record.add_value(XDataValue::ControlString("{".into()));
        for (code, value) in overrides {
            record.add_value(XDataValue::Integer16(*code));
            record.add_value(XDataValue::Integer16(*value));
        }
        record.add_value(XDataValue::ControlString("}".into()));
        d.base.common.extras_mut().extended_data.add_record(record);
    }
    (doc, EntityType::Dimension(Box::new(Dimension::Linear(d))))
}

fn text(edit: impl FnOnce(&mut DimStyle), overrides: &[(i16, i16)]) -> MText {
    let (mut doc, dimension) = document(edit, overrides);
    doc.explode_entity(&dimension)
        .into_iter()
        .find_map(|part| match part {
            EntityType::MText(m) => Some(*m),
            _ => None,
        })
        .expect("dimension text")
}

#[test]
fn no_mask_without_dimtfill() {
    assert_eq!(text(|_| {}, &[]).background_fill_flags, 0);
}

#[test]
fn dimtfill_1_masks_in_the_drawing_background() {
    let m = text(|s| s.dimtfill = 1, &[]);
    assert_eq!(m.background_fill_flags, 3);
    assert!((m.background_scale - 1.1).abs() < 1e-12);
}

#[test]
fn dimtfill_2_masks_in_dimtfillclr() {
    let m = text(
        |s| {
            s.dimtfill = 2;
            s.dimtfillclr = 81;
        },
        &[],
    );
    assert_eq!(m.background_fill_flags, 1);
    assert_eq!(m.background_color, Color::Index(81));
}

#[test]
fn a_true_fill_colour_wins() {
    let m = text(
        |s| {
            s.dimtfill = 2;
            s.dimtfillclr = 81;
            s.dimtfillclr_true_color = Some(Color::from_rgb(10, 20, 30));
        },
        &[],
    );
    assert_eq!(m.background_color, Color::from_rgb(10, 20, 30));
}

#[test]
fn a_dimension_can_turn_the_mask_on_for_itself() {
    assert_eq!(text(|_| {}, &[(69, 1)]).background_fill_flags, 3);
}

#[test]
fn a_dimension_can_turn_the_mask_off_for_itself() {
    assert_eq!(text(|s| s.dimtfill = 1, &[(69, 0)]).background_fill_flags, 0);
}

#[cfg(feature = "render")]
#[test]
fn the_mask_is_drawn() {
    let fills = |dimtfill: i16| {
        let (mut doc, dimension) = document(
            |s| {
                s.dimtfill = dimtfill;
                s.dimasz = 0.0001;
            },
            &[],
        );
        doc.add_entity(dimension).unwrap();
        acadrust::render::compile(&doc, &Default::default()).fills.len()
    };
    assert_eq!(fills(1), fills(0) + 1);
}
