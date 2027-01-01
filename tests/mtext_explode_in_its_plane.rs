//! An MTEXT explodes into TEXTs, and so do the ones a DXF R12 is written with. A TEXT keeps its place and its angle in the
//! object coordinates of its plane, an MTEXT its place and its direction in those of the drawing: whatever plane the
//! paragraph stands in, its lines must stay where they were.

use acadrust::entities::{EntityType, LeaderLine, LeaderRoot, LwPolyline, MText, MTextColumnData, MultiLeader, Solid, Text};
use acadrust::types::{DxfVersion, Matrix3, Vector3};
use acadrust::{CadDocument, DxfReader, DxfWriter};
use std::io::Cursor;

/// Half the root of 3, the cosine of 30 degrees.
const C30: f64 = 0.866_025_403_784_438_6;
const X: Vector3 = Vector3::new(1.0, 0.0, 0.0);
const Y: Vector3 = Vector3::new(0.0, 1.0, 0.0);
const UP: Vector3 = Vector3::new(0.0, 0.0, 1.0);
const FRONT: Vector3 = Vector3::new(0.0, -1.0, 0.0);
const SIDE: Vector3 = X;

/// How a paragraph stands: the way its lines run and the normal of its plane.
const STANDS: [(&str, Vector3, Vector3); 12] = [
    ("level", X, UP),
    ("level, turned", Vector3::new(0.6, 0.8, 0.0), UP),
    ("on a front wall", X, FRONT),
    ("up a front wall", UP, FRONT),
    ("down a front wall", Vector3::new(0.0, 0.0, -1.0), FRONT),
    ("climbing a front wall", Vector3::new(0.8, 0.0, 0.6), FRONT),
    ("on a side wall", Y, SIDE),
    ("up a side wall", UP, SIDE),
    ("on a slanted wall", Vector3::new(C30, 0.5, 0.0), Vector3::new(0.5, -C30, 0.0)),
    ("up a slanted wall", UP, Vector3::new(0.5, -C30, 0.0)),
    ("on a roof", X, Vector3::new(0.0, -0.6, 0.8)),
    ("seen from below", X, Vector3::new(0.0, 0.0, -1.0)),
];

const PLAIN: &str = "ONE\\PTWO";
const FORMATTED: &str = "{\\C1;ONE} TWO\\P{\\H2x;BIG}";

fn paragraph(value: &str, at: Vector3, direction: Vector3, normal: Vector3) -> MText {
    let mut text = MText::with_value(value, at);
    text.height = 2.5;
    text.normal = normal;
    text.rotation = if direction.x.hypot(direction.y) < 1e-12 { 0.0 } else { direction.y.atan2(direction.x) };
    text.dwg_x_direction = Some(direction);
    text
}

/// Paragraphs of both kinds of layout, hung from their three rows and columns, and one in two columns.
fn paragraphs(at: Vector3, direction: Vector3, normal: Vector3) -> Vec<MText> {
    let mut all = Vec::new();
    for value in [PLAIN, FORMATTED] {
        for attachment in [1, 5, 9] {
            let mut text = paragraph(value, at, direction, normal);
            text.attachment_point = attachment.into();
            all.push(text);
        }
    }
    let mut text = paragraph("ONE\\PTWO\\PTHREE", at, direction, normal);
    text.rectangle_width = 20.0;
    text.column_data = MTextColumnData { column_type: 1, column_count: 2, width: 20.0, gutter: 5.0, ..text.column_data };
    all.push(text);
    all
}

fn texts(parts: &[EntityType]) -> Vec<&Text> {
    parts.iter().filter_map(|part| if let EntityType::Text(text) = part { Some(text.as_ref()) } else { None }).collect()
}

/// Whether two points or directions are the same.
fn same(a: Vector3, b: Vector3) -> bool {
    (a - b).length() < 1e-9
}

