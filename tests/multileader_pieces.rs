//! What a MULTILEADER leaves when it is exploded or saved as a DXF R12. It can show a block, such as a balloon with its
//! number, and have blocks for arrowheads. It names them by handle, so only the drawing can tell which they are.

use acadrust::entities::attribute_definition::{HorizontalAlignment, VerticalAlignment};
use acadrust::entities::{
    AttributeDefinition, AttributeEntity, Block, BlockAttribute, Circle, Entity, EntityType, Insert, LeaderLine, LeaderRoot,
    Line, MultiLeader,
};
use acadrust::tables::BlockRecord;
use acadrust::types::{Color, DxfVersion, Handle, Matrix3, Transform, Vector3};
use acadrust::{CadDocument, DxfReader, DxfWriter};
use std::f64::consts::PI;
use std::io::Cursor;

/// Half the root of 3, the cosine of 30 degrees.
const C30: f64 = 0.866_025_403_784_438_6;
const X: Vector3 = Vector3::new(1.0, 0.0, 0.0);
const Y: Vector3 = Vector3::new(0.0, 1.0, 0.0);
const UP: Vector3 = Vector3::new(0.0, 0.0, 1.0);
/// The base point of the balloon.
const BASE: Vector3 = Vector3::new(1.0, 1.0, 0.0);

/// How a leader stands: the way its text or its landing runs and the normal of its plane.
const STANDS: [(&str, Vector3, Vector3); 7] = [
    ("level", X, UP),
    ("level, turned", Vector3::new(0.6, 0.8, 0.0), UP),
    ("on a front wall", X, Vector3::new(0.0, -1.0, 0.0)),
    ("on a side wall", Y, X),
    ("up a side wall", UP, X),
    ("on a slanted wall", Vector3::new(C30, 0.5, 0.0), Vector3::new(0.5, -C30, 0.0)),
    ("seen from below", X, Vector3::new(0.0, 0.0, -1.0)),
];

struct Plane {
    along: Vector3,
    up: Vector3,
    normal: Vector3,
}

impl Plane {
    fn new(along: Vector3, normal: Vector3) -> Self {
        Self { along, up: normal.cross(&along), normal }
    }
    fn at(&self, x: f64, y: f64) -> Vector3 {
        Vector3::new(10.0, 20.0, 30.0) + self.along * x + self.up * y
    }
}

/// Make a block of `entities`, handed over in its own coordinates.
fn block(doc: &mut CadDocument, name: &str, base: Vector3, entities: Vec<EntityType>) -> Handle {
    let mut record = BlockRecord::new(name);
    record.handle = doc.allocate_handle();
    record.block_entity_handle = doc.allocate_handle();
    record.block_end_handle = doc.allocate_handle();
    record.base_point = base;
    let (owner, begin) = (record.handle, record.block_entity_handle);
    doc.block_records.add(record).unwrap();
    let mut marker = Block::new(name, base);
    (marker.common.handle, marker.common.owner_handle) = (begin, owner);
    doc.add_entity(EntityType::Block(Box::new(marker))).unwrap();
    for mut entity in entities {
        entity.common_mut().owner_handle = owner;
        doc.add_entity(entity).unwrap();
    }
    owner
}

fn definition(tag: &str, value: &str, at: Vector3) -> AttributeDefinition {
    let mut a = AttributeDefinition::new(tag.into(), String::new(), value.into());
    (a.insertion_point, a.alignment_point, a.height) = (at, at, 2.0);
    a
}

/// A circle with a number in its middle, a hidden and a constant value, and a turned one above.
fn balloon(doc: &mut CadDocument) -> Handle {
    let mut number = definition("NUM", "7", Vector3::ZERO);
    number.insertion_point = Vector3::new(-0.7, -1.0, 0.0);
    (number.horizontal_alignment, number.vertical_alignment) = (HorizontalAlignment::Center, VerticalAlignment::Middle);
    let mut hidden = definition("HID", "hidden", Vector3::new(0.0, -5.0, 0.0));
    hidden.flags.invisible = true;
    let mut constant = definition("CON", "same", Vector3::new(0.0, -7.0, 0.0));
    constant.flags.constant = true;
    let mut above = definition("UPP", "up", Vector3::new(0.0, 4.0, 0.0));
    above.rotation = 0.3;
    let circle = EntityType::Circle(Circle::from_coords(0.0, 0.0, 0.0, 3.0));
    let values = [number, hidden, constant, above].map(|a| EntityType::AttributeDefinition(Box::new(a)));
    block(doc, "BALLOON", BASE, std::iter::once(circle).chain(values).collect())
}

