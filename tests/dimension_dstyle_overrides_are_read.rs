//! What one dimension overrides in its DSTYLE extended data is applied when
//! its geometry is rebuilt, as the same value in its style would be.

use acadrust::entities::{Dimension, DimensionLinear, EntityType};
use acadrust::tables::DimStyle;
use acadrust::types::{Color, Handle, Vector3};
use acadrust::xdata::{ExtendedData, ExtendedDataRecord, XDataValue};
use acadrust::CadDocument;

fn dstyle(pairs: &[(i16, XDataValue)]) -> ExtendedDataRecord {
    let mut record = ExtendedDataRecord::new("ACAD");
    record.add_value(XDataValue::String("DSTYLE".into()));
    record.add_value(XDataValue::ControlString("{".into()));
    for (code, value) in pairs {
        record.add_value(XDataValue::Integer16(*code));
        record.add_value(value.clone());
    }
    record.add_value(XDataValue::ControlString("}".into()));
    record
}

fn on() -> XDataValue {
    XDataValue::Integer16(1)
}

/// A 40 long horizontal dimension with its line 10 above the measured points.
fn explode(pairs: &[(i16, XDataValue)]) -> Vec<EntityType> {
    let mut doc = CadDocument::new();
    let mut style = DimStyle::new("T");
    style.dimtad = 0;
    style.dimexo = 1.0;
    style.dimexe = 2.0;
    doc.dim_styles.add(style).unwrap();
    let mut d = DimensionLinear::new(Vector3::ZERO, Vector3::new(40.0, 0.0, 0.0));
    d.definition_point = Vector3::new(40.0, 10.0, 0.0);
    d.base.definition_point = d.definition_point;
    d.base.style_name = "T".into();
    d.base.common.extras_mut().extended_data.add_record(dstyle(pairs));
    doc.explode_entity(&EntityType::Dimension(Box::new(Dimension::Linear(d))))
}

/// (x, lowest y, highest y) of each vertical LINE: the extension lines.
fn extension_lines(parts: &[EntityType]) -> Vec<(f64, f64, f64)> {
    parts
        .iter()
        .filter_map(|part| match part {
            EntityType::Line(l) if (l.start.x - l.end.x).abs() < 1e-9 => {
                Some((l.start.x, l.start.y.min(l.end.y), l.start.y.max(l.end.y)))
            }
            _ => None,
        })
        .collect()
}

fn dimension_line_pieces(parts: &[EntityType]) -> usize {
    parts
        .iter()
        .filter(|part| matches!(part, EntityType::Line(l) if (l.start.y - l.end.y).abs() < 1e-9))
        .count()
}

#[test]
fn without_overrides_both_extension_lines_are_drawn() {
    assert_eq!(extension_lines(&explode(&[])), [(0.0, 1.0, 12.0), (40.0, 1.0, 12.0)]);
}

#[test]
fn dimse1_suppresses_the_first_extension_line() {
    assert_eq!(extension_lines(&explode(&[(75, on())])), [(40.0, 1.0, 12.0)]);
}

#[test]
fn dimse2_suppresses_the_second_extension_line() {
    assert_eq!(extension_lines(&explode(&[(76, on())])), [(0.0, 1.0, 12.0)]);
}

#[test]
fn dimsd1_and_dimsd2_suppress_the_dimension_line() {
    assert!(dimension_line_pieces(&explode(&[])) > 0);
    assert_eq!(dimension_line_pieces(&explode(&[(281, on()), (282, on())])), 0);
}

#[test]
fn dimfxl_and_dimfxlon_fix_the_extension_line_length() {
    let parts = explode(&[(49, XDataValue::Real(3.0)), (290, on())]);
    assert_eq!(extension_lines(&parts), [(0.0, 1.0, 4.0), (40.0, 1.0, 4.0)]);
}

#[test]
fn dimtih_off_turns_the_text_of_a_vertical_dimension() {
    let turned = |pairs: &[(i16, XDataValue)]| {
        let mut doc = CadDocument::new();
        let mut style = DimStyle::new("T");
        style.dimtad = 0;
        style.dimtih = true;
        doc.dim_styles.add(style).unwrap();
        let to = Vector3::new(0.0, 40.0, 0.0);
        let mut d = DimensionLinear::rotated(Vector3::ZERO, to, std::f64::consts::FRAC_PI_2);
        d.definition_point = to;
        d.base.style_name = "T".into();
        d.base.common.extras_mut().extended_data.add_record(dstyle(pairs));
        doc.explode_entity(&EntityType::Dimension(Box::new(Dimension::Linear(d))))
            .iter()
            .find_map(|part| match part {
                EntityType::MText(m) => Some(m.rotation),
                _ => None,
            })
            .unwrap()
    };
    assert!(turned(&[]).abs() < 1e-12);
    let rotation = turned(&[(73, XDataValue::Integer16(0))]);
    assert!((rotation - std::f64::consts::FRAC_PI_2).abs() < 1e-9, "{rotation}");
}

