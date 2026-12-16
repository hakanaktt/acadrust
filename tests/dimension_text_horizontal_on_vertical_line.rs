//! With DIMTIH on the text stays horizontal. DIMTAD only lifts it off a
//! dimension line that is horizontal too: on any other line it is centred and
//! the line is broken around it.

use acadrust::entities::{Dimension, DimensionAligned, DimensionLinear, EntityType, MText};
use acadrust::tables::DimStyle;
use acadrust::types::Vector3;
use acadrust::CadDocument;

fn explode(dimension: Dimension, dimtad: i16, dimtih: bool) -> Vec<EntityType> {
    let mut doc = CadDocument::new();
    let mut style = DimStyle::new("T");
    style.dimtad = dimtad;
    style.dimtih = dimtih;
    style.dimtxt = 2.0;
    style.dimgap = 0.5;
    style.dimasz = 1.0;
    style.dimexo = 0.0;
    style.dimexe = 0.0;
    style.dimse1 = true;
    style.dimse2 = true;
    doc.dim_styles.add(style).unwrap();
    let mut dimension = dimension;
    dimension.base_mut().style_name = "T".into();
    doc.explode_entity(&EntityType::Dimension(Box::new(dimension)))
}

fn linear(to: Vector3, rotation: f64) -> Dimension {
    let mut d = DimensionLinear::rotated(Vector3::ZERO, to, rotation);
    d.definition_point = to;
    d.base.definition_point = to;
    Dimension::Linear(d)
}

fn text(parts: &[EntityType]) -> &MText {
    parts
        .iter()
        .find_map(|part| match part {
            EntityType::MText(m) => Some(&**m),
            _ => None,
        })
        .expect("dimension text")
}

/// Whether any LINE passes through `point`.
fn line_through(parts: &[EntityType], point: Vector3) -> bool {
    parts.iter().any(|part| match part {
        EntityType::Line(l) => {
            let length = l.start.distance(&l.end);
            (l.start.distance(&point) + l.end.distance(&point) - length).abs() < 1e-9
        }
        _ => false,
    })
}

fn vertical(dimtad: i16, dimtih: bool) -> Vec<EntityType> {
    explode(
        linear(Vector3::new(0.0, 40.0, 0.0), std::f64::consts::FRAC_PI_2),
        dimtad,
        dimtih,
    )
}

#[test]
fn horizontal_text_is_centred_on_a_vertical_line() {
    for dimtad in 1..=4 {
        let parts = vertical(dimtad, true);
        let at = text(&parts).insertion_point;
        assert!(at.distance(&Vector3::new(0.0, 20.0, 0.0)) < 1e-9, "DIMTAD {dimtad}: {at:?}");
        assert!(text(&parts).rotation.abs() < 1e-12);
    }
}

#[test]
fn the_vertical_line_is_broken_clear_of_the_text() {
    let parts = vertical(1, true);
    // Half the text height plus DIMGAP on each side of the middle.
    for y in [18.6, 19.0, 20.0, 21.0, 21.4] {
        assert!(!line_through(&parts, Vector3::new(0.0, y, 0.0)), "line at y = {y}");
    }
    for y in [10.0, 30.0] {
        assert!(line_through(&parts, Vector3::new(0.0, y, 0.0)), "no line at y = {y}");
    }
}

#[test]
fn horizontal_text_is_centred_on_an_oblique_line() {
    let mut d = DimensionAligned::new(Vector3::ZERO, Vector3::new(30.0, 40.0, 0.0));
    d.definition_point = Vector3::new(30.0, 40.0, 0.0);
    d.base.definition_point = d.definition_point;
    let parts = explode(Dimension::Aligned(d), 1, true);
    let at = text(&parts).insertion_point;
    assert!(at.distance(&Vector3::new(15.0, 20.0, 0.0)) < 1e-9, "{at:?}");
    assert!(!line_through(&parts, Vector3::new(15.0, 20.0, 0.0)));
}

#[test]
fn horizontal_text_is_still_above_a_horizontal_line() {
    let parts = explode(linear(Vector3::new(40.0, 0.0, 0.0), 0.0), 1, true);
    let at = text(&parts).insertion_point;
    assert!(at.distance(&Vector3::new(20.0, 1.5, 0.0)) < 1e-9, "{at:?}");
    assert!(line_through(&parts, Vector3::new(20.0, 0.0, 0.0)));
}

#[test]
fn text_that_follows_the_line_is_still_beside_a_vertical_one() {
    let parts = vertical(1, false);
    let at = text(&parts).insertion_point;
    assert!(at.distance(&Vector3::new(-1.5, 20.0, 0.0)) < 1e-9, "{at:?}");
    assert!(line_through(&parts, Vector3::new(0.0, 20.0, 0.0)));
}