fn definitions(doc: &CadDocument) -> Vec<AttributeDefinition> {
    let of = |e: &EntityType| if let EntityType::AttributeDefinition(a) = e { Some(a.as_ref().clone()) } else { None };
    doc.entities().filter_map(of).collect()
}

/// A leader in this plane, from its arrow at (0, 0) to its landing at (20, 15): 25 long.
fn leader(plane: &Plane) -> MultiLeader {
    let mut leader = MultiLeader::new();
    let context = &mut leader.context;
    context.arrowhead_size = 2.5;
    (context.text_normal, context.block_content_normal) = (plane.normal, plane.normal);
    (context.base_direction, context.base_vertical) = (plane.along, plane.up);
    let mut root = LeaderRoot::new(0);
    (root.connection_point, root.direction, root.landing_distance) = (plane.at(20.0, 15.0), plane.along, 5.0);
    let mut line = LeaderLine::new(0);
    line.points.push(plane.at(0.0, 0.0));
    root.lines.push(line);
    context.leader_roots.push(root);
    leader
}

const TURN: f64 = 0.25;

/// The same with a balloon half as large again, turned in the plane, that says 12 and leaves the turned value out.
fn with_balloon(doc: &CadDocument, plane: &Plane) -> MultiLeader {
    let mut leader = leader(plane);
    leader.set_block_content(doc.block_records.get("BALLOON").unwrap().handle, plane.at(31.0, 15.0));
    let context = &mut leader.context;
    context.block_content_normal = plane.normal;
    context.block_content_scale = Vector3::new(1.5, 1.5, 1.5);
    // The angle is one in the object coordinates of the plane.
    let along = Matrix3::arbitrary_axis(plane.normal).transpose() * plane.along;
    context.block_rotation = along.y.atan2(along.x) + TURN;
    // The entity repeats what its style says.
    (leader.block_scale, leader.block_rotation) = (context.block_content_scale, context.block_rotation);
    for (index, (definition, text)) in definitions(doc).iter().zip(["12", "secret", ""]).enumerate() {
        let mut value = BlockAttribute::new(text);
        (value.index, value.attribute_definition_handle) = (index as i16 + 1, Some(definition.common.handle));
        leader.block_attributes.push(value);
    }
    leader
}

fn through_r12(doc: &CadDocument) -> CadDocument {
    let bytes = DxfWriter::new(doc).with_version(DxfVersion::AC1009).write_to_vec().unwrap();
    DxfReader::from_reader(Cursor::new(bytes)).unwrap().read().unwrap()
}

/// What the model space of a drawing holds.
fn model(doc: &CadDocument) -> Vec<EntityType> {
    let own = doc.block_records.get("*Model_Space").unwrap();
    own.entity_handles.iter().filter_map(|h| doc.get_entity(*h).cloned()).collect()
}

fn inserts(parts: &[EntityType]) -> Vec<&Insert> {
    parts.iter().filter_map(|part| if let EntityType::Insert(i) = part { Some(i.as_ref()) } else { None }).collect()
}

/// Both ends of the lines, the leader's first.
fn lines(parts: &[EntityType]) -> Vec<(Vector3, Vector3)> {
    parts.iter().filter_map(|part| if let EntityType::Line(l) = part { Some((l.start, l.end)) } else { None }).collect()
}

fn same(a: Vector3, b: Vector3) -> bool {
    (a - b).length() < 1e-9
}

