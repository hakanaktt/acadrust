//! The material of an entity through DXF and DWG.
//!
//! An entity with a material of its own names the MATERIAL object by its
//! handle: group 347 of the common entity data in DXF, from the AC1021
//! format (AutoCAD 2007) on. An entity whose material is ByLayer has no such
//! group.

use std::io::Cursor;

use acadrust::entities::{
    Circle, Dimension, DimensionLinear, EntityType, Face3D, Line, LwPolyline, MText,
};
use acadrust::objects::{Material, ObjectType};
use acadrust::types::{Color, DxfVersion, Vector2, Vector3};
use acadrust::xdata::{ExtendedDataRecord, XDataValue};
use acadrust::{CadDocument, DwgReader, DwgWriter, DxfReader, DxfWriter, Handle};

/// The formats that store the material of an entity.
const WITH_MATERIAL: [DxfVersion; 4] = [
    DxfVersion::AC1021,
    DxfVersion::AC1024,
    DxfVersion::AC1027,
    DxfVersion::AC1032,
];

/// A drawing of `version` with the material `Pool` in its material
/// dictionary. Returns the material's handle.
fn with_material(version: DxfVersion) -> (CadDocument, Handle) {
    let mut doc = CadDocument::with_version(version);
    let dictionary = doc.header.acad_material_dict_handle;
    let mut material = Material::new();
    material.name = "Pool".to_string();
    material.handle = doc.allocate_handle();
    material.owner = dictionary;
    let handle = material.handle;
    if let Some(ObjectType::Dictionary(dictionary)) = doc.objects.get_mut(&dictionary) {
        dictionary.add_entry("Pool", handle);
    }
    doc.objects
        .insert(handle, ObjectType::Material(Box::new(material)));
    (doc, handle)
}

/// One entity of several kinds, none with a material yet.
fn kinds() -> Vec<(&'static str, EntityType)> {
    let mut text = MText::new();
    text.value = "pool".to_string();
    vec![
        (
            "LINE",
            EntityType::Line(Line::from_points(
                Vector3::ZERO,
                Vector3::new(4.0, 0.0, 0.0),
            )),
        ),
        (
            "CIRCLE",
            EntityType::Circle(Circle::from_center_radius(Vector3::ZERO, 2.0)),
        ),
        (
            "3DFACE",
            EntityType::Face3D(Box::new(Face3D::new(
                Vector3::new(0.0, 0.0, 0.0),
                Vector3::new(4.0, 0.0, 0.0),
                Vector3::new(4.0, 4.0, 0.0),
                Vector3::new(0.0, 4.0, 0.0),
            ))),
        ),
        (
            "LWPOLYLINE",
            EntityType::LwPolyline(LwPolyline::from_points(vec![
                Vector2::new(0.0, 0.0),
                Vector2::new(4.0, 0.0),
                Vector2::new(4.0, 4.0),
            ])),
        ),
        ("MTEXT", EntityType::MText(Box::new(text))),
    ]
}

/// Adds `entity` to `doc` with `material` as its own material.
fn add_with_material(doc: &mut CadDocument, mut entity: EntityType, material: Handle) -> Handle {
    let common = entity.common_mut();
    common.extras_mut().material_flags = 3;
    common.extras_mut().material_handle = Some(material);
    doc.add_entity(entity).expect("the entity is added")
}

fn dxf_text(doc: &CadDocument) -> String {
    String::from_utf8(DxfWriter::new(doc).write_to_vec().expect("dxf write")).expect("ASCII DXF")
}

fn read_dxf(text: &str) -> CadDocument {
    DxfReader::from_reader(Cursor::new(text.as_bytes().to_vec()))
        .expect("dxf open")
        .read()
        .expect("dxf read")
}

/// The groups of a DXF text: code and value as written.
fn groups(text: &str) -> Vec<(i32, String)> {
    let lines: Vec<&str> = text.lines().collect();
    lines
        .chunks(2)
        .filter(|pair| pair.len() == 2)
        .map(|pair| {
            (
                pair[0].trim().parse().expect("a group code"),
                pair[1].to_string(),
            )
        })
        .collect()
}

fn is_handle(value: &str, handle: Handle) -> bool {
    u64::from_str_radix(value.trim(), 16) == Ok(handle.value())
}

/// Where the record with handle `handle` (group 5) starts and ends in
/// `groups`: from its group 0 up to the next one.
fn record_span(groups: &[(i32, String)], handle: Handle) -> std::ops::Range<usize> {
    let at = groups
        .iter()
        .position(|(code, value)| *code == 5 && is_handle(value, handle))
        .expect("the record");
    let start = groups[..at]
        .iter()
        .rposition(|(code, _)| *code == 0)
        .expect("the start of the record");
    let end = groups[at..]
        .iter()
        .position(|(code, _)| *code == 0)
        .map_or(groups.len(), |next| at + next);
    start..end
}