/// The lines are those of the same paragraph laid level at the origin, carried to its plane and its place.
fn assert_stands(parts: &[Text], text: &MText, direction: Vector3, what: &str) {
    let mut level = text.clone();
    (level.insertion_point, level.normal) = (Vector3::ZERO, UP);
    (level.rotation, level.dwg_x_direction) = (0.0, None);
    let level = EntityType::MText(Box::new(level)).explode();
    let level = texts(&level);
    assert_eq!(parts.len(), level.len(), "{what}: as many lines as level");
    let up = text.normal.cross(&direction);
    for (part, level) in parts.iter().zip(level) {
        let carried = |p: Vector3| text.insertion_point + direction * p.x + up * p.y;
        let to_drawing = Matrix3::arbitrary_axis(part.normal);
        let what = format!("{what}: {:?}", part.value);
        assert_eq!(part.value, level.value, "{what}");
        assert!(same(part.normal, text.normal), "{what} faces {:?}", part.normal);
        let (at, expected) = (to_drawing * part.insertion_point, carried(level.insertion_point));
        assert!(same(at, expected), "{what} starts at {at:?}, not {expected:?}");
        let along = to_drawing * Vector3::new(part.rotation.cos(), part.rotation.sin(), 0.0);
        assert!(same(along, direction), "{what} runs along {along:?}, not {direction:?}");
        if let Some(aligned) = part.alignment_point {
            let (at, expected) = (to_drawing * aligned, carried(level.alignment_point.unwrap_or(level.insertion_point)));
            assert!(same(at, expected), "{what} hangs from {at:?}, not {expected:?}");
        }
    }
}

fn through_r12(entity: EntityType) -> Vec<EntityType> {
    let mut doc = CadDocument::with_version(DxfVersion::AC1032);
    doc.add_entity(entity).unwrap();
    let bytes = DxfWriter::new(&doc).with_version(DxfVersion::AC1009).write_to_vec().unwrap();
    let back = DxfReader::from_reader(Cursor::new(bytes)).unwrap().read().unwrap();
    back.entities().cloned().collect()
}

#[test]
fn the_lines_of_a_paragraph_stay_in_its_plane() {
    let at = Vector3::new(10.0, 20.0, 30.0);
    for (name, direction, normal) in STANDS {
        for text in paragraphs(at, direction, normal) {
            let parts = EntityType::MText(Box::new(text.clone())).explode();
            let parts: Vec<Text> = texts(&parts).into_iter().cloned().collect();
            let what = format!("{name}, {:?} from {:?}", text.value, text.attachment_point);
            assert_stands(&parts, &text, direction, &what);
        }
    }
}

#[test]
fn a_dxf_r12_has_them_in_their_plane() {
    let at = Vector3::new(10.0, 20.0, 30.0);
    for (name, direction, normal) in STANDS {
        for text in paragraphs(at, direction, normal) {
            let parts = through_r12(EntityType::MText(Box::new(text.clone())));
            let parts: Vec<Text> = texts(&parts).into_iter().cloned().collect();
            assert_stands(&parts, &text, direction, &format!("{name}, {:?}", text.value));
        }
    }
}

/// `\Q` slants the letters. The line goes on straight.
#[test]
fn a_slanted_run_is_slanted_and_not_turned() {
    for (name, direction, normal) in STANDS {
        let text = paragraph("ONE {\\Q15;TWO}", Vector3::ZERO, direction, normal);
        let parts = EntityType::MText(Box::new(text)).explode();
        let [straight, slanted] = texts(&parts)[..] else { panic!("two runs, not {parts:?}") };
        assert_eq!((straight.value.trim(), slanted.value.trim()), ("ONE", "TWO"));
        assert_eq!(straight.oblique_angle, 0.0, "{name}");
        assert!((slanted.oblique_angle - 15_f64.to_radians()).abs() < 1e-12, "{name}: {}", slanted.oblique_angle);
        assert_eq!(slanted.rotation, straight.rotation, "{name}: one line, one angle");
    }
}

/// A program turns a paragraph it has read by setting `rotation`. The direction that came from the file no longer holds.
#[test]
fn an_angle_set_after_reading_turns_the_lines() {
    for value in [PLAIN, FORMATTED] {
        let mut text = paragraph(value, Vector3::new(10.0, 20.0, 0.0), X, UP);
        text.rotation = 0.5;
        let parts = EntityType::MText(Box::new(text.clone())).explode();
        let parts: Vec<Text> = texts(&parts).into_iter().cloned().collect();
        assert_stands(&parts, &text, Vector3::new(0.5_f64.cos(), 0.5_f64.sin(), 0.0), value);
    }
}