/// The balloon stands where the leader keeps it, as large and as turned as it says, and so do its values.
fn assert_balloon(parts: &[EntityType], doc: &CadDocument, plane: &Plane, what: &str) {
    let all = inserts(parts);
    let [insert] = &all[..] else { panic!("{what}: one block reference, not {all:?}") };
    assert_eq!(insert.block_name, "BALLOON", "{what}");
    let (sin, cos) = TURN.sin_cos();
    let (right, up) = ((plane.along * cos + plane.up * sin) * 1.5, (plane.up * cos - plane.along * sin) * 1.5);
    let expected = |p: Vector3| plane.at(31.0, 15.0) + right * (p.x - BASE.x) + up * (p.y - BASE.y);
    let place = insert.get_transform();
    for p in [Vector3::ZERO, Vector3::new(3.0, 0.0, 0.0), Vector3::new(0.0, 3.0, 0.0)] {
        let (at, expected) = (place.apply(p - BASE), expected(p));
        assert!(same(at, expected), "{what}: {p:?} of the balloon is at {at:?}, not {expected:?}");
    }
    let values: Vec<(&str, &str, bool)> =
        insert.attributes.iter().map(|a| (a.tag.as_str(), a.value.as_str(), a.flags.invisible)).collect();
    // The block itself draws the constant one. One the leader does not hold says what its definition does.
    assert_eq!(values, [("NUM", "12", false), ("HID", "secret", true), ("UPP", "up", false)], "{what}");
    for a in &insert.attributes {
        let definition = definitions(doc).into_iter().find(|d| d.tag == a.tag).unwrap();
        let to_drawing = Matrix3::arbitrary_axis(a.normal);
        // A justified text hangs from its second point.
        let justified = a.horizontal_alignment != HorizontalAlignment::Left;
        let of = |a: &AttributeEntity| if justified { a.alignment_point } else { a.insertion_point };
        let own = if justified { definition.alignment_point } else { definition.insertion_point };
        let (at, expected) = (to_drawing * of(a), expected(own));
        assert!(same(at, expected), "{what}: {} is at {at:?}, not {expected:?}", a.tag);
        assert!((a.height - 3.0).abs() < 1e-9, "{what}: {} is {} high", a.tag, a.height);
        let along = to_drawing * Vector3::new(a.rotation.cos(), a.rotation.sin(), 0.0);
        let (sin, cos) = definition.rotation.sin_cos();
        let expected = (right * cos + up * sin) * (1.0 / 1.5);
        assert!(same(along, expected), "{what}: {} runs along {along:?}, not {expected:?}", a.tag);
    }
}

#[test]
fn a_dxf_r12_keeps_the_block_a_leader_shows() {
    for (name, along, normal) in STANDS {
        let plane = Plane::new(along, normal);
        let mut doc = CadDocument::with_version(DxfVersion::AC1032);
        balloon(&mut doc);
        let leader = with_balloon(&doc, &plane);
        doc.add_entity(EntityType::MultiLeader(Box::new(leader))).unwrap();
        assert_balloon(&model(&through_r12(&doc)), &doc, &plane, name);
    }
}

/// Each of the ones the format has, and one a user made. A line runs through six of them to its point. It starts behind
/// the others, one arrow size back.
const ARROWS: [(&str, bool); 11] = [
    ("_Dot", false),
    ("_DotBlank", false),
    ("_Open30", false),
    ("_BoxFilled", false),
    ("MINE", false),
    ("_DotSmall", true),
    ("_Small", true),
    ("_None", true),
    ("_Oblique", true),
    ("_ArchTick", true),
    ("_Integral", true),
];

fn arrow_block(doc: &mut CadDocument, name: &str) -> Handle {
    block(doc, name, Vector3::ZERO, vec![EntityType::Line(Line::from_coords(0.0, 0.0, 0.0, -1.0, 0.0, 0.0))])
}

/// The arrowhead points from the leader to its tip, as large as the leader says.
fn assert_arrow(parts: &[EntityType], name: &str, plane: &Plane, what: &str) {
    let all = inserts(parts);
    let [insert] = &all[..] else { panic!("{what}: one block reference, not {all:?}") };
    assert!(insert.block_name.eq_ignore_ascii_case(name), "{what}: {}", insert.block_name);
    let place = insert.get_transform();
    for (p, expected) in [(Vector3::ZERO, plane.at(0.0, 0.0)), (-X, plane.at(2.0, 1.5)), (Y, plane.at(1.5, -2.0))] {
        let at = place.apply(p);
        assert!(same(at, expected), "{what}: {p:?} of the arrowhead is at {at:?}, not {expected:?}");
    }
}

#[test]
fn a_dxf_r12_keeps_arrowheads_that_are_blocks() {
    for (stand, along, normal) in STANDS {
        let plane = Plane::new(along, normal);
        for (name, to_the_point) in ARROWS {
            let mut doc = CadDocument::with_version(DxfVersion::AC1032);
            let mut leader = leader(&plane);
            leader.arrowhead_handle = Some(arrow_block(&mut doc, name));
            doc.add_entity(EntityType::MultiLeader(Box::new(leader))).unwrap();
            let (parts, what) = (model(&through_r12(&doc)), format!("{stand}, {name}"));
            assert_arrow(&parts, name, &plane, &what);
            let (start, end) = lines(&parts)[0];
            let expected = if to_the_point { plane.at(0.0, 0.0) } else { plane.at(2.0, 1.5) };
            assert!(same(start, expected), "{what}: the line starts at {start:?}, not {expected:?}");
            assert!(same(end, plane.at(20.0, 15.0)), "{what}: the line ends at {end:?}");
        }
    }
}