/// The handles in the groups 347 of the record with handle `handle`, before
/// its extended data.
fn material_groups(text: &str, handle: Handle) -> Vec<u64> {
    let groups = groups(text);
    groups[record_span(&groups, handle)]
        .iter()
        .take_while(|(code, _)| *code != 1001)
        .filter(|(code, _)| *code == 347)
        .map(|(_, value)| u64::from_str_radix(value.trim(), 16).expect("a handle"))
        .collect()
}

/// The handle of the material `Pool` of a drawing that was read.
fn pool_of(doc: &CadDocument) -> Handle {
    doc.objects
        .iter()
        .find_map(|(handle, object)| match object {
            ObjectType::Material(material) if material.name == "Pool" => Some(*handle),
            _ => None,
        })
        .expect("the material is read")
}

fn material_of(doc: &CadDocument, entity: Handle) -> (u8, Option<Handle>) {
    let common = doc.get_entity(entity).expect("the entity is read").common();
    (common.material_flags(), common.material_handle())
}

#[test]
fn an_entity_keeps_its_material_through_dxf() {
    for version in WITH_MATERIAL {
        let (mut doc, material) = with_material(version);
        let entities: Vec<(&str, Handle)> = kinds()
            .into_iter()
            .map(|(name, entity)| (name, add_with_material(&mut doc, entity, material)))
            .collect();
        let read = read_dxf(&dxf_text(&doc));
        let pool = pool_of(&read);
        for (name, entity) in entities {
            assert_eq!(
                material_of(&read, entity),
                (3, Some(pool)),
                "{version:?} {name}: the material after DXF"
            );
        }
    }
}

#[test]
fn the_dxf_writer_writes_the_material_as_group_347() {
    for version in WITH_MATERIAL {
        let (mut doc, material) = with_material(version);
        let entities: Vec<(&str, Handle)> = kinds()
            .into_iter()
            .map(|(name, entity)| (name, add_with_material(&mut doc, entity, material)))
            .collect();
        let text = dxf_text(&doc);
        for (name, entity) in entities {
            assert_eq!(
                material_groups(&text, entity),
                [material.value()],
                "{version:?} {name}: group 347 of the record"
            );
        }
    }
}

#[test]
fn the_dxf_reader_takes_group_347_of_an_entity_as_its_material() {
    // The file of another program: the line is written without a material
    // and the group is put in behind its layer, where AutoCAD writes it.
    for version in WITH_MATERIAL {
        let (mut doc, material) = with_material(version);
        let line = doc
            .add_entity(EntityType::Line(Line::from_points(
                Vector3::ZERO,
                Vector3::new(4.0, 0.0, 0.0),
            )))
            .expect("the line is added");
        let mut groups = groups(&dxf_text(&doc));
        let record = record_span(&groups, line);
        assert!(
            groups[record.clone()].iter().all(|(code, _)| *code != 347),
            "{version:?}: a line whose material is ByLayer has no group 347"
        );
        let layer = record.start
            + groups[record]
                .iter()
                .position(|(code, _)| *code == 8)
                .expect("the layer of the line");
        groups.insert(layer + 1, (347, format!("{:X}", material.value())));
        let text: String = groups
            .iter()
            .map(|(code, value)| format!("{code:>3}\n{value}\n"))
            .collect();
        let read = read_dxf(&text);
        assert_eq!(
            material_of(&read, line),
            (3, Some(pool_of(&read))),
            "{version:?}: the material read from group 347"
        );
    }
}

