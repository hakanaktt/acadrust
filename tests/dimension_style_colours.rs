//! DIMCLRD, DIMCLRE and DIMCLRT colour the parts of a dimension whose
//! geometry is rebuilt. ByBlock is the dimension's own colour.

use acadrust::entities::{Dimension, DimensionAligned, DimensionLinear, EntityType};
use acadrust::tables::DimStyle;
use acadrust::types::{Color, Vector3};
use acadrust::CadDocument;

fn explode(aligned: bool, edit: impl FnOnce(&mut DimStyle)) -> Vec<EntityType> {
    let mut doc = CadDocument::new();
    let mut style = DimStyle::new("T");
    style.dimtad = 0;
    edit(&mut style);
    doc.dim_styles.add(style).unwrap();
    let (to, on) = (Vector3::new(40.0, 0.0, 0.0), Vector3::new(40.0, 10.0, 0.0));
    let mut dimension = if aligned {
        let mut d = DimensionAligned::new(Vector3::ZERO, to);
        d.definition_point = on;
        Dimension::Aligned(d)
    } else {
        let mut d = DimensionLinear::new(Vector3::ZERO, to);
        d.definition_point = on;
        Dimension::Linear(d)
    };
    let base = dimension.base_mut();
    base.definition_point = on;
    base.style_name = "T".into();
    base.common.color = Color::Index(30);
    doc.explode_entity(&EntityType::Dimension(Box::new(dimension)))
}

/// Colours of (extension lines, dimension line, arrows, text).
fn colours(parts: &[EntityType]) -> [Vec<Color>; 4] {
    let mut out: [Vec<Color>; 4] = Default::default();
    for part in parts {
        let slot = match part {
            EntityType::Line(l) if (l.start.x - l.end.x).abs() < 1e-9 => 0,
            EntityType::Line(_) => 1,
            EntityType::Solid(_) => 2,
            EntityType::MText(_) => 3,
            _ => continue,
        };
        if !out[slot].contains(&part.common().color) {
            out[slot].push(part.common().color);
        }
    }
    out
}

fn all(color: Color) -> [Vec<Color>; 4] {
    [vec![color], vec![color], vec![color], vec![color]]
}

#[test]
fn byblock_is_the_dimensions_own_colour() {
    assert_eq!(colours(&explode(false, |_| {})), all(Color::Index(30)));
}

#[test]
fn dimclrd_colours_the_dimension_line_and_arrows() {
    let got = colours(&explode(false, |s| s.dimclrd = 10));
    assert_eq!(got[1], [Color::Index(10)]);
    assert_eq!(got[2], [Color::Index(10)]);
    assert_eq!(got[0], [Color::Index(30)]);
    assert_eq!(got[3], [Color::Index(30)]);
}

#[test]
fn dimclre_colours_the_extension_lines() {
    for aligned in [false, true] {
        let got = colours(&explode(aligned, |s| s.dimclre = 94));
        assert_eq!(got[0], [Color::Index(94)]);
        assert_eq!(got[1], [Color::Index(30)]);
    }
}

#[test]
fn dimclrt_colours_the_text() {
    let got = colours(&explode(false, |s| s.dimclrt = 220));
    assert_eq!(got[3], [Color::Index(220)]);
    assert_eq!(got[1], [Color::Index(30)]);
}

#[test]
fn bylayer_is_bylayer() {
    assert_eq!(colours(&explode(false, |s| s.dimclrt = 256))[3], [Color::ByLayer]);
}

#[test]
fn a_true_colour_wins() {
    let rgb = Color::from_rgb(10, 20, 30);
    let got = colours(&explode(false, |s| {
        s.dimclrd = 10;
        s.dimclrd_true_color = Some(rgb);
    }));
    assert_eq!(got[1], [rgb]);
}
