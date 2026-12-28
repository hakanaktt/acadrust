//! The handle-valued overrides of a dimension's `DSTYLE` extended data:
//! DIMTXSTY (340), DIMLDRBLK (341), DIMBLK (342), DIMBLK1 (343), DIMBLK2
//! (344), DIMLTYPE (345), DIMLTEX1 (346) and DIMLTEX2 (347). Each is applied
//! as the same value in the dimension's style would be.

use acadrust::entities::{Dimension, DimensionLinear, EntityType};
use acadrust::tables::{DimStyle, LineType, TableEntry, TextStyle};
use acadrust::types::{Handle, Vector3};
use acadrust::xdata::{ExtendedData, ExtendedDataRecord, XDataValue};
use acadrust::CadDocument;

fn dstyle(pairs: &[(i16, Handle)]) -> ExtendedDataRecord {
    let mut record = ExtendedDataRecord::new("ACAD");
    record.add_value(XDataValue::String("DSTYLE".into()));
    record.add_value(XDataValue::ControlString("{".into()));
    for (code, handle) in pairs {
        record.add_value(XDataValue::Integer16(*code));
        record.add_value(XDataValue::Handle(*handle));
    }
    record.add_value(XDataValue::ControlString("}".into()));
    record
}

#[test]
fn every_handle_override_reaches_the_style() {
    let handles: Vec<(i16, Handle)> = (340..=347)
        .map(|code| (code, Handle::new(0x100 + code as u64)))
        .collect();
    let mut xdata = ExtendedData::new();
    xdata.add_record(dstyle(&handles));
    let style = DimStyle::new("T")
        .with_overrides(&xdata)
        .expect("the DSTYLE group");
    let of = |code: i16| Handle::new(0x100 + code as u64);
    assert_eq!(style.dimtxsty_handle, of(340), "DIMTXSTY");
    assert_eq!(style.dimldrblk, of(341), "DIMLDRBLK");
    assert_eq!(style.dimblk, of(342), "DIMBLK");
    assert_eq!(style.dimblk1, of(343), "DIMBLK1");
    assert_eq!(style.dimblk2, of(344), "DIMBLK2");
    assert_eq!(style.dimltex_handle, of(345), "DIMLTYPE");
    assert_eq!(style.dimltex1_handle, of(346), "DIMLTEX1");
    assert_eq!(style.dimltex2_handle, of(347), "DIMLTEX2");
}

/// A drawing with the text styles `ROMAN` and `NOTES`, the linetypes
/// `DASHED`, `CENTER` and `HIDDEN`, and the dimension style `T` whose text
/// style is `ROMAN`. Returns the handles by name.
fn drawing() -> (CadDocument, impl Fn(&CadDocument, &str) -> Handle) {
    let mut doc = CadDocument::new();
    for name in ["ROMAN", "NOTES"] {
        let mut style = TextStyle::new(name);
        style.set_handle(doc.allocate_handle());
        doc.text_styles.add(style).unwrap();
    }
    for name in ["DASHED", "CENTER", "HIDDEN"] {
        let mut linetype = LineType::new(name);
        linetype.set_handle(doc.allocate_handle());
        doc.line_types.add(linetype).unwrap();
    }
    let mut style = DimStyle::new("T");
    style.dimtxsty = "ROMAN".into();
    style.dimtxsty_handle = doc.text_styles.get("ROMAN").unwrap().handle;
    style.dimexo = 1.0;
    style.dimexe = 2.0;
    doc.dim_styles.add(style).unwrap();
    let handle = |doc: &CadDocument, name: &str| {
        doc.text_styles
            .get(name)
            .map(|style| style.handle)
            .or_else(|| doc.line_types.get(name).map(|linetype| linetype.handle))
            .unwrap_or_else(|| panic!("no {name}"))
    };
    (doc, handle)
}