#[test]
fn a_dimension_keeps_its_material_beside_a_linetype_override() {
    // DIMLTEX2 is group 347 of a dimension style, and the override of it on
    // one dimension is a (1070 347, 1005 handle) pair of its extended data:
    // not the material, and not lost to it.
    for version in WITH_MATERIAL {
        let (mut doc, material) = with_material(version);
        let linetype = doc
            .line_types
            .get("Continuous")
            .expect("the Continuous linetype")
            .handle;
        let mut dimension = DimensionLinear::new(Vector3::ZERO, Vector3::new(40.0, 0.0, 0.0));
        dimension.definition_point = Vector3::new(40.0, 10.0, 0.0);
        dimension.base.definition_point = dimension.definition_point;
        let mut overrides = ExtendedDataRecord::new("ACAD");
        overrides.add_value(XDataValue::String("DSTYLE".into()));
        overrides.add_value(XDataValue::ControlString("{".into()));
        overrides.add_value(XDataValue::Integer16(347));
        overrides.add_value(XDataValue::Handle(linetype));
        overrides.add_value(XDataValue::ControlString("}".into()));
        dimension.base.common.extras_mut().extended_data.add_record(overrides);
        let dimension = add_with_material(
            &mut doc,
            EntityType::Dimension(Box::new(Dimension::Linear(dimension))),
            material,
        );
        let read = read_dxf(&dxf_text(&doc));
        assert_eq!(
            material_of(&read, dimension),
            (3, Some(pool_of(&read))),
            "{version:?}: the material of the dimension"
        );
        let entity = read.get_entity(dimension).expect("the dimension is read");
        let style = read
            .dim_styles
            .get("Standard")
            .expect("the Standard dimension style")
            .with_overrides(&entity.common().extended_data())
            .expect("the overrides of the dimension");
        assert_eq!(
            style.dimltex2_handle, linetype,
            "{version:?}: the override of DIMLTEX2"
        );
    }
}
#[test]
fn an_entity_keeps_its_material_through_dwg() {
    // DWG stores the material in the common entity data of the same
    // formats, and kept it before DXF did.
    for version in WITH_MATERIAL {
        let (mut doc, material) = with_material(version);
        let entities: Vec<(&str, Handle)> = kinds()
            .into_iter()
            .map(|(name, entity)| (name, add_with_material(&mut doc, entity, material)))
            .collect();
        let bytes = DwgWriter::write_to_vec(&doc).expect("dwg write");
        let read = DwgReader::from_stream(Cursor::new(bytes))
            .read()
            .expect("dwg read");
        let pool = pool_of(&read);
        for (name, entity) in entities {
            assert_eq!(
                material_of(&read, entity),
                (3, Some(pool)),
                "{version:?} {name}: the material after DWG"
            );
        }
    }
}

#[test]
fn formats_before_ac1021_write_no_material_group() {
    for version in [DxfVersion::AC1014, DxfVersion::AC1015, DxfVersion::AC1018] {
        let (mut doc, material) = with_material(version);
        let entities: Vec<(&str, Handle)> = kinds()
            .into_iter()
            .map(|(name, entity)| (name, add_with_material(&mut doc, entity, material)))
            .collect();
        let text = dxf_text(&doc);
        for (name, entity) in entities {
            assert_eq!(
                material_groups(&text, entity),
                [0_u64; 0],
                "{version:?} {name}: no group 347 before AC1021"
            );
        }
    }
}

#[test]
fn an_entity_whose_material_is_bylayer_has_no_group_347() {
    // The material of the layer is group 347 of the LAYER record; it is not
    // the entity's, which stays ByLayer.
    for version in WITH_MATERIAL {
        let (mut doc, material) = with_material(version);
        doc.layers.get_mut("0").expect("layer 0").material = material;
        let line = doc
            .add_entity(EntityType::Line(Line::from_points(
                Vector3::ZERO,
                Vector3::new(4.0, 0.0, 0.0),
            )))
            .expect("the line is added");
        let text = dxf_text(&doc);
        assert_eq!(material_groups(&text, line), [0_u64; 0], "{version:?}");
        let read = read_dxf(&text);
        assert_eq!(material_of(&read, line), (0, None), "{version:?}");
        assert_eq!(
            read.layers.get("0").expect("layer 0").material,
            pool_of(&read),
            "{version:?}: the material of the layer"
        );
    }
}

#[test]
fn a_material_that_is_not_in_the_drawing_is_not_written() {
    // A handle that leads nowhere would leave a dangling pointer in the
    // file; the entity is then written as ByLayer, as the DWG writer does.
    let (mut doc, _) = with_material(DxfVersion::AC1032);
    let line = add_with_material(
        &mut doc,
        EntityType::Line(Line::from_points(
            Vector3::ZERO,
            Vector3::new(4.0, 0.0, 0.0),
        )),
        Handle::new(0xFFFF_FFF0),
    );
    assert_eq!(material_groups(&dxf_text(&doc), line), [0_u64; 0]);
}

#[test]
fn the_material_is_written_behind_the_linetype() {
    // Where AutoCAD writes it: layer, linetype, material, colour.
    let (mut doc, material) = with_material(DxfVersion::AC1032);
    let mut line = Line::from_points(Vector3::ZERO, Vector3::new(4.0, 0.0, 0.0));
    line.common.linetype = "Continuous".to_string();
    line.common.color = Color::Index(1);
    let line = add_with_material(&mut doc, EntityType::Line(line), material);
    let groups = groups(&dxf_text(&doc));
    let codes: Vec<i32> = groups[record_span(&groups, line)]
        .iter()
        .map(|(code, _)| *code)
        .filter(|code| [8, 6, 347, 62].contains(code))
        .collect();
    assert_eq!(codes, [8, 6, 347, 62]);
}
