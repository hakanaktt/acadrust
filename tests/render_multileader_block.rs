//! The block a multileader shows: found where one of the two handles that name
//! it is null, and with attributes that look as their definitions say.
#![cfg(feature = "render")]

use acadrust::entities::multileader::{BlockAttribute, LeaderContentType};
use acadrust::entities::{AttributeDefinition, AttributeEntity, Circle, EntityType, MultiLeader};
use acadrust::render::{compile, CompileOptions, DisplaySpace, Scene};
use acadrust::tables::{BlockRecord, Layer};
use acadrust::types::{Color, DxfVersion, Handle, LineWeight, Vector3};
use acadrust::{CadDocument, DxfReader, DxfWriter};

/// A block with a circle of radius 5 in the block's colour and an attribute at
/// (-2, 1), and a leader showing it at (30, 20), twice the size and turned a
/// quarter.
fn drawing() -> (CadDocument, MultiLeader) {
    let mut document = CadDocument::new();
    let mut record = BlockRecord::new("BALLOON");
    record.handle = document.allocate_handle();
    record.block_entity_handle = document.allocate_handle();
    record.block_end_handle = document.allocate_handle();
    let block: Handle = record.handle;
    document.block_records.add(record).unwrap();

    let mut circle = Circle::from_center_radius(Vector3::ZERO, 5.0);
    circle.common.owner_handle = block;
    circle.common.color = Color::ByBlock;
    document.add_entity(EntityType::Circle(circle)).unwrap();

    let mut definition = AttributeDefinition::new("NO".into(), "NO".into(), "99".into());
    definition.common.owner_handle = block;
    definition.insertion_point = Vector3::new(-2.0, 1.0, 0.0);
    definition.height = 2.5;
    let definition = document
        .add_entity(EntityType::AttributeDefinition(Box::new(definition)))
        .unwrap();

    let mut leader = MultiLeader::with_text(
        "",
        Vector3::new(20.0, 20.0, 0.0),
        vec![Vector3::ZERO, Vector3::new(15.0, 20.0, 0.0)],
    );
    leader.common.color = Color::Index(5);
    leader.content_type = LeaderContentType::Block;
    leader.block_content_handle = Some(block);
    leader.block_attributes = vec![BlockAttribute {
        attribute_definition_handle: Some(definition),
        index: 1,
        width: 0.0,
        text: "12".into(),
    }];
    let context = &mut leader.context;
    context.has_text_contents = false;
    context.has_block_contents = true;
    context.block_content_handle = Some(block);
    context.block_content_location = Vector3::new(30.0, 20.0, 0.0);
    context.block_content_scale = Vector3::new(2.0, 2.0, 2.0);
    context.block_rotation = std::f64::consts::FRAC_PI_2;
    (document, leader)
}

fn draw((mut document, leader): (CadDocument, MultiLeader)) -> Scene {
    document
        .add_entity(EntityType::MultiLeader(Box::new(leader)))
        .unwrap();
    compile(&document, &CompileOptions::default())
}

/// Whether the circle of the block is drawn: of radius 10 about (30, 20).
fn block_is_drawn(scene: &Scene) -> bool {
    let on_circle = |p: &Vector3| ((p.x - 30.0).hypot(p.y - 20.0) - 10.0).abs() < 0.1;
    scene.strokes.iter().any(|stroke| stroke.points.len() > 8 && stroke.points.iter().all(on_circle))
}

/// A DXF gives a handle that names nothing as 0.
#[test]
fn a_null_handle_in_the_context_leaves_the_leaders_own() {
    let (document, mut leader) = drawing();
    leader.context.block_content_handle = Some(Handle::NULL);
    assert!(block_is_drawn(&draw((document, leader))));
}

#[test]
fn a_null_handle_on_the_leader_leaves_the_contexts() {
    let (mut document, mut leader) = drawing();
    leader.block_content_handle = Some(Handle::NULL);
    assert!(block_is_drawn(&draw((document.clone(), leader.clone()))));
    // R12 has no multileader, so its pieces are written.
    document.add_entity(EntityType::MultiLeader(Box::new(leader))).unwrap();
    let bytes = DxfWriter::new(&document).with_version(DxfVersion::AC1009).write_to_vec().unwrap();
    let back = DxfReader::from_reader(std::io::Cursor::new(bytes)).unwrap().read().unwrap();
    let shows = |e: &EntityType| matches!(e, EntityType::Insert(insert) if insert.block_name == "BALLOON");
    assert!(back.entities().any(shows), "the block is not among the pieces");
}

/// The attribute is on a layer of its own: ByBlock is what the multileader has.
#[test]
fn a_byblock_attribute_takes_the_multileaders_look() {
    let (mut document, mut leader) = drawing();
    let mut own = Layer::new("LEADERS");
    own.color = Color::Index(3);
    own.line_weight = LineWeight::Value(70);
    document.layers.add(own).unwrap();
    let mut other = Layer::new("NUMBERS");
    other.color = Color::Index(1);
    other.line_weight = LineWeight::Value(20);
    document.layers.add(other).unwrap();
    let definition = leader.block_attributes[0].attribute_definition_handle.unwrap();
    let common = document.get_entity_mut(definition).unwrap().common_mut();
    common.layer = "NUMBERS".to_string();
    common.color = Color::ByBlock;
    common.line_weight = LineWeight::ByBlock;
    leader.common.layer = "LEADERS".to_string();
    leader.common.color = Color::ByLayer;
    leader.common.line_weight = LineWeight::ByLayer;
    document.header.lineweight_display = true;
    document
        .add_entity_to_layout(EntityType::MultiLeader(Box::new(leader)), "Layout1")
        .unwrap();
    let space = DisplaySpace::Layout("Layout1".to_string());
    let scene = compile(&document, &CompileOptions { space, ..CompileOptions::default() });
    let looks: Vec<_> = scene
        .strokes
        .iter()
        .filter(|s| s.style.layer == "NUMBERS")
        .map(|s| (s.style.rgb, s.style.lineweight_mm))
        .collect();
    assert!(!looks.is_empty(), "no attribute");
    assert!(looks.iter().all(|look| *look == ([0, 255, 0], 0.7)), "{looks:?}");
}

#[test]
fn an_attribute_made_from_its_definition_has_its_lineweight_and_linetype() {
    let mut definition = AttributeDefinition::new("NO".into(), "NO".into(), "99".into());
    definition.common.line_weight = LineWeight::Value(50);
    definition.common.linetype = "DASHED".to_string();
    definition.common.linetype_scale = 2.5;
    let made = AttributeEntity::from_definition(&definition, None).common;
    assert_eq!(
        (made.line_weight, made.linetype.as_str(), made.linetype_scale),
        (LineWeight::Value(50), "DASHED", 2.5)
    );
}