/// A 40 long horizontal dimension of style `T` with its line 10 above the
/// measured points, exploded.
fn explode(doc: &mut CadDocument, overrides: &[(i16, Handle)]) -> Vec<EntityType> {
    let mut d = DimensionLinear::new(Vector3::ZERO, Vector3::new(40.0, 0.0, 0.0));
    d.definition_point = Vector3::new(40.0, 10.0, 0.0);
    d.base.definition_point = d.definition_point;
    d.base.style_name = "T".into();
    if !overrides.is_empty() {
        d.base.common.extras_mut().extended_data.add_record(dstyle(overrides));
    }
    doc.explode_entity(&EntityType::Dimension(Box::new(Dimension::Linear(d))))
}

fn text_style_of(parts: &[EntityType]) -> String {
    parts
        .iter()
        .find_map(|part| match part {
            EntityType::MText(text) => Some(text.style.clone()),
            _ => None,
        })
        .expect("the dimension's text")
}

/// The linetype of the vertical line at `x` (an extension line), or of the
/// horizontal lines (the dimension line) when `x` is `None`.
fn linetypes(parts: &[EntityType], x: Option<f64>) -> Vec<String> {
    parts
        .iter()
        .filter_map(|part| match part {
            EntityType::Line(line) => {
                let vertical = (line.start.x - line.end.x).abs() < 1e-9;
                match x {
                    Some(x) if vertical && (line.start.x - x).abs() < 1e-9 => {
                        Some(line.common.linetype.clone())
                    }
                    None if !vertical => Some(line.common.linetype.clone()),
                    _ => None,
                }
            }
            _ => None,
        })
        .collect()
}

#[test]
fn the_text_is_in_the_overridden_text_style() {
    let (mut doc, handle) = drawing();
    assert_eq!(text_style_of(&explode(&mut doc, &[])), "ROMAN");
    let notes = handle(&doc, "NOTES");
    assert_eq!(text_style_of(&explode(&mut doc, &[(340, notes)])), "NOTES");
}

#[test]
fn the_style_text_style_handle_wins_over_a_stale_name() {
    // DWG stores the handle; a name that no longer matches it is not used.
    let (mut doc, handle) = drawing();
    let notes = handle(&doc, "NOTES");
    doc.dim_styles.get_mut("T").unwrap().dimtxsty_handle = notes;
    assert_eq!(text_style_of(&explode(&mut doc, &[])), "NOTES");
}

#[test]
fn dimension_and_extension_lines_take_the_style_linetypes() {
    let (mut doc, handle) = drawing();
    let (dashed, center, hidden) = (
        handle(&doc, "DASHED"),
        handle(&doc, "CENTER"),
        handle(&doc, "HIDDEN"),
    );
    {
        let style = doc.dim_styles.get_mut("T").unwrap();
        style.dimltex_handle = dashed;
        style.dimltex1_handle = center;
        style.dimltex2_handle = hidden;
    }
    let parts = explode(&mut doc, &[]);
    let line = linetypes(&parts, None);
    assert!(!line.is_empty(), "no dimension line");
    assert!(line.iter().all(|name| name == "DASHED"), "{line:?}");
    assert_eq!(linetypes(&parts, Some(0.0)), ["CENTER"]);
    assert_eq!(linetypes(&parts, Some(40.0)), ["HIDDEN"]);
}

#[test]
fn linetype_overrides_win_over_the_style() {
    let (mut doc, handle) = drawing();
    let (dashed, center, hidden) = (
        handle(&doc, "DASHED"),
        handle(&doc, "CENTER"),
        handle(&doc, "HIDDEN"),
    );
    doc.dim_styles.get_mut("T").unwrap().dimltex_handle = hidden;
    let parts = explode(&mut doc, &[(345, dashed), (346, hidden), (347, center)]);
    let line = linetypes(&parts, None);
    assert!(line.iter().all(|name| name == "DASHED"), "{line:?}");
    assert_eq!(linetypes(&parts, Some(0.0)), ["HIDDEN"]);
    assert_eq!(linetypes(&parts, Some(40.0)), ["CENTER"]);
    // Without a linetype in the style or the overrides the lines keep the
    // dimension's own.
    let (mut plain, _) = drawing();
    let parts = explode(&mut plain, &[]);
    assert_eq!(linetypes(&parts, Some(0.0)), [""]);
}
