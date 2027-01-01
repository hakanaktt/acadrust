//! A paragraph on a wall can run straight up or down. Its direction then has neither X nor Y, so `rotation`, the angle
//! seen from above, says nothing about it: only the direction does, and no file may lose it.

use acadrust::entities::{
    AttributeDefinition, AttributeEntity, EntityType, Insert, MText, MTextColumnData, MTextFlag, MirrorPlane, RotationAxis,
};
use acadrust::tables::BlockRecord;
use acadrust::types::{DxfVersion, Handle, Vector3};
use acadrust::{CadDocument, DwgReader, DwgWriter, DxfReader, DxfWriter};
use std::io::Cursor;

const UP: Vector3 = Vector3::new(0.0, 0.0, 1.0);
const DOWN: Vector3 = Vector3::new(0.0, 0.0, -1.0);
/// The wall that faces the viewer who looks along +Y, and one that stands across it.
const FRONT: Vector3 = Vector3::new(0.0, -1.0, 0.0);
const SIDE: Vector3 = Vector3::new(1.0, 0.0, 0.0);
/// A line that climbs a wall: from above it runs along X.
const CLIMBING: Vector3 = Vector3::new(0.8, 0.0, 0.6);
/// What rounding leaves of X or Y in a direction that runs straight up: 6e-17, the cosine of 90 degrees.
const ROUNDING: f64 = 6.123_233_995_736_766e-17;

const BEFORE_EMBEDDED_OBJECTS: [DxfVersion; 3] = [DxfVersion::AC1015, DxfVersion::AC1024, DxfVersion::AC1027];

fn paragraph(direction: Vector3, normal: Vector3) -> MText {
    let mut text = MText::with_value("ONE\\PTWO", Vector3::new(1.0, 2.0, 3.0));
    text.height = 2.5;
    text.normal = normal;
    text.rotation = if direction.x.hypot(direction.y) < 1e-12 { 0.0 } else { direction.y.atan2(direction.x) };
    text.dwg_x_direction = Some(direction);
    text
}

fn with(version: DxfVersion, entity: EntityType) -> (CadDocument, Handle) {
    let mut doc = CadDocument::with_version(version);
    let handle = doc.add_entity(entity).unwrap();
    (doc, handle)
}

/// A block with a definition of several lines and a reference to it with an attribute, both of them this paragraph.
fn with_attributes(version: DxfVersion, text: &MText) -> CadDocument {
    let mut doc = CadDocument::with_version(version);
    let mut record = BlockRecord::new("TAGGED");
    record.handle = doc.allocate_handle();
    record.block_entity_handle = doc.allocate_handle();
    record.block_end_handle = doc.allocate_handle();
    let block = record.handle;
    doc.block_records.add(record).unwrap();
    let mut definition = AttributeDefinition::new("NOTE".into(), "Note".into(), text.value.clone());
    definition.common.owner_handle = block;
    definition.normal = text.normal;
    definition.height = text.height;
    definition.is_multiline = true;
    definition.mtext_flag = MTextFlag::MultiLine;
    definition.line_count = 2;
    definition.embedded_mtext = Some(Box::new(text.clone()));
    doc.add_entity(EntityType::AttributeDefinition(Box::new(definition))).unwrap();
    let mut attribute = AttributeEntity::simple("NOTE", &text.value);
    attribute.normal = text.normal;
    attribute.height = text.height;
    attribute.is_multiline = true;
    attribute.mtext_flag = MTextFlag::MultiLine;
    attribute.line_count = 2;
    attribute.embedded_mtext = Some(Box::new(text.clone()));
    let mut insert = Insert::new("TAGGED", Vector3::ZERO);
    insert.attributes.push(attribute);
    doc.add_entity(EntityType::Insert(Box::new(insert))).unwrap();
    doc
}

/// The paragraphs of the definition and of the attribute.
fn attribute_paragraphs(doc: &CadDocument) -> [MText; 2] {
    let mut definition = None;
    let mut attribute = None;
    for entity in doc.entities() {
        match entity {
            EntityType::AttributeDefinition(a) => definition = a.embedded_mtext.clone(),
            EntityType::Insert(i) => attribute = i.attributes[0].embedded_mtext.clone(),
            _ => {}
        }
    }
    [*definition.expect("a definition of several lines"), *attribute.expect("an attribute of several lines")]
}

