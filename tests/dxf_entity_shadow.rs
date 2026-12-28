//! An entity's ByBlock material and shadow display through DXF.
//!
//! AutoCAD writes a ByBlock material as group 347 naming the `ByBlock`
//! MATERIAL object, and a shadow display other than "casts and receives" as
//! group 284 (1 casts, 2 receives, 3 ignores), from AC1021 on.

use std::io::Cursor;

use acadrust::entities::{EntityType, Line};
use acadrust::objects::{Material, ObjectType};
use acadrust::types::{DxfVersion, Vector3};
use acadrust::{CadDocument, DxfReader, DxfWriter};

/// A line with a ByBlock material that only receives shadows, through DXF.
fn through_dxf() -> (CadDocument, Line) {
    let mut doc = CadDocument::with_version(DxfVersion::AC1032);
    let dictionary = doc.header.acad_material_dict_handle;
    let mut material = Material::new();
    material.name = "ByBlock".to_string();
    material.handle = doc.allocate_handle();
    material.owner = dictionary;
    let handle = material.handle;
    if let Some(ObjectType::Dictionary(dictionary)) = doc.objects.get_mut(&dictionary) {
        dictionary.entries.retain(|(name, _)| name != "ByBlock");
        dictionary.add_entry("ByBlock", handle);
    }
    doc.objects
        .insert(handle, ObjectType::Material(Box::new(material)));
    let mut line = Line::from_points(Vector3::ZERO, Vector3::new(4.0, 0.0, 0.0));
    line.common.extras_mut().material_flags = 0b01;
    line.common.extras_mut().shadow_flags = 2;
    doc.add_entity(EntityType::Line(line)).unwrap();
    let bytes = DxfWriter::new(&doc).write_to_vec().unwrap();
    let back = DxfReader::from_reader(Cursor::new(bytes))
        .unwrap()
        .read()
        .unwrap();
    let line = back
        .entities()
        .find_map(|e| match e {
            EntityType::Line(line) => Some(line.clone()),
            _ => None,
        })
        .expect("the line");
    (back, line)
}

#[test]
fn a_byblock_material_is_kept() {
    let (doc, line) = through_dxf();
    let material = line.common.material_handle().and_then(|h| doc.objects.get(&h));
    assert!(
        matches!(material, Some(ObjectType::Material(m)) if m.name == "ByBlock"),
        "material flags {}, handle {:?}",
        line.common.material_flags(),
        line.common.material_handle()
    );
}

#[test]
fn the_shadow_display_is_kept() {
    assert_eq!(through_dxf().1.common.shadow_flags(), 2);
}