/// A leader that stands in this plane: its arrow points down and back from the start of its landing, and its text runs
/// along the landing.
fn leader(direction: Vector3, normal: Vector3) -> MultiLeader {
    let up = normal.cross(&direction);
    let place = |x: f64, y: f64| Vector3::new(10.0, 20.0, 30.0) + direction * x + up * y;
    let mut leader = MultiLeader::new();
    leader.set_text_content("NOTE", place(26.0, 21.0));
    let context = &mut leader.context;
    (context.text_height, context.arrowhead_size) = (2.0, 3.0);
    (context.text_normal, context.text_direction) = (normal, direction);
    (context.base_direction, context.base_vertical) = (direction, up);
    let to_object = Matrix3::arbitrary_axis(normal).transpose() * direction;
    context.text_rotation = to_object.y.atan2(to_object.x);
    let mut root = LeaderRoot::new(0);
    (root.connection_point, root.direction, root.landing_distance) = (place(20.0, 20.0), direction, 5.0);
    let mut line = LeaderLine::new(0);
    line.points.push(place(0.0, 0.0));
    root.lines.push(line);
    context.leader_roots.push(root);
    leader
}

/// The corners of an arrowhead, the point first, as places in the drawing. `explode` leaves it as a closed polyline.
fn arrowheads(parts: &[EntityType]) -> Vec<Vec<Vector3>> {
    let solid = |s: &Solid| {
        let to_drawing = Matrix3::arbitrary_axis(s.normal);
        [s.first_corner, s.second_corner, s.third_corner].map(|p| to_drawing * p).to_vec()
    };
    let outline = |p: &LwPolyline| {
        let to_drawing = Matrix3::arbitrary_axis(p.normal);
        p.vertices.iter().map(|v| to_drawing * Vector3::new(v.location.x, v.location.y, p.elevation)).collect()
    };
    let corners = |part: &EntityType| match part {
        EntityType::Solid(s) => Some(solid(s)),
        EntityType::LwPolyline(p) => Some(outline(p)),
        _ => None,
    };
    parts.iter().filter_map(corners).collect()
}

/// The point of the arrow, and the two corners of its base: one size back along the leader, a sixth of it to each side.
fn assert_arrowhead(parts: &[EntityType], direction: Vector3, normal: Vector3, what: &str) {
    let up = normal.cross(&direction);
    let place = |x: f64, y: f64| Vector3::new(10.0, 20.0, 30.0) + direction * x + up * y;
    let half = 0.5_f64.sqrt();
    let expected = [place(0.0, 0.0), place(3.5 * half, 2.5 * half), place(2.5 * half, 3.5 * half)];
    let all = arrowheads(parts);
    let [corners] = &all[..] else { panic!("{what}: one arrowhead, not {all:?}") };
    for corner in expected {
        assert!(corners.iter().any(|c| same(*c, corner)), "{what}: no corner at {corner:?}: {corners:?}");
    }
}

#[test]
fn a_leader_explodes_in_the_plane_it_stands_in() {
    for (name, direction, normal) in STANDS {
        let entity = EntityType::MultiLeader(Box::new(leader(direction, normal)));
        for (how, parts) in [("flatten", entity.flatten()), ("explode", entity.explode())] {
            let what = format!("{name}, {how}");
            assert_arrowhead(&parts, direction, normal, &what);
            let text = parts.iter().find_map(|part| if let EntityType::MText(text) = part { Some(text) } else { None });
            let pieces = EntityType::MText(text.expect("a text").clone()).explode();
            let [piece] = texts(&pieces)[..] else { panic!("{what}: one line, not {pieces:?}") };
            let along = Vector3::new(piece.rotation.cos(), piece.rotation.sin(), 0.0);
            let along = Matrix3::arbitrary_axis(piece.normal) * along;
            assert!(same(along, direction), "{what}: the text runs along {along:?}, not {direction:?}");
        }
    }
}

#[test]
fn a_dxf_r12_has_a_leader_in_the_plane_it_stands_in() {
    for (name, direction, normal) in STANDS {
        let parts = through_r12(EntityType::MultiLeader(Box::new(leader(direction, normal))));
        assert_arrowhead(&parts, direction, normal, name);
        let [text] = texts(&parts)[..] else { panic!("{name}: one line, not {parts:?}") };
        let to_drawing = Matrix3::arbitrary_axis(text.normal);
        let along = to_drawing * Vector3::new(text.rotation.cos(), text.rotation.sin(), 0.0);
        assert!(same(along, direction), "{name}: the text runs along {along:?}, not {direction:?}");
        let up = normal.cross(&direction);
        let (at, expected) = (to_drawing * text.insertion_point, Vector3::new(10.0, 20.0, 30.0) + direction * 26.0 + up * 19.0);
        assert!(same(at, expected), "{name}: the text starts at {at:?}, not {expected:?}");
    }
}