fn dxf(doc: &CadDocument, binary: bool) -> Vec<u8> {
    let writer = if binary { DxfWriter::new_binary(doc) } else { DxfWriter::new(doc) };
    writer.write_to_vec().unwrap()
}

fn read_dxf(bytes: Vec<u8>) -> CadDocument {
    DxfReader::from_reader(Cursor::new(bytes)).unwrap().read().unwrap()
}

fn through_dwg(doc: &CadDocument) -> CadDocument {
    let bytes = DwgWriter::write_to_vec(doc).unwrap();
    DwgReader::from_stream(Cursor::new(bytes)).read().unwrap()
}

fn mtext(doc: &CadDocument, handle: Handle) -> &MText {
    match doc.get_entity(handle) {
        Some(EntityType::MText(text)) => text,
        other => panic!("an MTEXT, not {other:?}"),
    }
}

/// It lies in the plane it had and runs the way it did; along Z it has no angle seen from above.
fn assert_runs(text: &MText, direction: Vector3, normal: Vector3, what: &str) {
    let got = text.dwg_x_direction.unwrap_or_else(|| Vector3::new(text.rotation.cos(), text.rotation.sin(), 0.0));
    assert!((got - direction).length() < 1e-12, "{what}: runs along {got:?}, not {direction:?}");
    assert!((text.normal - normal).length() < 1e-12, "{what}: faces {:?}, not {normal:?}", text.normal);
    assert!(text.rotation.abs() < 1e-12, "{what}: rotation {}", text.rotation);
}

/// The groups of a DXF in text, code and value.
fn groups(bytes: &[u8]) -> Vec<(String, String)> {
    let text = String::from_utf8_lossy(bytes);
    let lines: Vec<&str> = text.lines().map(str::trim).collect();
    lines.as_chunks::<2>().0.iter().map(|[code, value]| (code.to_string(), value.to_string())).collect()
}

/// The groups of the first record of this kind.
fn record(bytes: &[u8], kind: &str) -> Vec<(String, String)> {
    let pairs = groups(bytes);
    let start = pairs.iter().position(|p| p.0 == "0" && p.1 == kind).expect("the record is written");
    let rest = &pairs[start + 1..];
    let end = rest.iter().position(|p| p.0 == "0").unwrap_or(rest.len());
    rest[..end].to_vec()
}

/// The point whose first group is `code`.
fn point(groups: &[(String, String)], code: i32) -> Vector3 {
    let value = |code: i32| -> f64 {
        let group = groups.iter().find(|p| p.0 == code.to_string());
        group.unwrap_or_else(|| panic!("no group {code}")).1.parse().unwrap()
    };
    Vector3::new(value(code), value(code + 10), value(code + 20))
}

#[test]
fn a_paragraph_that_runs_straight_up_or_down_comes_back_from_a_dxf() {
    for version in [DxfVersion::AC1015, DxfVersion::AC1021, DxfVersion::AC1032] {
        for (direction, normal) in [(UP, FRONT), (DOWN, FRONT), (UP, SIDE), (DOWN, SIDE)] {
            for binary in [false, true] {
                let (doc, handle) = with(version, EntityType::MText(Box::new(paragraph(direction, normal))));
                let back = read_dxf(dxf(&doc, binary));
                let what = format!("{version:?}, binary {binary}, normal {normal:?}");
                assert_runs(mtext(&back, handle), direction, normal, &what);
            }
        }
    }
}

/// Other programs write such a direction with what rounding left in it, `11 0.0000000000000001`. That is no angle.
#[test]
fn what_rounding_leaves_of_x_or_y_in_a_dxf_is_not_an_angle() {
    for (x, y) in [(ROUNDING, 0.0), (-ROUNDING, 0.0), (0.0, ROUNDING), (-ROUNDING, -ROUNDING), (-0.0, 0.0)] {
        let direction = Vector3::new(x, y, 1.0);
        let (doc, handle) = with(DxfVersion::AC1032, EntityType::MText(Box::new(paragraph(direction, FRONT))));
        let back = read_dxf(dxf(&doc, false));
        assert_runs(mtext(&back, handle), UP, FRONT, &format!("{direction:?}"));
    }
}

