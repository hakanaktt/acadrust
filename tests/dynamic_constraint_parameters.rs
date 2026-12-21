use acadrust::{
    objects::BlockEvalValue, CadDocument, DwgReader, Handle,
};
use std::io::Cursor;

// constraints.dwg was saved by AutoCAD 2025: block CB holds a circle with a radial
// constraint parameter (rad1 = 20), a circle with a diameter constraint parameter
// (dia1 = 20) and two lines with an angular constraint parameter (ang1 = 37 degrees).
// The reference 0x51B (*U7) has rad1 = 35, dia1 = 2030 and ang1 = 150 (Properties palette).
const INSERT: u64 = 0x51B;

fn read_fixture() -> CadDocument {
    DwgReader::from_stream(Cursor::new(
        include_bytes!("fixtures/dynamic-blocks/constraints.dwg").as_slice(),
    ))
    .read()
    .unwrap()
}

fn value(doc: &CadDocument, insert: Option<Handle>, name: &str) -> f64 {
    let definition = doc
        .dynamic_definition_for_insert(Handle::new(INSERT))
        .unwrap();
    let properties = doc.dynamic_block_properties(definition, insert).unwrap();
    let p = properties.iter().find(|p| p.name == name).unwrap();
    let BlockEvalValue::Real(v) = p.value else {
        panic!("Expected real {p:?}");
    };
    v
}

fn check(name: &str, default: f64, saved: f64) {
    let doc = read_fixture();
    for (insert, expected) in [(None, default), (Some(Handle::new(INSERT)), saved)] {
        let actual = value(&doc, insert, name);
        assert!(
            (actual - expected).abs() < 1e-6,
            "{name} {insert:?}: {actual} != {expected}"
        );
    }
}

#[test]
fn radial_constraint_parameter_has_a_property() {
    check("rad1", 20.0, 35.0);
}

#[test]
fn diameter_constraint_parameter_has_a_property() {
    check("dia1", 20.0, 2030.0);
}

#[test]
fn angular_constraint_parameter_has_a_property() {
    check("ang1", 37f64.to_radians(), 150f64.to_radians());
}
