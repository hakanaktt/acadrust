//! A number is rounded first and written after: one that rounds to zero has no
//! sign, an angle that rounds to a full turn is no turn, and a bearing that
//! rounds to a cardinal point is that point.

use acadrust::entities::Line;
use acadrust::fields::{self, FieldContext};
use acadrust::types::{Handle, Vector3};
use acadrust::{CadDocument, EntityType};

struct Context;

impl FieldContext for Context {
    fn now_julian(&self) -> f64 {
        2460000.0
    }
}

/// The text of a formula field whose value is `value`, with the picture
/// `picture`; with none, that of a formula without a format.
fn shown(value: &str, picture: &str) -> String {
    let code = match picture {
        "" => format!("\\AcExpr ({value})"),
        _ => format!("\\AcExpr ({value}) \\f \"{picture}\""),
    };
    fields::evaluate_code(&CadDocument::new(), &code, &[], None::<Handle>, &Context)
        .unwrap_or_else(|| panic!("{code} has a value"))
}

fn check(cases: &[(&str, &str, &str)]) {
    let wrong: Vec<String> = cases
        .iter()
        .filter_map(|&(value, picture, expected)| {
            let shown = shown(value, picture);
            (shown != expected).then(|| format!("{value} {picture}: {shown}, not {expected}"))
        })
        .collect();
    assert_eq!(wrong, Vec::<String>::new());
}

#[test]
fn a_length_that_rounds_to_zero_has_no_sign() {
    check(&[
        // Decimal
        ("0-0.002", "%lu2%pr2", "0.00"),
        ("0-0.4", "%lu2%pr0", "0"),
        ("0-0.0000001", "%lu2%pr4", "0.0000"),
        ("0-0.002", "%lu2%pr2%zs4", ".00"),
        ("0-0.002", "%lu2%pr2%zs8", "0"),
        ("0-0.002", "%lu2%pr2%ps[(,)]", "(0.00)"),
        // Engineering, architectural and fractional
        ("0-0.004", "%lu3%pr2", "0'-0.00\""),
        ("0-0.004", "%lu3%pr2%zs1", "0.00\""),
        ("0-0.004", "%lu3%pr2%zs2", "0'"),
        ("0-0.006", "%lu4%pr4", "0'-0\""),
        ("0-0.05", "%lu4%pr2%zs1", "0\""),
        ("0-0.05", "%lu5%pr2", "0"),
        // No format: six decimals
        ("0-0.0000001", "", "0.000000"),
    ]);
}

#[test]
fn a_length_that_rounds_to_something_keeps_it() {
    check(&[
        ("0-0.005", "%lu2%pr2", "-0.01"),
        ("0-0.5", "%lu2%pr0", "-1"),
        ("0-12.004", "%lu2%pr2", "-12.00"),
        ("0-0.002", "%lu1%pr2", "-2.00E-03"),
        ("0-0.005", "%lu3%pr2", "-0'-0.01\""),
        ("0-0.05", "%lu4%pr4", "-0'-0 1/16\""),
        ("0-0.4", "%lu5%pr4", "-3/8"),
        ("0-0.002", "", "-0.002000"),
        // Negative numbers in parentheses, also when they round to zero
        ("0-0.002", "%lu2%pr2%nn1", "(0.00)"),
    ]);
}

#[test]
fn an_angle_that_rounds_to_a_full_turn_is_none() {
    check(&[
        ("0-0.0000001", "%au0%pr2", "0.00"),
        ("0-0.002", "%au0%pr0", "0"),
        ("6.283", "%au0%pr0", "0"),
        ("6.2831853", "%au0%pr2%zs8", "0"),
        ("0-0.00001", "%au1%pr0", "0d"),
        ("0-0.00001", "%au1%pr2", "0d0'"),
        ("6.2831853", "%au1%pr4", "0d0'0\""),
        // Less than half a unit short of it, and what is not in degrees
        ("0-0.002", "%au0%pr2", "359.89"),
        ("0-0.00001", "%au1%pr4", "359d59'58\""),
        ("0-0.0000001", "%au2%pr2", "400.00g"),
        ("0-0.0000001", "%au3%pr2", "6.28r"),
    ]);
}

#[test]
fn a_bearing_that_rounds_to_a_cardinal_point_is_that_point() {
    check(&[
        ("0-0.00001", "%au4%pr1", "E"),
        ("0.0000001", "%au4%pr4", "E"),
        ("1.5707", "%au4%pr1", "N"),
        ("3.14159", "%au4%pr1", "W"),
        ("4.712388", "%au4%pr4", "S"),
        ("1.5707", "%au4%pr4", "N 0d0'20\" E"),
        ("0-0.002", "%au4%pr1", "S 89d53' E"),
    ]);
}

/// `%qf4` leaves an angle as it is, negative or over a full turn.
#[test]
fn an_angle_as_it_is_has_one_sign() {
    check(&[
        ("0-0.00001", "%lu0%pr2%qf4", "0.00"),
        ("0-0.00001", "%lu2%pr2%qf4", "0.00g"),
        ("0-0.002", "%lu3%pr2%qf4", "0.00r"),
        ("0-0.002", "%lu1%pr0%qf4", "0d"),
        ("0-0.002", "%lu1%pr4%qf4", "-0d6'53\""),
        ("0-6.29", "%lu1%pr4%qf4", "-360d23'26\""),
        ("0-0.1", "%lu0%pr2%qf4", "-5.73"),
    ]);
}

#[test]
fn the_text_functions_round_first_too() {
    let doc = CadDocument::new();
    let diesel = |expression: &str| {
        fields::evaluate_code(&doc, &format!("\\AcDiesel {expression}"), &[], None, &Context)
    };
    assert_eq!(diesel("$(rtos,-0.002,2,2)").as_deref(), Some("0.00"));
    assert_eq!(diesel("$(rtos,-0.005,2,2)").as_deref(), Some("-0.01"));
    assert_eq!(diesel("$(angtos,-0.0000001,0,2)").as_deref(), Some("0.00"));
}

/// A property without a format has six decimals, like a formula.
#[test]
fn a_property_shows_no_negative_zero() {
    let mut doc = CadDocument::new();
    let line = doc
        .add_entity(EntityType::Line(Line::from_points(
            Vector3::new(-0.0000001, -2.5, 0.0),
            Vector3::new(1.0, 0.0, 0.0),
        )))
        .unwrap();
    let property = |name: &str| {
        let code = format!("\\AcObjProp Object(%<\\_ObjIdx 0>%).{name}");
        fields::evaluate_code(&doc, &code, &[line], None, &Context)
    };
    assert_eq!(
        property("StartPoint").as_deref(),
        Some("0.000000, -2.500000, 0.000000")
    );
}

/// A table cell formats its number with the same pictures.
#[test]
fn a_cell_shows_no_negative_zero() {
    let doc = CadDocument::new();
    assert_eq!(doc.format_with_picture(-0.002, "%lu2%pr2"), "0.00");
    assert_eq!(doc.format_with_picture(-0.02, "%lu2%pr2"), "-0.02");
}