/// A DXF can give the angle in the plane, group 50, instead of the direction.
#[test]
fn a_quarter_turn_on_a_wall_runs_straight_up() {
    for normal in [FRONT, SIDE] {
        let (doc, handle) = with(DxfVersion::AC1015, EntityType::MText(Box::new(paragraph(Vector3::UNIT_X, normal))));
        let mut pairs = groups(&dxf(&doc, false));
        let start = pairs.iter().position(|p| p.1 == "AcDbMText").expect("the MTEXT");
        let direction = start + pairs[start..].iter().position(|p| p.0 == "11").expect("its direction");
        pairs.splice(direction..direction + 3, [("50".to_string(), "90.0".to_string())]);
        let lines: Vec<&str> = pairs.iter().flat_map(|(code, value)| [code.as_str(), value.as_str()]).collect();
        let back = read_dxf(lines.join("\n").into_bytes());
        assert_runs(mtext(&back, handle), UP, normal, &format!("normal {normal:?}"));
    }
}

/// With columns, a DXF of 2018 says the direction a second time, and other programs obey that one.
#[test]
fn both_directions_of_a_paragraph_with_columns_agree_in_a_dxf() {
    for direction in [UP, DOWN, CLIMBING, Vector3::UNIT_X] {
        let mut text = paragraph(direction, FRONT);
        text.column_data = MTextColumnData { column_type: 1, column_count: 2, width: 20.0, gutter: 5.0, ..text.column_data };
        let (doc, _) = with(DxfVersion::AC1032, EntityType::MText(Box::new(text)));
        let groups = record(&dxf(&doc, false), "MTEXT");
        let object = groups.iter().position(|p| p.0 == "101").expect("an embedded object");
        assert_eq!(point(&groups[..object], 11), direction);
        assert_eq!(point(&groups[object..], 10), direction, "the direction of the columns");
    }
}

#[test]
fn attributes_of_several_lines_keep_their_direction_in_a_dxf() {
    for (direction, normal) in [(UP, FRONT), (DOWN, FRONT), (UP, SIDE), (CLIMBING, FRONT)] {
        let doc = with_attributes(DxfVersion::AC1032, &paragraph(direction, normal));
        for text in attribute_paragraphs(&read_dxf(dxf(&doc, false))) {
            assert_runs(&text, direction, normal, &format!("normal {normal:?}"));
        }
    }
}

/// Before 2018 the paragraph of such an attribute travels in a record of its own, with its plane and its direction.
#[test]
fn attributes_of_several_lines_keep_their_plane_and_direction_before_2018() {
    for version in BEFORE_EMBEDDED_OBJECTS {
        for (direction, normal) in [(UP, FRONT), (DOWN, SIDE), (CLIMBING, FRONT), (Vector3::UNIT_X, FRONT)] {
            let doc = with_attributes(version, &paragraph(direction, normal));
            for text in attribute_paragraphs(&read_dxf(dxf(&doc, false))) {
                assert_runs(&text, direction, normal, &format!("DXF {version:?}, normal {normal:?}"));
            }
            for text in attribute_paragraphs(&through_dwg(&doc)) {
                assert_runs(&text, direction, normal, &format!("DWG {version:?}, normal {normal:?}"));
            }
        }
    }
}

