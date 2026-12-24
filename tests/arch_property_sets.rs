//! Property sets written into a drawing without any, saved and read again.
#![cfg(feature = "arch")]

use std::io::Cursor;

use acadrust::classes::arch::property_set::{
    add_properties, add_property_set_definition, apply_definition_to, attach_property_set, detach_property_set,
    property_set_definitions, property_sets, remove_property, set_property_set_objects, set_property_value,
    NewProperty, PropertyKind, PropertyValue,
};
use acadrust::entities::Line;
use acadrust::types::{DxfVersion, Handle, Vector3};
use acadrust::{CadDocument, DwgReader, DwgWriter, EntityType};

fn new(name: &str, kind: PropertyKind, default: PropertyValue) -> NewProperty {
    NewProperty { name: name.into(), description: String::new(), kind, default }
}

fn line(doc: &mut CadDocument) -> Handle {
    doc.add_entity(EntityType::Line(Line::from_points(Vector3::ZERO, Vector3::new(5.0, 0.0, 0.0)))).unwrap()
}

fn saved(doc: &CadDocument) -> CadDocument {
    let bytes = DwgWriter::write_to_vec(doc).unwrap();
    DwgReader::from_stream(Cursor::new(bytes)).read().unwrap()
}

#[test]
fn a_set_of_every_type_comes_back_with_its_values() {
    for version in [DxfVersion::AC1024, DxfVersion::AC1027, DxfVersion::AC1032] {
        let mut doc = CadDocument::with_version(version);
        let object = line(&mut doc);
        let properties = [
            new("Material", PropertyKind::Text, PropertyValue::Text("--".into())),
            new("Weight", PropertyKind::Real, PropertyValue::Real(0.0)),
            new("Count", PropertyKind::Integer, PropertyValue::Integer(1)),
            new("Checked", PropertyKind::TrueFalse, PropertyValue::Bool(false)),
        ];
        let definition =
            add_property_set_definition(&mut doc, "Parts", "Bought parts", &["AcDbLine"], &properties).unwrap();
        assert!(add_property_set_definition(&mut doc, "parts", "", &["AcDbLine"], &[]).is_err());
        let set = attach_property_set(&mut doc, object, definition, &[(1, PropertyValue::Real(2.5))]).unwrap();
        assert!(attach_property_set(&mut doc, object, definition, &[]).is_err());
        set_property_value(&mut doc, set, 0, &PropertyValue::Text("Çelik".into())).unwrap();
        assert!(set_property_value(&mut doc, set, 0, &PropertyValue::Integer(4)).is_err());

        let back = saved(&doc);
        let definitions = property_set_definitions(&back);
        assert_eq!(definitions, property_set_definitions(&doc), "{version:?}");
        assert_eq!(definitions[0].name, "Parts");
        assert_eq!(definitions[0].applies_to, ["AcDbLine"]);
        let sets = property_sets(&back, object);
        assert_eq!(sets.len(), 1, "{version:?}");
        assert_eq!(
            sets[0].values,
            [
                (0, PropertyValue::Text("Çelik".into())),
                (1, PropertyValue::Real(2.5)),
                (2, PropertyValue::Integer(1)),
                (3, PropertyValue::Bool(false)),
            ]
        );
    }
}

#[test]
fn a_changed_definition_reaches_its_sets() {
    let mut doc = CadDocument::with_version(DxfVersion::AC1032);
    let (first, second) = (line(&mut doc), line(&mut doc));
    let text = |name| new(name, PropertyKind::Text, PropertyValue::Text(String::new()));
    let definition = add_property_set_definition(&mut doc, "A", "", &["AcDbLine"], &[text("One"), text("Two")]).unwrap();
    let set = attach_property_set(&mut doc, first, definition, &[]).unwrap();
    attach_property_set(&mut doc, second, definition, &[]).unwrap();
    remove_property(&mut doc, definition, 0).unwrap();
    assert!(add_properties(&mut doc, definition, &[text("two")]).is_err());
    add_properties(&mut doc, definition, &[new("Three", PropertyKind::Real, PropertyValue::Real(3.0))]).unwrap();
    apply_definition_to(&mut doc, definition, "AcDbCircle").unwrap();
    detach_property_set(&mut doc, set).unwrap();

    let back = saved(&doc);
    let known = &property_set_definitions(&back)[0];
    assert_eq!(known.applies_to, ["AcDbLine", "AcDbCircle"]);
    assert_eq!(known.properties.iter().map(|p| (p.index, p.name.as_str())).collect::<Vec<_>>(), [(1, "Two"), (2, "Three")]);
    assert!(property_sets(&back, first).is_empty());
    let values = &property_sets(&back, second)[0].values;
    assert_eq!(*values, [(1, PropertyValue::Text(String::new())), (2, PropertyValue::Real(3.0))]);

    let mut doc = back;
    let set = property_sets(&doc, second)[0].handle;
    assert_eq!(property_sets(&doc, second)[0].object, second);
    set_property_set_objects(&mut doc, &[(set, first)]).unwrap();
    assert_eq!(property_sets(&doc, second)[0].object, first);
}