/// A block of an external reference is named `xref|name`. The line runs through the same arrows to its point, and
/// starts behind the others.
#[test]
fn a_line_meets_an_xrefs_arrowhead_as_it_meets_its_own() {
    let plane = Plane::new(X, UP);
    let mut wrong = Vec::new();
    for (own, to_the_point) in ARROWS {
        let name = format!("XR|{own}");
        let mut doc = CadDocument::with_version(DxfVersion::AC1032);
        let mut leader = leader(&plane);
        leader.arrowhead_handle = Some(arrow_block(&mut doc, &name));
        let parts = doc.explode_entity(&EntityType::MultiLeader(Box::new(leader)));
        assert_arrow(&parts, &name, &plane, &name);
        let start = lines(&parts)[0].0;
        let expected = if to_the_point { plane.at(0.0, 0.0) } else { plane.at(2.0, 1.5) };
        if !same(start, expected) {
            wrong.push(format!("{name}: the line starts at {start:?}, not {expected:?}"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// An arrowhead longer than the first segment is left out, whatever it is, and the line then reaches the point.
#[test]
fn a_short_segment_has_no_arrowhead() {
    for name in ["_Dot", "_Oblique"] {
        let plane = Plane::new(X, UP);
        let mut doc = CadDocument::with_version(DxfVersion::AC1032);
        let mut leader = leader(&plane);
        leader.context.arrowhead_size = 26.0;
        leader.arrowhead_handle = Some(arrow_block(&mut doc, name));
        doc.add_entity(EntityType::MultiLeader(Box::new(leader))).unwrap();
        let parts = model(&through_r12(&doc));
        assert!(inserts(&parts).is_empty(), "{name}");
        assert_eq!(lines(&parts)[0].0, plane.at(0.0, 0.0), "{name}");
    }
}

/// The balloon has a colour of its own or that of the leader, the arrowhead that of the line.
#[test]
fn the_blocks_of_a_leader_have_its_colours() {
    let plane = Plane::new(X, UP);
    for (own, expected) in [(Color::ByBlock, Color::Index(6)), (Color::Index(1), Color::Index(1))] {
        let mut doc = CadDocument::with_version(DxfVersion::AC1032);
        balloon(&mut doc);
        let mut leader = with_balloon(&doc, &plane);
        leader.common.color = Color::Index(6);
        (leader.block_content_color, leader.line_color) = (own, Color::Index(3));
        leader.arrowhead_handle = Some(arrow_block(&mut doc, "_Dot"));
        doc.add_entity(EntityType::MultiLeader(Box::new(leader))).unwrap();
        let parts = model(&through_r12(&doc));
        let mut colours: Vec<(String, Color)> =
            inserts(&parts).iter().map(|i| (i.block_name.to_uppercase(), i.common.color)).collect();
        colours.sort_by(|a, b| a.0.cmp(&b.0));
        assert_eq!(colours, [("BALLOON".to_string(), expected), ("_DOT".to_string(), Color::Index(3))]);
    }
}

/// Exploded, the balloon is a reference to its block, with the values in it, and the arrowhead is one too.
#[test]
fn a_leader_explodes_into_references_to_its_blocks() {
    for (name, along, normal) in STANDS {
        let plane = Plane::new(along, normal);
        let mut doc = CadDocument::with_version(DxfVersion::AC1032);
        balloon(&mut doc);
        let shown = EntityType::MultiLeader(Box::new(with_balloon(&doc, &plane)));
        let parts = doc.explode_entity(&shown);
        assert_balloon(&parts, &doc, &plane, name);
        let reference = inserts(&parts)[0];
        assert!(reference.common.handle.is_valid(), "{name}");
        for a in &reference.attributes {
            assert!(a.common.handle.is_valid(), "{name}: {} has a handle", a.tag);
            assert_eq!(a.common.owner_handle, reference.common.handle, "{name}: {} belongs to the reference", a.tag);
        }
        let mut pointed = leader(&plane);
        pointed.arrowhead_handle = Some(arrow_block(&mut doc, "_Dot"));
        let parts = doc.explode_entity(&EntityType::MultiLeader(Box::new(pointed)));
        assert_arrow(&parts, "_Dot", &plane, name);
    }
}

/// A block a leader names and the drawing does not have leaves nothing, and the leader line reaches its point.
#[test]
fn a_block_that_is_not_there_is_left_out() {
    let plane = Plane::new(X, UP);
    let mut doc = CadDocument::with_version(DxfVersion::AC1032);
    let mut leader = leader(&plane);
    leader.set_block_content(Handle::new(0xABC), plane.at(31.0, 15.0));
    leader.arrowhead_handle = Some(Handle::new(0xABD));
    doc.add_entity(EntityType::MultiLeader(Box::new(leader))).unwrap();
    let parts = model(&through_r12(&doc));
    assert!(inserts(&parts).is_empty());
    assert_eq!(lines(&parts)[0].0, plane.at(0.0, 0.0));
}

/// Without a landing the line runs on to where that would end, which is where the balloon starts.
#[test]
fn a_leader_without_a_landing_reaches_its_content() {
    for (name, along, normal) in STANDS {
        let plane = Plane::new(along, normal);
        let mut leader = leader(&plane);
        leader.enable_dogleg = false;
        let parts = EntityType::MultiLeader(Box::new(leader)).flatten();
        let [(start, end)] = lines(&parts)[..] else { panic!("{name}: one line, not {parts:?}") };
        assert!(same(end, plane.at(25.0, 15.0)), "{name}: the line ends at {end:?}");
        // The arrowhead, 2.5 long, points along the line.
        let expected = (plane.at(25.0, 15.0) - plane.at(0.0, 0.0)).normalize() * 2.5 + plane.at(0.0, 0.0);
        assert!(same(start, expected), "{name}: the line starts at {start:?}, not {expected:?}");
    }
}

/// A balloon mirrored left to right, and one mirrored upside down, which holds half a turn too. With MIRRTEXT off its
/// values are ones to read, in the box the block gives them. With it on they are mirrored like the circle.
#[test]
fn the_values_of_a_mirrored_balloon() {
    let plane = Plane::new(X, UP);
    for (turn, mirror_text) in [(0.0, false), (PI, false), (0.0, true), (PI, true)] {
        let what = format!("turned by {turn}, MIRRTEXT {mirror_text}");
        let mut doc = CadDocument::with_version(DxfVersion::AC1032);
        doc.header.mirror_text = mirror_text;
        balloon(&mut doc);
        let mut leader = with_balloon(&doc, &plane);
        leader.context.block_content_scale.x = -1.5;
        leader.context.block_rotation = turn;
        let shown = EntityType::MultiLeader(Box::new(leader));
        doc.add_entity(shown.clone()).unwrap();
        for parts in [model(&through_r12(&doc)), doc.explode_entity(&shown)] {
            let insert = inserts(&parts)[0];
            let value = |tag: &str| insert.attributes.iter().find(|a| a.tag == tag).unwrap();
            let place = insert.get_transform();
            let (number, above) = (value("NUM"), value("UPP"));
            assert!(same(number.alignment_point, place.apply(-BASE)), "{what}: the middle of the number");
            for (a, slant) in [(number, 0.0), (above, 0.3)] {
                // From left to right it runs the other way, upside down only its slant changes.
                let expected = if mirror_text { turn - slant } else { -slant };
                assert!(((a.rotation - expected) / 2.0).sin().abs() < 1e-9, "{what}: {} at {}", a.tag, a.rotation);
                assert_eq!(a.text_generation_flags & 2 != 0, mirror_text, "{what}: {}", a.tag);
            }
            if turn > 0.0 && !mirror_text {
                // Its line was under it and now is over it: two high in the block.
                let (sin, cos) = 0.3_f64.sin_cos();
                let top = Vector3::new(0.0, 4.0, 0.0) + Vector3::new(-sin, cos, 0.0) * 2.0;
                assert!(same(above.insertion_point, place.apply(top - BASE)), "{what}: {:?}", above.insertion_point);
            }
        }
    }
}

#[test]
fn a_moved_leader_takes_its_balloon_along() {
    let plane = Plane::new(X, UP);
    let mut doc = CadDocument::with_version(DxfVersion::AC1032);
    balloon(&mut doc);
    let mut leader = with_balloon(&doc, &plane);
    let shift = Vector3::new(100.0, 0.0, 0.0);
    leader.apply_transform(&Transform::from_translation(shift));
    doc.add_entity(EntityType::MultiLeader(Box::new(leader))).unwrap();
    let mut parts = model(&through_r12(&doc));
    for part in &mut parts {
        part.as_entity_mut().apply_transform(&Transform::from_translation(-shift));
    }
    assert_balloon(&parts, &doc, &plane, "moved");
}