#[test]
fn every_plain_variable_is_read() {
    let real = XDataValue::Real(7.5);
    let int = XDataValue::Integer16(5);
    let handle = XDataValue::Handle(Handle::new(0xCAFE));
    let h = Handle::new(0xCAFE);
    let mut pairs: Vec<(i16, XDataValue)> = Vec::new();
    let mut expected = DimStyle::standard();
    macro_rules! case {
        ($code:literal, $value:expr, $field:ident = $want:expr) => {
            pairs.push(($code, $value.clone()));
            expected.$field = $want;
        };
    }
    case!(47, real, dimtp = 7.5);
    case!(48, real, dimtm = 7.5);
    case!(49, real, dimfxl = 7.5);
    case!(50, real, dimjogang = 7.5);
    case!(143, real, dimaltf = 7.5);
    case!(145, real, dimtvp = 7.5);
    case!(146, real, dimtfac = 7.5);
    case!(148, real, dimaltrnd = 7.5);
    case!(71, on(), dimtol = true);
    case!(72, on(), dimlim = true);
    case!(73, on(), dimtih = true);
    case!(74, on(), dimtoh = true);
    case!(75, on(), dimse1 = true);
    case!(76, on(), dimse2 = true);
    case!(90, int, dimarcsym = 5);
    case!(170, on(), dimalt = true);
    case!(171, int, dimaltd = 5);
    case!(172, on(), dimtofl = true);
    case!(173, XDataValue::Integer16(0), dimsah = false);
    case!(174, on(), dimtix = true);
    case!(175, on(), dimsoxd = true);
    case!(176, int, dimclrd = 5);
    case!(177, int, dimclre = 5);
    case!(178, int, dimclrt = 5);
    case!(272, int, dimtdec = 5);
    case!(273, int, dimaltu = 5);
    case!(274, int, dimalttd = 5);
    case!(275, int, dimaunit = 5);
    case!(276, int, dimfrac = 5);
    case!(279, int, dimtmove = 5);
    case!(280, int, dimjust = 5);
    case!(281, on(), dimsd1 = true);
    case!(282, on(), dimsd2 = true);
    case!(283, int, dimtolj = 5);
    case!(284, int, dimtzin = 5);
    case!(285, int, dimaltz = 5);
    case!(286, int, dimalttz = 5);
    case!(287, int, dimfit = 5);
    case!(288, on(), dimupt = true);
    case!(289, int, dimatfit = 5);
    case!(290, on(), dimfxlon = true);
    case!(295, on(), dimtxtdirection = true);
    case!(341, handle, dimldrblk = h);
    case!(342, handle, dimblk = h);
    case!(343, handle, dimblk1 = h);
    case!(344, handle, dimblk2 = h);
    case!(345, handle, dimltex_handle = h);
    case!(346, handle, dimltex1_handle = h);
    case!(347, handle, dimltex2_handle = h);
    case!(371, int, dimlwd = 5);
    case!(372, int, dimlwe = 5);
    pairs.push((4, XDataValue::String("[<>]".into())));
    expected.dimapost = "[<>]".into();
    let mut xdata = ExtendedData::new();
    xdata.add_record(dstyle(&pairs));
    assert_eq!(DimStyle::standard().with_overrides(&xdata), Some(expected));
}

#[test]
fn a_colour_override_replaces_the_styles_true_colour() {
    let mut style = DimStyle::standard();
    style.dimclrd_true_color = Some(Color::from_rgb(1, 2, 3));
    style.dimclre_true_color = Some(Color::from_rgb(1, 2, 3));
    style.dimclrt_true_color = Some(Color::from_rgb(1, 2, 3));
    let mut xdata = ExtendedData::new();
    xdata.add_record(dstyle(&[
        (176, XDataValue::Integer16(10)),
        (177, XDataValue::Integer16(94)),
        (178, XDataValue::Integer16(220)),
    ]));
    let got = style.with_overrides(&xdata).unwrap();
    assert_eq!((got.dimclrd, got.dimclre, got.dimclrt), (10, 94, 220));
    assert_eq!(got.dimclrd_true_color, None);
    assert_eq!(got.dimclre_true_color, None);
    assert_eq!(got.dimclrt_true_color, None);
}