/// Stood up by a turn or a mirror, the paragraph has what rounding left of X or Y in its direction, and still runs
/// straight up.
#[test]
fn a_paragraph_turned_to_run_straight_up_is_saved_that_way() {
    let origin = Vector3::ZERO;
    let quarter = std::f64::consts::FRAC_PI_2;
    let leaning = MirrorPlane::PointNormal { point: origin, normal: Vector3::new(1.0, 0.0, -1.0) };
    let turned = |along: Vector3, turn: &dyn Fn(&mut EntityType)| {
        let mut entity = EntityType::MText(Box::new(paragraph(along, Vector3::UNIT_Z)));
        turn(&mut entity);
        entity
    };
    for (entity, normal) in [
        (turned(Vector3::UNIT_Y, &|e| e.rotate3d(RotationAxis::XAxis { origin }, quarter)), FRONT),
        (turned(Vector3::UNIT_X, &|e| e.rotate3d(RotationAxis::YAxis { origin }, -quarter)), -SIDE),
        (turned(Vector3::UNIT_X, &|e| e.mirror3d(leaning)), SIDE),
    ] {
        let EntityType::MText(text) = &entity else { panic!("an MTEXT") };
        assert_runs(text, UP, normal, "as turned");
        for version in [DxfVersion::AC1015, DxfVersion::AC1032] {
            let (doc, handle) = with(version, entity.clone());
            assert_runs(mtext(&through_dwg(&doc), handle), UP, normal, &format!("DWG {version:?}"));
            assert_runs(mtext(&read_dxf(dxf(&doc, false)), handle), UP, normal, &format!("DXF {version:?}"));
        }
    }
}

#[test]
fn an_attribute_turned_with_its_block_is_saved_that_way() {
    for version in [DxfVersion::AC1024, DxfVersion::AC1032] {
        let mut doc = with_attributes(version, &paragraph(Vector3::UNIT_Y, Vector3::UNIT_Z));
        for entity in doc.entities_mut() {
            if let EntityType::Insert(_) = entity {
                entity.rotate3d(RotationAxis::XAxis { origin: Vector3::ZERO }, std::f64::consts::FRAC_PI_2);
            }
        }
        for (what, back) in [("DWG", through_dwg(&doc)), ("DXF", read_dxf(dxf(&doc, false)))] {
            let [_, attribute] = attribute_paragraphs(&back);
            assert_runs(&attribute, UP, FRONT, &format!("{what} {version:?}"));
        }
    }
}

/// 330 degrees and -30 are the same angle: a line that climbs a wall is not lost for being given the first one.
#[test]
fn a_climbing_paragraph_is_saved_whichever_turn_its_angle_is_given_in() {
    let direction = Vector3::new(0.6 * 0.75_f64.sqrt(), -0.3, 0.8);
    let normal = Vector3::new(-0.5, -(0.75_f64.sqrt()), 0.0);
    let angle = direction.y.atan2(direction.x);
    for turns in [0.0, 1.0, -1.0] {
        let mut text = paragraph(direction, normal);
        text.rotation = angle + turns * std::f64::consts::TAU;
        for version in [DxfVersion::AC1015, DxfVersion::AC1032] {
            let (doc, handle) = with(version, EntityType::MText(Box::new(text.clone())));
            let back = through_dwg(&doc);
            let got = mtext(&back, handle).dwg_x_direction.expect("a direction");
            assert!((got - direction).length() < 1e-12, "{version:?}, {turns} turns: {got:?}, not {direction:?}");
        }
    }
}

/// A program turns a paragraph it has read by setting `rotation`. The direction that came from the file no longer holds.
#[test]
fn an_angle_set_after_reading_is_saved() {
    for version in [DxfVersion::AC1015, DxfVersion::AC1032] {
        let (doc, handle) = with(version, EntityType::MText(Box::new(paragraph(Vector3::UNIT_X, Vector3::UNIT_Z))));
        let mut read = read_dxf(dxf(&doc, false));
        let Some(EntityType::MText(text)) = read.get_entity_mut(handle) else { panic!("an MTEXT") };
        assert_eq!(text.dwg_x_direction, Some(Vector3::UNIT_X));
        text.rotation = 0.5;
        for (what, back) in [("DWG", through_dwg(&read)), ("DXF", read_dxf(dxf(&read, false)))] {
            let rotation = mtext(&back, handle).rotation;
            assert!((rotation - 0.5).abs() < 1e-12, "{what} {version:?}: rotation {rotation}, not 0.5");
        }
    }
}
